# Media and Test Audit

Audit completed directly by the orchestrator after the delegated explore agent failed before returning output (`400 The requested model is not supported`).

- `src/media.rs` accepts a suffix allowlist and invokes FFprobe with separate argv entries. The only integration fixture is synthetic MP4; other extensions, malformed files, Unicode paths, and audio-only/image media are not tested.
- Thumbnail generation invokes FFmpeg; no test checks thumbnail content. Ingest now runs on one worker with a bounded queue; the valid synthetic MP4 is imported through that worker in integration tests.
- `src/preview.rs` initially used unbounded MPSC channels and did not cancel stale requests. Follow-up coalesces queued requests/frames and filters by generation; active subprocess cancellation and UI error reporting remain unimplemented.
- `src/export.rs` flattens all video-track clips into a concat filter. It ignores timeline offsets/gaps/overlaps, separate audio tracks, and modeled volume/mute/brightness/contrast properties. Audio is included only when every video clip's source inspection says it has audio.
- Export progress/cancel logic exists but cancellation cleanup is untested; stderr is now drained concurrently with only a 16 KiB tail retained.
- Initial tests: two model unit tests and one multimedia integration test. Follow-up adds URL/source-alias rejection, bounded preview/stderr tests, output codec/dimensions/frame-rate/duration assertions, full output decode, and source byte-preservation assertions.
- Baseline format/check/clippy/test/release commands all passed. `cargo-audit` and `cargo-deny` are unavailable.

The baseline test log is `../test-results/baseline.txt`; detailed classifications are in `../FEATURE_MATRIX.md`.
