#!/usr/bin/env bash
# Native Windows-on-Arm client (real GPU via Vulkan/DX12 on Windows) talking to
# turingd in WSL over 127.0.0.1 (WSL forwards localhost to Windows by default).
#   ./run-windows.sh                    # window on the Windows desktop
#   ./run-windows.sh --delay-ms 80
# Builds the .exe with the coordinator's llvm-mingw toolchain if needed,
# copies it to $TURING_WIN_DIR/term, starts turingd if needed, then runs it.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
source "$HERE/../windows-env.sh"
EXE="$HERE/target/aarch64-pc-windows-gnullvm/release/termpane.exe"
if [ ! -f "$EXE" ]; then
  [ -d "$HERE/.deps/libghostty-vt-1.0.2" ] || "$HERE/scripts/build-vt.sh"
  (cd "$HERE" && cargo build --release --target aarch64-pc-windows-gnullvm --bin termpane)
fi
[ -x "$HERE/target/release/turingd" ] || (cd "$HERE" && cargo build --release --bin turingd)
W="$TURING_WIN_DIR/term"; mkdir -p "$W"
WEXE="termpane-$(stat -c %Y "$EXE").exe"   # versioned: a hung old copy can keep the file locked
[ -f "$W/$WEXE" ] || cp "$EXE" "$W/$WEXE"
STATE="${TURING_STATE_DIR:-$HOME/.local/state/turing}"
if ! "$HERE/target/release/turingd" --state-dir "$STATE" --status >/dev/null 2>&1; then
  (cd "$HOME" && nohup "$HERE/target/release/turingd" --state-dir "$STATE" >"$STATE.log" 2>&1 &)
  for _ in $(seq 50); do "$HERE/target/release/turingd" --state-dir "$STATE" --status >/dev/null 2>&1 && break; sleep 0.1; done
fi
cd "$W"
# The .exe reads the token file through \\wsl.localhost\<distro>\...
exec "./$WEXE" --state-dir "$(wslpath -w "$STATE")" "$@"
