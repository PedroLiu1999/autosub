use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::domain::{AudioStream, MediaSource};
use crate::error::CoreError;
use crate::seams::MediaDecoder;

const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Returns the default managed local `ffmpeg` binary path inside Autosub's local data directory.
pub fn default_managed_ffmpeg_path() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "autosub")?;
    let bin_name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    Some(dirs.data_local_dir().join("bin").join(bin_name))
}

/// `MediaDecoder` implementation backed by an external `ffmpeg` subprocess.
#[derive(Debug, Clone, Default)]
pub struct FfmpegMediaDecoder {
    ffmpeg_path: Option<PathBuf>,
}

impl FfmpegMediaDecoder {
    /// Creates a new `FfmpegMediaDecoder` that checks `ffmpeg_path` first, then `PATH`,
    /// then the managed local `ffmpeg` binary.
    pub fn new(ffmpeg_path: Option<PathBuf>) -> Self {
        Self { ffmpeg_path }
    }

    /// Resolves the `ffmpeg` executable from the explicit path first, then `PATH`, then
    /// the managed local `ffmpeg` path.
    pub fn resolve_executable(&self) -> Result<PathBuf, CoreError> {
        let managed = default_managed_ffmpeg_path();
        self.resolve_executable_with_managed(managed.as_deref())
    }

    /// Resolves the `ffmpeg` executable using an explicit managed fallback path (for tests).
    pub fn resolve_executable_with_managed(
        &self,
        managed_path: Option<&Path>,
    ) -> Result<PathBuf, CoreError> {
        if let Some(explicit) = &self.ffmpeg_path {
            if is_executable_file(explicit) {
                return Ok(explicit.clone());
            }
            return Err(CoreError::FfmpegNotFound(format!(
                "configured ffmpeg executable not found at '{}'. Verify the --ffmpeg-path value or install ffmpeg and ensure it is on PATH.",
                explicit.display()
            )));
        }

        if let Some(found) = find_on_path() {
            return Ok(found);
        }

        if let Some(managed) = managed_path {
            if is_executable_file(managed) {
                return Ok(managed.to_path_buf());
            }
        }

        Err(CoreError::FfmpegNotFound(
            "ffmpeg executable not found on PATH. Re-run with --install-ffmpeg, install ffmpeg (e.g. `sudo apt install ffmpeg`, `brew install ffmpeg`, or from https://ffmpeg.org/download.html), or pass --ffmpeg-path <PATH>."
                .to_string(),
        ))
    }
}

impl MediaDecoder for FfmpegMediaDecoder {
    fn decode(&self, source: &MediaSource, stream_index: usize) -> Result<AudioStream, CoreError> {
        let source_exists = source.path().try_exists().map_err(|err| CoreError::Io {
            path: source.path().to_path_buf(),
            source: err,
        })?;
        if !source_exists {
            return Err(CoreError::InvalidMediaSource {
                path: source.path().to_path_buf(),
                reason: "file does not exist".to_string(),
            });
        }

        let ffmpeg = self.resolve_executable()?;
        let args = build_ffmpeg_args(source.path(), stream_index);

        let mut cmd = Command::new(&ffmpeg);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let output = cmd.output().map_err(|err| {
            CoreError::MediaDecode(format!(
                "failed to launch ffmpeg at '{}': {err}",
                ffmpeg.display()
            ))
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if is_missing_stream_error(&stderr) {
                return Err(CoreError::MediaDecode(format!(
                    "audio stream index {stream_index} does not exist in '{}' (pass --audio-track <index> to select a valid stream): {stderr}",
                    source.path().display()
                )));
            }
            return Err(CoreError::MediaDecode(format!(
                "ffmpeg exited with {} for '{}': {stderr}",
                output.status,
                source.path().display()
            )));
        }

        let (chunks, remainder) = output.stdout.as_chunks::<4>();
        if !remainder.is_empty() {
            return Err(CoreError::MediaDecode(format!(
                "ffmpeg produced {} bytes of PCM output, which is not a multiple of 4 bytes (f32le)",
                output.stdout.len()
            )));
        }

        let samples = chunks.iter().copied().map(f32::from_le_bytes).collect();

        Ok(AudioStream {
            samples,
            sample_rate: TARGET_SAMPLE_RATE,
            stream_index,
        })
    }
}

fn build_ffmpeg_args(input: &Path, stream_index: usize) -> Vec<OsString> {
    vec![
        OsString::from("-nostdin"),
        OsString::from("-hide_banner"),
        OsString::from("-loglevel"),
        OsString::from("error"),
        OsString::from("-i"),
        input.as_os_str().to_os_string(),
        OsString::from("-map"),
        OsString::from(format!("0:a:{stream_index}")),
        OsString::from("-vn"),
        OsString::from("-ac"),
        OsString::from("1"),
        OsString::from("-ar"),
        OsString::from(TARGET_SAMPLE_RATE.to_string()),
        OsString::from("-f"),
        OsString::from("f32le"),
        OsString::from("-acodec"),
        OsString::from("pcm_f32le"),
        OsString::from("pipe:1"),
    ]
}

fn is_missing_stream_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("stream map")
        || lower.contains("matches no streams")
        || lower.contains("does not contain any stream")
}

fn find_on_path() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let bin_name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin_name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}
