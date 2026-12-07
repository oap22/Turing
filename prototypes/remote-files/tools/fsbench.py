#!/usr/bin/env python3
"""Editor-style open and save timings on a directory that is a view of a remote.

  fsbench.py --view MOUNT --remote REMOTE_DIR [--trials 5] [--big-mb 50]

open  = open + read whole file + close, on a file never read before (cold).
save  = what editors do: write NAME.tmp, fsync, rename over NAME. Timed until
        the call returns. Then we check the bytes are on the remote side.
Prints one JSON line per (op, size) with median and all trials in ms.
"""
import argparse, json, os, statistics, time

ap = argparse.ArgumentParser()
ap.add_argument("--view", required=True)
ap.add_argument("--remote", required=True)
ap.add_argument("--trials", type=int, default=5)
ap.add_argument("--big-mb", type=int, default=50)
ap.add_argument("--label", default="")
ap.add_argument("--skip-big", action="store_true")
a = ap.parse_args()

SMALL = 4096
sizes = [("4KB", SMALL)] + ([] if a.skip_big else [(f"{a.big_mb}MB", a.big_mb << 20)])
run = f"b{int(time.time()*1000)%10**8}"
out = []

for name, n in sizes:
    opens, saves = [], []
    for t in range(a.trials):
        fn = f"{run}_{name}_{t}.bin"
        data = os.urandom(n)
        with open(os.path.join(a.remote, fn), "wb") as f:   # created on the remote side
            f.write(data)
        p = os.path.join(a.view, fn)
        t0 = time.perf_counter()
        with open(p, "rb") as f:
            got = f.read()
        opens.append((time.perf_counter() - t0) * 1e3)
        assert got == data, "open returned wrong bytes"

        new = os.urandom(n)
        t0 = time.perf_counter()
        tmp = p + ".tmp"
        with open(tmp, "wb") as f:
            f.write(new)
            f.flush()
            os.fsync(f.fileno())
        os.rename(tmp, p)
        saves.append((time.perf_counter() - t0) * 1e3)
        with open(os.path.join(a.remote, fn), "rb") as f:
            on_remote = f.read() == new
        for q in (p,):
            os.unlink(q)
        if not on_remote:
            saves[-1] = float("nan")
    for op, xs in (("open", opens), ("save", saves)):
        r = {"label": a.label, "op": op, "size": name, "median_ms": round(statistics.median(xs), 2),
             "trials_ms": [round(x, 2) for x in xs]}
        print(json.dumps(r), flush=True)
