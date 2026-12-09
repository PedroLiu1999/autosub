use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use autosub_cli::run_batch_with_seams;
use autosub_core::{
    AudioStream, CancellationToken, CoreError, MediaDecoder, MediaSource, SpeechChunk,
    TranscribeOptions, Transcriber, Transcript, WordSpan,
};

struct PartialFailDecoder;

impl MediaDecoder for PartialFailDecoder {
    fn decode(&self, source: &MediaSource, stream_index: usize) -> Result<AudioStream, CoreError> {
        if source.path().to_string_lossy().contains("broken") {
            return Err(CoreError::MediaDecode("broken stream".into()));
        }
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
            spans: vec![WordSpan {
                text: "Done.".into(),
                start: Duration::from_millis(0),
                end: Duration::from_millis(500),
            }],
            language: Some("en".into()),
            style: options.style,
        })
    }
}

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "autosub-multifile-cli-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn cli_processes_multiple_media_sources_and_writes_all_formats() {
    let dir = temp_test_dir("multi-ok");
    let a = dir.join("a.mp4");
    let b = dir.join("b.mkv");
    fs::write(&a, b"a").unwrap();
    fs::write(&b, b"b").unwrap();

    let args = [
        "autosub",
        a.to_str().unwrap(),
        b.to_str().unwrap(),
        "--format",
        "srt,vtt",
    ];
    let token = CancellationToken::new();
    let report = run_batch_with_seams(args, &PartialFailDecoder, &FakeTranscriber, &token, None)
        .expect("all files succeed");

    assert_eq!(report.outcomes.len(), 2);
    assert!(report.all_succeeded());
    assert!(dir.join("a.srt").exists());
    assert!(dir.join("a.vtt").exists());
    assert!(dir.join("b.srt").exists());
    assert!(dir.join("b.vtt").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_continues_remaining_files_on_failure_and_reports_partial_failure() {
    let dir = temp_test_dir("multi-partial");
    let broken = dir.join("broken.mp4");
    let valid = dir.join("valid.mp4");
    fs::write(&broken, b"bad").unwrap();
    fs::write(&valid, b"ok").unwrap();

    let args = ["autosub", broken.to_str().unwrap(), valid.to_str().unwrap()];
    let token = CancellationToken::new();
    let report = run_batch_with_seams(args, &PartialFailDecoder, &FakeTranscriber, &token, None)
        .expect("batch returns report");

    assert!(!report.all_succeeded());
    assert!(report.outcomes[0].result.is_err());
    assert!(report.outcomes[1].result.is_ok());
    assert!(!dir.join("broken.srt").exists());
    assert!(dir.join("valid.srt").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_rejects_output_flag_with_multiple_media_sources() {
    let dir = temp_test_dir("multi-reject-o");
    let a = dir.join("a.mp4");
    let b = dir.join("b.mp4");
    let out = dir.join("out.srt");
    fs::write(&a, b"a").unwrap();
    fs::write(&b, b"b").unwrap();

    let args = [
        "autosub",
        a.to_str().unwrap(),
        b.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ];
    let token = CancellationToken::new();
    assert!(
        run_batch_with_seams(args, &PartialFailDecoder, &FakeTranscriber, &token, None).is_err()
    );

    let _ = fs::remove_dir_all(&dir);
}
