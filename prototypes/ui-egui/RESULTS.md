# ui-egui: the slice in egui/eframe (speed baseline)

Status: **everything in the SPEC slice is built**, and it runs on **native
Windows on Arm** (OpenGL on the NVIDIA driver) and in a **browser (WASM)**.
It was **not seen running under WSLg tonight**, because WSLg's compositor kept
crashing (details below). The bench numbers below are from Windows while
Owen's Windows session was *disconnected*, so the frame-pacing numbers are not
real. Re-run the bench with a logged-in desktop.

## What was built

- `eframe 0.38` / `egui 0.38` (Rust 1.100), own Cargo workspace.
- Renderer: **glow** (OpenGL) by default. `--renderer wgpu` is also compiled in
  (wgpu 30). In WSLg `run.sh` sets `WGPU_BACKEND=gl`, because Vulkan in WSL is
  lavapipe (CPU only).
- Everything is painted by hand with egui's `Painter` (rects, meshes, galleys).
  egui widgets are used only for hit testing (`ui.interact`). Fonts: Inter
  Regular/Medium and JetBrains Mono, embedded. egui's bundled fonts are kept
  as a fallback for symbols such as arrows.
- Top bar: Panes/Agents segmented switch with a sliding thumb (160 ms, mockup
  spring). Ctrl+1 / Ctrl+2. "Agents" badge = Needs-you count. A search pill
  (opens the palette) and a gear icon (no action).
- Machine bar: All (selected, 6 % fill), cthulhu with a live GPU %, and "+".
- Panes view: a "cthulhu" header (dot, live "GPU nn%") above two panes side by side.
  - **Health**: a ring (focus colour) with the GPU %. Three rows (Memory, Temp,
    Power), each with label, detail, a 120-sample sparkline, value + unit and
    a thin meter. The values are **live random walks at 10 Hz**. Static
    "top jobs" rows as in the mockup. Footer "Healthy · 15 runs · up 12 days".
  - **Chart**: **10,000,000 points** (the SPEC formula, xorshift64 seeded with
    `0x9E3779B97F4A7C15`, noise amplitude 0.05, plus a slow sine
    `0.03·sin(x/4e5)`). Drag pans, the wheel zooms about the cursor, and a
    double-click resets. Axes with tick labels; y auto-fits the visible data.
  - Click a pane to focus it. Ctrl+Alt+arrows move focus. The unfocused pane
    fades to 50 % over 120 ms, and the focused one gets a 1.5 px focus-colour
    edge on its outer side.
- Agents view: **Working** and **Needs you** columns, using the mockup's cards
  (status icon, loop, CLI chip, age, question clamped to 2 lines, sparkline,
  machine + state, gate row with Approve/Deny).
  - **Approve** changes the button at once to a green "✓ Approved". After
    340 ms (the mockup's `fast+180`) the card moves to the top of Working with
    the mockup's FLIP: 624 ms, keyframes at 45 % (rises 26 px, scales to 1.04,
    tilts ±1.5°, shadow `0 22px 50px`), and its height morphs as the gate row
    goes. Other cards slide (480 ms) and never jump. A notice says "✓ Approved · loop.gate.approve".
  - **× on hover** (replaces the age) deletes. A ghost copy bounces up 24 px
    (cubic-bezier(.2,.9,.3,1), first 20 %), then falls past the bottom of
    the window (cubic-bezier(.5,0,1,.5)) with a random tilt (10–22°) and
    drift (20–70 px). It fades over the last 30 % and lasts 1056 ms. At 24 %
    the slot is removed and the cards below slide up. An "Undo" notice
    (5 s, also Ctrl+Z) drops the card back in from 48 px above (fade + scale .96 → 1).
  - "Reset board" is a palette action.
- **Ctrl+K palette**: centred, fades in with a 4 px rise over 100 ms. Typing
  filters (substring first, then fuzzy subsequence). Arrows + Enter, Esc, and
  mouse. Actions: Switch to Panes, Switch to Agents, Toggle perf overlay,
  Reset board, Reset chart view, Focus next pane, Run chart pan benchmark,
  Undo delete. Each row shows its shortcut.
- **F12 perf overlay**: shows frame time (last / p50 / p99 over 2 s), FPS,
  input→frame (last / p50), backend + adapter name, RSS, and the chart method.
- Easing: the mockup's `--ease` for motion "natural" is a damped spring
  (z = 0.88, w = 10) sampled at 41 points into CSS `linear()`. `anim.rs`
  computes the same 41 samples and interpolates between them, so the curve
  matches exactly, ~0.3 % overshoot included. Durations come from the mockup's `BASE` table.

### The 10M-point chart

`egui_plot` was not used. `chart.rs` builds a **min/max LOD pyramid** once
(block sizes 8, 64, 512, … built from the raw `f32`s; about 140–200 ms for
data + pyramid on the Windows build). Each frame splits the visible x range
into one bucket per **physical pixel column**. For each column it asks the
pyramid for min/max: whole blocks come from the coarsest level that fits,
and the two ragged ends recurse into finer levels. So a column costs
O(8 × levels), however many points it covers. **Every point counts. No subset
is drawn.** Each column becomes one 1-px quad (min..max, ±0.75 px) in a single
mesh. Each column also includes the previous point, so neighbouring columns
join up. When zoomed in below one point per column, it draws the real polyline
instead. Panning may go past the data ends (that space stays empty). The
full-range view costs about 1.2–1.6 ms of CPU per frame in total.

Memory: 40 MB of `f32` + ~11 MB pyramid.

## Commands

```bash
cd ~/code/research/Turing/prototypes/ui-egui
./run.sh                                 # WSLg (builds if needed). Args pass through.
./run.sh --bench out.json                # SPEC bench script -> JSON, then exits
./run.sh --bench out.json --no-vsync
./run.sh --screenshot out.png [--agents] [--palette] [--overlay]   # after 90 frames, exits
./run.sh --bench out.json --screenshot mid.png --shot-at 10.1      # screenshot mid-bench
./run.sh --renderer wgpu                 # wgpu (GL backend in WSLg)

./build-windows.sh    # cross-build aarch64-pc-windows-gnullvm, copies .exe + run-windows.cmd
                      # to /mnt/c/Users/oap17/TuringPrototypes/egui/
# On Windows: double-click turing-egui.exe or run-windows.cmd (same flags).

./build-wasm.sh       # wasm32 + wasm-bindgen 0.2.130 -> dist/
./serve.sh            # http://0.0.0.0:8782/  (python http.server, builds first if needed)
```

## Bench method (how the SPEC metrics map onto eframe)

- The script runs on a thread. It makes `egui::Event`s (PointerMoved every
  4 ms at 300 px/s as a 300 px zig-zag; button press/release; 20 wheel events
  50 ms apart; Ctrl+2; clicks on Approve and on ×; Ctrl+K; Text "r","e","s"
  50 ms apart) and stamps each with its creation time.
  `App::raw_input_hook` appends them to the frame's `RawInput`, the same
  event list egui-winit fills from real OS events. From there they go through
  egui's normal pointer, drag, hit-test and key handling. They do **not** go
  through winit or the OS.
- **frame_ms** = eframe's `frame.info().cpu_usage`: from the start of the
  frame (input gathering, `ui()`, tessellation, GL paint) to the end, but
  **without the swap/present call itself** (eframe excludes the vsync wait).
  Close to the SPEC's "until present returns" but not the same. Present time
  is estimated as frame start + cpu_usage.
- **interval_ms** = gap between the estimated present times of consecutive pan-phase frames.
- **input_to_frame_ms** = from an event's creation to the estimated present of
  the first frame that shows it. For pan and wheel, "shows it" means the
  chart's view actually changed. Other events count in the frame that
  consumed them. This **excludes compositor and display scan-out (not measured, unknown)**.
- **idle_rss_mb** = VmRSS (Linux) / working set via `GetProcessMemoryInfo`
  (Windows), read at the end of the 2 s idle phase.
- The JSON also has `board_after`, `palette_query`, `palette_top` and
  `chart_view`. They show the script really approved one card, deleted one,
  and typed "res". (All runs: gh moved to Working, nan deleted, the query
  was "res", and the top hit was "Reset board".)

## Numbers

### Windows on Arm, native .exe, glow (OpenGL 3.3, NVIDIA 621.40), vsync on: `results/bench-glow-{1,2,3}.json`

**Caveat:** Owen's Windows user session was **disconnected** (`query session`:
`oap17 … Disc`). Windows then capped the window to 1024×768 and showed
frames only about every **113 ms (~9 fps)**, even with `--no-vsync`. So
**interval_ms and input_to_frame_ms below come from that throttling, not from
egui.** frame_ms (CPU work per frame) is still meaningful.

| run | frame pan p50 / p99 | frame all p50 / p99 | interval pan p50 / p99 | input→frame p50 / p99 (n) | idle RSS | frames |
|---|---|---|---|---|---|---|
| 1 | 1.56 / 3.22 ms | 1.43 / 7.87 ms | 114.2 / 115.9 ms | 59.4 / 121.7 ms (1287) | 117.4 MB | 109 |
| 2 | 1.39 / 3.43 ms | 1.17 / 95.2 ms | 113.7 / 851.5 ms | 69.1 / 799.7 ms (1287) | 115.2 MB | 96 |
| 3 | 1.19 / 3.62 ms | 1.17 / 6.55 ms | 113.5 / 116.5 ms | 60.2 / 178.1 ms (1287) | 117.7 MB | 109 |
| no-vsync | 1.63 / 3.88 ms | 1.51 / 32.4 ms | 113.2 / 406.8 ms | 78.8 / 354.9 ms (1287) | — | — |

Other machine load during these runs: load average ~14 on 20 cores (other prototype builds).

### Linux / WSLg

**Not measured.** All night, WSLg's Weston segfaulted about every 105 s
(`/mnt/wslg/stderr.log`: "terminated with signal 11", 01:12 → 01:40, before
and after my runs), and `msrdc.exe` exited. With no RDP client attached, the
GL window never gets frame callbacks and sits blank. X11 (`DISPLAY=:0`) had no
socket in `/tmp/.X11-unix`. The Linux build compiles and starts. It prints
"Using the glow renderer" and then waits on the compositor. Expected path:
glow → Mesa `d3d12_dri.so` → GPU. The adapter line is printed at startup, but
whether it shows D3D12 is **unknown**.

### WASM

Yes. The browser build (glow/WebGL) was checked with headless Edge on
Windows using SwiftShader (software WebGL), via `http://localhost:8782/` at
1440×900: `results/shot-wasm.png` renders the full Panes view, 10M points
included. It was not checked in a GPU browser, and the bench does not run on
web (it needs a thread).

### Sizes and build times

| | |
|---|---|
| Linux release binary (stripped, glow+wgpu+wayland+x11) | 14.3 MB |
| Windows .exe (stripped, glow+wgpu) | 12.1 MB |
| `.wasm` (opt-level z, LTO, no wasm-opt) | 6.08 MB (2.47 MB gzip -9) + 154 KB JS |
| Clean release build, Linux, `CARGO_BUILD_JOBS=6` | 74 s (load avg ~14 from other builds) |
| Clean release cross-build, Windows, 6 jobs | 62 s |
| Data generation + LOD pyramid at startup | 127–199 ms |
| Idle RSS (Windows, after phase 1) | 115–118 MB |

## What failed / unknown

- **WSLg**: compositor crash loop overnight (above). Nothing rendered there,
  so there are no Linux bench numbers and no Linux RSS.
- **wgpu on Windows**: in the disconnected session, DX12 swapchain creation
  fails with `DXGI_ERROR_NOT_CURRENTLY_AVAILABLE (0x887A0022)`, and the
  default (all backends) hangs after enumerating adapters. It sees
  "NVIDIA RTX Spark N1X" on Dx12. It will probably work from a logged-in
  desktop (`set WGPU_BACKEND=dx12`, then `run-windows.cmd --renderer wgpu`).
  Unknown until then. glow works.
- Real frame pacing at 60 Hz, and true input→photon latency: unknown (see the caveat).
- Window size on Windows was capped at 1024×768 by the disconnected session.
  The layout adapts, but the reference screenshots are 1440×900.
- The synthetic events enter at egui's `RawInput`, not at winit/OS level.
  OS-to-app event delivery is not in the numbers.
- When the overlay is open, real-input latency is measured from the start of
  the frame that consumed the event. egui events carry no OS timestamp, so
  this undercounts.

## How close to the mockup

Compare `results/shot-panes.png` / `shot-wasm.png` with `reference/01-panes.png`,
and `results/shot-agents.png` with `reference/03-board.png`.

- **Colours, spacing, radii, type sizes**: very close. The tokens are taken
  from the SPEC, and the geometry was measured off the reference PNGs
  (pane/card padding, row heights, 12 px radii, the 1.5 px outer focus edge).
- **Text**: Inter and JetBrains Mono are used, but egui rasterises its own
  glyphs (grayscale AA, no hinting, no subpixel positioning). It looks slightly
  lighter and softer than Chrome's text. There are no OpenType features, so no
  explicit `tnum`; the numbers use JetBrains Mono, which is monospaced anyway.
- **Motion**: same curve (sampled spring) and the same durations and
  keyframes as `flipBoard` / `deleteCard`. The tilt is real rotation: egui
  shapes can't rotate, so the moving card is tessellated to meshes and its
  vertices are rotated. Text in a tilted card is resampled, so it is slightly
  blurry while it moves.
- **Not matched**: no backdrop blur on the palette (egui has none; it uses a
  96 % opaque fill instead). The view switch fades over 220 ms but skips the
  mockup's 0.985 scale. There are only the two board columns the SPEC asks for
  (the mockup also has Review/Settled). The rosie/nyarlathotep sections, the
  Runs/btop/terminal panes and the settings tooltip are left out. The icons
  are simple hand-drawn shapes, not the mockup's icon set.
- **Immediate mode**: it repaints on demand only, and at 10 Hz for the live
  data. It repaints continuously while anything animates, while the overlay
  is open, or during a bench.
