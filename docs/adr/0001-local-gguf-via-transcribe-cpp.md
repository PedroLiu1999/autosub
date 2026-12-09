---
status: accepted
---

# Local GGUF inference via transcribe_cpp behind a Transcriber trait

We run Cohere Transcribe 2.0 locally in-process using the `transcribe_cpp` Rust bindings (`ggml` with CUDA, Metal, Vulkan, and CPU backends) behind a `Transcriber` trait, defaulting to `cohere-transcribe-2.0-nano` (450M Q8_0) with `cohere-transcribe-2.0` (2B Q8_0) selectable. Local execution avoids cloud API keys, network latency, and the 25 MB per-request upload cap for long videos, while the trait seam keeps remote HTTP backends (Cohere API or self-hosted vLLM) pluggable later.

## Considered Options

- **Cohere Cloud API / OpenRouter**: simpler build and no local weights, but imposes a 25 MB request limit, per-minute cost, and requires network/API keys.
- **CrispASR CLI/server subprocess**: avoids linking C++/ggml in Cargo, but requires users to install and manage a second external binary.
- **Python sidecar (`transformers` / `vLLM`)**: official reference runtime, but heavy to distribute cross-platform alongside a Rust CLI and desktop GUI.
