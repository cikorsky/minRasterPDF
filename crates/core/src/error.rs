use serde::Serialize;
use thiserror::Error;

/// Machine-readable error codes safe to expose across Tauri IPC and CLI.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("PDFium dynamic library not found: {0}")]
    PdfiumNotFound(String),

    #[error("Password required or incorrect password for PDF: {0}")]
    PasswordRequired(String),

    #[error("PDFium error: {0}")]
    Pdfium(String),

    #[error("Invalid input path: {0}")]
    InvalidPath(String),

    #[error("Unsafe output path (refusing to overwrite source PDF): {0}")]
    UnsafeOutputPath(String),

    #[error("PDF assembly error: {0}")]
    PdfBuild(String),

    #[error("Image encoding error: {0}")]
    Encode(String),

    #[error("Operation cancelled by user")]
    Cancelled,

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize)]
pub struct StructuredError {
    pub code: &'static str,
    pub message: String,
}

impl CoreError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::PdfiumNotFound(_) => "PDFIUM_NOT_FOUND",
            Self::PasswordRequired(_) => "PASSWORD_REQUIRED",
            Self::Pdfium(_) => "PDFIUM_ERROR",
            Self::InvalidPath(_) => "INVALID_PATH",
            Self::UnsafeOutputPath(_) => "UNSAFE_OUTPUT_PATH",
            Self::PdfBuild(_) => "PDF_BUILD_ERROR",
            Self::Encode(_) => "ENCODE_ERROR",
            Self::Cancelled => "CANCELLED",
            Self::Io(_) => "IO_ERROR",
        }
    }

    pub fn to_structured(&self) -> StructuredError {
        StructuredError {
            code: self.code(),
            message: self.to_string(),
        }
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;
