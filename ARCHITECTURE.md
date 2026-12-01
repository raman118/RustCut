# Architecture

## Model

`Project` is a versioned Serde JSON document. Time is represented as signed integer microseconds in `Tick` (`1_000_000` = one second). Tracks contain clips; each clip stores timeline position and source in/out timing. History keeps bounded project snapshots for undo/redo. Project saves write and sync a unique same-directory temporary file before renaming it into place.

## Media

FFprobe JSON reports duration, streams, dimensions and frame rate. FFmpeg creates cached thumbnails. A single worker handles inspection and thumbnails behind bounded request/result channels and a 256-path pending queue. Media paths must be local files; FFmpeg/FFprobe inputs are restricted to the `file` protocol.

## Preview

A single worker receives latest-only seek requests and runs FFmpeg for a fixed 640x360 raw RGB frame. Request and frame slots are bounded; generation identifiers reject stale decoded frames. The UI uploads completed frames as egui textures. Playback is driven by UI elapsed time and seeks the preview worker as needed; active decode processes are not interrupted by newer seeks.

## Audio playback

The UI playhead is the playback clock. Up to 16 FFplay subprocesses are started for active audio clips, paused by stopping them, and restarted at the mapped source timestamp on resume, clip changes, or seeks exceeding 200 ms. Each process receives local-file-only input arguments, uses clip volume, drains bounded stderr, and is stopped when its clip is no longer active or the application exits. Multiple audio tracks are mixed by the desktop audio system; sample-accurate synchronization and physical-device behavior have not been verified.

## Export

FFmpeg builds a filter graph from the primary video track, orders clips by timeline position, inserts black for gaps, and rejects overlaps or additional video tracks. Audio clips from all audio tracks are trimmed, offset to timeline positions, volume-adjusted/muted, and mixed. Export uses libx264/AAC in a background thread, writes to a unique same-directory temporary file, and only renames it over the destination after successful encoding. Local input paths are validated; destinations resolving to source files are rejected. FFmpeg stderr is drained concurrently and bounded to the last 16 KiB for failure diagnostics. Cancellation terminates the FFmpeg subprocess and removes the temporary output.

## Boundaries

The MVP deliberately uses FFmpeg subprocesses rather than native codec bindings. Audio volume/mute and the shared brightness/contrast filter are applied during MP4 export; brightness/contrast are also applied in preview. Audio playback uses FFplay subprocesses. Audio-only export mixes timeline audio to 48 kHz, 16-bit PCM WAV. Multiple video-track compositing, overlapping video transitions, crop, rotate, and subtitle burn-in are not implemented.
