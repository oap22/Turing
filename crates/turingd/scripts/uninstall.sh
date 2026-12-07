#!/usr/bin/env bash
# Uninstalls the Run Viewer systemd user service and binary.
# Pass --purge to also remove config, SQLite state, and MP4 cache.
set -euo pipefail

PURGE=0
for arg in "$@"; do
  case "$arg" in
    --purge) PURGE=1 ;;
    *) echo "Unknown flag: $arg" >&2; exit 2 ;;
  esac
done

UNIT="$HOME/.config/systemd/user/runviewer.service"
if systemctl --user is-active --quiet runviewer.service 2>/dev/null || systemctl --user is-enabled --quiet runviewer.service 2>/dev/null; then
  systemctl --user disable --now runviewer.service || true
fi
rm -f "$UNIT"
systemctl --user daemon-reload 2>/dev/null || true

rm -f "$HOME/.local/bin/runviewer"

if [ "$PURGE" -eq 1 ]; then
  rm -rf "$HOME/.config/runviewer" "$HOME/.local/state/runviewer" "$HOME/.cache/runviewer"
  echo "Removed service, binary, config, state, and cache."
else
  echo "Removed service and binary. Config/state/cache preserved (pass --purge to remove)."
fi
