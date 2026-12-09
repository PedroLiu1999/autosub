use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use crate::error::CoreError;
use crate::ffmpeg::default_managed_ffmpeg_path;
use crate::progress::{CancellationToken, ProgressEvent};

/// Archive container format for a downloaded static `ffmpeg` release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FfmpegArchiveKind {
    Zip,
    TarXz,
    RawBinary,
}

/// Platform-specific static `ffmpeg` download descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegDownloadSpec {
    pub url: String,
    pub archive_kind: FfmpegArchiveKind,
}

impl FfmpegDownloadSpec {
    /// Returns the static `ffmpeg` download URL and archive format for the current OS/arch.
    pub fn for_current_platform() -> Result<Self, CoreError> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => Ok(Self {
                url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz".to_string(),
                archive_kind: FfmpegArchiveKind::TarXz,
            }),
            ("linux", "aarch64") => Ok(Self {
                url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linuxarm64-gpl.tar.xz".to_string(),
                archive_kind: FfmpegArchiveKind::TarXz,
            }),
            ("windows", "x86_64") => Ok(Self {
                url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip".to_string(),
                archive_kind: FfmpegArchiveKind::Zip,
            }),
            ("macos", "x86_64" | "aarch64") => Ok(Self {
                url: "https://evermeet.cx/ffmpeg/getrelease/zip".to_string(),
                archive_kind: FfmpegArchiveKind::Zip,
            }),
            (os, arch) => Err(CoreError::FfmpegNotFound(format!(
                "automatic ffmpeg installation is not supported on {os}/{arch}; install ffmpeg manually or pass --ffmpeg-path <PATH>"
            ))),
        }
    }
}

/// Downloads and installs a user-local static `ffmpeg` binary atomically.
#[derive(Debug, Clone)]
pub struct FfmpegInstaller {
    bin_dir: PathBuf,
}

impl FfmpegInstaller {
    /// Creates an installer targeting Autosub's OS-standard local data `bin/` directory.
    pub fn default_for_app() -> Result<Self, CoreError> {
        let target = default_managed_ffmpeg_path().ok_or_else(|| {
            CoreError::FfmpegNotFound(
                "could not determine OS local data directory for ffmpeg installation".to_string(),
            )
        })?;
        let bin_dir = target.parent().ok_or_else(|| {
            CoreError::FfmpegNotFound("invalid managed ffmpeg target directory".to_string())
        })?;
        Ok(Self {
            bin_dir: bin_dir.to_path_buf(),
        })
    }

    /// Creates an installer targeting an explicit `bin_dir` (primarily for tests).
    pub fn with_bin_dir(bin_dir: PathBuf) -> Self {
        Self { bin_dir }
    }

    /// Returns the destination path where `ffmpeg` will be installed.
    pub fn installed_path(&self) -> PathBuf {
        let bin_name = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        self.bin_dir.join(bin_name)
    }

    /// Downloads and installs `ffmpeg` for the current platform.
    pub fn install(
        &self,
        cancel: &CancellationToken,
        on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<PathBuf, CoreError> {
        let spec = FfmpegDownloadSpec::for_current_platform()?;
        self.install_from_spec(&spec, cancel, on_progress)
    }

    /// Downloads and installs `ffmpeg` from an explicit `FfmpegDownloadSpec`.
    pub fn install_from_spec(
        &self,
        spec: &FfmpegDownloadSpec,
        cancel: &CancellationToken,
        on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<PathBuf, CoreError> {
        cancel.check()?;
        fs::create_dir_all(&self.bin_dir).map_err(|source| CoreError::Io {
            path: self.bin_dir.clone(),
            source,
        })?;

        let dest = self.installed_path();
        let pid = std::process::id();
        let archive_tmp = self.bin_dir.join(format!(".ffmpeg-download-{pid}.tmp"));
        let bin_tmp = self.bin_dir.join(format!(".ffmpeg-bin-{pid}.tmp"));
        let _archive_guard = TempCleanupGuard::new(archive_tmp.clone());
        let bin_guard = TempCleanupGuard::new(bin_tmp.clone());

        download_to_file(&spec.url, &archive_tmp, cancel, on_progress)?;
        cancel.check()?;

        extract_ffmpeg_binary(&archive_tmp, &bin_tmp, spec.archive_kind, cancel)?;
        cancel.check()?;

        set_executable_permissions(&bin_tmp)?;
        fs::rename(&bin_tmp, &dest).map_err(|source| CoreError::Io {
            path: dest.clone(),
            source,
        })?;
        bin_guard.disarm();

        Ok(dest)
    }
}

struct TempCleanupGuard {
    path: PathBuf,
    armed: bool,
}

impl TempCleanupGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for TempCleanupGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn download_to_file(
    url: &str,
    dest: &Path,
    cancel: &CancellationToken,
    on_progress: Option<&dyn Fn(ProgressEvent)>,
) -> Result<(), CoreError> {
    let response = ureq::get(url).call().map_err(|err| {
        CoreError::FfmpegNotFound(format!("failed to download ffmpeg from {url}: {err}"))
    })?;

    let total_bytes = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());

    let mut reader = response.into_body().into_reader();
    let mut file = File::create(dest).map_err(|source| CoreError::Io {
        path: dest.to_path_buf(),
        source,
    })?;

    let mut downloaded: u64 = 0;
    let mut buf = [0u8; 64 * 1024];
    loop {
        cancel.check()?;
        let n = reader.read(&mut buf).map_err(|source| CoreError::Io {
            path: dest.to_path_buf(),
            source,
        })?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|source| CoreError::Io {
            path: dest.to_path_buf(),
            source,
        })?;
        downloaded += n as u64;
        if let Some(cb) = on_progress {
            cb(ProgressEvent::InstallingFfmpeg {
                downloaded_bytes: downloaded,
                total_bytes,
            });
        }
    }

    if let Some(expected) = total_bytes {
        if downloaded != expected {
            return Err(CoreError::FfmpegNotFound(format!(
                "incomplete ffmpeg download: expected {expected} bytes, got {downloaded}"
            )));
        }
    }

    file.sync_all().map_err(|source| CoreError::Io {
        path: dest.to_path_buf(),
        source,
    })?;
    Ok(())
}

fn extract_ffmpeg_binary(
    archive_path: &Path,
    out_path: &Path,
    kind: FfmpegArchiveKind,
    cancel: &CancellationToken,
) -> Result<(), CoreError> {
    match kind {
        FfmpegArchiveKind::RawBinary => {
            let mut src = File::open(archive_path).map_err(|source| CoreError::Io {
                path: archive_path.to_path_buf(),
                source,
            })?;
            copy_with_cancel(&mut src, out_path, cancel)
        }
        FfmpegArchiveKind::Zip => extract_from_zip(archive_path, out_path, cancel),
        FfmpegArchiveKind::TarXz => extract_from_tar_xz(archive_path, out_path, cancel),
    }
}

fn is_target_ffmpeg_entry(entry_path: &Path) -> bool {
    matches!(
        entry_path.file_name().and_then(|n| n.to_str()),
        Some("ffmpeg" | "ffmpeg.exe")
    )
}

fn extract_from_zip(
    archive_path: &Path,
    out_path: &Path,
    cancel: &CancellationToken,
) -> Result<(), CoreError> {
    let file = File::open(archive_path).map_err(|source| CoreError::Io {
        path: archive_path.to_path_buf(),
        source,
    })?;
    let mut archive = zip::ZipArchive::new(BufReader::new(file))
        .map_err(|err| CoreError::FfmpegNotFound(format!("invalid ffmpeg zip archive: {err}")))?;

    for idx in 0..archive.len() {
        cancel.check()?;
        let mut entry = archive
            .by_index(idx)
            .map_err(|err| CoreError::FfmpegNotFound(format!("zip entry error: {err}")))?;
        if entry.is_dir() {
            continue;
        }
        if let Some(enclosed) = entry.enclosed_name() {
            if is_target_ffmpeg_entry(&enclosed) {
                return copy_with_cancel(&mut entry, out_path, cancel);
            }
        }
    }

    Err(CoreError::FfmpegNotFound(
        "downloaded zip archive did not contain an ffmpeg executable".to_string(),
    ))
}

fn extract_from_tar_xz(
    archive_path: &Path,
    out_path: &Path,
    cancel: &CancellationToken,
) -> Result<(), CoreError> {
    let file = File::open(archive_path).map_err(|source| CoreError::Io {
        path: archive_path.to_path_buf(),
        source,
    })?;
    let mut decompressed = Vec::new();
    lzma_rs::xz_decompress(&mut BufReader::new(file), &mut decompressed).map_err(|err| {
        CoreError::FfmpegNotFound(format!("invalid ffmpeg tar.xz archive: {err}"))
    })?;

    let mut archive = tar::Archive::new(std::io::Cursor::new(decompressed));
    let entries = archive
        .entries()
        .map_err(|err| CoreError::FfmpegNotFound(format!("invalid tar entries: {err}")))?;

    for entry_res in entries {
        cancel.check()?;
        let mut entry = entry_res
            .map_err(|err| CoreError::FfmpegNotFound(format!("tar entry error: {err}")))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|err| CoreError::FfmpegNotFound(format!("tar path error: {err}")))?
            .into_owned();
        if is_target_ffmpeg_entry(&path) {
            return copy_with_cancel(&mut entry, out_path, cancel);
        }
    }

    Err(CoreError::FfmpegNotFound(
        "downloaded tar.xz archive did not contain an ffmpeg executable".to_string(),
    ))
}

fn copy_with_cancel(
    reader: &mut dyn Read,
    out_path: &Path,
    cancel: &CancellationToken,
) -> Result<(), CoreError> {
    let mut out = File::create(out_path).map_err(|source| CoreError::Io {
        path: out_path.to_path_buf(),
        source,
    })?;
    let mut buf = [0u8; 64 * 1024];
    loop {
        cancel.check()?;
        let n = reader.read(&mut buf).map_err(|source| CoreError::Io {
            path: out_path.to_path_buf(),
            source,
        })?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|source| CoreError::Io {
            path: out_path.to_path_buf(),
            source,
        })?;
    }
    out.sync_all().map_err(|source| CoreError::Io {
        path: out_path.to_path_buf(),
        source,
    })?;
    Ok(())
}

fn set_executable_permissions(path: &Path) -> Result<(), CoreError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|source| {
            CoreError::Io {
                path: path.to_path_buf(),
                source,
            }
        })?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
