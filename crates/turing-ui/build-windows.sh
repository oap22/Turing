#!/usr/bin/env bash
# Cross-build the native Windows-on-Arm .exe from WSL and copy it to the Windows side.
#   prototypes/ui-gpui/build-windows.sh
# Needs prototypes/windows-env.sh (llvm-mingw, aarch64-pc-windows-gnullvm).
# GPUI's D3D11 renderer wants precompiled HLSL (.cso, normally from fxc.exe, which
# only exists in the Windows SDK). win-shaders/ holds them, compiled from this exact
# zed rev with Windows' own d3dcompiler_47.dll by tools/hlsl-compile.
set -euo pipefail
cd "$(dirname "$0")"
source ../windows-env.sh
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
export GPUI_SHADERS_DIR="$PWD/win-shaders"
cargo build --release --target aarch64-pc-windows-gnullvm
dst="$TURING_WIN_DIR/gpui"
mkdir -p "$dst"
cp ../../target/aarch64-pc-windows-gnullvm/release/turing-ui.exe "$dst/"
cp run-windows.cmd "$dst/"
echo "copied to $dst"
