use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("show has no segments")]
    EmptyShow,

    #[error("segment not found: {0}")]
    SegmentNotFound(String),

    #[error("show not found: {0}")]
    ShowNotFound(Uuid),

    #[error("invalid cue or timing value: {0}")]
    InvalidInput(String),

    #[error("incompatible show bundle schema version {found} (supported <= {supported})")]
    UnsupportedSchemaVersion { found: u32, supported: u32 },

    #[error("database error: {0}")]
    Storage(#[from] rusqlite::Error),

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type CoreResult<T> = Result<T, CoreError>;
