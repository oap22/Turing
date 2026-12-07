#!/usr/bin/env python3
"""Cold and warm open through tsync: file written on the remote, then `open` asks
the client to fetch it (lazy on-open). Warm = reading the local copy afterwards."""
import argparse, json, os, statistics, sys, time
sys.path.insert(0, os.path.dirname(__file__))
from tsync import ctl_call
ap = argparse.ArgumentParser()
ap.add_argument("--local", required=True); ap.add_argument("--remote", required=True)
ap.add_argument("--trials", type=int, default=5); ap.add_argument("--label", default="")
a = ap.parse_args()
run = f"o{int(time.time()*1000)%10**8}"
for name, n in (("4KB", 4096), ("50MB", 50 << 20)):
    cold, warm = [], []
    for t in range(a.trials):
        fn = f"{run}_{name}_{t}.bin"; d = os.urandom(n)
        open(os.path.join(a.remote, fn), "wb").write(d)
        t0 = time.perf_counter()
        r = ctl_call(a.local, {"op": "open", "p": fn})
        got = open(r["path"], "rb").read()
        cold.append((time.perf_counter() - t0) * 1e3)
        assert got == d
        t0 = time.perf_counter(); open(r["path"], "rb").read(); warm.append((time.perf_counter() - t0) * 1e3)
    for op, xs in (("open_cold", cold), ("open_warm", warm)):
        print(json.dumps({"label": a.label, "op": op, "size": name, "median_ms": round(statistics.median(xs), 2),
                          "trials_ms": [round(x, 2) for x in xs]}), flush=True)
