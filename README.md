<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="design/logo/kit/masters/autosub-horizontal-on-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="design/logo/kit/masters/autosub-horizontal-color.svg" />
  <img src="design/logo/kit/masters/autosub-horizontal-color.svg" alt="Autosub" width="360" />
</picture>

**Local-first Rust subtitle and transcript generator powered by Cohere Transcribe 2.0 (GGUF).**

[![CI](https://img.shields.io/github/actions/workflow/status/PedroLiu1999/autosub/ci.yml?branch=main&style=flat-square&logo=githubactions&logoColor=white&label=CI)](https://github.com/PedroLiu1999/autosub/actions/workflows/ci.yml)
[![Rust 2021](https://img.shields.io/badge/rust-2021-2454FF?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-111318?style=flat-square)](LICENSE)
[![Version](https://img.shields.io/github/v/release/PedroLiu1999/autosub?style=flat-square&color=2454FF&label=version)](https://github.com/PedroLiu1999/autosub/releases)
[![Engine: Cohere Transcribe 2.0 GGUF](https://img.shields.io/badge/engine-Cohere%20Transcribe%202.0%20GGUF-111318?style=flat-square&logo=huggingface&logoColor=white)](https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf)

</div>

---

## Overview

Autosub turns spoken audio from local video and audio **Media Sources** into timed **Subtitle Tracks** (SRT and WebVTT) and readable plain-prose documents in **Transcript Mode**, running inference locally with quantized Cohere Transcribe 2.0 GGUF weights.

### Implemented Today (Tracer Bullet)

- **Core Pipeline (`autosub-core`)**: End-to-end SRT pipeline (`run_srt_pipeline`) built around the canonical domain model (`MediaSource`, `AudioStream`, `SpeechChunk`, `WordSpan`, `Transcript`, `TranscriptStyle`, `SubtitleCue`, `SubtitleTrack`, `OutputFormat`).
- **Testable Seams**: `MediaDecoder` and `Transcriber` trait boundaries enabling deterministic tests with in-memory fakes.
- **Safe File I/O**: Atomic writes via temporary file + rename (`write_atomic`) and default no-clobber overwrite protection.
- **Headless CLI (`autosub-cli`)**: `clap`-based `autosub` binary accepting a `MEDIA_SOURCE`, optional `-o` / `--output`, and `-y` / `--overwrite` (currently wired to placeholder seams until the `ffmpeg` and `transcribe_cpp` backends land).

### Planned for v1

- **Universal Media Decoding**: External `ffmpeg` subprocess extracting 16 kHz mono PCM **Audio Streams** with multi-track selection (`--audio-track`).
- **Silence-Boundary Chunking**: Splitting long recordings into <= 30 s **Speech Chunks** at natural silence boundaries and realigning **Word Spans** onto the **Media Source** timeline.
- **Local GGUF Inference & Caching**: `transcribe_cpp` backend (`cohere-transcribe-2.0-nano` default, `cohere-transcribe-2.0` selectable, GPU acceleration with CPU fallback) and automatic Hugging Face model caching.
- **Broadcast Formatting & Multi-Format Output**: Unicode display-width wrapping (including CJK), `Clean` vs. `Verbatim` **Transcript Style**, WebVTT, and **Transcript Mode** (`.txt` with optional paragraph timestamps) in one pass.
- **Multi-File CLI & Desktop GUI**: Batch processing with progress/cancellation and a cross-platform `egui` (`eframe`) desktop app (`autosub-gui`).

---

## Architecture

![Autosub v1 System Design](docs/system-design.svg)

> Only `MediaDecoder` and `Transcriber` cross external I/O boundaries, keeping the core pipeline deterministic and testable with fakes.

See the interactive [System Design Diagram](docs/system-design.html) and Architecture Decision Records:
- [ADR-0001: Local GGUF inference via `transcribe_cpp`](docs/adr/0001-local-gguf-via-transcribe-cpp.md)
- [ADR-0002: External `ffmpeg` subprocess for media decoding](docs/adr/0002-ffmpeg-subprocess-for-media-decoding.md)
- [ADR-0003: Cargo workspace split with pure-Rust `egui` desktop GUI](docs/adr/0003-workspace-split-and-egui-gui.md)

---

## Workspace & Documentation Layout

| Path | Purpose |
|---|---|
| [`crates/autosub-core`](crates/autosub-core) | Domain types, pipeline orchestration, trait seams, subtitle formatting, and atomic file I/O |
| [`crates/autosub-cli`](crates/autosub-cli) | Headless `autosub` CLI binary built with `clap` |
| `crates/autosub-gui` (planned) | Cross-platform `egui` / `eframe` desktop GUI ([ADR-0003](docs/adr/0003-workspace-split-and-egui-gui.md)) |
| [`GLOSSARY.md`](GLOSSARY.md) | Canonical domain vocabulary for code, specs, and docs |
| [`docs/system-design.svg`](docs/system-design.svg) · [`docs/system-design.html`](docs/system-design.html) | System architecture diagram (standalone SVG and interactive HTML) |
| [`docs/adr/`](docs/adr/) | Architecture Decision Records (`0001`–`0003`) |
| [`design/logo/kit/`](design/logo/kit/) | Brand guidelines, master SVGs, PNG/PWA exports, and presentation board |

---

## Quick Start & Usage

### Prerequisites

- **Rust toolchain** (Edition 2021)
- **`ffmpeg`** on `PATH` (or via a configured path) once the `ffmpeg` `MediaDecoder` backend is wired

### Build & Test

```bash
cargo test
cargo build
cargo run -p autosub-cli -- --help
```

### Current CLI Signature

```text
autosub <MEDIA_SOURCE> [-o <PATH>] [-y|--overwrite]
```

> **Note:** `autosub-cli` currently runs against unwired placeholder seams for `MediaDecoder` and `Transcriber` until the `ffmpeg` and `transcribe_cpp` backends are connected.

---

## v1 Roadmap

- [x] End-to-end SRT tracer bullet (`autosub-core` + `autosub-cli`)
- [ ] `ffmpeg` `MediaDecoder` and **Audio Stream** selection
- [ ] Silence-boundary **Speech Chunk** splitting
- [ ] Broadcast **Subtitle Cue** segmentation and CJK display-width wrapping
- [ ] WebVTT and **Transcript Mode** multi-format output
- [ ] Local Cohere Transcribe 2.0 GGUF inference and model cache
- [ ] Multi-file CLI progress reporting and cancellation
- [ ] Cross-platform `egui` desktop GUI (`autosub-gui`)

---

## Branding

Autosub uses the **Fast Quotes** mark — twin sweeping quotation marks angled forward in sync like speed wings, uniting spoken words and velocity.

| Token | HEX | RGB | Role |
|---|---|---|---|
| **Electric Cobalt** | `#2454FF` | `36, 84, 255` | Primary brand mark & app-icon tile |
| **Carbon Ink** | `#111318` | `17, 19, 24` | Wordmark & dark-mode surface |
| **Cobalt Glow** | `#5E82FF` | `94, 130, 255` | Dark-UI symbol variant |
| **Pure White** | `#FFFFFF` | `255, 255, 255` | Reversed mark & light backgrounds |

- **Typography**: `Inter` (Regular 400, SemiBold 600, Bold 700) paired with `JetBrains Mono` for CLI flags, timestamps, and code. The SVG wordmark uses custom-constructed outlined paths and should never be retyped in a system font.
- **Brand Resources**:
  - [Brand Guidelines](design/logo/kit/BRAND-GUIDELINES.md)
  - [Master SVGs](design/logo/kit/masters/)
  - [Exports (PNG, Web, PWA)](design/logo/kit/exports/)
  - [Brand Presentation Board](design/logo/kit/presentation/autosub-presentation.html)

---

## License

MIT — see [`LICENSE`](LICENSE).
