use crate::classifier::analyze_ppt_page;
use crate::config::{CompressConfig, RgbBuf};
use crate::encoders::{encode_indexed_for_pdf, encode_jpeg_perceptual, IndexedResult, JpegResult};
use crate::error::Result;

#[derive(Debug, Clone)]
pub enum AdaptiveStream {
    Jpeg(JpegResult),
    Indexed(IndexedResult),
}

#[derive(Debug, Clone)]
pub struct AdaptivePageEncoded {
    pub width: u32,
    pub height: u32,
    pub ssim: f64,
    pub detail: String,
    pub stream: AdaptiveStream,
}

impl AdaptivePageEncoded {
    pub fn total_bytes(&self) -> usize {
        match &self.stream {
            AdaptiveStream::Jpeg(j) => j.data.len(),
            AdaptiveStream::Indexed(i) => i.total_pdf_bytes(),
        }
    }
}

pub fn encode_adaptive_page(
    rgb: &RgbBuf,
    target_ssim: f64,
    config: &CompressConfig,
    force_no_indexed: bool,
) -> Result<AdaptivePageEncoded> {
    let features = analyze_ppt_page(rgb);

    let jpeg_res = encode_jpeg_perceptual(
        rgb,
        target_ssim,
        config.min_jpeg_q,
        config.max_jpeg_q,
        config.max_search_iters,
        features.try_444,
    )?;

    if features.try_indexed && !force_no_indexed {
        if let Some(idx_res) = encode_indexed_for_pdf(rgb)? {
            if idx_res.ssim >= target_ssim - 1.0 && idx_res.total_pdf_bytes() < jpeg_res.data.len()
            {
                let detail = format!("indexed({}c,p{})", idx_res.num_colors, idx_res.predictor);
                return Ok(AdaptivePageEncoded {
                    width: rgb.width,
                    height: rgb.height,
                    ssim: idx_res.ssim,
                    detail,
                    stream: AdaptiveStream::Indexed(idx_res),
                });
            }
        }
    }

    let detail = format!(
        "mozjpeg(q={},{})",
        jpeg_res.quality,
        jpeg_res.subsampling.label()
    );
    Ok(AdaptivePageEncoded {
        width: rgb.width,
        height: rgb.height,
        ssim: jpeg_res.ssim,
        detail,
        stream: AdaptiveStream::Jpeg(jpeg_res),
    })
}
