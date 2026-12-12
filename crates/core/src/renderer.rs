use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use lopdf::{Document as LoDocument, Object as LoObject, ObjectId as LoObjectId};
use pdfium_render::prelude::*;

use crate::config::{RgbBuf, TocItem};
use crate::error::{CoreError, Result};

static PDFIUM_SINGLETON: OnceLock<std::result::Result<Pdfium, String>> = OnceLock::new();
static PDFIUM_HINT: OnceLock<PathBuf> = OnceLock::new();
static PDFIUM_LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
pub const PDFIUM_LIB_NAME: &str = "libpdfium.dylib";
#[cfg(target_os = "windows")]
pub const PDFIUM_LIB_NAME: &str = "pdfium.dll";
#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
pub const PDFIUM_LIB_NAME: &str = "libpdfium.so";

/// Process-wide serialization lock for PDFium calls (document load / render / outline).
pub fn lock_pdfium() -> MutexGuard<'static, ()> {
    PDFIUM_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Inject a runtime library path hint (e.g. from Tauri `resource_dir()`) before PDFium initializes.
pub fn set_pdfium_hint(path: PathBuf) {
    let _ = PDFIUM_HINT.set(path);
}

/// Locate `libpdfium` across env override, runtime hint, bundled app resources, and dev fallbacks.
pub fn find_pdfium_library() -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("PDFIUM_LIB_PATH") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }

    if let Some(hint) = PDFIUM_HINT.get() {
        if hint.is_file() {
            return Some(hint.canonicalize().unwrap_or_else(|_| hint.clone()));
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidates = [
                dir.join(PDFIUM_LIB_NAME),
                dir.join("libs").join(PDFIUM_LIB_NAME),
                dir.join("resources").join("libs").join(PDFIUM_LIB_NAME),
                // macOS .app/Contents/MacOS/../Resources/resources/libs/libpdfium.dylib (Tauri v2 layout)
                dir.join("../Resources/resources/libs")
                    .join(PDFIUM_LIB_NAME),
                dir.join("../Resources/libs").join(PDFIUM_LIB_NAME),
                dir.join("../Resources").join(PDFIUM_LIB_NAME),
                // Linux AppImage / deb layout
                dir.join("../lib/minRasterPDF/resources/libs")
                    .join(PDFIUM_LIB_NAME),
            ];
            for c in &candidates {
                if c.is_file() {
                    return Some(c.canonicalize().unwrap_or_else(|_| c.clone()));
                }
            }
        }
    }

    // Workspace / developer local paths
    let dev_candidates = [
        PathBuf::from("src-tauri/resources/libs").join(PDFIUM_LIB_NAME),
        PathBuf::from("../src-tauri/resources/libs").join(PDFIUM_LIB_NAME),
        PathBuf::from("../../src-tauri/resources/libs").join(PDFIUM_LIB_NAME),
        PathBuf::from("/opt/homebrew/lib").join(PDFIUM_LIB_NAME),
        PathBuf::from("/usr/local/lib").join(PDFIUM_LIB_NAME),
    ];
    for c in &dev_candidates {
        if c.is_file() {
            return Some(c.canonicalize().unwrap_or_else(|_| c.clone()));
        }
    }
    None
}

pub fn get_pdfium() -> Result<&'static Pdfium> {
    let res = PDFIUM_SINGLETON.get_or_init(|| {
        if let Some(lib_path) = find_pdfium_library() {
            match Pdfium::bind_to_library(&lib_path) {
                Ok(bindings) => return Ok(Pdfium::new(bindings)),
                Err(e) => return Err(format!("{}: {e}", lib_path.display())),
            }
        }
        match Pdfium::bind_to_system_library() {
            Ok(bindings) => Ok(Pdfium::new(bindings)),
            Err(e) => Err(format!(
                "Could not find {PDFIUM_LIB_NAME}. Run scripts/fetch-pdfium.sh or set PDFIUM_LIB_PATH. ({e})"
            )),
        }
    });
    match res {
        Ok(p) => Ok(p),
        Err(msg) => Err(CoreError::PdfiumNotFound(msg.clone())),
    }
}

pub fn create_pdfium() -> Result<&'static Pdfium> {
    get_pdfium()
}

pub fn load_pdf_checked<'a>(
    pdfium: &'a Pdfium,
    path: &Path,
    password: Option<&str>,
) -> Result<PdfDocument<'a>> {
    match pdfium.load_pdf_from_file(path, password) {
        Ok(doc) => Ok(doc),
        Err(PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)) => {
            Err(CoreError::PasswordRequired(path.display().to_string()))
        }
        Err(e) => Err(CoreError::Pdfium(format!("{e}"))),
    }
}

#[derive(Debug, Clone)]
pub struct PdfMetaInfo {
    pub page_count: usize,
    pub bookmark_count: usize,
    pub sample_landscape_ratio: f32,
    pub is_vector_source: bool,
    pub toc: Vec<TocItem>,
}

pub fn inspect_pdf_meta(pdfium: &Pdfium, path: &Path) -> Result<PdfMetaInfo> {
    inspect_pdf_meta_with_password(pdfium, path, None)
}

pub fn inspect_pdf_meta_with_password(
    pdfium: &Pdfium,
    path: &Path,
    password: Option<&str>,
) -> Result<PdfMetaInfo> {
    let doc = load_pdf_checked(pdfium, path, password)?;
    let pages = doc.pages();
    let page_count = pages.len() as usize;
    let toc = extract_toc_with_fallback(&doc, path, password);

    let step = (page_count / 15).max(1);
    let mut checked = 0usize;
    let mut landscape = 0usize;
    for idx in (0..page_count).step_by(step).take(15) {
        if let Ok(page) = pages.get(idx as PdfPageIndex) {
            checked += 1;
            if page.width().value > page.height().value * 1.15 {
                landscape += 1;
            }
        }
    }
    let ratio = if checked > 0 {
        landscape as f32 / checked as f32
    } else {
        0.0
    };

    // Detect whether source PDF is native vector text (>= 20 non-whitespace chars across first 5 pages).
    let mut sampled_chars = 0usize;
    for idx in 0..page_count.min(5) {
        if let Ok(page) = pages.get(idx as PdfPageIndex) {
            if let Ok(txt) = page.text() {
                sampled_chars += txt.all().chars().filter(|c| !c.is_whitespace()).count();
                if sampled_chars >= 20 {
                    break;
                }
            }
        }
    }

    Ok(PdfMetaInfo {
        page_count,
        bookmark_count: toc.len(),
        sample_landscape_ratio: ratio,
        is_vector_source: sampled_chars >= 20,
        toc,
    })
}

/// Render a page to tightly packed RGB24 + original `(width_pt, height_pt)`,
/// enforcing an edge pixel upper bound to prevent OOM on giant engineering sheets.
pub fn render_page_rgb_bounded(
    doc: &PdfDocument<'_>,
    page_idx: usize,
    dpi: u32,
    max_edge_px: u32,
) -> Result<(RgbBuf, f32, f32)> {
    let page = doc
        .pages()
        .get(page_idx as PdfPageIndex)
        .map_err(|e| CoreError::Pdfium(format!("page {}: {e}", page_idx + 1)))?;

    let w_pt = page.width().value.max(1.0);
    let h_pt = page.height().value.max(1.0);
    let mut scale = dpi as f32 / 72.0;

    if max_edge_px > 0 {
        let max_pt = w_pt.max(h_pt);
        let scaled_max = max_pt * scale;
        if scaled_max > max_edge_px as f32 {
            scale = (max_edge_px as f32) / max_pt;
        }
    }

    let cfg = PdfRenderConfig::new()
        .scale_page_by_factor(scale)
        .set_format(PdfBitmapFormat::BGRA)
        .set_reverse_byte_order(true)
        .clear_before_rendering(true)
        .set_clear_color(PdfColor::WHITE)
        .render_form_data(true)
        .render_annotations(true);

    let bitmap = page
        .render_with_config(&cfg)
        .map_err(|e| CoreError::Pdfium(format!("render page {}: {e}", page_idx + 1)))?;

    let bw = bitmap.width() as u32;
    let bh = bitmap.height() as u32;
    let rgba = bitmap.as_rgba_bytes();
    let mut rgb = Vec::with_capacity((bw as usize) * (bh as usize) * 3);
    for px in rgba.chunks_exact(4) {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    Ok((RgbBuf::new(bw, bh, rgb), w_pt, h_pt))
}

/// Render a page with the default 4800px safety ceiling.
pub fn render_page_rgb(
    doc: &PdfDocument<'_>,
    page_idx: usize,
    dpi: u32,
) -> Result<(RgbBuf, f32, f32)> {
    render_page_rgb_bounded(doc, page_idx, dpi, 4800)
}

fn walk_bookmark_tree(
    node_opt: Option<PdfBookmark<'_>>,
    level: usize,
    page_count: usize,
    out: &mut Vec<TocItem>,
) {
    let mut cur = node_opt;
    while let Some(bm) = cur {
        let title = bm.title().unwrap_or_default().trim().to_string();
        let page_idx = bm
            .destination()
            .and_then(|d| d.page_index().ok())
            .or_else(|| {
                bm.action().and_then(|act| match act {
                    PdfAction::LocalDestination(g) => {
                        g.destination().ok().and_then(|d| d.page_index().ok())
                    }
                    _ => None,
                })
            })
            .map(|p| (p as usize).min(page_count.saturating_sub(1)))
            .unwrap_or(0);

        if !title.is_empty() {
            out.push(TocItem {
                level,
                title,
                page_index: page_idx,
            });
        }

        if let Some(child) = bm.first_child() {
            walk_bookmark_tree(Some(child), level + 1, page_count, out);
        }
        cur = bm.next_sibling();
    }
}

pub fn extract_toc_from_doc(doc: &PdfDocument<'_>) -> Vec<TocItem> {
    let page_count = doc.pages().len() as usize;
    let mut out = Vec::new();
    if page_count == 0 {
        return out;
    }
    walk_bookmark_tree(doc.bookmarks().root(), 1, page_count, &mut out);
    out
}

fn decode_lo_pdf_string(obj: &LoObject) -> Option<String> {
    let bytes = match obj {
        LoObject::String(b, _) => b,
        _ => return None,
    };
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&u16s).ok()
    } else {
        Some(String::from_utf8_lossy(bytes).to_string())
    }
}

fn collect_named_dests(
    doc: &LoDocument,
    node: &LoObject,
    page_id_map: &HashMap<LoObjectId, usize>,
    out: &mut HashMap<Vec<u8>, usize>,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    let dict = match node {
        LoObject::Reference(id) => match doc.get_dictionary(*id) {
            Ok(d) => d,
            Err(_) => return,
        },
        LoObject::Dictionary(d) => d,
        _ => return,
    };

    if let Ok(LoObject::Array(names)) = dict.get(b"Names") {
        for pair in names.chunks_exact(2) {
            if let LoObject::String(key, _) = &pair[0] {
                if let Some(pidx) = resolve_dest_page_index(doc, &pair[1], page_id_map, out, 0) {
                    out.insert(key.clone(), pidx);
                }
            }
        }
    }
    if let Ok(LoObject::Array(kids)) = dict.get(b"Kids") {
        for kid in kids {
            collect_named_dests(doc, kid, page_id_map, out, depth + 1);
        }
    }
}

fn resolve_dest_page_index(
    doc: &LoDocument,
    obj: &LoObject,
    page_id_map: &HashMap<LoObjectId, usize>,
    named_dests: &HashMap<Vec<u8>, usize>,
    depth: usize,
) -> Option<usize> {
    if depth > 8 {
        return None;
    }
    match obj {
        LoObject::Reference(id) => {
            if let Ok(target) = doc.get_object(*id) {
                resolve_dest_page_index(doc, target, page_id_map, named_dests, depth + 1)
            } else {
                None
            }
        }
        LoObject::Array(arr) => {
            if let Some(LoObject::Reference(page_id)) = arr.first() {
                page_id_map.get(page_id).copied()
            } else {
                None
            }
        }
        LoObject::Dictionary(d) => {
            if let Ok(dest) = d.get(b"D") {
                resolve_dest_page_index(doc, dest, page_id_map, named_dests, depth + 1)
            } else {
                None
            }
        }
        LoObject::String(name, _) | LoObject::Name(name) => named_dests.get(name).copied(),
        _ => None,
    }
}

fn collect_lopdf_outline_pages(
    doc: &LoDocument,
    first_id: LoObjectId,
    page_id_map: &HashMap<LoObjectId, usize>,
    named_dests: &HashMap<Vec<u8>, usize>,
    title_to_page: &mut HashMap<String, usize>,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    let mut cur = Some(first_id);
    let mut guard = 0usize;
    while let Some(id) = cur {
        guard += 1;
        if guard > 5000 {
            break;
        }
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        if let Some(title) = dict.get(b"Title").ok().and_then(decode_lo_pdf_string) {
            let trimmed = title.trim().to_string();
            if !trimmed.is_empty() {
                let resolved = dict
                    .get(b"Dest")
                    .ok()
                    .and_then(|d| resolve_dest_page_index(doc, d, page_id_map, named_dests, 0))
                    .or_else(|| {
                        dict.get(b"A")
                            .ok()
                            .and_then(|a| match a {
                                LoObject::Reference(aid) => doc.get_dictionary(*aid).ok(),
                                LoObject::Dictionary(ad) => Some(ad),
                                _ => None,
                            })
                            .and_then(|ad| ad.get(b"D").ok())
                            .and_then(|d| {
                                resolve_dest_page_index(doc, d, page_id_map, named_dests, 0)
                            })
                    });
                if let Some(pidx) = resolved {
                    title_to_page.entry(trimmed).or_insert(pidx);
                }
            }
        }
        if let Ok(LoObject::Reference(child)) = dict.get(b"First") {
            collect_lopdf_outline_pages(
                doc,
                *child,
                page_id_map,
                named_dests,
                title_to_page,
                depth + 1,
            );
        }
        cur = match dict.get(b"Next") {
            Ok(LoObject::Reference(next_id)) => Some(*next_id),
            _ => None,
        };
    }
}

/// Extract bookmarks via PDFium, enriching any unresolved NamedDestination items using `lopdf`.
pub fn extract_toc_with_fallback(
    doc: &PdfDocument<'_>,
    path: &Path,
    password: Option<&str>,
) -> Vec<TocItem> {
    let mut toc = extract_toc_from_doc(doc);
    let page_count = doc.pages().len() as usize;
    if toc.len() <= 1 || page_count <= 1 || password.is_some() {
        return toc;
    }

    let zero_count = toc.iter().filter(|t| t.page_index == 0).count();
    if zero_count <= 1 && zero_count * 2 <= toc.len() {
        return toc;
    }

    let Ok(lo) = LoDocument::load(path) else {
        return toc;
    };
    let page_id_map: HashMap<LoObjectId, usize> = lo
        .get_pages()
        .into_iter()
        .map(|(pnum, id)| (id, (pnum as usize).saturating_sub(1)))
        .collect();

    let mut named_dests = HashMap::new();
    if let Ok(catalog) = lo.catalog() {
        if let Ok(names_obj) = catalog.get(b"Names") {
            let names_dict = match names_obj {
                LoObject::Reference(id) => lo.get_dictionary(*id).ok(),
                LoObject::Dictionary(d) => Some(d),
                _ => None,
            };
            if let Some(nd) = names_dict {
                if let Ok(dests_obj) = nd.get(b"Dests") {
                    collect_named_dests(&lo, dests_obj, &page_id_map, &mut named_dests, 0);
                }
            }
        }
        if let Ok(outlines_ref) = catalog.get(b"Outlines") {
            let outlines_dict = match outlines_ref {
                LoObject::Reference(id) => lo.get_dictionary(*id).ok(),
                LoObject::Dictionary(d) => Some(d),
                _ => None,
            };
            if let Some(od) = outlines_dict {
                if let Ok(LoObject::Reference(first_id)) = od.get(b"First") {
                    let mut title_to_page = HashMap::new();
                    collect_lopdf_outline_pages(
                        &lo,
                        *first_id,
                        &page_id_map,
                        &named_dests,
                        &mut title_to_page,
                        0,
                    );
                    for item in &mut toc {
                        if item.page_index == 0 {
                            if let Some(&pidx) = title_to_page.get(&item.title) {
                                item.page_index = pidx.min(page_count.saturating_sub(1));
                            }
                        }
                    }
                }
            }
        }
    }

    toc
}
