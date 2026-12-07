#!/bin/bash
# Build, launch, or check the desktop application.
set -euo pipefail

project_dir="$(cd "$(dirname "$0")/.." && pwd)"
cd "$project_dir"

usage() {
  echo "Usage: scripts/app.sh --dev | [debug|release] --build | --check | --test | --icon" >&2
  exit 1
}

configuration=debug
if [[ "${1:-}" == debug || "${1:-}" == release ]]; then
  configuration="$1"
  shift
  [[ "${1:-}" == --build ]] || usage
fi
[[ "$#" == 1 ]] || usage

if [[ -x "$project_dir/.tools/cargo/bin/cargo" ]]; then
  export CARGO_HOME="$project_dir/.tools/cargo"
  export RUSTUP_HOME="$project_dir/.tools/rustup"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust was not found. Install the Rust toolchain and try again." >&2
  exit 1
fi

run_tests() {
  bash scripts/tests/run.sh
  bash scripts/test.sh
}

build_app() {
  local target_dir="$project_dir/target"
  local build_flags=() icon=AppIcon.icns
  if [[ "$configuration" == release ]]; then
    build_flags=(--release)
  else
    # Keep the desktop build cache separate from workspace checks and tests.
    target_dir="$target_dir/dev-app"
    build_flags=(--target-dir "$target_dir")
    icon=AppIcon-dev.icns
  fi
  local binary_dir="$target_dir/$configuration"

  # Link both binaries for the oldest supported macOS.
  MACOSX_DEPLOYMENT_TARGET="$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' "$resources/Info.plist")"
  export MACOSX_DEPLOYMENT_TARGET
  cargo build --locked "${build_flags[@]}" -p tendkit-desktop -p tendkit-engine

  rm -rf "$app_dir"
  mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Helpers" "$app_dir/Contents/Resources"
  cp "$binary_dir/TendKit" "$app_dir/Contents/MacOS/$product_name"
  cp "$binary_dir/tendkit-engine" "$app_dir/Contents/Helpers/tendkit-engine"
  local plist="$app_dir/Contents/Info.plist"
  cp "$resources/Info.plist" "$plist"
  /usr/libexec/PlistBuddy -c "Add :CFBundleName string $product_name" \
    -c "Add :CFBundleDisplayName string $product_name" \
    -c "Add :CFBundleExecutable string $product_name" \
    -c "Add :CFBundleIdentifier string $bundle_id" "$plist"
  cp "$resources/$icon" "$app_dir/Contents/Resources/AppIcon.icns"

  sign "$app_dir/Contents/Helpers/tendkit-engine"
  sign "$app_dir"
  echo "Ready: $app_dir"
}

sign() {
  local output
  output="$(codesign --force --sign - "$1" 2>&1)" || { echo "$output" >&2; return 1; }
}

stop_running_app() {
  local attempt
  pgrep -f "$binary" >/dev/null 2>&1 || return 0
  osascript -e "tell application id \"$bundle_id\" to quit" >/dev/null 2>&1 || true
  for attempt in 1 2 3 4 5 6 7 8 9 10; do
    pgrep -f "$binary" >/dev/null 2>&1 || return 0
    sleep 0.3
  done
  pkill -f "$binary" >/dev/null 2>&1 || true
  sleep 0.5
}

case "$1" in
  --check)
    for script in scripts/*.sh scripts/tests/*.sh; do
      bash -n "$script"
    done
    bash scripts/tests/run.sh
    cargo fmt --all -- --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
    bash scripts/test.sh
    ;;
  --test) run_tests ;;
  --icon) bash scripts/make-icns.sh ;;
  --dev | --build)
    resources="$project_dir/apps/tendkit-desktop/macos"
    product_name="$(bash scripts/product.sh name)"
    bundle_id="$(bash scripts/product.sh bundle_id)"
    app_dir="$project_dir/dist/$product_name.app"
    binary="$app_dir/Contents/MacOS/$product_name"
    build_app
    if [[ "$1" == --dev ]]; then
      stop_running_app
      open "$app_dir"
    fi
    ;;
  *) usage ;;
esac
