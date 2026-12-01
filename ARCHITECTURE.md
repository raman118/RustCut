# Architecture

## Model

`Project` is a versioned Serde JSON document. Time is represented as signed integer microseconds in `Tick` (`1_000_000` = one second). Tracks contain clips; each clip stores timeline position and source in/out timing. History keeps bounded project snapshots for undo/redo.

## Media

FFprobe JSON reports duration, streams, dimensions and frame rate. FFmpeg creates cached thumbnails. Import is local and never modifies source files.

## Preview

A bounded single-worker thread receives seek requests and runs FFmpeg for a fixed 640x360 raw RGB frame. The UI uploads completed frames as egui textures. Playback is driven by UI elapsed time and seeks the preview worker as needed.

## Export

FFmpeg builds a filter graph from timeline video clips and trims by microsecond source timing. When every source has audio, matching audio segments are concatenated. Export uses libx264/AAC and runs in a background thread. Cancellation terminates the FFmpeg subprocess.

## Boundaries

The MVP deliberately uses FFmpeg subprocesses rather than native codec bindings. Supported effects are volume, mute, brightness and contrast. Crop, resize, rotate and subtitle burn-in are not claimed as implemented controls.
