#!/usr/bin/env bash
# Build the WASM version (WebGPU, falls back to WebGL2) and serve it on 0.0.0.0:8781.
# Open http://<this machine>:8781/ (add ?gl=1 to force WebGL2, ?bench to run the bench script).
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-6}
if [ "${1:-}" != "--no-build" ]; then
  cargo build --profile wasm-release --lib --target wasm32-unknown-unknown
  wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir dist target/wasm32-unknown-unknown/wasm-release/ui_wgpu.wasm
  cp web/index.html dist/
fi
ls -la dist/*.wasm
echo "serving on http://0.0.0.0:8781/  (Tailscale: http://$(hostname):8781/)"
cd dist && exec python3 -m http.server 8781 --bind 0.0.0.0
