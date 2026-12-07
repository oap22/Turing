#!/usr/bin/env bash
# Keystroke-to-glyph latency: echo off vs on at +0, +50, +100 ms added RTT.
# Starts its own turingd (bash --norc, temp state dir), injects keys through
# the client's key path, and times inject -> first frame that shows the glyph:
#   window mode:    present() returned for that frame (excludes compositor + scan-out)
#   --offscreen:    the GPU finished rendering that frame (no display involved)
# Usage:
#   scripts/latency-bench.sh OUT.json [--offscreen] [--windows] [termpane args...]
#   --windows runs the native Windows .exe (Vulkan/DX12 on Windows) against turingd in WSL.
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$HERE/target/release"
OUT="$(realpath -m "${1:?usage: latency-bench.sh OUT.json [--offscreen] [--windows] [args]}")"; shift
WIN=0; ARGS=()
for a in "$@"; do
  case "$a" in
    --windows) WIN=1 ;;
    --offscreen) ARGS+=("$a"); export GALLIUM_DRIVER="${GALLIUM_DRIVER:-d3d12}" ;;  # else Mesa picks llvmpipe (CPU) without a window
    *) ARGS+=("$a") ;;
  esac
done
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/mnt/wslg/runtime-dir}" DISPLAY="${DISPLAY:-:0}" WGPU_BACKEND="${WGPU_BACKEND:-gl}"
mkdir -p "$HOME/.local/state"
S="$(mktemp -d "$HOME/.local/state/turing-bench.XXXXXX")"
"$BIN/turingd" --state-dir "$S" --cmd "bash --norc --noprofile" >"$S.log" 2>&1 &
for _ in $(seq 50); do [ -f "$S/turingd.token" ] && break; sleep 0.1; done
if [ "$WIN" = 1 ]; then
  source "$HERE/../windows-env.sh"
  W="$TURING_WIN_DIR/term"; mkdir -p "$W"
  # versioned name: a hung old copy can keep termpane.exe locked
  EXE="$HERE/target/aarch64-pc-windows-gnullvm/release/termpane.exe"; WEXE="termpane-$(stat -c %Y "$EXE").exe"
  [ -f "$W/$WEXE" ] || cp "$EXE" "$W/$WEXE"
  (cd "$W" && unset WGPU_BACKEND && "./$WEXE" --state-dir "$(wslpath -w "$S")" --bench 'bench-tmp.json' "${ARGS[@]}")
  cp "$W/bench-tmp.json" "$OUT"
else
  "$BIN/termpane" --state-dir "$S" --bench "$OUT" "${ARGS[@]}"
fi
"$BIN/turingd" --state-dir "$S" --shutdown >/dev/null 2>&1 || true
rm -rf "$S" "$S.log"
echo "wrote $OUT"
