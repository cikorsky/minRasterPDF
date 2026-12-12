use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rayon::prelude::*;
use serde::Serialize;

use crate::adaptive::{encode_adaptive_page, AdaptivePageEncoded, AdaptiveStream};
use crate::classifier::{classify_doc_page, resolve_document_mode, DocPageClass, ResolvedMode};
use crate::config::{CompressConfig, RgbBuf};
use crate::encoders::{encode_jpeg, Subsampling};
use crate::error::{CoreError, Result};
use crate::morph::resize_rgb;
use crate::mrc::encode_mrc_page;
use crate::pdf_builder::{build_pdf_from_payloads, PageBody, PagePayload, RouteKind};
use crate::renderer::{create_pdfium, extract_toc_from_doc, inspect_pdf_meta, render_page_rgb};
use crate::watermark::apply_watermark;

#[derive(Debug, Clone, Serialize)]
pub struct ProgressEvent {
    pub completed: usize,
    pub total: usize,
    pub page_number: usize,
    pub route: String,
    pub page_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompressionSummary {
    pub input_pdf: String,
    pub output_pdf: String,
    pub raster_pdf: Option<String>,
    pub resolved_mode: String,
    pub preset: String,
    pub pages_processed: usize,
    pub orig_bytes: u64,
    pub raster_bytes: Option<u64>,
    pub output_bytes: u64,
    pub bookmarks_preserved: usize,
    pub route_counts: BTreeMap<String, usize>,
    pub elapsed_sec: f64,
}

struct RenderedTask {
    page_index: usize,
    width_pt: f32,
    height_pt: f32,
    rgb: RgbBuf,
}

fn validate_io_paths(input_pdf: &Path, output_pdf: &Path) -> Result<()> {
    if !input_pdf.is_file() {
        return Err(CoreError::InvalidPath(format!(
            "Source PDF not found: {}",
            input_pdf.display()
        )));
    }
    let ext = input_pdf
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "pdf" {
        return Err(CoreError::InvalidPath(format!(
            "Expected .pdf file: {}",
            input_pdf.display()
        )));
    }

    let in_canon = input_pdf
        .canonicalize()
        .unwrap_or_else(|_| input_pdf.to_path_buf());
    let out_abs = if output_pdf.is_absolute() {
        output_pdf.to_path_buf()
    } else {
        std::env::current_dir()?.join(output_pdf)
    };
    let out_canon = out_abs.canonicalize().unwrap_or(out_abs);
    if in_canon == out_canon {
        return Err(CoreError::UnsafeOutputPath(
            output_pdf.display().to_string(),
        ));
    }
    Ok(())
}

fn make_raster_payload(
    page_idx: usize,
    w_pt: f32,
    h_pt: f32,
    rgb: &RgbBuf,
    src_dpi: u32,
    raster_dpi: u32,
) -> Result<PagePayload> {
    let r_img = if src_dpi != raster_dpi {
        let scale = raster_dpi as f32 / src_dpi as f32;
        let rw = ((rgb.width as f32 * scale).round() as u32).max(8);
        let rh = ((rgb.height as f32 * scale).round() as u32).max(8);
        resize_rgb(rgb, rw, rh)
    } else {
        rgb.clone()
    };
    let jpg = encode_jpeg(&r_img, 90, Subsampling::Yuv444)?;
    Ok(PagePayload {
        page_index: page_idx,
        width_pt: w_pt,
        height_pt: h_pt,
        route: RouteKind::AdaptivePpt,
        body: PageBody::Adaptive(AdaptivePageEncoded {
            width: r_img.width,
            height: r_img.height,
            ssim: 95.0,
            detail: "raster(q=90,4:4:4)".into(),
            stream: AdaptiveStream::Jpeg(crate::encoders::JpegResult {
                data: jpg,
                quality: 90,
                subsampling: Subsampling::Yuv444,
                ssim: 95.0,
            }),
        }),
    })
}

fn process_rendered_page(
    task: RenderedTask,
    resolved_mode: ResolvedMode,
    cfg: &CompressConfig,
) -> Result<(PagePayload, Option<PagePayload>)> {
    let profile = cfg.preset.profile();
    let mut rgb = task.rgb;
    if let Some(wm) = &cfg.watermark {
        apply_watermark(&mut rgb, wm);
    }

    let render_dpi = match resolved_mode {
        ResolvedMode::DocMrc => profile.mask_dpi,
        ResolvedMode::PptAdaptive => profile.ppt_dpi,
    };

    let raster_payload = if cfg.save_raster.is_some() {
        Some(make_raster_payload(
            task.page_index,
            task.width_pt,
            task.height_pt,
            &rgb,
            render_dpi,
            cfg.raster_dpi,
        )?)
    } else {
        None
    };

    let compressed = match resolved_mode {
        ResolvedMode::DocMrc => {
            let analysis = classify_doc_page(&rgb);
            match analysis.page_class {
                DocPageClass::AdaptivePhoto => {
                    let fb_scale = profile.fallback_dpi as f32 / render_dpi as f32;
                    let fb_w = ((rgb.width as f32 * fb_scale).round() as u32).max(16);
                    let fb_h = ((rgb.height as f32 * fb_scale).round() as u32).max(16);
                    let fb_rgb = resize_rgb(&rgb, fb_w, fb_h);
                    let adp = encode_adaptive_page(&fb_rgb, profile.fallback_ssim, cfg, false)?;
                    PagePayload {
                        page_index: task.page_index,
                        width_pt: task.width_pt,
                        height_pt: task.height_pt,
                        route: RouteKind::AdaptivePhoto,
                        body: PageBody::Adaptive(adp),
                    }
                }
                DocPageClass::MrcBwOnly | DocPageClass::MrcColor => {
                    let mrc = encode_mrc_page(&rgb, analysis, cfg)?;
                    if mrc.total_bytes() > 180 * 1024 {
                        let fb_scale = profile.fallback_dpi as f32 / render_dpi as f32;
                        let fb_w = ((rgb.width as f32 * fb_scale).round() as u32).max(16);
                        let fb_h = ((rgb.height as f32 * fb_scale).round() as u32).max(16);
                        let fb_rgb = resize_rgb(&rgb, fb_w, fb_h);
                        let adp = encode_adaptive_page(&fb_rgb, profile.fallback_ssim, cfg, false)?;
                        if adp.total_bytes() < mrc.total_bytes() {
                            return Ok((
                                PagePayload {
                                    page_index: task.page_index,
                                    width_pt: task.width_pt,
                                    height_pt: task.height_pt,
                                    route: RouteKind::AdaptiveFuse,
                                    body: PageBody::Adaptive(adp),
                                },
                                raster_payload,
                            ));
                        }
                    }
                    let rk = if analysis.page_class == DocPageClass::MrcBwOnly {
                        RouteKind::MrcBwOnly
                    } else {
                        RouteKind::MrcColor
                    };
                    PagePayload {
                        page_index: task.page_index,
                        width_pt: task.width_pt,
                        height_pt: task.height_pt,
                        route: rk,
                        body: PageBody::Mrc(mrc),
                    }
                }
            }
        }
        ResolvedMode::PptAdaptive => {
            let adp = encode_adaptive_page(&rgb, profile.ppt_ssim, cfg, false)?;
            PagePayload {
                page_index: task.page_index,
                width_pt: task.width_pt,
                height_pt: task.height_pt,
                route: RouteKind::AdaptivePpt,
                body: PageBody::Adaptive(adp),
            }
        }
    };

    Ok((compressed, raster_payload))
}

/// Compress a PDF using single-threaded batched PDFium rendering + Rayon parallel encoding.
pub fn compress_pdf<F>(
    input_pdf: &Path,
    output_pdf: &Path,
    cfg: &CompressConfig,
    page_indices: Option<&[usize]>,
    cancel_flag: Option<Arc<AtomicBool>>,
    mut on_progress: F,
) -> Result<CompressionSummary>
where
    F: FnMut(ProgressEvent),
{
    validate_io_paths(input_pdf, output_pdf)?;
    let t0 = Instant::now();
    let pdfium = create_pdfium()?;
    let meta = inspect_pdf_meta(pdfium, input_pdf)?;
    let resolved_mode = resolve_document_mode(cfg.mode, meta.sample_landscape_ratio);

    let doc = pdfium
        .load_pdf_from_file(input_pdf, None)
        .map_err(|e| CoreError::Pdfium(format!("{e}")))?;

    let indices: Vec<usize> = match page_indices {
        Some(list) => list
            .iter()
            .copied()
            .filter(|&i| i < meta.page_count)
            .collect(),
        None => (0..meta.page_count).collect(),
    };
    let total = indices.len();

    let toc_items = if cfg.keep_bookmarks && total == meta.page_count {
        extract_toc_from_doc(&doc)
    } else {
        Vec::new()
    };

    let render_dpi = match resolved_mode {
        ResolvedMode::DocMrc => cfg.preset.profile().mask_dpi,
        ResolvedMode::PptAdaptive => cfg.preset.profile().ppt_dpi,
    };

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(cfg.workers.max(1))
        .build()
        .map_err(|e| CoreError::Encode(format!("rayon pool: {e}")))?;

    let batch_size = (cfg.workers.max(1) * 2).max(4);
    let mut payloads = Vec::with_capacity(total);
    let mut raster_payloads = Vec::new();
    let mut route_counts: BTreeMap<String, usize> = BTreeMap::new();

    for chunk in indices.chunks(batch_size) {
        if let Some(flag) = &cancel_flag {
            if flag.load(Ordering::Relaxed) {
                return Err(CoreError::Cancelled);
            }
        }

        // 1. Render batch sequentially on PDFium thread (keeps PDFium 100% thread-safe and memory bounded)
        let mut rendered = Vec::with_capacity(chunk.len());
        for &p_idx in chunk {
            let (rgb, w_pt, h_pt) = render_page_rgb(&doc, p_idx, render_dpi)?;
            rendered.push(RenderedTask {
                page_index: p_idx,
                width_pt: w_pt,
                height_pt: h_pt,
                rgb,
            });
        }

        // 2. Encode batch in parallel across Rayon workers
        let encoded_batch: Vec<Result<(PagePayload, Option<PagePayload>)>> = pool.install(|| {
            rendered
                .into_par_iter()
                .map(|task| process_rendered_page(task, resolved_mode, cfg))
                .collect()
        });

        for item in encoded_batch {
            let (comp_p, rast_p) = item?;
            let page_num = comp_p.page_index + 1;
            let route_lbl = comp_p.route.label().to_string();
            let p_bytes = comp_p.total_bytes();
            *route_counts.entry(route_lbl.clone()).or_insert(0) += 1;
            payloads.push(comp_p);
            if let Some(rp) = rast_p {
                raster_payloads.push(rp);
            }
            on_progress(ProgressEvent {
                completed: payloads.len(),
                total,
                page_number: page_num,
                route: route_lbl,
                page_bytes: p_bytes,
            });
        }
    }

    drop(doc);

    if let Some(flag) = &cancel_flag {
        if flag.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
    }

    let bm_count = build_pdf_from_payloads(&payloads, output_pdf, &toc_items)?;

    let mut raster_bytes = None;
    if let Some(r_path) = &cfg.save_raster {
        build_pdf_from_payloads(&raster_payloads, r_path, &toc_items)?;
        raster_bytes = Some(std::fs::metadata(r_path)?.len());
    }

    let orig_bytes = std::fs::metadata(input_pdf)?.len();
    let output_bytes = std::fs::metadata(output_pdf)?.len();

    Ok(CompressionSummary {
        input_pdf: input_pdf.display().to_string(),
        output_pdf: output_pdf.display().to_string(),
        raster_pdf: cfg.save_raster.as_ref().map(|p| p.display().to_string()),
        resolved_mode: match resolved_mode {
            ResolvedMode::DocMrc => "doc-mrc".to_string(),
            ResolvedMode::PptAdaptive => "ppt-adaptive".to_string(),
        },
        preset: format!("{:?}", cfg.preset).to_lowercase(),
        pages_processed: payloads.len(),
        orig_bytes,
        raster_bytes,
        output_bytes,
        bookmarks_preserved: bm_count,
        route_counts,
        elapsed_sec: t0.elapsed().as_secs_f64(),
    })
}

/// Convert an original PDF into a standard high-resolution image-only PDF.
pub fn rasterize_pdf(
    input_pdf: &Path,
    output_pdf: &Path,
    dpi: u32,
    quality: u8,
    watermark: Option<&str>,
    keep_bookmarks: bool,
) -> Result<(usize, u64)> {
    validate_io_paths(input_pdf, output_pdf)?;
    let pdfium = create_pdfium()?;
    let doc = pdfium
        .load_pdf_from_file(input_pdf, None)
        .map_err(|e| CoreError::Pdfium(format!("{e}")))?;
    let n = doc.pages().len() as usize;
    let toc = if keep_bookmarks {
        extract_toc_from_doc(&doc)
    } else {
        Vec::new()
    };

    let mut payloads = Vec::with_capacity(n);
    for idx in 0..n {
        let (mut rgb, w_pt, h_pt) = render_page_rgb(&doc, idx, dpi)?;
        if let Some(wm) = watermark {
            apply_watermark(&mut rgb, wm);
        }
        let jpg = encode_jpeg(&rgb, quality, Subsampling::Yuv444)?;
        payloads.push(PagePayload {
            page_index: idx,
            width_pt: w_pt,
            height_pt: h_pt,
            route: RouteKind::AdaptivePpt,
            body: PageBody::Adaptive(AdaptivePageEncoded {
                width: rgb.width,
                height: rgb.height,
                ssim: 95.0,
                detail: format!("raster(q={quality},4:4:4)"),
                stream: AdaptiveStream::Jpeg(crate::encoders::JpegResult {
                    data: jpg,
                    quality,
                    subsampling: Subsampling::Yuv444,
                    ssim: 95.0,
                }),
            }),
        });
    }
    build_pdf_from_payloads(&payloads, output_pdf, &toc)?;
    Ok((n, std::fs::metadata(output_pdf)?.len()))
}

/// Suggest output path next to input PDF (`foo.pdf` -> `foo_minraster.pdf`).
pub fn default_output_path(input: &Path, out_dir: Option<&Path>) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let fname = format!("{stem}_minraster.pdf");
    match out_dir {
        Some(d) => d.join(fname),
        None => input.with_file_name(fname),
    }
}
