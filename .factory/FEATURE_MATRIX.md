# Feature Matrix

Classification is based on tests or observed behavior, not UI labels or function existence.

| Feature | Status | Evidence / limitation |
|---|---|---|
| Rust native egui application startup | VERIFIED | `cargo build --release` passed; `target/release/rustcut` remained alive for a 4-second display smoke check. This did not test UI interaction. |
| MP4 metadata inspection | VERIFIED | `tests/multimedia.rs` creates a synthetic 320x240 H.264/AAC MP4 and asserts dimensions, duration threshold, and audio presence. |
| MP4 project save/load and one-clip export | VERIFIED | The multimedia test saves a trimmed clip, loads it, exports H.264/AAC, asserts H.264 320x240 at 30/1 fps plus AAC and 0.9-1.1 second duration via FFprobe, and decodes the output with FFmpeg. |
| Timeline split source timing | VERIFIED | `model::tests::split_preserves_source_timing` checks the left duration, right source offset, and timeline position. |
| Basic project save/load | VERIFIED | Model test checks round-trip; the multimedia test saves/loads a trimmed clip. Save uses a same-directory temporary file, fsync, and atomic rename; failure cleanup and refusal to overwrite imported source aliases are tested. Migration and crash recovery remain unimplemented. |
| MP4 audio-stream detection | VERIFIED | Synthetic multimedia test asserts `has_audio`. |
| MKV/MOV/WebM/AVI and common audio formats | IMPLEMENTED_UNVERIFIED | Extension allowlist and FFprobe-based path exist in `src/media.rs`; no per-format fixtures or tests. |
| PNG/JPEG import and audio-only clip insertion | IMPLEMENTED_UNVERIFIED | Extension allowlist and zero-width media branch exist; no integration coverage. |
| Drag-and-drop and file-dialog import | IMPLEMENTED_UNVERIFIED | Paths are queued through one background inspector with a bounded 256-path pending queue. Media importer unit/integration tests pass; no GUI interaction test. |
| Background media inspection and bounded queue | VERIFIED | `MediaImporter` uses one worker and bounded request/result channels; tests cover queue limit and returned errors, and multimedia integration imports a valid synthetic MP4 through the worker. |
| Metadata frame rate, duration, resolution edge cases | PARTIALLY_IMPLEMENTED | Basic metadata is parsed; only dimensions, coarse duration, and audio are asserted for one sample. Malformed/unknown-rate handling is untested. |
| Thumbnail generation/display | IMPLEMENTED_UNVERIFIED | FFmpeg cache generation and UI decode exist; no test asserts a usable thumbnail. Thumbnail file read/decode and texture creation repeat during repaints. |
| Media search, organization, duplicate handling, relinking | MISSING | No search/organization/relink flow; duplicate media path only avoids duplicate library rows while still adding clips. |
| Timeline clip selection/scrubbing/split/delete | PARTIALLY_IMPLEMENTED | Model split/delete tests exist; UI has pointer selection/scrubbing/split/delete, but no GUI verification or full editing semantics. |
| Clip move and edge trim | IMPLEMENTED_UNVERIFIED | Model operations validate nonnegative positions, positive durations, source ranges, and overflow; egui clip-body/edge dragging records one undo snapshot. Model move/trim and undo/redo tests pass, but no GUI gesture test exists. |
| Ripple delete, duplicate, multi-select | MISSING | No corresponding timeline editing behavior. |
| Multiple video/audio tracks | PARTIALLY_IMPLEMENTED | Export mixes clips from audio tracks with volume/mute semantics; multiple video tracks are rejected explicitly. UI still has no track-management controls. |
| Timeline gaps, overlaps, track mute/visibility/lock | PARTIALLY_IMPLEMENTED | Export renders timeline gaps as black and rejects video overlaps; audio mute is honored. Track management, visibility and locking controls are missing. |
| Undo/redo | PARTIALLY_IMPLEMENTED | Snapshot history and keyboard/menu actions exist; model move/trim round trips are tested, but several property edits do not push history and GUI undo workflows are untested. |
| Preview frame decode | IMPLEMENTED_UNVERIFIED | FFmpeg worker decodes a real synthetic MP4 frame; request/frame slots coalesce and generation IDs discard stale frames. Active decoders are terminated and reaped on a newer seek, clip exit, or shutdown; clip changes request fresh frames, stderr is bounded, and invalid-media errors reach UI status. Interactive GUI preview remains unverified. |
| Playback, pause/resume, frame step, seek | PARTIALLY_IMPLEMENTED | UI clock/playhead and preview requests exist; no playback test, and preview is process-per-request rather than synchronized continuous playback. |
| Audio playback and A/V synchronization | IMPLEMENTED_UNVERIFIED | Up to 16 FFplay subprocesses play active audio-track clips, restart at source-mapped seek/pause/resume positions, use volume/mute, report startup failures, and are stopped on app close. Source-time mapping, process-cap and dummy-device start/stop tests pass; physical-device and GUI A/V sync remain unverified. |
| Brightness and contrast | VERIFIED | A shared validated FFmpeg `eq` filter applies clip adjustments in preview and export; default values skip the filter. Synthetic grayscale-ramp checks verify brightness changes both paths and contrast changes preview output. |
| Volume and mute | PARTIALLY_IMPLEMENTED | Audio volume/mute affect playback and export; there are no dedicated track-level mute controls. |
| Single-clip software MP4 export | VERIFIED | Synthetic export integration test succeeds and verifies video/audio stream presence. |
| WAV audio-only export | VERIFIED | Multiple audio clips mix at sample-accurate timeline offsets across audio tracks, resample to 48 kHz, apply volume/mute, and export PCM WAV atomically. Synthetic tests verify codec/sample rate/duration, signal across delayed segments, all-muted rejection, source preservation, and existing-output preservation on invalid/cancelled export. |
| Multi-clip/timeline-aware MP4 export and mixing | PARTIALLY_IMPLEMENTED | Export sorts the primary video track, renders gaps as black, mixes active audio clips at sample-accurate timeline offsets, and applies audio volume/mute. Overlapping video clips, additional video tracks, and subtitle tracks are rejected. Synthetic integration tests verify gap duration/black pixels, offset audio signal, overlap rejection, multiple-video-track rejection, audio streams, and decode. |
| Export progress and cancellation | IMPLEMENTED_UNVERIFIED | Progress parsing and kill flag exist; no cancellation or process-cleanup test. FFmpeg stderr is drained concurrently and only a bounded 16 KiB tail is retained; a unit test checks the bound. |
| Output resolution/fps/CRF | VERIFIED | Multimedia integration asserts 320x240, 30/1 fps, H.264, AAC, about 1 second duration, and successful decode via FFprobe/FFmpeg. |
| Hardware export in RustCut | MISSING | The host can run `h264_nvenc` in a verified synthetic smoke test, but RustCut hardcodes `libx264` and provides no hardware selection/fallback UI. |
| Crop, resize, rotation, opacity, fades, transitions, text, subtitles | MISSING | Not implemented as consistent preview/export effects. Root `LIMITATIONS.md` documents this. |
| Project versioning | IMPLEMENTED_UNVERIFIED | Version 1 is serialized and unsupported versions are rejected; no migration. |
| Atomic project save | VERIFIED | `Project::save` writes and syncs a unique same-directory temporary file before rename; tests cover successful replacement, failed destination cleanup, and refusing a source-media hard-link alias. |
| Autosave, recovery, recent projects, missing-media relink | MISSING | No implementation found. |
| Local-only FFmpeg media inputs | VERIFIED | `media::validate_local_media` rejects URLs and non-files; FFprobe/FFmpeg inputs use `-protocol_whitelist file`. Unit and integration tests reject remote paths while valid synthetic local media still imports/exports. |
| Source-media preservation | VERIFIED | Export and project save reject source clip aliases; Unix identity checks cover symlinks/hard links. Export encodes to a same-directory temporary file, replacing the destination only after success; integration tests verify source bytes and preserve an existing destination on encoder failure. |
| Security/dependency scanner | BLOCKED | `cargo-audit` and `cargo-deny` are unavailable; no scanner was run. |
| Release quality gates | VERIFIED | After audio playback changes, format, all-target check, clippy with `-D warnings`, workspace tests (22 unit, 3 multimedia integration), release build, and `scripts/build_release.sh` passed. Audio process testing uses SDL's dummy device; physical-device and GUI gesture behavior are not verified. |
