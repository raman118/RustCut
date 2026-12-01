# Architecture

## Model

`Project` is a versioned Serde JSON document. Time is represented as signed integer microseconds in `Tick` (`1_000_000` = one second). Tracks contain clips; each clip stores timeline position and source in/out timing. History keeps bounded project snapshots for undo/redo. Project saves write and sync a unique same-directory temporary file before renaming it into place.

## Media

FFprobe JSON reports duration, streams, dimensions and frame rate. FFmpeg creates cached thumbnails. A single worker handles inspection and thumbnails behind bounded request/result channels and a 256-path pending queue. Media paths must be local files; FFmpeg/FFprobe inputs are restricted to the `file` protocol.

## Preview

A single worker receives latest-only seek requests and runs FFmpeg for a fixed 640x360 raw RGB frame. Request and frame slots are bounded; generation identifiers reject stale decoded frames. The UI uploads completed frames as egui textures. Playback is driven by UI elapsed time and seeks the preview worker as needed; active decode processes are not interrupted by newer seeks.

## Export

FFmpeg builds a filter graph from timeline video clips and trims by microsecond source timing. When every source has audio, matching audio segments are concatenated. Export uses libx264/AAC and runs in a background thread. Local input paths are validated; destinations resolving to source files are rejected. FFmpeg stderr is drained concurrently and bounded to the last 16 KiB for failure diagnostics. Cancellation terminates the FFmpeg subprocess.

## Boundaries

The MVP deliberately uses FFmpeg subprocesses rather than native codec bindings. Volume, mute, brightness and contrast are stored in the model/UI but are not yet applied during export. Crop, resize, rotate and subtitle burn-in are not implemented.
