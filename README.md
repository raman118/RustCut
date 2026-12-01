# RustCut

RustCut is a local-first desktop video editor written in Rust. It uses egui for the native interface and FFmpeg/FFprobe subprocesses for media inspection, frame preview, audio/video export, and thumbnails.

## Features

- Background media inspection for MP4, MKV, MOV, WebM, common audio, PNG and JPEG (codec support depends on installed FFmpeg/FFprobe)
- FFprobe metadata, duration, resolution, frame rate, audio detection and thumbnail generation
- Bounded media-import queue with visible per-file failures
- Separate video and audio tracks
- Timeline playhead, seek, frame stepping, zoom, snapping, clip selection, move, edge trim and same-track ripple delete
- FFplay audio playback for active clips with timeline seeking, pause/resume, volume and mute
- Clip splitting, duplication, deletion and same-track ripple delete with snapshot undo/redo
- Raw-RGB preview decoding with latest-request coalescing and stale-frame rejection
- MP4 H.264/AAC export with resolution, frame rate, CRF controls, black gaps and mixed audio tracks
- WAV audio-only export with timeline offsets, mixing, volume and mute
- Export cancellation, progress reporting, bounded FFmpeg diagnostics, source-path protection, and atomic output finalization
- Versioned JSON project save/load with atomic saves
- Save and Save As actions with Ctrl+S and Ctrl+Shift+S shortcuts
- Dark native desktop layout with media, preview, properties and timeline panes

Media inputs must be local files; network URLs are rejected. MP4 export supports one video track with gaps and multiple mixed audio tracks; overlapping video, additional video tracks and subtitle tracks are rejected. Audio-only export produces 48 kHz, 16-bit PCM WAV. FFplay process-based playback follows the UI timeline clock and restarts on seeks/clip changes; physical-device A/V synchronization is not verified. Clip brightness, contrast, and 90-degree rotation increments apply in preview and export; crop, text, transitions and subtitles remain unsupported. Timeline drag gestures have not been manually verified. The current preview still starts FFmpeg per requested frame.

## Requirements

- Rust stable
- FFmpeg, FFprobe and FFplay on `PATH`
- A desktop with X11 or Wayland

FFmpeg is an external runtime dependency. RustCut does not bundle or download codecs.

## Build and run

```bash
cargo run --release
```

## Use

1. Import media through **File > Open media** or by dragging files into the window.
2. Click a timeline clip to select it.
3. Drag a clip body to move it or drag either edge to trim; use **Split** or **Delete** for other edits.
4. Use Space to play/pause and Left/Right to step approximately one frame.
5. Save a project with `.rustcut`.
6. Open **Export**, choose MP4 video or WAV audio, set video quality if applicable, then export.

## Synthetic fixture

```bash
./scripts/generate_samples.sh
./scripts/run_integration.sh
```
