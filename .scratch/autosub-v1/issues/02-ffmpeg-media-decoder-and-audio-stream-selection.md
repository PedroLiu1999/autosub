# 02: Real ffmpeg MediaDecoder & Audio Stream selection

**What to build:** Real media decoding backed by an external `ffmpeg` subprocess so users can pass any standard video or audio Media Source (MP4, MKV, MOV, WebM, MP3, M4A, WAV, FLAC) and extract a 16 kHz mono f32 PCM Audio Stream, defaulting to Audio Stream `0` with `--audio-track <index>` to pick another stream and `--ffmpeg-path` to override `PATH` discovery.

**Blocked by:** 01: End-to-end SRT tracer bullet (workspace, core pipeline & CLI)

**Status:** done

- [x] `ffmpeg` executable is resolved from an explicit configured path first, then `PATH`
- [x] When `ffmpeg` cannot be found, `autosub` fails with a clear, actionable error explaining how to install `ffmpeg` or pass `--ffmpeg-path`
- [x] `--audio-track <index>` selects the requested Audio Stream from multi-track videos, defaulting to `0`, and returns a clear error when the requested stream index does not exist
- [x] Decoded output is normalized to 16 kHz mono f32 PCM samples suitable for Cohere Transcribe 2.0
- [x] CLI tests cover `--ffmpeg-path`, `--audio-track`, and missing-`ffmpeg` error messaging without requiring `ffmpeg` on CI
- [x] An opt-in `#[ignore]` smoke test verifies real `ffmpeg` extraction against a small generated media fixture when `ffmpeg` is available locally
