use crate::classifier::{detect_photo_regions, DocPageAnalysis};
use crate::config::{CompressConfig, RgbBuf, WatermarkMode};
use crate::encoders::{
    encode_jpeg, encode_jpeg_perceptual, encode_mask_1bit, MaskResult, Subsampling,
};
use crate::error::Result;
use crate::morph::{
    dilate_bool_3x3, filter_isolated_mask, morph_close_u8, resize_rgb, rgb_to_gray,
    voronoi_fill_rgb,
};

#[derive(Debug, Clone)]
pub struct MrcPageEncoded {
    pub width: u32,
    pub height: u32,
    pub mask: MaskResult,
    pub bg_jpeg: Option<Vec<u8>>,
    pub bg_width: u32,
    pub bg_height: u32,
    pub bg_ssim: Option<f64>,
}

impl MrcPageEncoded {
    pub fn total_bytes(&self) -> usize {
        self.mask.data.len() + self.bg_jpeg.as_ref().map(|v| v.len()).unwrap_or(0)
    }
}

pub fn extract_mrc_mask(rgb: &RgbBuf, analysis: DocPageAnalysis) -> Vec<bool> {
    let w = rgb.width as usize;
    let h = rgb.height as usize;
    let n = w * h;
    let gray = rgb_to_gray(rgb);

    // Local background estimation via morphological closing (radius 8 -> 17x17 window)
    let local_bg = morph_close_u8(&gray, w, h, 8);

    let mut mask = vec![false; n];
    for i in 0..n {
        let p = i * 3;
        let r = rgb.data[p];
        let g = rgb.data[p + 1];
        let b = rgb.data[p + 2];
        let sat = r.max(g).max(b) as i16 - r.min(g).min(b) as i16;
        let neutral = sat <= 34;
        if !neutral {
            continue;
        }
        let gr = gray[i];
        let contrast = local_bg[i] as i16 - gr as i16;
        let fine_stroke = contrast > 26 && gr < 192;
        let bold_dark = gr < 95;
        mask[i] = fine_stroke || bold_dark;
    }

    if analysis.photo_ratio > 0.01 {
        let small_w = rgb.width.min(600);
        let scale = small_w as f32 / rgb.width.max(1) as f32;
        let small_h = ((rgb.height as f32 * scale).round() as u32).max(1);
        let small = resize_rgb(rgb, small_w, small_h);
        let photo_small = detect_photo_regions(&small);
        if photo_small.iter().any(|&v| v) {
            let sw = small_w as usize;
            let sh = small_h as usize;
            for y in 0..h {
                let sy = (y * sh / h).min(sh - 1);
                for x in 0..w {
                    let sx = (x * sw / w).min(sw - 1);
                    if photo_small[sy * sw + sx] {
                        mask[y * w + x] = false;
                    }
                }
            }
        }
    }

    filter_isolated_mask(&mut mask, w, h);
    mask
}

pub fn encode_mrc_page(
    rgb: &RgbBuf,
    analysis: DocPageAnalysis,
    config: &CompressConfig,
) -> Result<MrcPageEncoded> {
    let profile = config.preset.profile();
    let w = rgb.width;
    let h = rgb.height;
    let wu = w as usize;
    let hu = h as usize;
    let n = wu * hu;

    let mask = extract_mrc_mask(rgb, analysis);
    let mask_res = encode_mask_1bit(&mask, w, h, config.mask_codec)?;

    let mut bg_full = if mask.iter().any(|&b| b) {
        let dilated = dilate_bool_3x3(&mask, wu, hu);
        voronoi_fill_rgb(rgb, &dilated)
    } else {
        rgb.clone()
    };

    let mut non_white_cnt = 0usize;
    let mut rich_color_px = 0usize;
    for px in bg_full.data.chunks_exact(3) {
        let min_c = px[0].min(px[1]).min(px[2]);
        let max_c = px[0].max(px[1]).max(px[2]);
        let sat = max_c as i16 - min_c as i16;
        if min_c <= 242 {
            non_white_cnt += 1;
        }
        if sat > 35 {
            rich_color_px += 1;
        }
    }
    let non_white_ratio = non_white_cnt as f32 / n.max(1) as f32;

    let mut bg_jpeg = None;
    let mut bg_w = 0u32;
    let mut bg_h = 0u32;
    let mut bg_ssim = None;

    if non_white_ratio > 0.0005 || rich_color_px > 25 {
        let has_rich_color = rich_color_px > 120;

        // Clean near-white paper noise to pure (255,255,255) on predominantly white pages,
        // unless BurnIn watermark pixels are baked directly into RGB.
        let preserve_burnin_wm =
            config.watermark.is_some() && config.watermark_mode == WatermarkMode::BurnIn;
        if non_white_ratio < 0.15 && !preserve_burnin_wm {
            for px in bg_full.data.chunks_exact_mut(3) {
                let min_c = px[0].min(px[1]).min(px[2]);
                let max_c = px[0].max(px[1]).max(px[2]);
                let sat = max_c as i16 - min_c as i16;
                if min_c > 238 && sat < 16 {
                    px[0] = 255;
                    px[1] = 255;
                    px[2] = 255;
                }
            }
        }

        let bg_scale = profile.bg_dpi as f32 / profile.mask_dpi as f32;
        bg_w = ((w as f32 * bg_scale).round() as u32).max(16);
        bg_h = ((h as f32 * bg_scale).round() as u32).max(16);
        let bg_small = resize_rgb(&bg_full, bg_w, bg_h);

        if non_white_ratio < 0.03 {
            let sub = if has_rich_color {
                Subsampling::Yuv444
            } else {
                Subsampling::Yuv420
            };
            bg_jpeg = Some(encode_jpeg(&bg_small, 82, sub)?);
        } else if has_rich_color || analysis.photo_ratio >= 0.02 {
            let jres = encode_jpeg_perceptual(
                &bg_small,
                profile.bg_ssim,
                config.min_jpeg_q,
                config.max_jpeg_q,
                4,
                has_rich_color,
            )?;
            bg_ssim = Some(jres.ssim);
            bg_jpeg = Some(jres.data);
        } else {
            bg_jpeg = Some(encode_jpeg(&bg_small, 78, Subsampling::Yuv420)?);
        }
    }

    Ok(MrcPageEncoded {
        width: w,
        height: h,
        mask: mask_res,
        bg_jpeg,
        bg_width: bg_w,
        bg_height: bg_h,
        bg_ssim,
    })
}
