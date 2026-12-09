pub mod chunker;
pub mod domain;
pub mod error;
pub mod ffmpeg;
pub mod ffmpeg_install;
pub mod io;
pub mod model;
pub mod pipeline;
pub mod progress;
pub mod seams;
pub mod subtitle;
pub mod transcriber;

pub use chunker::SilenceBoundaryChunker;
pub use domain::{
    AudioStream, MediaSource, OutputFormat, SpeechChunk, SubtitleCue, SubtitleTrack, Transcript,
    TranscriptStyle, WordSpan,
};
pub use error::CoreError;
pub use ffmpeg::{default_managed_ffmpeg_path, FfmpegMediaDecoder};
pub use ffmpeg_install::{FfmpegArchiveKind, FfmpegDownloadSpec, FfmpegInstaller};
pub use io::{default_output_path, default_srt_output_path, write_atomic};
pub use model::{ModelManager, ModelPreset, ModelSourceSpec};
pub use pipeline::{
    run_batch_pipeline, run_pipeline, run_pipeline_with_chunker, run_pipeline_with_progress,
    run_srt_pipeline, BatchFileOutcome, PipelineOutcome, PipelineRequest,
};
pub use progress::{CancellationToken, ProgressEvent};
pub use seams::{AudioChunker, MediaDecoder, TranscribeOptions, Transcriber};
pub use subtitle::CueFormatOptions;
pub use transcriber::LocalTranscriber;
