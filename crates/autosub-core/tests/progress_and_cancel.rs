use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use autosub_core::{
    run_batch_pipeline, run_pipeline_with_progress, AudioChunker, AudioStream, CancellationToken,
    CoreError, MediaDecoder, MediaSource, PipelineRequest, ProgressEvent, SilenceBoundaryChunker,
    SpeechChunk, TranscribeOptions, Transcriber, Transcript, WordSpan,
};

struct FakeDecoder {
    fail_on_name: Option<String>,
    samples: Vec<f32>,
}

impl MediaDecoder for FakeDecoder {
    fn decode(&self, source: &MediaSource, stream_index: usize) -> Result<AudioStream, CoreError> {
        if let Some(bad) = &self.fail_on_name {
            if source.path().to_string_lossy().contains(bad) {
                return Err(CoreError::MediaDecode(format!(
                    "corrupt media: {}",
                    source.path().display()
                )));
            }
        }
        Ok(AudioStream {
            samples: self.samples.clone(),
            sample_rate: 16_000,
            stream_index,
        })
    }
}

struct CancellingTranscriber {
    cancel_after_chunks: Option<usize>,
    token: CancellationToken,
    calls: Arc<Mutex<usize>>,
}

impl Transcriber for CancellingTranscriber {
    fn transcribe(
        &self,
        _chunk: &SpeechChunk,
        options: &TranscribeOptions,
    ) -> Result<Transcript, CoreError> {
        let mut count = self.calls.lock().unwrap();
        *count += 1;
        if let Some(limit) = self.cancel_after_chunks {
            if *count >= limit {
                self.token.cancel();
            }
        }
        Ok(Transcript {
            spans: vec![WordSpan {
                text: "Ok.".into(),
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
        "autosub-progress-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn progress_events_fire_in_expected_order() {
    let dir = temp_test_dir("progress-order");
    let media = dir.join("clip.mp4");
    fs::write(&media, b"fake").expect("write media");

    // 40 seconds of non-silent audio -> 2 chunks
    let samples = vec![0.2_f32; 40 * 16_000];
    let decoder = FakeDecoder {
        fail_on_name: None,
        samples,
    };
    let token = CancellationToken::new();
    let transcriber = CancellingTranscriber {
        cancel_after_chunks: None,
        token: token.clone(),
        calls: Arc::new(Mutex::new(0)),
    };

    let events = Arc::new(Mutex::new(Vec::new()));
    let events_ref = Arc::clone(&events);
    let cb = move |ev: ProgressEvent| {
        events_ref.lock().unwrap().push(ev);
    };

    let req = PipelineRequest::new(MediaSource::new(&media));
    let chunker = SilenceBoundaryChunker::default();
    run_pipeline_with_progress(&req, &decoder, &chunker, &transcriber, &token, Some(&cb))
        .expect("pipeline ok");

    let recorded = events.lock().unwrap();
    assert_eq!(recorded.len(), 5);
    assert!(matches!(recorded[0], ProgressEvent::ExtractingAudio { .. }));
    assert_eq!(
        recorded[1],
        ProgressEvent::TranscribingChunk {
            source: media.clone(),
            chunk_index: 1,
            total_chunks: 2,
        }
    );
    assert_eq!(
        recorded[2],
        ProgressEvent::TranscribingChunk {
            source: media.clone(),
            chunk_index: 2,
            total_chunks: 2,
        }
    );
    assert!(matches!(
        recorded[3],
        ProgressEvent::WritingOutputs {
            output_count: 1,
            ..
        }
    ));
    assert!(matches!(recorded[4], ProgressEvent::Completed { .. }));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mid_run_cancellation_stops_cleanly_and_leaves_no_output_or_temp_files() {
    let dir = temp_test_dir("cancel-mid-run");
    let media = dir.join("long.mp4");
    fs::write(&media, b"fake").expect("write media");

    struct ThreeChunker;
    impl AudioChunker for ThreeChunker {
        fn chunk(&self, stream: &AudioStream) -> Result<Vec<SpeechChunk>, CoreError> {
            Ok((0..3)
                .map(|i| SpeechChunk {
                    samples: stream.samples.clone(),
                    sample_rate: stream.sample_rate,
                    start_offset: Duration::from_secs(i * 30),
                })
                .collect())
        }
    }

    let decoder = FakeDecoder {
        fail_on_name: None,
        samples: vec![0.2; 160],
    };
    let token = CancellationToken::new();
    let calls = Arc::new(Mutex::new(0));
    let transcriber = CancellingTranscriber {
        cancel_after_chunks: Some(1),
        token: token.clone(),
        calls: Arc::clone(&calls),
    };

    let req = PipelineRequest::new(MediaSource::new(&media));
    let err = run_pipeline_with_progress(&req, &decoder, &ThreeChunker, &transcriber, &token, None)
        .unwrap_err();
    assert!(matches!(err, CoreError::Cancelled));
    assert_eq!(*calls.lock().unwrap(), 1, "should stop after 1st chunk");

    let entries: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["long.mp4"]);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn batch_pipeline_continues_after_failure_and_collects_per_file_outcomes() {
    let dir = temp_test_dir("batch-partial");
    let bad = dir.join("bad.mp4");
    let good = dir.join("good.mp4");
    fs::write(&bad, b"bad").unwrap();
    fs::write(&good, b"good").unwrap();

    let decoder = FakeDecoder {
        fail_on_name: Some("bad.mp4".into()),
        samples: vec![0.2; 160],
    };
    let token = CancellationToken::new();
    let transcriber = CancellingTranscriber {
        cancel_after_chunks: None,
        token: token.clone(),
        calls: Arc::new(Mutex::new(0)),
    };
    let chunker = SilenceBoundaryChunker::default();

    let requests = vec![
        PipelineRequest::new(MediaSource::new(&bad)),
        PipelineRequest::new(MediaSource::new(&good)),
    ];
    let outcomes = run_batch_pipeline(&requests, &decoder, &chunker, &transcriber, &token, None);

    assert_eq!(outcomes.len(), 2);
    assert!(outcomes[0].result.is_err());
    assert!(outcomes[1].result.is_ok());
    assert!(!dir.join("bad.srt").exists());
    assert!(dir.join("good.srt").exists());

    let _ = fs::remove_dir_all(&dir);
}
