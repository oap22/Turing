#!/usr/bin/env bash
# Build the WASM version into dist/ (needs wasm-bindgen-cli 0.2.130 in ~/.cargo/bin).
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
cargo build --profile release-wasm --target wasm32-unknown-unknown --target-dir target-wasm
rm -rf dist && mkdir -p dist
wasm-bindgen --target web --no-typescript --out-dir dist target-wasm/wasm32-unknown-unknown/release-wasm/turing-egui.wasm
cp web/index.html dist/
ls -la dist
