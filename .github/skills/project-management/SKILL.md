---
name: project-management
description: Preserve and recover versioned RustCut projects safely.
license: MIT
---
# Project Management

## Purpose
Maintain atomic, non-destructive project persistence.

## Playbook
1. Serialize versioned project data.
2. Refuse source-media aliases.
3. Write and sync a same-directory temporary file.
4. Atomically finalize only after success.
5. Test recovery and missing-media behavior.
6. Write periodic recovery snapshots atomically outside the project destination.
7. Offer recovery explicitly at startup and discard invalid or stale recovery visibly.

## Rules
- Projects remain JSON-serializable and versioned.
- UI state does not enter serialized project data.
- Failed writes preserve the existing destination.
- Recovery files use the atomic project-save mechanism and are cleared after successful normal save.

## Proof
- Project round trips and source-alias tests pass.
- Recovery save/load/clear round trip passes.
