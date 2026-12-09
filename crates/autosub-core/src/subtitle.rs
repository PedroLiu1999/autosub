use std::time::Duration;

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::domain::{SubtitleCue, SubtitleTrack, Transcript, WordSpan};

const DEFAULT_MAX_LINE_CHARS: usize = 42;
const DEFAULT_MAX_LINES: usize = 2;
const DEFAULT_MIN_CUE_DURATION: Duration = Duration::from_secs(1);
const DEFAULT_MAX_CUE_DURATION: Duration = Duration::from_secs(7);
const LONG_PAUSE_THRESHOLD: Duration = Duration::from_millis(1_500);
const PAUSE_CONSIDER_THRESHOLD: Duration = Duration::from_millis(150);

/// Configuration for segmenting a `Transcript` into broadcast-readable `SubtitleCue`s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CueFormatOptions {
    pub max_line_chars: usize,
    pub max_lines: usize,
    pub min_cue_duration: Duration,
    pub max_cue_duration: Duration,
}

impl Default for CueFormatOptions {
    fn default() -> Self {
        Self {
            max_line_chars: DEFAULT_MAX_LINE_CHARS,
            max_lines: DEFAULT_MAX_LINES,
            min_cue_duration: DEFAULT_MIN_CUE_DURATION,
            max_cue_duration: DEFAULT_MAX_CUE_DURATION,
        }
    }
}

impl SubtitleTrack {
    /// Segments a `Transcript` into a `SubtitleTrack` using default broadcast options.
    pub fn from_transcript(transcript: &Transcript) -> Self {
        Self::from_transcript_with_options(transcript, &CueFormatOptions::default())
    }

    /// Segments a `Transcript` into a `SubtitleTrack` honoring `options`.
    pub fn from_transcript_with_options(
        transcript: &Transcript,
        options: &CueFormatOptions,
    ) -> Self {
        let words: Vec<&WordSpan> = transcript
            .spans
            .iter()
            .filter(|s| !s.text.trim().is_empty())
            .collect();
        if words.is_empty() {
            return Self { cues: Vec::new() };
        }

        let max_line_chars = options.max_line_chars.max(1);
        let max_lines = options.max_lines.max(1);
        let mut raw_cues: Vec<(Duration, Duration, Vec<String>)> = Vec::new();
        let mut start_idx = 0;

        while start_idx < words.len() {
            let single_lines = wrap_spans(&[words[start_idx]], max_line_chars);
            if single_lines.len() > max_lines {
                raw_cues.extend(split_oversized_span(
                    words[start_idx],
                    max_line_chars,
                    max_lines,
                ));
                start_idx += 1;
                continue;
            }

            let max_end_idx =
                find_max_end_idx(&words, start_idx, options, max_line_chars, max_lines);
            let chosen_end_idx = if max_end_idx + 1 >= words.len() {
                max_end_idx
            } else {
                pick_best_break(&words, start_idx, max_end_idx, options.min_cue_duration)
            };

            let lines = wrap_spans(&words[start_idx..=chosen_end_idx], max_line_chars);
            let start = words[start_idx].start;
            let end = words[chosen_end_idx].end.max(start);
            raw_cues.push((start, end, lines));

            start_idx = chosen_end_idx + 1;
        }

        let mut cues = Vec::with_capacity(raw_cues.len());
        let mut prev_end = Duration::ZERO;
        for (i, (raw_start, raw_end, lines)) in raw_cues.iter().enumerate() {
            let start = (*raw_start).max(prev_end);
            let mut end = (*raw_end).max(start);

            if end.saturating_sub(start) < options.min_cue_duration {
                let next_start = raw_cues
                    .get(i + 1)
                    .map(|(s, _, _)| *s)
                    .unwrap_or(Duration::MAX);
                let target = start
                    .saturating_add(options.min_cue_duration)
                    .min(start.saturating_add(options.max_cue_duration))
                    .min(next_start);
                if target > end {
                    end = target;
                }
            }

            prev_end = end;
            cues.push(SubtitleCue {
                index: i + 1,
                start,
                end,
                lines: lines.clone(),
            });
        }

        Self { cues }
    }

    /// Renders this `SubtitleTrack` in SubRip (`.srt`) format.
    pub fn to_srt(&self) -> String {
        if self.cues.is_empty() {
            return String::new();
        }

        let mut out = String::new();
        for (i, cue) in self.cues.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&format!(
                "{}\n{} --> {}\n{}\n",
                cue.index,
                format_timestamp(cue.start, ','),
                format_timestamp(cue.end, ','),
                cue.lines.join("\n"),
            ));
        }
        out
    }

    /// Renders this `SubtitleTrack` in WebVTT (`.vtt`) format.
    pub fn to_vtt(&self) -> String {
        if self.cues.is_empty() {
            return "WEBVTT\n".to_string();
        }

        let mut out = String::from("WEBVTT\n\n");
        for (i, cue) in self.cues.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&format!(
                "{} --> {}\n{}\n",
                format_timestamp(cue.start, '.'),
                format_timestamp(cue.end, '.'),
                cue.lines.join("\n"),
            ));
        }
        out
    }
}

impl Transcript {
    /// Renders this `Transcript` in Transcript Mode as paragraph-broken plain prose,
    /// optionally prefixed with `[HH:MM:SS]` timestamps on each paragraph.
    pub fn to_plain_text(&self, timestamps: bool) -> String {
        const PARAGRAPH_PAUSE: Duration = Duration::from_millis(1_500);
        const MAX_PARAGRAPH_SENTENCES: usize = 3;
        const MAX_PARAGRAPH_CHARS: usize = 350;

        let words: Vec<&WordSpan> = self
            .spans
            .iter()
            .filter(|s| !s.text.trim().is_empty())
            .collect();
        if words.is_empty() {
            return String::new();
        }

        let mut paragraphs: Vec<String> = Vec::new();
        let mut current_text = String::new();
        let mut paragraph_start = words[0].start;
        let mut sentence_count = 0usize;

        for (i, word) in words.iter().enumerate() {
            if i > 0 && !current_text.is_empty() {
                let pause = word.start.saturating_sub(words[i - 1].end);
                if pause >= PARAGRAPH_PAUSE
                    || (sentence_count >= MAX_PARAGRAPH_SENTENCES
                        && current_text.width() >= MAX_PARAGRAPH_CHARS / 2)
                    || (ends_sentence(&words[i - 1].text)
                        && current_text.width() >= MAX_PARAGRAPH_CHARS)
                {
                    paragraphs.push(format_paragraph(paragraph_start, &current_text, timestamps));
                    current_text.clear();
                    paragraph_start = word.start;
                    sentence_count = 0;
                }
            }

            let token = word.text.trim();
            if current_text.is_empty() {
                paragraph_start = word.start;
                current_text.push_str(token);
            } else {
                if needs_space(&current_text, token) {
                    current_text.push(' ');
                }
                current_text.push_str(token);
            }

            if ends_sentence(token) {
                sentence_count += 1;
            }
        }

        if !current_text.is_empty() {
            paragraphs.push(format_paragraph(paragraph_start, &current_text, timestamps));
        }

        format!("{}\n", paragraphs.join("\n\n"))
    }
}

fn format_paragraph(start: Duration, body: &str, timestamps: bool) -> String {
    if timestamps {
        let total_secs = start.as_secs();
        let secs = total_secs % 60;
        let mins = (total_secs / 60) % 60;
        let hours = total_secs / 3_600;
        format!("[{hours:02}:{mins:02}:{secs:02}] {body}")
    } else {
        body.to_string()
    }
}

fn find_max_end_idx(
    words: &[&WordSpan],
    start_idx: usize,
    options: &CueFormatOptions,
    max_line_chars: usize,
    max_lines: usize,
) -> usize {
    let mut end_idx = start_idx;
    while end_idx + 1 < words.len() {
        let next = words[end_idx + 1];
        if next.end.saturating_sub(words[start_idx].start) > options.max_cue_duration {
            break;
        }
        if next.start.saturating_sub(words[end_idx].end) >= LONG_PAUSE_THRESHOLD {
            break;
        }
        if wrap_spans(&words[start_idx..=end_idx + 1], max_line_chars).len() > max_lines {
            break;
        }
        end_idx += 1;
    }
    end_idx
}

fn pick_best_break(
    words: &[&WordSpan],
    start_idx: usize,
    max_end_idx: usize,
    min_cue_duration: Duration,
) -> usize {
    let mut best_idx = max_end_idx;
    let mut best_score = (0u8, 0u8, 0u128, 0usize);

    for k in start_idx..=max_end_idx {
        let pause_ms = if k + 1 < words.len() {
            words[k + 1].start.saturating_sub(words[k].end).as_millis()
        } else {
            0
        };

        let tier = if ends_sentence(&words[k].text) {
            3
        } else if ends_clause(&words[k].text) {
            2
        } else if pause_ms >= PAUSE_CONSIDER_THRESHOLD.as_millis() {
            1
        } else {
            0
        };

        let meets_min =
            u8::from(words[k].end.saturating_sub(words[start_idx].start) >= min_cue_duration);
        let score = (tier, meets_min, pause_ms, k);
        if score > best_score {
            best_score = score;
            best_idx = k;
        }
    }

    best_idx
}

fn ends_sentence(word: &str) -> bool {
    word.trim_end()
        .chars()
        .last()
        .is_some_and(|c| matches!(c, '.' | '?' | '!' | '。' | '？' | '！'))
}

fn ends_clause(word: &str) -> bool {
    word.trim_end()
        .chars()
        .last()
        .is_some_and(|c| matches!(c, ',' | ';' | '、' | '，'))
}

fn is_cjk_or_wide(c: char) -> bool {
    c.width().unwrap_or(1) >= 2
}

fn is_closing_or_punct(c: char) -> bool {
    matches!(
        c,
        '.' | ','
            | '?'
            | '!'
            | ';'
            | ':'
            | '\''
            | '"'
            | ')'
            | ']'
            | '}'
            | '。'
            | '？'
            | '！'
            | '、'
            | '，'
            | '；'
            | '：'
            | '」'
            | '）'
    )
}

fn needs_space(prev: &str, next: &str) -> bool {
    let Some(prev_char) = prev.chars().last() else {
        return false;
    };
    let Some(next_char) = next.chars().next() else {
        return false;
    };
    if is_closing_or_punct(next_char) || is_cjk_or_wide(prev_char) || is_cjk_or_wide(next_char) {
        return false;
    }
    true
}

fn wrap_spans(spans: &[&WordSpan], max_line_chars: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();

    for span in spans {
        let token = span.text.trim();
        if token.is_empty() {
            continue;
        }

        let token_width = token.width();
        if current.is_empty() {
            if token_width <= max_line_chars {
                current.push_str(token);
            } else {
                push_char_wrapped(&mut lines, &mut current, token, max_line_chars);
            }
            continue;
        }

        let space = if needs_space(&current, token) {
            " "
        } else {
            ""
        };
        let combined_width = current.width() + space.len() + token_width;

        if combined_width <= max_line_chars {
            current.push_str(space);
            current.push_str(token);
        } else if token_width <= max_line_chars {
            lines.push(current);
            current = token.to_string();
        } else {
            if !space.is_empty() && current.width() + 1 < max_line_chars {
                current.push(' ');
            } else if current.width() >= max_line_chars {
                lines.push(current);
                current = String::new();
            }
            push_char_wrapped(&mut lines, &mut current, token, max_line_chars);
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }

    lines
}

fn push_char_wrapped(
    lines: &mut Vec<String>,
    current: &mut String,
    token: &str,
    max_line_chars: usize,
) {
    for ch in token.chars() {
        let ch_width = ch.width().unwrap_or(0);
        if !current.is_empty() && current.width() + ch_width > max_line_chars {
            lines.push(std::mem::take(current));
        }
        current.push(ch);
    }
}

fn split_oversized_span(
    span: &WordSpan,
    max_line_chars: usize,
    max_lines: usize,
) -> Vec<(Duration, Duration, Vec<String>)> {
    let mut all_lines = Vec::new();
    let mut current = String::new();
    push_char_wrapped(
        &mut all_lines,
        &mut current,
        span.text.trim(),
        max_line_chars,
    );
    if !current.is_empty() {
        all_lines.push(current);
    }

    let total_chunks = all_lines.len().div_ceil(max_lines).max(1);
    let total_dur = span.end.saturating_sub(span.start);

    all_lines
        .chunks(max_lines)
        .enumerate()
        .map(|(i, chunk_lines)| {
            let start = span.start + mul_div_duration(total_dur, i, total_chunks);
            let end = span.start + mul_div_duration(total_dur, i + 1, total_chunks);
            (start, end.max(start), chunk_lines.to_vec())
        })
        .collect()
}

fn mul_div_duration(dur: Duration, num: usize, den: usize) -> Duration {
    let nanos = dur.as_nanos() * (num as u128) / (den as u128);
    Duration::from_nanos(nanos.min(u64::MAX as u128) as u64)
}

fn format_timestamp(duration: Duration, sep: char) -> String {
    let total_millis = duration.as_millis();
    let millis = total_millis % 1_000;
    let total_secs = total_millis / 1_000;
    let secs = total_secs % 60;
    let mins = (total_secs / 60) % 60;
    let hours = total_secs / 3_600;
    format!("{hours:02}:{mins:02}:{secs:02}{sep}{millis:03}")
}
