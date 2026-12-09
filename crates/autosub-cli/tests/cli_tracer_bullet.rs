use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use autosub_cli::{run_with_ffmpeg_and_transcriber, run_with_seams};
use autosub_core::{
    AudioStream, CoreError, MediaDecoder, MediaSource, SpeechChunk, TranscribeOptions, Transcriber,
    Transcript, WordSpan,
};

struct FakeDecoder;

impl MediaDecoder for FakeDecoder {
    fn decode(&self, _source: &MediaSource, stream_index: usize) -> Result<AudioStream, CoreError> {
        Ok(AudioStream {
            samples: vec![0.0; 160],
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
                    text: "CLI".into(),
                    start: Duration::from_millis(100),
                    end: Duration::from_millis(400),
                },
                WordSpan {
                    text: "works.".into(),
                    start: Duration::from_millis(450),
                    end: Duration::from_millis(900),
                },
            ],
            language: Some("en".into()),
            style: options.style,
        })
    }
}

fn temp_test_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("autosub-cli-test-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn cli_writes_default_srt_next_to_media_source() {
    let dir = temp_test_dir("default");
    let media = dir.join("demo.mp4");
    fs::write(&media, b"fake").expect("write media");

    let args = ["autosub", media.to_str().unwrap()];
    let outcome = run_with_seams(args, &FakeDecoder, &FakeTranscriber).expect("cli succeeds");

    let expected = dir.join("demo.srt");
    assert_eq!(outcome.output_path, expected);
    let srt = fs::read_to_string(&expected).expect("read srt");
    assert!(srt.contains("00:00:00,100 --> 00:00:01,100\nCLI works."));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_supports_explicit_output_and_overwrite_short_flag() {
    let dir = temp_test_dir("explicit-overwrite");
    let media = dir.join("demo.mp4");
    let out = dir.join("subtitles.srt");
    fs::write(&media, b"fake").expect("write media");
    fs::write(&out, b"existing").expect("write existing");

    // Without -y / --overwrite: fails.
    let args = [
        "autosub",
        media.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ];
    assert!(run_with_seams(args, &FakeDecoder, &FakeTranscriber).is_err());
    assert_eq!(fs::read_to_string(&out).unwrap(), "existing");

    // With -y: succeeds and overwrites.
    let args_overwrite = [
        "autosub",
        media.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "-y",
    ];
    run_with_seams(args_overwrite, &FakeDecoder, &FakeTranscriber).expect("overwrite succeeds");
    let srt = fs::read_to_string(&out).unwrap();
    assert!(srt.contains("CLI works."));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_propagates_max_line_chars_and_max_cue_duration_overrides() {
    struct LongTranscriber;
    impl Transcriber for LongTranscriber {
        fn transcribe(
            &self,
            _chunk: &SpeechChunk,
            options: &TranscribeOptions,
        ) -> Result<Transcript, CoreError> {
            Ok(Transcript {
                spans: vec![
                    WordSpan {
                        text: "Alpha".into(),
                        start: Duration::from_millis(0),
                        end: Duration::from_millis(1_000),
                    },
                    WordSpan {
                        text: "Beta".into(),
                        start: Duration::from_millis(1_100),
                        end: Duration::from_millis(2_100),
                    },
                    WordSpan {
                        text: "Gamma".into(),
                        start: Duration::from_millis(2_200),
                        end: Duration::from_millis(3_200),
                    },
                    WordSpan {
                        text: "Delta".into(),
                        start: Duration::from_millis(3_300),
                        end: Duration::from_millis(4_300),
                    },
                ],
                language: Some("en".into()),
                style: options.style,
            })
        }
    }

    let dir = temp_test_dir("cue-overrides");
    let media = dir.join("demo.mp4");
    fs::write(&media, b"fake").expect("write media");

    let args = [
        "autosub",
        media.to_str().unwrap(),
        "--max-line-chars",
        "10",
        "--max-cue-duration",
        "2.5",
    ];
    let outcome = run_with_seams(args, &FakeDecoder, &LongTranscriber).expect("cli succeeds");
    assert!(outcome.track.cues.len() >= 2);
    for cue in &outcome.track.cues {
        assert!(cue.end - cue.start <= Duration::from_millis(2_500));
        for line in &cue.lines {
            assert!(line.len() <= 10);
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_supports_multi_format_and_timestamps_and_extension_inference() {
    let dir = temp_test_dir("multi-format-cli");
    let media = dir.join("talk.mp4");
    fs::write(&media, b"fake").expect("write media");

    // Multi-format --format srt,vtt,txt --timestamps
    let args = [
        "autosub",
        media.to_str().unwrap(),
        "--format",
        "srt,vtt,txt",
        "--timestamps",
    ];
    let outcome = run_with_seams(args, &FakeDecoder, &FakeTranscriber).expect("multi-format cli");
    assert_eq!(outcome.outputs.len(), 3);
    assert!(dir.join("talk.srt").exists());
    assert!(dir.join("talk.vtt").exists());
    assert_eq!(
        fs::read_to_string(dir.join("talk.txt")).unwrap(),
        "[00:00:00] CLI works.\n"
    );

    // -o custom.txt without --format infers txt
    let custom_txt = dir.join("custom.txt");
    let args_infer = [
        "autosub",
        media.to_str().unwrap(),
        "-o",
        custom_txt.to_str().unwrap(),
    ];
    run_with_seams(args_infer, &FakeDecoder, &FakeTranscriber).expect("infer txt");
    assert_eq!(fs::read_to_string(&custom_txt).unwrap(), "CLI works.\n");

    // -o with multiple formats must fail validation
    let bad_path = dir.join("bad.srt");
    let args_bad = [
        "autosub",
        media.to_str().unwrap(),
        "-o",
        bad_path.to_str().unwrap(),
        "--format",
        "srt,vtt",
    ];
    assert!(run_with_seams(args_bad, &FakeDecoder, &FakeTranscriber).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_reports_actionable_error_when_ffmpeg_path_is_missing() {
    let dir = temp_test_dir("missing-ffmpeg-cli");
    let media = dir.join("demo.mp4");
    fs::write(&media, b"fake").expect("write media");
    let missing_ffmpeg = dir.join("missing-ffmpeg");

    let args = [
        "autosub",
        media.to_str().unwrap(),
        "--ffmpeg-path",
        missing_ffmpeg.to_str().unwrap(),
        "--audio-track",
        "2",
    ];
    let err = run_with_ffmpeg_and_transcriber(args, &FakeTranscriber).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("ffmpeg"), "expected ffmpeg in error: {msg}");
    assert!(
        msg.contains("--ffmpeg-path"),
        "expected --ffmpeg-path in error: {msg}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_propagates_language_and_verbatim_flags() {
    use autosub_core::TranscriptStyle;

    let dir = temp_test_dir("lang-verbatim");
    let media = dir.join("demo.mp4");
    fs::write(&media, b"fake").expect("write media");

    let args = [
        "autosub",
        media.to_str().unwrap(),
        "--language",
        "ja",
        "--verbatim",
        "--model",
        "cohere-transcribe-2.0",
    ];
    let outcome = run_with_seams(args, &FakeDecoder, &FakeTranscriber).expect("cli succeeds");
    assert_eq!(outcome.transcript.style, TranscriptStyle::Verbatim);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_accepts_install_ffmpeg_flag() {
    use autosub_cli::CliArgs;
    use clap::Parser;

    let parsed = CliArgs::try_parse_from(["autosub", "video.mp4", "--install-ffmpeg"])
        .expect("parse --install-ffmpeg");
    assert!(parsed.install_ffmpeg);
}
