# Lessons Learned

- Baseline completion is evidence, not release readiness: GUI gestures, audio hardware and visual layout need separate verification.
- Cancellation claims require a child-process cleanup and temporary-output proof, not only an atomic flag.
- Preserve existing `.factory` evidence while adapting to `.brain`.
