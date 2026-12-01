---
name: security-review
description: Review RustCut filesystem, subprocess and media boundaries.
license: MIT
---
# Security Review

## Playbook
1. Inspect unsafe Rust and subprocess argv construction.
2. Validate local media and output source identity.
3. Bound processes, queues and diagnostic tails.
4. Report concrete severity and evidence.

## Rules
- Never construct shell command strings.
- Never modify source media.
- Never upload user data.
