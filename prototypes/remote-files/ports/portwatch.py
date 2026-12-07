#!/usr/bin/env python3
"""Detect listening TCP ports opened by a run's process tree (what turingd would do).

  portwatch.py --pid ROOT_PID [--interval-ms 250]      # prints one JSON line per new port
  portwatch.py --cost                                   # time one scan, and `ss -ltnpH`

How: read /proc/net/tcp and tcp6 (state 0A = LISTEN) for socket inodes, then
match them to the fds of ROOT_PID and its descendants. No root needed for your
own processes. The bind address tells us if Tailscale-direct could reach it
(0.0.0.0 / :: / tailnet IP) or if it needs a tunnel (127.0.0.1 / ::1).
"""
import argparse, json, os, socket, struct, subprocess, sys, time


def listening():
    out = {}
    for fam, path in ((4, "/proc/net/tcp"), (6, "/proc/net/tcp6")):
        try:
            lines = open(path).read().splitlines()[1:]
        except OSError:
            continue
        for ln in lines:
            f = ln.split()
            if f[3] != "0A":
                continue
            ip_hex, port_hex = f[1].split(":")
            raw = bytes.fromhex(ip_hex)
            if fam == 4:
                ip = socket.inet_ntop(socket.AF_INET, raw[::-1])
            else:
                ip = socket.inet_ntop(socket.AF_INET6, b"".join(raw[i:i + 4][::-1] for i in range(0, 16, 4)))
            out[f[9]] = (ip, int(port_hex, 16))
    return out


def tree(pid):
    pids, stack = [], [pid]
    while stack:
        p = stack.pop(); pids.append(p)
        try:
            for t in os.listdir(f"/proc/{p}/task"):
                stack += [int(c) for c in open(f"/proc/{p}/task/{t}/children").read().split()]
        except OSError:
            pass
    return pids


def ports_of(root):
    ls = listening(); found = {}
    for p in tree(root):
        try:
            for fd in os.listdir(f"/proc/{p}/fd"):
                try:
                    tgt = os.readlink(f"/proc/{p}/fd/{fd}")
                except OSError:
                    continue
                if tgt.startswith("socket:["):
                    ino = tgt[8:-1]
                    if ino in ls:
                        found[ls[ino]] = p
        except OSError:
            pass
    return found


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--pid", type=int); ap.add_argument("--interval-ms", type=float, default=250)
    ap.add_argument("--cost", action="store_true"); ap.add_argument("--max-s", type=float, default=30)
    a = ap.parse_args()
    if a.cost:
        n = 200; t0 = time.perf_counter()
        for _ in range(n):
            ls = listening()
        t1 = time.perf_counter()
        for _ in range(n):
            ports_of(os.getppid())
        t2 = time.perf_counter()
        t3 = time.perf_counter(); subprocess.run(["ss", "-ltnpH"], capture_output=True); t4 = time.perf_counter()
        print(json.dumps({"listening_sockets_on_box": len(ls),
                          "scan_proc_net_ms": round((t1 - t0) / n * 1e3, 3),
                          "scan_plus_tree_fds_ms": round((t2 - t1) / n * 1e3, 3),
                          "ss_ltnp_ms": round((t4 - t3) * 1e3, 2)}))
        sys.exit()
    seen = set(); t_end = time.time() + a.max_s
    while time.time() < t_end and os.path.exists(f"/proc/{a.pid}"):
        for (ip, port), p in ports_of(a.pid).items():
            if (ip, port) not in seen:
                seen.add((ip, port))
                local_only = ip in ("127.0.0.1", "::1")
                print(json.dumps({"t": time.time(), "ip": ip, "port": port, "pid": p,
                                  "tailnet_direct_ok": not local_only,
                                  "link": f"http://localhost:{port}/"}), flush=True)
        time.sleep(a.interval_ms / 1000)
