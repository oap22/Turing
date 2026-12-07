#!/usr/bin/env bash
# sshfs (sftp over a TCP bridge, no ssh crypto) through netsim at several links.
# Needs: SSHFS (sshfs binary) and SFTP (sftp-server binary); user-level, no root.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
W=${W:-$(mktemp -d)}
SSHFS=${SSHFS:-sshfs}; SFTP=${SFTP:-/usr/lib/openssh/sftp-server}
mkdir -p "$W/remote" "$W/mnt"; echo up > "$W/ctl"
python3 "$HERE/stdio_bridge.py" --port 47100 --cwd "$W/remote" -- "$SFTP" & BR=$!
trap 'fusermount3 -u "$W/mnt" 2>/dev/null; kill $BR $NS 2>/dev/null' EXIT
NS=
for link in "0 0" "5 100" "40 100"; do   # one-way delay ms, Mbit/s (0 = no cap)
  set -- $link
  [ -n "$NS" ] && { fusermount3 -u "$W/mnt"; kill $NS; sleep 0.3; }
  python3 "$HERE/netsim.py" --listen 47101 --target 47100 --delay-ms $1 --rate-mbit $2 --ctl "$W/ctl" & NS=$!
  sleep 0.5
  "$SSHFS" -o directport=47101 localhost:"$W/remote" "$W/mnt"
  python3 "$HERE/fsbench.py" --view "$W/mnt" --remote "$W/remote" --trials ${TRIALS:-5} --label "sshfs rtt=$(( $1*2 ))ms rate=${2}Mbit"
done
