#!/usr/bin/env python3
"""Disconnect behaviour of a mounted view. Drives netsim's ctl file.

Case A (blip): link down 5 s during a save, then up.
Case B (drop): link down 10 s during a save, then the connection is killed
               (what ssh does after its keepalives fail), then up again.
For each case: when the save returned, what it returned, what the remote holds,
and whether a save after the link is back works.
"""
import argparse, json, os, threading, time

ap = argparse.ArgumentParser()
ap.add_argument("--view", required=True)
ap.add_argument("--remote", required=True)
ap.add_argument("--ctl", required=True)
ap.add_argument("--label", default="")
a = ap.parse_args()


def ctl(s):
    open(a.ctl, "w").write(s)


def save(path, data, box):
    t0 = time.monotonic()
    try:
        tmp = path + ".tmp"
        with open(tmp, "wb") as f:
            f.write(data); f.flush(); os.fsync(f.fileno())
        os.rename(tmp, path)
        box["result"] = "ok"
    except OSError as e:
        box["result"] = f"error: {e.strerror} (errno {e.errno})"
    box["returned_after_s"] = round(time.monotonic() - t0, 2)


def remote_has(name, data):
    try:
        return open(os.path.join(a.remote, name), "rb").read() == data
    except OSError:
        return False


def case(name, down_s, kill):
    fn = f"dc_{name}.txt"
    p = os.path.join(a.view, fn)
    ctl("up"); time.sleep(0.5)
    box0 = {}; save(p, b"v1\n", box0)
    ctl("down"); time.sleep(0.3)
    box = {}
    th = threading.Thread(target=save, args=(p, b"v2 edit made while offline\n", box), daemon=True)
    th.start()
    time.sleep(down_s)
    r = {"label": a.label, "case": name, "link_down_s": down_s, "blocked_while_down": th.is_alive()}
    if kill:
        ctl("kill"); time.sleep(2)
    ctl("up")
    th.join(timeout=30)
    r["offline_save"] = box.get("result", "still blocked 30 s after link up")
    r["offline_save_returned_after_s"] = box.get("returned_after_s")
    r["offline_edit_on_remote"] = remote_has(fn, b"v2 edit made while offline\n")
    time.sleep(1)
    box3 = {}
    t = threading.Thread(target=save, args=(p, b"v3\n", box3), daemon=True); t.start(); t.join(20)
    r["next_save_after_up"] = box3.get("result", "blocked > 20 s")
    r["next_save_on_remote"] = remote_has(fn, b"v3\n")
    print(json.dumps(r), flush=True)


case("blip", 5, False)
case("drop", 10, True)
