#!/usr/bin/env python3
"""Tiny remote-shell server so tools that want `ssh host cmd` (mutagen) can run
through netsim without an sshd. Loopback only, no auth, test use only.
Frames: 1 byte channel, 4 byte length, data. Client->server: 0 stdin (len 0 = EOF).
Server->client: 1 stdout, 2 stderr, 3 exit code (4 bytes).
First frame from client: channel 9, the command (UTF-8)."""
import os, socket, struct, subprocess, sys, threading

PORT = int(sys.argv[1]); RHOME = sys.argv[2]


def recv_exact(c, n):
    b = b""
    while len(b) < n:
        x = c.recv(n - len(b))
        if not x:
            raise EOFError
        b += x
    return b


def serve(c):
    lock = threading.Lock()

    def send(ch, data):
        with lock:
            c.sendall(struct.pack("!BI", ch, len(data)) + data)
    ch, n = struct.unpack("!BI", recv_exact(c, 5))
    cmd = recv_exact(c, n).decode()
    env = dict(os.environ, HOME=RHOME)
    p = subprocess.Popen(["sh", "-c", cmd], cwd=RHOME, env=env, stdin=subprocess.PIPE,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    def out(stream, chan):
        while True:
            d = os.read(stream.fileno(), 65536)
            if not d:
                return
            send(chan, d)
    ts = [threading.Thread(target=out, args=(p.stdout, 1)), threading.Thread(target=out, args=(p.stderr, 2))]
    for t in ts: t.start()

    def inp():
        try:
            while True:
                ch, n = struct.unpack("!BI", recv_exact(c, 5))
                if n == 0:
                    p.stdin.close(); return
                p.stdin.write(recv_exact(c, n)); p.stdin.flush()
        except (EOFError, OSError, BrokenPipeError):
            p.kill()
    threading.Thread(target=inp, daemon=True).start()
    for t in ts: t.join()
    rc = p.wait()
    try:
        send(3, struct.pack("!i", rc)); c.shutdown(socket.SHUT_WR)
    except OSError:
        pass


s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", PORT)); s.listen(16)
while True:
    c, _ = s.accept(); c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    threading.Thread(target=serve, args=(c,), daemon=True).start()
