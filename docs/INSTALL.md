# Installation

## Run from source

Requirements:

- Rust stable
- FFmpeg, FFprobe and FFplay on `PATH`
- A Linux desktop with X11 or Wayland

```bash
cargo run --release
```

The release executable is produced at `target/release/rustcut`.

## Omarchy / Arch Linux

Install the runtime dependencies without upgrading unrelated system packages:

```bash
sudo pacman -S ffmpeg
```

Build:

```bash
cargo build --release
./scripts/build_release.sh
```

Launch:

```bash
./target/release/rustcut
```
