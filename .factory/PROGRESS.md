# Factory Progress

## 2026-12-01 — Initial setup

- Verified clean starting worktree at `ecab679`.
- Reviewed upstream Karpathy README, CLAUDE.md, and skill; installed the skill into `.github/skills/karpathy-guidelines/` using `copilot skill add --project`.
- Added persistent factory baseline, product criteria, decisions, contracts, integration and release checklist.
- Baseline all passed: format, workspace check, clippy with warnings denied, 3 tests, and release build.
- Added the 12 requested `.github/agents/*.agent.md` profiles with exclusive ownership, tool limits, input/output contracts, test expectations, skill requirements, and reporting fields.
- Dispatched three actual read-only audit agents in parallel (architecture/UI, media/tests, and independent security/reliability). The release GUI binary remained open through a bounded 4-second startup smoke test.
- The initial independent security review completed with two P2 findings; two explore agents failed before returning output because the runtime rejected their model and were not relaunched. Their bounded audits were completed directly and documented.
- Completed the repository audit and evidence-backed feature matrix. A synthetic NVENC encode/decode also passed on this host; RustCut itself still uses software encoding.
- Fixed network media access, source-output and project-save aliasing, undrained FFmpeg stderr, unbounded/stale preview queues, synchronous UI-thread ingest, and non-atomic project saves.
- The final independent security review failed after five retries due to model-endpoint DNS failure; an independent QA result was not returned. The orchestrator directly reviewed changed paths and ran workspace tests, but these do not replace independent reviews.
- Focused source-identity tests cover symlink/hard-link detection and project-save refusal. All latest quality gates passed: format, all-target check, clippy, 15 unit tests, 2 multimedia integration tests, release build, and `scripts/build_release.sh`. The 15-task graph validates as acyclic.
- Remaining core gates include audio playback, interactive move/trim editing, timeline-aware multitrack export, cancellation cleanup tests, and verified installation.
