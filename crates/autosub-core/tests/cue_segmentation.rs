use std::time::Duration;

use autosub_core::{CueFormatOptions, SubtitleTrack, Transcript, TranscriptStyle, WordSpan};
use unicode_width::UnicodeWidthStr;

fn assert_broadcast_invariants(track: &SubtitleTrack, opts: &CueFormatOptions) {
    let mut prev_end = Duration::ZERO;
    for (idx, cue) in track.cues.iter().enumerate() {
        assert_eq!(cue.index, idx + 1, "cue index must be 1-based");
        assert!(
            cue.start >= prev_end,
            "cue {} overlaps previous cue: start {:?} < prev_end {:?}",
            cue.index,
            cue.start,
            prev_end
        );
        assert!(
            cue.end >= cue.start,
            "cue {} has inverted timestamps: {:?} > {:?}",
            cue.index,
            cue.start,
            cue.end
        );
        let dur = cue.end - cue.start;
        assert!(
            dur <= opts.max_cue_duration,
            "cue {} duration {:?} exceeds max {:?}",
            cue.index,
            dur,
            opts.max_cue_duration
        );
        assert!(
            !cue.lines.is_empty() && cue.lines.len() <= opts.max_lines,
            "cue {} has {} lines (max {})",
            cue.index,
            cue.lines.len(),
            opts.max_lines
        );
        for line in &cue.lines {
            let w = line.width();
            assert!(
                w <= opts.max_line_chars,
                "cue {} line {:?} has display width {} > {}",
                cue.index,
                line,
                w,
                opts.max_line_chars
            );
        }
        prev_end = cue.end;
    }
}

fn make_words(words: &[&str], step_ms: u64, gap_ms: u64) -> Vec<WordSpan> {
    let mut spans = Vec::with_capacity(words.len());
    let mut t = 0u64;
    for w in words {
        spans.push(WordSpan {
            text: (*w).to_string(),
            start: Duration::from_millis(t),
            end: Duration::from_millis(t + step_ms),
        });
        t += step_ms + gap_ms;
    }
    spans
}

#[test]
fn latin_long_transcript_obeys_broadcast_width_lines_and_duration() {
    let words = [
        "Broadcast",
        "subtitles",
        "must",
        "remain",
        "readable",
        "even",
        "when",
        "speakers",
        "deliver",
        "many",
        "words",
        "without",
        "pausing",
        "for",
        "a",
        "breath",
        "during",
        "a",
        "long",
        "technical",
        "presentation",
        "about",
        "distributed",
        "systems",
    ];
    let transcript = Transcript {
        spans: make_words(&words, 350, 50),
        language: Some("en".into()),
        style: TranscriptStyle::Clean,
    };

    let opts = CueFormatOptions::default();
    let track = SubtitleTrack::from_transcript_with_options(&transcript, &opts);
    assert!(track.cues.len() >= 2);
    assert_broadcast_invariants(&track, &opts);
}

#[test]
fn cjk_unspaced_text_wraps_by_east_asian_display_width() {
    // 30 full-width CJK characters = 60 display columns, exceeds 42 columns per line.
    // Must wrap into 2 lines each <= 42 columns without needing whitespace.
    let transcript = Transcript {
        spans: vec![WordSpan {
            text: "这是一段没有任何空格的中文测试文本用来验证双字节字符换行宽度计算是否正确".into(),
            start: Duration::from_millis(0),
            end: Duration::from_millis(5_000),
        }],
        language: Some("zh".into()),
        style: TranscriptStyle::Clean,
    };

    let opts = CueFormatOptions::default();
    let track = SubtitleTrack::from_transcript_with_options(&transcript, &opts);
    assert_eq!(track.cues.len(), 1);
    assert_eq!(track.cues[0].lines.len(), 2);
    assert_broadcast_invariants(&track, &opts);
}

#[test]
fn mixed_latin_and_cjk_respects_display_width() {
    let transcript = Transcript {
        spans: vec![
            WordSpan {
                text: "使用".into(),
                start: Duration::from_millis(0),
                end: Duration::from_millis(400),
            },
            WordSpan {
                text: "Rust".into(),
                start: Duration::from_millis(450),
                end: Duration::from_millis(900),
            },
            WordSpan {
                text: "编写高性能的".into(),
                start: Duration::from_millis(950),
                end: Duration::from_millis(1_800),
            },
            WordSpan {
                text: "Cohere".into(),
                start: Duration::from_millis(1_850),
                end: Duration::from_millis(2_300),
            },
            WordSpan {
                text: "Transcribe".into(),
                start: Duration::from_millis(2_350),
                end: Duration::from_millis(2_900),
            },
            WordSpan {
                text: "字幕生成器非常简单。".into(),
                start: Duration::from_millis(2_950),
                end: Duration::from_millis(4_200),
            },
        ],
        language: Some("zh".into()),
        style: TranscriptStyle::Clean,
    };

    let opts = CueFormatOptions {
        max_line_chars: 24,
        ..CueFormatOptions::default()
    };
    let track = SubtitleTrack::from_transcript_with_options(&transcript, &opts);
    assert!(!track.cues.is_empty());
    assert_broadcast_invariants(&track, &opts);
}

#[test]
fn punctuation_priority_prefers_sentence_then_clause_then_pause() {
    // Sentence break inside window should beat clause break and pause break.
    let transcript = Transcript {
        spans: vec![
            WordSpan {
                text: "First,".into(),
                start: Duration::from_millis(0),
                end: Duration::from_millis(500),
            },
            WordSpan {
                text: "clause".into(),
                start: Duration::from_millis(550),
                end: Duration::from_millis(1_000),
            },
            WordSpan {
                text: "ends.".into(),
                start: Duration::from_millis(1_050),
                end: Duration::from_millis(1_500),
            },
            WordSpan {
                text: "Second".into(),
                start: Duration::from_millis(1_600),
                end: Duration::from_millis(2_000),
            },
            WordSpan {
                text: "sentence,".into(),
                start: Duration::from_millis(2_050),
                end: Duration::from_millis(2_600),
            },
            WordSpan {
                text: "continues".into(),
                start: Duration::from_millis(2_650),
                end: Duration::from_millis(3_200),
            },
            WordSpan {
                text: "further".into(),
                start: Duration::from_millis(3_250),
                end: Duration::from_millis(3_800),
            },
            WordSpan {
                text: "now".into(),
                start: Duration::from_millis(3_850),
                end: Duration::from_millis(4_300),
            },
        ],
        language: Some("en".into()),
        style: TranscriptStyle::Clean,
    };

    // Force a split before all 8 words fit by capping max_cue_duration to 3s.
    let opts = CueFormatOptions {
        max_cue_duration: Duration::from_secs(3),
        ..CueFormatOptions::default()
    };
    let track = SubtitleTrack::from_transcript_with_options(&transcript, &opts);
    assert!(track.cues.len() >= 2);
    assert_eq!(track.cues[0].lines.join(" "), "First, clause ends.");
    assert_broadcast_invariants(&track, &opts);
}

#[test]
fn rapid_speech_without_punctuation_breaks_at_longest_pause() {
    // 10 words, 400ms each; a 500ms pause after word 4 ("four"), 50ms gaps elsewhere.
    // With max_cue_duration = 3s, not all 10 words fit, so it should break at the 500ms pause.
    let mut spans = Vec::new();
    let words = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    let mut t = 0u64;
    for (i, w) in words.iter().enumerate() {
        spans.push(WordSpan {
            text: (*w).into(),
            start: Duration::from_millis(t),
            end: Duration::from_millis(t + 400),
        });
        let gap = if i == 3 { 500 } else { 50 };
        t += 400 + gap;
    }

    let transcript = Transcript {
        spans,
        language: Some("en".into()),
        style: TranscriptStyle::Clean,
    };
    let opts = CueFormatOptions {
        max_cue_duration: Duration::from_secs(3),
        ..CueFormatOptions::default()
    };
    let track = SubtitleTrack::from_transcript_with_options(&transcript, &opts);
    assert!(track.cues.len() >= 2);
    assert_eq!(track.cues[0].lines.join(" "), "one two three four");
    assert_broadcast_invariants(&track, &opts);
}

#[test]
fn long_pause_splits_cues_and_extends_short_cue_within_gap() {
    let transcript = Transcript {
        spans: vec![
            WordSpan {
                text: "Yes.".into(),
                start: Duration::from_millis(1_000),
                end: Duration::from_millis(1_300),
            },
            WordSpan {
                text: "Later".into(),
                start: Duration::from_millis(5_000),
                end: Duration::from_millis(5_400),
            },
            WordSpan {
                text: "statement.".into(),
                start: Duration::from_millis(5_450),
                end: Duration::from_millis(6_200),
            },
        ],
        language: Some("en".into()),
        style: TranscriptStyle::Clean,
    };

    let opts = CueFormatOptions::default();
    let track = SubtitleTrack::from_transcript_with_options(&transcript, &opts);
    assert_eq!(track.cues.len(), 2);
    // Short cue "Yes." (300ms) has a 3.7s gap after it, so it should be extended to >= 1s.
    assert!(track.cues[0].end - track.cues[0].start >= Duration::from_secs(1));
    assert_broadcast_invariants(&track, &opts);
}
