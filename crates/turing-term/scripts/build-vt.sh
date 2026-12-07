#!/usr/bin/env bash
# Build libghostty-vt vt-1.0.2 on aarch64 Linux from the official release
# tarballs with Zig 0.17.0, then build and test the Rust workspace.
# Works from a fresh clone: fetches Zig and the tarballs if missing.
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$HERE"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"

ZIG_VER=0.17.0   # build.zig.zon: minimum_zig_version = "0.17.0"
ARCH="$(uname -m)"   # aarch64 on Cthulhu
ZIG_DIR="$HOME/.local/opt/zig-$ARCH-linux-$ZIG_VER"
ZIG_SHA_aarch64=9e8d11661d4ae3bd57702a3832781e23ad151dde5798e16a5ccd503f65234ff8
VT_VER=1.0.2
VT_URL=https://release.files.ghostty.org/libghostty-vt/$VT_VER
VT_SHA=1dcafa8a3357f3a6bbf4f2696e61de611400c5469518716793dfffd35f008b3e
VT_DEPS_SHA=c56156dbea82fdf71f13bf0d704cdf4393b6a04208d7f9691e0d7f60c7f9ca4d

mkdir -p .deps "$HOME/.local/opt"
if [ ! -x "$ZIG_DIR/zig" ]; then
  echo "== fetching Zig $ZIG_VER for $ARCH-linux"
  T="zig-$ARCH-linux-$ZIG_VER.tar.xz"
  curl -fsSL -o ".deps/$T" "https://ziglang.org/download/$ZIG_VER/$T"
  if [ "$ARCH" = aarch64 ]; then echo "$ZIG_SHA_aarch64  .deps/$T" | sha256sum -c; fi
  tar -C "$HOME/.local/opt" -xf ".deps/$T"
fi
ln -sfn "$ZIG_DIR/zig" .deps/zig
echo "== zig $(.deps/zig version)"

for f in libghostty-vt-$VT_VER.tar.gz libghostty-vt-$VT_VER-deps.tar.gz; do
  [ -f ".deps/$f" ] || curl -fsSL -o ".deps/$f" "$VT_URL/$f"
done
echo "$VT_SHA  .deps/libghostty-vt-$VT_VER.tar.gz" | sha256sum -c
echo "$VT_DEPS_SHA  .deps/libghostty-vt-$VT_VER-deps.tar.gz" | sha256sum -c
[ -d ".deps/libghostty-vt-$VT_VER" ] || tar -C .deps -xzf ".deps/libghostty-vt-$VT_VER.tar.gz"
[ -d ".deps/libghostty-vt-$VT_VER-deps" ] || tar -C .deps -xzf ".deps/libghostty-vt-$VT_VER-deps.tar.gz"

# .cargo/config.toml points libghostty-vt-sys at these (GHOSTTY_SOURCE_DIR,
# GHOSTTY_ZIG_SYSTEM_DIR, ZIG), so the zig build runs offline.
echo "== cargo build --release -p turing-term (libghostty-vt via zig, then turing-ptyd)"
time cargo build --release -p turing-term
echo "== tests (vt feed/read-back, snapshot round trip, predictive echo logic)"
cargo test --release -p turing-term
