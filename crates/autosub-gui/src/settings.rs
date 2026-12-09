use std::fs;
use std::path::{Path, PathBuf};

use autosub_core::{write_atomic, CoreError, ModelPreset, ModelSourceSpec};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// Persisted user preferences for `autosub-gui`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuiSettings {
    pub model_preset: GuiModelPreset,
    pub model_path: Option<PathBuf>,
    pub language: Option<String>,
    pub verbatim: bool,
    pub format_srt: bool,
    pub format_vtt: bool,
    pub format_txt: bool,
    pub txt_timestamps: bool,
    pub audio_track: usize,
    pub max_line_chars: usize,
    pub max_cue_duration_secs: f64,
    pub ffmpeg_path: Option<PathBuf>,
}

/// Serializable model preset selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GuiModelPreset {
    #[default]
    Nano,
    Standard,
}

impl From<GuiModelPreset> for ModelPreset {
    fn from(value: GuiModelPreset) -> Self {
        match value {
            GuiModelPreset::Nano => ModelPreset::Nano,
            GuiModelPreset::Standard => ModelPreset::Standard,
        }
    }
}

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            model_preset: GuiModelPreset::Nano,
            model_path: None,
            language: None,
            verbatim: false,
            format_srt: true,
            format_vtt: false,
            format_txt: false,
            txt_timestamps: false,
            audio_track: 0,
            max_line_chars: 42,
            max_cue_duration_secs: 7.0,
            ffmpeg_path: None,
        }
    }
}

impl GuiSettings {
    /// Resolves the active `ModelSourceSpec` from `model_path` or `model_preset`.
    pub fn model_spec(&self) -> ModelSourceSpec {
        match &self.model_path {
            Some(path) if !path.as_os_str().is_empty() => ModelSourceSpec::LocalPath(path.clone()),
            _ => ModelSourceSpec::Preset(self.model_preset.into()),
        }
    }
}

/// Returns the OS-standard config file path for `autosub-gui`.
pub fn default_settings_path() -> Option<PathBuf> {
    ProjectDirs::from("io", "autosub", "autosub")
        .map(|proj| proj.config_dir().join("gui-settings.json"))
}

/// Loads `GuiSettings` from `path`, returning defaults if missing or unreadable.
pub fn load_settings(path: &Path) -> GuiSettings {
    let Ok(bytes) = fs::read(path) else {
        return GuiSettings::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Saves `GuiSettings` atomically to `path`.
pub fn save_settings(path: &Path, settings: &GuiSettings) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| CoreError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let json = serde_json::to_vec_pretty(settings).map_err(|err| {
        CoreError::InvalidArguments(format!("failed to serialize settings: {err}"))
    })?;
    write_atomic(path, &json, true)
}
