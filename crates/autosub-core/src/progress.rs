use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::error::CoreError;

/// Cooperative cancellation token shared across CLI/GUI and `autosub-core` pipeline stages.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Creates a new uncancelled `CancellationToken`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Signals cancellation to any in-flight operation polling this token.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Returns `true` if cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Returns `Err(CoreError::Cancelled)` if cancellation has been requested.
    pub fn check(&self) -> Result<(), CoreError> {
        if self.is_cancelled() {
            Err(CoreError::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Structured progress events emitted during model download, extraction, chunking, and writing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgressEvent {
    InstallingFfmpeg {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    DownloadingModel {
        model: String,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    ExtractingAudio {
        source: PathBuf,
    },
    TranscribingChunk {
        source: PathBuf,
        chunk_index: usize,
        total_chunks: usize,
    },
    WritingOutputs {
        source: PathBuf,
        output_count: usize,
    },
    Completed {
        source: PathBuf,
    },
}
