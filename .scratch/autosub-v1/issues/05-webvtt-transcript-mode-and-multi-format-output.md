# 05: WebVTT, Transcript Mode & single-pass multi-format output

**What to build:** Support for WebVTT (`.vtt`) Subtitle Tracks and Transcript Mode (`.txt` paragraph-broken plain prose, with optional `--timestamps` paragraph prefixes like `[00:01:23]`), automatic format inference from the `-o` extension when `--format` is omitted, and requesting multiple formats in one transcription pass (e.g. `--format srt,vtt,txt`).

**Blocked by:** 01: End-to-end SRT tracer bullet (workspace, core pipeline & CLI), 04: Broadcast Subtitle Cue segmentation & CJK display-width wrapping

**Status:** done

- [x] WebVTT output begins with the `WEBVTT` header and formats timestamps with dot milliseconds (`HH:MM:SS.mmm`)
- [x] Transcript Mode (`--format txt`) renders paragraph-broken plain prose with no timestamps by default, and prefixes each paragraph with `[HH:MM:SS]` when `--timestamps` is enabled
- [x] When `--format` is omitted and `-o` is provided, the output format is inferred from the `-o` extension (`.srt`, `.vtt`, `.txt`)
- [x] Requesting multiple formats (e.g. `--format srt,vtt,txt`) runs transcription once and writes all requested outputs atomically
- [x] Combining `-o` with multiple formats or multiple Media Sources produces a clear validation error
- [x] Integration tests verify single-pass multi-format emission, extension inference, WebVTT formatting, and Transcript Mode with and without timestamps
