use crate::domain::{AudioStream, MediaSource, SpeechChunk, Transcript, TranscriptStyle};
use crate::error::CoreError;

/// External I/O seam for decoding a `MediaSource` into a 16 kHz mono `AudioStream`.
pub trait MediaDecoder: Send + Sync {
    fn decode(&self, source: &MediaSource, stream_index: usize) -> Result<AudioStream, CoreError>;
}

/// Pluggable seam for splitting an `AudioStream` into bounded `SpeechChunk`s.
pub trait AudioChunker: Send + Sync {
    fn chunk(&self, stream: &AudioStream) -> Result<Vec<SpeechChunk>, CoreError>;
}

/// Options controlling a single `Transcriber` invocation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranscribeOptions {
    pub language: Option<String>,
    pub style: TranscriptStyle,
}

/// External I/O seam for transcribing a `SpeechChunk` into a `Transcript`.
pub trait Transcriber: Send + Sync {
    fn transcribe(
        &self,
        chunk: &SpeechChunk,
        options: &TranscribeOptions,
    ) -> Result<Transcript, CoreError>;
}
