# Engineering Decisions

## 2026-12-01

- Preserve the existing MVP architecture and avoid a rewrite; initial Cargo gates pass and the implementation is small enough to improve incrementally.
- Use FFmpeg/FFprobe subprocesses for MVP multimedia work, with subprocess arguments passed separately.
- Install the reviewed `karpathy-guidelines` skill into `.github/skills/` using Copilot CLI's supported project-skill mechanism. Upstream: `multica-ai/andrej-karpathy-skills` commit `2c606141936f1eeef17fa3043a72095b4765b9c2`; skill metadata declares MIT. The upstream tree has no root `LICENSE` file.
- Copilot CLI supports project custom agents in `.github/agents/` as `.agent.md` or `.md` files, with tool restrictions and `include-custom-instructions: true` (verified against the official CLI guide). Twelve requested profiles were added with explicit module ownership and contracts.
- Use three actual, independent delegated audit agents at once. Each is instructed to read and apply the installed skill; production code changes wait until audit evidence identifies the highest-priority fix.
- The architecture/UI and media/QA explore agents failed before returning output because the runtime rejected their model; do not relaunch the same failed objective. The orchestrator completed those audits directly and records this limitation in `REPOSITORY_AUDIT.md`.
- Fix source-path safety in subprocess inputs/outputs and stderr backpressure before broader editor features. Assumptions: only local media is supported; output may overwrite an existing export but must never resolve to imported source, including through symlinks. Keep error reporting intact while ensuring stderr cannot block.
- Keep media ingestion single-worker and bounded: one active request, one result slot, and at most 256 queued paths; queue overflow is surfaced rather than blocking the UI or silently growing memory.
- Save projects by serializing before touching the destination, writing/syncing a unique same-directory temporary file, and renaming only after complete write. This preserves the prior destination if writing or rename fails.
