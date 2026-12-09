use std::time::Duration;

use crate::domain::{AudioStream, SpeechChunk};
use crate::error::CoreError;
use crate::seams::AudioChunker;

/// Pure-Rust energy/silence-based `AudioChunker` that splits an `AudioStream` into
/// `SpeechChunk`s of at most `max_chunk_duration` (default 30 s) at quiet boundaries,
/// skipping extended pure-silence regions.
#[derive(Debug, Clone, Copy)]
pub struct SilenceBoundaryChunker {
    pub max_chunk_duration: Duration,
    pub search_window: Duration,
    pub frame_duration: Duration,
    pub silence_rms_threshold: f32,
    pub min_silence_skip: Duration,
    pub silence_padding: Duration,
}

impl Default for SilenceBoundaryChunker {
    fn default() -> Self {
        Self {
            max_chunk_duration: Duration::from_secs(30),
            search_window: Duration::from_secs(5),
            frame_duration: Duration::from_millis(20),
            silence_rms_threshold: 0.005,
            min_silence_skip: Duration::from_millis(1_500),
            silence_padding: Duration::from_millis(200),
        }
    }
}

impl AudioChunker for SilenceBoundaryChunker {
    fn chunk(&self, stream: &AudioStream) -> Result<Vec<SpeechChunk>, CoreError> {
        if stream.samples.is_empty() || stream.sample_rate == 0 {
            return Ok(Vec::new());
        }

        let sr = stream.sample_rate;
        let samples = &stream.samples;
        let max_chunk_samples = duration_to_samples(self.max_chunk_duration, sr).max(1);
        let search_samples = duration_to_samples(self.search_window, sr).min(max_chunk_samples);
        let frame_len = duration_to_samples(self.frame_duration, sr).max(1);
        let min_skip_samples = duration_to_samples(self.min_silence_skip, sr).max(frame_len);
        let pad_samples = duration_to_samples(self.silence_padding, sr);

        let mut chunks = Vec::new();
        let mut cursor = 0usize;

        while cursor < samples.len() {
            // Skip extended leading/intervening silence if present at cursor.
            let leading_sil =
                contiguous_silence_len(samples, cursor, frame_len, self.silence_rms_threshold);
            if leading_sil >= min_skip_samples {
                let sil_end = cursor + leading_sil;
                if sil_end >= samples.len() {
                    break;
                }
                cursor = sil_end.saturating_sub(pad_samples).max(cursor + 1);
                continue;
            }

            let limit = (cursor + max_chunk_samples).min(samples.len());

            // Check if an extended silence starts inside [cursor..limit] (after at least some audio).
            if let Some(sil_start) = find_extended_silence(
                samples,
                cursor,
                limit,
                frame_len,
                min_skip_samples,
                self.silence_rms_threshold,
            ) {
                let cut_end = (sil_start + pad_samples).min(limit);
                if cut_end > cursor {
                    chunks.push(SpeechChunk {
                        samples: samples[cursor..cut_end].to_vec(),
                        sample_rate: sr,
                        start_offset: samples_to_duration(cursor, sr),
                    });
                    cursor = cut_end;
                    continue;
                }
            }

            if limit == samples.len() {
                chunks.push(SpeechChunk {
                    samples: samples[cursor..limit].to_vec(),
                    sample_rate: sr,
                    start_offset: samples_to_duration(cursor, sr),
                });
                break;
            }

            // Stream continues past `limit`: pick the quietest frame in [search_start..limit].
            let search_start = limit
                .saturating_sub(search_samples)
                .max(cursor + frame_len)
                .min(limit);
            let cut = find_quietest_cut(samples, search_start, limit, frame_len).max(cursor + 1);

            chunks.push(SpeechChunk {
                samples: samples[cursor..cut].to_vec(),
                sample_rate: sr,
                start_offset: samples_to_duration(cursor, sr),
            });
            cursor = cut;
        }

        Ok(chunks)
    }
}

fn duration_to_samples(dur: Duration, sample_rate: u32) -> usize {
    ((dur.as_nanos() * (sample_rate as u128)) / 1_000_000_000) as usize
}

fn samples_to_duration(sample_idx: usize, sample_rate: u32) -> Duration {
    let nanos = (sample_idx as u128 * 1_000_000_000) / (sample_rate as u128);
    Duration::from_nanos(nanos.min(u64::MAX as u128) as u64)
}

fn frame_rms(slice: &[f32]) -> f32 {
    if slice.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = slice.iter().map(|&s| s * s).sum();
    (sum_sq / slice.len() as f32).sqrt()
}

fn contiguous_silence_len(
    samples: &[f32],
    start: usize,
    frame_len: usize,
    threshold: f32,
) -> usize {
    let mut pos = start;
    while pos < samples.len() {
        let end = (pos + frame_len).min(samples.len());
        if frame_rms(&samples[pos..end]) > threshold {
            break;
        }
        pos = end;
    }
    pos - start
}

fn find_extended_silence(
    samples: &[f32],
    start: usize,
    limit: usize,
    frame_len: usize,
    min_skip_samples: usize,
    threshold: f32,
) -> Option<usize> {
    let mut pos = start;
    let mut sil_start: Option<usize> = None;

    while pos < limit {
        let end = (pos + frame_len).min(limit);
        if frame_rms(&samples[pos..end]) <= threshold {
            let s = *sil_start.get_or_insert(pos);
            if end - s >= min_skip_samples {
                return Some(s);
            }
        } else {
            sil_start = None;
        }
        pos = end;
    }

    None
}

fn find_quietest_cut(
    samples: &[f32],
    search_start: usize,
    limit: usize,
    frame_len: usize,
) -> usize {
    if search_start >= limit {
        return limit;
    }

    let mut best_cut = limit;
    let mut best_rms = f32::INFINITY;
    let mut pos = search_start;

    while pos < limit {
        let end = (pos + frame_len).min(limit);
        let rms = frame_rms(&samples[pos..end]);
        if rms < best_rms {
            best_rms = rms;
            best_cut = pos + (end - pos) / 2;
        }
        pos = end;
    }

    best_cut
}
