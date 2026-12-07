# Run Viewer: spec for a live training monitor on the Spark

Status: design approved by Owen on 6 Dec 2026. Nothing is built yet.
This file lives at `/home/owen/code/research/world-models-job-viewer/SPEC.md`.
Audience: the coding agent that builds it. Read all of it before writing code.

## 1. Context

Owen runs world-models training batches (DreamerV3-style RL agents) on the Spark
("Cthulhu": Windows 11 on Arm + WSL2 Ubuntu 24.04, aarch64). A batch is 25 runs
that take about 2.5 hours each, three at a time. Today the only ways to see what
is going on are `tmux attach`, `tail`, `nvidia-smi` and after-the-fact reports.
There is no live view of the runs, the GPU, or the agent playing.

Build a **read-only web app** that shows, live: what is running, how far along,
how fast, how the GPU and machine are doing, the training curves, the log, and
looping clips of the model dreaming and playing. It also browses every past
official run.

**The most important requirement is speed.** Owen's words: "make sure it is
lightning fast, that is the most important thing." When speed conflicts with a
feature, speed wins. Section 3 turns this into numbers that the build must meet.

### Decisions Owen made (do not reopen)

| Topic | Decision |
|---|---|
| Form | Web app: one daemon in WSL, UI in a browser. Not a TUI, not a native app. |
| Viewed from | Another laptop over Tailscale. Desktop browser only. No phone layout in v1. |
| Access | Direct over Tailscale, no login. Also works through `rex forward open` or `ssh -L`. |
| Lifetime | Always-on service, set up like Rex (systemd user unit). It is **not** built on Rex and must not depend on Rex. |
| Control | Read-only. It never starts, stops, pauses or edits anything. |
| Live game feed | "Latest clips": the GIFs the trainer already logs. No trainer change in v1. |
| Home layout | Table on the left, detail of the selected run on the right. |
| Always-visible run numbers | Score, progress and speed, health flags, loss summary. |
| Machine stats | GPU core set, CPU and RAM, per-job process stats, disk. |
| History | Full archive of official runs: `jobs/*/out/` and `results/` in the main clone. Not `~/agent-scratch`. |
| Compare | By variant across seeds. Drawn as the repo's figures do (thin seed lines + bold mean); the min-max band is one key away. |
| Chart style | As close to the repo's matplotlib figures as possible. Dark by default; one key flips to the exact white report look. |
| Downloads | Charts as PNG, SVG and CSV. Clips as the original GIF and as MP4. Not in v1: zip of all clips, training timelapse video. |
| Default clips | Dream-vs-real strip plus the eval game, with a step slider. |
| Alerts | In the page only. Nothing leaves the box. |
| Frontend | Compiled UI. Node is installed in the home folder, used only to build. |
| Code home | Its own git repo: `/home/owen/code/research/world-models-job-viewer` (exists, empty). |
| Look | Dark, dense console, and it must look beautiful (section 9.9). |
| Daemon language | **Rust.** Owen asked for "as fast as humanly possible". C and C++ were considered and rejected: same speed, but no memory safety for a network-facing daemon that parses binary files, and weaker web libraries. |
| Spec file | This document is saved as `SPEC.md` at the top of the viewer repo. |
| Scope | world-models only in v1, behind an adapter so other ML projects can be added later. |

### Words to use in the UI

- Say **variant**, never "arm".
- Show all times in **Central Time**, labelled "CT", whatever the laptop's zone is.
- Say "unknown" or show "-" when a value is missing. Never show a guess as a fact.
  Estimates (ETA, per-run energy) carry a "~".

## 2. Facts about the box and the runs (verified 6 Dec 2026)

### Machine

- Toolchains present: Python 3.12.3, uv 0.13.10. **No** Node, npm, Bun, Rust, Go.
  This project installs Rust (rustup, in `~/.cargo`) and Node (in `~/.local/opt`),
  both without sudo and both needed only to build. A C compiler is present
  (`cc`: gcc 13.3.0), which Rust needs to link.
- `ffmpeg` 6.1.1 is installed at `/usr/bin/ffmpeg` (used only for MP4 downloads).
- systemd is on in WSL; lingering is on for `owen`; Rex already runs as a user unit.
- Tailscale runs **inside WSL**: interface `tailscale0`, address `100.102.41.25`,
  MagicDNS name `cthulhu-wsl`. WSL networking is NAT (inferred, not confirmed).
- Ports in use: 11434 (Ollama), 8000 (vLLM when running). Port 7878 is free.
- NVML (checked through Python's `nvidia-ml-py`; the library is
  `/usr/lib/wsl/lib/libnvidia-ml.so.1`) works for: GPU utilization, memory used/total
  (32768 MiB total), power draw, temperature, graphics clock (max seen 2067 MHz),
  total energy counter. It does **not** give: per-process GPU memory, per-process
  GPU utilization, fan, power limit. `utilization.memory` always reads 0.
- There is no CPU temperature in WSL.
- WSL RAM limit is 80 GB (`free` shows 78 GiB). 20 CPU cores.
- **Known glitch:** GPU memory used sometimes reads near zero for a few seconds
  while trainers are alive, and the process list can miss a process
  (`jobs/gh395_mem_rerun/queue.sh:30-41` documents it). The viewer must filter this.

### Rules that bind the builder (from `~/.claude/CLAUDE.md` and the world-models `AGENTS.md`)

- Never stop or reconfigure Tailscale, SSH, networking or Windows services. Never reboot.
  Binding a port to the tailnet address is allowed. `tailscale serve` / `funnel` are not.
- Never install an NVIDIA driver. Never `pip install torch`. The viewer needs neither.
- Check that every dependency has an aarch64 wheel/binary before adding it.
- The viewer must **never write, lock, rename or delete anything** under
  `/home/owen/code/research/world-models`. Never call `flock` on a run's lock file:
  it could block `queue.sh`.
- Never use the GPU. The viewer must hold zero GPU memory.
- A live batch may be running while you build and test. Do not slow it down.

### How runs work (short version; section 7 has the exact formats)

- Main clone: `/home/owen/code/research/world-models`. Jobs run from pinned clones
  under `pinned/run-<sha7>` but write to the main clone's `jobs/<folder>/out/`.
- One run = one seed of one variant = one `r2dreamer/train.py` process (plus about
  13 worker processes). `queue.sh` in a tmux session starts up to `SLOTS` (default 3).
- Each run's logdir has `metrics.jsonl` (appended, one JSON object per write, key
  `step` = env frames, **no wall-clock field**), `console.log`,
  `events.out.tfevents.*`, `.hydra/config.yaml`, checkpoints, and `DONE` at the end.
- Total steps are known up front: `env.steps` in `.hydra/config.yaml` (410000 now).
- Cadence at about 50 env frames/s per run: a training log line every 5000 steps
  (about 100 s), an eval every 10000 steps, a line per finished game.
- The trainer logs four GIF streams into the TensorBoard event file only
  (`r2dreamer/tools.py:223-229`):
  - `open_loop`: every 5000 steps, 384x192, 64 frames. Rows: real, model, error.
    Frames 1-5 are reconstruction; from frame 6 the model predicts from actions alone.
  - `eval_open_loop`: every eval, 64x192.
  - `eval_video`: every eval, 64x64, the agent playing an eval game.
  - `train_video`: every finished game of env 0, 64x64, a whole game.
- After training, `job.sh` runs scorers in order: archive, health, eval, capture,
  recall, common. Then it writes `done/<name>.done`.
- Six job folders have outputs today (42 runs, about 40 GB). Only
  `gh395_mem_rerun` uses the new `out/batch-<sha7>/` level; the other five are flat.
- Reference code to read, not import: `analysis/extract_videos.py` (how GIFs come
  out of event files), `jobs/common/health.py` (health checks),
  `docs/reading-runs.md` (what every metric key means).

## 3. Speed: the budgets the build must meet

These are acceptance gates, measured on the laptop over Tailscale with a live batch
running and the full archive indexed. Section 12 says how to measure each.

| What | Budget |
|---|---|
| Open the page: first paint with real data, warm cache | 300 ms or less |
| Open the page: cold cache | 1 s or less |
| Everything needed for first paint (HTML + CSS + JS + data), compressed | 200 KB or less |
| JS bundle, compressed | 80 KB or less |
| Key press or click to visible response | within one frame (16 ms) |
| Select a run to detail fully drawn (charts, clip frame, log) | 50 ms prefetched, 150 ms cold |
| Scrolling and streaming | 60 fps; no frame over 32 ms |
| GPU sample to screen | 1.2 s or less |
| New metrics line on disk to screen | 1.5 s or less |
| New log line to screen | 0.5 s or less |
| New clip on disk to announced over the WebSocket | 1.5 s or less |
| Clip request: server time to first byte | 5 ms or less |
| Selecting a run never waits for a clip | the last shown frame or a placeholder stays until the GIF (up to 3 MB) has loaded |
| `GET /` server time | 1 ms or less (pre-built bytes) |
| Daemon ready to serve after start | 0.3 s or less |
| Daemon CPU, steady state | 0.5% of one core or less, averaged |
| Daemon memory | 60 MB RSS or less |
| Daemon scheduling lag, p99 | 2 ms or less |

### The design rules that make those numbers possible

1. **The server answers from memory.** All run summaries, all metric series and the
   recent system samples live in RAM in the daemon. A request never parses a file.
   The only disk reads on a request path are clip bytes and log backscroll.
2. **One round trip to first paint.** `GET /` returns HTML with the CSS inlined and
   the full boot snapshot inlined as JSON. The JS bundle is the only other request.
3. **Snapshot, then deltas.** After boot, one WebSocket carries small deltas. The UI
   never polls and never refetches a list.
4. **The UI renders from a local store.** Selecting, sorting, filtering, switching
   tabs and opening compare view read only local state. Nothing waits on the network.
5. **Prefetch on intent.** Hovering or keyboard-focusing a row for 60 ms prefetches
   that run's full series and its latest clips. The newest clip of each live run is
   fetched as soon as it is announced, so swapping to it is instant.
6. **Canvas for anything that moves.** Charts are uPlot. Sparklines are drawn on one
   shared canvas per table, not one DOM node per point. DOM updates are batched once
   per animation frame.
7. **Small on the wire.** Columnar arrays, short keys, pre-compressed static files
   (brotli + gzip), immutable caching for hashed assets and for clips.
8. **Nothing blocks the async runtime.** File and SQLite work happens on blocking
   threads.
9. **Do not steal from training.** The daemon runs niced, with idle I/O class, and
   indexes old runs lazily. It reads event files by seeking over the GIF payloads,
   so indexing a 258 MB file touches only a few hundred kilobytes.
10. **No heavy dependencies.** No UI component library, no CSS framework, no chart
    wrapper, no state library. Fonts are two small self-hosted files that never block
    paint (section 9.9).
11. **Pre-built answers.** The boot snapshot is kept as ready-to-send bytes (already
    serialized and compressed), rebuilt at most once a second when something changed.
    Serving `GET /` is a memory copy.
12. **Act on press, not release.** Selection and buttons respond on `pointerdown` and
    `keydown`, not `click` and `keyup`. That alone removes about 100 ms of felt delay.
13. **Heavy maths off the main thread.** A Web Worker does variant-band averaging,
    smoothing, log filtering and decoding of binary series. The main thread spends at
    most 4 ms of script per frame.
14. **Binary for bulk.** Full series travel as raw Float64 arrays and are viewed as
    typed arrays, with no parsing, straight into uPlot.
15. **Never flash, never jump.** A new clip is loaded into a hidden image, decoded with
    `img.decode()`, then swapped. Every pane reserves its size, so layout shift is zero.
    No spinner is ever shown for data the page already holds.
16. **Connect early.** A tiny inline script in the HTML opens the WebSocket before the
    JS bundle has loaded.
17. **A hidden tab does no work.** Drawing pauses when the tab is hidden; on return the
    latest state is applied once.

## 4. Architecture

```
            WSL (Spark)                                        Laptop
 ┌──────────────────────────────────────────────┐
 │ runviewer daemon (one Rust binary)           │
 │                                              │      HTTP + one WebSocket
 │  collectors ──► state store (RAM) ──► hub ───┼────► browser UI (Svelte + uPlot)
 │   system 1 Hz        │                       │      over Tailscale, port 7878
 │   processes 2 s      ▼                       │
 │   discovery 5 s    SQLite (history, indexes) │
 │   tails 1 Hz                                 │
 │                                              │
 │  reads only ──► world-models/jobs/*/out, results/   NVML, /proc
 └──────────────────────────────────────────────┘
```

### Stack

| Part | Choice | Why |
|---|---|---|
| Daemon | Rust (stable), one binary `runviewer` with the built UI embedded in it | No garbage collector and no pauses; starts in milliseconds; about 15 MB of memory. |
| Async runtime | tokio, 2 worker threads plus the blocking pool | The work is light; two threads keep CPU use and jitter low. |
| HTTP + WebSocket | axum (on hyper) | HTTP/1.1 now, HTTP/2 when TLS is turned on. |
| JSON | serde + serde_json | Small deltas and the snapshot. |
| GPU stats | `nvml-wrapper` crate, loading `/usr/lib/wsl/lib/libnvidia-ml.so.1` | Same library the survey used from Python. **Not yet tried from Rust on this box: prove it first in milestone 1.** |
| CPU, RAM, process stats | read `/proc` directly, `statvfs` for disk | We need a dozen fields; a general crate costs more. |
| Storage | SQLite through `rusqlite` (bundled), WAL mode, one writer thread | History only; no server to run. |
| Event files | own TFRecord + protobuf-prefix walker; `crc32c` crate | Lets us skip GIF payloads and serve byte ranges. |
| Config | `toml` crate for our file; a maintained YAML crate for the hydra files | |
| Static files | embedded at compile time, with pre-compressed brotli and gzip copies | Serving the UI reads no disk. |
| UI | Svelte 5 + TypeScript + Vite | Compiles to small plain JS with no virtual DOM; types keep agents honest. |
| Charts | uPlot | Fastest canvas charting library; about 20 KB compressed. |
| Rust toolchain | rustup, stable channel, in `~/.cargo` | No sudo. Build-time only. |
| Node | Node 22 LTS linux-arm64 tarball in `~/.local/opt/`, linked in `~/.local/bin` | No sudo; matches the box convention for pinned binaries. Build-time only. |

Notes for the builder:

- Crate names above are the intended choices, not verified facts. Read each crate's
  current docs, and confirm it builds for `aarch64-unknown-linux-gnu`, before using it.
  If one does not fit, stop and report; do not swap in something else silently.
- If `nvml-wrapper` does not work under WSL: call the six needed functions in
  `libnvidia-ml.so.1` through `libloading`. Last resort: keep one long-lived
  `nvidia-smi --query-gpu=... --format=csv,noheader -l 1` child and parse its lines.
- Build with `nice -n 19 cargo build --release -j 6` so a live training batch is not
  slowed. Release profile: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`.
- A daemon panic must never leave a half-working process: let it exit and let systemd
  restart it.

### Repo layout

```
world-models-job-viewer/
  SPEC.md                    this file, saved as the first commit
  README.md                  how to install, run, open, and remove
  Cargo.toml  Cargo.lock
  src/
    main.rs                  starts the daemon
    config.rs                loads ~/.config/runviewer/config.toml
    http.rs                  routes, embedded static files, clip byte ranges
    ws.rs                    WebSocket hub: seq numbers, replay ring, backpressure
    store.rs                 in-memory state, delta generation, pre-built snapshot
    db.rs                    SQLite schema, writer thread, rollups
    fsread.rs                the ONLY module that opens files under a source root; read-only
    tail.rs                  line tailer and TFRecord tailer
    tfevents.rs              TFRecord framing + protobuf-prefix walker
    collectors/              system.rs  processes.rs  discovery.rs  tails.rs
    health.rs                live health rules
    eta.rs                   run and batch ETA
    adapters/                mod.rs (the adapter trait)  world_models.rs (section 7)
    bin/perfcheck.rs         measures the section 3 budgets
  web/
    package.json  vite.config.ts  src/...   (section 9)
    dist/                    build output, gitignored, embedded into the binary
  scripts/
    install.sh               idempotent: rustup, node, build, copy binary, systemd unit
    uninstall.sh
    fake_run.py              writes a growing fake batch (Python standard library only)
  tests/
```

### Process model

- One process, tokio runtime. Collectors are tasks. File reads go through
  `spawn_blocking`. SQLite has one dedicated writer thread that commits a batch every
  5 s.
- The state store sits behind a lock that is held for microseconds only: never across
  an `await`, a file read or a serialization.
- A watchdog task measures scheduling lag every 100 ms and exposes it at
  `/api/health`.
- On start: open SQLite, load the `runs` table into RAM (this is what makes the fast
  start possible), start serving, then reconcile with disk in the background.

### Network

- Listen on `127.0.0.1:7878` always. Also listen on the address of `tailscale0`
  (found by listing network interfaces at run time, not hard-coded). If `tailscale0` is not up
  yet, retry every 5 s. **Never bind `0.0.0.0`.**
- No login. Reject requests whose `Host` header is not one of: `cthulhu-wsl:7878`,
  `cthulhu-wsl.<tailnet>.ts.net:7878`, the tailnet IP, `localhost:*`, `127.0.0.1:*`.
  Check `Origin` on the WebSocket the same way. This blocks DNS-rebinding pages.
- Plain HTTP. Consequence: the browser treats `http://cthulhu-wsl:7878` as an
  insecure context, so desktop notifications and the async clipboard API are not
  available there. They do work when the page is opened through
  `rex forward open 7878` or `ssh -L` (localhost). The UI must work fully without them
  (section 9.8) and use the `execCommand('copy')` fallback for copy buttons.
- **HTTPS-ready, off by default.** If `tls_cert` and `tls_key` are set under `[server]`
  in the config, the daemon serves HTTPS with HTTP/2 on the same port. That unlocks
  desktop notifications, the clipboard API, brotli, many clip fetches over one
  connection, and (later) a service worker that paints the app shell with no network
  at all. Getting a certificate for the `ts.net` name means Owen turns on HTTPS
  certificates in the Tailscale admin console and runs `tailscale cert` himself. The
  builder must not do that (it touches Tailscale) and must not depend on it: every
  feature and every speed budget must hold over plain HTTP.

### Service

`~/.config/systemd/user/runviewer.service`, written by `scripts/install.sh`:

```
[Unit]
Description=Run Viewer (training monitor)
[Service]
ExecStart=%h/.local/bin/runviewer
Restart=on-failure
RestartSec=5s
Nice=10
IOSchedulingClass=idle
CPUWeight=20
MemoryMax=512M
OOMScoreAdjust=500
[Install]
WantedBy=default.target
```

`OOMScoreAdjust=500` makes the kernel kill the viewer before a trainer if memory runs
out. Do not add sandboxing options without testing them in a user unit first.

### Config

`~/.config/runviewer/config.toml` (created with defaults if missing):

```toml
[server]
port = 7878
bind_tailnet = true

[display]
timezone = "America/Chicago"

[[source]]
adapter = "world_models"
root = "/home/owen/code/research/world-models"
```

State lives in `~/.local/state/runviewer/` (SQLite file, logs). Converted MP4s are
cached in `~/.cache/runviewer/mp4/` (2 GB cap, oldest removed first). Nothing else is
written anywhere.

## 5. Collectors

| Collector | Period | What it does |
|---|---|---|
| System | 1 s | NVML: util, mem used/total, power, temp, clock, energy counter. `/proc` and `statvfs`: CPU total and per core, load, RAM, swap, disk free on the source root's filesystem. |
| Processes | 2 s | Finds trainer and scorer processes, maps each to a run (section 7), sums CPU %, RSS, threads over the process and its children. |
| Discovery | 5 s light, 10 min deep | Light: `listdir` + `stat` of live batch folders for new runs and state changes. Deep: walk every job folder for new batches. |
| Tails | 1 s | For each live run: `stat` its metrics file, log files and event file; read only new bytes; emit points, log lines and clip index entries. For each live batch: `queue.log`. Cursors are keyed by `(device, inode)`, not path, because a failed attempt's logdir is renamed and a retry reuses the name. |
| Health | on each new point | Evaluates the health rules and raises or clears flags. |
| Rollup | 60 s | Downsamples system samples; computes per-run aggregates when a run ends. |

Rules for all collectors:

- Polling with `stat`, not inotify. A handful of files at 1 Hz costs nothing and
  behaves the same on every filesystem.
- A tail reader only consumes **complete** units: a line that ends in `\n`, or a
  TFRecord whose full length is on disk. It saves `(path, inode, offset)`. If the
  inode changes or the size shrinks, it starts that file again from 0.
- NVML errors: log once, re-initialize, and publish the sample with GPU fields null.
  The UI shows "-" and a stale marker, never an old number as if it were new.

### GPU memory glitch filter

A sample is marked `glitch` when trainers are alive and `mem_used` is under half of
the rolling median of the last 30 s. If that lasts more than 15 s it is accepted as
real and the marks are cleared. Glitch samples are stored raw with the flag, drawn as
a gap, and left out of every average and peak.

### Throttle hint

Amber "possible throttle" on the clock readout when the clock is under 90% of the
highest clock seen in the last 24 h while utilization is over 80%, for 30 s or more.

### Per-run GPU numbers (and their limits)

The GPU is shared and NVML gives nothing per process here. So for each run the viewer
reports, over the run's training window: **whole-GPU** average and peak utilization,
peak memory, average power, and the average number of runs sharing the GPU. The UI
labels these "whole GPU, shared with ~N runs". Energy per run is the energy counter
difference over the window divided by the average sharing count, shown with "~".
For runs that happened before the daemon was installed these are "-".

## 6. Storage (SQLite)

| Table | Holds | Retention |
|---|---|---|
| `sys_1s` | one row per second of system stats, with the glitch flag | 48 h |
| `sys_10s`, `sys_60s` | downsampled min/mean/max | 30 days / forever |
| `proc_5s` | per-run process stats | until the run's aggregates are computed, then 7 days |
| `runs` | one row per run: identity, state, times, last step, headline numbers, aggregates | forever |
| `batches` | one row per batch | forever |
| `events` | the event feed | 90 days |

Metric series, clip indexes and step times are **not** stored in SQLite. The run's own
files are the source of truth and are cheap to re-read: `metrics.jsonl` is about 200
lines, and a full event-file scan takes about 10-17 ms (section 7.3). Live runs and any
run opened in the last hour stay parsed in RAM (LRU of 64 runs); others are parsed on
first use. Tail positions are also RAM only: after a restart the daemon re-reads live
files from the start, which costs milliseconds.

## 7. The world-models adapter

Everything here was read or measured on the real files on 6 Dec 2026 while three runs
were live. `$WM` = `/home/owen/code/research/world-models`. Read these before coding the
adapter; they are the ground truth when this section is unclear:
`$WM/jobs/gh395_mem_rerun/job.sh`, `$WM/jobs/gh395_mem_rerun/queue.sh`,
`$WM/r2dreamer/tools.py` (Logger), `$WM/analysis/archive_run.py`,
`$WM/jobs/common/health.py`, `$WM/docs/reading-runs.md`.

Formats marked **(script only)** have no example on disk yet; they are taken from the
scripts. Parse them leniently and keep any line you cannot parse as raw text.

### 7.1 Finding batches and runs

Six `jobs/*/out` folders exist. `$WM/results/` does not exist yet; archived results sit
inside each batch at `<batch>/results/<KEY>/<name>/`. The "flat" folders are not one old
format: some have newer files, three hold nested canary batches. So detect by features.

```
is_batch_root(d) := isdir(d/logdir) and (isdir(d/logs) or isdir(d/done))

for each jobs/<folder>/out:
    if is_batch_root(out):                      batch(out, kind="flat")
    for each real subdir c of out (depth 1, not RESERVED, never follow symlinks):
        if is_batch_root(c):
            kind = "batch-sha" if c.name ~ ^batch-([0-9a-f]{7})$ else "nested"
            batch(c, kind)
RESERVED = logdir logs done results wandb evals capture recall common report claimed locks gate-view
```

Per batch record feature flags, not an era: `has_queue` (`queue.txt`), `has_locks`
(`locks/`), `has_train_files` (any `done/*.train`), `has_batch_sha`, `canary` (`all.done`
or `all.failed` exists, or the folder name starts with `canary`, or the job folder ends
`_canary`).

Run names in a batch = the union of: first token of each `queue.txt` line; `claimed/*`;
`logs/*.log` (not `.post.log`); `done/<n>.{done,train,refused}`; real directories in
`logdir/`; `results/<KEY>/*`. Strip an attempt suffix first:

```
^(?P<name>.+?)\.(?:failed-(?P<stamp>\d{8}T\d{6}(?:-\d+)?)|failed\.(?P<epoch>\d{9,11})|resumed-(?P<k>\d+))$
```

- **Run key** = `(job_folder, batch_subpath, run_name)`. Two canaries in `gh436` share a
  run name, so the name alone is not unique.
- **Attempt identity** = the event-file basename
  `events.out.tfevents.<epoch>.<host>.<pid>.<n>`. It holds the trainer's start time and
  PID and survives copies and renames.
- **No double listing.** If a `results/.../<run>/logdir` has the same set of event-file
  basenames as a listed `logdir/<name>`, attach it to that run as its archive (`run.json`,
  `media/`). Do not match on `run.json.logdir`; one real file points at a path that now
  holds a different run. A results folder with no matching logdir is its own run with
  source `results`, and its clips are served from `media/<tag>/<step8>.gif`.
- In flat folders take the code commit **per run** (`[job]` header, `run.json.git_commit`
  or done-file `code=`), never from the batch `CODE_SHA`: `gh434` ran six commits.
- Things that are not runs: `out/job.sh` copies, `gate-view/` (symlinks), `prepin-*.txt`,
  `gate-report.md`, `wandb/`.

### 7.2 File formats

`ISO` below means `\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d`.

**`queue.txt`**: skip empty lines and `#` lines.
`^(?P<name>[^#\s]\S*) (?P<variant>\S+) (?P<seed>\d+)(?: (?P<extra>.*))?$`.
Re-read it when its mtime changes; people append to it.

**`SLOTS`**: one integer; missing or not a number means 3. **`PAUSE`**, **`STOP`**: empty
marker files. `STOP` ends the queue once nothing is running.

**`queue.log`**: `^\[(?P<src>queue|note)\] (?:(?P<ts>ISO) (?P<msg>.*)|(?P<word>start|stop) (?P<ts2>ISO))$`.
Message shapes after the timestamp:

| Message | Meaning |
|---|---|
| `start: <name> <variant> <seed>... (running=N free_ram=NG gpu_free=NM[ gpu_used=NM])` | a run was launched |
| `done <name>: <the done line>` | whole job finished |
| `nothing left to start in queue.txt` | queue idle |
| `nvidia-smi readings disagree (...)`, `nvidia-smi gave no number...`, `nvidia-smi shows N MiB in use, less than...`, `waiting: free_ram=NG gpu_free=NM (need 16G and 11000M)` (script only), `CODE_SHA (...) is not BATCH_SHA (...)` | why the queue is not starting a run. Written once per change, so the **last** such line is the current reason. Show it on queued rows. |
| `FAILED <name> exit_train=N (attempt A); snapshot logs/...` (script only) | an attempt failed |
| `RETRY <name>: once more from frame 0` (script only) | second attempt follows |
| `FAILED <name>: two attempts failed; no more retries.` (script only) | terminal failure |
| `<name>: logdir moved to logdir/<dir> (...)` (script only) | attempt set aside |
| `FAILED step of <name>: k=v ...; kernel log <file>` (script only) | a scorer failed |
| `REFUSED <name> (exit N): <why>` (script only) | job refused to start |
| `start (job.sh from <path>)`, `stop` | queue.sh started / ended |

**`logs/<name>.log`**: appended across attempts, never rotated. Attempts start at a header:

- newest: `^\[job\] (?P<ts>ISO) attempt (?P<attempt>\d+) code=(?P<code>[0-9a-f]{40}) name=(?P<name>\S+) variant=(?P<variant>\S+) seed=(?P<seed>\d+) \(from frame 0\)$`
- older: `^\[job\] (?P<ts>ISO) code=(?P<code>[0-9a-f]{40}) name=(?P<name>\S+) variant=(?P<variant>\S+) seed=(?P<seed>\d+) resume=(?P<resume>no|checkpoint\.resume=True)$`
- then `^\[job\] overrides: (?P<overrides>.*)$`

The rest is trainer output: metric lines `^\[(?P<step>\d+)\] (?P<body>.+)$`,
`Evaluating the policy...`, `Snapshot saved: ...`, `Checkpoint saved: ...`,
`Resumed from ...`, torch lines starting `V1206 ...`, and on failure
`Error executing job with overrides` then `Traceback (most recent call last):`.
`<logdir>/console.log` is the same output without the `[job]` lines.
`logs/<name>.post.log` is the scorers' output. `logs/<name>.health.txt` is empty when
healthy. `logs/<name>.crash-<stamp>-attempt<n>.txt` (script only) is a crash snapshot.

**`done/<name>.done`**: one line of `key=value` tokens; keep tokens matching
`^([a-z_]+)=(.*)$`. A line without `end=` is not complete yet.

- newest keys: `resumed attempts exit_train exit_archive exit_health cuda_graph_skips recompiles recompile_limit_hits exit_eval exit_capture exit_recall exit_common train_seconds total_seconds code out end`
- older keys: `resumed exit_train exit_archive exit_eval exit_capture exit_recall exit_common train_seconds total_seconds end` (`resumed=` empty means no)
- special values: `-1` step did not run; `exit_train=98` exited 0 but no `DONE`;
  `exit_train=89` gave up after two failures; `exit_health=3` health abort;
  `unknown` scorers re-run without a `.train` file.

**`done/<name>.train`** (newest only): eight `key=value` lines
(`attempts et ea eh skips recomp limit train_s`), written after training, archive and
health, before the scorers. Present without `.done` = in the scorer phase.

**`done/<name>.refused`** (script only): `^(?P<ts>ISO) exit (?P<code>\d+): (?P<why>.*)$`.
Codes 90-97 are setup errors; 99 = an exam seed (13, 14, 15) was refused.

**`run.json`**: `issue, run_name, status` (`completed`/`failed`), `exit_code, git_commit,
overrides, seed, task, host, started_at, ended_at, logdir, ...`. Some can be null.

**`<logdir>/DONE`**: `^step (\d+)$`. This, not `step >= env.steps`, means training
finished (a real run ended at 408688 of 410000).

**`metrics.jsonl`**: one JSON object per line. Python's `json.loads` accepts bare `NaN`
and `Infinity`; serde_json and the browser's `JSON.parse` do not. Replace those bare
tokens before parsing (or parse numbers leniently), store the value as non-finite, send
it as `null`, and raise the health flag. The first line of a run is
`{"step": 264, "train/opt/updates": 0.0, "fps/fps": 0}`: leave it out of fps statistics.
A resumed logdir's steps go backwards once; newest wins for a repeated step.

### 7.3 Event files and clips

Measured on a finished 410k run: 258 MB, 4773 records = 4543 scalars + 228 GIFs + 2
others. Every record holds exactly one scalar or one video. Wall times never decrease.

| Tag | Clips per run | Bytes each | Size | Frames |
|---|---|---|---|---|
| `open_loop` | 82 | 1.7 - 2.9 MB | 384x192 | 64 |
| `eval_open_loop` | 41 | 0.4 - 0.6 MB | 64x192 | 64 |
| `eval_video` | 41 | 26 - 34 KB | 64x64 | 64 |
| `train_video` | 64 | 0.3 - 3.5 MB | 64x64 | whole game (757 in one sample) |

All are `GIF89a` with loop-forever set, so an `<img>` loops them unaided.

**TFRecord framing:** 8-byte little-endian length, 4-byte masked CRC32C of the length,
payload, 4-byte masked CRC32C of the payload. A record at offset `o` is complete only if
`o + 12 + len + 4 <= file size`. Check the length CRC (the `crc32c` crate; the mask is
`((crc >> 15) | (crc << 17)) + 0xa282ead8`). Skip the payload CRC for large records.

**Reading without loading GIFs:** read only the first 256 bytes of each payload and walk
the protobuf prefix by hand:

```
09 <8-byte double wall_time>   10 <varint step>   (the step field is ABSENT when step = 0)
2A <varint>  0A <varint>  0A <len> <tag bytes>          summary.value[0].tag
22 <varint>  08 <height>  10 <width>  18 <colorspace>   image header
22 <varint gif_len>  <GIF bytes to the end of the record>
```

For a scalar the whole payload is under 100 bytes; parse wall time, step and tag. This
prefix walk matched a full protobuf parse on all 228 video records of the sample. If the
walk fails on a record, read and parse that whole record instead (field order is a habit
of the writer, not a promise).

**Cost:** a full scan of the 258 MB file took about 10-17 ms warm (cold cache not
measured). So the clip index and the step times are kept **in RAM only** and rebuilt by
scanning from offset 0 when a run is first opened; live runs are tailed from the last
complete record. No clip table in SQLite.

**Index entry:** `(tag, step, wall_time, device, inode, gif_offset, gif_len)`. For a
repeated `(tag, step)` the newest wall time wins.

**Serving a clip:** open the event file read-only, check the inode still matches, the
file is at least `gif_offset + gif_len` long and the first bytes are `GIF8`; then send
that byte range with `Content-Length` and immutable caching. Otherwise rebuild that run's
index once and retry, then 404.

**Wall time for each metrics line:** the n-th line of `metrics.jsonl` is the n-th "write
group" in the event files (consecutive records with one step). Its time is the wall time
of the group's first scalar. For a live run the event records trail the JSON line by up
to about 6 s (the GIF is encoded after the line is written); until they arrive use the
time the daemon first saw the line. With no event file at all, interpolate between start
and end and mark the times as estimated. A logdir with two event files was resumed:
read them in filename-epoch order and flag the run `resumed`.

### 7.4 Run states

Evidence: live processes (7.5), files, and `queue.log`. First match wins.

| # | State | Evidence |
|---|---|---|
| 1 | `training` (shown as `starting` until the first metrics line) | a live `train.py` for this logdir |
| 2 | `scoring:<stage>` | no `train.py`, but a live scorer or a live `job.sh` for the name |
| 3 | `retrying` | live `job.sh`, no `train.py`, last `queue.log` event for the name is `RETRY` or `logdir moved`, and `logdir/<name>` is gone |
| 4 | `starting` | live `job.sh`, no `train.py`, no `DONE`, no `.train`; or `claimed/<name>` under 2 minutes old with nothing else |
| 5 | `done` | no live process and a done file with `exit_train=0`. `done-clean` if every `exit_*` is 0 (and `attempts=1`, `resumed=no` where present); otherwise `done-warn` |
| 6 | `failed` | no live process and a done file with `exit_train` not 0 |
| 7 | `refused` | no live process and `done/<name>.refused` newer than any `.done` |
| 8 | `interrupted` | no live process and: a logdir without `DONE` and no `.done`; or `.train` without `.done`; or `DONE` with neither |
| 9 | `queued` | in `queue.txt`, with no claim, logdir or done file. Position = order in the file. Annotate with `PAUSE`/`STOP`, "queue not running", or the last gate line |
| 10 | `unknown` | anything else |

`canary` is a flag, not a state: the batch is a canary batch, or the name contains
`canary`, or the seed is 999.

**Scoring stage.** Order: archive, health, eval, capture, recall, common. Prefer the live
process's script name: `analysis/archive_run.py`, `jobs/common/health.py`,
`eval_policy.py`, `analysis/ball_capture.py`, `analysis/ball_recall.py`,
`common_frames.py`. If only `job.sh` is alive (between steps) and the batch
`has_train_files`, use the first missing output in order: `results/<KEY>/<name>/run.json`,
`logs/<name>.health.txt`, `done/<name>.train`, `evals/<name>.json`, `capture/<name>.npz`,
`recall/<name>.json`, `common/<name>.json`. On older batches use processes only. Scoring
took about 8 minutes on a real run. Scorer command lines were not seen live; confirm them
when a run next reaches that phase.

**Attempts.** A run has an ordered list of attempts (one per trainer start), built from
`[job]` headers, `logdir/<name>.failed-*` / `.failed.<epoch>` / `.resumed-<k>` folders and
`queue.log`. The current attempt is the run's row; earlier ones expand under it with
their own curves and clips. A `.failed-*` folder holding only `NO_LOGDIR` is an attempt
with no data. A finished run can move back to `scoring` if someone re-runs the scorers.

**Times.** Job start = the attempt's `[job]` header (same as `run.json.started_at`).
Trainer start = the epoch in the event-file name (about 9 s later). Training finished =
`DONE` mtime. Whole job finished = done-file `end=`. Show job start and whole-job end;
the "training window" used for GPU averages runs from trainer start to `DONE`.

### 7.5 Processes

- **Trainer:** a process whose argv (read `/proc/<pid>/cmdline`, split on NUL) has an
  element equal to `train.py`. The element starting `logdir=` is the absolute logdir:
  run = its basename, batch root = two levels up. Guard against PID reuse by checking
  that the logdir holds an event file whose name contains this PID.
- **Job and queue:** `bash .../job.sh <name> <variant> <seed>` is the trainer's parent.
  `queue.sh` is alive if a process has `queue.sh` in argv and its cwd is the batch root.
  Its tmux session name can be found by walking parents to the `tmux` process.
- **Never use `flock`, and `/proc/locks` does not work here** (held locks are missing
  from it). To test a lock without touching it: it is held if any process has an fd whose
  `readlink` is `locks/<name>.lock`.
- **Children:** walk the tree by parent PID, recursively (about 35 processes per run:
  11 env workers, a compile pool with 20 workers, wandb, a resource tracker). Do not use
  process groups; wandb runs in its own session.
- **CPU:** the change in `utime + stime` (`/proc/<pid>/stat` fields 14 and 15, 100 ticks
  per second) over the poll interval, summed over the tree.
- **RAM:** sum `RssAnon` from `/proc/<pid>/status` over the tree and label it "private
  RAM". Plain RSS double-counts shared memory, and `smaps_rollup` costs about 100 ms per
  read on a 5 GB trainer, which would break the CPU budget. Do not use it.
- **Scorers** never have `train.py` in argv; they name the run with `--logdir <L>`,
  `--name <name>` or `--out .../<name>.json` (script only).

### 7.6 Config fields to show

From `<logdir>/.hydra/config.yaml`. The file keeps interpolations as text
(`trainer.steps` is the string `${env.steps}`), so read these concrete paths only:

| Field | Path |
|---|---|
| issue, purpose, variant, notes | `run.issue`, `run.purpose`, `run.variant`, `run.notes` |
| seed | `seed` |
| game | `env.task` |
| total steps | `env.steps` (a float; cast to int) |
| cadences | `trainer.eval_every`, `trainer.update_log_every` |
| model size | `model.deter`, `model.hidden`, `model.discrete`, `model.rssm.stoch` |
| module toggles | `model.carry_memory.enabled`, `model.slot_memory.enabled`, `model.frame_diff.enabled`, `model.frame_diff.feed_gru`, `model.detail_stream.mode` |

`.hydra/overrides.yaml` is a list of `key=value` strings and is the best "what this run
changed" view; show it first.

Fallbacks. Variant: `run.variant`, then `+run.variant=` in the overrides, then
`variant=` in the `[job]` header, then the `queue.txt` line. Seed: `seed` in the config,
then the overrides, then `run.json.seed`, then the name's trailing `_s(\d+)`. The name
prefix is **not** always the variant (`gh434a_100k_s10` is variant `slots`;
`fd_nogru_200k_s10` is `framediff`), so keep the name as a label and never overwrite
`run.variant` with it. Compare view groups by variant by default, with a toggle to group
by "name without the seed" for batches like `gh434` where one variant has several
configurations.

### 7.7 Health rules (evaluated on each new metrics line)

| Rule | Badge |
|---|---|
| Any key starting `train/`, or `fps/fps`, is NaN or inf (the rule `health.py` aborts on) | red |
| Any other key is NaN or inf | red |
| `train/opt/grad_scale <= 1`, or under 1/1000 of the run's median | red |
| No finite `train/loss/image` after the first training line; no `open_loop` clip after it | red |
| `eval/worker_restarts > 0` | amber |
| Mean of the last 3 eval scores not above the game's random baseline (`atari_pong` = -20.7), once 3 evals exist | amber, never red (early Pong sits at -21) |
| Median fps more than 30% away from sibling runs in the batch | amber |
| Log shows `Traceback (most recent call last):`, `Error executing job with overrides` or `EnvWorkerDied` | red |
| Log shows `!!! EVAL ENV WORKER DEAD`, `Recompiling function`, a recompile-limit hit, or a CUDA-graph skip phrase | amber, with a count |
| After the job: `attempts=2`, `resumed=yes`, `exit_health=3`, any scorer exit not 0 or -1 | amber (`done-warn`) |

**Stalled** (state `training`, trainer alive, no `DONE` yet): age of the last complete
metrics line over 6 minutes = amber, over 15 minutes = red. Normal gaps: median 31 s,
longest seen 225 s. During scoring use the `post.log` mtime with a 10-minute amber.
These thresholds are a proposal from one run; keep them in the config file.

**Died:** state was `training`, the trainer is gone, there is no `DONE`, and no `job.sh`
is alive for the run = red "process died" (it becomes `interrupted`).

## 8. API

JSON is produced by serde_json. Arrays of numbers are columnar. serde_json will not
write NaN or infinity, so the store maps non-finite values to `null` on the way in.

| Route | Returns |
|---|---|
| `GET /` | HTML with inlined CSS and inlined boot snapshot. `Cache-Control: no-cache`. |
| `GET /assets/<hashed>` | JS and other static files, pre-compressed, `immutable, max-age=1y`. |
| `GET /api/snapshot` | The boot snapshot: batches, run summaries (with a 40-point eval sparkline each), current system sample, last 10 min of system samples, open events, server time, schema version, last `seq`. |
| `GET /api/runs/<id>/series.bin` | Every metric key of one run in one binary body: a 4-byte length, a small JSON header (`[{key, n, offset}]`, plus the step-times block), then little-endian Float64 arrays padded to 8 bytes. The UI wraps each block in a `Float64Array` without copying. NaN marks a missing or non-finite point. |
| `GET /api/runs/<id>/config` | Overrides first, then the flattened full config. |
| `GET /api/runs/<id>/log?file=&before=&limit=` | A chunk of older log lines for backscroll. |
| `GET /api/sys?from=&to=` | System history at the best resolution for the span, columnar. |
| `GET /clip/<run_id>/<tag>/<step>.gif?v=<wall_time>` | GIF bytes sent straight from the event file's byte range (or from an extracted file if one exists). `immutable, max-age=1y`. |
| `GET /clip/<run_id>/<tag>/<step>.gif?dl=1` | The same GIF bytes with `Content-Disposition: attachment; filename="<run>_<tag>_<step8>.gif"`. |
| `GET /clip/<run_id>/<tag>/<step>.mp4?scale=N` | The clip as MP4, converted on first request and cached (section 9.11). Sent as an attachment. |
| `GET /api/health` | Daemon self-check: uptime, loop lag p50/p99, RSS, CPU, collectors' last run, client count. |
| `WS /ws` | Deltas (below). |

### WebSocket messages

Server to client. Every message has `seq` (increasing integer) and `t` (type):

| `t` | When | Payload |
|---|---|---|
| `hello` | on connect | schema version, current `seq` |
| `sys` | every 1 s | one system sample |
| `run` | on change | `id` + only the changed summary fields |
| `batch` | on change | `id` + changed fields (counts, slots, paused, ETA) |
| `pt` | new metrics line, any run | `id`, `step`, `wall`, `{key: value}` |
| `clip` | new clip indexed, any run | `id`, `tag`, `step`, `v`, `bytes` |
| `log` | new lines, subscribed run only | `id`, `file`, `lines[]`, batched every 250 ms |
| `proc` | every 2 s, subscribed run only | process stats |
| `ev` | new event | severity, kind, text, run/batch id, time |

Client to server: `{"t":"sub","run":id,"log":file}`, `{"t":"unsub"}`,
`{"t":"resume","seq":n}`.

Reconnect: the server keeps the last 5000 messages. On `resume` it replays what the
client missed, or says `resync` and the client refetches `/api/snapshot`. Each client
has a bounded send queue; if it fills, `sys` messages are coalesced and the client is
resynced rather than letting memory grow.

## 9. UI

### 9.1 Screen map

```
┌─ top bar (always visible) ─────────────────────────────────────────────────────────┐
│ GPU 88% ▁▃▆█▇  22.3/32.0 GB  63 W  67°C  2067 MHz │ CPU 21% │ RAM 30/78 GB │        │
│ disk 412 GB │ 3 running / 3 slots │ batch ETA ~Mon 02:10 CT │ 17:42:08 CT │ ● live  │
├─ run table ───────────────────────┬─ detail of selected run ───────────────────────┤
│ / filter                          │ carry_s10   ● TRAINING   158k / 410k   38%     │
│ ▾ gh395_mem_rerun · 693c16b       │ variant carry · seed 10 · GH-395 · attempt 1   │
│   6/25 done · 3 running · 16 queued│ started 16:27 CT · elapsed 51m · ETA ~1h 18m   │
│   ● carry_s10      ███░░ 38% -12.4│ fps 54 (avg 52) · GPU 86% whole, ~3 sharing     │
│   ● framediff_gru  ███░░ 36% -15.0│ ┌─ dream vs real ──────────┐ ┌─ eval game ───┐  │
│   ● bundle_s11     ██░░░ 34% -17.2│ │ real                      │ │               │  │
│   ✓ bundle_s10     █████ 2h29 +8.1│ │ model                     │ │               │  │
│   ✓ slots_s10      █████ 2h31 +3.4│ │ error                     │ │               │  │
│   ○ carry_s11      queued         │ └───────────────────────────┘ └───────────────┘  │
│ ▸ gh436_framediff_followup (3)    │ step ├──────●────────────────┤ 155k   [ live ]  │
│ ▸ gh434_slots_tracking (10)       │ ┌ eval score ┐ ┌ win rate ┐ ┌ total loss ┐      │
│ ▸ ...                             │ ┌ world model ┐ ┌ actor-critic ┐ ┌ fps ┐        │
│                                   │ ─ log ─ train │ post │ queue │ console ───────  │
│                                   │ [155264] train/loss/dyn 4.1 / ...               │
└───────────────────────────────────┴────────────────────────────────────────────────┘
```

Three views, switched without a page load: **Runs** (above, the home), **Compare**,
**System**. The URL hash holds the view, the selected run and the pins, so a link
reopens the same screen.

### 9.2 Top bar

Left to right: GPU utilization (number + 60 s sparkline), GPU memory (used/total with
a thin bar), power, temperature, clock (amber on throttle hint), CPU % (hover shows 20
per-core bars), RAM used/total, disk free (amber under 50 GB, red under 20 GB), running
count / slots, queue state (`RUNNING`, `PAUSED`, `STOPPING`, `IDLE`), batch ETA, clock
in CT, connection dot.

Connection dot: green = a message arrived in the last 3 s; amber = reconnecting; red =
no data for over 5 s, with "last update N s ago". When red, every live number on the
page is dimmed. A stale number must never look live.

### 9.3 Run table

- Grouped by batch, newest first, the live batch pinned on top and expanded. Other
  groups start collapsed.
- Group header: job folder, batch sha (if any), issue, counts by state, batch progress
  bar, batch ETA.
- Row: state glyph, name (variant as a coloured chip, then seed), progress bar and
  percent (or duration when done), eval score (last; best on hover), fps, ETA, health
  badge, eval-score sparkline, loss sparkline.
- Queued runs are listed dimmed in queue order, with the queue's current reason for
  waiting on hover.
- A run with earlier attempts shows an attempt count; expanding it lists the failed or
  set-aside attempts, each openable like a run.
- Sort by any column. Default: state (running, scoring, failed, queued, done), then
  start time.
- Filter box understands `variant:carry`, `seed:10`, `state:failed`, `issue:GH-395`
  and free text. Filtering is local and instant.
- Rows are windowed (only visible rows are in the DOM) once there are over 200.

State glyphs and colours (tokens in 9.9): running = `--live` dot (slow pulse), scoring =
`--real` dot with the stage name, done = `--ok` check, failed = `--error` cross,
retrying = `--error` loop, interrupted = `--error` ring, queued = `--fog` ring, refused
= `--fog` slash, canary = small "c" tag beside the glyph.

### 9.4 Run detail

1. **Header.** Name, state pill (with the scorer stage while scoring, and the exit code
   when failed), attempt number, variant, seed, issue, code sha, start time, elapsed,
   ETA with finish time, step of total, fps now and average, whole-GPU average with the
   sharing count. Copy buttons for the logdir path, the `tmux attach -t <session>`
   command and a `tensorboard --logdir` command. Copy only; the viewer runs nothing.
2. **Clips.** Left, large: `open_loop` drawn at an integer scale with
   `image-rendering: pixelated`, with row labels "real / model / error" and the caption
   "frames 1-5 reconstruct; from frame 6 the model predicts from actions alone". Right:
   `eval_video`. Tabs swap in `eval_open_loop` and `train_video` (fetched only when
   opened). Clips are plain `<img>` elements showing the GIF, so decoding stays off the
   main thread.
   **Step slider** under the clips: one tick per step that has a clip. The right end is
   "live". While on live, a new clip swaps in when it arrives (already prefetched).
   Dragging left shows older clips so Owen can watch play improve; `L` returns to live.
   Neighbouring steps are prefetched as the slider moves. Both clips follow the slider
   and show the nearest step at or before it.
   Before the first clip exists: a placeholder saying when it is due.
3. **Charts.** A grid of uPlot charts with one shared crosshair, drawn in the
   world-models matplotlib house style (9.9.1). Default panels:
   eval score (with best marker, and training-game score faint behind), win rate, total
   loss, world-model losses (dyn, rep, image), actor-critic (policy, value, action
   entropy), fps. An "all metrics" section lists every other key grouped by prefix, with
   a search box. Controls: x axis = env steps or wall time (`t`), smoothing off / 0.6 /
   0.9 (`s`), log y (`y`), drag to zoom, double-click to reset. A vertical marker on
   every chart shows the slider's step, tying clips to curves.
4. **Machine during this run.** GPU utilization, memory and power over the run's time
   span, with markers where other runs started or ended. Process stats: CPU %, RAM,
   threads.
5. **Log.** Tabs: train log, post log, queue log, console. Follows the tail unless the
   user scrolls up; a "jump to live" chip appears then. Lines containing `Traceback`,
   `Error`, `nan`/`inf`, `FAILED`, `RETRY` or starting with `[job]` are tinted. Local
   text filter. At most 5000 lines kept; older lines load on scroll.
6. **Config drawer** (`i`). The overrides first, then the full config as a searchable
   tree. With a pinned run, shows only the keys that differ.

### 9.5 Compare view

- Runs come from pins (`x` on a row) or "whole batch".
- Charts as in the detail view, full width, drawn exactly like the repo's eval figure
  (9.9.1): one colour per variant, every seed a thin line, the mean a bold line, the
  legend saying `(mean of n seeds)`. `m` adds the min-max band Owen first asked for,
  drawn only where at least two seeds have data. Eval metrics line up exactly (every
  10000 steps); training metrics are bucketed to the nearest 5000 steps before
  averaging. The mean stops at the last step that every seed in the group has reached.
- Table under the charts: variant, seeds done / total, final eval score mean, sd, min,
  max, best. Always show the spread, never the mean alone.
- **Side-by-side clips:** the pinned runs' clips in a row, driven by one shared step
  slider, so Owen can watch several agents play at the same point in training.

### 9.6 System view

Full-width history of GPU utilization, memory, power, temperature, clock, CPU, RAM,
swap and disk, with a span picker (15 min, 1 h, 6 h, 24 h, 7 d) and coloured bars
underneath showing which runs were alive when. Hovering a run's bar highlights it.

### 9.7 Keyboard

`j`/`k` move, `Enter` or `o` open, `/` filter, `x` pin, `c` compare, `g r` runs,
`g s` system, `1`-`4` clip tabs, `[`/`]` step the slider, `L` live, `t` axis, `s`
smoothing, `y` log scale, `b` paper/dark charts, `m` min-max band, `d` download, `i`
config, `e` events, `p` performance overlay, `?` help,
`Esc` close. Every key acts on local state and responds in the same frame.

### 9.8 Alerts (in the page only)

Events: run started, run finished, run failed, retry started, NaN or inf seen,
grad-scale collapse, stalled, process died, batch finished, queue paused or stopped,
disk low, possible throttle, GPU data unavailable.

Shown as: a toast (5 s, click to open the run), an entry in the events drawer (`e`),
a health badge on the row, and the tab title, for example `(3▶ 1✗) Run Viewer`. The
favicon turns red while any failure is unacknowledged. Desktop notifications are
offered in settings only when the page is in a secure context (localhost forward).

### 9.9 Visual design (Owen approved this look from a mockup on 6 Dec 2026)

**The idea.** Colour speaks the project's own words: **real**, **dream**, **error**.
The dream strip is the one loud element on the page; everything around it is quiet.

Tokens (CSS variables on `:root`):

| Token | Value | Used for |
|---|---|---|
| `--abyss` | `#0E1320` | page background (deep blue-black, not neutral grey) |
| `--trench` | `#151C2E` | selected row, raised surfaces |
| `--rule` | `#243049` | hairlines, slider track, borders |
| `--foam` | `#E6ECF5` | primary text and numbers |
| `--fog` | `#8E9BB3` | secondary text, labels, queued rows |
| `--real` | `#F2B84B` | the real game: "real" row label, score and win-rate lines of a single run |
| `--dream` | `#8B93FF` | the model: "dream" row label, world-model loss lines of a single run |
| `--error` | `#FF5C7A` | "error" row label, failures, red health badges |
| `--live` | `#5CC8F0` | running state, the "live" chip |
| `--ok` | `#5FD39A` | done state, connection dot |

Amber (`--real`) doubles as the warning colour for amber badges and scoring state.
State is always shown by shape **and** colour (dot, ring, check, cross), never colour
alone.

**Type.** One family for the interface: **Recursive**, self-hosted, Latin subset, two
static cuts: Sans Linear for labels, Mono Linear for every number (so digits never
jitter; also set `font-feature-settings: "tnum"`). Weights 400 and 560 only. Sizes: 11
(captions, log), 12 (table, labels), 13 (detail body), 20 (run name). Chart text uses
DejaVu Sans (9.9.1). All three font files together are 75 KB or less, are preloaded,
use `font-display: swap`, are cached as immutable, and never block first paint. Charts
redraw once when `document.fonts.ready` resolves.

**Layout and detail.**

- Dense: 24 px table rows, 8 px spacing grid. Panes are separated by 1 px `--rule`
  lines. No shadows, no gradients, no card-per-item. Corner radius 3 px on controls,
  0 on panes.
- Run rows: a 3 px variant-colour tick before the name, the seed in `--fog`, and the
  progress drawn as a **2 px line along the bottom of the row** in the variant colour.
  No fat progress bars.
- The dream strip sits on pure black, scaled by whole numbers only, with
  `image-rendering: pixelated`. Row labels "real", "dream", "error" sit to its left in
  their three colours.
- Sentence case everywhere. No all-caps labels. No strings of items joined by dots;
  use spacing and hairlines.
- Motion: the running-dot pulse, and a 120 ms cross-fade when a clip swaps. Nothing
  else moves by itself. Respect `prefers-reduced-motion`.
- Minimum window width 1280 px. Below that the detail pane takes the full width and
  the table becomes a drawer.

### 9.9.1 Chart style: the world-models matplotlib house style

Owen wants the charts "as close to the matplotlib graphs as possible". Copy the repo's
own style, `$WM/analysis/style/world_models.mplstyle`, and the plotting rules in
`$WM/analysis/batch_summary.py` (the eval figure, about line 1139). A reference image
is `$WM/jobs/gh395_mem_practice/out/report/batch_eval.png`: put a viewer chart beside
it and they should look like the same figure.

Sizes below are matplotlib points converted at the style's 110 dpi (1 pt = 1.53 px).

| Element | Rule |
|---|---|
| Axis lines | left and bottom only (no top, no right), 1.2 px, colour `#8a8a8a` |
| Ticks | pointing outward, 5 px long, 1.2 px wide, same grey; tick labels 12 px in that grey |
| Tick values | "nice" steps (1, 2, 2.5, 5 times a power of ten); 5% padding beyond the data on both axes; env steps written `0`, `50k`, `1M`; a true minus sign on negatives |
| Title | 14 px, centred above the axes, colour `#333333` |
| Axis labels | 12 px, `#333333`; the y label is rotated |
| Legend | 11 px, **no frame**, inside the axes in the emptiest corner, a short line sample then the label, for example `bundle (mean of 3 seeds)` |
| Grid | none |
| Font | DejaVu Sans (matplotlib's default), self-hosted Latin subset |
| Single-run line | 2.3 px (matplotlib's default 1.5 pt) |
| Compare view | each seed a 1.5 px line at 40% opacity; each variant's mean a 3 px line; round joins |
| Baseline | the game's random score as a dashed grey 1.5 px line (dash 5.6 px, gap 2.4 px), in the legend as `random -20.7` |

**Variant colours** are the repo's `CONDITION_COLOURS`, given to variants in sorted-name
order within a batch, exactly as `batch_summary.py` does:
`#1f5fbf #f47230 #00b894 #f2a600 #ee7fac #008a17`. With more than six variants, pin
fewer or group by something else; do not invent a seventh colour.

**Two surfaces, one key.** Charts are dark by default; `b` flips every chart to paper
and back, and the choice is remembered.

| | Paper (identical to the reports) | Dark (default) |
|---|---|---|
| Background | `#ffffff` | `--abyss` |
| Axes and ticks | `#8a8a8a` | `--fog` |
| Title and labels | `#333333` | `--foam` |
| Variant colours | the six above | lightened: `#5B9BFF #FF8A4C #2ED3AE #F7B733 #F49AC1 #3DBE55` |
| Single-run charts | `#1f5fbf` | `--real` for game charts, `--dream` for world-model charts |

The lightened dark set is a proposal and has not been checked. Before shipping, check
it for colour-blind separation and for contrast against `--abyss`, the way the repo's
colours were checked, and adjust the values if it fails.

**What the viewer adds on top of matplotlib** (kept outside the axes so the figure
stays clean): a hover crosshair with the values shown in a readout row under the title;
the thin vertical step marker tied to the clip slider; drag to zoom. In compare view,
`m` adds a faint min-max band (12% opacity) behind each variant's seed lines; it is off
by default because the house figures do not have it.

### 9.10 Frontend structure

```
web/src/
  main.ts            reads the inlined snapshot, mounts, opens the WebSocket
  store.svelte.ts    the single state store; applies snapshot and deltas
  ws.ts              connect, resume, resync, backoff (0.5 s to 5 s)
  api.ts             fetch + in-memory LRU for series, config, log chunks
  worker.ts          Web Worker: binary series decode, band maths, smoothing, log filter
  prefetch.ts        hover/focus intent prefetch for series and clips
  format.ts          numbers, durations, CT times
  keys.ts            keyboard map
  views/Runs.svelte  Compare.svelte  System.svelte
  parts/TopBar  RunTable  RunRow  RunDetail  Clips  StepSlider  Chart  Sparklines
        LogView  ConfigDrawer  EventsDrawer  Toasts  PerfOverlay  Help
  styles.css         variables, layout, no framework
```

The performance overlay (`p`) shows: frames per second, worst frame in the last 10 s,
WebSocket message age (server send time to paint), messages per second, and the timing
of the last run selection. It is the tool for checking section 3 by eye.

### 9.11 Downloads

Every chart and every clip has a small download button (also `d` on the focused chart
or clip). Downloading reads data; it changes nothing about a run.

**Charts** (made in the browser, instant, no server work):

| Format | What you get |
|---|---|
| PNG | The chart at 2x its on-screen size, in the surface now showing (dark or paper). A "paper" option in the menu forces the white report look. |
| SVG | Vector, always in paper style, text kept as text (DejaVu Sans with a generic fallback), for papers and slides. |
| CSV | The plotted numbers: `step`, `wall_time` (ISO, CT offset), then one column per line. In compare view: one column per seed plus one mean column per variant. |

- The exported image is the figure only: title, axes, labels, legend, lines, baseline.
  No crosshair, no step marker, no page chrome.
- PNG and SVG must match what is on screen. Use one layout routine for both (uPlot's
  computed scales and ticks feed a small SVG writer and the off-screen 2x canvas).
- File name: `<run or batch>_<metric>_<YYYYMMDD-HHMM>.<ext>`, with `/` in metric names
  turned into `-`.

**Clips:**

- **GIF:** the original bytes exactly as the trainer wrote them (`?dl=1`). Instant.
- **MP4:** converted by `ffmpeg` on the Spark when asked, then cached.
  - Pixels are enlarged by a whole number with nearest-neighbour scaling so they stay
    crisp. Default scale: the smallest whole number that makes the short side at least
    512 px (64 px clips become 8x, the 384x192 dream strip becomes 4x). `scale` is
    clamped to 1-16.
  - Command shape (verify flags against the installed ffmpeg 6.1.1, and that `libx264`
    is in `ffmpeg -encoders`):
    `nice -n 19 ffmpeg -loglevel error -f gif -i pipe:0 -vf scale=iw*N:ih*N:flags=neighbor -c:v libx264 -preset veryfast -crf 18 -pix_fmt yuv420p -movflags +faststart -threads 2 <temp file>`
  - The GIF goes in on stdin. ffmpeg is never given a path inside world-models. The
    output is written to a temp file in the cache folder and renamed when complete.
  - One conversion at a time; others wait in line. 60 s timeout. The frame rate of the
    GIF (16 fps) is kept.
  - ffmpeg is the **only** program the daemon ever starts. Its arguments are fixed
    apart from the clamped whole-number scale; nothing from a request is passed through
    as text.
  - The button shows "converting" until the file is ready, then the browser download
    starts. Target: an `open_loop` clip ready in 3 s or less (not measured yet).
  - If ffmpeg is missing or fails, the MP4 option is greyed out with the reason; GIF
    download still works.

## 10. ETA

- **Run rate** = env steps per wall-clock second over the last 30000 steps of
  `step_times`, so eval pauses are included. Fallback when there is too little history:
  the latest `fps/fps`.
- **Run ETA** = remaining steps / rate, plus a scoring allowance = the median of
  `total_seconds - train_seconds` over finished runs of the same batch (0 if none yet).
- **Batch ETA** = simulate the queue: the running runs' ETAs, then the queued runs in
  order through `SLOTS` slots, each taking the median duration of this batch's finished
  runs (fallback: the mean projected duration of the running ones), plus the 90 s
  start gap `queue.sh` uses. Recompute when a run changes state or every 60 s.
- All ETAs are shown with "~". While a batch is paused the batch ETA shows "paused".

## 11. Build order

Each milestone ends with something Owen can open and use. Commit after each.

| # | Milestone | Done when |
|---|---|---|
| 0 | Scaffold | Repo initialised, `SPEC.md` committed, `scripts/install.sh` written. **Ask Owen before installing Rust and Node, and before enabling the service.** Check `cc --version` first. |
| 1 | Machine monitor | Daemon serves the top bar and the System view live at 1 Hz from the laptop. Glitch filter and SQLite history work. |
| 2 | Runs | Discovery, state, metrics tails, run table, detail header, charts, ETA, for the new batch layout. Verified against the live batch. |
| 3 | Logs and clips | Log tail and backscroll. Event-file index, byte-range clip serving, clips panel, step slider, prefetch. GIF and MP4 downloads. |
| 4 | Archive and compare | Flat layout and `results/` readers, compare view in the house chart style, side-by-side clips, config drawer. Chart downloads (PNG, SVG, CSV). |
| 5 | Health and alerts | Health rules, stalled/died detection, events drawer, toasts, tab title. |
| 6 | Speed gate and install | `perfcheck` passes every budget in section 3. Service installed and survives a daemon restart. README written. |

Not in v1 (keep the design open for them, build none of them):
real-time frame stream from a trainer hook; GIF to WebM transcoding; a generic adapter
for other ML projects; phone layout; light theme; a Rex pane; a service worker; any
control action. (HTTPS support is in v1 but off until Owen supplies a certificate.)

## 12. How to verify

### Tests (`cargo test` for the daemon, `vitest` for the UI store, band maths and formatters; no GPU, no network)

- Parsers: golden tests on real sample lines for every format in section 7, including
  bare `NaN`, a truncated last line, and an unknown line.
- State machine: a table of file/process evidence to expected state, both layouts.
- Tailers: append in pieces, truncate, replace the file (new inode); a half-written
  TFRecord is not consumed.
- `tfevents.rs`: build a small event file in the test with known GIF bytes; the index
  offsets and lengths return exactly those bytes. One extra test, run only when the
  real archive is present, compares the index of a finished run against the GIFs that
  `extract_videos.py` already wrote under `out/**/results/<issue>/<name>/media/`
  (bytes must be equal). Skip it cleanly otherwise and report the skip.
- Read-only guard: a test scans the source and fails if `File::create`, `OpenOptions`,
  `fs::write`, `fs::rename`, `fs::remove_*` or `flock` appears outside `db.rs` and
  `config.rs`, or if any module other than `fsread.rs` opens a path under a source root.
- Glitch filter, throttle hint, ETA and variant-band maths: unit tests with fixed inputs.
- API: snapshot shape, delta replay after `resume`, `resync` when too far behind, Host
  and Origin rejection.
- Downloads: the GIF download is byte-equal to the indexed clip; the MP4 route returns a
  playable file with the expected enlarged size (skip cleanly, and say so, if ffmpeg is
  missing); `scale` outside 1-16 is clamped; the SVG export of a fixed chart matches a
  stored snapshot; the CSV has the expected columns and row count.
- Chart style: place an exported paper PNG beside
  `$WM/jobs/gh395_mem_practice/out/report/batch_eval.png` for the same batch and confirm
  by eye that axes, ticks, fonts, line weights, colours and legend match. Record the
  comparison in the README.

### Speed (the `perfcheck` binary, run on the box and from the laptop)

- Starts the daemon on a spare port against (a) the real archive and (b) a fake batch
  from `fake_run.py` appending at 10x real speed.
- Measures: time to ready, `GET /` time and compressed size, bundle size, series fetch
  time, clip fetch time for a 2 MB clip, disk-to-WebSocket latency for a metrics line,
  a log line and a clip, loop lag p99, daemon CPU and RSS over 5 minutes with 3 clients.
- Prints a table against section 3 and exits non-zero on any miss.
- The frame-time and click-to-paint budgets are checked in the browser with the `p`
  overlay and recorded in the README with the date.

### End to end, against the live batch

1. `tmux ls` shows a batch session (for example `mem-rerun`). Open
   `http://cthulhu-wsl:7878` on the laptop.
2. The running rows match `ps -eo pid,args | grep train.py`. Each row's step matches
   `tail -n 1` of that run's `metrics.jsonl` within 2 s.
3. The top bar matches `nvidia-smi --query-gpu=utilization.gpu,memory.used,power.draw,temperature.gpu --format=csv` taken in the same second.
4. The newest dream clip in the UI is byte-identical to what `extract_videos.py` would
   give for that step (compare with a finished run, where the file already exists).
5. Finished runs show the same exit codes and durations as their `done/<name>.done`.
6. `systemctl --user status runviewer` shows memory under 200 MB; `top` shows the
   daemon near 0-1% CPU; `nvidia-smi` does not list the daemon.
7. `ls -l /proc/<daemon pid>/fd` shows no file under the world-models tree open for
   writing, and the read-only guard test passes.
8. Restart the daemon mid-batch: the page reconnects by itself within 5 s, no data is
   lost, and no duplicate points appear.
9. `rex forward open 7878` from the laptop opens the same page through Rex.
