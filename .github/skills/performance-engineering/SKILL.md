---
name: performance-engineering
description: Establish reproducible RustCut performance baselines and bottleneck fixes.
license: MIT
---
# Performance Engineering

## Playbook
1. Measure startup, memory, seek or export baseline.
2. Identify one bottleneck.
3. Apply a focused bounded change.
4. Re-measure and run correctness proof.

## Rules
- No fabricated benchmarks.
- Prefer bounded caches and asynchronous work.
