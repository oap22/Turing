#!/usr/bin/env bash
# Reconnect test: a client types a command with lots of output, gets killed
# (SIGKILL) in the middle of it, a new client attaches (snapshot + live bytes),
# and its screen must equal the daemon's screen cell for cell.
#   scripts/reconnect-test.sh            # GPU clients (needs WSLg)
#   scripts/reconnect-test.sh --headless # same client code without a window
set -uo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$HERE/target/release"
MODE="${1:-}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/mnt/wslg/runtime-dir}" DISPLAY="${DISPLAY:-:0}" WGPU_BACKEND="${WGPU_BACKEND:-gl}"
S="$(mktemp -d /tmp/turing-reconnect.XXXXXX)"
CLIENT=("$BIN/termpane" --state-dir "$S")
[ "$MODE" = "--headless" ] && CLIENT+=(--headless)
fail=0

run_case() {
  local name="$1" cmd="$2" kill_at="$3"
  "$BIN/turingd" --state-dir "$S" --cmd "bash --norc --noprofile" --cols 100 --rows 30 >"$S/turingd.log" 2>&1 &
  local dpid=$!
  for _ in $(seq 50); do [ -f "$S/turingd.token" ] && break; sleep 0.1; done
  "${CLIENT[@]}" --type "$cmd" >"$S/a.log" 2>&1 &
  local apid=$!
  # wait until the daemon has seen kill_at bytes of output, then kill client A
  local seq=0
  for _ in $(seq 400); do
    seq=$("$BIN/turingd" --state-dir "$S" --dump 2>/dev/null | head -1 | awk '{print $2}')
    [ "${seq:-0}" -ge "$kill_at" ] && break
    sleep 0.05
  done
  kill -9 "$apid" 2>/dev/null; wait "$apid" 2>/dev/null
  echo "[$name] killed client A at daemon seq $seq"
  local t0=$(date +%s.%N)
  "${CLIENT[@]}" --test-dump "$S/client.txt" >"$S/b.log" 2>&1
  local t1=$(date +%s.%N)
  "$BIN/turingd" --state-dir "$S" --dump >"$S/daemon.txt"
  local snap=$(grep -o 'snapshot_seq=[0-9]*' "$S/b.log" | head -1)
  local att=$(grep -o 'attach_ms=[0-9.]*' "$S/b.log" | head -1)
  echo "[$name] client B: $snap $att; final daemon $(head -1 "$S/daemon.txt"); B ran $(echo "$t1 - $t0" | bc) s"
  if diff -q "$S/client.txt" "$S/daemon.txt" >/dev/null; then
    echo "[$name] PASS: client screen == daemon screen ($(wc -l <"$S/daemon.txt") lines incl. header, every cell's text, colours, bold/underline, cursor)"
  else
    echo "[$name] FAIL: screens differ"; diff "$S/client.txt" "$S/daemon.txt" | head -20; fail=1
  fi
  "$BIN/turingd" --state-dir "$S" --shutdown >/dev/null 2>&1
  wait "$dpid" 2>/dev/null
}

run_case "seq 1 200000" 'seq 1 200000\n' 300000
run_case "colour flood" 'for i in $(seq 1 20000); do printf "\\e[3%dm%05d\\e[0m " $((i%8)) $i; done; echo\n' 100000
run_case "alt screen app" 'printf "\\e[?1049h\\e[H\\e[44m top-like \\e[0m"; for i in $(seq 1 60000); do printf "\\e[%d;1Hrow %d \\e[1mbold\\e[0m" $((i%25+2)) $i; done\n' 200000
rm -rf "$S"
exit $fail
