# 06: Local Cohere Transcribe 2.0 inference & Hugging Face model cache

**What to build:** Real local Cohere Transcribe 2.0 inference via `transcribe_cpp` (with Cargo feature flags for CUDA, Metal, Vulkan, and CPU fallback), automatic first-run GGUF model download and atomic caching from Hugging Face (`cohere-transcribe-2.0-nano` default, `cohere-transcribe-2.0` selectable), and CLI controls `--model`, `--model-path`, `--language`, and `--verbatim`.

**Blocked by:** 01: End-to-end SRT tracer bullet (workspace, core pipeline & CLI)

**Status:** done

- [x] Model manager maps presets `cohere-transcribe-2.0-nano` (default) and `cohere-transcribe-2.0` to Hugging Face GGUF URLs and caches them in the OS-standard cache directory
- [x] First-run model download streams with progress callbacks and commits via temp-file + atomic rename so interrupted downloads never corrupt the cache
- [x] `--model-path` loads an arbitrary local GGUF file directly without network access
- [x] Local `Transcriber` implementation wraps `transcribe_cpp` behind Cargo feature flags for CUDA, Metal, Vulkan, and CPU, honoring `--language` (default auto-detect) and Transcript Style (`Clean` default, `--verbatim` opt-in) and returning 10 ms Word Spans
- [x] Model download, cache hit, and interrupted-download cleanup are tested against a local mock HTTP server
- [x] An opt-in `#[ignore]` smoke test verifies real `transcribe_cpp` inference with `cohere-transcribe-2.0-nano` when weights are present locally
