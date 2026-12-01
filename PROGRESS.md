# Progress

## 2026-12-01

- Initial empty repository baseline.
- Retrieved and applied the Karpathy engineering guidelines to `AGENTS.md`.
- Assumption: FFmpeg subprocess integration is the simplest reliable MVP path.
- Added Rust workspace, native egui application skeleton, project model, FFprobe import, preview decoder, export engine and synthetic integration fixture.
- Implemented project JSON save/load, timeline split/delete, track separation, undo/redo, and H264/AAC export.

Acceptance complete:
- `cargo fmt --all -- --check` passes.
- `cargo check --workspace` passes.
- `cargo clippy --workspace --all-targets -- -D warnings` passes.
- `cargo test --workspace` passes: 2 unit tests and 1 FFmpeg integration test.
- `cargo build --release` produces `target/release/rustcut`.
- Synthetic 1280x720 MP4 is generated and FFprobe verifies 10-second H.264 video plus AAC audio.
- A 10-second software export completed in 0.892 seconds on 16 logical CPUs.
- Release executable remained alive during a 3-second display smoke check on `DISPLAY=:0`.
