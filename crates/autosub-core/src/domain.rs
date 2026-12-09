use std::path::{Path, PathBuf};
use std::time::Duration;

/// An input video or audio file supplied by the user for transcription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaSource {
    pub path: PathBuf,
}

impl MediaSource {
    /// Creates a new `MediaSource` from a filesystem path.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Returns the underlying path of this `MediaSource`.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// A single decoded mono audio channel extracted from a `MediaSource`.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub stream_index: usize,
}

/// A bounded slice of an `AudioStream` carrying its start offset on the `MediaSource` timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechChunk {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub start_offset: Duration,
}

/// A single recognized word or token paired with its start and end timestamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordSpan {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

/// Controls whether conversational fillers, stutters, and repetitions are stripped or preserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TranscriptStyle {
    #[default]
    Clean,
    Verbatim,
}

/// Ordered sequence of `WordSpan`s and detected language produced from a `MediaSource`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Transcript {
    pub spans: Vec<WordSpan>,
    pub language: Option<String>,
    pub style: TranscriptStyle,
}

/// A single timed display unit containing one or two lines of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCue {
    pub index: usize,
    pub start: Duration,
    pub end: Duration,
    pub lines: Vec<String>,
}

/// Complete ordered sequence of `SubtitleCue`s rendered into a subtitle format.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubtitleTrack {
    pub cues: Vec<SubtitleCue>,
}

/// Supported output formats for rendered transcripts and subtitle tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Srt,
    Vtt,
    Txt { timestamps: bool },
}

impl OutputFormat {
    /// Returns the canonical file extension for this output format.
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Vtt => "vtt",
            Self::Txt { .. } => "txt",
        }
    }
}
