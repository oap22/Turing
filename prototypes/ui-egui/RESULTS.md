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

---

# v2: the whole Panes view (SPEC-v2.md)

v2 replaces the v1 Panes view with the mockup's full Panes view. It has
machine sections, split trees, five pane kinds, the v2 chart, and the
mockup's animations. Reference: `prototypes/reference/01-panes.png`.

## What works

- **Sections**: cthulhu, rosie, nyarlathotep. Each has a header with live
  metrics. The data drifts every 1 s with a seeded LCG and keeps 30 points of
  history.
- **Pane kinds**: Health, Runs, Chart, btop, Term. btop uses the Kanagawa
  Dragon ANSI colours, and its graphs are drawn as dot meshes. Term has a
  prompt, a boot log, typing, and canned replies (`ls`, `nvidia-smi`, ...).
- **Pane operations**:
  - split right / down (Ctrl+D, Ctrl+Shift+D)
  - close with a last-pane notice (Ctrl+W)
  - undo close within 60 s (Ctrl+Shift+T)
  - zoom (Ctrl+Shift+Enter, Esc)
  - focus moves (Ctrl+arrows)
  - Health to btop morph (the pane tool)
  - machine focus (chip menu or Alt+1..4)
  - view switch (Ctrl+1/2)
  - palette commands for all of the above
- **Animations**: these use the mockup's BASE durations and its sampled
  spring (z 0.88, w 10):
  - split grow (160 ms)
  - close with shrink and 0.97 scale (130 ms)
  - zoom (180 ms)
  - focus ring (120 ms)
  - morph crossfade
  - machine focus collapse
  - view crossfade with the 0.985 scale (220 ms)
  - the 520 ms entry stagger (55 ms per pane, 10 px rise)
  All of them can be interrupted.
- **Chart**: a port of the gpui model:
  - 3 arms x 5 seeds x 1M steps (15M points); the 2 arms shown are 10M
  - prefix-sum decimation, one value per pixel column
  - seed-mean line with a glow, and a 16 % band
  - crosshair with a Δ readout
  - carry4x stops at 750k steps

## Missing or faked

- **Stagger**: no blur (egui has no blur).
- **Sections**: the header add/close actions and the "add section" column
  are drawn but do nothing.
- **Polish**: no tooltips, no cursor trail in the terminal, and the icons
  are hand-drawn.
- **Machine bar keys**: they are **Alt+1..4**, not Ctrl+1..4, because
  Ctrl+1/2 already switch views.
- **On the web**: the browser takes Ctrl+W and Ctrl+D before the app sees
  them. Use the palette instead.
- **Spring retargeting**: velocity is not carried over. A retargeted spring
  restarts from its current value, like a retargeted CSS transition.
- **Runs width**: the cthulhu Runs grow is 1.25, as in the mockup and the
  reference PNG. SPEC-v2 says 1.1.
- **Bench is not a real-display number.** WSLg's Weston crashes about every
  105 s. An exe started from WSL runs in Windows session 0, which has no
  desktop, so it hangs. So `results/v2/bench-v2.json` comes from
  `--headless-bench`. That mode drives the real App at 60 Hz wall clock and
  does the egui UI pass plus tessellation, with **no GPU and no present**. The
  machine load average was about 70 during the run (other builds). Owen's
  `bench-all.cmd` gives the real numbers.
- **Screenshots** in `results/v2/` are offscreen renders. They use
  egui_kittest with wgpu on lavapipe (the CPU Vulkan driver), behind the
  `shots` feature: `cargo build --release --features shots --target-dir
  target-shots`, then `--offscreen --scene <name> --screenshot <png>`.

## Numbers (headless, throttled machine)

| metric | value |
|---|---|
| anim frames (2 passes of the script) | 432 |
| anim frame_ms p50 / p99 | 1.25 / 3.57 ms |
| anim dropped frames | 1 |
| input to first motion p50 / p99 (n = 34) | 26.8 / 36.4 ms |
| pan frame_ms p50 / p99 | 3.03 / 6.24 ms |
| idle RSS | 118 MB |
| chart data generation | 244 ms |

Input to first motion is about 1.6 frames. The input lands mid-frame; the
next frame sets the tween, and the frame after that shows the first moved
pixel. frame_ms is CPU work only.

## What was hard in this stack

- **No layout engine.** egui lays out widgets in a row or column, once per
  frame. A split tree with flex grow, animated sizes, and 8 px dividers that
  shrink away is all hand-written (`panes.rs` `layout` plus the tree helpers). So
  is every hit rect.
- **All animation state is mine.** egui has only `animate_bool` and
  `animate_value`, which are linear or eased and keyed by id. I use
  `animate_bool` once, for the 90 ms tool fade. Everything else is the `Tween`
  struct in `anim.rs`: the sampled spring, retargeting, per-pane close and
  scale, the stagger, and morph crossfades. I also need my own "is anything
  moving?" check to keep repainting.
- **Transforms are limited.** Scale and translate work through
  `Shape::transform` (one pane) or `set_transform_layer` (the view
  crossfade). Rotation needs tessellating to a mesh and moving the vertices
  by hand. There is no blur or backdrop filter at all.
- **Text and glyphs.** No bundled font has braille, so btop's graphs are
  painted as dots. Text is grayscale AA without hinting.
- **Pointer focus** (a pane takes focus on pointer-down, not on click) means
  reading the raw pointer state, because `Response::clicked` fires on
  release.
- **No offscreen or headless path.** Screenshots needed egui_kittest plus a
  software Vulkan driver. The bench needed its own headless loop
  (`headless.rs`).
- **Good parts**: immediate mode made the chart, the btop dot meshes, and the
  live data simple. The data is plain structs read each frame, with no
  invalidation. The Painter API is direct and fast: frames take about 1 ms of
  CPU. One codebase builds native Linux, Windows on Arm (gnullvm) and wasm.

## Size and build time

- `loc` 5011 lines of Rust in `src/` (v1 had 2384). **`loc_added_v2` 2627.**
- Incremental release builds on this 20-core box, under load:
  - Windows exe: about 20 s
  - wasm: about 35 s
  - a clean Windows cross-build: about 1 min
- wasm size: 6.2 MB.

## v2.1: open a run (SPEC-v2 §6)

Clicking an Agents card (or picking it from the palette: every card is listed, and
`~` filters to cards) opens the session view. A copy of the card grows from its slot to
the session area on the spring (`expand` 480 ms), and its contents fade (`fast`). At
55 % the session view fades in and its panes stagger in. Then the copy fades (`fast`).
The card's slot stays empty while the copy is in flight. Esc or the `‹` button plays
the reverse into the card's current rect. The `.wbar` has Overview / Batch / Runs.
Clicking a tab, Ctrl+Shift+[ / ], or Ctrl+1..3 slides the old area 20 px out and
fades it, and slides the new one in (`tab` 140). The three layouts are real split
trees in the same `Panes` code, so split, close, zoom, focus and resize all work
inside them. New pane kinds:
- **State**: the headline, the sub-line, and the "Batch cap reached" box. Continue or
  Stop here clears the ask, changes the mem-carry card's state line, and shows a notice.
- **Batch**: CI tracks, seed dots, mean tick, dashed MDE line, verdicts, axis and
  caption, using the mockup's `stats()`.

Ctrl+Y opens a floating quick-look Chart at inset 10 % / 12 %. It scales from 0.96
and fades (`float` 130). It works in every view, and Esc closes it first.

- **Missing or faked**:
  - The board has no card dragging in this prototype, so "click without a drag" is
    simply a click.
  - The expander has no glass blur.
  - The card's live sparkline is drawn from the GPU history.
  - Answering the ask rewrites the card's state text. The mockup re-renders the card
    without a visible change.
  - The workspace data is static, so carry4x stays at 75 % and "Running". In the
    mockup it advances every 0.7 s.
  - On the web, whether the browser takes Ctrl+Shift+[ / ] or Ctrl+Y first is
    untested.
- **Hard parts**:
  - Three views with their own crossfades replaced the single two-view tween.
  - The expander copy needs the card's shapes re-drawn into a clipped, growing rect.
  - Panes under the floating quick look must ignore the pointer. egui hit-tests by
    registration order, not paint layer, so the quick look registers last, and a
    `block` rect filters hover and press for the panes below.
  - Each workspace tab is a hidden section of the same tree code, and focus is
    remembered per tab.
- **Bench** (headless again; load average about 25): the anim script adds, per pass:
  open a run, Ctrl+Shift+] twice, Ctrl+Shift+[ once, Ctrl+Y on and off, and close.
  - anim: 772 frames, frame_ms p50 1.50 / p99 4.45, 4 dropped
  - input to first motion: p50 26.2 / p99 38.0 ms (n = 47)
- **Screenshots** in `results/v2/`:
  - `session-overview.png`
  - `session-batch.png`
  - `session-open-mid.png`: 240 ms in. The spring has the box nearly full size and
    the copy already faded.
  - `session-open-early.png`: 80 ms in, with the card copy visible.
  - `quicklook.png`
- **Lines**: `loc` 5858, so v2.1 added 847 (`loc_added_v2` is now 3474).
- **Builds**: Windows 27 s and wasm 49 s, incremental.

# v3: the whole mockup (shell.html) and PANES.md

v3 covers every item in `prototypes/MOCKUP-CHECKLIST.md` (270 IDs, including LIVE) and
in `prototypes/PANES.md`. Each one's status is in `CHECKLIST-STATUS.md`:

| | Mockup IDs | PANES lines |
|---|---|---|
| Done | 240 | 32 |
| Partial | 23 | 4 |
| Faked | 0 | 0 |
| Can't | 2 | 0 |

## What v3 added
- Runtime themes: 90 Ghostty themes, run through the mockup's `derive()` and `ensure()`.
  The app has a light mode, follows the system appearance, and crossfades between
  themes. The settings are saved: on native as `turing-mock-4.json`, on the web in
  localStorage.
- The mockup's Lucide icons, rasterised with resvg.
- The palette and all its pickers, menus, tooltips and notices. The board v3 adds
  drag, settle and delete with undo, incoming cards and a machine filter. Also new:
  the agent CLIs, the reconnect demo, and a dim on window blur.
- The settings window: 9 pages, theme cards, app icons, and an init.lua page that
  applies edits live.
- Onboarding: 5 steps with staggers, machine checks and a QR code.
- The machine bar in all five positions, with a sliding thumb.
- Section hover actions (+ and ×).
- All four focus ring modes: Glide, Draw, Fade and Instant.
- A terminal cursor follower: Smooth or Trail.
- A shared chart cursor step.
- The narrow layout, where sections scroll sideways.
- PANES.md:
  - S/M/L size classes with a 24 px dead band, and a crossfade when the class changes;
  - every pane's S and L layout;
  - Batch now fills its pane;
  - run panes follow the nearest Runs pane, or show "Pick a run ▾" and are then
    pinned;
  - each place has an allowed set of kinds. The picker dims the kinds that aren't
    allowed and says why, and the split keys fall back to a Terminal with a notice.

## Biggest gaps (honest)
- **No backdrop blur anywhere.** egui has no backdrop filter, so these use a solid or
  translucent fill instead: the Glass material, the palette, the menus, the settings
  sheet, and the onboarding and session-entry blurs. In the mockup these are the most
  "Mac-like" touches.
- **No semibold font.** The 500/600 weights are drawn with the regular face, plus a
  brighter colour where it matters. The ghost desaturation (delete, reconnect) is
  replaced by a tint.
- **The 0.97 press scale** is only on the onboarding button.
- **The OS reduce-motion preference** is not read. The app's own Motion Off setting
  works.
- Rosie's runs have no series behind them.
- A tall pane at the S class still leaves space under Batch's S layout.
- Health's history starts flat at launch.
- The init.lua pre clips long lines instead of scrolling them sideways.
- On the web, the browser takes some keys before the app sees them: Ctrl+N, Ctrl+W
  and Ctrl+T.

## What was hard in this stack
- **Layering.** egui gives layers with the same `Order` no fixed order relative to each
  other. Popovers, the quick look, menus and the focus ring each had to be put in one
  explicit layer and drawn in order, or they flickered above and below each other.
- **Pointerdown everywhere.** egui's widgets act on click, so every control
  hit-tests `primary_pressed` itself. Hover and press also have to be filtered by
  hand under overlays, because egui hit-tests by registration order, not by paint
  layer.
- **Run-pane linking.** The "nearest Runs pane" needs the rects of every pane. Those
  rects are rebuilt during the frame that draws the panes, so the lookup uses the
  previous frame's rects. The pane being drawn is also taken out of the map while it
  draws, so the link has to be computed from the pane itself (`link_for`).
- **Determinism.** Ties in focus movement were broken by HashMap order, so the
  selftest failed now and then. Candidates are now sorted by id.
- **Fonts.** Inter has no ▾ (U+25BE), and drawing it panicked the run, so a chevron
  icon is drawn instead. No semibold weight is bundled.
- **Size classes.** The crossfade draws the whole body twice for 160 ms: the old class
  fading out and the new one live. This only works because every layout is a pure
  function of the rect and the data.
- **Filling L.** The first Batch and State L layouts still looked empty. Rows had to
  share the height, and tracks, dots and table rows had to grow with the pane, so the
  space reads as one plot.

## Screenshots in `results/v3/`
- `size-{health,runs,chart,batch,state,btop}-{s,m,l}.png`: the PANES sizes. L is
  zoomed.
- `link-pick.png`, `link-noruns.png`, `newpane-dim.png`, `split-fallback.png`
- `mbar-{top,bottom,right}.png`, `narrow.png`, `sec-hover.png`,
  `ring-{draw,glide}.png`, `mbar-tip.png`, `tool-tip.png`
- `settings-*.png`, `onb-{0..4}.png`, `pal-{root,new,add,agents}.png`,
  `menu-chip.png`, `reconnect.png`, `agents.png`, `agents-light.png`,
  `panes-{dark,light}.png`, `session-batch.png`, `quicklook.png`

## Size
- `loc`: 11,696 lines of Rust, not counting the two generated data files of 140
  lines.
- Run `--offscreen --selftest` to repeat the checks.
