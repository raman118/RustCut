# Integration Plan

1. Complete independent read-only audits and update `REPOSITORY_AUDIT.md` and `FEATURE_MATRIX.md`.
2. Select the highest-priority independently evidenced defects; declare file ownership and test criteria before implementation.
3. Keep changes isolated by module where practical; do not parallelize edits to shared Rust files or Cargo manifests.
4. Run focused tests per change, then all workspace gates; validate multimedia outputs with FFprobe and content checks.
5. Record review findings, unresolved limitations, test results, and remaining ready tasks before release claims.

The orchestrator owns shared types, dependencies, integration, and final verification.
