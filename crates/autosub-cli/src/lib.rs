use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use autosub_core::{
    run_batch_pipeline, BatchFileOutcome, CancellationToken, CoreError, CueFormatOptions,
    FfmpegMediaDecoder, MediaDecoder, MediaSource, ModelPreset, ModelSourceSpec, OutputFormat,
    PipelineOutcome, PipelineRequest, ProgressEvent, SilenceBoundaryChunker, TranscribeOptions,
    Transcriber, TranscriptStyle,
};
use clap::{Parser, ValueEnum};

/// Built-in model preset options accepted by `--model`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliModel {
    #[value(name = "cohere-transcribe-2.0-nano")]
    Nano,
    #[value(name = "cohere-transcribe-2.0")]
    Standard,
}

impl From<CliModel> for ModelPreset {
    fn from(value: CliModel) -> Self {
        match value {
            CliModel::Nano => ModelPreset::Nano,
            CliModel::Standard => ModelPreset::Standard,
        }
    }
}

/// Output format options accepted by `--format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliFormat {
    Srt,
    Vtt,
    Txt,
}

/// Headless CLI arguments for `autosub`.
#[derive(Debug, Parser)]
#[command(
    name = "autosub",
    version,
    about = "Generate timed subtitles and transcripts from local video and audio files"
)]
pub struct CliArgs {
    /// One or more local video or audio Media Sources to transcribe.
    #[arg(value_name = "MEDIA_SOURCE", required = true)]
    pub media_sources: Vec<PathBuf>,

    /// Explicit output file path (only valid for a single Media Source and single format).
    #[arg(short = 'o', long = "output", value_name = "PATH")]
    pub output: Option<PathBuf>,

    /// Output format(s), comma-separated (e.g. srt,vtt,txt). Inferred from -o when omitted.
    #[arg(long = "format", value_delimiter = ',', value_enum)]
    pub formats: Option<Vec<CliFormat>>,

    /// Prefix each paragraph in Transcript Mode (--format txt) with [HH:MM:SS].
    #[arg(long = "timestamps")]
    pub timestamps: bool,

    /// Overwrite an existing output file instead of failing.
    #[arg(short = 'y', long = "overwrite")]
    pub overwrite: bool,

    /// Maximum Unicode display-width columns per Subtitle Cue line.
    #[arg(long = "max-line-chars", default_value_t = 42, value_parser = clap::value_parser!(usize))]
    pub max_line_chars: usize,

    /// Maximum duration in seconds for a single Subtitle Cue.
    #[arg(long = "max-cue-duration", default_value_t = 7.0, value_parser = parse_positive_seconds)]
    pub max_cue_duration: f64,

    /// Path to the ffmpeg executable (falls back to searching PATH).
    #[arg(long = "ffmpeg-path", value_name = "PATH")]
    pub ffmpeg_path: Option<PathBuf>,

    /// Automatically download and install a local ffmpeg binary if missing.
    #[arg(long = "install-ffmpeg")]
    pub install_ffmpeg: bool,

    /// Zero-based Audio Stream index to extract from the Media Source.
    #[arg(long = "audio-track", default_value_t = 0, value_name = "INDEX")]
    pub audio_track: usize,

    /// Built-in Cohere Transcribe 2.0 model preset.
    #[arg(long = "model", value_enum, default_value_t = CliModel::Nano)]
    pub model: CliModel,

    /// Path to a local GGUF model file (bypasses Hugging Face download).
    #[arg(long = "model-path", value_name = "PATH")]
    pub model_path: Option<PathBuf>,

    /// Explicit spoken language ISO code (defaults to automatic detection).
    #[arg(long = "language", value_name = "LANG")]
    pub language: Option<String>,

    /// Preserve conversational filler words, stutters, and repetitions (Verbatim style).
    #[arg(long = "verbatim")]
    pub verbatim: bool,
}

impl CliArgs {
    /// Resolves the `ModelSourceSpec` from `--model-path` or `--model`.
    pub fn model_spec(&self) -> ModelSourceSpec {
        match &self.model_path {
            Some(path) => ModelSourceSpec::LocalPath(path.clone()),
            None => ModelSourceSpec::Preset(self.model.into()),
        }
    }
}

fn parse_positive_seconds(raw: &str) -> Result<f64, String> {
    let val: f64 = raw
        .parse()
        .map_err(|_| format!("invalid duration '{raw}': expected a positive number of seconds"))?;
    if !val.is_finite() || val <= 0.0 {
        return Err(format!(
            "invalid duration '{raw}': must be greater than 0 seconds"
        ));
    }
    Ok(val)
}

/// Errors returned by CLI execution.
#[derive(Debug)]
pub enum CliError {
    Clap(clap::Error),
    Core(CoreError),
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Clap(err) => write!(f, "{err}"),
            Self::Core(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for CliError {}

impl From<clap::Error> for CliError {
    fn from(err: clap::Error) -> Self {
        Self::Clap(err)
    }
}

impl From<CoreError> for CliError {
    fn from(err: CoreError) -> Self {
        Self::Core(err)
    }
}

/// Aggregated report for a multi-file CLI run.
#[derive(Debug)]
pub struct BatchReport {
    pub outcomes: Vec<BatchFileOutcome>,
}

impl BatchReport {
    /// Returns `true` if every Media Source in the batch succeeded.
    pub fn all_succeeded(&self) -> bool {
        self.outcomes.iter().all(|o| o.result.is_ok())
    }
}

/// Parses CLI arguments and executes the batch pipeline using `FfmpegMediaDecoder` and
/// the provided `Transcriber`.
pub fn run_batch_with_ffmpeg<I, T>(
    args: I,
    transcriber: &dyn Transcriber,
    cancel: &CancellationToken,
    on_progress: Option<&dyn Fn(ProgressEvent)>,
) -> Result<BatchReport, CliError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let parsed = CliArgs::try_parse_from(args)?;
    let decoder = FfmpegMediaDecoder::new(parsed.ffmpeg_path.clone());
    execute_batch(parsed, &decoder, transcriber, cancel, on_progress)
}

/// Parses CLI arguments and executes the batch pipeline using the provided seams.
pub fn run_batch_with_seams<I, T>(
    args: I,
    decoder: &dyn MediaDecoder,
    transcriber: &dyn Transcriber,
    cancel: &CancellationToken,
    on_progress: Option<&dyn Fn(ProgressEvent)>,
) -> Result<BatchReport, CliError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let parsed = CliArgs::try_parse_from(args)?;
    execute_batch(parsed, decoder, transcriber, cancel, on_progress)
}

/// Convenience single-file runner using `FfmpegMediaDecoder` and a provided `Transcriber`.
pub fn run_with_ffmpeg_and_transcriber<I, T>(
    args: I,
    transcriber: &dyn Transcriber,
) -> Result<PipelineOutcome, CliError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cancel = CancellationToken::new();
    let mut report = run_batch_with_ffmpeg(args, transcriber, &cancel, None)?;
    report
        .outcomes
        .pop()
        .expect("at least one Media Source required")
        .result
        .map_err(CliError::Core)
}

/// Convenience single-file runner using injected `MediaDecoder` and `Transcriber` seams.
pub fn run_with_seams<I, T>(
    args: I,
    decoder: &dyn MediaDecoder,
    transcriber: &dyn Transcriber,
) -> Result<PipelineOutcome, CliError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cancel = CancellationToken::new();
    let mut report = run_batch_with_seams(args, decoder, transcriber, &cancel, None)?;
    report
        .outcomes
        .pop()
        .expect("at least one Media Source required")
        .result
        .map_err(CliError::Core)
}

fn execute_batch(
    parsed: CliArgs,
    decoder: &dyn MediaDecoder,
    transcriber: &dyn Transcriber,
    cancel: &CancellationToken,
    on_progress: Option<&dyn Fn(ProgressEvent)>,
) -> Result<BatchReport, CliError> {
    if parsed.media_sources.len() > 1 && parsed.output.is_some() {
        return Err(CliError::Core(CoreError::InvalidArguments(
            "cannot combine -o/--output with multiple Media Sources".to_string(),
        )));
    }

    let formats = parsed.formats.map(|list| {
        list.into_iter()
            .map(|f| match f {
                CliFormat::Srt => OutputFormat::Srt,
                CliFormat::Vtt => OutputFormat::Vtt,
                CliFormat::Txt => OutputFormat::Txt {
                    timestamps: parsed.timestamps,
                },
            })
            .collect::<Vec<_>>()
    });
    let cue_options = CueFormatOptions {
        max_line_chars: parsed.max_line_chars,
        max_cue_duration: Duration::from_secs_f64(parsed.max_cue_duration),
        ..CueFormatOptions::default()
    };

    let style = if parsed.verbatim {
        TranscriptStyle::Verbatim
    } else {
        TranscriptStyle::Clean
    };
    let transcribe_options = TranscribeOptions {
        language: parsed.language.clone(),
        style,
    };

    let requests: Vec<PipelineRequest> = parsed
        .media_sources
        .into_iter()
        .map(|src| {
            let mut req = PipelineRequest::new(MediaSource::new(src));
            req.output_path = parsed.output.clone();
            req.formats = formats.clone();
            req.timestamps = parsed.timestamps;
            req.overwrite = parsed.overwrite;
            req.stream_index = parsed.audio_track;
            req.options = transcribe_options.clone();
            req.cue_options = cue_options;
            req
        })
        .collect();

    let chunker = SilenceBoundaryChunker::default();
    let outcomes = run_batch_pipeline(
        &requests,
        decoder,
        &chunker,
        transcriber,
        cancel,
        on_progress,
    );
    Ok(BatchReport { outcomes })
}
