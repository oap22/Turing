#!/usr/bin/env bash
# One-command start on Linux / WSLg:  prototypes/ui-gpui/run.sh [--bench out.json]
# Builds (release) if needed, then runs the GPUI slice.
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
# WSLg display (only set if missing)
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/mnt/wslg/runtime-dir}"
export DISPLAY="${DISPLAY:-:0}"
[ -e shim/lib/libxkbcommon.so ] || tools/shim-libs.sh
cargo build --release --quiet -p turing-ui
exec ../../target/release/turing-ui "$@"
