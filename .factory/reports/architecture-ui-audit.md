# Architecture and UI Audit

Audit completed directly by the orchestrator after the delegated explore agent failed before returning output (`400 The requested model is not supported`).

- The current architecture is a small, viable MVP split into `model`, `media`, `preview`, `export`, and egui `main` modules; baseline workspace checks passed.
- UI startup was smoke-tested only. The actual controls for menus, panels, preview, timeline, selection, and property editing were inspected in `src/main.rs`; no interaction automation exists.
- Initial audit found import work synchronous from the UI path. Follow-up moves media inspection/thumbnail generation to a single background worker with a bounded pending queue and nonblocking result polling. Thumbnail bytes are still reread, decoded, and uploaded during repeated UI updates.
- Preview playback time advances independently of decoded-frame completion and has no audio clock. The initial preview implementation lacked generations; follow-up bounds pending work and rejects stale frames, but does not cancel an active FFmpeg process.
- Timeline interaction supports click selection, scrub, split, and delete; move/trim/ripple operations and track management are absent.
- Brightness/contrast/volume/mute controls modify clip fields, but export does not consume those values.
- Project save/load is version-checked but save writes directly to the destination; recovery, recents, and relinking are absent.

See `../FEATURE_MATRIX.md` for feature classifications and evidence scope.
