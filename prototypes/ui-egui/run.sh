#!/usr/bin/env bash
# One-command start under WSLg. Extra args pass through, e.g.:
#   ./run.sh                         # the app (glow -> Mesa d3d12 -> real GPU)
#   ./run.sh --bench out.json        # scripted bench, writes JSON, exits
#   ./run.sh --screenshot out.png    # screenshot after 90 frames, exits (--agents / --palette / --overlay)
#   ./run.sh --renderer wgpu         # wgpu renderer (forced to its GL backend here)
#   ./run.sh --no-vsync
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/mnt/wslg/runtime-dir}" DISPLAY="${DISPLAY:-:0}"
# Vulkan in WSL is lavapipe (CPU); keep wgpu on GL so it reaches the GPU via d3d12.
export WGPU_BACKEND="${WGPU_BACKEND:-gl}"
cargo build --release -q
exec ./target/release/turing-egui "$@"
