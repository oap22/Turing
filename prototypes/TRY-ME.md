# Try me: the morning prototypes (8 Dec 2026)

Built overnight for H4 in `docs/design/DESIGN.md`. All of it is committed on `main` and **not pushed**.
Everything below runs on Cthulhu. The Windows builds are native Windows-on-Arm `.exe` files with the
real GPU. No MSVC was needed: they are cross-built from WSL with llvm-mingw (`prototypes/windows-env.sh`).

**One thing first.** Tonight nobody was logged in to the Windows desktop. Windows throttled our
windows to about 4–9 frames a second, and the WSLg compositor crashed every ~105 s. So **no
prototype was measured in a real window on a live display.** The numbers below are what could
be measured. They are useful for CPU cost, memory and size, but not for feel. Step 1 fixes that.

## v2 (8 Dec, afternoon): the full Panes view in all three

Owen said v1 was not enough of the app to choose from. All three stacks now build the mockup's
whole Panes view with its animations (`SPEC-v2.md`):
- three machine sections;
- the Health, Runs, Chart, btop and Terminal panes;
- the mockup-style chart (seed bands, crosshair, Δ), which follows the Runs selection;
- split, close (with undo), zoom, focus moves, Health ⇄ btop, machine bar, view switch,
  staggered entry and divider drag, all with the mockup's spring timings.

Same start points as below: the Windows `.cmd` files, `open-all.cmd`, and the web links.

**Keys** (they differ a little between stacks):

| | GPUI | wgpu | egui |
|---|---|---|---|
| Split right / down | Ctrl+D / Ctrl+Shift+D | same | same |
| Close / undo close | Ctrl+W / Ctrl+Shift+T | same | same |
| Zoom (Esc unzooms) | Ctrl+Shift+Enter | same | same |
| Move focus | Ctrl+arrows | same | same |
| Machine bar | Ctrl+1..4 | Alt+1..4 | Alt+1..4 |
| Panes / Agents | Alt+1 / Alt+2 | Ctrl+1 / Ctrl+2 | Ctrl+1 / Ctrl+2 |

In a browser, Ctrl+W, Ctrl+D and Ctrl+Shift+T go to the browser, so use the pane's hover
buttons there. **Things to try:**
1. Click a carry4x row in Runs, then split Runs right: the chart compares carry4x with control.
2. Split, close, then undo quickly, several times in a row. Do the animations stay smooth?
3. Zoom a pane and unzoom it. Use the Health pane's btop button.
4. Click machines in the left bar, then All.

**Animation numbers** below are offscreen or CPU-rendered, and each stack measured them in
its own way. They show cost, not feel. `bench-all.cmd` now adds animation columns
(`anim p50/p99`, `anim dropped`, `key->motion`) from real windows.

| | GPUI | Custom wgpu | egui |
|---|---|---|---|
| Anim frame p50 / p99 (CPU) | 3.7 / 13.4 ms | 15.2 / 66.9 ms (llvmpipe renders on the CPU) | 1.3 / 3.6 ms |
| Dropped frames | 4 of 480 | 82 of 289 | 1 of 432 |
| Key to first motion p50 | 6.1 ms | 34.1 ms | 26.8 ms |
| Lines of Rust now (added in v2) | 5,391 (+2,585) | 6,569 (+2,072, of which `tree.rs`, a hand-made layout engine, is 574) | 5,011 (+2,627) |
| Hardest part (agents' own words, see each `RESULTS.md` v2) | No layout animation and no way to ask where an element is, so zoom, focusDir and dividers read last frame's sizes; no transforms or blur | Writing flex/split layout and tweens by hand; text can't be scaled or blurred, so panes are drawn into textures and blurred in a shader | No layout engine: split tree and sizing by hand; almost all animation state is custom tween code |
| Faked or missing | Close scale faked with margins; no blur; the Chart pane isn't in the starting layout (split Runs to get it) | btop uses block characters; one section at phone width | No blur; hand-drawn icons; no tooltips |

Screenshots: `ui-*/results/v2/` (`panes`, `zoomed`, `split-mid`, `machine-focus`, `btop`, `chart-hover`).
All three are close to the mockup; GPUI's sparklines and btop graph look the most alive.
None of them has been used in a real window yet.

## 1. Run the fair benchmark (2 minutes, hands off)

On the Windows desktop, double-click **`C:\Users\oap17\TuringPrototypes\bench-all.cmd`**.
It runs GPUI, custom wgpu and egui three times each in real windows, then prints one table
(median of 3) and saves it in `results-<time>\table.txt`. Don't touch the mouse while it runs.
I test-ran it from WSL at 02:08: wgpu and egui wrote all 6 results and the table printed. GPUI timed out,
because it won't open a window when WSL starts it; a double-click is fine. Tonight's numbers from that
run are throttled and not used here. To re-make the table from a results folder:
`powershell -File bench-all.ps1 -SummarizeOnly <folder>`.

## 2. Start each prototype

All four at once on Windows: double-click **`C:\Users\oap17\TuringPrototypes\open-all.cmd`**.


| What | Windows (double-click) | WSL | Phone / browser (Tailscale) |
|---|---|---|---|
| **GPUI** | `TuringPrototypes\gpui\run-windows.cmd` | `prototypes/ui-gpui/run.sh` | http://cthulhu-wsl:8093/ |
| **Custom wgpu** | `TuringPrototypes\ui-wgpu\run-windows.cmd` | `prototypes/ui-wgpu/run.sh` | http://cthulhu-wsl:8781/ |
| **egui** | `TuringPrototypes\egui\run-windows.cmd` | `prototypes/ui-egui/run.sh` | http://cthulhu-wsl:8782/ |
| **Terminal** | `TuringPrototypes\term\run-windows.cmd` (starts turingd too; 80 ms delay by default) | `prototypes/term/run.sh --delay-ms 80` | – |

The web servers run in tmux sessions `gpui-serve`, `ui-wgpu-serve` and `egui-serve`. If the
`cthulhu-wsl` name doesn't resolve on your phone, use `100.102.41.25` instead.
Start GPUI by double-clicking, not from a WSL shell: GPUI refuses to open a window when WSL starts it.

## 3. What to try (about 5 minutes)

In each UI prototype (keys are Ctrl on Windows where the mockup says ⌘):
1. **Chart (10M points):** drag to pan fast, scroll to zoom in until single points show, double-click to reset. Does it ever stutter?
2. **Board:** Ctrl+2. Click **Approve** on a "Needs you" card and watch it lift and glide to Working. Hover a card, click **×**, and watch it bounce and fall. Ctrl+Z brings it back.
3. **Palette:** Ctrl+K, type `res`, arrow down, Enter. Is it there on the same frame as the key?
4. **Focus:** Ctrl+1, click the other pane, and watch the dimming. **F12** shows frame time and input latency live.
5. **Phone:** open the three links. Pan the chart with a finger (pinch zoom works in wgpu).

In the **terminal** (`--delay-ms 80` pretends Cthulhu is 80 ms away):
1. Type `ls -la` with **echo off** (F2 toggles; the badge at the top right says which). You'll feel the lag.
2. Press F2 and type again. Letters appear at once, underlined until Cthulhu confirms them.
3. F3/F4 change the delay live (±20 ms). Try 200 ms. F5 switches the smooth cursor.
4. Run `seq 1 200000`, close the window mid-output, start it again: the screen comes back exactly.

## 4. Measured numbers

How to read them: frame times are **CPU time per frame while panning** (p50 / p99). "Disconnected" means
Windows was throttling the window, so real frame pacing and input-to-frame are **unknown until step 1**.
Build times are clean release builds with 6 jobs while other builds ran, so they are high.

| | **GPUI** (Zed main `344bcda`) | **Custom wgpu** | **egui** (eframe) |
|---|---|---|---|
| Renderer on Windows | Direct3D 11 | DX12 (falls back to GL, Vulkan) | OpenGL (glow) |
| Pan frame p50 / p99 | 3.36 / 7.16 ms (Windows, disconnected) | 2.87 / 23.9 ms (Windows DX12, offscreen, clock stops when the GPU is done) | 1.2–1.6 / 3.2–3.6 ms (Windows, disconnected, 3 runs) |
| Input to frame | unknown (tonight's 129 ms is throttling) | 25 ms with a simulated 60 Hz vsync; 5 ms uncapped (offscreen) | unknown (tonight's 60–70 ms is throttling) |
| Budget ≤ 8 ms native | p99 inside, tonight | p99 outside, tonight (needs the windowed run) | inside |
| Idle memory | 110 MB | 220–240 MB (offscreen; ~50 MB is the chart data) | 115–118 MB |
| Binary | 11.9 MB .exe, 28.1 MB Linux | 10.3 MB .exe, 12.5 MB Linux | 12.1 MB .exe, 14.3 MB Linux |
| Clean build | 2 min 39 s | 1 min 56 s | 1 min 14 s |
| WASM (web, phone) | **yes**: 16.2 MB (4.75 MB gzip) | **yes**: 5.5 MB (2.0 MB gzip) | **yes**: 6.1 MB (2.5 MB gzip) |
| Code I had to write | slice only | 1,313 lines of toolkit + 2,000 slice + 878 glue | slice only |
| Board tilt and lift | no tilt (GPUI can't rotate elements) | yes | yes (text slightly soft while moving) |

**Terminal** (re-run on a quiet machine at 02:07, offscreen on the real GPU, n = 60 keys each):

| Added round trip | Echo off, p50 / max | Echo on, p50 / max |
|---|---|---|
| 0 ms | 7.5 / 19.9 ms | 3.8 / 8.0 ms |
| 50 ms | 57.2 / 67.9 ms | 3.6 / 19.2 ms |
| 100 ms | 104.6 / 139.0 ms | 1.9 / 31.8 ms |

With echo on, the median stays under the 16 ms budget at every delay. The rare max (up to 32 ms) is
unknown, possibly a stray GPU stall. Reconnect: 3 of 3 tests restore the screen cell for cell after
`kill -9` mid-output (attach 1.5–2.3 ms). libghostty-vt 1.0.2 builds on aarch64 with Zig 0.17.0, and it
also cross-builds for Windows.

**Remote files and ports** (`remote-files/NOTE.md`): the leading option is a turingd-served sync
with real local copies. Saves take 7–15 ms even at 80 ms RTT (sshfs: 510 ms). It lost 0 edits in a
randomised test (820 saves, 84 client crashes). For ports, a turingd tunnel finds new ports in
about 115 ms. To try it, run the 3 lines at the end of that note, **on loopback only** (it has no auth yet).
This is your **Owen** stop (0.8): pick an option.

## 5. What didn't work, or is unknown

- **No live-window numbers for anything** (see the top). This is the biggest gap. Step 1 closes it.
- **WSLg** never drew a window tonight. Whether each app picks the real GPU there (GL through d3d12)
  rather than lavapipe (CPU Vulkan) is expected but unverified. Each app prints its adapter at start.
- **GPUI:** no rotation or scale on normal elements, so the card tilt is missing. There's no vsync
  switch. Zed's main branch has no releases, so we pin a commit and fix small API breaks on update.
  Windows release builds need precompiled shaders (`win-shaders/`, made with Windows' own compiler).
  Redo them when the pin moves. Whether we can draw our own GPU passes inside GPUI (a custom chart or
  terminal renderer) is **unknown**. GPUI uses D3D11 on Windows and wgpu elsewhere.
- **Custom wgpu:** it's missing everything a toolkit gives you: text editing, IME, accessibility,
  scroll physics, a layout engine. Its memory is about twice the others'. Its p99 frame time tonight was
  measured differently (it waits for the GPU), so compare it in step 1. The palette has no backdrop blur.
- **egui:** text is softer than the others (its own rasteriser). No backdrop blur. Immediate mode
  means we'd fight it for Rex-level motion as the app grows.
- **Terminal:** the windowed latency (with real vsync) is unknown. Earlier tonight, two `termpane.exe`
  processes hung on exit. A fix is in but unverified. None were left running at 02:15.
- **Phone:** no prototype was tried on a real phone. Headless Chromium fell back to WebGL2.
- The numbers didn't all come from one quiet run: Windows was throttled and other builds were running.

## 6. My recommendation

**GPUI, if step 1 confirms it.** Tonight's big surprise is that GPUI's main branch now builds for the
web (WASM, on stable Rust) and for Windows on Arm without MSVC. That removes the two reasons H3 gave
against it. It gives Zed-grade text, input, layout and focus for free. The custom wgpu UI needed
1,300 lines of toolkit for this one slice and still lacks text editing, IME and accessibility; a solo
project would spend months there instead of on the research loop. GPUI's CPU cost and memory were
also in budget tonight (p99 7.2 ms, 110 MB).

What would change my mind:
- If step 1 shows GPUI's pan p99 over 8 ms, or input-to-frame clearly worse than wgpu (more than one
  frame), pick **custom wgpu**. It's the only option with full control and the smallest web build.
- If the missing tilt and blur matter to you, know that they need a GPUI fork, or a custom element that
  draws its own quads.
- egui stays the fallback. It was the fastest and simplest, but it's the furthest from the Rex feel.

For the terminal: **keep predictive echo on by default.** It's the one thing that makes 80 ms
feel like 0. For files: **(c), the turingd sync**, with Zed remote as an optional extra for long
coding sessions (see the note's trade-off).

Details and exact commands: each folder's `RESULTS.md`, and `PROGRESS.md` at the repo root.
