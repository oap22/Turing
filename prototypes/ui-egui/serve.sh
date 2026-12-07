#!/usr/bin/env bash
# Serve the WASM build on port 8782 on all interfaces (open http://<host>:8782/).
set -euo pipefail
cd "$(dirname "$0")"
[ -f dist/turing-egui_bg.wasm ] || ./build-wasm.sh
echo "serving $(pwd)/dist on http://0.0.0.0:8782/"
exec python3 -m http.server 8782 --bind 0.0.0.0 --directory dist
