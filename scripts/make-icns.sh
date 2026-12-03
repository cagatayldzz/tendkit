#!/bin/bash
# Regenerates apps/tendkit-desktop/macos/AppIcon.icns and AppIcon-dev.icns from the shared PNG and the development badge.
set -euo pipefail

project_dir="$(cd "$(dirname "$0")/.." && pwd)"
resources="$project_dir/apps/tendkit-desktop/macos"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# render <name> <output.icns> [renderer flags...]
render() {
  local name="$1" output="$2"; shift 2
  cargo run --quiet --locked --manifest-path "$project_dir/Cargo.toml" -p tendkit-icon -- "$@" "$work/$name.png" >/dev/null
  local iconset="$work/$name.iconset"
  mkdir -p "$iconset"
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$work/$name.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size * 2))" "$((size * 2))" "$work/$name.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$iconset" -o "$resources/$output"
}

mkdir -p "$resources"
render icon AppIcon.icns
render icon-dev AppIcon-dev.icns --dev
echo "Wrote $resources/AppIcon.icns and AppIcon-dev.icns"
