# 08: Cross-platform egui desktop GUI (autosub-gui)

**What to build:** The `autosub-gui` workspace crate delivering a lightweight, single-window cross-platform desktop app (`egui` / `eframe`) over `autosub-core`, with drag-and-drop and file picker for Media Sources, visual controls for all transcription/formatting options, Start/Cancel with progress bar, live output preview with Copy and Save, overwrite confirmation prompts, and persisted user preferences.

**Blocked by:** 02: Real ffmpeg MediaDecoder & Audio Stream selection, 03: Silence-boundary Speech Chunking & timeline stitching, 05: WebVTT, Transcript Mode & single-pass multi-format output, 06: Local Cohere Transcribe 2.0 inference & Hugging Face model cache, 07: Multi-file CLI runs, progress reporting & graceful cancellation

**Status:** done

- [x] `autosub-gui` is added to the Cargo workspace without introducing GUI dependencies into `autosub-core` or `autosub-cli`
- [x] Users can add one or more Media Sources via drag-and-drop or native file picker
- [x] UI exposes model preset or local GGUF file picker, language selector (Auto or explicit), Transcript Style toggle (`Clean` / `Verbatim`), multi-format checkboxes (SRT, WebVTT, Transcript Mode + paragraph timestamps), Audio Stream index, cue limits, and custom `ffmpeg` path
- [x] Transcription runs on a background worker with live progress bar, phase status text, and a working Cancel button
- [x] Output preview panel displays the generated Subtitle Track or Transcript Mode text with one-click Copy and Save actions
- [x] Existing output files trigger an explicit overwrite confirmation dialog before writing
- [x] User preferences persist across restarts in the OS-standard config directory
- [x] Pure-Rust GUI controller tests verify queueing, cancellation, overwrite confirmation flow, preview updates, and settings persistence without requiring a display server
- [x] GUI visual theme follows the Autosub brand guidelines in `design/logo/kit/BRAND-GUIDELINES.md`: Carbon Ink (`#111318`) dark surface with Cobalt Glow (`#5E82FF`) / Electric Cobalt (`#2454FF`) accents and Pure White (`#FFFFFF`) text (or approved light theme on `#FFFFFF`/`#F4F6FB` with `#2454FF` and `#111318`)
- [x] Window icon uses the exported app-icon tile from `design/logo/kit/exports/symbol/` and the header displays the official horizontal lockup asset (minimum 96 px wide, with clear space; never retyping the wordmark in a system font)
- [x] Timestamps and subtitle/transcript preview use a monospace font styling consistent with the brand guidelines
