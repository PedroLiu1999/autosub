# 03: Silence-boundary Speech Chunking & timeline stitching

**What to build:** Long-audio handling in `autosub-core` so multi-minute or multi-hour Audio Streams are split at natural quiet/silence boundaries into Speech Chunks of at most 30 seconds (skipping extended pure-silence stretches), transcribed independently, and stitched back into a single Transcript with every Word Span accurately offset onto the original Media Source timeline.

**Blocked by:** 01: End-to-end SRT tracer bullet (workspace, core pipeline & CLI)

**Status:** done

- [x] Pure-Rust silence-boundary chunker is implemented behind a chunker trait so alternative VAD backends remain pluggable
- [x] Every emitted Speech Chunk is at most 30 seconds long and carries its exact start offset on the Media Source timeline
- [x] Split points prefer the quietest region near the window boundary rather than cutting mid-speech, and extended pure-silence regions are skipped
- [x] Word Spans returned from each Speech Chunk are shifted by the chunk's start offset and stitched into a monotonically ordered Transcript
- [x] Short Audio Streams (≤30 s) and completely silent Audio Streams are handled cleanly without panics or empty invalid cues
- [x] End-to-end pipeline tests with synthetic multi-minute PCM fixtures (speech bursts + silence gaps) verify chunk bounds and timeline alignment
