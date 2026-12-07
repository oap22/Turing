# Remote files and ports: measured comparison (H1, checkpoint 0.8)

Goal: remote files open in Owen's own editor and save as if local. Ports a run opens show up as local links. A dropped link never loses an edit.

**How I measured.** Everything ran on Cthulhu (WSL2, aarch64) over loopback. A small userspace proxy (`tools/netsim.py`) added delay, a 100 Mbit/s cap, and could cut the link. Host networking, sshd and Tailscale were not touched. Three links: **0 ms** (loopback), **10 ms RTT** (same city), **80 ms RTT** (far away). Medians of 5 tries (mutagen: 3). Other agents were building at the same time, so small numbers are noisy. Exact commands and outputs are in `RESULTS.md`.

## Files: the numbers (median ms; RTT 0 / 10 / 80 ms)

| | (a) sshfs 3.7.3 | (b) editor remote (VS Code, Zed) | (c1) mutagen 0.18.1 | (c2) tsync prototype |
|---|---|---|---|---|
| Open 4 KB, first time | 4 / 39 / 257 | not measured | not needed: already local | 11 / 26 / 99 (lazy fetch), then 0.02 |
| Open 50 MB, first time | 309 / 4358 / **18 380** | not measured | not needed: already local | 348 / 4537 / 4574, then ~45 |
| Save 4 KB (time the editor waits) | 13 / 83 / **510** | not measured | – / 19 / 8 (local disk) | 7 / 7 / 15 (local disk) |
| Save 50 MB (time the editor waits) | 164 / 4339 / 4935 | not measured | – / 59 / 56 | 46 / 57 / 48 |
| Save reaches the remote, 4 KB | at once (the save waited) | not measured | – / 85 / 341 | 39 / 119 / 144 |
| Save reaches the remote, 50 MB | at once | not measured | – / 4390 / 4628 | 541 / 4739 / 4765 |
| Remote change shows locally, 4 KB | on next read | not measured | – / 72 / 297 | 83 / 104 / 196 |
| Works with any editor | yes | **no**, one editor each | yes | yes |

For scale, a local-disk save on this box takes about 4 ms. At 100 Mbit/s, 50 MB can't move faster than ~4.2 s, so (c) is near the limit and sshfs is not: at 80 ms its reads crawl (about 2.3 MB/s).

## Files: what happens when the link drops (measured unless marked)

- **(a) sshfs.** The editor's save **hangs** while the link is down. A 5 s blip: the save returned after 5.1 s and worked. A real drop (the connection dies after 10 s): the save failed with an I/O error, and the edit was **not** on the remote. With `-o reconnect`, the next save worked. Without it, the mount vanished. The next save then said "ok" but wrote into the **empty local folder** under it, so the edit was silently not on the remote.
- **(b) VS Code Remote-SSH / Zed remote** (from their docs, not measured). Unsaved edits stay in the local window, and the editor reconnects by itself. How a save behaves during the gap is unknown. Each editor only works with its own server.
- **(c1) mutagen** (`two-way-safe`). Saves stay local (8 ms) while offline. The remote caught up **13.2 s** after the link came back (retry backoff). A real conflict keeps both versions, but that file **stops syncing** until you fix it by hand. Once, the link dropped half a second after a sync. Two files were then marked as conflicts though only one side had changed them.
- **(c2) tsync prototype** (`tsync/`, Python, about 450 lines). Every save goes to an on-disk journal first. Saves stay local (5 ms) while offline. The remote caught up **0.6 s** after the link came back. On a conflict, the remote version stays as the file. Your version is kept beside it as `NAME.conflict-<time>-local`, on both sides. Nothing blocks. The randomised test ran 10 seeds of 40 rounds each. It mixed blackholes, killed connections, `kill -9` of the client (sometimes saving while it was dead) and remote edits. Result: **0 edits lost** (820 saves, 69 remote edits, 84 client crashes, 65 conflicts; see RESULTS.md). The test caught two real bugs in my first version, and both are fixed:
  - a 50 MB transfer delayed the heartbeat, so the client reconnected forever;
  - a save that landed during a fetch was overwritten.

## Ports

| | ssh -L | turingd tunnel | Tailscale direct (bind to the tailnet IP) |
|---|---|---|---|
| Works for servers on 127.0.0.1 | yes | yes | **no** |
| Needs | sshd and a port known in advance | nothing extra | the run binding 0.0.0.0 or the tailnet IP |
| Extra latency (measured, 10 ms RTT) | ~1 RTT (from docs) | 12.7 ms vs 1.3 ms direct per HTTP GET | none |
| Survives a dropped link | no, ssh must restart | reconnects with turingd | yes |

TensorBoard and Jupyter bind to localhost by default (from their docs). All 15 servers in my test bound to 127.0.0.1, so Tailscale direct could not have reached any of them.

**Detection** (measured). `ports/portwatch.py` polls `/proc/net/tcp{,6}` for listening sockets and matches them to the run's process tree. From bind to detection, at poll intervals of 100 / 250 / 1000 ms: median 54 / 115 / 777 ms. One scan takes 5.9 ms in Python, and `ss -ltnp` takes 22.5 ms. A Rust scan, or netlink `sock_diag` (what `ss` uses), should cost less, but I haven't measured it. Jupyter's link needs its token, so turingd should also read the run's log for `http://…?token=` URLs.

## Recommendation

**Files: (c), a turingd-served sync with real local copies.** It is the only option where saves never wait on the network. It works with any editor and survives drops without losing anything. The design, as the prototype does it:
- eager sync for small files (source, configs);
- lazy fetch on open for big files (checkpoints, logs);
- a fsynced journal for saves;
- conflict copies, never overwrites;
- a heartbeat on its own stream.

For `turingd`, rebuild it in Rust with inotify, FSEvents and ReadDirectoryChangesW (not polling), plus rsync-style deltas for big files. Mutagen is a good stopgap if we want something tomorrow, but it reconnects slowly and blocks a file on conflict.

**One trade-off to discuss.** A local copy means a local language server, which can't see the Python env on Cthulhu (`~/venvs/ml`). For long coding sessions, Zed remote (b) would still give the better feel. (b) can sit beside (c), not replace it.

**Ports: a turingd tunnel by default.** Detect ports by polling `/proc/net` every 250 ms. Use the same local port number when it's free. Show the link (with the token from the log). When a server already binds 0.0.0.0 or the tailnet IP, link straight to it over Tailscale and skip the hop.

**Unknown:**
- VS Code and Zed remote latency and save-while-offline behaviour (they need an sshd and a GUI);
- ssh crypto cost (my sshfs ran plain sftp over TCP);
- real Wi-Fi loss patterns;
- whether a WSL port is reachable on Cthulhu's tailnet IP at all (it depends on where Tailscale runs, and I didn't touch it).

## How to try the leading option (on Cthulhu, loopback; for the laptop, add `--host <tailnet IP>` to serve. It has no auth yet.)

```
python3 prototypes/remote-files/tsync/tsync.py serve --root ~/scratch/remote-demo --port 47200 &
python3 prototypes/remote-files/tsync/tsync.py client --root ~/scratch/view --server 127.0.0.1:47200 --eager-kb 256 &
$EDITOR ~/scratch/view/<file>   # save, edit ~/scratch/remote-demo too; big files: tsync.py open --root ~/scratch/view <file>
```
