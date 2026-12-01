#!/usr/bin/env bash
set -euo pipefail
cargo test --workspace
if [[ -f fixtures/rustcut-sample.mp4 ]]; then
  ffprobe -v error -show_entries format=duration:stream=codec_type,width,height,avg_frame_rate \
    -of json fixtures/rustcut-sample.mp4
fi
