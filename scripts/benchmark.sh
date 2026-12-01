#!/usr/bin/env bash
set -euo pipefail
./scripts/generate_samples.sh
echo "Hardware: $(uname -m)"
echo "FFmpeg: $(ffmpeg -version | head -1)"
echo "Rust: $(rustc --version)"
echo "CPU: $(getconf _NPROCESSORS_ONLN) logical processors"
START_NS=$(date +%s%N)
ffmpeg -v error -y -i fixtures/rustcut-sample.mp4 \
  -t 10 -c:v libx264 -crf 18 -pix_fmt yuv420p -c:a aac \
  /tmp/rustcut-export-benchmark.mp4
END_NS=$(date +%s%N)
ELAPSED_SECONDS=$(awk -v start="$START_NS" -v end="$END_NS" 'BEGIN { printf "%.3f", (end-start)/1000000000 }')
echo "Cold software export: ${ELAPSED_SECONDS} seconds"
ffprobe -v error -show_entries format=duration,size:stream=codec_type,width,height,avg_frame_rate \
  -of json /tmp/rustcut-export-benchmark.mp4
