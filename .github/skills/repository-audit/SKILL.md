---
name: repository-audit
description: Audit existing RustCut implementation and classify features from source and executable evidence.
license: MIT
---
# Repository Audit

## Purpose
Establish the actual implementation baseline without rewriting working code.

## When to use
At session start, after major milestones, and before changing priorities.

## Playbook
1. Inspect git state, source layout, existing `.factory` reports and `.brain` state.
2. Build and run existing tests.
3. Classify features with source and executable evidence.
4. Record blockers and the highest-priority ready task.

## Rules
- Never assume UI labels prove behavior.
- Never treat compilation as correctness.
- Preserve existing code and user modifications.

## Proof
- Feature classifications cite commands or source locations.
- Baseline build and test commands have recorded exit statuses.
