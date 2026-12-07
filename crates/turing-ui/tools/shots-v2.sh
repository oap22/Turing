#!/usr/bin/env bash
# v2 screenshots (offscreen, GPUI's wgpu headless renderer): prototypes/ui-gpui/tools/shots-v2.sh
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}" CARGO_TARGET_DIR=target/shot
[ -e shim/lib/libxkbcommon.so ] || tools/shim-libs.sh
cargo build --release --features shot --quiet
export LD_LIBRARY_PATH="$PWD/shim/lib"
mkdir -p results/v2
for v in panes zoomed split-mid machine-focus btop chart-hover session-overview session-batch session-open-mid quicklook; do
  ./target/shot/release/turing-gpui --screenshot "results/v2/$v.png" --view "$v" 2>&1 | grep wrote
done
