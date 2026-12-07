# PROGRESS (Turing v2)

Evidence log for the checkpoints in `docs/design/DESIGN.md` Part H. Each entry has what was built,
the exact commands used to check it, and the numbers they printed. Newest first.

## 7–8 Dec 2026, overnight: H4 morning prototypes (phase 0 spikes 0.1 part, 0.2, 0.3, 0.8)

Owen's summary: `prototypes/TRY-ME.md`. The full evidence for each prototype is in its own
`prototypes/<name>/RESULTS.md`. This entry records what was checked and how.

**Environment caveat for every number below.** No one was logged in to the Windows desktop.
Windows throttled windows (presents every ~113–250 ms, 1024x768 cap; processes started from WSL
ran in session 0 "Services"). The WSLg compositor (weston) segfaulted every ~105 s, with
5,000+ entries in `/mnt/wslg/stderr.log`. **So no checkpoint's windowed budget is verified.**
`TuringPrototypes\bench-all.cmd` re-runs them on Owen's desktop. Builds overlapped (load average
~14), and three of Owen's own Python jobs (about 3 cores) ran the whole time.

### 0.1 Workspace and toolchain: partly done

- Done: `docs/design/DESIGN.md` and `docs/design/mockups/shell.html` copied in (commit `82f440b`).
- Done: libghostty-vt `vt-1.0.2` built on aarch64 with Zig 0.17.0 from the official tarballs
  (SHA-256 pinned), with Rust bindings from libghostty-rs master `89a9fb1`.
  - One command from a fresh clone: `prototypes/term/scripts/build-vt.sh`.
  - Test: `cd prototypes/term && cargo test --release` gives 7 passed. It feeds bytes, then reads
    back cells, colours, attributes, the cursor, wide chars, the alt screen, and a snapshot round trip.
  - It also cross-builds for `aarch64-windows`.
- Done: Windows-on-Arm cross toolchain, `prototypes/windows-env.sh` (llvm-mingw 20261202,
  `aarch64-pc-windows-gnullvm`, commit `cf4e631`).
  - Check: a wgpu 27 test .exe run on Windows listed `Dx12 / Vulkan / Gl: NVIDIA RTX Spark N1X`.
- **Not done:** the Appendix B workspace (`crates/turing-*`), moving runviewer into `crates/turingd`,
  ADR 0012, and moving legacy code into `legacy/`. The prototypes are separate Cargo workspaces
  under `prototypes/` on purpose, so parallel builds didn't share one lock file.

### 0.2 GPU chart and UI spike: built, budget unverified, Owen stop pending

The same slice was built in three stacks (spec: `prototypes/SPEC.md`):
- a Health pane with live data;
- a 10M-point chart (min/max LOD, pan and zoom);
- a board with FLIP approve and bounce-and-fall delete;
- the palette, focus dimming and an F12 perf overlay;
- `--bench out.json`.

| | GPUI (`ui-gpui`, `51e9cd8`) | custom wgpu (`ui-wgpu`, `9f34882`) | egui (`ui-egui`, `d6e6d93`) |
|---|---|---|---|
| Bench file | `results/bench-windows-disconnected-session.json` | `results/bench-win-offscreen.json` | `results/bench-glow-{1,2,3}.json` |
| Pan frame p50 / p99 | 3.36 / 7.16 ms (D3D11) | 2.87 / 23.88 ms (DX12, offscreen, waits for GPU) | 1.19–1.56 / 3.22–3.62 ms (GL) |
| Uncapped / no vsync | not offered by GPUI | 1.77 / 12.67 ms | 1.63 / 3.88 ms |
| Idle RSS | 110 MB | 239 MB (offscreen) | 115–118 MB |
| WASM | yes, 16.2 MB | yes, 5.5 MB | yes, 6.08 MB |

- Frame-time definitions differ: wgpu stops the clock when the GPU finishes; the others stop it when
  present returns. Each RESULTS.md says how it measured.
- `bench-all.cmd` (source in `prototypes/bench-all/`) runs all three, three times each, and prints one table.
- Owen stop: confirm the UI stack from the windowed numbers. The recommendation is in TRY-ME §6.

### 0.3 Terminal spike: built; offscreen budget met, windowed unverified

`prototypes/term` (`857f8b3`):
- `turingd` owns a pty and the true vt state. It listens on 127.0.0.1 only, with a 0600 token file.
- The client renders with wgpu, using its own libghostty-vt and mosh-style predictive echo (F2).

Command, re-run by the coordinator at 02:07 with no other builds running: `prototypes/term/bench.sh --quick`.

```
  echo delay    n     p50     p95     max    mean  miss rollbacks
   off     0   60    7.54    9.91   19.85    7.36     0         0
    on     0   60    3.81    7.36    8.01    4.12     0         0
   off    50   60   57.18   62.08   67.94   57.40     0         0
    on    50   60    3.59    6.04   19.15    4.03     0         0
   off   100   60  104.61  118.10  138.96  106.52     0         0
    on   100   60    1.87    7.69   31.76    3.25     0         0
frame_ms p50 1.99 p99 9.85
[seq 1 200000] PASS: client screen == daemon screen   (attach_ms=2.1)
[colour flood] PASS                                   (attach_ms=2.3)
[alt screen app] PASS                                 (attach_ms=1.5)
```

- Saved as `prototypes/term/results/20261207-0207-wsl-offscreen.json`.
- The ≤ 16 ms budget with echo holds at p50 and p95. The max reached 31.8 ms once (cause unknown).
- Not measured: a windowed run with real vsync, and a run from another machine over Tailscale.

### 0.8 Remote files and ports: note written, Owen stop pending

`prototypes/remote-files/NOTE.md` (`da0f9ea`) is measured over loopback, using a userspace delay proxy.
- Recommends (c): a turingd-served sync with local copies.
- Its tsync prototype's randomised test: 0 edits lost in 820 saves and 84 client crashes.
- Port detection by polling `/proc/net/tcp`: median 115 ms at a 250 ms poll.
- Owen stop: pick an option.

### Housekeeping checks (coordinator)

- Web builds are served from tmux sessions `gpui-serve` (8093), `ui-wgpu-serve` (8781) and
  `egui-serve` (8782), bound to 0.0.0.0. `curl http://100.102.41.25:<port>/` returned 200 for all three.
- One prototype briefly used a Windows scheduled task to open a window. Check:
  `/mnt/c/Windows/System32/schtasks.exe /query /fo csv | grep -i -E "turing|gpui|bench|..."` found none left.
- No `termpane.exe` processes were left (`tasklist.exe`, about 02:15).
- Nothing was pushed.
