---
name: timeline-engineering
description: Implement and verify integer-microsecond timeline operations.
license: MIT
---
# Timeline Engineering

## Purpose
Preserve deterministic clip, track and undo/redo behavior.

## When to use
For movement, trimming, splitting, ripple delete, snapping and track operations.

## Playbook
1. Define source-range and timeline-range invariants.
2. Add or update model tests first.
3. Implement the model operation.
4. Wire a real UI action.
5. Run focused model tests and workspace tests.

## Rules
- Use `Tick = i64` microseconds.
- Reject negative positions and invalid source/duration ranges.
- Preserve source media ranges.

## Proof
- Split, trim, move and undo tests pass.
- Source and timeline end values remain within documented bounds.
