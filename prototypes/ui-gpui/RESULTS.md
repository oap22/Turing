# ui-gpui: the slice in GPUI (Zed's UI framework)

Status: **built and working** on Linux (aarch64), **native Windows on Arm .exe** (cross-built from WSL, no MSVC),
and **WASM in the browser**. Tonight nobody was logged in to the desktop, so I could not run the
real-window benchmark on a live display. The numbers below come from a headless run and from a
Windows run in a disconnected session. Read the caveats next to them.

## Start it (morning)

| Where | Command |
|---|---|
| WSLg | `prototypes/ui-gpui/run.sh` (builds if needed). Bench: `prototypes/ui-gpui/run.sh --bench /tmp/gpui-wslg.json` |
| Windows | double-click `C:\Users\oap17\TuringPrototypes\gpui\run-windows.cmd`. Bench (from `cmd` on the logged-in desktop): `run-windows.cmd --bench %USERPROFILE%\gpui-bench.json` |
| Browser | `prototypes/ui-gpui/serve.sh`, then open `http://<cthulhu>:8093/` |
| Rebuild the .exe | `prototypes/ui-gpui/build-windows.sh` (copies the .exe and run-windows.cmd to the folder above) |
| Screenshots without a display | `cargo build --release --features shot && ./target/release/turing-gpui --screenshot out.png --view panes\|agents\|palette-res\|approve\|delete[+overlay]` |
| CPU frame cost without a display | same build, `--bench-headless out.json --scale 1` |

Keys (v2): Alt+1 / Alt+2 switch views (⌘1/⌘2 on Mac), Ctrl+1..4 pick a machine, Ctrl+K opens the palette,
F12 toggles the perf overlay, Ctrl+arrows move pane focus, Ctrl+D / Ctrl+Shift+D split, Ctrl+W closes,
Ctrl+Shift+T undoes a close, Ctrl+Shift+Enter zooms (Esc unzooms), Ctrl+Z undoes a card delete. Drag the chart to pan, use the wheel to zoom
about the cursor, double-click to reset.

On WSLg, the stderr line `window open; gpu: ...; backend: wgpu/...` names the adapter. **Check that
it says `wgpu/gl` and a D3D12 adapter, not `llvmpipe`.** (See "Linux rendering" below.)

## What is built

All of SPEC.md's slice, in `src/`:
- `shell.rs`: top bar (segmented Panes/Agents control with a badge, search pill), machine bar (All, cthulhu with live GPU %),
  Panes view (Health pane: ring, 3 rows with sparkline/value/meter at 10 Hz, top jobs, footer; Chart pane),
  focus edge (1.5 px `#c8c093`) and a 120 ms linear fade of unfocused panes to 50 %, the Agents board, the
  palette (fade + 4 px rise, 100 ms, substring then fuzzy filter, arrows + Enter, shortcut per row), notices
  with Undo (5 s), and the F12 overlay (frame last/p50/p99 over 2 s, FPS, input-to-frame last/p50, adapter, RSS).
- `chart.rs`: 10,000,000 points (`2.5*exp(-x/2e6)+0.3` + xorshift64 noise seeded `0x9E3779B97F4A7C15` with
  amplitude 0.05 + `0.03*sin(x/3e5)`). A min/max pyramid with 64-sample blocks gives per-pixel-column min/max in
  O(log n), so every frame draws the **full visible range**. It is never a fixed subset. When zoomed in below ~1.5
  samples per pixel, it switches to a real polyline. Data plus pyramid take about 120 to 220 ms to build at startup. A unit
  test checks the pyramid against brute force (`cargo test --release minmax`: passes).
- `board.rs` + `motion.rs`: hand-made layout and FLIP (see the motion section).
- `bench.rs`: the `--bench` script. `metrics.rs`: timing and JSON.
- `shot.rs`: offscreen screenshots and the headless frame-cost bench (behind `--features shot`).

Screenshots, rendered by GPUI's own offscreen wgpu renderer, are in `results/`:
`shot-panes.png`, `shot-agents.png`, `shot-palette-res-overlay.png`, `shot-approve.png` (280 ms into the approve
flight), `shot-delete.png` (350 ms into the fall), and `shot-wasm-chromium-webgl2.png` (the same app in headless Chromium).
They match `prototypes/reference/` closely in layout, colours and type. Known visual gaps: icons are simple
stand-ins built from divs, the Review and Settled columns are left out (the spec asks for two columns), and the
"rosie" and "nyarlathotep" machines are left out.

## GPUI version: which one and why

- **Pinned: git `zed-industries/zed` rev `344bcda06a42124147911e689684d48a8853ef6b` (main, 6 Dec 2026).**
  Crates used: `gpui` and `gpui_platform` (plus `gpui_wgpu` for the screenshot tool).
- crates.io `gpui` is still **0.2.2**. That old release renders with **blade** (Vulkan only on Linux) and has no web
  backend. Zed main has replaced it with `gpui_wgpu` on Linux and the web, `gpui_d3d11` on Windows, and
  `gpui_web` for wasm. Everything interesting below needs main, so this prototype depends on main.
- Cost of a git dependency: Zed's own `[patch.crates-io]` is not applied to dependents, so `Cargo.toml` copies
  the three patches GPUI needs (async-task, calloop, async-process). Upstream has no API stability, so expect
  breakage when you bump the rev. Even within this one rev, `open_window` now returns a `Task`, `on_scroll_wheel` was
  renamed, and so on.
- aarch64 Linux: builds. The box has no `-dev` packages (and no sudo), so `tools/shim-libs.sh` makes unversioned
  `.so` symlinks in `shim/` for the linker, and `.cargo/config.toml` sets `RUST_FONTCONFIG_DLOPEN=1`. `run.sh` does both.

## Linux rendering (WSLg)

- On main, GPUI on Linux renders with **wgpu**, and its instance is created with `VULKAN | GL`. So there **is a GL
  path now**; the old blade renderer had none. GPUI sorts adapters by device type (Discrete > Integrated >
  Other > Virtual > **Cpu**). Mesa's lavapipe reports `Cpu`, and wgpu's GL adapter usually reports `Other`, so on
  WSLg it **should pick GL → Mesa d3d12 → the real GPU**, with lavapipe last. **Not verified on a live window:**
  see the next point. There is no env var to force a backend. `ZED_DEVICE_ID` only filters by device id, and GL
  reports 0.
- **The WSLg compositor crash-looped all night.** `/mnt/wslg/stderr.log` shows weston dying with SIGSEGV every
  ~105 s, because no RDP client was attached while the session was disconnected. GPUI's Linux platform blocks in
  its initial display connection (the main thread sits in `poll`, and the app's launch callback never runs). So no
  window opened under Wayland or X11 tonight. Expect it to work once Owen is logged in. If it doesn't, the symptom
  is "nothing happens, no error".
- The headless offscreen renderer (used for screenshots) picks **llvmpipe (Vulkan)**, which is software. That is fine for
  pictures, and it is why the headless numbers below are labelled CPU-only.

## Windows (native, Arm64)

- **Builds with `aarch64-pc-windows-gnullvm` (llvm-mingw). MSVC is not needed.** One blocker had to be worked around:
  `gpui_d3d11`'s `build.rs` compiles HLSL with **`fxc.exe`** (Windows SDK) for release builds, and fxc doesn't
  exist on Linux or on this Windows box. Its escape hatch is `GPUI_SHADERS_DIR`, which takes precompiled `.cso`
  files. `tools/hlsl-compile` is a 60-line Windows exe that calls Windows' own `d3dcompiler_47.dll` (the
  compiler fxc wraps, with the same `/O3` flag and `vs_4_1`/`ps_4_1` profiles). It produced `win-shaders/*.cso`
  from this rev's `shaders.hlsl`. **If you bump the zed rev, re-run it** (see `build-windows.sh`).
- Renderer: **Direct3D 11 + DirectComposition** (`gpui_d3d11`), not DX12. It found **NVIDIA RTX Spark N1X**,
  feature level 11.1. The .exe is 11.9 MB stripped and imports only system DLLs (no libc++/libunwind DLLs to ship).
- **Launching the .exe from WSL (interop) does not open a window.** GPUI checks the process's window station,
  finds it is not interactive, starts **headless**, and fails with `cannot open windows while headless`.
  Start it from the Windows desktop (double-click `run-windows.cmd`) or from a scheduled task with `/IT`. That is
  how I ran tonight's bench: a one-off `schtasks /Create /IT` task that I deleted right after.
- GPUI's D3D11 renderer calls `Present(0, ...)`, which is sync interval 0, and paces frames itself. There is no
  public present-mode switch on any platform, so **`--no-vsync` is not offered**. The flag prints a note and is
  ignored.

## WASM / web: yes

- **GPUI on main targets `wasm32-unknown-unknown`** through `gpui_web`, using wgpu with WebGPU and a WebGL2 fallback. This
  app builds for it **unchanged, on stable Rust**, single-threaded, with `default-features = false` on
  `gpui_platform`. The multithreaded mode needs nightly plus cross-origin isolation. The only code changes were
  `web_time::Instant` instead of `std::time::Instant`, and not computing an `Instant` before page start.
- Size: `turing-gpui_bg.wasm` **16.2 MB, 4.75 MB gzip**. That is without wasm-opt (not installed) and includes about 1.1 MB of embedded fonts.
- Tested in headless Chromium 131 (Playwright's build, on aarch64, with no GPU): **it runs and renders the Panes view**
  (`results/shot-wasm-chromium-webgl2.png`). WebGPU failed there because that old Chromium rejects the
  limit name `maxStorageBuffersInVertexStage`. GPUI then fell back to **WebGL2** (SwiftShader) by itself.
  A current Chrome or Edge should take the WebGPU path (not verified).
- Phone or web client: the same Rust UI code can ship as the web client. GPUI on main recognises touch pans as
  scrolls. Not tested on a phone. No WASM bench numbers were taken: SwiftShader numbers would mean nothing.

## Motion: how GPUI's animation API fits

- GPUI has `with_animation(id, Animation::new(dur).with_easing(f), |el, t| ...)` (duration + easing). Main also
  has `with_spring(id, SpringAnimation::new(SpringConfig::new(stiffness, damping, mass)).to(target), ...)`, an
  interruptible spring keyed by element id. Both animate **style values you compute yourself**. GPUI has **no
  layout animation** and **no transforms on normal elements**: scale and rotation exist only for SVG and sprite
  primitives (`Transformation`), not for `div`s, text, or shadows.
- **FLIP (approve)**, medium difficulty: I laid the board out by hand (absolute positions from a small height model,
  with question line counts measured with the real font). Before a change I record each card's drawn rect; after it,
  each card draws at `new + (old - new) * (1 - ease(t))`. The approved card uses the mockup's keyframes
  (0 / 45 % lifted 26 px with a shadow / 100 %) over 624 ms with the mockup's spring, `spring(.88)`, evaluated in
  closed form. Its height morphs as the gate row goes. Other cards slide over 480 ms and never jump.
  **The tilt is not possible** in GPUI without patching it, and the 1.04 "scale" is faked by growing the box,
  because the text doesn't scale.
- **Bounce-and-fall (delete)**, easy apart from rotation: a ghost card follows the mockup's two keyframe segments
  (up 24 px with `cubic-bezier(.2,.9,.3,1)`, then a gravity fall with `cubic-bezier(.5,0,1,.5)`, random drift, fade
  after 70 %, 1056 ms). The real slot closes at 24 % of the fall, so cards below slide up. Undo drops the card back in from
  48 px above. **The random tilt is missing**, for the same reason as above.
- Focus fade (120 ms linear), palette (100 ms fade + 4 px rise, spring), view crossfade (220 ms) and notices were all easy.
- Every animation is driven by `window.request_animation_frame()` while something is moving. GPUI only draws when
  something changed, so an idle window does almost no work: here that is just the 10 Hz data tick.

## How the numbers are measured

- GPUI gives app code no hook around "draw + present". So **frame start** is when the root view's `render()` is
  called (the first step of `Window::draw`; the root re-renders every frame). **Frame end** is a foreground task
  spawned in that render. GPUI draws and presents synchronously inside one platform frame callback, so the task can
  only run after `present()` has returned. That makes frame end an upper bound on present-return, plus one event-loop hop.
- **interval_ms** is the time between consecutive frame ends in phase 2.
- **input_to_frame_ms** runs from when the app's input handler receives the event (injected or real) to the end of the
  first frame that drew it. It **excludes compositor and display scan-out** (unknown, not measured).
- The bench injects events with `Window::dispatch_event(PlatformInput::...)`, the same entry point the platform layer
  uses for real OS events, so hit-testing, hover and listeners all run. It sends drag moves every 4 ms at 300 px/s
  (back and forth over 375 px so the pointer stays in the window), then 20 wheel steps. Next it presses Ctrl+2 and
  clicks Approve on a card. It then hovers a card and clicks its × (button bounds are read from layout). It waits 1.5 s,
  presses Ctrl+K, and types "res" at one key per 50 ms.
- RSS comes from VmRSS on Linux and from the working set (`K32GetProcessMemoryInfo`) on Windows.

## Numbers (tonight, all with caveats)

**Windows on Arm, D3D11, RTX Spark N1X, in a disconnected session** (`results/bench-windows-disconnected-session.json`):

| metric | value |
|---|---|
| frame_ms pan p50 / p99 | **3.36 / 7.16** |
| frame_ms all p50 / p99 | 3.06 / 30.8 |
| interval_ms pan p50 / p99 | 253 / 258 (**meaningless**: a disconnected session presents about 4 times a second) |
| input_to_frame p50 / p99 (n=345) | 129 / 251 (**meaningless**, same reason) |
| idle_rss_mb | **110** |
| frames | 51 (23 during pan), so the percentiles are rough |

**Linux, headless test platform + wgpu offscreen (llvmpipe), 1440x900 at 1x** (`results/bench-linux-headless-llvmpipe.json`).
This measures CPU cost per frame: input dispatch, render, layout, prepaint, paint and scene build. Rasterisation
probably isn't included, since the test window doesn't present every frame (unknown).

| metric | value |
|---|---|
| pan frame p50 / p99 | **0.43 / 1.83 ms** |
| idle full redraw p50 | 0.59 ms |
| Agents board frame p50 / p99 | 0.33 / 0.55 ms |
| RSS | 179 MB (includes llvmpipe and 2x screenshot buffers; not idle RSS) |

**Not measured tonight:** the WSLg live bench (no working compositor), the Windows bench on a logged-in desktop
(the real interval and latency numbers), and WASM frame times. Owen can run the first two with the commands at
the top. They write the SPEC JSON shape.

Build and size (aarch64, tonight's machine was busy: load ~16 from other prototype builds):

| | |
|---|---|
| clean release build, Linux | **2 min 39 s** wall (13 min 28 s CPU), `CARGO_BUILD_JOBS=6`, fresh target dir with sources already downloaded, `lto = "thin"` |
| Linux binary (stripped) | **28.1 MB** |
| Windows .exe (stripped) | **11.9 MB** |
| wasm | **16.2 MB** (4.75 MB gzip), no wasm-opt |
| incremental rebuild after an app-code edit | ~25 to 90 s (thin LTO dominates) |

## What failed or is unknown

1. **No live WSLg window tonight** (the compositor crash-loops while nobody is connected). Unknown: whether GPUI
   really picks the GL/d3d12 adapter over lavapipe on WSLg. I expect it to, from the code.
2. **Windows from WSL interop opens no window** (GPUI goes headless on a non-interactive window station). This is not a
   bug in this app. Start the .exe from the desktop.
3. **Tilt and rotation in the board motions are impossible** without forking GPUI (no transforms on divs or text).
4. **No `--no-vsync`**: GPUI exposes no present-mode setting.
5. `fxc.exe` dependency for Windows release builds. It is worked around with a checked-in `.cso` set that must be
   regenerated when the zed rev changes.
6. GPUI on main is a moving target with no semver. Pinning one rev is mandatory, and an update will need small API fixes.
7. The headless bench's "frame" may not include GPU rasterisation (unknown).


---

# v2: the whole Panes view, with its animations

Commits: `1d35ac0` (code), `4797dcd` (screenshots + bench). Spec: `prototypes/SPEC-v2.md`.
Screenshots (offscreen, GPUI's wgpu headless renderer on llvmpipe, 2880x1800 at 2x) are in `results/v2/`:
`panes.png`, `zoomed.png`, `split-mid.png`, `machine-focus.png`, `btop.png`, `chart-hover.png`.
Regenerate them with `tools/shots-v2.sh`.

## What works

- **Three machine sections** as in `01-panes.png`: cthulhu (Health over Runs), rosie (Health over btop),
  nyarlathotep (Terminal), plus the dashed "add section" column. Section header: machine icon, name,
  status dot, chevron menu (switch the section's machine), live headline metric.
- **Pane kinds:** Health (ring, three rows with sparkline/value/meter, top jobs, footer; a narrow mode
  below 330 px drops the ring), Runs (15 runs on cthulhu, 6 on rosie, "No runs on X" elsewhere; clicking a
  row selects it), Chart (the v2 chart from `d0d9478`, now drawing control vs the **selected run's arm**:
  3 arms, 13.75 M points, carry4x stops at 75 %), btop (a port of the mockup's `drawBtop`: cpu, mem, net,
  proc boxes, resized to the pane), Terminal (prompt, `ls`, `clear`, `btop`, "command not found",
  block cursor when focused and hollow when not). Data drifts every second, as in the mockup.
- **Every operation in the SPEC table**, with the mockup's BASE timings and its spring (z .88, w 10):
  split right/down (flex 0→1 + fade, 160), close (fade + fake 0.97 scale, 130, then the sibling grows, 160),
  last-pane notice, undo close within 60 s, zoom/unzoom (rect animates from the slot to the whole area,
  180; others fade out linearly), focus move with Ctrl+arrows using the mockup's `focusDir` algorithm and
  click, focus edge and dimming crossfade (120), Health ⇄ btop morph (body fade 160), machine bar with the
  sliding fill (120) and hide/show of the other sections (flex → 0 + fade, 160), section machine swap
  (area to 25 % and back), Panes ⇄ Agents crossfade with a 14 px slide (220), the stagger-in on entering
  Panes (each pane 10 px down → 0 and fades, 520 each, 55 ms apart), divider drag (live, with the 2x28 px
  handle on hover).
- **Interruptible:** each animated value is an `Anim {from, to, start, dur, ease}`; a new target starts from
  the current value, so spamming split/close/zoom never jumps.
- v1 still works: Agents board with approve/delete motions (checked in a fresh screenshot), palette (new
  actions added), F12 overlay, notices with undo.
- Shell split into modules: `shell.rs` (state, keys, top bar, machine bar), `panes.rs` (tree model + anims),
  `view_panes.rs`, `kinds.rs`, `view_chart.rs`, `view_board.rs`, `btop.rs`, `data.rs`, `theme.rs`, `widgets.rs`.
- Builds: native Linux (`run.sh` starts the binary; it stays up, but see below about WSLg), wasm rebuilt into
  `web/pkg` (served by the existing tmux server on 8093), Windows-on-Arm `.exe` rebuilt and copied to
  `C:\Users\oap17\TuringPrototypes\gpui\turing-gpui.exe`. `cargo test`: 3 chart tests pass.

## What is missing or faked

1. **Scale 0.97 on close is faked.** GPUI divs have no transform. I shrink the pane with margins computed from
   its slot size (1.5 % each side) while it fades. It looks close, but text does not scale; it re-lays out.
2. **No blur in the stagger.** GPUI has no blur filter on elements. The stagger has offset + fade only.
3. **btop graphs use 1/8 block characters (▁..█), not braille.** JetBrains Mono has no braille glyphs, and I did not
   test GPUI's font fallback for them. The look is close but coarser.
4. **Key conflict in the spec:** Ctrl+1/2 for views and Ctrl+1..4 for the machine bar. I followed the mockup:
   Ctrl+1..4 = machines, views = Alt+1 / Alt+2 off Mac (⌘1/⌘2 on Mac).
5. **Velocity is not carried over** when an animation is interrupted. Position is continuous; speed restarts.
   The mockup has the same behaviour for most of its anims, so this is a small gap.
6. Not built: the section `+`/`×` actions, the "add section" column (drawn, click does nothing), the
   mouse-cursor trail, terminal line wrapping (long lines are clipped), a real pty (that is `prototypes/term`).
7. *(Fixed in v2.1, see below.)* **The Chart pane was not in the starting layout** (the reference shows Health + Runs). Split Runs, then the
   new pane is a Chart; the benches and `chart-hover.png` do this.
8. **Layout-derived positions are one frame late.** Zoom start rects, `focusDir`, divider drag, Health's narrow
   mode and btop's size all use bounds recorded during the previous frame's prepaint (see "hard" below).
9. No live-window check this time: WSLg's weston is still crash-looping (SIGSEGV in `/mnt/wslg/stderr.log`), so
   `run.sh` starts and stays up but nothing appears. The wasm build was rebuilt and is served, but I did not open
   it in a browser. The Windows `.exe` was not launched (WSL interop cannot open a GPUI window).

## What was hard in this stack (honest examples)

- **No layout animation and no rect-of-element query during layout.** GPUI (taffy flexbox) animates nothing by
  itself. Animating `flex_grow` per frame worked very well for split, close, hide and divider moves: that part
  was easy. But anything that needs *where an element is* (zoom from the pane's rect, `focusDir`, divider drag,
  container-size modes) needs a `canvas` child that records its bounds in prepaint, read on the **next** frame.
  I first recorded the zoom rect on the pane itself, which made a feedback loop (the zoomed pane fed its own
  rect back); I fixed it by recording on the tree slot wrapper instead. This is the single biggest cost of GPUI
  for this design.
- **No transforms (scale, rotate) and no filters (blur).** See items 1 and 2. The v1 board tilt was already
  impossible for the same reason.
- **No container queries.** Health's narrow mode reads last frame's width. During a split the pane shrinks
  every frame, and the row labels first wrapped one letter per line (caught in `split-mid.png`); fixed with
  `whitespace_nowrap` + `overflow_hidden` on each label. Every text that can be squeezed needs this by hand.
- **Icons need an `AssetSource`.** `svg()` only loads by path, so the mockup's inline SVG paths go into a small
  asset source (`theme::Assets`) that builds SVG strings. Tinted by text colour, which is nice once it works.
- **Text styling inside a line** (btop's coloured spans, terminal prompt) is `StyledText::with_runs` with byte
  ranges. It works but is fiddly; there is no "span" element.
- **Easy parts:** the immediate-mode-like render (rebuild the tree each frame from state) made the pane tree
  simple; `group_hover`, `border_dashed`, `PathBuilder` with round caps, and `request_animation_frame` all did
  what I expected. GPUI's main branch API did not change under me during v2 (still rev 344bcda).

## Lines added

`loc` = 5391 lines of Rust in `src/` (v1 at `51e9cd8`: 2806), so **2585 lines added** in v2. Largest files:
`shell.rs` 1206, `panes.rs` 653, `view_panes.rs` 358, `bench.rs` 313, `shot.rs` 289, `kinds.rs` 283.

## Build time

Measured today, `CARGO_BUILD_JOBS=6`, other agents building at the same time:

| | |
|---|---|
| incremental release rebuild after an app-code edit, Linux | 54 s (thin LTO dominates) |
| incremental wasm release build | 24 s |
| incremental Windows cross-build | 28 s |
| clean release build | not re-measured; v1 measured 2 min 39 s and v2 adds no new dependencies |
| sizes | Linux 29.4 MB, Windows .exe 13.0 MB, wasm 17.8 MB (5.3 MB gzip) |

## Anim bench (`results/v2/bench-v2.json`), throttled: read with care

Headless test platform, wgpu offscreen on **llvmpipe (CPU rasteriser)**, 1440x900 at 1x, no display.
The animation script (split right, split down, 4 focus moves, zoom, unzoom, close x2, undo close, Health→btop,
btop→Health, machine cthulhu, All, Panes→Agents→Panes with the stagger) runs twice, paced by a 60 Hz
wall-clock loop, because there is no vsync headless.

| metric | value |
|---|---|
| anim.frames | 480 |
| anim.frame_ms p50 / p99 | **3.67 / 13.4** (render start → task after draw) |
| anim.dropped | 4 (late ticks of the 60 Hz loop, not missed vsyncs) |
| anim.input_to_first_motion_ms_p50 | **6.1** (n = 36 inputs) |
| refresh+draw+offscreen render per tick p50 / p99 | 3.49 / 10.2 ms |
| v1 fields: pan p50 / p99, idle p50, board p50 | 1.95 / 3.76, 1.85, 2.16 ms |
| rss | 253 MB (includes llvmpipe and the 13.75 M-point series) |

The v1 pan p50 was 0.43 ms; the v2 frame draws far more (three sections, btop text grids, five panes), so the
v1 fields are higher. Real numbers need a live display: Owen's `bench-all.cmd` on Windows, or `run.sh --bench`
on WSLg once the compositor works.


---

# v2.1: open a run (the session view)

Commits: `1ac0adf` (code), `100b938` (screenshots + bench). Spec: `SPEC-v2.md` section 6.
New screenshots in `results/v2/`: `session-overview.png`, `session-batch.png`, `session-open-mid.png`
(about halfway through the expand), `quicklook.png`. The v2 shots were re-taken with the new starting layout.

**What works.** Click a card on the Agents board (or pick it from the palette: type `~`). A copy of the card
springs from the card's rect to the session area (`expand` 480). Its contents fade as it grows. At 55 % the
session view fades in and its panes stagger in, then the copy fades (`fast` 160). The card's slot stays empty
while the copy flies. Esc or the `‹` button runs it backwards into the card's current rect, and then the card
comes back. The breadcrumb "› mem-carry" fades in next to the view switch, and the machine bar fades out.
The workspace bar has Overview / Batch / Runs. Ctrl+Shift+[ and ] (or a click, or Alt+1..3) switch tabs: the old
area slides 20 px out and fades, the new one slides 20 px in (`tab` 140). Each tab is a real split tree, built
from the mockup's `WTABS` specs. The code treats a tab as one more `Section` with `ws = Some(tab)`, so split,
close, undo close, zoom, Ctrl+arrow focus and divider drag all work inside a session unchanged. The model has
a "scope" (Panes view or tab t), and focus is remembered per scope. New panes: **State** (headline with the
number in `ok`, sub-line, and the "Batch cap reached. Continue?" box. Continue or Stop here clears the ask,
changes the card's state line on the board, and shows a notice) and **Batch** (the mockup's `stats()`: per seed
the difference from control, mean tick, 95 % CI bar, dashed MDE line at 0.02, verdict chip, axis labels,
caption). Runs and Chart in the session show cthulhu's runs; the chart follows the Runs selection. **Ctrl+Y**
toggles the quick look from any view: a floating Chart at inset 10 % / 12 %, fading and growing from 0.96
(`float` 130). Esc closes it first.

**Starting layout (v2 gap fixed).** cthulhu is now column [Health, row [Runs, Chart]] (Health 1 : row 1.1),
and the cthulhu section is a bit wider (flex 1.3 instead of 1.15), so the chart has room. This keeps the
reference's Health-over-Runs order, with the chart beside Runs (`panes.png`).

**Faked or missing.** As in v2, scale is faked with size (the copy's rect, the quick look's 0.96), and there is no
blur. The view's `scale(.985)` on enter is skipped. The card copy keeps the card's own width inside, like the
mockup's `--cw`, so its text does not reflow. The v1 board never had card dragging, so "a click without a
drag" is simply a click. Interrupting a tab slide mid-flight drops the outgoing area at once (the new one
still slides). Opening or closing is ignored while the copy is in flight, as in the mockup. carry4x is fixed at
75 %, so the State sub-line does not count down.

**Hard in GPUI.** Mostly easy, because v2's work paid off. The tree model and flex-grow animation took the
three layouts with no new layout code (about 870 new lines in total). The card expand needed the card's rect.
The board already computes card rects itself (v1 does its own layout for FLIP), so no prepaint bounds were
needed here. The expander is one absolutely placed div whose box we lerp every frame. One GPUI quirk: the
Batch track uses `left(relative(x))` percentages for its dots and lines. That works, but centring a label on a
point needs a zero-width wrapper with a negative-offset child, because there is no `translateX(-50%)`.

**Bench** (`results/v2/bench-v2.json`, the same headless llvmpipe setup and caveats as v2; the script now also
opens the session, switches tabs ]]\[, toggles the quick look, and closes):

| metric | v2 | v2.1 |
|---|---|---|
| anim.frames | 480 | 793 |
| anim.frame_ms p50 / p99 | 3.67 / 13.4 | **5.90 / 22.5** |
| anim.dropped (late 60 Hz ticks) | 4 | **25** |
| input_to_first_motion p50 (n) | 6.1 (36) | **12.5 (52)** |
| iteration p50 / p99 | 3.49 / 10.2 | 5.76 / 14.6 |
| pan p50 / p99 (Panes view now always has a chart) | 1.95 / 3.76 | 2.53 / 4.61 |

The session steps are heavier on the CPU rasteriser: a full-window chart (session and quick look) and the
board, session and expander drawn together during the flight. I did not measure which step causes the 21
extra late ticks (unknown). Real numbers need a display.

**Lines:** `loc` 6259, so **868 added** in v2.1 (`view_session.rs` is 574 lines of that). **Build:** incremental release
66 s Linux, 27 s wasm, 30 s Windows cross-build. Sizes: wasm 18.0 MB, Windows .exe 13.2 MB. Wasm rebuilt into
`web/pkg` (served on 8093); `.exe` copied to `TuringPrototypes\gpui`. As before, there is no live window check
(WSLg compositor down, not opened in a browser, exe not launched).

# v3: the whole mockup, plus PANES.md

Acceptance lists: `prototypes/MOCKUP-CHECKLIST.md` (265 items) and `prototypes/PANES.md` (accepted 8 Dec).
Per-item status, one line each: **`CHECKLIST-STATUS.md`**.

**Checklist counts:**
- Done 209
- Partial 33
- Faked 21
- Can't 2

**PANES counts:**
- Done 29
- Partial 4

Screenshots are in `results/v3/`: onboarding, settings pages, the machine bar, the board, narrow layouts, glass, reconnect, live carry4x, and Batch / Runs / Chart / Health / State at S, M and L (L zoomed).

## What was added in v3

- **Themes.** The colour tokens are now a runtime table: 90 Ghostty themes, built with derive/ensure. The theme crossfades over `theme` 200.
- **Settings.** Settings persist to a JSON file, because the desktop has no localStorage. The settings sheet has all 9 pages. The app icons are rendered with resvg.
- **Motion and onboarding.** Natural, Snappy and Off motion modes, plus Slow motion. Onboarding has 5 steps.
- **Palette, notices and menus.**
  - The full palette and action registry, with every picker: Ctrl+N, Ctrl+P, add machine and change icon.
  - Agent CLIs: Ctrl+Alt+C opens one, and the terminal has an agent mode.
  - A notice stack with Undo (Ctrl/⌘+Z), tooltips with key hints, and menus.
- **Panes view.**
  - The focus ring overlay (glide, draw, fade, instant).
  - The machine bar in 5 positions.
  - Section add and close.
- **Board.**
  - Lift-and-drag with a placeholder and column highlight.
  - Gates that answer, then FLIP to Working.
  - Incoming questions every 14 s.
  - The machine filter, unread dots and per-column scrolling.
- **Terminal and chart.** A smooth or trail terminal cursor. A shared chart step with eased cursors, `,` and `.` scrub, and an eased y range.
- **Live behaviour.** Live timers: carry4x steps every 700 ms, the drift every 1 s, the working dots every 320 ms. The reconnect demo. A dim when the window loses focus.
- **Narrow layout (≤ 760 px).**
  - Board columns are 78vw and page one column at a time, with snap.
  - Sections are 86vw and scroll sideways.
- **Glass material.**
- **The OS reduce-motion setting** is read on Windows, GNOME and the web.
- **PANES.md.**
  - S/M/L classes with a 24 px dead band and a crossfade.
  - The tiny view.
  - Run panes follow the nearest Runs pane, or "Pick a run ▾" and pinned.
  - Allowed kinds per place: dimmed in the picker with the reason, and split keys fall back to Terminal.
  - Per-size layouts for every pane. Batch now fills the pane.

## The hard parts (honest)
- **No transforms or blur in GPUI.** Divs cannot scale, rotate or blur. Every blur in the mockup is left out: the onboarding enter and exit, stagger-in, palette and menu backdrops, incoming cards, and the 26 px glass blur. Every scale is faked by resizing the box or with insets: the card lift at 1.04, the drag at 1.02, the sheet at .97 and quick look. That is close for boxes, but text does not scale with them.
  - The drag tilt (1.2°) and the delete ghost's rotation are impossible.
  - Pressed buttons have no 0.97 scale (GEN-04, Can't). A margin fake would push their neighbours around.
- **Glass is only a tint.** Without a backdrop blur, Glass is just a 68 % fill over the solid background. It is visible, but subtle.
- **Layout is one frame late.** GPUI gives element bounds only after layout. Anything that must sit where another element is uses the previous frame's bounds: the ring, the machine-bar thumb, the tooltips, the menus, the chart labels and the terminal cursor. That is invisible in use, but the still screenshots needed an extra settle frame.
- **Desaturation is global.** The reconnect desaturation is done by scaling the colour tokens, so it also greys the top bar, not only the views.
- **Motion is only code-checked.** No window can be opened from WSL, so every screenshot comes from the headless shot harness. Animations and drags are only checked in code. Each line in CHECKLIST-STATUS says "code-verified" where that applies.
- **btop has no braille.** It uses block glyphs, because JetBrains Mono has no braille (Faked).
- **Gaps that remain (Partial).** There is no animation for:
  - the 90 or 140 ms hover fades (section actions, pane tools, card hover);
  - the toggle track colour;
  - the theme card hover lift.

  Also missing:
  - the settings header is not sticky;
  - chart labels sit at the plot's right edge, not at the line ends;
  - undo-close does not re-run the PANES allowed-kind check;
  - on a phone, State is not shown as a top strip;
  - macOS reduce-motion is not read.

## Size and build (today, `CARGO_BUILD_JOBS=6`)
- **Lines of Rust** in `src/` (`metrics::loc()`): about **12,100**, up from 6,259 before v3.
- **Incremental release builds** after an app edit:
  - Linux: 51 s.
  - wasm: 21 s, plus wasm-bindgen.
  - Windows cross-build: 30 s.
- **Sizes:**
  - Linux: 32.3 MB.
  - Windows .exe: 15.0 MB.
  - wasm: 17.7 MB (5.6 MB gzip).
- `web/pkg` is rebuilt (served on 8093). The Windows exe is copied to `TuringPrototypes\gpui`.
