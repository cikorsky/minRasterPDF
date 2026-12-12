use std::path::Path;

use lopdf::{dictionary, Document, Object, ObjectId, Stream, StringFormat};

use crate::adaptive::{AdaptivePageEncoded, AdaptiveStream};
use crate::config::TocItem;
use crate::encoders::{MaskResult, ResolvedMaskCodec};
use crate::error::{CoreError, Result};
use crate::mrc::MrcPageEncoded;

#[derive(Debug, Clone)]
pub enum RouteKind {
    MrcBwOnly,
    MrcColor,
    AdaptivePhoto,
    AdaptiveFuse,
    AdaptivePpt,
}

impl RouteKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::MrcBwOnly => "MRC_BW",
            Self::MrcColor => "MRC_COLOR",
            Self::AdaptivePhoto => "ADAPTIVE_PHOTO",
            Self::AdaptiveFuse => "ADAPTIVE_FUSE",
            Self::AdaptivePpt => "ADAPTIVE_PPT",
        }
    }
}

#[derive(Debug, Clone)]
pub enum PageBody {
    Mrc(MrcPageEncoded),
    Adaptive(AdaptivePageEncoded),
}

#[derive(Debug, Clone)]
pub struct PagePayload {
    pub page_index: usize,
    pub width_pt: f32,
    pub height_pt: f32,
    pub route: RouteKind,
    pub body: PageBody,
}

impl PagePayload {
    pub fn total_bytes(&self) -> usize {
        match &self.body {
            PageBody::Mrc(m) => m.total_bytes(),
            PageBody::Adaptive(a) => a.total_bytes(),
        }
    }
}

fn precompressed_stream(dict: lopdf::Dictionary, data: Vec<u8>) -> Stream {
    let mut s = Stream::new(dict, data);
    s.allows_compression = false;
    s
}

fn make_jpeg_xobject(doc: &mut Document, data: Vec<u8>, w: u32, h: u32) -> ObjectId {
    let dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => w as i64,
        "Height" => h as i64,
        "ColorSpace" => "DeviceRGB",
        "BitsPerComponent" => 8i64,
        "Filter" => "DCTDecode",
    };
    doc.add_object(precompressed_stream(dict, data))
}

fn make_mask_xobject(doc: &mut Document, mask: &MaskResult) -> ObjectId {
    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => mask.width as i64,
        "Height" => mask.height as i64,
        "ImageMask" => true,
        "BitsPerComponent" => 1i64,
        "Decode" => vec![Object::Integer(mask.decode_array[0]), Object::Integer(mask.decode_array[1])],
    };

    match mask.codec {
        ResolvedMaskCodec::Jbig2 => {
            dict.set("Filter", Object::Name(b"JBIG2Decode".to_vec()));
        }
        ResolvedMaskCodec::Ccitt4 => {
            dict.set("Filter", Object::Name(b"CCITTFaxDecode".to_vec()));
            dict.set(
                "DecodeParms",
                dictionary! {
                    "K" => -1i64,
                    "Columns" => mask.width as i64,
                    "Rows" => mask.height as i64,
                    "BlackIs1" => mask.black_is_1.unwrap_or(true),
                    "EndOfBlock" => true,
                },
            );
        }
        ResolvedMaskCodec::Flate => {
            dict.set("Filter", Object::Name(b"FlateDecode".to_vec()));
        }
    }

    doc.add_object(precompressed_stream(dict, mask.data.clone()))
}

fn make_indexed_xobject(doc: &mut Document, idx: &crate::encoders::IndexedResult) -> ObjectId {
    let mut pal_stream = Stream::new(lopdf::Dictionary::new(), idx.palette.clone());
    let _ = pal_stream.compress();
    let pal_id = doc.add_object(pal_stream);

    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => idx.width as i64,
        "Height" => idx.height as i64,
        "BitsPerComponent" => 8i64,
        "ColorSpace" => vec![
            Object::Name(b"Indexed".to_vec()),
            Object::Name(b"DeviceRGB".to_vec()),
            Object::Integer((idx.num_colors.saturating_sub(1)) as i64),
            Object::Reference(pal_id),
        ],
        "Filter" => "FlateDecode",
    };

    if idx.predictor != 1 {
        dict.set(
            "DecodeParms",
            dictionary! {
                "Predictor" => idx.predictor as i64,
                "Colors" => 1i64,
                "BitsPerComponent" => 8i64,
                "Columns" => idx.width as i64,
            },
        );
    }

    doc.add_object(precompressed_stream(dict, idx.flate_data.clone()))
}

fn encode_pdf_text_string(s: &str) -> Object {
    if s.is_ascii() {
        Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut bytes = Vec::with_capacity(2 + s.len() * 2);
        bytes.push(0xFE);
        bytes.push(0xFF);
        for u in s.encode_utf16() {
            bytes.extend_from_slice(&u.to_be_bytes());
        }
        Object::String(bytes, StringFormat::Literal)
    }
}

struct OutlineNode {
    title: String,
    page_index: usize,
    children: Vec<OutlineNode>,
}

fn build_outline_forest(items: &[TocItem]) -> Vec<OutlineNode> {
    let mut roots: Vec<OutlineNode> = Vec::new();
    // Recursive insertion via path stack of indices
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (level, child_idx_at_depth)

    fn push_at_path(
        roots: &mut Vec<OutlineNode>,
        path: &[(usize, usize)],
        depth: usize,
        node: OutlineNode,
    ) -> usize {
        if depth >= path.len() {
            roots.push(node);
            return roots.len() - 1;
        }
        let (_, idx) = path[depth];
        push_at_path(&mut roots[idx].children, path, depth + 1, node)
    }

    for item in items {
        let lvl = item.level.max(1);
        while let Some(&(top_lvl, _)) = stack.last() {
            if top_lvl >= lvl {
                stack.pop();
            } else {
                break;
            }
        }
        let node = OutlineNode {
            title: item.title.clone(),
            page_index: item.page_index,
            children: Vec::new(),
        };
        let inserted_idx = push_at_path(&mut roots, &stack, 0, node);
        stack.push((lvl, inserted_idx));
    }
    roots
}

fn write_outline_siblings(
    doc: &mut Document,
    nodes: &[OutlineNode],
    parent_id: ObjectId,
    page_ids: &[ObjectId],
) -> (Option<ObjectId>, Option<ObjectId>, usize) {
    if nodes.is_empty() {
        return (None, None, 0);
    }

    // Reserve ObjectIds for siblings first so /Prev and /Next can link cleanly
    let ids: Vec<ObjectId> = (0..nodes.len()).map(|_| doc.new_object_id()).collect();
    let mut total_visible = 0usize;

    for (i, node) in nodes.iter().enumerate() {
        let my_id = ids[i];
        let (first_child, last_child, desc_count) =
            write_outline_siblings(doc, &node.children, my_id, page_ids);
        total_visible += 1 + desc_count;

        let target_page = page_ids[node.page_index.min(page_ids.len() - 1)];
        let mut dict = dictionary! {
            "Title" => encode_pdf_text_string(&node.title),
            "Parent" => Object::Reference(parent_id),
            "Dest" => vec![Object::Reference(target_page), Object::Name(b"Fit".to_vec())],
        };
        if i > 0 {
            dict.set("Prev", Object::Reference(ids[i - 1]));
        }
        if i + 1 < ids.len() {
            dict.set("Next", Object::Reference(ids[i + 1]));
        }
        if let (Some(fc), Some(lc)) = (first_child, last_child) {
            dict.set("First", Object::Reference(fc));
            dict.set("Last", Object::Reference(lc));
            dict.set("Count", Object::Integer(desc_count as i64));
        }

        doc.objects.insert(my_id, Object::Dictionary(dict));
    }

    (Some(ids[0]), Some(*ids.last().unwrap()), total_visible)
}

/// Assemble a clean, zero-font, zero-text, anti-copy PDF 1.5 with preserved multi-level outlines.
pub fn build_pdf_from_payloads(
    payloads: &[PagePayload],
    out_path: &Path,
    toc_items: &[TocItem],
) -> Result<usize> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let mut sorted: Vec<&PagePayload> = payloads.iter().collect();
    sorted.sort_by_key(|p| p.page_index);

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut page_ids = Vec::with_capacity(sorted.len());

    for p in sorted {
        let w_pt = p.width_pt;
        let h_pt = p.height_pt;
        let mut xobjs = lopdf::Dictionary::new();
        let mut cmds = Vec::new();

        match &p.body {
            PageBody::Mrc(mrc) => {
                if let Some(bg_bytes) = &mrc.bg_jpeg {
                    let bg_id =
                        make_jpeg_xobject(&mut doc, bg_bytes.clone(), mrc.bg_width, mrc.bg_height);
                    xobjs.set("Bg", Object::Reference(bg_id));
                    cmds.push(format!("q {w_pt:.4} 0 0 {h_pt:.4} 0 0 cm /Bg Do Q"));
                }
                let mask_id = make_mask_xobject(&mut doc, &mrc.mask);
                xobjs.set("Mask", Object::Reference(mask_id));
                cmds.push(format!(
                    "q 0 0 0 rg {w_pt:.4} 0 0 {h_pt:.4} 0 0 cm /Mask Do Q"
                ));
            }
            PageBody::Adaptive(adp) => {
                let im_id = match &adp.stream {
                    AdaptiveStream::Jpeg(j) => {
                        make_jpeg_xobject(&mut doc, j.data.clone(), adp.width, adp.height)
                    }
                    AdaptiveStream::Indexed(idx) => make_indexed_xobject(&mut doc, idx),
                };
                xobjs.set("Im0", Object::Reference(im_id));
                cmds.push(format!("q {w_pt:.4} 0 0 {h_pt:.4} 0 0 cm /Im0 Do Q"));
            }
        }

        let mut content_stream =
            Stream::new(lopdf::Dictionary::new(), cmds.join("\n").into_bytes());
        let _ = content_stream.compress();
        let content_id = doc.add_object(content_stream);

        let resources = dictionary! {
            "XObject" => xobjs,
        };
        let page_dict = dictionary! {
            "Type" => "Page",
            "Parent" => Object::Reference(pages_id),
            "MediaBox" => vec![0.0.into(), 0.0.into(), Object::Real(w_pt as f64), Object::Real(h_pt as f64)],
            "Resources" => resources,
            "Contents" => Object::Reference(content_id),
        };
        let page_id = doc.add_object(page_dict);
        page_ids.push(page_id);
    }

    let kids: Vec<Object> = page_ids.iter().map(|&id| Object::Reference(id)).collect();
    let pages_dict = dictionary! {
        "Type" => "Pages",
        "Count" => page_ids.len() as i64,
        "Kids" => kids,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let mut catalog = dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    };

    let mut bm_count = 0usize;
    if !toc_items.is_empty() && !page_ids.is_empty() {
        let forest = build_outline_forest(toc_items);
        let outlines_id = doc.new_object_id();
        let (first, last, count) =
            write_outline_siblings(&mut doc, &forest, outlines_id, &page_ids);
        if let (Some(f), Some(l)) = (first, last) {
            let outlines_dict = dictionary! {
                "Type" => "Outlines",
                "First" => Object::Reference(f),
                "Last" => Object::Reference(l),
                "Count" => count as i64,
            };
            doc.objects
                .insert(outlines_id, Object::Dictionary(outlines_dict));
            catalog.set("Outlines", Object::Reference(outlines_id));
            catalog.set("PageMode", Object::Name(b"UseOutlines".to_vec()));
            bm_count = toc_items.len();
        }
    }

    let catalog_id = doc.add_object(catalog);
    doc.trailer.set("Root", Object::Reference(catalog_id));

    doc.save(out_path)
        .map_err(|e| CoreError::PdfBuild(format!("lopdf save: {e}")))?;

    Ok(bm_count)
}
