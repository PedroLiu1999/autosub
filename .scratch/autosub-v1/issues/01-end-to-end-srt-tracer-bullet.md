# 01: End-to-end SRT tracer bullet (workspace, core pipeline & CLI)

**What to build:** A minimal, complete vertical slice of `autosub`: a headless CLI command (`autosub <media-source> [-o <path>]`) backed by `autosub-core` that accepts a local Media Source, runs it through the `MediaDecoder` and `Transcriber` seams to produce a Transcript, renders a valid SRT Subtitle Track, and writes it atomically alongside the Media Source (or to `-o`) while refusing to overwrite an existing file unless `--overwrite` (`-y`) is passed.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] Cargo workspace contains `autosub-core` and `autosub-cli`, with `autosub-cli` strictly headless (no GUI dependencies)
- [x] Core domain types use the canonical `GLOSSARY.md` vocabulary (`MediaSource`, `AudioStream`, `SpeechChunk`, `WordSpan`, `Transcript`, `TranscriptStyle`, `SubtitleCue`, `SubtitleTrack`)
- [x] `MediaDecoder` and `Transcriber` traits define the two external I/O seams in `autosub-core`
- [x] Running the CLI with a single Media Source writes `<stem>.srt` next to the source by default, or to the explicit `-o` path when provided
- [x] Existing output files are never overwritten unless `--overwrite` (`-y`) is specified, returning a clear error otherwise
- [x] Outputs are written atomically via a sibling temporary file and rename, leaving no leftover temp files on error
- [x] End-to-end integration tests with fake `MediaDecoder` and `Transcriber` implementations verify SRT output syntax, overwrite protection, and atomic write cleanup
