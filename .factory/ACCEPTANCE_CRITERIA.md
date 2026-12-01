# Acceptance Criteria

## First usable release

- **Repository integrity:** preserve existing work; document architecture, known limits, and dependencies.
- **Editing workflow:** synthetic media can be imported, deterministically edited, previewed, saved, reopened, and exported.
- **Output correctness:** FFprobe verifies expected streams, dimensions, frame rate, and duration; source inputs remain unchanged.
- **Reliability:** relevant tests cover invalid media, project persistence, timeline boundaries, process failures/cancellation, and missing media.
- **Resource behavior:** background work does not block the UI; queues/caches are bounded; subprocesses are cleaned up.
- **Release:** format, workspace check, clippy, tests, release build, and documented installation instructions pass or have explicit blockers.

Optional product capabilities do not block the MVP unless their visible controls claim they are supported.
