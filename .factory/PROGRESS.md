# Factory Progress

## 2026-12-01 — Initial setup

- Verified clean starting worktree at `ecab679`.
- Reviewed upstream Karpathy README, CLAUDE.md, and skill; installed the skill into `.github/skills/karpathy-guidelines/` using `copilot skill add --project`.
- Added persistent factory baseline, product criteria, decisions, contracts, integration and release checklist.
- Baseline all passed: format, workspace check, clippy with warnings denied, 3 tests, and release build.
- Added the 12 requested `.github/agents/*.agent.md` profiles with exclusive ownership, tool limits, input/output contracts, test expectations, skill requirements, and reporting fields.
- Dispatched three actual read-only audit agents in parallel (architecture/UI, media/tests, and independent security/reliability). The release GUI binary remained open through a bounded 4-second startup smoke test.
- The initial independent security review completed with two P2 findings; two explore agents failed before returning output because the runtime rejected their model and were not relaunched. Their bounded audits were completed directly and documented.
- Completed the repository audit and evidence-backed feature matrix. A synthetic NVENC encode/decode also passed on this host; RustCut itself still uses software encoding.
- Fixed network media access, source-output and project-save aliasing, undrained FFmpeg stderr, unbounded/stale preview queues, synchronous UI-thread ingest, and non-atomic project saves.
- The final independent security review failed after five retries due to model-endpoint DNS failure; an independent QA result was not returned. The orchestrator directly reviewed changed paths and ran workspace tests, but these do not replace independent reviews.
- Focused source-identity tests cover symlink/hard-link detection and project-save refusal. All latest quality gates passed: format, all-target check, clippy, 15 unit tests, 2 multimedia integration tests, release build, and `scripts/build_release.sh`. The 15-task graph validates as acyclic.
- Remaining core gaps include manual move/trim gesture verification, effects/subtitles, instrumented verification of active preview cancellation, and verified installation.

## 2026-12-01 — Timeline move and trim

- Added deterministic same-track clip movement and left/right trimming with source-time preservation, nonnegative positions, positive durations, and overflow/range checks.
- Wired clip-body drags to move and edge drags to trim; drag operations add an undo snapshot and provide visible edge handles/tooltips.
- Added model tests for bounds, source timing, and undo/redo. Full format/check/clippy/test/release gates passed: 18 unit and 2 multimedia integration tests.
- A 4-second release GUI startup smoke remained alive until expected timeout; interactive pointer gestures were not manually automated. Timeline task remains in REVIEW pending GUI gesture verification.

## 2026-12-01 — Timeline-aware export

- Export now orders clips on the primary video track by timeline position, renders gaps as black, and rejects overlaps, additional video tracks, and subtitle tracks rather than silently flattening them.
- Active audio clips from multiple audio tracks are trimmed, offset to their timeline positions, volume-adjusted/muted, and mixed into AAC output.
- Exports now encode to a unique same-directory temporary file and atomically replace the destination only after FFmpeg succeeds; failure tests preserve an existing output and verify temporary cleanup.
- Synthetic multimedia tests verify a three-second output with a black gap frame, explicit overlap/multiple-video-track rejection, and audio mixing/stream decode.
- Full format/check/clippy/test/release gates pass: 18 unit and 3 multimedia integration tests. Effects, subtitles, and audio-only export remain unsupported.

## 2026-12-01 — FFplay audio playback

- Added an FFplay-backed player driven by the UI playhead. It plays active audio clips across tracks, uses clip volume/mute, restarts on seeks and clip boundaries, stops on pause/resume, and cleans up child processes on close.
- FFplay stderr is drained with a bounded 8 KiB tail; playback failures are surfaced in the timeline status.
- Source-time mapping, a 16-process bound, and an actual FFplay player start/pause smoke using SDL's dummy audio device pass. Full format/check/clippy/test/release gates pass: 22 unit and 3 multimedia integration tests. Physical audio hardware and GUI A/V synchronization remain unverified; playback is process-based and may be audible during seeks.

## 2026-12-01 — Preview cancellation and error reporting

- Preview decoding now reads frames on a worker thread while monitoring its FFmpeg child, terminating and reaping stale decodes when a newer generation arrives or the decoder closes.
- FFmpeg stderr is drained into a bounded tail, and invalid-media, startup, process, and frame-read failures are surfaced through the UI status.
- Unit tests cover stale error rejection, cancellation invalidation, invalid-input reporting, and process termination/reaping; a synthetic MP4 integration test verifies a real preview frame. Full format/check/clippy/test/release gates pass: 26 unit and 3 multimedia integration tests.
- Cancellation behavior is implemented for active children, but an instrumented slow-decode cancellation test and interactive GUI preview verification remain outstanding.

## 2026-12-01 — Brightness and contrast

- The existing clip inspector controls now use the same validated FFmpeg `eq` adjustment in preview and export; default values skip the filter, while invalid serialized values report errors.
- A deterministic synthetic grayscale ramp verifies brightness changes both decoded preview and exported pixels, and contrast increases preview contrast.
- Full format/check/clippy/test/release gates pass: 28 unit and 3 multimedia integration tests. Synthetic grayscale-ramp assertions verify brightness and contrast changes in both preview and exported pixels.

## 2026-12-01 — Audio-only WAV export

- Added WAV export selection to the existing export dialog; audio-only projects can render 48 kHz, 16-bit PCM without video clips.
- Reused the timeline audio mixer for both WAV and MP4, replacing timestamp-only offsets with 48 kHz sample delays so clip audio remains present after timeline offsets.
- Synthetic checks verify WAV stream/codec/sample rate/duration, audio at multiple timeline positions, MP4 delayed audio, source-media preservation, and failure preserving an existing WAV.
- Full format/check/clippy/test/release gates pass: 28 unit and 4 multimedia integration tests. WAV and MP4 timelines both verify signal after clip offsets.

## 2026-12-01 — Same-track ripple delete

- Added a deterministic model operation that removes a clip and shifts only later clips on that track left by the removed duration; clips on other tracks and clips overlapping the deleted range are unchanged.
- Added the operation to the clip inspector with an undo snapshot; inspector split/delete actions now record history only when successful.
- Model tests cover track isolation, overlap semantics, and undo/redo round trips. Full format/check/clippy/test/release gates pass: 29 unit and 4 multimedia integration tests. GUI interaction itself remains unautomated.

## 2026-12-01 — Clip duplication

- Added same-track clip duplication immediately after the source, preserving source timing, audio/video properties, and a unique project clip ID.
- Added a clip-inspector action with undo history; model tests verify property preservation and undo/redo restoration.
- Full format/check/clippy/test/release gates pass: 30 unit and 4 multimedia integration tests. GUI startup and pointer interaction still require separate verification.

## 2026-12-01 — Inspector property undo

- Inspector changes to volume, mute, brightness, and contrast now push the pre-edit project state into undo history. Continuous slider drags retain one pre-drag snapshot and commit it on pointer release only when a value changed; checkbox edits commit immediately.
- Added model undo/redo coverage for all four properties and updated the evidence-backed undo/redo feature classification.
- Full format/check/clippy/test/release gates pass: 31 unit and 4 multimedia integration tests; release binary is `target/release/rustcut`. GUI pointer interaction, including drag coalescing, remains unautomated.

## 2026-12-01 — Quarter-turn clip rotation

- Added validated 0/90/180/270-degree clip rotation with an inspector selector. Rotation is applied before fit-to-frame in preview and MP4 export, and preview requests refresh when rotation or color properties change.
- Existing project files without the new field load as 0 degrees; unsupported serialized values fail visibly in preview/export. Rotation participates in duplicate, save/load, and undo snapshots.
- Synthetic gradient assertions verify 90-degree orientation in decoded preview and exported frames; FFprobe confirms rotated exports retain configured dimensions. Full format/check/clippy/test/release gates pass: 33 unit and 4 multimedia integration tests.

## 2026-12-01 — Project save shortcuts

- Save now writes to the current project path after the first save/load; otherwise it prompts for an initial path. Added explicit Save As and Ctrl+S/Ctrl+Shift+S actions, retaining visible save errors.
- Updated the feature matrix and README. Full format/check/clippy/test/release gates pass: 33 unit and 4 multimedia integration tests. GUI keyboard shortcuts remain unautomated.
