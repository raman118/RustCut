# RustCut Copilot Instructions

- Read `.github/skills/karpathy-guidelines/SKILL.md` before implementation or review and apply its four principles: think before coding, simplicity first, surgical changes, and goal-driven execution.
- State assumptions and measurable acceptance criteria before implementation; test behavior rather than trusting reasoning.
- Preserve the Rust-first, local-first architecture and existing working code. Prefer FFmpeg/FFprobe subprocesses over native bindings for the MVP.
- Represent time as integer microseconds (`Tick = i64`); preserve imported source media; pass subprocess arguments separately.
- Keep UI state separate from serialized project data, bound background queues/caches, and report media failures visibly.
- Do not add telemetry, accounts, cloud dependencies, or silent model downloads.
- Run the focused tests for each change, then the repository verification commands in `AGENTS.md` when relevant.

Upstream engineering-skill provenance: `multica-ai/andrej-karpathy-skills`, commit `2c606141936f1eeef17fa3043a72095b4765b9c2`; the skill declares MIT license.

## Engineering brain router

Before implementation, read `.brain/INDEX.md` and `.brain/TASKS.json`, load the primary skill named by the ready task, read only supporting `.brain` files required by that skill, and define executable acceptance criteria.

After implementation, run the applicable proof, update `.brain/PROGRESS.md`, `.brain/FEATURE_MATRIX.md` and task status/evidence, then select the next ready task.
