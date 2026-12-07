#!/usr/bin/env python3
"""Disconnect behaviour of a sync-based view (local copies). Drives netsim's ctl.

1 offline edits: link down, 10 saves over 2 files, 15 s down, then killed 2 s,
  then up. Reports save time while offline and time from link-up until the
  remote holds the last save of each file.
2 conflict: link down, the same file is edited locally and on the remote, then
  up. Reports what each side holds and whether either edit was lost (an edit is
  lost if its bytes are in no file on either side).
"""
import argparse, json, os, time

ap = argparse.ArgumentParser()
ap.add_argument("--local", required=True); ap.add_argument("--remote", required=True)
ap.add_argument("--ctl", required=True); ap.add_argument("--label", default="")
ap.add_argument("--settle", type=float, default=20)
a = ap.parse_args()
ctl = lambda s: open(a.ctl, "w").write(s)


def save(p, data):
    t0 = time.perf_counter()
    with open(p + ".tmp", "wb") as f:
        f.write(data); f.flush(); os.fsync(f.fileno())
    os.rename(p + ".tmp", p)
    return (time.perf_counter() - t0) * 1e3


def read(p):
    try:
        return open(p, "rb").read()
    except OSError:
        return None


def wait(pred, timeout):
    t0 = time.monotonic()
    while time.monotonic() - t0 < timeout:
        if pred():
            return round(time.monotonic() - t0, 3)
        time.sleep(0.01)
    return None


def anywhere(data):
    for root in (a.local, a.remote):
        for dp, _, fs in os.walk(root):
            if "/." in dp:
                continue
            for f in fs:
                if read(os.path.join(dp, f)) == data:
                    return True
    return False


tag = f"d{int(time.time())%10**6}"
L = lambda f: os.path.join(a.local, f); R = lambda f: os.path.join(a.remote, f)
files = [f"{tag}_x.py", f"{tag}_y.py"]
ctl("up")
for f in files:
    save(L(f), b"v0\n")
assert wait(lambda: all(read(R(f)) == b"v0\n" for f in files), 30) is not None, "initial sync failed"
time.sleep(3)  # let the tool commit the sync before the link drops

ctl("down"); time.sleep(0.5)
saves, last = [], {}
for i in range(10):
    f = files[i % 2]; d = f"edit {i} made offline\n".encode()
    saves.append(save(L(f), d)); last[f] = d; time.sleep(0.2)
time.sleep(15)
on_remote_while_down = sum(read(R(f)) == last[f] for f in files)
ctl("kill"); time.sleep(2); ctl("up")
t = wait(lambda: all(read(R(f)) == last[f] for f in files), 60)
r1 = {"label": a.label, "test": "offline_edits", "saves": 10, "save_ms_max": round(max(saves), 2),
      "save_ms_median": round(sorted(saves)[5], 2), "on_remote_while_down": on_remote_while_down,
      "remote_caught_up_s_after_up": t, "lost_edits": sum(not anywhere(last[f]) for f in files)}
print(json.dumps(r1), flush=True)

c = f"{tag}_c.py"
save(L(c), b"base\n"); wait(lambda: read(R(c)) == b"base\n", 30); time.sleep(1)
ctl("down"); time.sleep(0.5)
save(L(c), b"LOCAL edit\n"); save(R(c), b"REMOTE edit\n")
time.sleep(3); ctl("kill"); time.sleep(1); ctl("up")
time.sleep(a.settle)
r2 = {"label": a.label, "test": "conflict", "local_holds": (read(L(c)) or b"").decode().strip(),
      "remote_holds": (read(R(c)) or b"").decode().strip(),
      "local_edit_lost": not anywhere(b"LOCAL edit\n"), "remote_edit_lost": not anywhere(b"REMOTE edit\n"),
      "extra_files": sorted(set(os.listdir(a.local) + os.listdir(a.remote)) - {c} - set(files) - {".tsync"})[:6]}
print(json.dumps(r2), flush=True)
