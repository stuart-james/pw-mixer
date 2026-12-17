use core::fmt;
use std::error::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    NodeInfoError,
    DeserializeParamError,
    /// Event subject not found
    NotFoundError,
    PodSerializationError,
}

#[derive(Debug)]
pub struct AppError {
    pub kind: ErrorKind,
    pub message: String,
    pub source: Option<Box<dyn Error>>,
}
impl fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Error: {}", self.message)
    }
}
impl AppError {
    pub fn new(kind: ErrorKind, message: String, source: Option<Box<dyn Error>>) -> Self {
        Self {
            kind,
            message,
            source,
        }
    }
}

impl Error for AppError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source.as_deref().map(|e| e as &dyn Error)
    }
}
