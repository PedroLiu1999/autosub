use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use autosub_core::{
    run_srt_pipeline, write_atomic, AudioStream, CoreError, MediaDecoder, MediaSource,
    PipelineRequest, SpeechChunk, SubtitleTrack, TranscribeOptions, Transcriber, Transcript,
    TranscriptStyle, WordSpan,
};

struct FakeDecoder {
    stream: AudioStream,
}

impl MediaDecoder for FakeDecoder {
    fn decode(&self, _source: &MediaSource, stream_index: usize) -> Result<AudioStream, CoreError> {
        let mut out = self.stream.clone();
        out.stream_index = stream_index;
        Ok(out)
    }
}

struct FailingDecoder;

impl MediaDecoder for FailingDecoder {
    fn decode(&self, source: &MediaSource, _stream_index: usize) -> Result<AudioStream, CoreError> {
        Err(CoreError::MediaDecode(format!(
            "cannot decode {}",
            source.path().display()
        )))
    }
}

struct FakeTranscriber {
    spans: Vec<WordSpan>,
    language: Option<String>,
}

impl Transcriber for FakeTranscriber {
    fn transcribe(
        &self,
        _chunk: &SpeechChunk,
        options: &TranscribeOptions,
    ) -> Result<Transcript, CoreError> {
        Ok(Transcript {
            spans: self.spans.clone(),
            language: self.language.clone(),
            style: options.style,
        })
    }
}

fn temp_test_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("autosub-core-test-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

fn list_dir_entries(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn pipeline_writes_valid_srt_alongside_media_source() {
    let dir = temp_test_dir("default-srt");
    let media_path = dir.join("interview.mp4");
    fs::write(&media_path, b"fake video bytes").expect("write media placeholder");

    let decoder = FakeDecoder {
        stream: AudioStream {
            samples: vec![0.1, -0.1, 0.2],
            sample_rate: 16_000,
            stream_index: 0,
        },
    };
    let transcriber = FakeTranscriber {
        spans: vec![
            WordSpan {
                text: "Hello".into(),
                start: Duration::from_millis(500),
                end: Duration::from_millis(900),
            },
            WordSpan {
                text: "world.".into(),
                start: Duration::from_millis(950),
                end: Duration::from_millis(1_500),
            },
            WordSpan {
                text: "Testing".into(),
                start: Duration::from_millis(3_000),
                end: Duration::from_millis(3_400),
            },
            WordSpan {
                text: "subtitles.".into(),
                start: Duration::from_millis(3_450),
                end: Duration::from_millis(4_100),
            },
        ],
        language: Some("en".into()),
    };

    let request = PipelineRequest::new(MediaSource::new(&media_path));
    let outcome = run_srt_pipeline(&request, &decoder, &transcriber).expect("pipeline succeeds");

    let expected_srt = dir.join("interview.srt");
    assert_eq!(outcome.output_path, expected_srt);
    assert!(expected_srt.exists());

    let content = fs::read_to_string(&expected_srt).expect("read srt");
    assert!(content.contains("1\n00:00:00,500 --> 00:00:01,500\nHello world."));
    assert!(content.contains("2\n00:00:03,000 --> 00:00:04,100\nTesting subtitles."));

    // No leftover temp files in directory.
    let mut entries = list_dir_entries(&dir);
    entries.sort();
    assert_eq!(entries, vec!["interview.mp4", "interview.srt"]);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_respects_explicit_output_path_and_overwrite_guard() {
    let dir = temp_test_dir("overwrite-guard");
    let media_path = dir.join("talk.mkv");
    let explicit_out = dir.join("custom.srt");
    fs::write(&media_path, b"fake").expect("write media");
    fs::write(&explicit_out, b"hand-edited subtitles").expect("write existing srt");

    let decoder = FakeDecoder {
        stream: AudioStream {
            samples: vec![0.0; 160],
            sample_rate: 16_000,
            stream_index: 0,
        },
    };
    let transcriber = FakeTranscriber {
        spans: vec![WordSpan {
            text: "Replaced.".into(),
            start: Duration::from_millis(0),
            end: Duration::from_millis(1_000),
        }],
        language: Some("en".into()),
    };

    // Without overwrite: must fail and preserve existing file.
    let mut request = PipelineRequest::new(MediaSource::new(&media_path));
    request.output_path = Some(explicit_out.clone());
    let err = run_srt_pipeline(&request, &decoder, &transcriber).unwrap_err();
    assert!(
        matches!(err, CoreError::OutputExists { .. }),
        "expected OutputExists error, got {err:?}"
    );
    assert_eq!(
        fs::read_to_string(&explicit_out).expect("read existing"),
        "hand-edited subtitles"
    );

    // With overwrite: must replace file atomically.
    request.overwrite = true;
    run_srt_pipeline(&request, &decoder, &transcriber).expect("overwrite succeeds");
    let updated = fs::read_to_string(&explicit_out).expect("read updated");
    assert!(updated.contains("Replaced."));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn atomic_write_leaves_no_temp_files_on_error() {
    let dir = temp_test_dir("atomic-cleanup");
    // Target whose parent directory does not exist should fail cleanly without leaving temp files.
    let missing_parent = dir.join("nonexistent").join("out.srt");
    let err = write_atomic(
        &missing_parent,
        b"1\n00:00:00,000 --> 00:00:01,000\nHi\n",
        false,
    );
    assert!(err.is_err());

    // Target is an existing directory: rename over a directory fails on Linux, temp file must be cleaned up.
    let dir_target = dir.join("subdir");
    fs::create_dir_all(&dir_target).expect("create subdir");
    let err = write_atomic(&dir_target, b"data", true);
    assert!(err.is_err());

    let entries = list_dir_entries(&dir);
    assert_eq!(entries, vec!["subdir"]);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn failing_decoder_leaves_no_output_or_temp_files() {
    let dir = temp_test_dir("decoder-fail");
    let media_path = dir.join("broken.mp4");
    fs::write(&media_path, b"bad").expect("write media");

    let transcriber = FakeTranscriber {
        spans: vec![],
        language: None,
    };
    let request = PipelineRequest::new(MediaSource::new(&media_path));
    let err = run_srt_pipeline(&request, &FailingDecoder, &transcriber).unwrap_err();
    assert!(matches!(err, CoreError::MediaDecode(_)));

    let entries = list_dir_entries(&dir);
    assert_eq!(entries, vec!["broken.mp4"]);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn subtitle_track_renders_valid_srt_timestamps_and_monotonic_cues() {
    let transcript = Transcript {
        spans: vec![
            WordSpan {
                text: "First".into(),
                start: Duration::from_millis(3_661_005), // 01:01:01,005
                end: Duration::from_millis(3_661_500),
            },
            WordSpan {
                text: "cue.".into(),
                start: Duration::from_millis(3_661_600),
                end: Duration::from_millis(3_662_250),
            },
        ],
        language: Some("en".into()),
        style: TranscriptStyle::Clean,
    };

    let track = SubtitleTrack::from_transcript(&transcript);
    assert_eq!(track.cues.len(), 1);
    let srt = track.to_srt();
    assert_eq!(srt, "1\n01:01:01,005 --> 01:01:02,250\nFirst cue.\n");
}
