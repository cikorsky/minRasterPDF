use std::collections::HashSet;

use crate::config::{ModeType, RgbBuf};
use crate::morph::{
    box_filter_f32, keep_large_components_8, morph_open_u8, resize_rgb, rgb_to_gray,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedMode {
    DocMrc,
    PptAdaptive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocPageClass {
    MrcBwOnly,
    MrcColor,
    AdaptivePhoto,
}

#[derive(Debug, Clone, Copy)]
pub struct DocPageAnalysis {
    pub page_class: DocPageClass,
    pub white_ratio: f32,
    pub photo_ratio: f32,
    pub has_color: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PptPageFeatures {
    pub try_indexed: bool,
    pub try_444: bool,
    pub edge_density: f32,
    pub color_text_ratio: f32,
    pub approx_colors: usize,
}

pub fn resolve_document_mode(mode: ModeType, sample_landscape_ratio: f32) -> ResolvedMode {
    match mode {
        ModeType::DocMrc => ResolvedMode::DocMrc,
        ModeType::PptAdaptive => ResolvedMode::PptAdaptive,
        ModeType::Auto => {
            if sample_landscape_ratio >= 0.5 {
                ResolvedMode::PptAdaptive
            } else {
                ResolvedMode::DocMrc
            }
        }
    }
}

/// Detect continuous-tone photo / dense artwork regions on a ~600px-wide RGB image.
pub fn detect_photo_regions(rgb_small: &RgbBuf) -> Vec<bool> {
    let w = rgb_small.width as usize;
    let h = rgb_small.height as usize;
    let n = w * h;
    let gray = rgb_to_gray(rgb_small);

    let mut non_white = vec![0u8; n];
    let mut sat = vec![0i16; n];
    for (i, px) in rgb_small.data.chunks_exact(3).enumerate() {
        let min_c = px[0].min(px[1]).min(px[2]);
        let max_c = px[0].max(px[1]).max(px[2]);
        let s = max_c as i16 - min_c as i16;
        sat[i] = s;
        if min_c < 235 || s > 18 {
            non_white[i] = 1;
        }
    }

    // Remove thin strokes/grid lines (11x11 opening -> radius 5)
    let solid = morph_open_u8(&non_white, w, h, 5);

    // 4-neighbor Laplacian magnitude -> box-filtered texture energy (15x15 -> radius 7)
    let mut lap_abs = vec![0.0f32; n];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let idx = y * w + x;
            let c = gray[idx] as i32;
            let l = gray[idx - 1] as i32
                + gray[idx + 1] as i32
                + gray[idx - w] as i32
                + gray[idx + w] as i32
                - 4 * c;
            lap_abs[idx] = l.abs() as f32;
        }
    }
    let tex_energy = box_filter_f32(&lap_abs, w, h, 7);

    let mut rich = vec![false; n];
    for i in 0..n {
        if solid[i] > 0 && (tex_energy[i] > 6.5 || sat[i] > 25) {
            rich[i] = true;
        }
    }

    let min_area = 400usize.max((n as f32 * 0.008) as usize);
    let mut photo_mask = keep_large_components_8(&rich, w, h, min_area);

    // Dilate slightly (~radius 3)
    if photo_mask.iter().any(|&b| b) {
        let mut u8_mask: Vec<u8> = photo_mask.iter().map(|&b| if b { 1 } else { 0 }).collect();
        // 2 passes of 3x3 dilation ~ radius 2-3
        for _ in 0..3 {
            let mut next = u8_mask.clone();
            for y in 0..h {
                for x in 0..w {
                    if u8_mask[y * w + x] == 0 {
                        continue;
                    }
                    for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                        for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                            next[yy * w + xx] = 1;
                        }
                    }
                }
            }
            u8_mask = next;
        }
        for (dst, v) in photo_mask.iter_mut().zip(u8_mask) {
            *dst = v > 0;
        }
    }

    photo_mask
}

pub fn classify_doc_page(rgb: &RgbBuf) -> DocPageAnalysis {
    let target_w = rgb.width.min(600);
    let scale = target_w as f32 / rgb.width.max(1) as f32;
    let target_h = ((rgb.height as f32 * scale).round() as u32).max(1);
    let small = resize_rgb(rgb, target_w, target_h);
    let n = (target_w as usize) * (target_h as usize);

    let mut white_cnt = 0usize;
    let mut color_px = 0usize;
    let mut non_white_bg_px = 0usize;

    for px in small.data.chunks_exact(3) {
        let min_c = px[0].min(px[1]).min(px[2]);
        let max_c = px[0].max(px[1]).max(px[2]);
        let sat = max_c as i16 - min_c as i16;
        if min_c > 235 && sat < 18 {
            white_cnt += 1;
        }
        if sat > 26 {
            color_px += 1;
        }
        if min_c < 238 && min_c > 120 && sat < 18 {
            non_white_bg_px += 1;
        }
    }

    let white_ratio = white_cnt as f32 / n.max(1) as f32;
    let photo_mask = detect_photo_regions(&small);
    let photo_cnt = photo_mask.iter().filter(|&&b| b).count();
    let photo_ratio = photo_cnt as f32 / n.max(1) as f32;
    let has_color = color_px > 50 || non_white_bg_px > ((n as f32) * 0.015) as usize;

    let page_class = if white_ratio < 0.45 || photo_ratio > 0.35 {
        DocPageClass::AdaptivePhoto
    } else if !has_color && photo_ratio < 0.02 {
        DocPageClass::MrcBwOnly
    } else {
        DocPageClass::MrcColor
    };

    DocPageAnalysis {
        page_class,
        white_ratio,
        photo_ratio,
        has_color,
    }
}

pub fn analyze_ppt_page(rgb: &RgbBuf) -> PptPageFeatures {
    let target_w = rgb.width.min(640);
    let scale = target_w as f32 / rgb.width.max(1) as f32;
    let target_h = ((rgb.height as f32 * scale).round() as u32).max(1);
    let small = resize_rgb(rgb, target_w, target_h);
    let w = target_w as usize;
    let h = target_h as usize;
    let n = w * h;
    let gray = rgb_to_gray(&small);

    let mut edge_cnt = 0usize;
    let mut color_edge_cnt = 0usize;
    let mut flat_cnt = 0usize;
    let mut unique_4bit: HashSet<u16> = HashSet::with_capacity(512);

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let p = idx * 3;
            let r = small.data[p];
            let g = small.data[p + 1];
            let b = small.data[p + 2];
            let q = (((r >> 4) as u16) << 8) | (((g >> 4) as u16) << 4) | ((b >> 4) as u16);
            unique_4bit.insert(q);

            if x > 0 && x + 1 < w && y > 0 && y + 1 < h {
                let gx = (gray[idx + 1] as i32 - gray[idx - 1] as i32).abs();
                let gy = (gray[idx + w] as i32 - gray[idx - w] as i32).abs();
                let grad = gx + gy;
                if grad < 16 {
                    flat_cnt += 1;
                }
                if grad > 55 {
                    edge_cnt += 1;
                    let sat = r.max(g).max(b) as i16 - r.min(g).min(b) as i16;
                    if sat > 35 {
                        color_edge_cnt += 1;
                    }
                }
            }
        }
    }

    let edge_density = edge_cnt as f32 / n.max(1) as f32;
    let color_text_ratio = color_edge_cnt as f32 / n.max(1) as f32;
    let flat_ratio = flat_cnt as f32 / n.max(1) as f32;
    let approx_colors = unique_4bit.len();

    let try_indexed = approx_colors <= 220 || (flat_ratio >= 0.72 && approx_colors <= 420);
    let try_444 = edge_density > 0.032 || color_text_ratio > 0.004;

    PptPageFeatures {
        try_indexed,
        try_444,
        edge_density,
        color_text_ratio,
        approx_colors,
    }
}
