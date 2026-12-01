# Release Criteria

Release work remains incomplete until:

1. A professional native editor workspace renders at 1280x720 and 1366x768.
2. Import, timeline edit, preview, save/reopen and export work with synthetic media.
3. Core export cancellation, source preservation, streams and duration are proven with FFprobe.
4. Project autosave/recovery and missing-media relinking are verified or explicitly marked out of MVP scope.
5. All repository quality gates pass.
6. The supported Linux release executable and launch instructions are verified.

## Current status

- Build and test gates: VERIFIED
- Export cancellation proof: VERIFIED
- Top-bar layout and isolated screenshot: VERIFIED
- Track management and missing-media relinking: VERIFIED
- Autosave/crash recovery: VERIFIED
- Verified H.264 NVENC detection with software fallback: VERIFIED
- Subtitle/text clip persistence and burn-in: VERIFIED
- Native 1280x720 startup viewport and text-input shortcut guards: VERIFIED
- Default PipeWire FFplay device startup: VERIFIED
- Remaining: exact 1366x768 geometry, automated GUI pointer gestures, audible A/V synchronization
- Desktop entry, Arch package metadata and install documentation: VERIFIED
