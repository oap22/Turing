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

Keys: Ctrl+1 / Ctrl+2 switch views, Ctrl+K opens the palette, F12 toggles the perf overlay,
Ctrl+Alt+arrows move pane focus, Ctrl+Z undoes a delete. Drag the chart to pan, use the wheel to zoom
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
