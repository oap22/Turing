#!/usr/bin/env bash
# Cross-build the Windows-on-Arm .exe and copy it (plus run-windows.cmd) to the Windows side.
set -euo pipefail
cd "$(dirname "$0")"
source ../windows-env.sh
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
cargo build --release --target aarch64-pc-windows-gnullvm
dst="${TURING_WIN_DIR:-/mnt/c/Users/oap17/TuringPrototypes}/egui"
mkdir -p "$dst"
cp target/aarch64-pc-windows-gnullvm/release/turing-egui.exe run-windows.cmd "$dst/"
echo "copied to $dst (run turing-egui.exe or run-windows.cmd there)"
