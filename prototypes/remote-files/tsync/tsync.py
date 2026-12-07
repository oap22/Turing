#!/usr/bin/env python3
"""tsync: a tiny turingd-style file view with local copies (option c prototype).

The remote side (the `turingd` role) serves a directory. The local side keeps
real files in a local folder, so any editor opens and saves them at local-disk
speed. Saves go into an on-disk journal first and are pushed when the link is
up, so a dropped link never loses an edit. A file that changed on both sides
is never overwritten: the losing version is kept as NAME.conflict-<time>.

  tsync.py serve  --root REMOTE_DIR --port 47200
  tsync.py client --root LOCAL_DIR  --server 127.0.0.1:47200 [--eager-kb 256]
  tsync.py open   --root LOCAL_DIR  PATH        # lazy fetch, prints the local path
  tsync.py status --root LOCAL_DIR

Prototype limits (said plainly): no deletes or renames are synced, polling
instead of inotify/FSEvents, no auth or TLS (Tailscale would carry it), whole
files are sent (no rsync-style deltas).
"""
import argparse, asyncio, fnmatch, hashlib, json, os, struct, sys, time

IGNORE = ["*.tmp", "*.swp", "*.swx", "*~", ".#*", "4913", "*.conflict-*"]


def sha(b):
    return hashlib.sha256(b).hexdigest()


def ignored(rel):
    name = os.path.basename(rel)
    return rel.startswith(".tsync") or any(fnmatch.fnmatch(name, g) for g in IGNORE)


def atomic_write(path, data):
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    tmp = f"{path}.tsync-tmp"
    with open(tmp, "wb") as f:
        f.write(data); f.flush(); os.fsync(f.fileno())
    os.rename(tmp, path)


def walk(root):
    for dp, dns, fns in os.walk(root):
        dns[:] = [d for d in dns if not d.startswith(".")]
        for fn in fns:
            rel = os.path.relpath(os.path.join(dp, fn), root)
            if not ignored(rel) and not fn.endswith(".tsync-tmp"):
                yield rel


# ---------- framing: 4-byte header length, JSON header, optional body of n bytes ----------
async def send(w, hdr, body=b""):
    if body:
        hdr = dict(hdr, n=len(body))
    h = json.dumps(hdr).encode()
    w.write(struct.pack("!I", len(h)) + h + body)
    await w.drain()


async def recv(r):
    (n,) = struct.unpack("!I", await r.readexactly(4))
    hdr = json.loads(await r.readexactly(n))
    body = await r.readexactly(hdr["n"]) if hdr.get("n") else b""
    return hdr, body


# ================================ server (turingd role) ================================
class Server:
    def __init__(self, root):
        self.root = os.path.abspath(root)
        self.cache = {}  # rel -> (mtime_ns, size, hash)

    def p(self, rel):
        full = os.path.abspath(os.path.join(self.root, rel))
        if not full.startswith(self.root + os.sep):
            raise ValueError("path escapes root")
        return full

    def hash_of(self, rel):
        try:
            st = os.stat(self.p(rel))
        except FileNotFoundError:
            return None
        c = self.cache.get(rel)
        if c and c[0] == st.st_mtime_ns and c[1] == st.st_size:
            return c[2]
        h = sha(open(self.p(rel), "rb").read())
        self.cache[rel] = (st.st_mtime_ns, st.st_size, h)
        return h

    async def handle(self, r, w):
        watched, lock = {}, asyncio.Lock()

        async def reply(hdr, body=b""):
            async with lock:
                await send(w, hdr, body)

        async def watcher():  # push 'changed' for files this client holds
            while True:
                await asyncio.sleep(0.1)
                for rel, h in list(watched.items()):
                    nh = await asyncio.to_thread(self.hash_of, rel)
                    if nh != h and nh is not None:
                        watched[rel] = nh
                        await reply({"ev": "changed", "p": rel, "h": nh})

        wt = asyncio.create_task(watcher())
        try:
            while True:
                hdr, body = await recv(r)
                op, rid = hdr["op"], hdr.get("id")
                if op == "ping":
                    await reply({"id": rid, "ok": True})
                elif op == "ls":
                    out = []
                    for rel in walk(self.root):
                        st = os.stat(self.p(rel)); out.append([rel, st.st_size])
                    await reply({"id": rid, "ls": out})
                elif op == "hashes":
                    await reply({"id": rid, "h": {rel: self.hash_of(rel) for rel in hdr["ps"]}})
                    for rel in hdr["ps"]:
                        watched[rel] = self.hash_of(rel)
                elif op == "get":
                    rel = hdr["p"]
                    data = await asyncio.to_thread(lambda: open(self.p(rel), "rb").read())
                    h = sha(data); watched[rel] = h
                    await reply({"id": rid, "h": h}, data)
                elif op == "put":
                    rel, base = hdr["p"], hdr.get("base")
                    cur = self.hash_of(rel)
                    if cur is not None and cur != base and cur != sha(body):
                        # both sides changed: keep the incoming bytes beside the file, overwrite nothing
                        side = f"{rel}.conflict-{time.strftime('%Y%m%d-%H%M%S')}-local"
                        await asyncio.to_thread(atomic_write, self.p(side), body)
                        await reply({"id": rid, "conflict": True, "saved_as": side, "h": cur})
                    else:
                        await asyncio.to_thread(atomic_write, self.p(rel), body)
                        h = sha(body); watched[rel] = h
                        await reply({"id": rid, "ok": True, "h": h})
        except (asyncio.IncompleteReadError, ConnectionError, OSError):
            pass
        finally:
            wt.cancel(); w.close()

    async def run(self, port, host):
        srv = await asyncio.start_server(self.handle, host, port)
        print(f"tsync serve {self.root} on {host}:{port}", flush=True)
        async with srv:
            await srv.serve_forever()


# ================================ client (laptop side) ================================
class Client:
    def __init__(self, root, server, eager_kb):
        self.root = os.path.abspath(root)
        self.sd = os.path.join(self.root, ".tsync")
        self.jd = os.path.join(self.sd, "journal")
        os.makedirs(self.jd, exist_ok=True)
        self.server, self.eager = server, eager_kb * 1024
        self.base = self.load()          # rel -> hash both sides agreed on last
        self.seen = {}                    # rel -> (mtime_ns, size, ino) last scanned
        self.w = None; self.pending = {}; self.rid = 0; self.lock = asyncio.Lock()
        self.kick = asyncio.Event(); self.connected = asyncio.Event()
        self.queued = {}
        self.log = open(os.path.join(self.sd, "events.log"), "a", buffering=1)

    # ----- persistent state -----
    def load(self):
        try:
            return json.load(open(os.path.join(self.sd, "base.json")))
        except (OSError, ValueError):
            return {}

    def save_state(self):
        p = os.path.join(self.sd, "base.json")
        atomic_write(p, json.dumps(self.base).encode())

    def note(self, msg):
        self.log.write(f"{time.time():.3f} {msg}\n")

    def L(self, rel):
        return os.path.join(self.root, rel)

    # ----- journal: every distinct save is fsynced here before anything else -----
    def journal_add(self, rel, data):
        seq = time.time_ns()
        stem = os.path.join(self.jd, f"{seq}")
        with open(stem + ".blob", "wb") as f:
            f.write(data); f.flush(); os.fsync(f.fileno())
        atomic_write(stem + ".json", json.dumps({"p": rel, "h": sha(data), "base": self.base.get(rel)}).encode())
        self.kick.set()

    def journal(self):
        out = []
        for fn in sorted(os.listdir(self.jd)):
            if fn.endswith(".json"):
                try:
                    e = json.load(open(os.path.join(self.jd, fn)))
                except ValueError:
                    continue  # torn write from a crash; its blob is still on disk
                e["stem"] = os.path.join(self.jd, fn[:-5]); out.append(e)
        return out

    # ----- rpc -----
    async def call(self, hdr, body=b""):
        if not self.connected.is_set():
            raise ConnectionError("offline")
        self.rid += 1; rid = self.rid
        fut = asyncio.get_running_loop().create_future(); self.pending[rid] = fut
        async with self.lock:
            await send(self.w, dict(hdr, id=rid), body)
        return await asyncio.wait_for(fut, 120)

    async def reader(self, r):
        while True:
            hdr, body = await recv(r)
            if "ev" in hdr:
                asyncio.create_task(self.remote_changed(hdr["p"], hdr["h"]))
            elif hdr.get("id") in self.pending:
                self.pending.pop(hdr["id"]).set_result((hdr, body))

    async def heartbeat(self):
        """Ping on a separate connection, so a 50 MB transfer on the main one never delays it.
        (A first version pinged on the data connection: a big put starved the ping, the
        client declared the link dead, reconnected and retried forever. Measured, then fixed.)"""
        host, port = self.server.rsplit(":", 1)
        r, w = await asyncio.wait_for(asyncio.open_connection(host, int(port)), 3)
        try:
            while True:
                await asyncio.sleep(1)
                await send(w, {"op": "ping", "id": 0})
                await asyncio.wait_for(recv(r), 3)  # 3 s silence = link is gone
        finally:
            w.close()

    async def connection(self):
        backoff = 0.1
        while True:
            try:
                host, port = self.server.rsplit(":", 1)
                r, self.w = await asyncio.wait_for(asyncio.open_connection(host, int(port)), 3)
                await send(self.w, {"op": "ping", "id": 0})
                await asyncio.wait_for(recv(r), 3)  # only a real answer counts as connected
                self.connected.set(); backoff = 0.1
                self.note("connected")
                rd = asyncio.create_task(self.reader(r)); hb = asyncio.create_task(self.heartbeat())
                asyncio.create_task(self.resync())
                self.kick.set()
                done, _ = await asyncio.wait({rd, hb}, return_when=asyncio.FIRST_EXCEPTION)
                for t in (rd, hb):
                    t.cancel()
            except (OSError, asyncio.TimeoutError, asyncio.IncompleteReadError, ConnectionError):
                pass
            if self.connected.is_set():
                self.note("disconnected")
            self.connected.clear()
            for f in self.pending.values():
                if not f.done():
                    f.set_exception(ConnectionError("link lost"))
            self.pending.clear()
            if self.w:
                self.w.close()
            await asyncio.sleep(backoff); backoff = min(backoff * 2, 1.0)

    async def resync(self):
        """After (re)connect: eager-fetch small files, and pull remote changes to clean files."""
        try:
            if self.eager:
                hdr, _ = await self.call({"op": "ls"})
                for rel, size in hdr["ls"]:
                    if size <= self.eager and rel not in self.base:
                        await self.fetch(rel)
            hdr, _ = await self.call({"op": "hashes", "ps": list(self.base)})
            for rel, h in hdr["h"].items():
                if h and h != self.base.get(rel):
                    await self.remote_changed(rel, h)
        except (ConnectionError, asyncio.TimeoutError):
            pass

    # ----- moving bytes -----
    def install(self, rel, data, h, safe):
        """Replace the local copy with remote bytes, but only if what is on disk right now is a
        version that is already safe elsewhere (hash in `safe`). The check runs just before the
        rename, so a save that lands while we fetched is journaled instead of overwritten.
        (A first version checked before the download; the randomised test caught it losing a save.)"""
        local = self.L(rel)
        tmp = f"{local}.tsync-tmp"
        os.makedirs(os.path.dirname(local) or ".", exist_ok=True)
        with open(tmp, "wb") as f:
            f.write(data); f.flush(); os.fsync(f.fileno())
        try:
            cur = open(local, "rb").read()
        except FileNotFoundError:
            cur = None
        if cur is not None and sha(cur) not in safe and sha(cur) != h:
            os.unlink(tmp)
            if self.queued.get(rel) != sha(cur):
                self.journal_add(rel, cur); self.queued[rel] = sha(cur)
            return False
        os.rename(tmp, local)  # tiny window between the check and here; see NOTE.md
        self.base[rel] = h; self.save_state()
        st = os.stat(local); self.seen[rel] = (st.st_mtime_ns, st.st_size, st.st_ino)
        return True

    async def fetch(self, rel):
        hdr, data = await self.call({"op": "get", "p": rel})
        return self.install(rel, data, hdr["h"], {self.base.get(rel)})

    async def remote_changed(self, rel, h):
        if self.base.get(rel) == h:
            return
        try:
            if await self.fetch(rel):
                self.note(f"pulled {rel}")
        except (ConnectionError, asyncio.TimeoutError, FileNotFoundError):
            pass

    async def pusher(self):
        while True:
            await self.kick.wait(); self.kick.clear()
            await self.connected.wait()
            latest = {}
            for e in self.journal():
                latest.setdefault(e["p"], []).append(e)
            for rel, es in latest.items():
                e = es[-1]
                try:
                    blob = open(e["stem"] + ".blob", "rb").read()
                    hdr, _ = await self.call({"op": "put", "p": rel, "base": self.base.get(rel)}, blob)
                except (ConnectionError, asyncio.TimeoutError):
                    self.kick.set(); break
                if hdr.get("conflict"):
                    # our bytes are safe on the remote as saved_as; mirror that file locally too,
                    # then take the remote version so both sides agree again
                    await asyncio.to_thread(atomic_write, self.L(hdr["saved_as"]), blob)
                    self.note(f"CONFLICT {rel}: your version kept as {hdr['saved_as']}")
                    self.base[rel] = None
                    await self.fetch_force(rel, sha(blob))
                else:
                    self.base[rel] = hdr["h"]; self.save_state(); self.note(f"pushed {rel}")
                for x in es:  # drop this save and every older one for the file
                    for ext in (".json", ".blob"):
                        try:
                            os.unlink(x["stem"] + ext)
                        except FileNotFoundError:
                            pass

    async def fetch_force(self, rel, pushed_hash):
        hdr, data = await self.call({"op": "get", "p": rel})
        if self.install(rel, data, hdr["h"], {pushed_hash}):
            self.note(f"pulled {rel} after conflict")
        # else: a newer local save exists; base stays unknown, so its push conflicts too and
        # the remote edit is never overwritten blindly

    def scan(self):
        """Find saves (poll every 100 ms; a real client uses inotify/FSEvents/ReadDirectoryChangesW)."""
        for rel in walk(self.root):
            try:
                st = os.stat(self.L(rel))
            except FileNotFoundError:
                continue
            key = (st.st_mtime_ns, st.st_size, st.st_ino)
            if self.seen.get(rel) == key:
                continue
            self.seen[rel] = key
            data = open(self.L(rel), "rb").read()
            h = sha(data)
            if h != self.base.get(rel) and h != self.queued.get(rel):
                self.journal_add(rel, data); self.queued[rel] = h
                self.note(f"saved {rel} (journaled)")

    async def watcher(self):
        self.queued = {e["p"]: e["h"] for e in self.journal()}  # newest journaled hash per file
        while True:
            await asyncio.to_thread(self.scan)
            await asyncio.sleep(0.1)

    # ----- local control socket: open / status -----
    async def ctl(self, r, w):
        try:
            cmd = json.loads(await r.readline())
            if cmd["op"] == "open":
                rel = cmd["p"]; t0 = time.perf_counter()
                cached = os.path.exists(self.L(rel)) and rel in self.base
                if self.connected.is_set():
                    try:
                        if not cached:
                            await self.fetch(rel)
                        res = {"ok": True, "path": self.L(rel), "fetched": not cached}
                    except (ConnectionError, asyncio.TimeoutError) as e:
                        res = {"ok": cached, "path": self.L(rel), "offline": True}
                else:
                    res = {"ok": cached, "path": self.L(rel), "offline": True,
                           "err": None if cached else "offline and not cached yet"}
                res["ms"] = round((time.perf_counter() - t0) * 1e3, 2)
            else:
                res = {"connected": self.connected.is_set(), "journal": len(self.journal()),
                       "files": len(self.base)}
            w.write((json.dumps(res) + "\n").encode()); await w.drain()
        finally:
            w.close()

    async def run(self):
        sock = os.path.join(self.sd, "ctl.sock")
        if os.path.exists(sock):
            os.unlink(sock)
        srv = await asyncio.start_unix_server(self.ctl, sock)
        print(f"tsync client {self.root} <-> {self.server}; journal has {len(self.journal())} saves", flush=True)
        await asyncio.gather(self.connection(), self.watcher(), self.pusher(), srv.serve_forever())


def ctl_call(root, msg):
    import socket
    s = socket.socket(socket.AF_UNIX)
    s.connect(os.path.join(os.path.abspath(root), ".tsync", "ctl.sock"))
    s.sendall((json.dumps(msg) + "\n").encode())
    out = b""
    while not out.endswith(b"\n"):
        x = s.recv(65536)
        if not x:
            break
        out += x
    return json.loads(out)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    sp = ap.add_subparsers(dest="cmd", required=True)
    a1 = sp.add_parser("serve"); a1.add_argument("--root", required=True); a1.add_argument("--port", type=int, default=47200)
    a1.add_argument("--host", default="127.0.0.1")
    a2 = sp.add_parser("client"); a2.add_argument("--root", required=True); a2.add_argument("--server", required=True)
    a2.add_argument("--eager-kb", type=int, default=0)
    a3 = sp.add_parser("open"); a3.add_argument("--root", required=True); a3.add_argument("path")
    a4 = sp.add_parser("status"); a4.add_argument("--root", required=True)
    a = ap.parse_args()
    if a.cmd == "serve":
        asyncio.run(Server(a.root).run(a.port, a.host))
    elif a.cmd == "client":
        asyncio.run(Client(a.root, a.server, a.eager_kb).run())
    elif a.cmd == "open":
        print(json.dumps(ctl_call(a.root, {"op": "open", "p": a.path})))
    else:
        print(json.dumps(ctl_call(a.root, {"op": "status"})))
