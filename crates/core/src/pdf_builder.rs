use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::{write::ZlibEncoder, Compression};

use crate::adaptive::AdaptiveStream;
use crate::config::TocItem;
use crate::encoders::{MaskResult, ResolvedMaskCodec};
use crate::error::{CoreError, Result};
use crate::watermark::WatermarkOverlayAsset;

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
    Mrc(crate::mrc::MrcPageEncoded),
    Adaptive(crate::adaptive::AdaptivePageEncoded),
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

fn format_pdf_string(s: &str) -> String {
    if s.is_ascii() {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('(');
        for ch in s.chars() {
            match ch {
                '(' | ')' | '\\' => {
                    out.push('\\');
                    out.push(ch);
                }
                '\r' => out.push_str("\\r"),
                '\n' => out.push_str("\\n"),
                _ => out.push(ch),
            }
        }
        out.push(')');
        out
    } else {
        // UTF-16BE hex string avoids any binary byte escaping issues.
        let mut out = String::with_capacity(6 + s.len() * 4);
        out.push_str("<FEFF");
        for u in s.encode_utf16() {
            use std::fmt::Write as _;
            let _ = write!(out, "{u:04X}");
        }
        out.push('>');
        out
    }
}

fn deflate_bytes(raw: &[u8]) -> Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(raw)
        .map_err(|e| CoreError::PdfBuild(format!("flate stream: {e}")))?;
    enc.finish()
        .map_err(|e| CoreError::PdfBuild(format!("flate finish: {e}")))
}

struct OutlineNode {
    title: String,
    page_index: usize,
    children: Vec<OutlineNode>,
}

fn build_outline_forest(items: &[TocItem]) -> Vec<OutlineNode> {
    let mut roots: Vec<OutlineNode> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();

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

fn make_temp_output_path(out_path: &Path) -> PathBuf {
    let parent = out_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stem = out_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    parent.join(format!(".{stem}.{pid}.{nanos}.minraster.tmp"))
}

struct SharedWatermarkIds {
    gs_id: u32,
    img_id: u32,
}

/// Zero-copy streaming PDF 1.5 writer that writes directly to a staging `.tmp` file
/// and promotes atomically via `rename` on completion (never leaving partial files).
pub struct StreamingPdfWriter {
    writer: Option<BufWriter<File>>,
    tmp_path: PathBuf,
    out_path: PathBuf,
    pos: u64,
    next_id: u32,
    offsets: BTreeMap<u32, u64>,
    page_ids: Vec<(usize, u32)>,
    wm_ids: Option<SharedWatermarkIds>,
    committed: bool,
}

impl StreamingPdfWriter {
    pub fn create(
        out_path: &Path,
        watermark_overlay: Option<&WatermarkOverlayAsset>,
    ) -> Result<Self> {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        let tmp_path = make_temp_output_path(out_path);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        let mut buf = BufWriter::with_capacity(256 * 1024, file);

        let header = b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n";
        buf.write_all(header)?;

        let mut this = Self {
            writer: Some(buf),
            tmp_path,
            out_path: out_path.to_path_buf(),
            pos: header.len() as u64,
            // ID 1 = Catalog, ID 2 = Pages, IDs >= 3 allocated sequentially
            next_id: 3,
            offsets: BTreeMap::new(),
            page_ids: Vec::new(),
            wm_ids: None,
            committed: false,
        };

        if let Some(wm) = watermark_overlay {
            let gs_id = this.alloc_id();
            let gs_body = format!(
                "<< /Type /ExtGState /ca {:.3} /CA {:.3} >>",
                wm.alpha, wm.alpha
            );
            this.write_raw_object(gs_id, gs_body.as_bytes())?;

            let smask_id = this.alloc_id();
            let smask_dict = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>",
                wm.width,
                wm.height,
                wm.smask_flate.len()
            );
            this.write_stream_object(smask_id, &smask_dict, &wm.smask_flate)?;

            let img_id = this.alloc_id();
            let img_dict = format!(
                "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /SMask {} 0 R /Interpolate true /Length 1 >>",
                smask_id
            );
            this.write_stream_object(img_id, &img_dict, &[132u8])?;

            this.wm_ids = Some(SharedWatermarkIds { gs_id, img_id });
        }

        Ok(this)
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn write_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let w = self
            .writer
            .as_mut()
            .ok_or_else(|| CoreError::PdfBuild("writer closed".into()))?;
        w.write_all(bytes)?;
        self.pos += bytes.len() as u64;
        Ok(())
    }

    fn write_raw_object(&mut self, id: u32, body: &[u8]) -> Result<()> {
        self.offsets.insert(id, self.pos);
        let head = format!("{id} 0 obj\n");
        self.write_bytes(head.as_bytes())?;
        self.write_bytes(body)?;
        self.write_bytes(b"\nendobj\n")?;
        Ok(())
    }

    fn write_stream_object(&mut self, id: u32, dict: &str, data: &[u8]) -> Result<()> {
        self.offsets.insert(id, self.pos);
        let head = format!("{id} 0 obj\n{dict}\nstream\n");
        self.write_bytes(head.as_bytes())?;
        self.write_bytes(data)?;
        self.write_bytes(b"\nendstream\nendobj\n")?;
        Ok(())
    }

    fn write_jpeg_xobject(&mut self, data: &[u8], w: u32, h: u32) -> Result<u32> {
        let id = self.alloc_id();
        let dict = format!(
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>",
            data.len()
        );
        self.write_stream_object(id, &dict, data)?;
        Ok(id)
    }

    fn write_mask_xobject(&mut self, mask: &MaskResult) -> Result<u32> {
        let id = self.alloc_id();
        let decode0 = mask.decode_array[0];
        let decode1 = mask.decode_array[1];
        let dict = match mask.codec {
            ResolvedMaskCodec::Jbig2 => format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ImageMask true /BitsPerComponent 1 /Decode [{decode0} {decode1}] /Filter /JBIG2Decode /Length {} >>",
                mask.width,
                mask.height,
                mask.data.len()
            ),
            ResolvedMaskCodec::Ccitt4 => format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ImageMask true /BitsPerComponent 1 /Decode [{decode0} {decode1}] /Filter /CCITTFaxDecode /DecodeParms << /K -1 /Columns {} /Rows {} /BlackIs1 {} /EndOfBlock true >> /Length {} >>",
                mask.width,
                mask.height,
                mask.width,
                mask.height,
                if mask.black_is_1.unwrap_or(true) {
                    "true"
                } else {
                    "false"
                },
                mask.data.len()
            ),
            ResolvedMaskCodec::Flate => format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ImageMask true /BitsPerComponent 1 /Decode [{decode0} {decode1}] /Filter /FlateDecode /Length {} >>",
                mask.width,
                mask.height,
                mask.data.len()
            ),
        };
        self.write_stream_object(id, &dict, &mask.data)?;
        Ok(id)
    }

    fn write_indexed_xobject(&mut self, idx: &crate::encoders::IndexedResult) -> Result<u32> {
        let pal_comp = deflate_bytes(&idx.palette)?;
        let pal_id = self.alloc_id();
        let pal_dict = format!("<< /Filter /FlateDecode /Length {} >>", pal_comp.len());
        self.write_stream_object(pal_id, &pal_dict, &pal_comp)?;

        let id = self.alloc_id();
        let decode_parms = if idx.predictor != 1 {
            format!(
                " /DecodeParms << /Predictor {} /Colors 1 /BitsPerComponent 8 /Columns {} >>",
                idx.predictor, idx.width
            )
        } else {
            String::new()
        };
        let dict = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /BitsPerComponent 8 /ColorSpace [/Indexed /DeviceRGB {} {pal_id} 0 R] /Filter /FlateDecode{decode_parms} /Length {} >>",
            idx.width,
            idx.height,
            idx.num_colors.saturating_sub(1),
            idx.flate_data.len()
        );
        self.write_stream_object(id, &dict, &idx.flate_data)?;
        Ok(id)
    }

    /// Stream one encoded page immediately to disk and drop its buffers.
    pub fn write_page(&mut self, payload: PagePayload) -> Result<()> {
        let w_pt = payload.width_pt;
        let h_pt = payload.height_pt;
        let mut xobj_refs = Vec::new();
        let mut cmds = Vec::new();

        match &payload.body {
            PageBody::Mrc(mrc) => {
                if let Some(bg_bytes) = &mrc.bg_jpeg {
                    let bg_id = self.write_jpeg_xobject(bg_bytes, mrc.bg_width, mrc.bg_height)?;
                    xobj_refs.push(format!("/Bg {bg_id} 0 R"));
                    cmds.push(format!("q {w_pt:.4} 0 0 {h_pt:.4} 0 0 cm /Bg Do Q"));
                }
                let mask_id = self.write_mask_xobject(&mrc.mask)?;
                xobj_refs.push(format!("/Mask {mask_id} 0 R"));
                cmds.push(format!(
                    "q 0 0 0 rg {w_pt:.4} 0 0 {h_pt:.4} 0 0 cm /Mask Do Q"
                ));
            }
            PageBody::Adaptive(adp) => {
                let im_id = match &adp.stream {
                    AdaptiveStream::Jpeg(j) => {
                        self.write_jpeg_xobject(&j.data, adp.width, adp.height)?
                    }
                    AdaptiveStream::Indexed(idx) => self.write_indexed_xobject(idx)?,
                };
                xobj_refs.push(format!("/Im0 {im_id} 0 R"));
                cmds.push(format!("q {w_pt:.4} 0 0 {h_pt:.4} 0 0 cm /Im0 Do Q"));
            }
        }

        let mut ext_gstate_entry = String::new();
        if let Some(wm) = &self.wm_ids {
            xobj_refs.push(format!("/WmImg {} 0 R", wm.img_id));
            ext_gstate_entry = format!(" /ExtGState << /WmGs {} 0 R >>", wm.gs_id);
            cmds.push(format!(
                "q /WmGs gs {w_pt:.4} 0 0 {h_pt:.4} 0 0 cm /WmImg Do Q"
            ));
        }

        let content_raw = cmds.join("\n");
        let content_comp = deflate_bytes(content_raw.as_bytes())?;
        let content_id = self.alloc_id();
        let content_dict = format!("<< /Filter /FlateDecode /Length {} >>", content_comp.len());
        self.write_stream_object(content_id, &content_dict, &content_comp)?;

        let page_id = self.alloc_id();
        let page_dict = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt:.4} {h_pt:.4}] /Resources << /XObject << {} >>{ext_gstate_entry} >> /Contents {content_id} 0 R >>",
            xobj_refs.join(" ")
        );
        self.write_raw_object(page_id, page_dict.as_bytes())?;
        self.page_ids.push((payload.page_index, page_id));
        Ok(())
    }

    fn write_outline_siblings(
        &mut self,
        nodes: &[OutlineNode],
        parent_id: u32,
        ordered_page_ids: &[u32],
    ) -> Result<(Option<u32>, Option<u32>, usize)> {
        if nodes.is_empty() {
            return Ok((None, None, 0));
        }
        let ids: Vec<u32> = (0..nodes.len()).map(|_| self.alloc_id()).collect();
        let mut total_visible = 0usize;

        for (i, node) in nodes.iter().enumerate() {
            let my_id = ids[i];
            let (first_child, last_child, desc_count) =
                self.write_outline_siblings(&node.children, my_id, ordered_page_ids)?;
            total_visible += 1 + desc_count;

            let target_page = ordered_page_ids[node
                .page_index
                .min(ordered_page_ids.len().saturating_sub(1))];
            let mut parts = vec![
                format!("/Title {}", format_pdf_string(&node.title)),
                format!("/Parent {parent_id} 0 R"),
                format!("/Dest [{target_page} 0 R /Fit]"),
            ];
            if i > 0 {
                parts.push(format!("/Prev {} 0 R", ids[i - 1]));
            }
            if i + 1 < ids.len() {
                parts.push(format!("/Next {} 0 R", ids[i + 1]));
            }
            if let (Some(fc), Some(lc)) = (first_child, last_child) {
                parts.push(format!("/First {fc} 0 R"));
                parts.push(format!("/Last {lc} 0 R"));
                parts.push(format!("/Count {desc_count}"));
            }
            let dict = format!("<< {} >>", parts.join(" "));
            self.write_raw_object(my_id, dict.as_bytes())?;
        }

        Ok((Some(ids[0]), ids.last().copied(), total_visible))
    }

    /// Finalize outlines, page tree, xref table, sync to disk, and atomically rename to target path.
    pub fn finish(mut self, toc_items: &[TocItem]) -> Result<usize> {
        self.page_ids.sort_by_key(|&(idx, _)| idx);
        let ordered_page_ids: Vec<u32> = self.page_ids.iter().map(|&(_, id)| id).collect();
        let kids: String = ordered_page_ids
            .iter()
            .map(|id| format!("{id} 0 R"))
            .collect::<Vec<_>>()
            .join(" ");
        let pages_dict = format!(
            "<< /Type /Pages /Count {} /Kids [{kids}] >>",
            ordered_page_ids.len()
        );
        self.write_raw_object(2, pages_dict.as_bytes())?;

        let mut bm_count = 0usize;
        let mut catalog_parts = vec!["/Type /Catalog".to_string(), "/Pages 2 0 R".to_string()];

        if !toc_items.is_empty() && !ordered_page_ids.is_empty() {
            let forest = build_outline_forest(toc_items);
            let outlines_id = self.alloc_id();
            let (first, last, count) =
                self.write_outline_siblings(&forest, outlines_id, &ordered_page_ids)?;
            if let (Some(f), Some(l)) = (first, last) {
                let outlines_dict =
                    format!("<< /Type /Outlines /First {f} 0 R /Last {l} 0 R /Count {count} >>");
                self.write_raw_object(outlines_id, outlines_dict.as_bytes())?;
                catalog_parts.push(format!("/Outlines {outlines_id} 0 R"));
                catalog_parts.push("/PageMode /UseOutlines".to_string());
                bm_count = toc_items.len();
            }
        }

        let catalog_dict = format!("<< {} >>", catalog_parts.join(" "));
        self.write_raw_object(1, catalog_dict.as_bytes())?;

        let xref_offset = self.pos;
        let total_objects = self.next_id;
        let mut xref = format!("xref\n0 {total_objects}\n0000000000 65535 f \n");
        for id in 1..total_objects {
            let off = self.offsets.get(&id).copied().unwrap_or(0);
            use std::fmt::Write as _;
            let _ = writeln!(xref, "{off:010} 00000 n ");
        }
        let trailer = format!(
            "{xref}trailer\n<< /Size {total_objects} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
        );
        self.write_bytes(trailer.as_bytes())?;

        if let Some(mut buf) = self.writer.take() {
            buf.flush()?;
            let file = buf
                .into_inner()
                .map_err(|e| CoreError::PdfBuild(format!("flush buffer: {}", e.error())))?;
            file.sync_data()?;
        }

        std::fs::rename(&self.tmp_path, &self.out_path)?;
        self.committed = true;
        Ok(bm_count)
    }
}

impl Drop for StreamingPdfWriter {
    fn drop(&mut self) {
        self.writer.take();
        if !self.committed && self.tmp_path.exists() {
            let _ = std::fs::remove_file(&self.tmp_path);
        }
    }
}

/// Assemble a clean, zero-font, zero-text, anti-copy PDF 1.5 with preserved multi-level outlines.
pub fn build_pdf_from_payloads(
    payloads: &[PagePayload],
    out_path: &Path,
    toc_items: &[TocItem],
) -> Result<usize> {
    let mut writer = StreamingPdfWriter::create(out_path, None)?;
    let mut sorted: Vec<&PagePayload> = payloads.iter().collect();
    sorted.sort_by_key(|p| p.page_index);
    for p in sorted {
        writer.write_page(p.clone())?;
    }
    writer.finish(toc_items)
}
