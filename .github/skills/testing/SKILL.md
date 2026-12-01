---
name: testing
description: Execute focused unit, integration and synthetic multimedia proof.
license: MIT
---
# Testing

## Playbook
1. Add the smallest regression test that covers the acceptance criterion.
2. Run the focused test.
3. Run adjacent integration tests.
4. Run repository quality gates.
5. Preserve actual command evidence.

## Proof
- `cargo test --workspace`
- `scripts/run_integration.sh`
