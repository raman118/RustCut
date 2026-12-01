---
name: subtitles
description: Import, edit, persist and export subtitle timing.
license: MIT
---
# Subtitles

## Purpose
Keep subtitle text and timing correct through timeline edits.

## Playbook
1. Extend the project model with explicit subtitle clips.
2. Parse SRT through validated text handling.
3. Preserve integer timeline and source timing.
4. Verify subtitle burn-in and exported text timing.
5. Escaping text for FFmpeg drawtext is mandatory.
6. Add a focused synthetic export test that verifies bright caption pixels in the active time range.

## Rules
- No speculative automatic model downloads.
- Subtitles remain bounded and persistent project data.

## Proof
- SRT round trip and synthetic burn-in timing pass.
- Synthetic export burns editable text and FFprobe/decode verification passes.
