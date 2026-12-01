# RustCut

RustCut is a local-first desktop video editor written in Rust. It uses egui for the native interface and FFmpeg/FFprobe subprocesses for media inspection, frame preview, audio/video export, and thumbnails.

## Features

- Background media inspection for MP4, MKV, MOV, WebM, common audio, PNG and JPEG (codec support depends on installed FFmpeg/FFprobe)
- FFprobe metadata, duration, resolution, frame rate, audio detection and thumbnail generation
- Bounded media-import queue with visible per-file failures
- Separate video and audio tracks
- Timeline playhead, seek, frame stepping, zoom, snapping and clip selection
- Clip splitting and deletion with basic snapshot undo/redo
- Raw-RGB preview decoding with latest-request coalescing and stale-frame rejection
- MP4 H.264/AAC export with resolution, frame rate and CRF controls
- Export cancellation, progress reporting, bounded FFmpeg diagnostics, and source-path overwrite protection
- Versioned JSON project save/load with atomic saves
- Dark native desktop layout with media, preview, properties and timeline panes

Media inputs must be local files; network URLs are rejected. Clip move/trim gestures, audio playback, and full timeline-aware multitrack export are not implemented. The current preview still starts FFmpeg per requested frame.

## Requirements

- Rust stable
- FFmpeg and FFprobe on `PATH`
- A desktop with X11 or Wayland

FFmpeg is an external runtime dependency. RustCut does not bundle or download codecs.

## Build and run

```bash
cargo run --release
```

## Use

1. Import media through **File > Open media** or by dragging files into the window.
2. Click a timeline clip to select it.
3. Move the playhead and use **Split** or **Delete**.
4. Use Space to play/pause and Left/Right to step approximately one frame.
5. Save a project with `.rustcut`.
6. Open **Export MP4**, choose resolution, frame rate and CRF, then export.

## Synthetic fixture

```bash
./scripts/generate_samples.sh
./scripts/run_integration.sh
```
