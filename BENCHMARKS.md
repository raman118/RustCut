# Benchmarks

Test hardware:
- Architecture: x86_64
- Logical CPUs: 16
- Rust: rustc 1.100.0
- FFmpeg: n9.0.2
- Synthetic source: 1280x720, 30 fps, 10 seconds, H.264/AAC

Run `scripts/generate_samples.sh` first. Benchmark claims should be re-recorded on each target machine.

## Recorded run

- Date: 2026-12-01
- Sample: 1280x720, 30 fps, 10 seconds, H.264/AAC
- Software export: 0.892 seconds wall time
- Output: 1280x720, 30 fps, 10 seconds, H.264 video and AAC audio
- Output size: 5,422,008 bytes

Run:

```bash
./scripts/benchmark.sh
```
