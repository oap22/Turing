#!/usr/bin/env bash
# Start turing-ptyd (the terminal half of turingd) (127.0.0.1 only, token file 0600) if it is not running.
set -euo pipefail
BIN="$(cd "$(dirname "$0")/.." && pwd)/../../target/release/turing-ptyd"
STATE="${TURING_STATE_DIR:-$HOME/.local/state/turing}"
"$BIN" --state-dir "$STATE" --status >/dev/null 2>&1 && exit 0
(cd "$HOME" && nohup "$BIN" --state-dir "$STATE" >"$STATE.log" 2>&1 &)
for _ in $(seq 50); do "$BIN" --state-dir "$STATE" --status >/dev/null 2>&1 && exit 0; sleep 0.1; done
echo "turingd did not start; see $STATE.log" >&2; exit 1
