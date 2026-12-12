use std::io::Write;
use std::process::{Command, Stdio};

use flate2::write::ZlibEncoder;
use flate2::Compression;
use quantette::{deps::palette::Srgb, ImageBuf, Pipeline, QuantizeMethod};
use ssimulacra2::{compute_frame_ssimulacra2, ColorPrimaries, Rgb, TransferCharacteristic};

use crate::config::{MaskCodecType, RgbBuf};
use crate::error::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subsampling {
    Yuv420,
    Yuv444,
}

impl Subsampling {
    pub fn label(self) -> &'static str {
        match self {
            Self::Yuv420 => "4:2:0",
            Self::Yuv444 => "4:4:4",
        }
    }
}

#[derive(Debug, Clone)]
pub struct JpegResult {
    pub data: Vec<u8>,
    pub quality: u8,
    pub subsampling: Subsampling,
    pub ssim: f64,
}

#[derive(Debug, Clone)]
pub struct IndexedResult {
    pub palette: Vec<u8>, // N * 3 bytes
    pub num_colors: usize,
    pub flate_data: Vec<u8>,
    pub predictor: u8, // 1 or 12 (PNG Up)
    pub width: u32,
    pub height: u32,
    pub ssim: f64,
}

impl IndexedResult {
    pub fn total_pdf_bytes(&self) -> usize {
        self.flate_data.len() + self.palette.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedMaskCodec {
    Ccitt4,
    Flate,
    Jbig2,
}

#[derive(Debug, Clone)]
pub struct MaskResult {
    pub data: Vec<u8>,
    pub codec: ResolvedMaskCodec,
    pub width: u32,
    pub height: u32,
    pub decode_array: [i64; 2],
    pub black_is_1: Option<bool>,
}

/// Encode RGB24 buffer to baseline optimized MozJPEG bytes in-memory.
pub fn encode_jpeg(rgb: &RgbBuf, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    let w = rgb.width as usize;
    let h = rgb.height as usize;
    if rgb.data.len() != w * h * 3 {
        return Err(CoreError::Encode("RGB buffer length mismatch".into()));
    }

    let mut comp = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
    comp.set_size(w, h);
    comp.set_quality(quality as f32);
    comp.set_optimize_coding(true);
    match subsampling {
        Subsampling::Yuv444 => comp.set_chroma_sampling_pixel_sizes((1, 1), (1, 1)),
        Subsampling::Yuv420 => comp.set_chroma_sampling_pixel_sizes((2, 2), (2, 2)),
    }

    let mut started = comp
        .start_compress(Vec::new())
        .map_err(|e| CoreError::Encode(format!("mozjpeg start_compress: {e}")))?;
    started
        .write_scanlines(&rgb.data)
        .map_err(|e| CoreError::Encode(format!("mozjpeg write_scanlines: {e}")))?;
    started
        .finish()
        .map_err(|e| CoreError::Encode(format!("mozjpeg finish: {e}")))
}

pub fn decode_jpeg_to_rgb(jpeg_bytes: &[u8]) -> Result<RgbBuf> {
    let img = image::load_from_memory_with_format(jpeg_bytes, image::ImageFormat::Jpeg)
        .map_err(|e| CoreError::Encode(format!("decode jpeg: {e}")))?;
    let rgb = img.into_rgb8();
    let (w, h) = rgb.dimensions();
    Ok(RgbBuf::new(w, h, rgb.into_raw()))
}

fn rgb_to_yuvxyb_rgb(rgb: &RgbBuf) -> Result<Rgb> {
    let triplets: Vec<[f32; 3]> = rgb
        .data
        .chunks_exact(3)
        .map(|px| {
            [
                px[0] as f32 / 255.0,
                px[1] as f32 / 255.0,
                px[2] as f32 / 255.0,
            ]
        })
        .collect();
    Rgb::new(
        triplets,
        rgb.width as usize,
        rgb.height as usize,
        TransferCharacteristic::SRGB,
        ColorPrimaries::BT709,
    )
    .map_err(|e| CoreError::Encode(format!("yuvxyb Rgb::new: {e}")))
}

/// Pure-Rust zero-I/O in-memory SSIMULACRA2 computation.
pub fn compute_ssimulacra2(orig: &RgbBuf, dist: &RgbBuf) -> Result<f64> {
    if orig.width != dist.width || orig.height != dist.height {
        return Err(CoreError::Encode("SSIMULACRA2 dimension mismatch".into()));
    }
    if orig.width < 8 || orig.height < 8 {
        return Ok(100.0);
    }
    let r1 = rgb_to_yuvxyb_rgb(orig)?;
    let r2 = rgb_to_yuvxyb_rgb(dist)?;
    compute_frame_ssimulacra2(r1, r2).map_err(|e| CoreError::Encode(format!("ssimulacra2: {e}")))
}

fn search_jpeg_quality(
    rgb: &RgbBuf,
    target_ssim: f64,
    subsampling: Subsampling,
    min_q: u8,
    max_q: u8,
    max_iters: usize,
) -> Result<JpegResult> {
    let mut lo = min_q;
    let mut hi = max_q;
    let mut best: Option<JpegResult> = None;
    let mut best_fallback: Option<JpegResult> = None;

    let eval_q = |q: u8| -> Result<JpegResult> {
        let data = encode_jpeg(rgb, q, subsampling)?;
        let dist = decode_jpeg_to_rgb(&data)?;
        let ssim = compute_ssimulacra2(rgb, &dist)?;
        Ok(JpegResult {
            data,
            quality: q,
            subsampling,
            ssim,
        })
    };

    for idx in 0..max_iters {
        if lo > hi {
            break;
        }
        let q = if idx == 0 && lo <= 76 && 76 <= hi {
            76
        } else {
            ((lo as u16 + hi as u16) / 2) as u8
        };
        let res = eval_q(q)?;
        let is_better_fallback = best_fallback
            .as_ref()
            .map(|b| res.ssim > b.ssim)
            .unwrap_or(true);
        if is_better_fallback {
            best_fallback = Some(res.clone());
        }
        if res.ssim >= target_ssim {
            let is_smaller = best
                .as_ref()
                .map(|b| res.data.len() < b.data.len())
                .unwrap_or(true);
            if is_smaller {
                best = Some(res);
            }
            if q == 0 {
                break;
            }
            hi = q.saturating_sub(1);
        } else {
            if q == u8::MAX {
                break;
            }
            lo = q.saturating_add(1);
        }
    }

    if let Some(b) = best {
        return Ok(b);
    }

    let res_max = eval_q(max_q)?;
    if res_max.ssim >= target_ssim {
        return Ok(res_max);
    }
    if let Some(fb) = best_fallback {
        if fb.ssim > res_max.ssim {
            return Ok(fb);
        }
    }
    Ok(res_max)
}

/// Find smallest MozJPEG byte stream meeting `target_ssim` via in-memory SSIMULACRA2 binary search.
pub fn encode_jpeg_perceptual(
    rgb: &RgbBuf,
    target_ssim: f64,
    min_q: u8,
    max_q: u8,
    max_iters: usize,
    try_444: bool,
) -> Result<JpegResult> {
    if rgb.width < 16 || rgb.height < 16 {
        let data = encode_jpeg(rgb, 85, Subsampling::Yuv444)?;
        return Ok(JpegResult {
            data,
            quality: 85,
            subsampling: Subsampling::Yuv444,
            ssim: 95.0,
        });
    }

    let res_420 = search_jpeg_quality(
        rgb,
        target_ssim,
        Subsampling::Yuv420,
        min_q,
        max_q,
        max_iters,
    )?;
    if !try_444 {
        return Ok(res_420);
    }

    let res_444 = search_jpeg_quality(
        rgb,
        target_ssim,
        Subsampling::Yuv444,
        min_q,
        max_q,
        max_iters,
    )?;
    if res_444.ssim >= target_ssim && res_420.ssim >= target_ssim {
        if res_444.data.len() <= res_420.data.len() {
            Ok(res_444)
        } else {
            Ok(res_420)
        }
    } else if res_444.ssim >= target_ssim {
        Ok(res_444)
    } else if res_420.ssim >= target_ssim {
        Ok(res_420)
    } else if res_444.ssim >= res_420.ssim {
        Ok(res_444)
    } else {
        Ok(res_420)
    }
}

fn zlib_best(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    enc.write_all(bytes)?;
    Ok(enc.finish()?)
}

/// Pure-Rust palette quantization (quantette, MIT/Apache-2.0) into PDF `/Indexed /DeviceRGB` + FlateDecode.
pub fn encode_indexed_for_pdf(rgb: &RgbBuf) -> Result<Option<IndexedResult>> {
    let w = rgb.width;
    let h = rgb.height;
    if w < 8 || h < 8 {
        return Ok(None);
    }

    let pixels: Vec<Srgb<u8>> = rgb
        .data
        .chunks_exact(3)
        .map(|px| Srgb::new(px[0], px[1], px[2]))
        .collect();
    let img_buf = ImageBuf::new(w, h, pixels)
        .map_err(|e| CoreError::Encode(format!("quantette ImageBuf: {e}")))?;

    let palette_size = 256u16
        .try_into()
        .map_err(|e| CoreError::Encode(format!("palette_size: {e}")))?;

    let indexed = Pipeline::new()
        .palette_size(palette_size)
        .ditherer(None)
        .quantize_method(QuantizeMethod::kmeans())
        .input_image(img_buf.as_ref())
        .output_srgb8_indexed_image();

    let (pal_colors, indices) = indexed.into_parts();
    if pal_colors.is_empty() || pal_colors.len() > 256 {
        return Ok(None);
    }

    let mut pal_bytes = Vec::with_capacity(pal_colors.len() * 3);
    for c in &pal_colors {
        pal_bytes.push(c.red);
        pal_bytes.push(c.green);
        pal_bytes.push(c.blue);
    }

    // Reconstruct RGB to compute exact SSIMULACRA2 score
    let mut dist_rgb = Vec::with_capacity(indices.len() * 3);
    for &idx in &indices {
        let c = pal_colors[idx as usize];
        dist_rgb.push(c.red);
        dist_rgb.push(c.green);
        dist_rgb.push(c.blue);
    }
    let ssim = compute_ssimulacra2(rgb, &RgbBuf::new(w, h, dist_rgb))?;

    // Compare Predictor=1 (raw zlib) vs Predictor=12 (PNG Up filter)
    let flate_raw = zlib_best(&indices)?;
    let wu = w as usize;
    let hu = h as usize;
    let mut up_buf = Vec::with_capacity((wu + 1) * hu);
    for y in 0..hu {
        up_buf.push(2u8); // PNG Up filter byte
        let row = &indices[y * wu..(y + 1) * wu];
        if y == 0 {
            up_buf.extend_from_slice(row);
        } else {
            let prev = &indices[(y - 1) * wu..y * wu];
            for x in 0..wu {
                up_buf.push(row[x].wrapping_sub(prev[x]));
            }
        }
    }
    let flate_up = zlib_best(&up_buf)?;

    let (flate_data, predictor) = if flate_up.len() < flate_raw.len() {
        (flate_up, 12u8)
    } else {
        (flate_raw, 1u8)
    };

    Ok(Some(IndexedResult {
        palette: pal_bytes,
        num_colors: pal_colors.len(),
        flate_data,
        predictor,
        width: w,
        height: h,
        ssim,
    }))
}

fn encode_mask_ccitt4(mask_fg_is_1: &[bool], w: u32, h: u32) -> Result<MaskResult> {
    let wu = w as usize;
    let hu = h as usize;
    let mut enc = fax::encoder::Encoder::new(fax::VecWriter::new());
    for y in 0..hu {
        let row = &mask_fg_is_1[y * wu..(y + 1) * wu];
        enc.encode_line(
            row.iter().map(|&fg| {
                if fg {
                    fax::Color::Black
                } else {
                    fax::Color::White
                }
            }),
            w,
        )
        .map_err(|_| CoreError::Encode("fax encode_line failed".into()))?;
    }
    let writer = enc
        .finish()
        .map_err(|_| CoreError::Encode("fax finish failed".into()))?;
    let bytes = writer.finish();

    // fax emits standard CCITT Group 4 (Black=1, White=0) with RTC EOB.
    // With BlackIs1=true and ImageMask=true, PDF Decode=[1, 0] maps bit 1 (Black) -> 0 (paint fg)
    // and bit 0 (White) -> 1 (transparent).
    Ok(MaskResult {
        data: bytes,
        codec: ResolvedMaskCodec::Ccitt4,
        width: w,
        height: h,
        decode_array: [1, 0],
        black_is_1: Some(true),
    })
}

fn encode_mask_flate(mask_fg_is_1: &[bool], w: u32, h: u32) -> Result<MaskResult> {
    let wu = w as usize;
    let hu = h as usize;
    let row_bytes = wu.div_ceil(8);
    let mut packed = vec![0xFFu8; row_bytes * hu];

    for y in 0..hu {
        let row = &mask_fg_is_1[y * wu..(y + 1) * wu];
        let out_row = &mut packed[y * row_bytes..(y + 1) * row_bytes];
        for x in 0..wu {
            // Convention: 0 = foreground (paint), 1 = background (transparent) -> Decode=[0, 1]
            if row[x] {
                out_row[x >> 3] &= !(1 << (7 - (x & 7)));
            }
        }
    }

    Ok(MaskResult {
        data: zlib_best(&packed)?,
        codec: ResolvedMaskCodec::Flate,
        width: w,
        height: h,
        decode_array: [0, 1],
        black_is_1: None,
    })
}

pub fn find_jbig2_bin() -> Option<String> {
    for cand in ["jbig2", "/opt/homebrew/bin/jbig2", "/usr/local/bin/jbig2"] {
        if let Ok(out) = Command::new(cand).arg("--help").output() {
            if out.status.success() || !out.stderr.is_empty() || !out.stdout.is_empty() {
                return Some(cand.to_string());
            }
        }
    }
    None
}

fn encode_mask_jbig2_cli(mask_fg_is_1: &[bool], w: u32, h: u32) -> Result<MaskResult> {
    let bin = find_jbig2_bin().ok_or_else(|| {
        CoreError::Encode("jbig2 binary not found in PATH; use mask_codec=auto or ccitt4".into())
    })?;
    let wu = w as usize;
    let hu = h as usize;
    let mut gray = Vec::with_capacity(wu * hu);
    for &fg in mask_fg_is_1 {
        gray.push(if fg { 0u8 } else { 255u8 });
    }
    // Encode as fast uncompressed PGM P5 piped via temp PNG (jbig2 accepts PNG/PBM)
    let mut png_bytes = Vec::new();
    let img = image::GrayImage::from_raw(w, h, gray)
        .ok_or_else(|| CoreError::Encode("mask GrayImage size mismatch".into()))?;
    img.write_to(
        &mut std::io::Cursor::new(&mut png_bytes),
        image::ImageFormat::Png,
    )
    .map_err(|e| CoreError::Encode(format!("mask temp png: {e}")))?;

    let tmp_dir = std::env::temp_dir().join(format!(
        "minraster_jb2_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&tmp_dir)?;
    let in_png = tmp_dir.join("mask.png");
    std::fs::write(&in_png, &png_bytes)?;

    // Lossless generic coding ONLY (-p -d); NEVER pass -s symbol substitution!
    let res = Command::new(&bin)
        .args(["-p", "-d"])
        .arg(&in_png)
        .stdin(Stdio::null())
        .output();
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let output = res?;
    if !output.status.success() {
        return Err(CoreError::Encode(format!(
            "jbig2 failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(MaskResult {
        data: output.stdout,
        codec: ResolvedMaskCodec::Jbig2,
        width: w,
        height: h,
        decode_array: [0, 1],
        black_is_1: None,
    })
}

/// Encode a 2D foreground boolean mask losslessly.
/// `Auto` runs pure-Rust CCITT Group 4 and Flate and picks whichever is smaller (zero external binaries).
pub fn encode_mask_1bit(
    mask_fg_is_1: &[bool],
    w: u32,
    h: u32,
    codec: MaskCodecType,
) -> Result<MaskResult> {
    match codec {
        MaskCodecType::Ccitt4 => encode_mask_ccitt4(mask_fg_is_1, w, h),
        MaskCodecType::Flate => encode_mask_flate(mask_fg_is_1, w, h),
        MaskCodecType::Jbig2 => encode_mask_jbig2_cli(mask_fg_is_1, w, h),
        MaskCodecType::Auto => {
            let cc = encode_mask_ccitt4(mask_fg_is_1, w, h)?;
            let fl = encode_mask_flate(mask_fg_is_1, w, h)?;
            if cc.data.len() <= fl.data.len() {
                Ok(cc)
            } else {
                Ok(fl)
            }
        }
    }
}
