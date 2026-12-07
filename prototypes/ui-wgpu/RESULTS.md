# ui-wgpu: the slice on a hand-made wgpu UI

The "full control" option: no UI framework. winit for the window and input, wgpu for the GPU,
glyphon (cosmic-text + an atlas) for text, and everything else written here: SDF shape shader,
draw list, layering, sprites, layout, hit testing, springs, widgets.

Status (7 Dec 2026, night): **works** natively (Linux, Windows-on-Arm .exe) and in the
browser (WASM, WebGPU with WebGL2 fallback). All of the slice in SPEC.md is in.
**But no window could be tested by a person tonight**: the WSLg compositor crash-loops
(see "What failed"), and Owen's Windows session is disconnected. The look was checked with
offscreen screenshots (same renderer, real GPU) and one small real window on Windows.

## How to start

| What | Command |
|---|---|
| WSLg window | `prototypes/ui-wgpu/run.sh` (sets `WGPU_BACKEND=gl` = Mesa d3d12 = real GPU) |
| Windows | double-click `C:\Users\oap17\TuringPrototypes\ui-wgpu\run-windows.cmd` (or `ui-wgpu.exe`) |
| Windows bench | double-click `bench-windows.cmd` there (writes `bench-windows.json` and `bench-windows-novsync.json`) |
| Phone / browser | already running in tmux `ui-wgpu-serve`: open `http://cthulhu:8781/` (Tailscale) or `http://<ip>:8781/`. Restart: `prototypes/ui-wgpu/serve.sh` (builds) or `serve.sh --no-build` |
| Web bench | `http://cthulhu:8781/?bench` (result in console and `window.__BENCH`); `?gl=1` forces WebGL2 |
| Bench (window) | `run.sh --bench out.json` (add `--no-vsync` for the uncapped run) |
| Bench (no window) | `run.sh --headless --bench out.json` (see below) |
| Screenshot | `run.sh --screenshot out.png [--shot panes\|agents\|approve\|delete\|palette\|hover\|perf]`; add `--headless` to render offscreen without a compositor |
| Backend | `--backend dx12\|gl\|vulkan` (Windows default: DX12, then GL, then Vulkan) |

Keys: Ctrl+1 / Ctrl+2 views, Ctrl+K palette, F12 perf overlay, Ctrl+Alt+arrows move pane focus,
Ctrl+Z undo delete. Chart: drag to pan, wheel zooms about the cursor, double-click resets.
Touch (phone): one finger drags (chart pan, board scroll, taps), two fingers pinch-zoom the chart.
Under 900 px wide the layout stacks (phone).

## What was built

- **Toolkit (`src/gfx/`)**
  - `shaders.wgsl`: one instanced SDF pipeline draws rounded rects (fill + inner border),
    soft shadows, ring arcs with round caps, and anti-aliased line segments. Plus a triangle
    pipeline (area fills under sparklines) and a sprite pipeline.
  - `paint.rs`: immediate-mode draw list with 4 layers (base, lifted cards, ghosts/notices,
    overlays), clip rects (scissor), group opacity, translate, auto-batching of runs of the
    same pipeline. **Sprites**: a card can be drawn into its own offscreen texture and
    composited with rotation, scale and alpha. That is how the approve card tilts and the
    deleted card falls with spin while its text turns with it (glyphon can't rotate text).
  - `render.rs`: wgpu pipelines, buffer growth, per-target uniforms, one glyphon
    TextRenderer per layer, sprite textures pooled.
  - `text.rs`: cosmic-text shaping with a cache keyed by (string, font, size, width), so
    unchanged text is not re-shaped each frame. Inter Regular/Medium and JetBrains Mono are
    embedded.
  - `anim.rs`: the mockup's spring (`spring(.88)`, same maths, sampled the same way),
    CSS cubic-bezier, tweens that retarget from their current value (never jump).
- **Slice (`src/app/`)**: top bar with animated segmented thumb, machine bar, panes view
  (Health with 10 Hz random-walk data, ring, 3 rows with 120-sample sparklines and meters,
  top jobs, footer; a Runs pane; the chart pane), Agents board (4 columns as in
  `03-board.png`), palette, notices with Undo, F12 overlay (frame last/p50/p99 over 2 s, FPS,
  input-to-frame last/p50, backend, adapter, RSS, and a 2 s frame-time graph), bench script.
- **10M-point chart**: data is a `Vec<f32>` (40 MB) plus a min/max LOD pyramid with fan-out 8
  (10 MB), built in ~140 ms at start. Each frame, every pixel column asks the pyramid for the
  exact min/max of its index range (whole buckets in the middle, finer levels at the edges),
  so the cost is ~1 000 columns × a few dozen bucket reads whatever the zoom. Columns are drawn
  as AA vertical segments joined where ranges don't overlap. Under 1 point per pixel it draws
  the real polyline (and dots when very zoomed in). The y range follows the visible data with
  smoothing. CPU cost of building the whole frame (all widgets + chart): about **0.2–0.5 ms**.
  I chose a CPU pyramid over GPU compute decimation because WebGL2 has no compute shaders and
  the CPU part is already well under 1 ms.
- **Motion**: focus fade 120 ms; palette 100 ms fade + 4 px rise; approve: button morphs to
  "✓ Approved" (green), 340 ms later the card lifts (scale 1.04, ±1.5° tilt, shadow) and
  glides to the top of Working along the mockup's keyframes (624 ms spring), height morphs as
  the gate row goes, other cards slide (480 ms spring, retargetable). Delete: × replaces the
  age on hover; card bounces up 24 px then falls with gravity easing, random tilt and drift,
  fades in the last 30 %; at 24 % of the fall the gap closes; Undo (5 s notice, Ctrl+Z) drops
  it back in from 48 px above.

## Numbers

All taken while other prototypes were building (noisy). 1440×900, scale 1.

### Benches that ran tonight (no desktop session was available, so these are offscreen)

`--headless --bench`: the same script and the same input path (`App::input`), but frames
render into an offscreen texture and "present" = submit + wait for the GPU, paced by a
simulated 60 Hz vsync (sleep to the next 16.67 ms tick). `frame_ms` = update → GPU done
(no vsync wait). `interval_ms` and `input_to_frame_ms` use the simulated vsync time. These
exclude compositor and scan-out (unknown, not measured). **Rerun with a real window in the
morning** (`bench-windows.cmd`, or `run.sh --bench` once WSLg works).

| Run | frame p50 / p99 (pan) | frame p50 / p99 (all) | interval p50 / p99 (pan) | input→frame p50 / p99 (n) | idle RSS |
|---|---|---|---|---|---|
| Windows DX12, offscreen, 60 Hz sim | 2.87 / 23.9 ms | 2.91 / 31.7 ms | 16.68 / 33.7 ms | 25.5 / 60.0 ms (1282) | 239 MB |
| Windows DX12, offscreen, no vsync | 1.77 / 12.7 ms | 1.57 / 16.5 ms | 1.77 / 12.7 ms (360 fps) | 5.1 / 28.3 ms | 239 MB |
| WSL GL→d3d12 (real GPU), offscreen, 60 Hz sim | 6.98 / 19.5 ms | 6.80 / 35.5 ms | 16.66 / 33.1 ms | 24.8 / 61.5 ms (1285) | 220 MB |
| WSL GL→d3d12, offscreen, no vsync | 5.74 / 13.96 ms | 5.80 / 14.2 ms | 5.75 ms (191 fps) | 9.2 / 26.2 ms | 243 MB |

Where a frame's time goes (mean, from the headless run): Windows DX12 build 0.2–0.5 ms,
text prepare + encode 0.4–1.1 ms, submit 0.1–0.7 ms, GPU wait ~2.2 ms. WSL GL: build 0.4,
prepare+encode 0.7, submit 1.6–2.6, GPU wait 2.2–3.9 ms (the GL→D3D12 translation is the
cost). The UI's own CPU work is ~1 ms per frame on either.

JSON files: `results/*.json`.

### Windowed, tonight (not meaningful)

Windows, real window, GL fallback (DX12 swapchain creation fails in a disconnected session,
0x887A0022), 1000×700 (the disconnected session caps windows at 1024×768; at 1440×900 the GL
swapchain hung): frame p50 4.6 ms, but intervals ~110–540 ms and input-to-frame 0.5–2.8 s,
because the disconnected session presents about every 113 ms. Ignore; rerun in the morning.

### Browser (headless Chromium, SwiftShader = CPU rendering)

| | frame p50 / p99 (pan) | interval p50 (pan) | input→frame p50 |
|---|---|---|---|
| WebGPU (Dawn on SwiftShader) | 2.6 / 17.8 ms (CPU submit only) | 132 ms | 72 ms |
| WebGL2 (ANGLE SwiftShader) | 2.6–3.1 / 10–21 ms | 90–104 ms | 50–60 ms |

Intervals are bound by CPU rasterising 1440×900 in SwiftShader, not by the app. WebGPU runs
(frames are produced; `window.__FRAMES` counts them) but headless screenshots of the WebGPU
canvas came out blank white; WebGL2 screenshots look identical to native. Page load to first
frame: ~0.6 s (WebGPU), ~1.1 s (WebGL2) from localhost. Not measured on a real phone.

### Build and size

| | |
|---|---|
| Clean release build, native aarch64 Linux | **116 s** wall, `-j 6`, while 2 other builds ran (`cargo clean` + `cargo build --release`, thin LTO) |
| Incremental rebuild after touching one app file | 25 s (thin LTO dominates) |
| Linux binary (stripped, GL + Vulkan backends) | 12.5 MB |
| Windows aarch64 .exe (stripped, DX12 + GL + Vulkan) | 10.3 MB |
| WASM | **yes**: `ui_wgpu_bg.wasm` 5.5 MB (2.0 MB gzip; includes 1.1 MB of fonts and the WebGL2 path of wgpu-core + naga) + 145 KB JS glue |
| Idle RSS | 220–243 MB (offscreen runs). Of that ~50 MB is the 10M points + pyramid, the rest is mostly the GPU driver stack. Windowed idle RSS unknown (no window tonight). |

### Lines of code I had to write

| Part | Lines |
|---|---|
| Toolkit: `src/gfx/` (renderer 410, draw list 400, shaders 205, text 165, motion 135) | **1 313** |
| Vector icons (`app/icons.rs`, would come from a toolkit or an icon font) | 106 |
| Platform glue `src/lib.rs` (winit loop, GPU init + backend fallback, input mapping, screenshot, headless bench, WASM entry) | 878 (≈350 of it is bench/screenshot harness) |
| The slice: `app/` (board 564, shell/input 696, panes 360, palette 201, chart data 165, theme 35) | ~2 020 |
| Bench + perf overlay (`app/bench.rs`, `app/perf.rs`) | 360 |

What a framework would have given for free and I wrote: layout (all by hand, absolute
coordinates and a few flex-like computations; I skipped taffy, it wasn't needed for this slice),
hit testing and hover, clipping, opacity groups, text caching, retargetable animation, the
render-to-texture "lift" for tilted cards. Not written at all (real gaps for a real app):
text input editing (the palette only appends/backspaces), IME, accessibility, focus/tab
order, scroll containers with momentum, a general layout engine, clipboard, DPI changes
mid-run are handled only roughly.

## Look vs the reference

`docs/*.png` are in-app screenshots (`--headless --screenshot`, read back from the GPU):
`panes.png`, `agents.png`, `approve.png` (mid-flight, compare `reference/04`), `delete.png`
(mid-fall), `palette.png`, `hover.png`, `phone.png` (390×844 stacked layout),
`windows-dx12-approve.png` (same frame on the real GPU through DX12, pixel-identical in
look), `windows-window-gl.png` (real window on Windows).
The panes view and board match the mockup closely (colours from SPEC, Inter/JetBrains Mono,
12 px radii, hairlines, chips, sparklines with area fill, blue Approve buttons). Differences:
the palette has no backdrop blur (the mockup blurs behind it; doable with one extra
blur pass, not done), the ring is drawn in the focus colour as SPEC says (mockup is grey-green),
icons are simpler line drawings, and the panes view shows one machine (cthulhu) as SPEC asks.

## What failed / unknown

- **WSLg windows never opened tonight.** Weston in WSLg segfaults every ~105 s (5 000+
  crashes in `/mnt/wslg/stderr.log`; not caused by this app). Connecting gets "connection
  reset" or hangs in winit's Wayland setup; X11 :0 (Xwayland) is down with it. The native
  code path was verified instead through the Windows window and the offscreen renderer
  (`--headless`, which uses EGL surfaceless; add `GALLIUM_DRIVER=d3d12` to get the real
  GPU instead of llvmpipe). Once in a while that d3d12 headless run hung; llvmpipe never did.
- **Windows windowed perf: unknown** until Owen runs `bench-windows.cmd` while logged in.
  The exe tries DX12, then GL, then Vulkan (one at a time; probing all at once could hang).
- Native frames are now drawn from `about_to_wait`, not `RedrawRequested`, because Windows
  sends no WM_PAINT to a window in a disconnected session.
- WebGPU headless screenshots are blank (frames do run); real-phone behaviour unknown.
  WebGPU adapter name is hidden by the browser (shows empty).
- Text in a tilted/scaled card is resampled from its sprite texture, so it is slightly soft
  while moving (sharp again when it lands).
- The perf overlay forces continuous redraw while it is open (so FPS is meaningful); with it
  closed the app redraws only on input, animation, or the 10 Hz data tick.

## Files

`run.sh`, `serve.sh`, `windows/run-windows.cmd`, `windows/bench-windows.cmd`, `web/index.html`,
`src/gfx/*` (toolkit), `src/app/*` (slice), `src/lib.rs` (platform glue), `docs/*.png`,
`results/*.json`.

---

# v2: the whole Panes view (SPEC-v2.md)

Status (7 Dec 2026): the Panes view from `SPEC-v2.md` is in, with its animations. It is
built on the same hand-made toolkit (no UI framework added). Screenshots are in
`results/v2/*.png`. They were rendered offscreen on **llvmpipe (CPU)**, because this run was told
to start no GPU jobs.

## What works

- **Sections.** cthulhu, rosie and nyarlathotep each have a head (icon, name, status dot, chip
  menu, headline metric) and their own split tree. Sections share the width in flex ratios
  1.15 / 1 / 0.9. There is a dashed "add machine" column (hidden when narrow).
- **Split trees.** Ctrl+D splits right and Ctrl+Shift+D splits down. Each new pane grows from
  0 with the mockup spring. Ctrl+W closes a pane: it fades, scales to 0.97 and blurs while its
  siblings take the space, and you get an Undo notice. Ctrl+Shift+T reopens it within 60 s.
  "This is the last pane here" stops you closing the last pane. Dividers can be dragged.
  Ctrl+arrows move focus between panes in screen space. Ctrl+Shift+Enter zooms a pane
  over its section (the others dim) and Esc unzooms.
- **Pane kinds.**
  - Health: hero ring, then compact rows under 330 px, sparklines, top jobs, footer.
  - Runs: list with selection. Clicking a run opens or retargets the chart.
  - Chart: the v2 chart is ported from ui-gpui. It has 3 arms × 5 seeds × 1M steps. Per
    pixel column it draws seed means, a min–max band and a glowing mean line. It also has
    end labels, a crosshair with a Δ readout, wheel zoom, drag pan and a smoothed y range.
    carry4x grows live.
  - btop: a port of the mockup's drawBtop.
  - Terminal: a fake shell with a prompt, `ls`, `clear` and `btop`. Typing `btop` morphs the
    pane into btop.
- **Machine bar.** The thumb slides between entries. Alt+1..4 or a click focuses one machine;
  it fades the area to 0.25 and back.
- **View switch.** Views crossfade with a 12 px slide. On entering Panes, the panes come in
  one after another, with a blur that clears.
- Hover tools on each pane (split, zoom, close) fade in. The focus edge sits on the focused
  pane.
- The web build (`dist/`, served by tmux `ui-wgpu-serve`) and the Windows exe were rebuilt.

## Missing or faked

- btop and the terminal are **fake** (canned text, no PTY). btop uses block glyphs ▂▄▆█
  instead of braille, because JetBrains Mono has no braille.
- No focus ring glide between panes (the edge just moves). No terminal cursor trail and no
  cursor shapes.
- Section head actions "close section" and "add pane" are not done. "Add machine" is only
  the dashed column.
- The chip menu works with the mouse only, not the keyboard.
- In the browser, Ctrl+W and Ctrl+Shift+T are taken by the browser, and the page cannot catch
  them. **Key conflict:** Alt+1..4 is used for the machine bar, because Ctrl+1/2 already switch
  views.
- Phone width shows only the focused section.
- carry4x data is generated by the same model. It is not a real memory-mapped run.

## Numbers (llvmpipe, CPU rendering: slow and not a fair GPU figure)

`results/v2/bench-v2.json` (`--headless --bench`, 1440×900, simulated 60 Hz vsync):

| | |
|---|---|
| Chart pan: frame p50 / p99 | 14.7 / 28.9 ms (51 fps) |
| All frames: p50 / p99 | 14.3 / 52.9 ms |
| Input to frame: p50 / p99 | 28.1 / 66.2 ms |
| **Animations** (split, close, zoom, focus, view switch, twice) | 289 frames, p50 15.2 ms, p99 66.9 ms, **82 dropped** (interval > 25 ms) |
| Input to first motion, p50 | 34.1 ms (n = 34) |
| Mean CPU per frame | build 0.66 ms, prepare+encode 0.86 ms. The rest is llvmpipe submit (3.9 ms) and "GPU" wait (10.1 ms). |
| Startup data | 15M points generated in 278 ms. Idle RSS 240 MB. |

The app's own CPU work is about 1.5 ms per frame, so the drops come from CPU rasterising
(sprites + blur are costly on llvmpipe). Real-GPU and Windows numbers for v2: **unknown**
(not run, no GPU jobs allowed).

## Lines added for v2

From `git diff 9f34882` (v1) to now:

| Part | Lines added (gross) |
|---|---|
| Toolkit `src/gfx/` (sprite blur in the shader, sprite scissor fix) | **26** |
| Split tree + flex layout + tree tweens (`app/tree.rs`) | 574 |
| Panes, Health, Runs, Chart drawing (`app/panes.rs`) | 618 |
| Shell, input, keys, menus, view switch (`app/mod.rs`) | 513 |
| Fake world data, btop, terminal (`model.rs`, `btop.rs`, `term.rs`) | 611 |
| Chart data port (`app/chart.rs`) | 140 |
| Bench, perf, palette, icons, theme, lib.rs, build.rs | 253 |

The total is now 6 786 lines (v1 was 4 497). **Almost all v2 work was app code. The toolkit
barely grew.** But `tree.rs` is in effect a small layout engine with animated tree changes.
A framework would give most of it.

## What was hard in this stack

1. **Layout by hand.** The split tree, flex grows, dividers and tweens that survive a tree
   change all had to be written. I copied a CSS quirk too: grows that sum to less than 1 fill
   only part of the space. Closing a pane must keep its tween going while its siblings grow.
   That took the most time.
2. **Text can't be scaled or blurred.** glyphon draws text flat. To scale a closing pane to
   0.97 and blur it (and to blur panes as they come in), the pane is drawn into a sprite
   texture. A 7×7 blur in the sprite shader does the rest.
3. **A latent v1 bug.** Pane titles vanished inside sprites. The sprite's text pass inherited
   the scissor rect of the last shape batch. One line fixed it, but finding it took a while.
4. **Z-order is per layer.** In a layer, all text draws after all shapes. So a zoomed pane
   has to move to a higher layer, or the panes under it show their text through it.
5. No rich text spans (each coloured run of the terminal and btop is placed by hand at
   column × advance). Hit testing is manual. There are no dashed borders (I wrote a dash
   helper).

Build: incremental release about 25 s (thin LTO). WASM 5.5 MB. Windows exe 10.4 MB.

---

# v2.1: open a run (SPEC-v2 §6)

Owen said that clicking a run to zoom into it was missing. It is in now, in
`src/app/session.rs` (400 lines), plus about 360 lines of changes elsewhere. **The toolkit
(`src/gfx`) did not change at all.**

**What works**
- **Open.** Click a card on the Agents board (a click, not a drag), or pick a `~` item in the
  palette. A copy of the card grows into the session area (expand 480) while its contents
  fade. At 55 % the session's panes stagger in, then the copy fades (fast 160). The card's
  slot stays empty while the copy is in flight.
- **Close.** Esc, the `‹` button, or the Agents tab. The session rect shrinks into the
  card's current rect and the card's contents fade back in.
- A breadcrumb "› mem-carry" sits next to the view switcher.
- **Tabs.** Overview, Batch and Runs. Switch with Ctrl+Shift+[ / ] or a click. The old tab
  slides 20 px out and fades; the new one slides in (tab 140).
- Each tab is a real split tree from the mockup's `WTABS`, so split, close, undo, zoom,
  focus moves and divider drags all work inside a tab. Each tab remembers its own focused
  pane.
- **State pane.** The headline (number in the ok colour) and the sub-line. A "Batch cap
  reached. Continue?" box with Continue / Stop here: an answer clears the ask, changes the
  mem-carry card's state line and shows a notice.
- **Batch pane.** For carry2x and carry4x: a track from −0.04 to +0.08 with the zero line,
  a dashed MDE line, the CI bar, seed dots, a mean tick and a verdict ("Better", "Running",
  and so on). It has axis labels and a caption, and uses the mockup's `stats()` (t = 2.776).
- **Quick look.** Ctrl+Y works from any view: a floating Chart scales from 0.96 and fades
  (float 130). Esc closes it.
- Screenshots: `results/v2/session-overview.png`, `session-batch.png`,
  `session-open-mid.png`, `quicklook.png`.

**Missing or faked**
- Every card opens the same session (mem-carry's data on cthulhu), as in the mockup.
- The seed dots don't glide when the data changes (the mockup animates `left`).
- The breadcrumb is hidden at phone width.
- Ctrl+Shift+[ / ] may differ on non-US keyboard layouts (unknown).

**Bench** (`results/v2/bench-v2.1.json`). It ran on llvmpipe (CPU) while the machine was
busy (load average 27 on 20 cores), so all numbers are noisy. Even the unchanged chart pan
fell from 51 to 35 fps against the v2 run.
- The anim script gains: open session, Ctrl+Shift+] twice, Ctrl+Shift+[ once, quick look on
  and off, close session. As before, the script runs twice.
- Anim frames: 332, p50 19.1 ms, p99 86.5 ms, 186 dropped.
- Input to first motion: p50 34.2 ms, n = 48. That is every scripted input, including the
  card clicks.
- The app's own work is still under 2 ms per frame (build 0.76 + prepare 0.96). The rest is
  the CPU rasteriser.

**What was hard.** Very little was new. The split tree from v2 took a "which area has the
keyboard" switch (`ctx`). After that, the tabs and the quick look are just more sections.
The expander needed the card drawn at the card's own size, clipped inside a growing rect.
Scaling the quick look needs a sprite again, because text can't be scaled.

# v3: everything in the mockup (MOCKUP-CHECKLIST.md) plus PANES.md

Status per item: `CHECKLIST-STATUS.md`. Checklist (265): **Done 233, Partial 31, Can't 1**.
PANES.md (30 rules and sizes): **Done 25, Partial 5**. Screenshots: `results/v3/` (65 PNGs:
onboarding steps, all 9 settings pages, light theme, palette and pickers, board drag/settle/
filter/incoming, every pane at S/M/L, focus ring, agent terminal, cursor trail, machine bar
positions, menus, tooltips, notices, reconnect, blur, narrow).

Keys: on macOS exactly the mockup (⌘ = Mod, ⌃1..4 machines, ⌃⌘C agent). On Windows, Linux
and web-on-PC: Ctrl = Mod, Alt+1..4 machines, Ctrl+Alt+C agent. Tested in `chrome.rs` keytests.

## What was added
- Runtime themes: 90 Ghostty themes, `derive()` and the contrast `ensure()`, light mode, a
  200 ms theme crossfade. Settings store (file on native, localStorage on web).
- Motion modes as one scaled animation clock (Natural / Snappy / Off, slow motion x5).
- SVG path renderer for the mockup's icon table, gradient rounded rects (shader change), the
  spiral app icon in 6 palettes.
- Onboarding (5 steps, real blur in the staggers via sprites), settings sheet (9 pages, live
  init.lua), palette with fuzzy search, prefixes and all pickers, add machine and change icon,
  board drag and drop with placeholder and settle undo (Ctrl/⌘+Z), incoming cards, machine bar
  in 5 positions, menus with placement rules, tooltips with key hints, reconnect demo, blur dim.
- PANES.md: size classes with a dead band and a crossfade, run-pane linking, allowed kinds with
  dimmed picker rows and split fallbacks, and new S/M/L layouts for every pane.

## Biggest gaps
- No backdrop blur (Glass material, palette, menus) and no desaturate for the reconnect ghost.
  Both need a copy of the frame plus a blur/colour pass. Doable, not done.
- No group scale outside sprites, so the view switch has no .985 scale, the onboarding app
  hide is a fade only, and buttons do not shrink while pressed (GEN-04).
- Narrow layout: the mockup's snapped horizontal columns and sections are not built.
- State and Batch at L still leave the bottom of the pane empty.
- Clipboard copy of init.lua is a notice only. ✻ and ◧ glyphs are missing from our fonts.

## Hard parts
- One global motion clock was much simpler than per-animation checks, but timers had to move
  to real time so slow motion does not slow the data.
- Text always draws after shapes within a layer, so overlays (settings, palette, menus,
  tooltips) each needed their own layer. Layers went from 4 to 8.
- Blur: there is no per-element filter. Blurred staggers render each item into a texture and
  draw it through the blur shader.
- Work was split across 5 helper agents, each owning whole files, then merged by hand.

## Lines (v3, counted with wc -l)
- Toolkit (`src/gfx`): 1365 lines, +31 in v3 (gradient rrects, 8 layers). Plus app-side
  toolkit-like code: SVG icon renderer 303, widgets 179.
- App (`src/app` + `lib.rs`): 13941 lines (141 generated theme/icon data), up from about
  6000 in v2.1. Largest: panes 1981, board 1427, settings 1313, mod 1318, onboarding 926,
  actions 803.
