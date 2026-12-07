#!/usr/bin/env bash
# Port detection latency (bind -> detected) at several poll intervals, scan cost, and
# HTTP latency direct vs through a tunnel hop (netsim at 10 ms RTT stands in for turingd's tunnel).
HERE=$(cd "$(dirname "$0")" && pwd)
python3 $HERE/portwatch.py --cost
for iv in 100 250 1000; do
  for i in 1 2 3 4 5; do
    port=$((47300 + i))
    # the "run": waits a random bit, binds 127.0.0.1:port, prints the bind time, serves
    bash -c "sleep 0.$RANDOM; exec python3 -c 'import socket,time,sys;s=socket.socket();s.bind((\"127.0.0.1\",$port));s.listen();print(time.time(),flush=True);time.sleep(3)'" > /tmp/pw_bind.$$ &
    RUN=$!
    det=$(python3 $HERE/portwatch.py --pid $RUN --interval-ms $iv --max-s 5 | head -1)
    wait $RUN
    python3 -c "import json,sys;d=json.loads(sys.argv[1]);b=float(open(sys.argv[2]).read());print(json.dumps({'interval_ms':$iv,'detect_ms':round((d['t']-b)*1e3,1),'ip':d['ip'],'tailnet_direct_ok':d['tailnet_direct_ok']}))" "$det" /tmp/pw_bind.$$
  done
done
rm -f /tmp/pw_bind.$$
