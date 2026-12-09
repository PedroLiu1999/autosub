use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use autosub_core::{
    default_output_path, run_batch_pipeline, write_atomic, CancellationToken, CoreError,
    CueFormatOptions, FfmpegInstaller, FfmpegMediaDecoder, LocalTranscriber, MediaDecoder,
    MediaSource, ModelManager, OutputFormat, PipelineRequest, ProgressEvent,
    SilenceBoundaryChunker, TranscribeOptions, Transcriber, TranscriptStyle,
};

use crate::settings::{default_settings_path, load_settings, save_settings, GuiSettings};

/// Supported Cohere Transcribe 2.0 language choices (`None` = Auto-detect).
pub const SUPPORTED_LANGUAGES: &[(&str, Option<&str>)] = &[
    ("Auto-detect", None),
    ("English (en)", Some("en")),
    ("French (fr)", Some("fr")),
    ("German (de)", Some("de")),
    ("Italian (it)", Some("it")),
    ("Spanish (es)", Some("es")),
    ("Portuguese (pt)", Some("pt")),
    ("Greek (el)", Some("el")),
    ("Dutch (nl)", Some("nl")),
    ("Polish (pl)", Some("pl")),
    ("Chinese (zh)", Some("zh")),
    ("Japanese (ja)", Some("ja")),
    ("Korean (ko)", Some("ko")),
    ("Vietnamese (vi)", Some("vi")),
    ("Arabic (ar)", Some("ar")),
];

/// Overwrite confirmation state surfaced to the UI before clobbering existing files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverwritePrompt {
    pub existing_paths: Vec<PathBuf>,
}

/// Backend seam allowing tests to inject fake `MediaDecoder` / `Transcriber` implementations.
pub trait GuiBackend: Send + Sync {
    fn is_ffmpeg_available(&self, settings: &GuiSettings) -> bool {
        FfmpegMediaDecoder::new(settings.ffmpeg_path.clone())
            .resolve_executable()
            .is_ok()
    }

    fn install_ffmpeg(
        &self,
        cancel: &CancellationToken,
        on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<PathBuf, CoreError> {
        let installer = FfmpegInstaller::default_for_app()?;
        installer.install(cancel, on_progress)
    }

    fn create_decoder(&self, settings: &GuiSettings) -> Result<Box<dyn MediaDecoder>, CoreError>;

    fn create_transcriber(
        &self,
        settings: &GuiSettings,
        cancel: &CancellationToken,
        on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<Arc<dyn Transcriber>, CoreError>;
}

/// Default production backend using `FfmpegMediaDecoder`, `ModelManager`, and `LocalTranscriber`.
#[derive(Debug, Default)]
pub struct DefaultLocalBackend;

impl GuiBackend for DefaultLocalBackend {
    fn create_decoder(&self, settings: &GuiSettings) -> Result<Box<dyn MediaDecoder>, CoreError> {
        Ok(Box::new(FfmpegMediaDecoder::new(
            settings.ffmpeg_path.clone(),
        )))
    }

    fn create_transcriber(
        &self,
        settings: &GuiSettings,
        cancel: &CancellationToken,
        on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<Arc<dyn Transcriber>, CoreError> {
        let manager = ModelManager::default_for_app()?;
        let model_path = manager.resolve_model(&settings.model_spec(), cancel, on_progress)?;
        Ok(Arc::new(LocalTranscriber::load(&model_path)?))
    }
}

enum WorkerEvent {
    Progress(ProgressEvent),
    FfmpegInstalled {
        path: PathBuf,
    },
    Finished {
        ok_count: usize,
        fail_count: usize,
        preview_text: String,
        last_error: Option<String>,
        cancelled: bool,
    },
    Failed(String),
}

/// Pure-Rust GUI state and controller owning settings, queue, worker channel, and preview.
pub struct GuiController {
    pub settings: GuiSettings,
    pub settings_path: Option<PathBuf>,
    pub queue: Vec<PathBuf>,
    pub is_running: bool,
    pub is_installing_ffmpeg: bool,
    pub ffmpeg_missing_prompt: bool,
    pub progress: f32,
    pub status_text: String,
    pub preview_text: String,
    pub overwrite_prompt: Option<OverwritePrompt>,
    cancel_token: Option<CancellationToken>,
    worker_rx: Option<mpsc::Receiver<WorkerEvent>>,
}

impl Default for GuiController {
    fn default() -> Self {
        Self::new()
    }
}

impl GuiController {
    /// Creates a `GuiController` backed by the OS-standard config path.
    pub fn new() -> Self {
        let settings_path = default_settings_path();
        let settings = settings_path
            .as_deref()
            .map(load_settings)
            .unwrap_or_default();
        let mut ctrl = Self {
            settings,
            settings_path,
            queue: Vec::new(),
            is_running: false,
            is_installing_ffmpeg: false,
            ffmpeg_missing_prompt: false,
            progress: 0.0,
            status_text: "Ready".to_string(),
            preview_text: String::new(),
            overwrite_prompt: None,
            cancel_token: None,
            worker_rx: None,
        };
        ctrl.check_ffmpeg_on_launch(&DefaultLocalBackend);
        ctrl
    }

    /// Creates a `GuiController` using an explicit settings file path (for tests).
    pub fn with_settings_path(path: PathBuf) -> Self {
        let settings = load_settings(&path);
        Self {
            settings,
            settings_path: Some(path),
            queue: Vec::new(),
            is_running: false,
            is_installing_ffmpeg: false,
            ffmpeg_missing_prompt: false,
            progress: 0.0,
            status_text: "Ready".to_string(),
            preview_text: String::new(),
            overwrite_prompt: None,
            cancel_token: None,
            worker_rx: None,
        }
    }

    /// Checks whether `ffmpeg` is available on launch and opens the install prompt if missing.
    pub fn check_ffmpeg_on_launch(&mut self, backend: &dyn GuiBackend) {
        self.ffmpeg_missing_prompt = !backend.is_ffmpeg_available(&self.settings);
    }

    /// Dismisses the missing-`ffmpeg` prompt.
    pub fn dismiss_ffmpeg_prompt(&mut self) {
        self.ffmpeg_missing_prompt = false;
    }

    /// Updates `settings.ffmpeg_path`, re-checks availability, and closes the prompt if valid.
    pub fn set_ffmpeg_path(&mut self, path: Option<PathBuf>) {
        self.settings.ffmpeg_path = path;
        if DefaultLocalBackend.is_ffmpeg_available(&self.settings) {
            self.ffmpeg_missing_prompt = false;
        }
        let _ = self.save_settings();
    }

    /// Starts downloading and installing `ffmpeg` in the background using `DefaultLocalBackend`.
    pub fn start_install_ffmpeg(&mut self) {
        self.start_install_ffmpeg_with_backend(Arc::new(DefaultLocalBackend));
    }

    /// Starts downloading and installing `ffmpeg` in the background using an injected backend.
    pub fn start_install_ffmpeg_with_backend(&mut self, backend: Arc<dyn GuiBackend>) {
        if self.is_running || self.is_installing_ffmpeg {
            return;
        }
        let cancel = CancellationToken::new();
        let worker_cancel = cancel.clone();
        let (tx, rx) = mpsc::channel();

        self.is_installing_ffmpeg = true;
        self.progress = 0.0;
        self.status_text = "Installing ffmpeg...".to_string();
        self.cancel_token = Some(cancel);
        self.worker_rx = Some(rx);

        thread::spawn(move || {
            let progress_tx = tx.clone();
            let cb = move |ev: ProgressEvent| {
                let _ = progress_tx.send(WorkerEvent::Progress(ev));
            };
            match backend.install_ffmpeg(&worker_cancel, Some(&cb)) {
                Ok(path) => {
                    let _ = tx.send(WorkerEvent::FfmpegInstalled { path });
                }
                Err(CoreError::Cancelled) => {
                    let _ = tx.send(WorkerEvent::Failed(
                        "ffmpeg installation cancelled".to_string(),
                    ));
                }
                Err(err) => {
                    let _ = tx.send(WorkerEvent::Failed(err.to_string()));
                }
            }
        });
    }

    /// Adds Media Sources to the queue, ignoring duplicates.
    pub fn add_media_sources(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for path in paths {
            if !self.queue.contains(&path) {
                self.queue.push(path);
            }
        }
    }

    /// Removes a Media Source at `index` from the queue.
    pub fn remove_media_source(&mut self, index: usize) {
        if index < self.queue.len() {
            self.queue.remove(index);
        }
    }

    /// Clears all queued Media Sources.
    pub fn clear_queue(&mut self) {
        self.queue.clear();
    }

    /// Returns the list of enabled `OutputFormat`s from `settings`.
    pub fn selected_formats(&self) -> Vec<OutputFormat> {
        let mut formats = Vec::new();
        if self.settings.format_srt {
            formats.push(OutputFormat::Srt);
        }
        if self.settings.format_vtt {
            formats.push(OutputFormat::Vtt);
        }
        if self.settings.format_txt {
            formats.push(OutputFormat::Txt {
                timestamps: self.settings.txt_timestamps,
            });
        }
        formats
    }

    /// Returns all planned output paths that already exist on disk.
    pub fn find_existing_outputs(&self) -> Vec<PathBuf> {
        let formats = self.selected_formats();
        let mut existing = Vec::new();
        for path in &self.queue {
            let source = MediaSource::new(path);
            for fmt in &formats {
                let target = default_output_path(&source, *fmt);
                if target.exists() {
                    existing.push(target);
                }
            }
        }
        existing
    }

    /// Starts transcription with the default local backend, prompting if outputs exist.
    pub fn start(&mut self) {
        self.start_with_backend(Arc::new(DefaultLocalBackend));
    }

    /// Starts transcription with an injected `GuiBackend`, prompting if outputs exist.
    pub fn start_with_backend(&mut self, backend: Arc<dyn GuiBackend>) {
        if self.is_running {
            return;
        }
        if self.queue.is_empty() {
            self.status_text = "Add at least one Media Source first.".to_string();
            return;
        }
        let formats = self.selected_formats();
        if formats.is_empty() {
            self.status_text = "Select at least one output format.".to_string();
            return;
        }

        let existing = self.find_existing_outputs();
        if !existing.is_empty() {
            self.overwrite_prompt = Some(OverwritePrompt {
                existing_paths: existing,
            });
            self.status_text = "Waiting for overwrite confirmation...".to_string();
            return;
        }

        self.launch_worker(backend, false);
    }

    /// Confirms overwriting existing output files and launches the worker.
    pub fn confirm_overwrite(&mut self, backend: Arc<dyn GuiBackend>) {
        self.overwrite_prompt = None;
        self.launch_worker(backend, true);
    }

    /// Cancels the overwrite prompt without modifying existing files.
    pub fn cancel_overwrite(&mut self) {
        self.overwrite_prompt = None;
        self.status_text = "Ready".to_string();
    }

    /// Signals cooperative cancellation to the active worker.
    pub fn cancel_job(&mut self) {
        if let Some(token) = &self.cancel_token {
            token.cancel();
            self.status_text = "Cancelling...".to_string();
        }
    }

    /// Polls the background worker channel and updates progress, status, and preview.
    pub fn poll_worker(&mut self) {
        let Some(rx) = self.worker_rx.take() else {
            return;
        };

        let mut finished = false;
        while let Ok(event) = rx.try_recv() {
            match event {
                WorkerEvent::Progress(ev) => self.apply_progress_event(ev),
                WorkerEvent::FfmpegInstalled { path } => {
                    self.ffmpeg_missing_prompt = false;
                    self.progress = 1.0;
                    self.status_text = format!("Installed ffmpeg to {}", path.display());
                    finished = true;
                }
                WorkerEvent::Finished {
                    ok_count,
                    fail_count,
                    preview_text,
                    last_error,
                    cancelled,
                } => {
                    if !preview_text.is_empty() {
                        self.preview_text = preview_text;
                    }
                    if cancelled {
                        self.status_text = "Cancelled".to_string();
                    } else if fail_count == 0 {
                        self.progress = 1.0;
                        self.status_text = format!("Done ({ok_count} file(s) succeeded)");
                    } else {
                        self.status_text = match last_error {
                            Some(err) => {
                                format!("Finished: {ok_count} ok, {fail_count} failed ({err})")
                            }
                            None => format!("Finished: {ok_count} ok, {fail_count} failed"),
                        };
                    }
                    finished = true;
                }
                WorkerEvent::Failed(err) => {
                    self.status_text = format!("Error: {err}");
                    finished = true;
                }
            }
        }

        if finished {
            self.is_running = false;
            self.is_installing_ffmpeg = false;
            self.cancel_token = None;
        } else {
            self.worker_rx = Some(rx);
        }
    }

    /// Writes `self.preview_text` atomically to `path`.
    pub fn save_preview_to(&self, path: &Path) -> Result<(), CoreError> {
        write_atomic(path, self.preview_text.as_bytes(), true)
    }

    /// Persists `self.settings` to `self.settings_path`.
    pub fn save_settings(&self) -> Result<(), CoreError> {
        if let Some(path) = &self.settings_path {
            save_settings(path, &self.settings)?;
        }
        Ok(())
    }

    fn apply_progress_event(&mut self, event: ProgressEvent) {
        match event {
            ProgressEvent::InstallingFfmpeg {
                downloaded_bytes,
                total_bytes,
            } => {
                self.status_text = "Downloading ffmpeg...".to_string();
                if let Some(total) = total_bytes.filter(|&t| t > 0) {
                    self.progress = (downloaded_bytes as f32 / total as f32).clamp(0.0, 1.0);
                }
            }
            ProgressEvent::DownloadingModel {
                model,
                downloaded_bytes,
                total_bytes,
            } => {
                self.status_text = format!("Downloading {model}...");
                if let Some(total) = total_bytes.filter(|&t| t > 0) {
                    self.progress = (downloaded_bytes as f32 / total as f32).clamp(0.0, 1.0);
                }
            }
            ProgressEvent::ExtractingAudio { source } => {
                self.progress = 0.05;
                self.status_text = format!(
                    "Extracting audio: {}",
                    source
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("media")
                );
            }
            ProgressEvent::TranscribingChunk {
                source,
                chunk_index,
                total_chunks,
            } => {
                let frac = if total_chunks > 0 {
                    chunk_index as f32 / total_chunks as f32
                } else {
                    0.5
                };
                self.progress = 0.1 + 0.8 * frac;
                self.status_text = format!(
                    "Transcribing {} (Speech Chunk {chunk_index}/{total_chunks})",
                    source
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("media")
                );
            }
            ProgressEvent::WritingOutputs { source, .. } => {
                self.progress = 0.95;
                self.status_text = format!(
                    "Writing outputs: {}",
                    source
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("media")
                );
            }
            ProgressEvent::Completed { .. } => {
                self.progress = 1.0;
            }
        }
    }

    fn launch_worker(&mut self, backend: Arc<dyn GuiBackend>, overwrite: bool) {
        let _ = self.save_settings();

        let formats = self.selected_formats();
        let style = if self.settings.verbatim {
            TranscriptStyle::Verbatim
        } else {
            TranscriptStyle::Clean
        };
        let cue_options = CueFormatOptions {
            max_line_chars: self.settings.max_line_chars.max(1),
            max_cue_duration: Duration::from_secs_f64(self.settings.max_cue_duration_secs.max(1.0)),
            ..CueFormatOptions::default()
        };
        let transcribe_options = TranscribeOptions {
            language: self.settings.language.clone(),
            style,
        };

        let requests: Vec<PipelineRequest> = self
            .queue
            .iter()
            .map(|src| {
                let mut req = PipelineRequest::new(MediaSource::new(src));
                req.formats = Some(formats.clone());
                req.timestamps = self.settings.txt_timestamps;
                req.overwrite = overwrite;
                req.stream_index = self.settings.audio_track;
                req.options = transcribe_options.clone();
                req.cue_options = cue_options;
                req
            })
            .collect();

        let settings_snapshot = self.settings.clone();
        let cancel = CancellationToken::new();
        let worker_cancel = cancel.clone();
        let (tx, rx) = mpsc::channel();

        self.is_running = true;
        self.progress = 0.0;
        self.status_text = "Starting...".to_string();
        self.cancel_token = Some(cancel);
        self.worker_rx = Some(rx);

        thread::spawn(move || {
            let progress_tx = tx.clone();
            let cb = move |ev: ProgressEvent| {
                let _ = progress_tx.send(WorkerEvent::Progress(ev));
            };

            let decoder = match backend.create_decoder(&settings_snapshot) {
                Ok(d) => d,
                Err(err) => {
                    let _ = tx.send(WorkerEvent::Failed(err.to_string()));
                    return;
                }
            };
            let transcriber =
                match backend.create_transcriber(&settings_snapshot, &worker_cancel, Some(&cb)) {
                    Ok(t) => t,
                    Err(err) => {
                        let _ = tx.send(WorkerEvent::Failed(err.to_string()));
                        return;
                    }
                };

            let chunker = SilenceBoundaryChunker::default();
            let outcomes = run_batch_pipeline(
                &requests,
                decoder.as_ref(),
                &chunker,
                transcriber.as_ref(),
                &worker_cancel,
                Some(&cb),
            );

            let mut ok_count = 0usize;
            let mut fail_count = 0usize;
            let mut preview_text = String::new();
            let mut last_error = None;
            let mut cancelled = worker_cancel.is_cancelled();

            for item in outcomes {
                match item.result {
                    Ok(outcome) => {
                        ok_count += 1;
                        if preview_text.is_empty() {
                            if let Some((_, first_path)) = outcome.outputs.first() {
                                if let Ok(text) = fs::read_to_string(first_path) {
                                    preview_text = text;
                                }
                            }
                        }
                    }
                    Err(CoreError::Cancelled) => {
                        cancelled = true;
                    }
                    Err(err) => {
                        fail_count += 1;
                        last_error = Some(err.to_string());
                    }
                }
            }

            let _ = tx.send(WorkerEvent::Finished {
                ok_count,
                fail_count,
                preview_text,
                last_error,
                cancelled,
            });
        });
    }
}
