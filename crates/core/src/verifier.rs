use std::io::Cursor;
use std::path::Path;

use image::{ImageFormat, RgbImage};
use lopdf::{Document, Object};
use serde::Serialize;

use crate::config::RgbBuf;
use crate::encoders::compute_ssimulacra2;
use crate::error::{CoreError, Result};
use crate::morph::resize_rgb;
use crate::renderer::{create_pdfium, extract_toc_from_doc, render_page_rgb};

#[derive(Debug, Clone, Serialize)]
pub struct PageVerifyResult {
    pub page_1based: usize,
    pub ssim2: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    pub orig_bytes: u64,
    pub comp_bytes: u64,
    pub orig_pages: usize,
    pub comp_pages: usize,
    pub orig_bookmarks: usize,
    pub comp_bookmarks: usize,
    pub font_objects_count: usize,
    pub extracted_text_chars: usize,
    pub page_results: Vec<PageVerifyResult>,
}

/// Verify anti-copy protection (zero fonts, zero extractable text), bookmarks, and SSIMULACRA2.
pub fn verify_compressed_pdf(
    orig_pdf: &Path,
    comp_pdf: &Path,
    sample_pages_1based: Option<&[usize]>,
    compare_dpi: u32,
) -> Result<VerifyReport> {
    // 1. Structural anti-copy check via lopdf + PDFium text page inspection
    let lopdf_doc = Document::load(comp_pdf)
        .map_err(|e| CoreError::PdfBuild(format!("load compressed pdf: {e}")))?;

    let mut font_objects = 0usize;
    for obj in lopdf_doc.objects.values() {
        if let Object::Dictionary(d) = obj {
            if let Ok(t) = d.get(b"Type").and_then(|o| o.as_name()) {
                if t == b"Font" {
                    font_objects += 1;
                }
            }
        }
    }

    let pdfium = create_pdfium()?;
    let orig_doc = pdfium
        .load_pdf_from_file(orig_pdf, None)
        .map_err(|e| CoreError::Pdfium(format!("{e}")))?;
    let comp_doc = pdfium
        .load_pdf_from_file(comp_pdf, None)
        .map_err(|e| CoreError::Pdfium(format!("{e}")))?;

    let orig_pages = orig_doc.pages().len() as usize;
    let comp_pages = comp_doc.pages().len() as usize;
    let orig_bookmarks = extract_toc_from_doc(&orig_doc).len();
    let comp_bookmarks = extract_toc_from_doc(&comp_doc).len();

    let mut extracted_text_chars = 0usize;
    for i in 0..comp_pages {
        if let Ok(page) = comp_doc.pages().get(i as i32) {
            if let Ok(txt) = page.text() {
                extracted_text_chars += txt.all().chars().filter(|c| !c.is_whitespace()).count();
            }
        }
    }

    let pages: Vec<usize> = match sample_pages_1based {
        Some(p) => p
            .iter()
            .copied()
            .filter(|&x| x >= 1 && x <= comp_pages)
            .collect(),
        None => {
            if comp_pages <= 6 {
                (1..=comp_pages).collect()
            } else {
                let mut v = Vec::new();
                for k in 0..6 {
                    let p = 1 + (k * (comp_pages - 1)) / 5;
                    if !v.contains(&p) {
                        v.push(p);
                    }
                }
                v
            }
        }
    };

    let mut page_results = Vec::with_capacity(pages.len());
    for p1 in pages {
        let idx = p1 - 1;
        if idx >= orig_pages || idx >= comp_pages {
            continue;
        }
        let (orig_rgb, _, _) = render_page_rgb(&orig_doc, idx, compare_dpi)?;
        let (mut comp_rgb, _, _) = render_page_rgb(&comp_doc, idx, compare_dpi)?;
        if comp_rgb.width != orig_rgb.width || comp_rgb.height != orig_rgb.height {
            comp_rgb = resize_rgb(&comp_rgb, orig_rgb.width, orig_rgb.height);
        }
        let ssim2 = compute_ssimulacra2(&orig_rgb, &comp_rgb)?;
        page_results.push(PageVerifyResult {
            page_1based: p1,
            ssim2,
        });
    }

    Ok(VerifyReport {
        orig_bytes: std::fs::metadata(orig_pdf)?.len(),
        comp_bytes: std::fs::metadata(comp_pdf)?.len(),
        orig_pages,
        comp_pages,
        orig_bookmarks,
        comp_bookmarks,
        font_objects_count: font_objects,
        extracted_text_chars,
        page_results,
    })
}

fn rgb_to_png_bytes(rgb: &RgbBuf) -> Result<Vec<u8>> {
    let img = RgbImage::from_raw(rgb.width, rgb.height, rgb.data.clone())
        .ok_or_else(|| CoreError::Encode("preview image size mismatch".into()))?;
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .map_err(|e| CoreError::Encode(format!("encode png: {e}")))?;
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
pub struct ComparePreviewPair {
    pub page_1based: usize,
    pub total_pages: usize,
    pub width: u32,
    pub height: u32,
    pub ssim2: f64,
    pub orig_png: Vec<u8>,
    pub comp_png: Vec<u8>,
}

/// Render a matching pair of PNGs for interactive 1:1 split comparison in the desktop UI.
pub fn render_compare_pair(
    orig_pdf: &Path,
    comp_pdf: &Path,
    page_1based: usize,
    preview_dpi: u32,
) -> Result<ComparePreviewPair> {
    let pdfium = create_pdfium()?;
    let orig_doc = pdfium
        .load_pdf_from_file(orig_pdf, None)
        .map_err(|e| CoreError::Pdfium(format!("{e}")))?;
    let comp_doc = pdfium
        .load_pdf_from_file(comp_pdf, None)
        .map_err(|e| CoreError::Pdfium(format!("{e}")))?;

    let total_pages = comp_doc.pages().len() as usize;
    if total_pages == 0 {
        return Err(CoreError::Pdfium("Compressed PDF has 0 pages".into()));
    }
    let clamped = page_1based.clamp(1, total_pages);
    let idx = clamped - 1;

    let (orig_rgb, _, _) = render_page_rgb(&orig_doc, idx, preview_dpi)?;
    let (mut comp_rgb, _, _) = render_page_rgb(&comp_doc, idx, preview_dpi)?;
    if comp_rgb.width != orig_rgb.width || comp_rgb.height != orig_rgb.height {
        comp_rgb = resize_rgb(&comp_rgb, orig_rgb.width, orig_rgb.height);
    }

    let ssim2 = compute_ssimulacra2(&orig_rgb, &comp_rgb)?;
    let orig_png = rgb_to_png_bytes(&orig_rgb)?;
    let comp_png = rgb_to_png_bytes(&comp_rgb)?;

    Ok(ComparePreviewPair {
        page_1based: clamped,
        total_pages,
        width: orig_rgb.width,
        height: orig_rgb.height,
        ssim2,
        orig_png,
        comp_png,
    })
}
