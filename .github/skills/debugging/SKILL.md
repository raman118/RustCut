---
name: debugging
description: Reproduce failures, isolate invariants and apply surgical fixes.
license: MIT
---
# Debugging

## Playbook
1. Reproduce and capture the exact failure.
2. Identify the broken invariant.
3. Form one specific root-cause hypothesis.
4. Make the smallest fix and add a regression test.
5. Run focused and adjacent tests.

## Rules
- No random speculative changes.
- Fix reusable process failures in the relevant playbook.
