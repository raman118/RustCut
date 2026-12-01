# RustCut Engineering Guidelines

## Engineering principles
- State assumptions and unresolved tradeoffs before implementation.
- Prefer FFmpeg subprocesses over native bindings for the MVP.
- Keep abstractions minimal; add a helper only when used in multiple places.
- Make surgical changes and preserve unrelated code.
- Turn milestones into measurable acceptance criteria before coding.
- Repeat format, compile, test, and focused multimedia verification until stable.

## Project conventions
- Use integer timestamps in microseconds (`Tick = i64`).
- Preserve source media; never modify or delete imported files.
- Pass FFmpeg and FFprobe arguments as separate subprocess arguments.
- Keep UI state separate from the serializable project model.
- Use bounded frame queues and report decode/export failures through the UI.
- No telemetry, accounts, cloud services, or silent model downloads.

## Verification
- Run `cargo fmt --all -- --check`, `cargo check --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, and `cargo build --release`.
- Use synthetic media for integration tests and report FFprobe facts.

## Karpathy Guidelines
- Read `.github/skills/karpathy-guidelines/SKILL.md` before implementation or review.
- Surface assumptions and tradeoffs, define measurable acceptance criteria, and verify behavior with tests.
- Prefer the smallest implementation that solves the task; avoid speculative abstractions.
- Make surgical changes and preserve existing code, comments, and user modifications.

## Persistent engineering factory
- Read `.brain/INDEX.md` before a task, then load only the relevant skill.
- Read `.brain/TASKS.json` and `.brain/NEXT_SESSION.md` to select the next ready task.
- Implement with executable acceptance criteria, run the applicable proof, and update task evidence.
- Preserve `.factory` evidence and keep `.brain` as the concise current state.
