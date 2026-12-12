#!/bin/bash
# Build an ad-hoc signed Apple Silicon app and a Finder-compatible ZIP.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
[[ "$(uname -sm)" == "Darwin arm64" ]] || { echo "Run on Apple Silicon" >&2; exit 1; }
if [[ ! -x crates/turing-term/.deps/zig ]]; then
  bash crates/turing-term/scripts/build-vt.sh
fi
cargo build --locked --release -p turing-term --bin turing-ptyd
cargo build --locked --release -p turing-ui --features gpui_platform/runtime_shaders
release="${CARGO_TARGET_DIR:-target}/release"
out="$(mktemp -d "${1:-$HOME/Downloads}/Turing-XXXXXX")"
app="$out/Turing.app"
bin="$app/Contents/MacOS"
assets="$app/Contents/Resources"
icons="$out/Turing.iconset"
mkdir -p "$bin" "$assets" "$icons"
cp "$release/turing-ui" "$bin/Turing"
cp "$release/turing-ptyd" "$bin/"
swift scripts/turing-icon.swift crates/turing-ui/assets/turing.svg "$icons"
iconutil -c icns "$icons" -o "$assets/Turing.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.oap22.turing</string>
<key>CFBundleName</key><string>Turing</string>
<key>CFBundleExecutable</key><string>Turing</string>
<key>CFBundleIconFile</key><string>Turing.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign -fs - "$bin/turing-ptyd"
codesign -fs - "$app"
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent "$app" "$out/Turing-Apple-Silicon.zip"
shasum -a 256 "$out/Turing-Apple-Silicon.zip"
