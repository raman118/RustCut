---
name: media-engineering
description: Import local media safely with FFprobe and FFmpeg.
license: MIT
---
# Media Engineering

## Purpose
Provide bounded local media ingestion and visible failure reporting.

## Playbook
1. Validate local file paths and allowed formats.
2. Inspect metadata with FFprobe arguments as separate argv entries.
3. Generate thumbnails asynchronously and bounded.
4. Surface per-file errors to the UI.

## Rules
- Never accept network URLs.
- Never modify or delete source media.
- Never block the UI with subprocess work.

## Proof
- Synthetic MP4 import returns dimensions, duration and audio facts.
- Invalid and remote media fail visibly.
