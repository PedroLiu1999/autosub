use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::domain::{MediaSource, OutputFormat};
use crate::error::CoreError;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

/// Computes the default output path alongside a `MediaSource` for the given `OutputFormat`.
pub fn default_output_path(source: &MediaSource, format: OutputFormat) -> PathBuf {
    source.path().with_extension(format.extension())
}

/// Computes the default `.srt` output path alongside a `MediaSource`.
pub fn default_srt_output_path(source: &MediaSource) -> PathBuf {
    default_output_path(source, OutputFormat::Srt)
}

/// Checks whether writing to `path` is permitted under the `overwrite` policy.
pub fn ensure_writable(path: &Path, overwrite: bool) -> Result<(), CoreError> {
    if !overwrite {
        let exists = path.try_exists().map_err(|source| CoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if exists {
            return Err(CoreError::OutputExists {
                path: path.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// Writes `contents` to `path` atomically via a sibling temporary file and rename.
///
/// Refuses to overwrite an existing file unless `overwrite` is `true`, and cleans up
/// any temporary file if writing or renaming fails.
pub fn write_atomic(path: &Path, contents: &[u8], overwrite: bool) -> Result<(), CoreError> {
    ensure_writable(path, overwrite)?;

    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output");
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_path = parent.join(format!(
        ".{file_name}.autosub.tmp.{}.{seq}",
        std::process::id()
    ));

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)
        .map_err(|source| CoreError::Io {
            path: temp_path.clone(),
            source,
        })?;
    let mut guard = TempFileGuard::new(temp_path.clone());

    file.write_all(contents).map_err(|source| CoreError::Io {
        path: temp_path.clone(),
        source,
    })?;
    file.sync_all().map_err(|source| CoreError::Io {
        path: temp_path.clone(),
        source,
    })?;
    drop(file);

    fs::rename(&temp_path, path).map_err(|source| CoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    guard.disarm();

    Ok(())
}
