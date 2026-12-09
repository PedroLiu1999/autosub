# Autosub v1 — Local Rust + Cohere Transcribe 2.0 Subtitle & Transcript Generator

Status: ready-for-agent

## Problem Statement

Creating accurate subtitles or readable transcripts from video and audio files typically forces users into a painful trade-off: cloud speech-to-text APIs impose file-size limits, recurring per-minute fees, API key management, and privacy concerns, while local Python-based transcription setups require heavy virtual environments, manual model wrangling, and fragile dependencies. Users who work with long-form videos, multi-language recordings (including CJK), or multiple local files need a fast, private, local-first tool that turns any video or audio file into well-timed subtitles or clean prose — both from the command line for scripting and from a simple desktop interface for everyday use.

## Solution

Autosub is a local-first Rust application powered by Cohere Transcribe 2.0 (running locally via quantized GGUF weights with GPU acceleration and CPU fallback). Users feed one or more local Media Sources — either via a headless CLI or a lightweight cross-platform desktop GUI — and receive accurately timed Subtitle Tracks (SRT and/or WebVTT) and/or paragraph-broken plain prose in Transcript Mode, all from a single transcription pass. Autosub automatically downloads and caches the selected model on first run, extracts the desired Audio Stream via `ffmpeg`, splits long recordings into silence-bounded Speech Chunks, stitches 10 ms Word Spans back onto the Media Source timeline, formats readable Subtitle Cues (including Unicode display-width handling for CJK), and writes outputs atomically without clobbering existing files.

## User Stories

### Core Transcription & CLI Workflow

1. As a CLI user, I want to run `autosub <media-source>` on a local video or audio file, so that an SRT Subtitle Track is generated alongside the Media Source with the same stem and `.srt` extension.
2. As a CLI user, I want to specify an explicit output path with `-o <path>` when transcribing a single Media Source, so that I can place the generated file wherever I want.
3. As a CLI user, I want the output format to be inferred from the `-o` file extension when `--format` is omitted, so that running `-o talk.vtt` or `-o notes.txt` produces the expected format automatically.
4. As a CLI user, I want to pass multiple Media Sources in a single invocation, so that I can process an entire folder of videos or recordings without writing a shell loop.
5. As a CLI user, I want multi-file runs to continue processing remaining Media Sources when one file fails and report a per-file summary with a non-zero exit code, so that one corrupt video does not discard hours of transcription work.
6. As a CLI user, I want to request multiple output formats in a single transcription pass (for example `--format srt,vtt,txt`), so that I can get both a Subtitle Track and a Transcript Mode document without running inference twice.
7. As a CLI user, I want `autosub` to refuse to overwrite an existing output file unless `--overwrite` (`-y`) is explicitly passed, so that I never accidentally destroy hand-edited subtitles.
8. As a CLI user, I want all outputs to be written atomically via a temporary file and rename, so that pressing Ctrl-C or encountering a crash never leaves behind corrupted or half-written files.
9. As a CLI user, I want clear progress feedback during model download, audio extraction, and Speech Chunk transcription, so that I know the tool is making progress on long videos.

### Model Selection, Hardware & Caching

10. As a user on typical consumer hardware, I want `autosub` to default to `cohere-transcribe-2.0-nano` (450M Q8_0), so that first-run downloads are small and transcription starts quickly.
11. As a user who prioritizes maximum accuracy, I want to select `cohere-transcribe-2.0` (2B Q8_0) via `--model` or the GUI model dropdown, so that I can trade extra VRAM and runtime for higher recognition quality.
12. As a first-time user, I want `autosub` to automatically download the selected GGUF model from Hugging Face into my OS cache directory with a progress bar and atomic write, so that I do not have to manually locate and place model files.
13. As an offline or advanced user, I want to point `autosub` at a local GGUF file via `--model-path` (or a GUI file picker), so that I can run completely offline or test custom quantizations.
14. As a user with a supported GPU (CUDA, Metal, or Vulkan), I want local inference to accelerate on my GPU and fall back cleanly to CPU when no GPU is available, so that transcription is fast on my machine without manual tuning.

### Media Decoding & Long-Audio Handling

15. As a user working with arbitrary video and audio containers (MP4, MKV, MOV, WebM, MP3, M4A, WAV, FLAC), I want `autosub` to extract a 16 kHz mono Audio Stream via `ffmpeg`, so that virtually any media format works reliably.
16. As a user transcribing multi-language MKV or MP4 videos, I want `autosub` to default to Audio Stream `0` and let me pick another stream via `--audio-track <index>` (or a GUI selector), so that I can subtitle the original voice track instead of a dubbed track.
17. As a user whose `ffmpeg` is not on `PATH`, I want to configure a custom `ffmpeg` executable path via `--ffmpeg-path` or a persisted GUI setting, and receive a clear actionable error when `ffmpeg` cannot be found, so that I know exactly how to fix my setup.
18. As a user transcribing long recordings (lectures, podcasts, full-length movies), I want `autosub` to split the Audio Stream into Speech Chunks of at most 30 seconds at natural silence boundaries and realign every Word Span onto the original Media Source timeline, so that long videos maintain accurate timestamps without mid-word cuts.

### Language, Transcript Style & Formatting

19. As a user with mixed-language media, I want `autosub` to auto-detect the spoken language across Cohere Transcribe 2.0's 14 supported languages by default, while allowing an explicit `--language` override, so that I do not have to specify the language unless auto-detection needs guidance.
20. As a user producing readable subtitles or notes, I want `autosub` to default to the `Clean` Transcript Style (stripping conversational filler words), while offering a `--verbatim` flag (and GUI toggle) to preserve fillers, stutters, and repetitions when needed.
21. As a subtitle viewer, I want SRT and WebVTT Subtitle Tracks to follow broadcast readability defaults (max 42 display-width columns per line, max 2 lines per Subtitle Cue, 1–7 seconds per cue, breaking preferentially at sentence punctuation, then clauses, then speech pauses), so that subtitles are comfortable to read.
22. As a power user with custom style guidelines, I want `--max-line-chars` and `--max-cue-duration` overrides (and matching GUI controls), so that I can adapt Subtitle Cue density to my target platform.
23. As a user subtitling Chinese, Japanese, or Korean Media Sources, I want line wrapping to measure Unicode display width (counting full-width characters as 2 columns) and allow character-level line breaks when spaces are absent, so that CJK subtitles never overflow the screen.
24. As a user who wants readable notes or LLM input rather than timed captions, I want Transcript Mode (`--format txt`) to render a Transcript as clean, paragraph-broken plain prose by default, so that I can read or copy it immediately.
25. As a researcher or editor reviewing a long recording in Transcript Mode, I want an optional `--timestamps` toggle (and GUI checkbox) that prefixes each paragraph with its start timestamp (e.g. `[00:01:23]`), so that I can jump back to the exact moment in the Media Source.

### Cross-Platform Desktop GUI

26. As a desktop user on Linux, macOS, or Windows, I want a lightweight native single-window GUI where I can drag-and-drop or pick one or more Media Sources, so that I can generate subtitles without touching a terminal.
27. As a desktop user, I want controls in the GUI to choose model preset or local GGUF file, language (Auto or explicit), Transcript Style (`Clean` / `Verbatim`), output formats (SRT, WebVTT, Transcript Mode checkboxes, plus paragraph timestamps), Audio Stream index, cue formatting overrides, and `ffmpeg` path, so that all core capabilities are accessible visually.
28. As a desktop user, I want to start and cancel transcription jobs from the GUI while watching a progress bar and status message, so that I stay in control during long runs.
29. As a desktop user, I want to preview the generated Subtitle Track or Transcript Mode output directly in the window with one-click Copy and Save actions, so that I can inspect and use the result immediately.
30. As a desktop user, I want the GUI to prompt for confirmation before overwriting an existing output file, so that I get the same overwrite protection as the CLI.
31. As a desktop user, I want my GUI preferences (such as custom `ffmpeg` path, preferred model, and default output formats) to persist between sessions, so that I do not have to reconfigure them every time I open the app.

## Implementation Decisions

- **Workspace Architecture**: Organize the repository as a three-crate Cargo workspace (`autosub-core`, `autosub-cli`, and `autosub-gui`) per ADR-0003. All domain types, pipeline orchestration, audio chunking, cue segmentation, formatters, model caching, and trait seams live in `autosub-core`. `autosub-cli` remains strictly headless with no GUI dependencies; `autosub-gui` wraps `autosub-core` with `egui` (`eframe`).
- **Domain Model Alignment**: Code types and public APIs in `autosub-core` use the canonical vocabulary from `GLOSSARY.md`: `MediaSource`, `AudioStream`, `SpeechChunk`, `WordSpan`, `Transcript`, `TranscriptStyle` (`Clean` | `Verbatim`), `SubtitleCue`, `SubtitleTrack`, and `OutputFormat` (`Srt`, `Vtt`, `Txt { timestamps: bool }`).
- **Local Inference Seam (`Transcriber`)**: Define a `Transcriber` trait in `autosub-core` that accepts a `SpeechChunk` and transcription options (language override, `TranscriptStyle`, cancellation token) and returns `WordSpan` items plus detected language. Implement the default local backend using `transcribe_cpp` (per ADR-0001) with Cargo feature flags exposing `ggml` acceleration backends (CUDA, Metal, Vulkan, CPU). Default model preset is `cohere-transcribe-2.0-nano` (450M Q8_0), with `cohere-transcribe-2.0` (2B Q8_0) selectable as a preset and arbitrary local GGUF files supported via path override.
- **Model Cache & Auto-Download**: Implement a model manager in `autosub-core` that resolves preset identifiers to Hugging Face GGUF URLs, caches weights in the OS-standard cache directory (via platform directory conventions), streams downloads with progress callbacks, and commits downloaded files via temp-file + atomic rename so interrupted downloads never corrupt the cache.
- **Media Decoding Seam (`MediaDecoder`)**: Define a `MediaDecoder` trait in `autosub-core` that extracts a 16 kHz mono f32 PCM `AudioStream` from a `MediaSource` for a given stream index. Implement the default backend as an external `ffmpeg` subprocess (per ADR-0002) that resolves `ffmpeg` from an explicit configured path first, then `PATH`, surfacing a clear structured error with installation guidance when unavailable.
- **Silence-Boundary Chunking (`AudioChunker`)**: Implement a pure-Rust energy/silence-based `AudioChunker` (behind a chunker trait so Silero VAD can be added later) that splits an `AudioStream` into `SpeechChunk` slices of at most 30 seconds by searching for the lowest-energy quiet region near the window boundary, skipping extended pure-silence regions, and tagging each `SpeechChunk` with its exact start offset on the `MediaSource` timeline. The pipeline offsets every returned `WordSpan` by its chunk's start offset and stitches them into a single ordered `Transcript`.
- **Subtitle Cue Segmentation**: Build a deterministic cue builder that consumes a `Transcript` and produces a `SubtitleTrack` honoring configurable limits (defaults: 42 Unicode display-width columns per line, max 2 lines per `SubtitleCue`, 1–7 s duration). Line-length calculation uses Unicode East Asian display width so full-width CJK characters count as 2 columns, and wrapping falls back to character-level breaks when no whitespace exists. Break scoring prioritizes sentence-ending punctuation (`.`, `?`, `!`, `。`, `？`, `！`), then clause punctuation (`,`, `;`, `、`, `，`), then longest inter-word pause, while guaranteeing monotonically non-overlapping cue timestamps.
- **Multi-Format Rendering & Transcript Mode**: Render a single `Transcript` into any requested combination of formats (`Srt`, `Vtt`, `Txt`) in one pass. `Srt` uses comma milliseconds (`HH:MM:SS,mmm`); `Vtt` emits the `WEBVTT` header and dot milliseconds (`HH:MM:SS.mmm`). Transcript Mode (`Txt`) groups `WordSpan` sequences into readable paragraphs on extended pauses or sentence clusters, optionally prefixing each paragraph with `[HH:MM:SS]` when timestamps are enabled.
- **Atomic Output & Multi-File Error Semantics**: Before writing any output file, check overwrite policy (`fail` unless `--overwrite` / GUI confirmation). Write each output to a sibling temporary file in the target directory and atomically rename on completion, cleaning up temp files on error or cancellation. Multi-file runs process each `MediaSource` independently, collect per-file outcomes, and exit non-zero if any source failed.
- **Cancellation & Progress Reporting**: Thread a cooperative cancellation token and a structured progress callback (phases: downloading model, extracting audio, transcribing chunk `i/n`, writing outputs) through the `autosub-core` pipeline so both CLI progress bars / Ctrl-C handling and GUI progress bar / Cancel button share the same mechanism.
- **GUI State Separation & Persistence**: Structure `autosub-gui` with a pure-Rust application state/controller layer that owns settings, job queue, background worker channel, overwrite confirmation state, and output preview buffer, keeping `egui` rendering thin. Persist user settings (custom `ffmpeg` path, default model, formats, style, cue limits) in the OS-standard config directory.

## Testing Decisions

- **What Makes a Good Test**: Tests verify observable external behavior and domain invariants (e.g. valid SRT/VTT syntax, non-overlapping monotonic timestamps, CJK display-width wrapping, silence-boundary timeline alignment, atomic write cleanup, overwrite protection, multi-file partial-failure reporting, CLI flags and exit codes) rather than internal helper functions or private struct fields.
- **Production Seams**: Only two production traits exist at true external I/O boundaries — `MediaDecoder` (the `ffmpeg` subprocess boundary) and `Transcriber` (the `transcribe_cpp` GGUF inference boundary). All core logic runs for real in tests by injecting deterministic fakes at these two seams.
- **Modules to Test**:
  - `autosub-core` pipeline integration tests: end-to-end runs through fake `MediaDecoder` (synthetic PCM with speech bursts + silence gaps, and error cases) + fake `Transcriber` (Latin, CJK, punctuation-heavy, empty/silent, and failing chunks) verifying chunk stitching, cue segmentation, SRT/VTT/Transcript Mode rendering, multi-format emission, atomic writes, overwrite guards, cancellation, and multi-file error aggregation.
  - `autosub-core` model manager tests: real HTTP download, progress callbacks, cache hits, and atomic rename tested against a local mock HTTP server (no extra production seam).
  - `autosub-cli` tests: argument parsing, format inference from `-o`, missing `ffmpeg` error messaging, overwrite flag behavior, and exit codes using the CLI runner with injected seams plus binary invocation tests.
  - `autosub-gui` state tests: pure-Rust GUI controller tests covering file queueing, cancellation, overwrite confirmation flow, settings persistence, and preview updates without requiring a display server.
  - Opt-in smoke tests (`#[ignore]`): real `ffmpeg` decoding on a small generated media fixture and real `transcribe_cpp` inference with `cohere-transcribe-2.0-nano` for manual local verification.
- **Prior Art**: This is a greenfield Rust repository with no existing test suite yet; the above establishes the project's testing conventions.

## Out of Scope

- Cloud or remote HTTP transcription backends (Cohere API, OpenRouter, self-hosted vLLM) — kept pluggable via the `Transcriber` trait, not implemented in v1.
- Speaker diarization (identifying and labeling multiple speakers).
- Styled subtitle formats such as ASS/SSA or karaoke word-highlighting effects.
- Structured JSON transcript export (can be added as an additional `OutputFormat` later if needed).
- Bundling `ffmpeg` binaries or model weights inside application installers/releases.
- Live microphone dictation, streaming URLs, or downloading remote videos (e.g. YouTube).
- Hardcoding/burning subtitles into video files (muxing or re-encoding video).
- Silero VAD / ONNX-based speech detection (kept pluggable behind the chunker trait if pure-Rust silence detection proves insufficient on noisy media).

## Further Notes

- Domain terminology is governed by `GLOSSARY.md`; implementation tickets and code should use those exact terms and avoid the listed synonyms.
- Key architectural trade-offs are recorded in `docs/adr/0001-local-gguf-via-transcribe-cpp.md`, `docs/adr/0002-ffmpeg-subprocess-for-media-decoding.md`, and `docs/adr/0003-workspace-split-and-egui-gui.md`.
- Local development machine note: `ffmpeg` is not currently installed on `PATH` and will need to be installed to run the opt-in real-media smoke tests.
