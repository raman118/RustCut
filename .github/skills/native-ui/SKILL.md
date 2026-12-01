---
name: native-ui
description: Maintain the RustCut egui workspace, responsive layout and centralized design system.
license: MIT
---
# Native UI

## Purpose
Build a compact professional egui workspace without fake controls.

## When to use
For top bars, panels, dialogs, timeline layout and theme changes.

## Playbook
1. Read `.brain/DESIGN_SYSTEM.md` and relevant UI source.
2. State the target layout dimensions and interactions.
3. Implement the smallest real UI change.
4. Build and smoke-launch at 1280x720 and 1366x768.

## Rules
- The timeline spans the full workspace width.
- Every enabled control performs a real action.
- Unsupported behavior must be omitted or disabled.

## Proof
- 1280x720 and 1366x768 layout smoke checks pass or are recorded as unverified.
- Screenshot evidence is stored under `proof/results/screenshots/` when available.
