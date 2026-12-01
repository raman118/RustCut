# RustCut

RustCut is a local-first desktop video editor written in Rust. It uses egui for the native interface and FFmpeg/FFprobe subprocesses for media inspection, frame preview, audio/video export, and thumbnails.

## Features

- Import MP4, MKV, MOV, WebM, common audio, PNG and JPEG
- FFprobe metadata, duration, resolution, frame rate, audio detection and thumbnail generation
- Separate video and audio tracks
- Timeline playhead, seek, frame stepping, zoom, snapping and clip selection
- Clip splitting, deletion, trimming, repositioning, undo and redo
- Raw-RGB background frame preview with bounded request/reply behavior
- MP4 H.264/AAC export with resolution, frame rate and CRF controls
- Export cancellation and progress reporting
- Versioned JSON project save/load
- Dark native desktop layout with media, preview, properties and timeline panes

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
