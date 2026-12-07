#!/usr/bin/env python3
"""Userspace link simulator: a TCP proxy that adds one-way delay, an optional
bandwidth cap, and can take the link down. It never touches host networking.

  netsim.py --listen 7001 --target 7000 --delay-ms 10 [--rate-mbit 100] --ctl /path/ctl

Write to the ctl file to change the link (checked every 20 ms):
  "up"    normal
  "down"  blackhole: nothing passes either way, sockets stay open (Wi-Fi drop)
  "kill"  close every connection and refuse new ones (link torn down)
"""
import argparse, asyncio, os, time

ap = argparse.ArgumentParser()
ap.add_argument("--listen", type=int, required=True)
ap.add_argument("--target", type=int, required=True)
ap.add_argument("--delay-ms", type=float, default=0.0)
ap.add_argument("--rate-mbit", type=float, default=0.0)
ap.add_argument("--ctl", default="")
a = ap.parse_args()

state = "up"
up_event = None
conns = set()


async def watch_ctl():
    global state
    while True:
        s = "up"
        if a.ctl and os.path.exists(a.ctl):
            try:
                s = open(a.ctl).read().strip() or "up"
            except OSError:
                pass
        if s != state:
            state = s
            if s == "up":
                up_event.set()
            else:
                up_event.clear()
            if s == "kill":
                for w in list(conns):
                    w.transport.abort()
        await asyncio.sleep(0.02)


async def pump(reader, writer):
    """Read chunks, release each at max(arrival + delay, previous release + serialisation)."""
    q = asyncio.Queue()
    delay = a.delay_ms / 1000.0
    bps = a.rate_mbit * 1e6 / 8 if a.rate_mbit > 0 else 0

    async def rx():
        last = 0.0
        while True:
            await up_event.wait()
            data = await reader.read(65536)
            if not data:
                await q.put(None)
                return
            now = time.monotonic()
            t = now + delay
            if bps:
                t = max(t, last + len(data) / bps)
            last = t
            await q.put((t, data))

    async def tx():
        while True:
            item = await q.get()
            if item is None:
                try:
                    writer.write_eof()
                except OSError:
                    pass
                return
            t, data = item
            dt = t - time.monotonic()
            if dt > 0:
                await asyncio.sleep(dt)
            await up_event.wait()
            writer.write(data)
            await writer.drain()

    await asyncio.gather(rx(), tx(), return_exceptions=True)


async def handle(cr, cw):
    if state == "kill":
        cw.transport.abort()
        return
    try:
        ur, uw = await asyncio.open_connection("127.0.0.1", a.target)
    except OSError:
        cw.transport.abort()
        return
    for s in (cw, uw):
        sock = s.get_extra_info("socket")
        import socket
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    conns.update((cw, uw))
    try:
        await asyncio.gather(pump(cr, uw), pump(ur, cw), return_exceptions=True)
    finally:
        for w in (cw, uw):
            conns.discard(w)
            w.close()


async def main():
    global up_event
    up_event = asyncio.Event()
    up_event.set()
    srv = await asyncio.start_server(handle, "127.0.0.1", a.listen)
    asyncio.create_task(watch_ctl())
    async with srv:
        await srv.serve_forever()

asyncio.run(main())
