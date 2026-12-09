---
status: accepted
---

# External ffmpeg subprocess for media decoding

We extract and resample audio from video and audio files by invoking `ffmpeg` as an external subprocess rather than decoding in-process. Video containers and codecs vary widely in the wild, and delegating demuxing/resampling to `ffmpeg` gives universal format support without pulling heavy C build/linking dependencies into Cargo.

## Considered Options

- **Pure-Rust decoding (`symphonia` + `rubato`)**: zero external runtime dependencies and a single self-contained binary, but incomplete coverage for real-world video containers and codecs.
- **In-process FFmpeg C bindings (`ffmpeg-next`)**: full codec support without subprocesses, but significantly complicates cross-platform builds and linking.
