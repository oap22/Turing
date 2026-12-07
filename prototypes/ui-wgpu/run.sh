#!/usr/bin/env bash
# One-command start under WSLg. GL backend = Mesa d3d12 -> the real GPU (Vulkan in WSL is lavapipe/CPU).
# Extra args pass through: --bench out.json, --screenshot out.png [--shot agents|palette|approve|delete|perf], --no-vsync
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-6}
export WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-wayland-0} XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/mnt/wslg/runtime-dir} DISPLAY=${DISPLAY:-:0}
export WGPU_BACKEND=${WGPU_BACKEND:-gl}
[ -x target/release/ui-wgpu ] || cargo build --release
exec target/release/ui-wgpu "$@"
