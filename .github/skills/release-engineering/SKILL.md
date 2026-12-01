---
name: release-engineering
description: Verify RustCut builds and prepare supported Linux release artifacts.
license: MIT
---
# Release Engineering

## Playbook
1. Run format, check, clippy, tests and release build.
2. Verify the executable launch command.
3. Package and document supported host instructions.
4. Record known limitations honestly.

## Proof
- Every repository quality gate must exit successfully or be explicitly blocked.
