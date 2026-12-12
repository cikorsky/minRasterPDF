pub mod adaptive;
pub mod classifier;
pub mod config;
pub mod encoders;
pub mod error;
pub mod morph;
pub mod mrc;
pub mod pdf_builder;
pub mod pipeline;
pub mod renderer;
pub mod verifier;
pub mod watermark;

pub use config::{
    CompressConfig, MaskCodecType, ModeType, PresetType, RgbBuf, TocItem, WatermarkDensity,
    WatermarkMode, WatermarkStrength,
};
pub use error::{CoreError, Result, StructuredError};
pub use pipeline::{
    compress_pdf, default_output_path, default_output_path_with_suffix, rasterize_pdf,
    CompressionSummary, ProgressEvent,
};
pub use renderer::{
    find_pdfium_library, inspect_pdf_meta, inspect_pdf_meta_with_password, lock_pdfium, PdfMetaInfo,
};
pub use verifier::{
    render_compare_pair, render_compare_pair_with_password, verify_compressed_pdf,
    verify_compressed_pdf_with_password, ComparePreviewPair, VerifyReport,
};
