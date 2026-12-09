use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use autosub_core::{
    run_pipeline, AudioStream, CoreError, MediaDecoder, MediaSource, OutputFormat, PipelineRequest,
    SpeechChunk, SubtitleTrack, TranscribeOptions, Transcriber, Transcript, TranscriptStyle,
    WordSpan,
};

struct FakeDecoder;

impl MediaDecoder for FakeDecoder {
    fn decode(&self, _source: &MediaSource, stream_index: usize) -> Result<AudioStream, CoreError> {
        Ok(AudioStream {
            samples: vec![0.1; 160],
            sample_rate: 16_000,
            stream_index,
        })
    }
}

struct CountingTranscriber {
    calls: AtomicUsize,
    spans: Vec<WordSpan>,
}

impl Transcriber for CountingTranscriber {
    fn transcribe(
        &self,
        _chunk: &SpeechChunk,
        options: &TranscribeOptions,
    ) -> Result<Transcript, CoreError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Transcript {
            spans: self.spans.clone(),
            language: Some("en".into()),
            style: options.style,
        })
    }
}

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "autosub-multiformat-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn webvtt_starts_with_header_and_uses_dot_milliseconds() {
    let transcript = Transcript {
        spans: vec![
            WordSpan {
                text: "Hello".into(),
                start: Duration::from_millis(1_234),
                end: Duration::from_millis(1_600),
            },
            WordSpan {
                text: "WebVTT.".into(),
                start: Duration::from_millis(1_650),
                end: Duration::from_millis(2_500),
            },
        ],
        language: Some("en".into()),
        style: TranscriptStyle::Clean,
    };

    let track = SubtitleTrack::from_transcript(&transcript);
    let vtt = track.to_vtt();
    assert!(vtt.starts_with("WEBVTT\n\n"));
    assert!(vtt.contains("00:00:01.234 --> 00:00:02.500\nHello WebVTT.\n"));
    assert!(!vtt.contains(','));
}

#[test]
fn transcript_mode_renders_paragraphs_with_optional_timestamps() {
    let transcript = Transcript {
        spans: vec![
            WordSpan {
                text: "First".into(),
                start: Duration::from_secs(5),
                end: Duration::from_secs(6),
            },
            WordSpan {
                text: "paragraph.".into(),
                start: Duration::from_secs(6),
                end: Duration::from_secs(7),
            },
            // 2.5s pause triggers a new paragraph.
            WordSpan {
                text: "Second".into(),
                start: Duration::from_millis(9_500),
                end: Duration::from_secs(10),
            },
            WordSpan {
                text: "paragraph.".into(),
                start: Duration::from_secs(10),
                end: Duration::from_secs(11),
            },
        ],
        language: Some("en".into()),
        style: TranscriptStyle::Clean,
    };

    let plain = transcript.to_plain_text(false);
    assert_eq!(plain, "First paragraph.\n\nSecond paragraph.\n");

    let with_ts = transcript.to_plain_text(true);
    assert_eq!(
        with_ts,
        "[00:00:05] First paragraph.\n\n[00:00:09] Second paragraph.\n"
    );
}

#[test]
fn multi_format_pipeline_runs_transcriber_once_and_writes_all_outputs() {
    let dir = temp_test_dir("single-pass");
    let media = dir.join("lecture.mp4");
    fs::write(&media, b"fake").expect("write media");

    let transcriber = CountingTranscriber {
        calls: AtomicUsize::new(0),
        spans: vec![
            WordSpan {
                text: "Single".into(),
                start: Duration::from_millis(500),
                end: Duration::from_millis(1_000),
            },
            WordSpan {
                text: "pass.".into(),
                start: Duration::from_millis(1_050),
                end: Duration::from_millis(1_800),
            },
        ],
    };

    let mut request = PipelineRequest::new(MediaSource::new(&media));
    request.formats = Some(vec![
        OutputFormat::Srt,
        OutputFormat::Vtt,
        OutputFormat::Txt { timestamps: true },
    ]);

    let outcome = run_pipeline(&request, &FakeDecoder, &transcriber).expect("pipeline succeeds");
    assert_eq!(transcriber.calls.load(Ordering::SeqCst), 1);
    assert_eq!(outcome.outputs.len(), 3);

    let srt = fs::read_to_string(dir.join("lecture.srt")).expect("read srt");
    let vtt = fs::read_to_string(dir.join("lecture.vtt")).expect("read vtt");
    let txt = fs::read_to_string(dir.join("lecture.txt")).expect("read txt");

    assert!(srt.contains("00:00:00,500 --> 00:00:01,800\nSingle pass."));
    assert!(vtt.starts_with("WEBVTT\n\n"));
    assert!(vtt.contains("00:00:00.500 --> 00:00:01.800\nSingle pass."));
    assert_eq!(txt, "[00:00:00] Single pass.\n");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_infers_format_from_output_extension_and_rejects_o_with_multiple_formats() {
    let dir = temp_test_dir("infer-and-validate");
    let media = dir.join("clip.mp4");
    fs::write(&media, b"fake").expect("write media");

    let transcriber = CountingTranscriber {
        calls: AtomicUsize::new(0),
        spans: vec![WordSpan {
            text: "Inferred.".into(),
            start: Duration::from_millis(0),
            end: Duration::from_millis(1_200),
        }],
    };

    let mut req_vtt = PipelineRequest::new(MediaSource::new(&media));
    req_vtt.output_path = Some(dir.join("notes.vtt"));
    run_pipeline(&req_vtt, &FakeDecoder, &transcriber).expect("vtt inferred");
    let vtt = fs::read_to_string(dir.join("notes.vtt")).expect("read vtt");
    assert!(vtt.starts_with("WEBVTT\n\n"));

    let mut req_invalid = PipelineRequest::new(MediaSource::new(&media));
    req_invalid.output_path = Some(dir.join("out.srt"));
    req_invalid.formats = Some(vec![OutputFormat::Srt, OutputFormat::Vtt]);
    let err = run_pipeline(&req_invalid, &FakeDecoder, &transcriber).unwrap_err();
    assert!(matches!(err, CoreError::InvalidArguments(_)));

    let _ = fs::remove_dir_all(&dir);
}
