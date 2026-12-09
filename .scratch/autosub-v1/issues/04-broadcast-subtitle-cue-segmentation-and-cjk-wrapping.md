# 04: Broadcast Subtitle Cue segmentation & CJK display-width wrapping

**What to build:** Readable broadcast-quality Subtitle Cue segmentation from 10 ms Word Spans, enforcing 42 Unicode display-width columns per line (counting full-width CJK characters as 2 columns and allowing character-level breaks when spaces are absent), max 2 lines per Subtitle Cue, 1–7 s cue duration, punctuation/pause-first breaks, and CLI overrides `--max-line-chars` and `--max-cue-duration`.

**Blocked by:** 01: End-to-end SRT tracer bullet (workspace, core pipeline & CLI)

**Status:** done

- [x] Subtitle Cues default to max 42 Unicode display-width columns per line, max 2 lines per cue, and 1–7 s duration
- [x] Break selection prioritizes sentence-ending punctuation (`.`, `?`, `!`, `。`, `？`, `！`), then clause punctuation (`,`, `;`, `、`, `，`), then longest inter-word pause
- [x] CJK and mixed Latin/CJK text measures Unicode East Asian display width (full-width characters count as 2 columns) and wraps cleanly at character boundaries when whitespace is absent
- [x] Produced Subtitle Cues have strictly monotonic, non-overlapping start and end timestamps
- [x] CLI exposes `--max-line-chars` and `--max-cue-duration` overrides that propagate to cue segmentation
- [x] Tests verify Latin, CJK, punctuation-heavy, rapid-speech, and long-pause Transcripts against all readability and timing invariants
