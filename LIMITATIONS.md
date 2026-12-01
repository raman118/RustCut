# Limitations

- Hardware encoder selection is not yet implemented; export currently uses libx264/AAC.
- Preview uses software CPU frame decoding and has no GPU decode acceleration.
- Audio playback is not yet implemented.
- Timeline clips are visualized, but direct drag-reposition and edge trimming gestures are incomplete.
- Multiple-clip export is filter-concatenated for video and audio, but timeline gaps are not yet represented.
- Crop, resize, rotate, fades, transitions and subtitle burn-in are not implemented.
- Lossless stream-copy trimming is not implemented; exports re-encode.
- Relinking missing media is not implemented.
- Speech-to-text is not implemented.
- GUI interaction in a headless environment requires display verification.
- Automated GUI interaction was not available; the release executable stayed alive for a 3-second display smoke check on `DISPLAY=:0`.
