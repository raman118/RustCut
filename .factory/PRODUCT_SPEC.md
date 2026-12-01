# Product Spec

RustCut is a native Rust desktop video editor that edits local media non-destructively. Its MVP uses egui, versioned Serde project data, and FFmpeg/FFprobe subprocesses. Imported source files are never modified.

## Current product scope

The repository currently implements a native window, project/timeline model, FFprobe media inspection, FFmpeg thumbnail/preview decoding, basic timeline operations, and H.264/AAC MP4 export. These are claims to validate, not proof of usable end-to-end behavior; see `FEATURE_MATRIX.md`.

## Release objective

Prioritize a coherent workflow over feature count: import media, edit clips deterministically, preview the selected timeline position, save/reopen the project, and export a validated video with clear errors. Audio playback, true multitrack compositing, robust cancellation, effects, and missing-media recovery remain distinct milestones and must not be presented as complete until verified.
