use std::path::{Path, PathBuf};

use crate::chunker::SilenceBoundaryChunker;
use crate::domain::{MediaSource, OutputFormat, SubtitleTrack, Transcript, WordSpan};
use crate::error::CoreError;
use crate::io::{default_output_path, ensure_writable, write_atomic};
use crate::progress::{CancellationToken, ProgressEvent};
use crate::seams::{AudioChunker, MediaDecoder, TranscribeOptions, Transcriber};
use crate::subtitle::CueFormatOptions;

/// Configuration for running the end-to-end transcription pipeline.
#[derive(Debug, Clone)]
pub struct PipelineRequest {
    pub source: MediaSource,
    pub output_path: Option<PathBuf>,
    /// Requested output formats. When `None`, inferred from `output_path` extension or defaults to `[Srt]`.
    pub formats: Option<Vec<OutputFormat>>,
    /// Whether Transcript Mode (`Txt`) should include `[HH:MM:SS]` paragraph timestamps when inferred from `-o`.
    pub timestamps: bool,
    pub overwrite: bool,
    pub stream_index: usize,
    pub options: TranscribeOptions,
    pub cue_options: CueFormatOptions,
}

impl PipelineRequest {
    /// Creates a new `PipelineRequest` for the given `MediaSource` with default options.
    pub fn new(source: MediaSource) -> Self {
        Self {
            source,
            output_path: None,
            formats: None,
            timestamps: false,
            overwrite: false,
            stream_index: 0,
            options: TranscribeOptions::default(),
            cue_options: CueFormatOptions::default(),
        }
    }
}

/// Output produced by a successful pipeline run.
#[derive(Debug, Clone)]
pub struct PipelineOutcome {
    pub output_path: PathBuf,
    pub outputs: Vec<(OutputFormat, PathBuf)>,
    pub track: SubtitleTrack,
    pub transcript: Transcript,
}

/// Per-file outcome produced by `run_batch_pipeline`.
#[derive(Debug)]
pub struct BatchFileOutcome {
    pub source: MediaSource,
    pub result: Result<PipelineOutcome, CoreError>,
}

/// Executes the single-pass transcription pipeline using the default `SilenceBoundaryChunker`.
pub fn run_pipeline(
    request: &PipelineRequest,
    decoder: &dyn MediaDecoder,
    transcriber: &dyn Transcriber,
) -> Result<PipelineOutcome, CoreError> {
    let chunker = SilenceBoundaryChunker::default();
    run_pipeline_with_chunker(request, decoder, &chunker, transcriber)
}

/// Executes the single-pass transcription pipeline with an explicit `AudioChunker`.
pub fn run_pipeline_with_chunker(
    request: &PipelineRequest,
    decoder: &dyn MediaDecoder,
    chunker: &dyn AudioChunker,
    transcriber: &dyn Transcriber,
) -> Result<PipelineOutcome, CoreError> {
    let cancel = CancellationToken::new();
    run_pipeline_with_progress(request, decoder, chunker, transcriber, &cancel, None)
}

/// Executes the single-pass transcription pipeline with cooperative cancellation and
/// structured progress reporting.
pub fn run_pipeline_with_progress(
    request: &PipelineRequest,
    decoder: &dyn MediaDecoder,
    chunker: &dyn AudioChunker,
    transcriber: &dyn Transcriber,
    cancel: &CancellationToken,
    on_progress: Option<&dyn Fn(ProgressEvent)>,
) -> Result<PipelineOutcome, CoreError> {
    cancel.check()?;
    let targets = resolve_targets(request)?;
    for (_, path) in &targets {
        ensure_writable(path, request.overwrite)?;
    }

    if let Some(cb) = on_progress {
        cb(ProgressEvent::ExtractingAudio {
            source: request.source.path().to_path_buf(),
        });
    }
    let stream = decoder.decode(&request.source, request.stream_index)?;
    cancel.check()?;

    let chunks = chunker.chunk(&stream)?;
    let total_chunks = chunks.len();

    let mut all_spans: Vec<WordSpan> = Vec::new();
    let mut detected_language: Option<String> = None;

    for (idx, chunk) in chunks.iter().enumerate() {
        cancel.check()?;
        if let Some(cb) = on_progress {
            cb(ProgressEvent::TranscribingChunk {
                source: request.source.path().to_path_buf(),
                chunk_index: idx + 1,
                total_chunks,
            });
        }
        let chunk_transcript = transcriber.transcribe(chunk, &request.options)?;
        if detected_language.is_none() {
            detected_language = chunk_transcript.language;
        }
        for span in chunk_transcript.spans {
            all_spans.push(WordSpan {
                text: span.text,
                start: span.start + chunk.start_offset,
                end: span.end + chunk.start_offset,
            });
        }
    }

    cancel.check()?;
    all_spans.sort_by_key(|s| (s.start, s.end));

    let transcript = Transcript {
        spans: all_spans,
        language: detected_language,
        style: request.options.style,
    };

    let track = SubtitleTrack::from_transcript_with_options(&transcript, &request.cue_options);

    if let Some(cb) = on_progress {
        cb(ProgressEvent::WritingOutputs {
            source: request.source.path().to_path_buf(),
            output_count: targets.len(),
        });
    }
    for (format, path) in &targets {
        cancel.check()?;
        let rendered = match format {
            OutputFormat::Srt => track.to_srt(),
            OutputFormat::Vtt => track.to_vtt(),
            OutputFormat::Txt { timestamps } => transcript.to_plain_text(*timestamps),
        };
        write_atomic(path, rendered.as_bytes(), request.overwrite)?;
    }

    if let Some(cb) = on_progress {
        cb(ProgressEvent::Completed {
            source: request.source.path().to_path_buf(),
        });
    }

    let output_path = targets[0].1.clone();
    Ok(PipelineOutcome {
        output_path,
        outputs: targets,
        track,
        transcript,
    })
}

/// Processes a batch of `PipelineRequest`s sequentially, continuing past per-file failures
/// while stopping immediately if cooperative cancellation is triggered.
pub fn run_batch_pipeline(
    requests: &[PipelineRequest],
    decoder: &dyn MediaDecoder,
    chunker: &dyn AudioChunker,
    transcriber: &dyn Transcriber,
    cancel: &CancellationToken,
    on_progress: Option<&dyn Fn(ProgressEvent)>,
) -> Vec<BatchFileOutcome> {
    let mut outcomes = Vec::with_capacity(requests.len());
    for req in requests {
        if cancel.is_cancelled() {
            outcomes.push(BatchFileOutcome {
                source: req.source.clone(),
                result: Err(CoreError::Cancelled),
            });
            continue;
        }
        let result =
            run_pipeline_with_progress(req, decoder, chunker, transcriber, cancel, on_progress);
        outcomes.push(BatchFileOutcome {
            source: req.source.clone(),
            result,
        });
    }
    outcomes
}

/// Convenience wrapper for single-SRT pipeline runs.
pub fn run_srt_pipeline(
    request: &PipelineRequest,
    decoder: &dyn MediaDecoder,
    transcriber: &dyn Transcriber,
) -> Result<PipelineOutcome, CoreError> {
    run_pipeline(request, decoder, transcriber)
}

fn resolve_targets(request: &PipelineRequest) -> Result<Vec<(OutputFormat, PathBuf)>, CoreError> {
    let formats = match &request.formats {
        Some(list) => {
            if list.is_empty() {
                return Err(CoreError::InvalidArguments(
                    "at least one output format must be specified".to_string(),
                ));
            }
            let mut deduped = Vec::with_capacity(list.len());
            for &fmt in list {
                if !deduped.contains(&fmt) {
                    deduped.push(fmt);
                }
            }
            if deduped.len() > 1 && request.output_path.is_some() {
                return Err(CoreError::InvalidArguments(
                    "cannot combine -o/--output with multiple output formats".to_string(),
                ));
            }
            deduped
        }
        None => match &request.output_path {
            Some(path) => vec![infer_format_from_path(path, request.timestamps)?],
            None => vec![OutputFormat::Srt],
        },
    };

    if let Some(explicit_path) = &request.output_path {
        Ok(vec![(formats[0], explicit_path.clone())])
    } else {
        Ok(formats
            .into_iter()
            .map(|fmt| (fmt, default_output_path(&request.source, fmt)))
            .collect())
    }
}

fn infer_format_from_path(path: &Path, timestamps: bool) -> Result<OutputFormat, CoreError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("srt") => Ok(OutputFormat::Srt),
        Some("vtt") => Ok(OutputFormat::Vtt),
        Some("txt") => Ok(OutputFormat::Txt { timestamps }),
        Some(other) => Err(CoreError::InvalidArguments(format!(
            "cannot infer output format from unsupported extension '.{other}' (expected .srt, .vtt, or .txt, or pass --format)"
        ))),
        None => Err(CoreError::InvalidArguments(format!(
            "cannot infer output format from '{}' without an extension (pass --format)",
            path.display()
        ))),
    }
}
