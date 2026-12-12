use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pdfium_render::prelude::*;

use crate::config::{RgbBuf, TocItem};
use crate::error::{CoreError, Result};

static PDFIUM_SINGLETON: OnceLock<std::result::Result<Pdfium, String>> = OnceLock::new();
static PDFIUM_HINT: OnceLock<PathBuf> = OnceLock::new();

#[cfg(target_os = "macos")]
pub const PDFIUM_LIB_NAME: &str = "libpdfium.dylib";
#[cfg(target_os = "windows")]
pub const PDFIUM_LIB_NAME: &str = "pdfium.dll";
#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
pub const PDFIUM_LIB_NAME: &str = "libpdfium.so";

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

#[derive(Debug, Clone)]
pub struct PdfMetaInfo {
    pub page_count: usize,
    pub bookmark_count: usize,
    pub sample_landscape_ratio: f32,
}

pub fn inspect_pdf_meta(pdfium: &Pdfium, path: &Path) -> Result<PdfMetaInfo> {
    let doc = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|e| CoreError::Pdfium(format!("{e}")))?;
    let pages = doc.pages();
    let page_count = pages.len() as usize;
    let toc = extract_toc_from_doc(&doc);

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
    Ok(PdfMetaInfo {
        page_count,
        bookmark_count: toc.len(),
        sample_landscape_ratio: ratio,
    })
}

/// Render a page to tightly packed RGB24 + original `(width_pt, height_pt)`.
/// Explicitly enables form fields and annotations so electronic stamps/seals never vanish.
pub fn render_page_rgb(
    doc: &PdfDocument<'_>,
    page_idx: usize,
    dpi: u32,
) -> Result<(RgbBuf, f32, f32)> {
    let page = doc
        .pages()
        .get(page_idx as PdfPageIndex)
        .map_err(|e| CoreError::Pdfium(format!("page {}: {e}", page_idx + 1)))?;

    let w_pt = page.width().value;
    let h_pt = page.height().value;
    let scale = dpi as f32 / 72.0;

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
