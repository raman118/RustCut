---
name: export-engineering
description: Build real FFmpeg exports, report progress and clean up cancellation safely.
license: MIT
---
# Export Engineering

## Purpose
Produce valid timeline exports without overwriting source media.

## Playbook
1. Validate project tracks and output paths.
2. Build FFmpeg graph with separate argv entries.
3. Encode to same-directory temporary output.
4. Poll progress and cancellation.
5. Kill and reap FFmpeg on cancellation.
6. Validate success with FFprobe and decoding.
7. Detect NVENC support with a real 320x240 encode smoke test.
8. Retain software H.264 as the default and fallback.

## Rules
- Never overwrite source media or existing output on failed work.
- Cancelled output is never finalized.
- Use software fallback unless hardware support is measured.

## Proof
- Synthetic cancellation stops FFmpeg, cleans temporary files and preserves source bytes.
- FFprobe verifies codec, stream, dimensions, frame rate and duration.
- Verified NVENC smoke and export tests pass or hardware support remains explicitly unavailable.
