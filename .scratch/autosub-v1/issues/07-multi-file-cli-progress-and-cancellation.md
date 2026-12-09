# 07: Multi-file CLI runs, progress reporting & graceful cancellation

**What to build:** Full multi-file CLI execution that accepts one or more Media Sources, continues processing remaining sources when one fails (reporting a per-file summary and exiting non-zero), displays live progress across download, extraction, chunk transcription, and write phases, and supports graceful Ctrl-C cooperative cancellation without leaving partial temp files behind.

**Blocked by:** 01: End-to-end SRT tracer bullet (workspace, core pipeline & CLI), 05: WebVTT, Transcript Mode & single-pass multi-format output

**Status:** done

- [x] CLI accepts multiple Media Sources and writes `<stem>.<ext>` alongside each source for every requested format
- [x] When one Media Source fails (e.g. decode error, overwrite conflict, or transcription failure), remaining sources still run and the CLI prints a per-file summary and exits non-zero
- [x] Structured progress events (model download, audio extraction, Speech Chunk `i/n`, output write) drive live CLI progress feedback
- [x] Cooperative cancellation token stops in-flight work cleanly on Ctrl-C and removes any temporary files
- [x] Integration tests with fake seams verify partial-failure continuation, exit codes, progress event ordering, and mid-run cancellation cleanup
