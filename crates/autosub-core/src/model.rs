use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use directories::ProjectDirs;

use crate::error::CoreError;
use crate::progress::{CancellationToken, ProgressEvent};

static DOWNLOAD_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Built-in Cohere Transcribe 2.0 GGUF model presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelPreset {
    #[default]
    Nano,
    Standard,
}

impl ModelPreset {
    /// Returns the canonical preset identifier.
    pub fn id(&self) -> &'static str {
        match self {
            Self::Nano => "cohere-transcribe-2.0-nano",
            Self::Standard => "cohere-transcribe-2.0",
        }
    }

    /// Returns the GGUF filename for this preset.
    pub fn filename(&self) -> &'static str {
        match self {
            Self::Nano => "cohere-transcribe-2.0-nano-Q8_0.gguf",
            Self::Standard => "cohere-transcribe-2.0-Q8_0.gguf",
        }
    }

    /// Returns the Hugging Face direct GGUF download URL for this preset.
    pub fn download_url(&self) -> &'static str {
        match self {
            Self::Nano => "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/main/cohere-transcribe-2.0-nano-Q8_0.gguf",
            Self::Standard => "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/main/cohere-transcribe-2.0-Q8_0.gguf",
        }
    }
}

impl FromStr for ModelPreset {
    type Err = CoreError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "cohere-transcribe-2.0-nano" | "nano" => Ok(Self::Nano),
            "cohere-transcribe-2.0" | "standard" | "2b" => Ok(Self::Standard),
            other => Err(CoreError::InvalidArguments(format!(
                "unknown model preset '{other}' (expected 'cohere-transcribe-2.0-nano' or 'cohere-transcribe-2.0')"
            ))),
        }
    }
}

/// Specifies either a built-in preset or an explicit local GGUF file path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelSourceSpec {
    Preset(ModelPreset),
    LocalPath(PathBuf),
}

impl Default for ModelSourceSpec {
    fn default() -> Self {
        Self::Preset(ModelPreset::Nano)
    }
}

struct DownloadTempGuard {
    path: Option<PathBuf>,
}

impl DownloadTempGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for DownloadTempGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

/// Resolves and caches GGUF model weights in the OS-standard cache directory.
#[derive(Debug, Clone)]
pub struct ModelManager {
    cache_dir: PathBuf,
}

impl ModelManager {
    /// Creates a `ModelManager` using the OS-standard cache directory for `autosub`.
    pub fn default_for_app() -> Result<Self, CoreError> {
        let proj = ProjectDirs::from("io", "autosub", "autosub").ok_or_else(|| {
            CoreError::ModelDownload("unable to determine OS cache directory".to_string())
        })?;
        Ok(Self {
            cache_dir: proj.cache_dir().join("models"),
        })
    }

    /// Creates a `ModelManager` backed by an explicit cache directory.
    pub fn with_cache_dir(cache_dir: impl Into<PathBuf>) -> Self {
        Self {
            cache_dir: cache_dir.into(),
        }
    }

    /// Returns the model cache directory.
    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Resolves a `ModelSourceSpec` to a local GGUF file path, downloading and caching
    /// built-in presets on first run.
    pub fn resolve_model(
        &self,
        spec: &ModelSourceSpec,
        cancel: &CancellationToken,
        on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<PathBuf, CoreError> {
        match spec {
            ModelSourceSpec::LocalPath(path) => {
                let exists = path.try_exists().map_err(|err| CoreError::Io {
                    path: path.clone(),
                    source: err,
                })?;
                if !exists || !path.is_file() {
                    return Err(CoreError::ModelNotFound(format!(
                        "local GGUF model file not found at '{}'",
                        path.display()
                    )));
                }
                Ok(path.clone())
            }
            ModelSourceSpec::Preset(preset) => {
                let target = self.cache_dir.join(preset.filename());
                self.ensure_cached_from_url(
                    preset.download_url(),
                    &target,
                    preset.id(),
                    cancel,
                    on_progress,
                )
            }
        }
    }

    /// Ensures `target_path` is present in cache, downloading from `url` via a sibling
    /// temporary file and atomic rename if not already cached.
    pub fn ensure_cached_from_url(
        &self,
        url: &str,
        target_path: &Path,
        model_label: &str,
        cancel: &CancellationToken,
        on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<PathBuf, CoreError> {
        cancel.check()?;

        if let Ok(meta) = fs::metadata(target_path) {
            if meta.is_file() && meta.len() > 0 {
                return Ok(target_path.to_path_buf());
            }
        }

        let parent = target_path.parent().unwrap_or(&self.cache_dir);
        fs::create_dir_all(parent).map_err(|err| CoreError::Io {
            path: parent.to_path_buf(),
            source: err,
        })?;

        let file_name = target_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("model.gguf");
        let seq = DOWNLOAD_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(
            ".{file_name}.autosub.part.{}.{seq}",
            std::process::id()
        ));

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(|err| CoreError::Io {
                path: temp_path.clone(),
                source: err,
            })?;
        let mut guard = DownloadTempGuard::new(temp_path.clone());

        let response = ureq::get(url).call().map_err(|err| {
            CoreError::ModelDownload(format!("HTTP request failed for {url}: {err}"))
        })?;

        let total_bytes = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());

        let mut reader = response.into_body().into_reader();
        let mut buf = [0u8; 64 * 1024];
        let mut downloaded_bytes = 0u64;

        loop {
            cancel.check()?;
            let n = reader.read(&mut buf).map_err(|err| {
                CoreError::ModelDownload(format!("error reading model stream from {url}: {err}"))
            })?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(|err| CoreError::Io {
                path: temp_path.clone(),
                source: err,
            })?;
            downloaded_bytes += n as u64;
            if let Some(cb) = on_progress {
                cb(ProgressEvent::DownloadingModel {
                    model: model_label.to_string(),
                    downloaded_bytes,
                    total_bytes,
                });
            }
        }

        if let Some(expected) = total_bytes {
            if downloaded_bytes != expected {
                return Err(CoreError::ModelDownload(format!(
                    "incomplete download for {model_label}: expected {expected} bytes, got {downloaded_bytes} bytes"
                )));
            }
        }
        if downloaded_bytes == 0 {
            return Err(CoreError::ModelDownload(format!(
                "empty response when downloading {model_label} from {url}"
            )));
        }

        file.sync_all().map_err(|err| CoreError::Io {
            path: temp_path.clone(),
            source: err,
        })?;
        drop(file);

        fs::rename(&temp_path, target_path).map_err(|err| CoreError::Io {
            path: target_path.to_path_buf(),
            source: err,
        })?;
        guard.disarm();

        Ok(target_path.to_path_buf())
    }
}
