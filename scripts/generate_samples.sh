#!/usr/bin/env bash
set -euo pipefail

mkdir -p fixtures
ffmpeg -v error -y \
  -f lavfi -i "testsrc2=size=1280x720:rate=30:duration=10" \
  -f lavfi -i "sine=frequency=1000:duration=10" \
  -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest \
  fixtures/rustcut-sample.mp4

ffmpeg -v error -y -i fixtures/rustcut-sample.mp4 \
  -frames:v 1 -vf "scale=320:-2" fixtures/rustcut-sample.jpg
