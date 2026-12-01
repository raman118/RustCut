# Security and Reliability Review

The initial independent review completed and reported the first two findings below. A requested final independent review could not run: the agent retried five times and failed because DNS resolution for the model endpoint was unavailable. The orchestrator then inspected the changed media, preview, export, and project-save paths directly. This source review is not represented as an independent re-review, and no claim is made that RustCut is vulnerability-free.

| # | Severity | File | Lines | Vulnerability | Confidence |
|---|----------|------|-------|---------------|------------|
| 1 | 🟡 MEDIUM | `src/media.rs`, `src/preview.rs`, `src/export.rs` | `media.rs:145-164`; `preview.rs:102-105`; `export.rs:166-169` | Untrusted project media paths could reach FFmpeg/FFprobe without local-path restrictions, enabling network input access. Fixed by local-file validation and `file`-only protocol whitelists. | 8/10 |
| 2 | 🟡 MEDIUM | `src/export.rs` | `128-131`, `177-194` | Piped FFmpeg stderr could fill and stall an export while progress stdout was read. Fixed by concurrent draining with a bounded 16 KiB diagnostic tail. | 9/10 |
| 3 | 🟡 MEDIUM | `src/model.rs`, `src/file_identity.rs` | `model.rs:207-214`; `file_identity.rs:4-25` | Saving a project to an imported source-media path or alias could replace that source. Fixed by rejecting matching file identities before saving; Unix checks cover symlink and hard-link aliases. | 9/10 |

## Review scope and limitations

- Reviewed media path validation, FFmpeg/FFprobe/FFplay subprocess arguments, project serialization/save behavior, preview/audio worker lifecycles, export subprocess handling, and bounded queues.
- No crafted malicious project or malformed-media runtime reproduction was performed.
- `cargo-audit` and `cargo-deny` were unavailable; dependency vulnerability and license scans remain unperformed.
- The source-alias identity check uses device/inode identity on Unix. On non-Unix platforms it falls back to canonical paths, so hard-link alias protection there is not verified.
