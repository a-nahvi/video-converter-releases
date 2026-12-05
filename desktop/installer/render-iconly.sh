#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 2 ]]; then
  printf 'Usage: %s <publisher icon directory> <staged frontend/vendor/iconly>\n' "$0" >&2
  exit 1
fi

source_dir=$(realpath -- "$1")
output_dir=$(realpath -m -- "$2")
if [[ "$source_dir" == "$output_dir" || ! -s "$source_dir/video.svg" ]]; then
  printf 'Supply the curated Iconly artwork and a separate build directory.\n' >&2
  exit 1
fi
mkdir -p -- "$output_dir"

for icon in "$source_dir"/*.svg; do
  name=$(basename -- "$icon" .svg)
  rsvg-convert --width 144 --height 144 --keep-aspect-ratio "$icon" > "$output_dir/$name.png"
done
for motion in film history folder settings refresh; do
  install -m 644 -- "$source_dir/$motion-motion.png" "$output_dir/$motion-motion.png"
done
