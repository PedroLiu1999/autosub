use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use autosub_core::{
    AudioStream, CancellationToken, CoreError, MediaDecoder, MediaSource, ProgressEvent,
    SpeechChunk, TranscribeOptions, Transcriber, Transcript, WordSpan,
};
use autosub_gui::{GuiBackend, GuiController, GuiSettings};

struct FakeDecoder;
impl MediaDecoder for FakeDecoder {
    fn decode(&self, _source: &MediaSource, stream_index: usize) -> Result<AudioStream, CoreError> {
        Ok(AudioStream {
            samples: vec![0.2; 160],
            sample_rate: 16_000,
            stream_index,
        })
    }
}

struct FakeTranscriber;
impl Transcriber for FakeTranscriber {
    fn transcribe(
        &self,
        _chunk: &SpeechChunk,
        options: &TranscribeOptions,
    ) -> Result<Transcript, CoreError> {
        Ok(Transcript {
            spans: vec![
                WordSpan {
                    text: "Hello".into(),
                    start: Duration::from_millis(0),
                    end: Duration::from_millis(500),
                },
                WordSpan {
                    text: "GUI.".into(),
                    start: Duration::from_millis(550),
                    end: Duration::from_millis(1_100),
                },
            ],
            language: Some("en".into()),
            style: options.style,
        })
    }
}

struct SlowTranscriber {
    started: Arc<Mutex<bool>>,
}
impl Transcriber for SlowTranscriber {
    fn transcribe(
        &self,
        _chunk: &SpeechChunk,
        options: &TranscribeOptions,
    ) -> Result<Transcript, CoreError> {
        *self.started.lock().unwrap() = true;
        std::thread::sleep(Duration::from_millis(80));
        Ok(Transcript {
            spans: vec![],
            language: None,
            style: options.style,
        })
    }
}

struct FakeBackend {
    transcriber: Arc<dyn Transcriber>,
}

impl GuiBackend for FakeBackend {
    fn create_decoder(&self, _settings: &GuiSettings) -> Result<Box<dyn MediaDecoder>, CoreError> {
        Ok(Box::new(FakeDecoder))
    }

    fn create_transcriber(
        &self,
        _settings: &GuiSettings,
        _cancel: &CancellationToken,
        _on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<Arc<dyn Transcriber>, CoreError> {
        Ok(Arc::clone(&self.transcriber))
    }
}

fn temp_test_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("autosub-gui-test-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

fn wait_until_idle(ctrl: &mut GuiController) {
    for _ in 0..100 {
        ctrl.poll_worker();
        if !ctrl.is_running {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("worker did not finish in time");
}

#[test]
fn controller_queues_deduplicates_and_persists_settings() {
    let dir = temp_test_dir("queue-settings");
    let cfg_path = dir.join("gui-settings.json");

    let mut ctrl = GuiController::with_settings_path(cfg_path.clone());
    let a = dir.join("a.mp4");
    let b = dir.join("b.mkv");
    ctrl.add_media_sources([a.clone(), b.clone(), a.clone()]);
    assert_eq!(ctrl.queue, vec![a.clone(), b.clone()]);

    ctrl.remove_media_source(0);
    assert_eq!(ctrl.queue, vec![b]);
    ctrl.clear_queue();
    assert!(ctrl.queue.is_empty());

    ctrl.settings.ffmpeg_path = Some(PathBuf::from("/opt/bin/ffmpeg"));
    ctrl.settings.verbatim = true;
    ctrl.settings.format_vtt = true;
    ctrl.save_settings().expect("save settings");

    let reloaded = GuiController::with_settings_path(cfg_path);
    assert_eq!(
        reloaded.settings.ffmpeg_path,
        Some(PathBuf::from("/opt/bin/ffmpeg"))
    );
    assert!(reloaded.settings.verbatim);
    assert!(reloaded.settings.format_vtt);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn controller_prompts_before_overwriting_and_updates_preview_on_confirm() {
    let dir = temp_test_dir("overwrite-preview");
    let media = dir.join("talk.mp4");
    let existing_srt = dir.join("talk.srt");
    fs::write(&media, b"fake").unwrap();
    fs::write(&existing_srt, b"do not destroy").unwrap();

    let backend: Arc<dyn GuiBackend> = Arc::new(FakeBackend {
        transcriber: Arc::new(FakeTranscriber),
    });

    let mut ctrl = GuiController::with_settings_path(dir.join("settings.json"));
    ctrl.add_media_sources([media]);

    // First start must pause for overwrite confirmation.
    ctrl.start_with_backend(Arc::clone(&backend));
    assert!(!ctrl.is_running);
    let prompt = ctrl.overwrite_prompt.as_ref().expect("overwrite prompt");
    assert_eq!(prompt.existing_paths, vec![existing_srt.clone()]);

    // Cancel overwrite preserves existing file.
    ctrl.cancel_overwrite();
    assert!(ctrl.overwrite_prompt.is_none());
    assert_eq!(fs::read_to_string(&existing_srt).unwrap(), "do not destroy");

    // Re-trigger and confirm overwrite.
    ctrl.start_with_backend(Arc::clone(&backend));
    ctrl.confirm_overwrite(backend);
    assert!(ctrl.is_running);

    wait_until_idle(&mut ctrl);

    assert!(ctrl.preview_text.contains("Hello GUI."));
    let written = fs::read_to_string(&existing_srt).unwrap();
    assert!(written.contains("Hello GUI."));

    let saved_copy = dir.join("exported.srt");
    ctrl.save_preview_to(&saved_copy).expect("save preview");
    assert_eq!(fs::read_to_string(&saved_copy).unwrap(), ctrl.preview_text);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn controller_cancels_in_flight_worker_cleanly() {
    let dir = temp_test_dir("cancel-worker");
    let media1 = dir.join("one.mp4");
    let media2 = dir.join("two.mp4");
    fs::write(&media1, b"1").unwrap();
    fs::write(&media2, b"2").unwrap();

    let started = Arc::new(Mutex::new(false));
    let backend: Arc<dyn GuiBackend> = Arc::new(FakeBackend {
        transcriber: Arc::new(SlowTranscriber {
            started: Arc::clone(&started),
        }),
    });

    let mut ctrl = GuiController::with_settings_path(dir.join("settings.json"));
    ctrl.add_media_sources([media1, media2]);
    ctrl.start_with_backend(backend);

    for _ in 0..50 {
        if *started.lock().unwrap() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    ctrl.cancel_job();
    wait_until_idle(&mut ctrl);

    assert!(!dir.join("two.srt").exists());

    let _ = fs::remove_dir_all(&dir);
}

struct MissingFfmpegBackend {
    installed_path: PathBuf,
}

impl GuiBackend for MissingFfmpegBackend {
    fn is_ffmpeg_available(&self, _settings: &GuiSettings) -> bool {
        false
    }

    fn install_ffmpeg(
        &self,
        cancel: &CancellationToken,
        on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<PathBuf, CoreError> {
        cancel.check()?;
        if let Some(cb) = on_progress {
            cb(ProgressEvent::InstallingFfmpeg {
                downloaded_bytes: 50,
                total_bytes: Some(100),
            });
            cb(ProgressEvent::InstallingFfmpeg {
                downloaded_bytes: 100,
                total_bytes: Some(100),
            });
        }
        Ok(self.installed_path.clone())
    }

    fn create_decoder(&self, _settings: &GuiSettings) -> Result<Box<dyn MediaDecoder>, CoreError> {
        Ok(Box::new(FakeDecoder))
    }

    fn create_transcriber(
        &self,
        _settings: &GuiSettings,
        _cancel: &CancellationToken,
        _on_progress: Option<&dyn Fn(ProgressEvent)>,
    ) -> Result<Arc<dyn Transcriber>, CoreError> {
        Ok(Arc::new(FakeTranscriber))
    }
}

#[test]
fn controller_prompts_and_installs_ffmpeg_on_launch_when_missing() {
    let dir = temp_test_dir("ffmpeg-install");
    let installed_path = dir.join("bin").join("ffmpeg");
    let backend = Arc::new(MissingFfmpegBackend {
        installed_path: installed_path.clone(),
    });

    let mut ctrl = GuiController::with_settings_path(dir.join("settings.json"));
    ctrl.check_ffmpeg_on_launch(backend.as_ref());
    assert!(ctrl.ffmpeg_missing_prompt);

    // Dismiss works.
    ctrl.dismiss_ffmpeg_prompt();
    assert!(!ctrl.ffmpeg_missing_prompt);

    // Re-check and install.
    ctrl.check_ffmpeg_on_launch(backend.as_ref());
    assert!(ctrl.ffmpeg_missing_prompt);
    ctrl.start_install_ffmpeg_with_backend(backend);
    assert!(ctrl.is_installing_ffmpeg);

    for _ in 0..100 {
        ctrl.poll_worker();
        if !ctrl.is_installing_ffmpeg {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    assert!(!ctrl.is_installing_ffmpeg);
    assert!(!ctrl.ffmpeg_missing_prompt);
    assert!((ctrl.progress - 1.0).abs() < f32::EPSILON);
    assert!(ctrl.status_text.contains("Installed ffmpeg"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn normalize_user_path_handles_quotes_and_wsl_windows_paths() {
    use autosub_gui::normalize_user_path;

    assert_eq!(
        normalize_user_path("  \"C:\\Users\\peter\\video.mp4\"  ", true),
        Some(PathBuf::from("/mnt/c/Users/peter/video.mp4"))
    );
    assert_eq!(
        normalize_user_path("D:/Media/talk.mkv", true),
        Some(PathBuf::from("/mnt/d/Media/talk.mkv"))
    );
    assert_eq!(
        normalize_user_path("/mnt/c/Users/peter/video.mp4", true),
        Some(PathBuf::from("/mnt/c/Users/peter/video.mp4"))
    );
    assert_eq!(
        normalize_user_path("C:\\Users\\peter\\video.mp4", false),
        Some(PathBuf::from("C:\\Users\\peter\\video.mp4"))
    );
    assert_eq!(normalize_user_path("   ", true), None);
}

#[test]
fn builtin_file_picker_filters_navigates_and_confirms() {
    use autosub_gui::{BuiltInFilePicker, FilePickerPurpose};

    let dir = temp_test_dir("builtin-picker");
    let sub = dir.join("clips");
    fs::create_dir_all(&sub).unwrap();
    let mp4 = sub.join("a.mp4");
    let mkv = sub.join("b.mkv");
    let txt = sub.join("notes.txt");
    fs::write(&mp4, b"1").unwrap();
    fs::write(&mkv, b"2").unwrap();
    fs::write(&txt, b"3").unwrap();

    let mut picker = BuiltInFilePicker::open(FilePickerPurpose::AddMediaSources, Some(dir.clone()));
    assert!(picker.entries.iter().any(|e| e.is_dir && e.name == "clips"));

    picker.navigate_to(sub.clone());
    let file_names: Vec<&str> = picker
        .entries
        .iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(file_names, vec!["a.mp4", "b.mkv"]);

    picker.toggle_select(mp4.clone());
    picker.toggle_select(mkv.clone());
    assert_eq!(picker.confirm(), Some(vec![mp4, mkv]));

    // Save mode resolves current_dir + save_filename
    let mut save_picker =
        BuiltInFilePicker::open(FilePickerPurpose::SavePreview, Some(sub.clone()));
    save_picker.save_filename = "out.vtt".to_string();
    assert_eq!(save_picker.confirm(), Some(vec![sub.join("out.vtt")]));

    let _ = fs::remove_dir_all(&dir);
}
