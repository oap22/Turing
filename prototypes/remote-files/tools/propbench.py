#!/usr/bin/env python3
"""Sync propagation time between two directories (for sync-based options).

  propbench.py --local L --remote R [--dirs up,down] [--trials 5]

save   = editor-style save in L (tmp + fsync + rename); time until the call returns.
up     = from that save to the same bytes being readable in R.
down   = a file written in R (as a run or a remote agent would) until readable in L
         (this is the 'open a file that changed on the remote' cost for eager sync).
"""
import argparse, json, os, statistics, time

ap = argparse.ArgumentParser()
ap.add_argument("--local", required=True); ap.add_argument("--remote", required=True)
ap.add_argument("--trials", type=int, default=5); ap.add_argument("--big-mb", type=int, default=50)
ap.add_argument("--label", default=""); ap.add_argument("--timeout", type=float, default=120)
ap.add_argument("--skip-big", action="store_true")
a = ap.parse_args()


def atomic_write(p, data):
    t0 = time.perf_counter()
    with open(p + ".tmp", "wb") as f:
        f.write(data); f.flush(); os.fsync(f.fileno())
    os.rename(p + ".tmp", p)
    return (time.perf_counter() - t0) * 1e3


def wait_same(p, data, t0):
    n = len(data)
    while time.perf_counter() - t0 < a.timeout:
        try:
            if os.stat(p).st_size == n and open(p, "rb").read() == data:
                return (time.perf_counter() - t0) * 1e3
        except OSError:
            pass
        time.sleep(0.005)
    return float("nan")


run = f"p{int(time.time()*1000)%10**8}"
sizes = [("4KB", 4096)] + ([] if a.skip_big else [(f"{a.big_mb}MB", a.big_mb << 20)])
for name, n in sizes:
    res = {"save": [], "up": [], "down": []}
    for t in range(a.trials):
        fn = f"{run}_{name}_{t}.bin"
        d = os.urandom(n)
        t0 = time.perf_counter()
        res["save"].append(atomic_write(os.path.join(a.local, fn), d))
        res["up"].append(wait_same(os.path.join(a.remote, fn), d, t0))
        d2 = os.urandom(n)
        t0 = time.perf_counter()
        atomic_write(os.path.join(a.remote, fn), d2)
        res["down"].append(wait_same(os.path.join(a.local, fn), d2, t0))
        time.sleep(0.3)
    for op, xs in res.items():
        print(json.dumps({"label": a.label, "op": op, "size": name, "median_ms": round(statistics.median(xs), 2),
                          "trials_ms": [round(x, 2) for x in xs]}), flush=True)
