# Limitations

- Hardware encoder selection is not yet implemented; export currently uses libx264/AAC.
- Preview uses software CPU frame decoding and has no GPU decode acceleration. It coalesces pending requests, cancels and reaps stale FFmpeg decoders, and surfaces decode errors in the UI.
- Media inspection/thumbnail work is asynchronous with a bounded 256-path pending queue; queue overflow reports skipped paths, but there is no detailed per-item progress indicator.
- Audio playback uses at most 16 FFplay subprocesses and the UI playhead clock; it restarts on pause/resume, seeks, and clip changes. Multiple streams are mixed by the OS, so sample-accurate A/V synchronization and physical-device behavior remain unverified; seek/clip restarts may be audible.
- Clip-body move and edge-trim handlers and model invariants are implemented, but interactive GUI gestures have not been manually or automatically verified.
- MP4 export supports one video track, renders timeline gaps as black, and mixes audio clips from multiple tracks with volume/mute. Overlapping video, additional video tracks, and subtitle tracks are rejected. Audio-only output is 48 kHz, 16-bit PCM WAV.
- Crop, resize, arbitrary-angle rotation, fades, transitions and subtitle burn-in are not implemented. Clip rotation supports 0, 90, 180 and 270 degrees in preview and export.
- Lossless stream-copy trimming is not implemented; exports re-encode.
- Relinking missing media is not implemented.
- Network media URLs are intentionally rejected; only local files are supported.
- Project writes are atomic on the target filesystem, but autosave and crash recovery are not implemented.
- Speech-to-text is not implemented.
- GUI interaction in a headless environment requires display verification.
- Automated GUI interaction was not available; the release executable stayed alive for a 4-second display smoke check.
