use std::path::PathBuf;

use thiserror::Error;

/// Errors returned by `autosub-core` operations.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("failed to decode media stream: {0}")]
    MediaDecode(String),

    #[error("{0}")]
    FfmpegNotFound(String),

    #[error("transcription failed: {0}")]
    Transcription(String),

    #[error("model not found: {0}")]
    ModelNotFound(String),

    #[error("model download failed: {0}")]
    ModelDownload(String),

    #[error("output file already exists: {} (pass --overwrite or -y to replace it)", path.display())]
    OutputExists { path: PathBuf },

    #[error("invalid media source {}: {reason}", path.display())]
    InvalidMediaSource { path: PathBuf, reason: String },

    #[error("invalid arguments: {0}")]
    InvalidArguments(String),

    #[error("operation cancelled")]
    Cancelled,

    #[error("I/O error for {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}
