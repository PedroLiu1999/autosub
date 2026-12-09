use std::fs;
use std::path::{Path, PathBuf};

const MEDIA_EXTENSIONS: &[&str] = &["mp4", "mkv", "mov", "webm", "mp3", "m4a", "wav", "flac"];

/// Returns `true` when running inside Windows Subsystem for Linux (WSL).
pub fn is_wsl() -> bool {
    if std::env::var_os("WSL_DISTRO_NAME").is_some() {
        return true;
    }
    Path::new("/proc/sys/fs/binfmt_misc/WSLInterop").exists()
}

/// Returns `true` when the built-in pure-`egui` file browser should be used instead of `rfd`.
///
/// On WSLg (and minimal Linux setups without an `xdg-desktop-portal` daemon), `rfd::FileDialog`
/// returns `None` silently because no portal backend is running.
pub fn should_use_builtin_picker() -> bool {
    #[cfg(target_os = "linux")]
    {
        if is_wsl() {
            return true;
        }
        // Check if common native portal/dialog helpers exist; fall back to built-in if absent.
        let has_portal_or_dialog = [
            "/usr/libexec/xdg-desktop-portal",
            "/usr/lib/xdg-desktop-portal",
            "/usr/bin/zenity",
            "/usr/bin/kdialog",
        ]
        .iter()
        .any(|p| Path::new(p).exists());
        !has_portal_or_dialog
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Normalizes a user-pasted file path.
///
/// Strips surrounding quotes/whitespace and, when `wsl` is `true`, converts Windows paths
/// such as `C:\Users\name\video.mp4` into `/mnt/c/Users/name/video.mp4`.
pub fn normalize_user_path(raw: &str, wsl: bool) -> Option<PathBuf> {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
        })
        .unwrap_or(trimmed)
        .trim();

    if unquoted.is_empty() {
        return None;
    }

    if wsl {
        let bytes = unquoted.as_bytes();
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/')
        {
            let drive = (bytes[0] as char).to_ascii_lowercase();
            let rest = unquoted[3..].replace('\\', "/");
            return Some(PathBuf::from(format!("/mnt/{drive}/{rest}")));
        }
    }

    Some(PathBuf::from(unquoted))
}

/// Purpose for opening `BuiltInFilePicker`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilePickerPurpose {
    AddMediaSources,
    PickModelGguf,
    PickFfmpeg,
    SavePreview,
}

impl FilePickerPurpose {
    pub fn title(self) -> &'static str {
        match self {
            Self::AddMediaSources => "Select Media Sources",
            Self::PickModelGguf => "Select Local GGUF Model",
            Self::PickFfmpeg => "Locate ffmpeg Executable",
            Self::SavePreview => "Save Output Preview As",
        }
    }

    pub fn is_multi_select(self) -> bool {
        matches!(self, Self::AddMediaSources)
    }

    pub fn is_save(self) -> bool {
        matches!(self, Self::SavePreview)
    }

    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::AddMediaSources => MEDIA_EXTENSIONS,
            Self::PickModelGguf => &["gguf"],
            Self::PickFfmpeg | Self::SavePreview => &[],
        }
    }
}

/// Single entry shown in `BuiltInFilePicker`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntryInfo {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
}

/// Pure-Rust state for the built-in cross-platform `egui` file browser.
#[derive(Debug, Clone)]
pub struct BuiltInFilePicker {
    pub purpose: FilePickerPurpose,
    pub current_dir: PathBuf,
    pub dir_input: String,
    pub entries: Vec<DirEntryInfo>,
    pub selected: Vec<PathBuf>,
    pub show_all_files: bool,
    pub save_filename: String,
    pub error: Option<String>,
}

impl BuiltInFilePicker {
    /// Opens a new file picker starting in `start_dir` (or current/home directory if unavailable).
    pub fn open(purpose: FilePickerPurpose, start_dir: Option<PathBuf>) -> Self {
        let dir = start_dir
            .filter(|d| d.is_dir())
            .or_else(default_start_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let dir_input = dir.display().to_string();
        let mut picker = Self {
            purpose,
            current_dir: dir,
            dir_input,
            entries: Vec::new(),
            selected: Vec::new(),
            show_all_files: purpose.extensions().is_empty(),
            save_filename: "subtitles.srt".to_string(),
            error: None,
        };
        picker.refresh();
        picker
    }

    /// Reloads directory entries for `self.current_dir`.
    pub fn refresh(&mut self) {
        self.error = None;
        self.entries.clear();
        self.dir_input = self.current_dir.display().to_string();

        let read_dir = match fs::read_dir(&self.current_dir) {
            Ok(rd) => rd,
            Err(err) => {
                self.error = Some(format!(
                    "Cannot read '{}': {err}",
                    self.current_dir.display()
                ));
                return;
            }
        };

        let exts = self.purpose.extensions();
        let mut dirs = Vec::new();
        let mut files = Vec::new();

        for entry in read_dir.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                dirs.push(DirEntryInfo { path, name, is_dir });
            } else if self.show_all_files || exts.is_empty() || matches_extension(&path, exts) {
                files.push(DirEntryInfo { path, name, is_dir });
            }
        }

        dirs.sort_by_key(|e| e.name.to_ascii_lowercase());
        files.sort_by_key(|e| e.name.to_ascii_lowercase());
        self.entries.extend(dirs);
        self.entries.extend(files);
    }

    /// Navigates to `dir` if it is a valid directory.
    pub fn navigate_to(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.current_dir = dir;
            self.selected.clear();
            self.refresh();
        } else {
            self.error = Some(format!("Not a directory: {}", dir.display()));
        }
    }

    /// Navigates to the parent directory if one exists.
    pub fn go_up(&mut self) {
        if let Some(parent) = self.current_dir.parent().map(Path::to_path_buf) {
            self.navigate_to(parent);
        }
    }

    /// Toggles selection of a file (or replaces selection in single-select mode).
    pub fn toggle_select(&mut self, path: PathBuf) {
        if self.purpose.is_save() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                self.save_filename = name.to_string();
            }
            self.selected = vec![path];
            return;
        }
        if self.purpose.is_multi_select() {
            if let Some(pos) = self.selected.iter().position(|p| p == &path) {
                self.selected.remove(pos);
            } else {
                self.selected.push(path);
            }
        } else {
            self.selected = vec![path];
        }
    }

    /// Returns the confirmed selection(s) if valid.
    pub fn confirm(&self) -> Option<Vec<PathBuf>> {
        if self.purpose.is_save() {
            let name = self.save_filename.trim();
            if name.is_empty() {
                return None;
            }
            return Some(vec![self.current_dir.join(name)]);
        }
        if self.selected.is_empty() {
            None
        } else {
            Some(self.selected.clone())
        }
    }
}

fn matches_extension(path: &Path, allowed: &[&str]) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    allowed.iter().any(|a| ext.eq_ignore_ascii_case(a))
}

fn default_start_dir() -> Option<PathBuf> {
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.is_dir() {
            return Some(cwd);
        }
    }
    directories::UserDirs::new().map(|u| u.home_dir().to_path_buf())
}
