#!/usr/bin/env bash
# One command for the morning: every measurement, results in results/.
#   ./bench.sh            # all of it (~5 min); windows open and close by themselves
#   ./bench.sh --quick    # WSL offscreen latency + headless reconnect only (no display needed)
# Don't type into the test windows while they run: keys are injected.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
[ -x target/release/termpane ] || scripts/build-vt.sh || exit 1
mkdir -p results
T="$(date +%Y%m%d-%H%M)"
run() { echo; echo "=== $1"; shift; timeout 300 "$@" 2>&1 | grep -vE "^termpane: (main|run_app|create window|window created|instance|surface$)"; echo "(exit ${PIPESTATUS[0]})"; }

run "latency, WSL, offscreen GPU (GL -> Mesa d3d12)" scripts/latency-bench.sh "results/$T-wsl-offscreen.json" --offscreen
run "reconnect, headless client" scripts/reconnect-test.sh --headless
if [ "${1:-}" != "--quick" ]; then
  run "latency, WSLg window, vsync (Fifo)" scripts/latency-bench.sh "results/$T-wslg-window.json"
  run "latency, WSLg window, no vsync" scripts/latency-bench.sh "results/$T-wslg-window-novsync.json" --no-vsync
  run "reconnect, GPU window clients (WSLg)" scripts/reconnect-test.sh
  if [ -f target/aarch64-pc-windows-gnullvm/release/termpane.exe ]; then
    run "latency, native Windows window (Vulkan/DX12) -> turingd in WSL over 127.0.0.1" scripts/latency-bench.sh "results/$T-windows-window.json" --windows
  fi
fi
echo; echo "results in $HERE/results/$T-*.json"
