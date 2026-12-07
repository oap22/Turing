#!/usr/bin/env bash
# tsync (option c prototype) through netsim at several links: open, save, propagation, disconnect.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); TS=$HERE/../tsync
W=${W:-$(mktemp -d)}; TRIALS=${TRIALS:-5}
for link in "0 0" "5 100" "40 100"; do
  set -- $link; L=$W/l$1; R=$W/r$1; mkdir -p $L $R; echo up > $W/ctl$1
  python3 $TS/tsync.py serve --root $R --port 47200 > $W/serve$1.log 2>&1 & SV=$!
  python3 $HERE/netsim.py --listen 47201 --target 47200 --delay-ms $1 --rate-mbit $2 --ctl $W/ctl$1 & NS=$!
  sleep 0.5
  python3 $TS/tsync.py client --root $L --server 127.0.0.1:47201 > $W/client$1.log 2>&1 & CL=$!
  sleep 1
  lab="tsync rtt=$(( $1*2 ))ms rate=${2}Mbit"
  python3 $TS/openbench.py --local $L --remote $R --trials $TRIALS --label "$lab"
  python3 $HERE/propbench.py --local $L --remote $R --trials $TRIALS --label "$lab"
  [ "$1" = 5 ] && python3 $HERE/disconnect_sync.py --local $L --remote $R --ctl $W/ctl$1 --label "$lab" --settle 5
  kill $CL $NS $SV; sleep 0.5
done
