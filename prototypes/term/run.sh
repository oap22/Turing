#!/usr/bin/env bash
# Start turingd (if it isn't running) and open the terminal pane (WSLg).
#   ./run.sh                 # echo on, +0 ms
#   ./run.sh --delay-ms 80   # feel predictive echo: F2 toggles it, F3/F4 change the delay
# Keys: F2 echo on/off, F3 -20 ms, F4 +20 ms, F5 smooth/block cursor.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
BIN="$HERE/target/release"
if [ ! -x "$BIN/termpane" ] || [ ! -x "$BIN/turingd" ]; then
  "$HERE/scripts/build-vt.sh"
fi
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/mnt/wslg/runtime-dir}" DISPLAY="${DISPLAY:-:0}"
export WGPU_BACKEND="${WGPU_BACKEND:-gl}"   # Vulkan in WSL is lavapipe (CPU); GL goes through Mesa d3d12 to the GPU
STATE="${TURING_STATE_DIR:-$HOME/.local/state/turing}"
if ! "$BIN/turingd" --state-dir "$STATE" --status >/dev/null 2>&1; then
  echo "starting turingd (127.0.0.1 only, token in $STATE/turingd.token)"
  cd "$HOME"
  nohup "$BIN/turingd" --state-dir "$STATE" >"$STATE.log" 2>&1 &
  for _ in $(seq 50); do "$BIN/turingd" --state-dir "$STATE" --status >/dev/null 2>&1 && break; sleep 0.1; done
fi
exec "$BIN/termpane" --state-dir "$STATE" "$@"
