# Prioritized Milestones

1. **Complete project model** — integer timeline, split, delete, save/load, undo/redo.
   - Acceptance: unit tests pass for split timing and project round trip.
2. **Complete media import** — metadata, thumbnails, unsupported/corrupt media handling.
   - Acceptance: synthetic MP4 is detected with dimensions, audio and duration.
3. **Complete preview** — real seek/playback and frame stepping.
   - Acceptance: synthetic media produces raw RGB previews through FFmpeg.
4. **Complete timeline editing** — repositioning, trimming and track separation.
   - Acceptance: clip operations preserve source/timeline timing in tests.
5. **Complete export** — trimmed H.264/AAC MP4 and cancellation.
   - Acceptance: integration test exports and FFprobe verifies video/audio/duration.
6. **Complete release verification** — format, check, clippy, tests, release build.
   - Acceptance: all quality gates pass or documented environment limitations remain.
