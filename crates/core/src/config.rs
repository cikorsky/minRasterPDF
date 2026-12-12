use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModeType {
    Auto,
    DocMrc,
    PptAdaptive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PresetType {
    Screen,
    Balanced,
    Print,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MaskCodecType {
    Auto,
    Ccitt4,
    Flate,
    Jbig2,
}

#[derive(Debug, Clone, Copy)]
pub struct PresetProfile {
    pub mask_dpi: u32,
    pub bg_dpi: u32,
    pub bg_ssim: f64,
    pub fallback_dpi: u32,
    pub fallback_ssim: f64,
    pub ppt_dpi: u32,
    pub ppt_ssim: f64,
}

impl PresetType {
    pub fn profile(self) -> PresetProfile {
        match self {
            Self::Screen => PresetProfile {
                mask_dpi: 220,
                bg_dpi: 130,
                bg_ssim: 74.0,
                fallback_dpi: 160,
                fallback_ssim: 76.0,
                ppt_dpi: 144,
                ppt_ssim: 74.0,
            },
            Self::Balanced => PresetProfile {
                mask_dpi: 250,
                bg_dpi: 155,
                bg_ssim: 78.0,
                fallback_dpi: 180,
                fallback_ssim: 80.0,
                ppt_dpi: 180,
                ppt_ssim: 77.0,
            },
            Self::Print => PresetProfile {
                mask_dpi: 300,
                bg_dpi: 180,
                bg_ssim: 84.0,
                fallback_dpi: 240,
                fallback_ssim: 85.0,
                ppt_dpi: 240,
                ppt_ssim: 84.0,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressConfig {
    pub mode: ModeType,
    pub preset: PresetType,
    pub mask_codec: MaskCodecType,
    pub workers: usize,
    pub save_raster: Option<PathBuf>,
    pub raster_dpi: u32,
    pub watermark: Option<String>,
    pub keep_bookmarks: bool,
    pub min_jpeg_q: u8,
    pub max_jpeg_q: u8,
    pub max_search_iters: usize,
}

impl Default for CompressConfig {
    fn default() -> Self {
        let workers = std::thread::available_parallelism()
            .map(|n| n.get().min(8))
            .unwrap_or(4);
        Self {
            mode: ModeType::Auto,
            preset: PresetType::Balanced,
            mask_codec: MaskCodecType::Auto,
            workers,
            save_raster: None,
            raster_dpi: 200,
            watermark: None,
            keep_bookmarks: true,
            min_jpeg_q: 45,
            max_jpeg_q: 94,
            max_search_iters: 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TocItem {
    pub level: usize,
    pub title: String,
    pub page_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RgbBuf {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbBuf {
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Self {
        debug_assert_eq!(data.len(), (width as usize) * (height as usize) * 3);
        Self {
            width,
            height,
            data,
        }
    }
}
