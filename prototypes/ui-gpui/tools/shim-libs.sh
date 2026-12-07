#!/usr/bin/env bash
# Cthulhu's WSL has the runtime .so files (libxkbcommon.so.0, ...) but not the
# -dev packages (no sudo to install them), so the linker can't find
# "libxkbcommon.so". This makes unversioned symlinks in shim/lib.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$here/shim/lib"
for l in xkbcommon xkbcommon-x11 xcb X11 X11-xcb wayland-client wayland-cursor wayland-egl fontconfig freetype vulkan EGL GL; do
  src=$(ls /usr/lib/aarch64-linux-gnu/lib$l.so.[0-9]* 2>/dev/null | head -1 || true)
  [ -n "$src" ] && ln -sf "$src" "$here/shim/lib/lib$l.so"
done
