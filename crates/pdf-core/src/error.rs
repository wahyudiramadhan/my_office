#[derive(Debug, Clone, thiserror::Error, serde::Serialize)]
pub enum CoreError {
    #[error("PDFium library missing: {0}")]
    LibraryMissing(String),
    #[error("file not found: {0}")]
    NotFound(String),
    #[error("password required")]
    PasswordRequired,
    #[error("wrong password")]
    WrongPassword,
    #[error("corrupt document: {0}")]
    Corrupt(String),
    #[error("unknown document: {0}")]
    UnknownDoc(u64),
    #[error("page {page} out of range (count {count})")]
    PageOutOfRange { page: u16, count: u16 },
    #[error("invalid edit: {0}")]
    InvalidEdit(String),
    #[error("I/O error: {0}")]
    Io(String),
}
