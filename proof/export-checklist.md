# Export Proof

- `EXPORT_CANCEL_001`: cancelling a running 5-second synthetic export returns `export cancelled`, does not finalize output and removes temporary output.
- `EXPORT_STREAM_001`: MP4 and WAV exports pass FFprobe stream, codec, dimension, frame-rate and duration assertions.
