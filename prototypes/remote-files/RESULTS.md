# Remote files and ports: results (checkpoint 0.8)

Run on Cthulhu (WSL2 Ubuntu 24.04, aarch64), 7 Dec 2026, overnight while other agents built UI prototypes (load average 5 to 7), so small numbers are noisy.
All in `prototypes/remote-files/`. The note with the comparison and recommendation is `NOTE.md`.

## What is here

| Path | What |
|---|---|
| `tools/netsim.py` | userspace TCP proxy: one-way delay, bandwidth cap, and a ctl file (`up` / `down` = blackhole / `kill` = close all). No host network changes. |
| `tools/stdio_bridge.py` | serves `sftp-server` over TCP so `sshfs -o directport` works without an sshd |
| `tools/rshd.py`, `tools/fakessh/{ssh,scp}` | a fake ssh so mutagen can run through netsim without an sshd |
| `tools/fsbench.py`, `tools/bench_sshfs.sh` | open/save timings on a mounted view |
| `tools/propbench.py` | save time + propagation time for sync tools |
| `tools/disconnect_fs.py`, `tools/disconnect_sync.py` | disconnect behaviour of a mount / a sync tool |
| `tools/bench_tsync.sh` | all tsync measurements |
| `tsync/tsync.py` | option (c) prototype: serve / client / open / status |
| `tsync/openbench.py` | lazy-open timings |
| `tsync/test_reconnect.py` | randomised reconnect test: no edit may be lost |
| `ports/portwatch.py`, `ports/bench_ports.sh` | listening-port detection for a run's process tree |

## Method and limits

- Links: one-way delay 0 / 5 / 40 ms (RTT 0 / 10 / 80 ms); cap none / 100 / 100 Mbit/s. TCP windows are not modelled (the proxy buffers freely), which flatters every option equally.
- "save" is what editors do: write `NAME.tmp`, fsync, rename over `NAME`. "open" reads the whole file.
- Netem inside a private user+net namespace also works (`unshare -rn` then `tc qdisc add dev lo root netem delay 10ms` gave ping RTT 20.2 ms), but a FUSE mount across namespaces is awkward, so I used the userspace proxy for everything.
- **Not installed / not measured:** sshd (not installed, and the rules say not to touch SSH), so no real ssh crypto, no ssh -L, no VS Code Remote-SSH or Zed remote. sshfs and sftp-server came from `apt-get download` + `dpkg -x` (user level, no root). Mutagen 0.18.1 from its GitHub release (SHA256 checked).
- Mutagen agent install through the fake ssh failed once (the agent's `install` step left nothing; cause unknown, probably my fake ssh). I ran `HOME=<fake remote home> ./mutagen-agent install` by hand, then sessions worked.

## Commands and outputs

### Baseline: local disk
```
python3 tools/fsbench.py --view $S/localdir --remote $S/localdir --label local-disk
{"label": "local-disk", "op": "open", "size": "4KB", "median_ms": 0.02, "trials_ms": [0.01, 0.01, 0.02, 0.02, 0.02]}
{"label": "local-disk", "op": "save", "size": "4KB", "median_ms": 3.83, "trials_ms": [7.3, 7.21, 3.83, 3.03, 3.39]}
{"label": "local-disk", "op": "open", "size": "50MB", "median_ms": 45.21, "trials_ms": [52.6, 45.21, 33.26, 39.69, 49.85]}
{"label": "local-disk", "op": "save", "size": "50MB", "median_ms": 76.7, "trials_ms": [104.93, 76.7, 65.38, 44.7, 93.87]}
```

### (a) sshfs 3.7.3 (sftp over TCP via netsim, no ssh crypto)
```
cd $S && apt-get download sshfs openssh-sftp-server && for f in *.deb; do dpkg -x $f $S/root; done
W=$S/w_sshfs SSHFS=$S/root/usr/bin/sshfs SFTP=$S/root/usr/lib/openssh/sftp-server tools/bench_sshfs.sh
{"label": "sshfs rtt=0ms rate=0Mbit", "op": "open", "size": "4KB", "median_ms": 4.04, "trials_ms": [3.87, 4.24, 4.42, 4.04, 3.22]}
{"label": "sshfs rtt=0ms rate=0Mbit", "op": "save", "size": "4KB", "median_ms": 13.25, "trials_ms": [24.74, 13.25, 9.17, 12.15, 27.19]}
{"label": "sshfs rtt=0ms rate=0Mbit", "op": "open", "size": "50MB", "median_ms": 308.94, "trials_ms": [361.9, 271.62, 308.94, 372.61, 307.17]}
{"label": "sshfs rtt=0ms rate=0Mbit", "op": "save", "size": "50MB", "median_ms": 164.36, "trials_ms": [161.24, 162.81, 167.44, 188.78, 164.36]}
{"label": "sshfs rtt=10ms rate=100Mbit", "op": "open", "size": "4KB", "median_ms": 39.38, "trials_ms": [36.88, 43.65, 39.38, 39.82, 37.19]}
{"label": "sshfs rtt=10ms rate=100Mbit", "op": "save", "size": "4KB", "median_ms": 82.79, "trials_ms": [78.08, 100.71, 82.79, 79.47, 83.46]}
{"label": "sshfs rtt=10ms rate=100Mbit", "op": "open", "size": "50MB", "median_ms": 4358.09, "trials_ms": [4411.3, 4355.01, 4326.55, 4382.03, 4358.09]}
{"label": "sshfs rtt=10ms rate=100Mbit", "op": "save", "size": "50MB", "median_ms": 4339.3, "trials_ms": [4341.3, 4344.23, 4328.39, 4330.3, 4339.3]}
{"label": "sshfs rtt=80ms rate=100Mbit", "op": "open", "size": "4KB", "median_ms": 256.87, "trials_ms": [256.87, 257.58, 249.56, 262.68, 252.98]}
{"label": "sshfs rtt=80ms rate=100Mbit", "op": "save", "size": "4KB", "median_ms": 509.95, "trials_ms": [518.3, 503.52, 507.85, 509.95, 516.78]}
{"label": "sshfs rtt=80ms rate=100Mbit", "op": "open", "size": "50MB", "median_ms": 18379.58, "trials_ms": [18478.33, 18379.58, 18709.74, 18323.37, 18273.72]}
{"label": "sshfs rtt=80ms rate=100Mbit", "op": "save", "size": "50MB", "median_ms": 4935.36, "trials_ms": [4950.61, 4974.83, 4925.52, 4913.41, 4935.36]}
```
Disconnect (RTT 10 ms), mounted with and without `-o reconnect`:
```
sshfs -o directport=47101[,reconnect] localhost:$W/remote $W/mnt
python3 tools/disconnect_fs.py --view $W/mnt --remote $W/remote --ctl $W/ctl --label "sshfs -o ..."
{"label": "sshfs -o directport=47101", "case": "blip", "link_down_s": 5, "blocked_while_down": true, "offline_save": "ok", "offline_save_returned_after_s": 5.1, "offline_edit_on_remote": true, "next_save_after_up": "ok", "next_save_on_remote": true}
{"label": "sshfs -o directport=47101", "case": "drop", "link_down_s": 10, "blocked_while_down": true, "offline_save": "error: Input/output error (errno 5)", "offline_save_returned_after_s": 10.0, "offline_edit_on_remote": false, "next_save_after_up": "ok", "next_save_on_remote": false}
{"label": "sshfs -o directport=47101,reconnect", "case": "blip", "link_down_s": 5, "blocked_while_down": true, "offline_save": "ok", "offline_save_returned_after_s": 5.1, "offline_edit_on_remote": true, "next_save_after_up": "ok", "next_save_on_remote": true}
{"label": "sshfs -o directport=47101,reconnect", "case": "drop", "link_down_s": 10, "blocked_while_down": true, "offline_save": "error: Input/output error (errno 5)", "offline_save_returned_after_s": 10.0, "offline_edit_on_remote": false, "next_save_after_up": "ok", "next_save_on_remote": true}
```
Reading it: during a blackhole the save blocks for as long as the link is down. When the connection is killed (as ssh does once its keepalives fail), the blocked save fails with EIO and the edit is not on the remote. Without `reconnect`, sshfs exits, the mountpoint becomes a plain empty folder, and the next "save" succeeds into that local folder (`dc_drop.txt` was found there afterwards), so it is silently not on the remote.

### (c1) mutagen 0.18.1, `two-way-safe`, through fake ssh + netsim
```
gh release download v0.18.1 -R mutagen-io/mutagen -p 'mutagen_linux_arm64_v0.18.1.tar.gz' -p SHA256SUMS
# sha256 bcba735aebf8cbc11da9b3742118a665599ac697fa06bc5751cac8dcd540db8a matches SHA256SUMS
export RSH_PORT=47111 RHOME=$W/rhome MUTAGEN_SSH_PATH=tools/fakessh MUTAGEN_DATA_DIRECTORY=$W/mdata
python3 tools/rshd.py 47110 $W/rhome &
python3 tools/netsim.py --listen 47111 --target 47110 --delay-ms 5 --rate-mbit 100 --ctl $W/ctl &
mutagen daemon start
mutagen sync create --name t --sync-mode two-way-safe $W/local fakehost:$W/rhome/proj
python3 tools/propbench.py --local $W/local --remote $W/rhome/proj --trials 3 --label "mutagen rtt=10ms rate=100Mbit"
{"label": "mutagen rtt=10ms rate=100Mbit", "op": "save", "size": "4KB", "median_ms": 18.54, "trials_ms": [7.61, 20.88, 18.54]}
{"label": "mutagen rtt=10ms rate=100Mbit", "op": "up", "size": "4KB", "median_ms": 84.61, "trials_ms": [84.61, 78.0, 95.61]}
{"label": "mutagen rtt=10ms rate=100Mbit", "op": "down", "size": "4KB", "median_ms": 71.78, "trials_ms": [74.33, 46.71, 71.78]}
{"label": "mutagen rtt=10ms rate=100Mbit", "op": "save", "size": "50MB", "median_ms": 58.59, "trials_ms": [78.7, 53.83, 58.59]}
{"label": "mutagen rtt=10ms rate=100Mbit", "op": "up", "size": "50MB", "median_ms": 4389.67, "trials_ms": [4448.02, 4389.67, 4388.48]}
{"label": "mutagen rtt=10ms rate=100Mbit", "op": "down", "size": "50MB", "median_ms": 4597.68, "trials_ms": [4569.52, 4604.52, 4597.68]}
# netsim restarted with --delay-ms 40
{"label": "mutagen rtt=80ms rate=100Mbit", "op": "save", "size": "4KB", "median_ms": 7.58, "trials_ms": [4.21, 12.93, 7.58]}
{"label": "mutagen rtt=80ms rate=100Mbit", "op": "up", "size": "4KB", "median_ms": 341.4, "trials_ms": [339.32, 341.4, 341.81]}
{"label": "mutagen rtt=80ms rate=100Mbit", "op": "down", "size": "4KB", "median_ms": 297.15, "trials_ms": [297.15, 300.65, 292.97]}
{"label": "mutagen rtt=80ms rate=100Mbit", "op": "save", "size": "50MB", "median_ms": 55.64, "trials_ms": [91.24, 55.64, 42.0]}
{"label": "mutagen rtt=80ms rate=100Mbit", "op": "up", "size": "50MB", "median_ms": 4628.36, "trials_ms": [4628.36, 4644.23, 4620.83]}
{"label": "mutagen rtt=80ms rate=100Mbit", "op": "down", "size": "50MB", "median_ms": 4682.64, "trials_ms": [4799.19, 4682.64, 4651.56]}
python3 tools/disconnect_sync.py --local $W/local --remote $W/rhome/proj --ctl $W/ctl --label "mutagen two-way-safe rtt=10ms"
{"label": "mutagen two-way-safe rtt=10ms", "test": "offline_edits", "saves": 10, "save_ms_max": 20.67, "save_ms_median": 7.99, "on_remote_while_down": 0, "remote_caught_up_s_after_up": 13.225, "lost_edits": 0}
{"label": "mutagen two-way-safe rtt=10ms", "test": "conflict", "local_holds": "LOCAL edit", "remote_holds": "REMOTE edit", "local_edit_lost": false, "remote_edit_lost": false, "extra_files": ["a.txt", "d627879_c.py", "d627879_x.py", "d627879_y.py", "p27828167_4KB_0.bin", "p27828167_4KB_1.bin"]}
```
`mutagen sync list -l` afterwards showed `Conflicts: 3`: the real conflict (`*_c.py`, both sides edited) plus, from a first run where the link dropped 0.5 s after the initial sync, `*_x.py` and `*_y.py` marked `(<non-existent> -> File …)` on both sides although only the local side had changed them. The first run's offline-edit result was `"remote_caught_up_s_after_up": null` for that reason. I then added a 3 s pause after the initial sync (in `disconnect_sync.py`) and reran; the line above is that rerun. Conflicted files stop syncing until resolved by hand.

### (c2) tsync prototype
```
W=$S/w_ts tools/bench_tsync.sh
{"label": "tsync rtt=0ms rate=0Mbit", "op": "open_cold", "size": "4KB", "median_ms": 11.0, "trials_ms": [12.21, 13.66, 9.92, 9.81, 11.0]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "open_warm", "size": "4KB", "median_ms": 0.02, "trials_ms": [0.01, 0.02, 0.02, 0.04, 0.04]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "open_cold", "size": "50MB", "median_ms": 348.08, "trials_ms": [330.26, 348.74, 348.08, 367.46, 292.87]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "open_warm", "size": "50MB", "median_ms": 48.21, "trials_ms": [41.04, 49.75, 48.72, 40.01, 48.21]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "save", "size": "4KB", "median_ms": 6.79, "trials_ms": [4.16, 15.06, 6.79, 5.23, 7.43]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "up", "size": "4KB", "median_ms": 38.58, "trials_ms": [113.54, 31.45, 46.0, 36.36, 38.58]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "down", "size": "4KB", "median_ms": 83.14, "trials_ms": [81.79, 71.51, 89.02, 83.14, 90.55]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "save", "size": "50MB", "median_ms": 46.25, "trials_ms": [50.61, 36.72, 53.33, 37.73, 46.25]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "up", "size": "50MB", "median_ms": 541.32, "trials_ms": [484.68, 769.91, 541.32, 444.76, 591.69]}
{"label": "tsync rtt=0ms rate=0Mbit", "op": "down", "size": "50MB", "median_ms": 650.19, "trials_ms": [650.19, 834.96, 495.28, 604.38, 798.14]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "open_cold", "size": "4KB", "median_ms": 25.68, "trials_ms": [32.88, 25.68, 22.45, 26.05, 25.34]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "open_warm", "size": "4KB", "median_ms": 0.02, "trials_ms": [0.02, 0.02, 0.07, 0.02, 0.02]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "open_cold", "size": "50MB", "median_ms": 4536.62, "trials_ms": [4458.47, 4557.49, 4520.08, 4536.62, 4544.36]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "open_warm", "size": "50MB", "median_ms": 39.58, "trials_ms": [27.48, 26.77, 39.58, 56.54, 47.91]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "save", "size": "4KB", "median_ms": 6.77, "trials_ms": [6.77, 9.82, 8.04, 4.48, 5.59]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "up", "size": "4KB", "median_ms": 118.84, "trials_ms": [118.01, 122.48, 131.23, 118.84, 105.51]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "down", "size": "4KB", "median_ms": 104.0, "trials_ms": [92.19, 82.41, 104.0, 114.88, 129.65]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "save", "size": "50MB", "median_ms": 57.36, "trials_ms": [96.28, 55.29, 55.93, 69.83, 57.36]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "up", "size": "50MB", "median_ms": 4739.2, "trials_ms": [4782.83, 4774.74, 4719.8, 4737.63, 4739.2]}
{"label": "tsync rtt=10ms rate=100Mbit", "op": "down", "size": "50MB", "median_ms": 4781.03, "trials_ms": [4917.04, 4781.03, 4710.53, 4768.76, 4844.86]}
{"label": "tsync rtt=10ms rate=100Mbit", "test": "offline_edits", "saves": 10, "save_ms_max": 8.22, "save_ms_median": 4.99, "on_remote_while_down": 0, "remote_caught_up_s_after_up": 0.61, "lost_edits": 0}
{"label": "tsync rtt=10ms rate=100Mbit", "test": "conflict", "local_holds": "REMOTE edit", "remote_holds": "REMOTE edit", "local_edit_lost": false, "remote_edit_lost": false, "extra_files": ["d628630_c.py.conflict-20261207-013100-local", "o28553182_4KB_0.bin", "o28553182_4KB_1.bin", "o28553182_4KB_2.bin", "o28553182_4KB_3.bin", "o28553182_4KB_4.bin"]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "open_cold", "size": "4KB", "median_ms": 99.42, "trials_ms": [112.04, 96.47, 95.57, 99.42, 100.75]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "open_warm", "size": "4KB", "median_ms": 0.02, "trials_ms": [0.02, 0.02, 0.03, 0.01, 0.02]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "open_cold", "size": "50MB", "median_ms": 4573.68, "trials_ms": [4552.83, 4593.2, 4628.84, 4571.68, 4573.68]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "open_warm", "size": "50MB", "median_ms": 42.93, "trials_ms": [60.04, 48.1, 42.76, 30.47, 42.93]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "save", "size": "4KB", "median_ms": 14.76, "trials_ms": [6.95, 14.76, 3.14, 15.88, 16.79]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "up", "size": "4KB", "median_ms": 144.17, "trials_ms": [144.17, 157.69, 150.43, 130.79, 118.42]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "down", "size": "4KB", "median_ms": 196.26, "trials_ms": [171.1, 165.13, 196.26, 201.31, 217.13]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "save", "size": "50MB", "median_ms": 48.1, "trials_ms": [93.08, 58.08, 33.55, 40.23, 48.1]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "up", "size": "50MB", "median_ms": 4764.55, "trials_ms": [4924.18, 4764.55, 4795.26, 4753.52, 4713.47]}
{"label": "tsync rtt=80ms rate=100Mbit", "op": "down", "size": "50MB", "median_ms": 4878.98, "trials_ms": [4960.22, 4928.38, 4878.98, 4851.81, 4765.37]}
```
Notes:
- "save … up" at RTT 0 is ~40 to 90 ms, mostly the 100 ms polling watcher plus fsyncs; inotify would remove most of it.
- This bench ran before the final `install()` fix (below). That fix changes only the overwrite check, not timing.
- First run of this bench (with the heartbeat on the data connection) hung on the 50 MB open at RTT 10: `events.log` showed `connected`/`disconnected` every ~4 s forever, because the 3 s ping waited behind the 4.2 s transfer. Fixed by giving the heartbeat its own connection.

Randomised reconnect test (final code). Each seed: 40 rounds of random link changes (up / blackhole / kill), `kill -9` of the client and restart (half the time with a save made while it was dead), 1 to 3 local saves per round, and remote edits while the link is down. Pass = both sides agree, the last local save of every file exists somewhere, and every remote edit exists somewhere unless a later save legitimately replaced it (a later remote edit to the same file, or a local save made after the client pulled the remote edit).
```
for seed in 1 2 3 4 5 6 7 8 9 10; do python3 tsync/test_reconnect.py --rounds 40 --seed $seed; done
{"local_saves": 86, "remote_edits": 12, "crashes": 10, "saves_while_client_dead": 5, "downs": 6, "kills": 4, "seed": 1, "rounds": 40, "converged_s_after_up": 0.24, "sides_agree": true, "conflicts_kept_as_copies": 8, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 10, "lost_remote_edits": 0}
exit=0
{"local_saves": 86, "remote_edits": 7, "crashes": 7, "saves_while_client_dead": 1, "downs": 2, "kills": 4, "seed": 2, "rounds": 40, "converged_s_after_up": 0.25, "sides_agree": true, "conflicts_kept_as_copies": 7, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 5, "lost_remote_edits": 0}
exit=0
{"local_saves": 82, "remote_edits": 8, "crashes": 6, "saves_while_client_dead": 1, "downs": 2, "kills": 6, "seed": 3, "rounds": 40, "converged_s_after_up": 0.03, "sides_agree": true, "conflicts_kept_as_copies": 9, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 7, "lost_remote_edits": 0}
exit=0
{"local_saves": 83, "remote_edits": 8, "crashes": 12, "saves_while_client_dead": 7, "downs": 6, "kills": 1, "seed": 4, "rounds": 40, "converged_s_after_up": 0.36, "sides_agree": true, "conflicts_kept_as_copies": 9, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 5, "lost_remote_edits": 0}
exit=0
{"local_saves": 86, "remote_edits": 5, "crashes": 10, "saves_while_client_dead": 5, "downs": 2, "kills": 3, "seed": 5, "rounds": 40, "converged_s_after_up": 0.25, "sides_agree": true, "conflicts_kept_as_copies": 6, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 3, "lost_remote_edits": 0}
exit=0
{"local_saves": 83, "remote_edits": 3, "crashes": 8, "saves_while_client_dead": 5, "downs": 2, "kills": 1, "seed": 6, "rounds": 40, "converged_s_after_up": 0.03, "sides_agree": true, "conflicts_kept_as_copies": 4, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 3, "lost_remote_edits": 0}
exit=0
{"local_saves": 78, "remote_edits": 8, "crashes": 4, "saves_while_client_dead": 2, "downs": 5, "kills": 3, "seed": 7, "rounds": 40, "converged_s_after_up": 0.36, "sides_agree": true, "conflicts_kept_as_copies": 8, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 7, "lost_remote_edits": 0}
exit=0
{"local_saves": 85, "remote_edits": 8, "crashes": 5, "saves_while_client_dead": 2, "downs": 2, "kills": 5, "seed": 8, "rounds": 40, "converged_s_after_up": 0.03, "sides_agree": true, "conflicts_kept_as_copies": 6, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 8, "lost_remote_edits": 0}
exit=0
{"local_saves": 76, "remote_edits": 4, "crashes": 8, "saves_while_client_dead": 2, "downs": 4, "kills": 1, "seed": 9, "rounds": 40, "converged_s_after_up": 0.03, "sides_agree": true, "conflicts_kept_as_copies": 4, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 4, "lost_remote_edits": 0}
exit=0
{"local_saves": 75, "remote_edits": 6, "crashes": 14, "saves_while_client_dead": 5, "downs": 5, "kills": 2, "seed": 10, "rounds": 40, "converged_s_after_up": 0.03, "sides_agree": true, "conflicts_kept_as_copies": 4, "lost_last_local_saves": 0, "remote_edits_replaced_by_later_save": 6, "lost_remote_edits": 0}
exit=0
```
Totals over 10 seeds: 820 local saves, 69 remote edits, 84 client crashes (35 saves made while the client was dead), 36 blackholes, 30 killed links; 65 conflicts kept as copies; **0 lost local saves, 0 lost remote edits**; converged 0.03 to 0.36 s after the link came back.

Honest limits of this test: its "remote edit replaced by a later save" rule is time-based (from `events.log`), and its writers are blind (a real editor would show the pulled remote version before the next save). It found two real bugs in earlier versions, both fixed before this run:
- the heartbeat livelock (above);
- `fetch` checked "is the local copy dirty?" *before* downloading, so a save landing during the download was overwritten (seed 3 lost one local save). Now `install()` re-checks just before the rename and journals the newer save instead. A window of microseconds remains between that check and `rename`; closing it fully needs FUSE or an editor plugin (unknown if worth it).

Earlier runs (pre-fix, for the record): seed 3 `"lost_last_local_saves": 1`; seeds 1 and 3 showed remote edits "not found" that turned out to be overwritten by a later remote edit to the same file, which is why the check now allows that.

### Ports
```
ports/bench_ports.sh
{"listening_sockets_on_box": 19, "scan_proc_net_ms": 5.869, "scan_plus_tree_fds_ms": 6.053, "ss_ltnp_ms": 22.51}
{"interval_ms": 100, "detect_ms": 97.0, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 100, "detect_ms": 76.6, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 100, "detect_ms": 32.5, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 100, "detect_ms": 53.7, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 100, "detect_ms": 22.8, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 250, "detect_ms": 109.0, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 250, "detect_ms": 197.9, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 250, "detect_ms": 114.8, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 250, "detect_ms": 199.3, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 250, "detect_ms": 113.6, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 1000, "detect_ms": 862.5, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 1000, "detect_ms": 814.9, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 1000, "detect_ms": 396.7, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 1000, "detect_ms": 777.2, "ip": "127.0.0.1", "tailnet_direct_ok": false}
{"interval_ms": 1000, "detect_ms": 643.3, "ip": "127.0.0.1", "tailnet_direct_ok": false}
```
Each "run" binds `127.0.0.1:<port>` after a random 0 to 1 s sleep and prints the bind time; detect_ms = detection time minus bind time. 19 listening sockets on the box at the time.

HTTP GET latency, direct vs through one forwarding hop at 10 ms RTT (stands in for a turingd tunnel; each GET is a new TCP connection):
```
python3 -m http.server 47310 --bind 127.0.0.1 &
python3 tools/netsim.py --listen 47311 --target 47310 --delay-ms 5 &
for port in 47310 47311; do for i in $(seq 10); do curl -s -o /dev/null -w "%{time_total}\n" http://127.0.0.1:$port/; done | sort -n | awk ...; done
port 47310 median_s 0.001256 max_s 0.001913
port 47311 median_s 0.012688 max_s 0.014835
```

## What failed or is unknown
- No sshd, so no ssh -L, no ssh crypto cost, no VS Code Remote-SSH / Zed remote numbers (docs only).
- Mutagen's agent install via the fake ssh needed one manual step (above).
- Whether a port in WSL is reachable on Cthulhu's tailnet IP: unknown (not checked; Tailscale is off limits).
- tsync does not sync deletes or renames, polls instead of using inotify, sends whole files, has no auth or TLS.
- `tsync` throughput at 80 ms RTT was fine because the proxy doesn't model TCP windows; a real long-fat link may be slower for all options.
