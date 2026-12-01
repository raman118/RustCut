# Repository Audit

Date: 2026-12-01. Starting commit: `ecab679` (`Build RustCut video editor MVP`); worktree was clean before this task. The repository is a single Rust 2021 package, not a Cargo workspace with multiple members. It builds an egui native app and delegates media work to FFmpeg/FFprobe subprocesses.

## Architecture and module boundaries

- `src/model.rs`: version-1 Serde project, tracks/clips, microsecond `Tick`, split/delete/snap, and bounded snapshot undo/redo.
- `src/media.rs`: extension filtering, local-only FFprobe metadata inspection, FFmpeg thumbnail generation, and a single bounded background import worker.
- `src/audio.rs`: FFplay subprocesses play active timeline audio clips with source-time seeking, bounded stderr, and a 16-process limit.
- `src/file_identity.rs`: existing-file identity checks used to protect imported media from export or project-save destinations.
- `src/preview.rs`: one worker thread decodes fixed-size RGB frames by starting FFmpeg for each latest request; request/frame state is bounded and generation-tagged.
- `src/export.rs`: builds an FFmpeg filter graph for one video track and mixed audio clips, renders black gaps, and atomically finalizes software H.264/AAC exports.
- `src/main.rs`: egui UI, file dialogs, import, editing actions, playback clock, texture upload, and background export.
- `tests/multimedia.rs`: three synthetic-media integration tests. Unit tests cover model editing, project persistence, process bounds, and queue invariants.

The code uses integer microsecond ticks, but some FFmpeg timestamps convert to floating point at the subprocess boundary. Source arguments are passed separately rather than through a shell.

## Findings by audit area

### A. Architecture and implementation

The existing small-module architecture is viable for an MVP and passed baseline build gates; a rewrite is not justified. Editing/UI state is mostly separate from the serialized `Project`. Project saving now uses a same-directory temporary file and atomic rename, with failure cleanup covered by a unit test.

### B. Functionality versus claims

`README.md` lists supported formats and timeline/export behavior more broadly than tests establish. The verified end-to-end path covers a generated MP4, metadata checks, saving/loading a project with a trimmed clip, and a one-clip MP4 export. The initial test only asserted stream presence; follow-up assertions now verify H.264/AAC, 320x240, 30/1 fps, approximately one-second duration, and full FFmpeg decode. Most UI behavior is not automated.

Observed gaps:

- At initial audit, import/thumbnail generation ran synchronously inside the egui update path. Follow-up moves inspection/thumbnail work to one worker with a bounded 256-path pending queue; UI polling is nonblocking and reports per-file failures.
- At initial audit, preview used unbounded standard MPSC channels and could publish stale frames. Follow-up replaced them with a single latest-request/latest-frame slot, generation filtering, and idle-worker shutdown notification. FFmpeg is still started per decoded request and decode failures are not surfaced in the UI.
- Playback advances from a UI time counter and starts FFplay for active audio clips; physical audio-device behavior and sample-accurate synchronization remain unverified.
- Timeline UI supports scrubbing, selection, split, delete, clip-body movement, and edge trimming. Drag gestures compile and model operations are tested, but GUI gestures remain unautomated; ripple delete, duplicate, multi-select, track creation, lock, mute, and visibility controls are absent.
- Audio-track volume/mute affect playback and export. Video clip audio properties and brightness/contrast are not consistently applied across preview/export. Export follows one video track, renders gaps, mixes audio, and rejects overlaps/additional video tracks.
- Autosave/recovery, recents, relinking, subtitles, text overlays, transitions, and hardware encoder selection are absent.

Detailed evidence and classifications are in `FEATURE_MATRIX.md`.

### C. Build and dependencies

All requested baseline commands passed (see `BASELINE.md` and `test-results/baseline.txt`); post-change gates are in `test-results/final.txt`. There are no observed build blockers. `.github/workflows/ci.yml` runs format, check, clippy, tests, and release build on pushes/PRs. The lockfile resolves dependencies; `cargo tree --duplicates` reports transitive version duplication in the GUI stack. `cargo-audit` and `cargo-deny` are not installed, so dependency vulnerability and license scans are blocked/unperformed.

### D. Security, correctness, and performance

The initial independent security reviewer identified two P2 issues in `reviews/security-review.md`: project-supplied media paths could reach FFmpeg without local/protocol restrictions, and export piped stderr without draining it. Both have been fixed: media must be local and FFmpeg is restricted to the `file` protocol; export drains stderr on a worker and retains a bounded diagnostic tail. Export and project save reject destinations resolving to source media (including Unix symlink/hard-link aliases).

Direct source inspection also found that project save could overwrite imported source media, and that the UI permits choosing arbitrary export destinations. Project save and export now reject source aliases before writing/starting FFmpeg. The final independent security-review agent failed due to model-endpoint DNS failure; the orchestrator inspected the changed paths directly, but this was not an independent final review.

Performance risks still observable in code include synchronous ingest/thumbnail work, per-request process startup, repeated thumbnail disk decode/texture creation each repaint, and full-size RGB-to-RGBA copies on preview updates. Preview request/frame storage is now bounded to one latest item. No RustCut-specific startup, memory, seek, or preview-FPS measurements were collected in this audit.

Host evidence: 16 logical CPUs, 23 GiB RAM, Intel integrated graphics and NVIDIA GeForce RTX 5050 Laptop GPU. Installed FFmpeg lists NVENC; a bounded synthetic H.264 NVENC encode passed FFprobe and decode. RustCut itself still exports through software `libx264`. The GUI binary remained open through a 4-second display smoke check.

### E. UI completeness and usability

The window contains File/Edit menus, media and properties side panels, a central preview, and a bottom timeline. Basic dark styling and empty preview text exist. The smoke check verifies startup only, not interaction. Audio-track volume/mute are applied; other clip effects remain unsupported. Audio uses FFplay with approximate UI-clock synchronization; move/trim gestures are wired but not GUI-tested. There are no track-management controls, hardware export choices, recent-project UI, or preview decode error reporting.

### F. Tests and fixtures

Baseline suite: 2 library unit tests and 1 FFmpeg integration test. The latest suite has 22 unit tests and 3 multimedia integration tests. They cover bounded async import/audio processes/preview queues, timeline move/trim semantics, export gaps and audio mixing, source alias protection, failed-export destination preservation, atomic-save cleanup, bounded stderr, and FFprobe/decode facts. Existing `fixtures/` includes generated sample media and a sample project; `scripts/generate_samples.sh` overwrites named fixture files. GUI interaction, preview decoding in the GUI, cancellation, physical audio-device sync, corrupt media, missing media, and Unicode paths remain untested.

## Delegated audits

Three actual audit subagents were dispatched: one security/reliability reviewer completed and its evidence is recorded in `reviews/security-review.md`; the architecture/UI and media/QA explore agents failed before returning any work because the runtime rejected their requested model (`400 The requested model is not supported`). Those bounded scopes were completed directly by the orchestrator instead; no duplicate agents were launched.

## Highest-priority next work

1. Manually or automatically verify timeline drag gestures and playback on a real audio device.
2. Cancel active preview subprocesses on newer seeks or worker shutdown and surface decode errors.
3. Implement project recovery and missing-media relinking; add remaining effects/subtitles only after core reliability gaps.
4. Add tests for export cancellation/process cleanup, corrupt media, and broader GUI workflows.
