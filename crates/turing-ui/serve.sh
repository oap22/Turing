#!/usr/bin/env bash
# Build the wasm32 (WebGPU, else WebGL2) version and serve it on 0.0.0.0:${PORT:-8093}.
#   prototypes/ui-gpui/serve.sh      then open http://<host>:8093/
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
cargo build --release --target wasm32-unknown-unknown --config profile.release.strip=false
wasm-bindgen --target web --no-typescript --out-dir web/pkg ../../target/wasm32-unknown-unknown/release/turing-ui.wasm
ls -la web/pkg
cd web && exec python3 -m http.server "${PORT:-8093}" --bind 0.0.0.0
