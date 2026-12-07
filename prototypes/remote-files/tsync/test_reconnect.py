#!/usr/bin/env python3
"""Randomised reconnect test for tsync: no edit may be lost.

Rounds of random link changes (up / blackhole / kill), client crashes (SIGKILL
and restart, sometimes with saves made while the client is dead), local saves,
and remote edits (which make conflicts when the local side also changed).

At the end, with the link up, it waits until the journal is empty and checks:
  1. both sides agree on every file;
  2. the last local save of every file exists somewhere (main file or conflict copy);
  3. every remote edit exists somewhere, unless the local side saved that file again
     after the client had pulled the remote edit (a normal overwrite, not a loss).

  test_reconnect.py [--rounds 40] [--seed 1] [--delay-ms 5]
"""
import argparse, json, os, random, shutil, signal, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS = os.path.join(HERE, "..", "tools")
ap = argparse.ArgumentParser()
ap.add_argument("--rounds", type=int, default=40); ap.add_argument("--seed", type=int, default=1)
ap.add_argument("--delay-ms", type=float, default=5); ap.add_argument("--port", type=int, default=47210)
a = ap.parse_args()
rng = random.Random(a.seed)
W = tempfile.mkdtemp(prefix="tsync-test-")
L, R, CTL = f"{W}/local", f"{W}/remote", f"{W}/ctl"
os.makedirs(L); os.makedirs(R); open(CTL, "w").write("up")
FILES = [f"src/f{i}.py" for i in range(5)]
os.makedirs(f"{R}/src")
for f in FILES:
    open(f"{R}/{f}", "w").write(f"{f} initial\n")

procs = {}
procs["serve"] = subprocess.Popen([sys.executable, f"{HERE}/tsync.py", "serve", "--root", R, "--port", str(a.port)],
                                  stdout=subprocess.DEVNULL)
procs["net"] = subprocess.Popen([sys.executable, f"{TOOLS}/netsim.py", "--listen", str(a.port + 1), "--target",
                                 str(a.port), "--delay-ms", str(a.delay_ms), "--ctl", CTL])


def start_client():
    procs["client"] = subprocess.Popen([sys.executable, f"{HERE}/tsync.py", "client", "--root", L, "--server",
                                        f"127.0.0.1:{a.port + 1}", "--eager-kb", "256"],
                                       stdout=open(f"{W}/client.log", "a"), stderr=subprocess.STDOUT)


def status():
    sys.path.insert(0, HERE)
    from tsync import ctl_call
    try:
        return ctl_call(L, {"op": "status"})
    except OSError:
        return {}


def save(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path + ".tmp", "w") as f:
        f.write(text); f.flush(); os.fsync(f.fileno())
    os.rename(path + ".tmp", path)


time.sleep(0.5); start_client()
t0 = time.time()
while not all(os.path.exists(f"{L}/{f}") for f in FILES):  # eager fetch of the small tree
    time.sleep(0.05)
    assert time.time() - t0 < 20, "initial fetch failed"
print(f"initial tree fetched in {time.time() - t0:.2f} s", flush=True)

last_local, remote_edits, save_times = {}, [], []
counts = {"local_saves": 0, "remote_edits": 0, "crashes": 0, "saves_while_client_dead": 0,
          "downs": 0, "kills": 0}
link, n = "up", 0
for rnd in range(a.rounds):
    x = rng.random()
    if x < 0.3:
        link = rng.choice(["up", "up", "down", "kill"])
        open(CTL, "w").write(link)
        if link == "down": counts["downs"] += 1
        if link == "kill": counts["kills"] += 1
    if x > 0.85:  # client crash; sometimes the editor saves while it is dead
        procs["client"].send_signal(signal.SIGKILL); procs["client"].wait(); counts["crashes"] += 1
        if rng.random() < 0.5:
            f = rng.choice(FILES); n += 1; txt = f"{f} local save {n} (client dead)\n"
            save(f"{L}/{f}", txt); last_local[f] = txt; counts["local_saves"] += 1
            counts["saves_while_client_dead"] += 1; save_times.append((f, time.time()))
        start_client()
    for _ in range(rng.randint(1, 3)):
        f = rng.choice(FILES); n += 1; txt = f"{f} local save {n}\n"
        save(f"{L}/{f}", txt); last_local[f] = txt; counts["local_saves"] += 1
        save_times.append((f, time.time()))
        time.sleep(rng.uniform(0.0, 0.3))
    if link != "up" and rng.random() < 0.3:  # someone (an agent on the remote) edits too
        f = rng.choice(FILES); n += 1; txt = f"{f} REMOTE edit {n}\n"
        save(f"{R}/{f}", txt); remote_edits.append((f, txt, time.time())); counts["remote_edits"] += 1
    time.sleep(rng.uniform(0.2, 1.5))

open(CTL, "w").write("up")
t_up = time.time()
while True:
    st = status()
    same = all(os.path.exists(f"{L}/{f}") and open(f"{L}/{f}").read() == open(f"{R}/{f}").read() for f in FILES)
    if st.get("connected") and st.get("journal") == 0 and same:
        break
    if time.time() - t_up > 60:
        print("FAIL: did not converge within 60 s", st); break
    time.sleep(0.1)
converge_s = time.time() - t_up
time.sleep(1)


def everything():
    out = []
    for root in (L, R):
        for dp, dns, fns in os.walk(root):
            dns[:] = [d for d in dns if d != ".tsync"]
            out += [open(os.path.join(dp, fn), errors="replace").read() for fn in fns]
    return out


allc = everything()
lost_local = [f for f, t in last_local.items() if t not in allc]
log = open(f"{L}/.tsync/events.log").read()
pulls = []
for ln in log.splitlines():
    parts = ln.split()
    if len(parts) >= 3 and parts[1] == "pulled":
        pulls.append((parts[2], float(parts[0])))


def replaced_legitimately(f, t_edit):
    """The client pulled f after the remote edit, and a local save to f came after that pull
    (the editor would have shown the remote edit before this save), or the remote side itself
    wrote f again later (same-side overwrite)."""
    if any(rf == f and rt > t_edit for rf, _, rt in remote_edits):
        return True
    for pf, tp in pulls:
        if pf == f and tp > t_edit and any(sf == f and ts > tp for sf, ts in save_times):
            return True
    return False


lost_remote = [(f, t) for f, t, te in remote_edits if t not in allc and not replaced_legitimately(f, te)]
replaced = sum(1 for f, t, te in remote_edits if t not in allc) - len(lost_remote)
conflicts = log.count("CONFLICT")
agree = all(open(f"{L}/{f}").read() == open(f"{R}/{f}").read() for f in FILES)
res = dict(counts, seed=a.seed, rounds=a.rounds, converged_s_after_up=round(converge_s, 2), sides_agree=agree,
           conflicts_kept_as_copies=conflicts, lost_last_local_saves=len(lost_local),
           remote_edits_replaced_by_later_save=replaced, lost_remote_edits=len(lost_remote))
print(json.dumps(res), flush=True)
if lost_remote:
    print("LOST remote edits:", lost_remote)
for p in procs.values():
    p.kill()
ok = agree and not lost_local and not lost_remote
if ok:
    shutil.rmtree(W)
else:
    print("kept work dir", W)
sys.exit(0 if ok else 1)
