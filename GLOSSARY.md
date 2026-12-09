# Autosub

Autosub turns spoken audio from video and audio files into timed subtitles and readable text transcripts.

## Language

### Media & Segmentation

**Media Source**:
An input video or audio file supplied by the user for transcription.
_Avoid_: Input file, asset, clip

**Audio Stream**:
A single decoded mono audio channel extracted from a Media Source, selected by stream index when a video contains multiple tracks.
_Avoid_: Audio track, sound channel

**Speech Chunk**:
A bounded slice of an Audio Stream cut at a natural silence boundary, carrying its start offset on the Media Source timeline.
_Avoid_: Segment, window, batch

### Transcription & Output

**Word Span**:
A single recognized word or token paired with its start and end timestamps on the Media Source timeline.
_Avoid_: Token, timed word, word segment

**Transcript**:
The ordered sequence of Word Spans and detected language produced from a Media Source, before formatting for a specific output.
_Avoid_: Raw output, recognition result, text

**Transcript Style**:
Whether conversational filler words, stutters, and repetitions are stripped (`Clean`) or preserved (`Verbatim`).
_Avoid_: Normalization mode, filler mode

**Transcript Mode**:
Output formatting that renders a Transcript as paragraph-broken plain prose (optionally prefixed with paragraph timestamps), rather than timed subtitle cues.
_Avoid_: Plain mode, text export

**Subtitle Cue**:
A single timed display unit containing one or two lines of text bounded by a start and end timestamp.
_Avoid_: Caption, subtitle entry, line, block

**Subtitle Track**:
The complete ordered sequence of Subtitle Cues rendered into a subtitle format (SRT or WebVTT).
_Avoid_: Subtitle file, captions
