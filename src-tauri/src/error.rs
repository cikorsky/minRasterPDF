use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

impl From<minrasterpdf_core::CoreError> for IpcError {
    fn from(err: minrasterpdf_core::CoreError) -> Self {
        let s = err.to_structured();
        Self {
            code: s.code.to_string(),
            message: s.message,
        }
    }
}

impl IpcError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}
