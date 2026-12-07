#!/usr/bin/env python3
"""Serve a stdio program over TCP: each connection gets its own child whose
stdin/stdout are the socket. Used to run sftp-server (for sshfs -o directport)
without an sshd. No encryption, loopback only.

  stdio_bridge.py --port 7000 --cwd /remote/root -- /usr/lib/openssh/sftp-server
"""
import argparse, os, socket, subprocess, sys, threading

ap = argparse.ArgumentParser()
ap.add_argument("--port", type=int, required=True)
ap.add_argument("--cwd", default=".")
ap.add_argument("cmd", nargs=argparse.REMAINDER)
a = ap.parse_args()
cmd = a.cmd[1:] if a.cmd and a.cmd[0] == "--" else a.cmd

s = socket.socket()
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", a.port))
s.listen(16)
while True:
    c, _ = s.accept()
    c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    subprocess.Popen(cmd, stdin=c.fileno(), stdout=c.fileno(), cwd=a.cwd)
    c.close()
