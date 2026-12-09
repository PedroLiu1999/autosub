use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use autosub_core::{
    run_pipeline, run_pipeline_with_chunker, AudioChunker, AudioStream, CoreError, MediaDecoder,
    MediaSource, PipelineRequest, SilenceBoundaryChunker, SpeechChunk, TranscribeOptions,
    Transcriber, Transcript, WordSpan,
};

struct SyntheticDecoder {
    stream: AudioStream,
}

impl MediaDecoder for SyntheticDecoder {
    fn decode(
        &self,
        _source: &MediaSource,
        _stream_index: usize,
    ) -> Result<AudioStream, CoreError> {
        Ok(self.stream.clone())
    }
}

struct EchoChunkTranscriber;

impl Transcriber for EchoChunkTranscriber {
    fn transcribe(
        &self,
        chunk: &SpeechChunk,
        options: &TranscribeOptions,
    ) -> Result<Transcript, CoreError> {
        let dur_ms = (chunk.samples.len() as u64 * 1_000) / (chunk.sample_rate as u64);
        Ok(Transcript {
            spans: vec![
                WordSpan {
                    text: "Chunk".into(),
                    start: Duration::from_millis(100),
                    end: Duration::from_millis(400.min(dur_ms)),
                },
                WordSpan {
                    text: "speech.".into(),
                    start: Duration::from_millis(450.min(dur_ms)),
                    end: Duration::from_millis(900.min(dur_ms)),
                },
            ],
            language: Some("en".into()),
            style: options.style,
        })
    }
}

fn append_sine(buf: &mut Vec<f32>, sample_rate: u32, secs: f64, amp: f32) {
    let count = (secs * sample_rate as f64) as usize;
    for i in 0..count {
        let t = i as f32 / sample_rate as f32;
        buf.push((2.0 * std::f32::consts::PI * 440.0 * t).sin() * amp);
    }
}

fn append_silence(buf: &mut Vec<f32>, sample_rate: u32, secs: f64) {
    let count = (secs * sample_rate as f64) as usize;
    buf.extend(std::iter::repeat_n(0.0_f32, count));
}

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "autosub-chunker-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn short_audio_stream_emits_single_chunk_at_zero_offset() {
    let sr = 16_000;
    let mut samples = Vec::new();
    append_sine(&mut samples, sr, 5.0, 0.3);

    let stream = AudioStream {
        samples,
        sample_rate: sr,
        stream_index: 0,
    };
    let chunker = SilenceBoundaryChunker::default();
    let chunks = chunker.chunk(&stream).expect("chunk succeeds");
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].start_offset, Duration::ZERO);
    assert_eq!(chunks[0].samples.len(), 5 * sr as usize);
}

#[test]
fn completely_silent_audio_stream_produces_empty_transcript_without_panics() {
    let dir = temp_test_dir("silent");
    let media = dir.join("silent.mp4");
    fs::write(&media, b"fake").expect("write media");

    let sr = 16_000;
    let mut samples = Vec::new();
    append_silence(&mut samples, sr, 10.0);

    let decoder = SyntheticDecoder {
        stream: AudioStream {
            samples,
            sample_rate: sr,
            stream_index: 0,
        },
    };
    let request = PipelineRequest::new(MediaSource::new(&media));
    let outcome = run_pipeline(&request, &decoder, &EchoChunkTranscriber).expect("succeeds");
    assert!(outcome.transcript.spans.is_empty());
    assert!(outcome.track.cues.is_empty());
    assert_eq!(fs::read_to_string(dir.join("silent.srt")).unwrap(), "");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multi_minute_pcm_splits_at_quiet_boundaries_and_skips_extended_silence() {
    let sr = 16_000;
    let mut samples = Vec::new();
    // 0..27s speech
    append_sine(&mut samples, sr, 27.0, 0.3);
    // 27..27.5s quiet dip (should be chosen as split point before 30s!)
    append_silence(&mut samples, sr, 0.5);
    // 27.5..45s speech
    append_sine(&mut samples, sr, 17.5, 0.3);
    // 45..75s (30s) extended pure silence (must be skipped!)
    append_silence(&mut samples, sr, 30.0);
    // 75..95s speech
    append_sine(&mut samples, sr, 20.0, 0.3);

    let stream = AudioStream {
        samples,
        sample_rate: sr,
        stream_index: 0,
    };
    let chunker = SilenceBoundaryChunker::default();
    let chunks = chunker.chunk(&stream).expect("chunk succeeds");

    assert!(
        chunks.len() >= 3,
        "expected at least 3 chunks, got {}",
        chunks.len()
    );
    for chunk in &chunks {
        let dur = Duration::from_secs_f64(chunk.samples.len() as f64 / chunk.sample_rate as f64);
        assert!(
            dur <= Duration::from_secs(30),
            "chunk at {:?} exceeded 30s: {:?}",
            chunk.start_offset,
            dur
        );
    }

    // First split should land inside the 27..27.5s quiet dip rather than at 30.0s mid-speech.
    assert!(
        chunks[1].start_offset >= Duration::from_millis(26_900)
            && chunks[1].start_offset <= Duration::from_millis(27_600),
        "expected chunk 1 to split in 27..27.5s quiet dip, got {:?}",
        chunks[1].start_offset
    );

    // The final speech burst starts at 75s after the 30s silence gap.
    let last = chunks.last().unwrap();
    assert!(
        last.start_offset >= Duration::from_secs(74)
            && last.start_offset <= Duration::from_millis(75_500),
        "expected final chunk near 75s after skipped silence, got {:?}",
        last.start_offset
    );
}

#[test]
fn pipeline_stitches_word_spans_with_exact_chunk_start_offsets() {
    let dir = temp_test_dir("stitch");
    let media = dir.join("long.mp4");
    fs::write(&media, b"fake").expect("write media");

    let sr = 16_000;
    let mut samples = Vec::new();
    append_sine(&mut samples, sr, 10.0, 0.3);
    append_silence(&mut samples, sr, 60.0); // extended silence skipped
    append_sine(&mut samples, sr, 10.0, 0.3);

    let decoder = SyntheticDecoder {
        stream: AudioStream {
            samples,
            sample_rate: sr,
            stream_index: 0,
        },
    };
    let request = PipelineRequest::new(MediaSource::new(&media));
    let outcome = run_pipeline(&request, &decoder, &EchoChunkTranscriber).expect("pipeline ok");

    // Two speech bursts -> 4 WordSpans total, monotonically ordered.
    assert_eq!(outcome.transcript.spans.len(), 4);
    assert!(outcome.transcript.spans[0].start < Duration::from_secs(1));
    assert!(outcome.transcript.spans[2].start >= Duration::from_secs(69));
    for pair in outcome.transcript.spans.windows(2) {
        assert!(pair[0].start <= pair[1].start);
    }

    let srt = fs::read_to_string(dir.join("long.srt")).unwrap();
    assert!(srt.contains("00:01:09") || srt.contains("00:01:10"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn custom_audio_chunker_trait_is_pluggable() {
    struct FixedTwoChunker;
    impl AudioChunker for FixedTwoChunker {
        fn chunk(&self, stream: &AudioStream) -> Result<Vec<SpeechChunk>, CoreError> {
            Ok(vec![
                SpeechChunk {
                    samples: stream.samples.clone(),
                    sample_rate: stream.sample_rate,
                    start_offset: Duration::from_secs(0),
                },
                SpeechChunk {
                    samples: stream.samples.clone(),
                    sample_rate: stream.sample_rate,
                    start_offset: Duration::from_secs(40),
                },
            ])
        }
    }

    let dir = temp_test_dir("pluggable-chunker");
    let media = dir.join("plug.mp4");
    fs::write(&media, b"fake").expect("write media");

    let decoder = SyntheticDecoder {
        stream: AudioStream {
            samples: vec![0.2; 16_000],
            sample_rate: 16_000,
            stream_index: 0,
        },
    };
    let request = PipelineRequest::new(MediaSource::new(&media));
    let outcome =
        run_pipeline_with_chunker(&request, &decoder, &FixedTwoChunker, &EchoChunkTranscriber)
            .expect("custom chunker ok");

    assert_eq!(outcome.transcript.spans.len(), 4);
    assert_eq!(
        outcome.transcript.spans[2].start,
        Duration::from_millis(40_100)
    );

    let _ = fs::remove_dir_all(&dir);
}
