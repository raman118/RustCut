# Architecture Snapshot

The current architecture and stated boundaries are documented in the repository-root `ARCHITECTURE.md`. Initial source inspection confirms the module boundaries `model`, `media`, `preview`, `export`, and an egui application in `main.rs`. This document will be updated after the implementation audit with verified dataflow and ownership details.

Time values use `Tick = i64` in microseconds. The current model stores tracks and clips as Serde data, while UI interaction state is held in the application struct. FFmpeg subprocesses handle media inspection, preview frames, and export.
