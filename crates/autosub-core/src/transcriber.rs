use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use transcribe_cpp::{Model, RunOptions, Session, TimestampKind, TranscriptStyle as NativeStyle};

use crate::domain::{SpeechChunk, Transcript, TranscriptStyle, WordSpan};
use crate::error::CoreError;
use crate::seams::{TranscribeOptions, Transcriber};

const MIN_TRANSCRIBE_SAMPLES: usize = 320; // 20 ms at 16 kHz

/// Local `Transcriber` implementation backed by `transcribe_cpp` (Cohere Transcribe 2.0 GGUF).
pub struct LocalTranscriber {
    _model: Model,
    session: Mutex<Session>,
}

impl LocalTranscriber {
    /// Loads a local GGUF model from `model_path` and initializes a transcription session.
    pub fn load(model_path: &Path) -> Result<Self, CoreError> {
        let model = Model::load(model_path).map_err(|err| {
            CoreError::Transcription(format!(
                "failed to load GGUF model from '{}': {err}",
                model_path.display()
            ))
        })?;
        let session = model.session().map_err(|err| {
            CoreError::Transcription(format!("failed to create transcribe_cpp session: {err}"))
        })?;
        Ok(Self {
            _model: model,
            session: Mutex::new(session),
        })
    }
}

impl Transcriber for LocalTranscriber {
    fn transcribe(
        &self,
        chunk: &SpeechChunk,
        options: &TranscribeOptions,
    ) -> Result<Transcript, CoreError> {
        if chunk.samples.is_empty() {
            return Ok(Transcript {
                spans: Vec::new(),
                language: options.language.clone(),
                style: options.style,
            });
        }

        let mut padded;
        let pcm: &[f32] = if chunk.samples.len() < MIN_TRANSCRIBE_SAMPLES {
            padded = Vec::with_capacity(MIN_TRANSCRIBE_SAMPLES);
            padded.extend_from_slice(&chunk.samples);
            padded.resize(MIN_TRANSCRIBE_SAMPLES, 0.0);
            &padded
        } else {
            &chunk.samples
        };

        let native_style = match options.style {
            TranscriptStyle::Clean => NativeStyle::Clean,
            TranscriptStyle::Verbatim => NativeStyle::Verbatim,
        };

        let run_opts = RunOptions {
            timestamps: TimestampKind::Word,
            transcript_style: native_style,
            language: options.language.clone(),
            ..Default::default()
        };

        let mut session = self
            .session
            .lock()
            .map_err(|_| CoreError::Transcription("transcriber session mutex poisoned".into()))?;
        let res = session
            .run(pcm, &run_opts)
            .map_err(|err| CoreError::Transcription(format!("inference failed: {err}")))?;

        let spans = res
            .words
            .into_iter()
            .filter(|w| !w.text.trim().is_empty())
            .map(|w| {
                let start_ms = w.t0_ms.max(0) as u64;
                let end_ms = w.t1_ms.max(w.t0_ms).max(0) as u64;
                WordSpan {
                    text: w.text,
                    start: Duration::from_millis(start_ms),
                    end: Duration::from_millis(end_ms),
                }
            })
            .collect();

        Ok(Transcript {
            spans,
            language: res.language.or_else(|| options.language.clone()),
            style: options.style,
        })
    }
}
