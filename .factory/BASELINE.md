# Baseline Verification

Date: 2026-12-01. Worktree initially clean at `ecab679` (`Build RustCut video editor MVP`). Host: Omarchy Linux x86_64, 16 logical CPUs, 23 GiB RAM (13 GiB available at inspection), FFmpeg/FFprobe n9.0.2; X11 and Wayland environment variables are present.

All commands below ran before application-source changes:

| Command | Exit | Evidence |
|---|---:|---|
| `cargo fmt --all -- --check` | 0 | Formatting check passed |
| `cargo check --workspace` | 0 | Workspace check passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | Clippy passed |
| `cargo test --workspace` | 0 | 3 tests passed (2 unit, 1 multimedia); 0 failed |
| `cargo build --release` | 0 | Release build passed; expected binary `target/release/rustcut` |

The one multimedia test generates a synthetic 320x240, 30 fps, 2-second H.264/AAC sample, inspects it, exports a trimmed project and checks output streams with FFprobe. Broader workflow and failure-path behavior remains unverified.

## Host-specific smoke checks

- The release UI process stayed alive for a bounded 4-second startup check under the available display; `timeout` ended the process as expected (exit 124).
- The host exposes Intel integrated graphics and an NVIDIA GeForce RTX 5050 Laptop GPU. FFmpeg lists NVENC, and a 1-second synthetic 320x240/24 fps H.264 NVENC output was successfully encoded, FFprobed, and decoded. RustCut itself still exports with software `libx264`; this does not verify application hardware-export support.
- `cargo-audit` and `cargo-deny` are unavailable, so dependency vulnerability/license scanning remains unperformed.
