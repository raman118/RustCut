---
name: audio-engineering
description: Mix and play RustCut timeline audio with FFmpeg and FFplay.
license: MIT
---
# Audio Engineering

## Purpose
Maintain timeline audio offsets, mute, volume and bounded process counts.

## Playbook
1. Map timeline offsets to source timestamps.
2. Apply volume/mute to playback and export.
3. Keep child processes bounded and cleaned up.
4. Add synthetic PCM and WAV verification.

## Rules
- Report missing devices and streams visibly.
- Never leave child processes after pause or shutdown.
- Use integer timeline offsets for mapping.

## Proof
- Synthetic audio has expected timing and codec properties.
- Process tests start and stop through the available device.
