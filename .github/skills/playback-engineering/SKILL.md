---
name: playback-engineering
description: Implement bounded FFmpeg preview decoding and stale-frame cancellation.
license: MIT
---
# Playback Engineering

## Purpose
Keep seeking responsive and stale preview frames from becoming visible.

## Playbook
1. Use one latest-request and one latest-frame slot.
2. Tag requests with generation identifiers.
3. Cancel and reap stale FFmpeg decoders.
4. Surface invalid-media and subprocess failures.

## Rules
- Playback must represent timeline clips and source offsets.
- Frame caches remain bounded.
- Stale generations are discarded.

## Proof
- Synthetic frame decode passes.
- Rapid-seek tests discard stale frames and cancel active decoders.
