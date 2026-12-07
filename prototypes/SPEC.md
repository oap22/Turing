# Morning prototypes: shared spec (H4)

Source of truth: `docs/design/DESIGN.md` Part H (H3, H4), then Appendix D (D3, D7, D9, D10, D11).
Visual and motion reference: `docs/design/mockups/shell.html`, and the screenshots in `prototypes/reference/`
(1440x900, dark, after "Skip" on onboarding). Where text and mockup disagree on look or motion, the mockup wins.

Every UI prototype builds **the same slice**, so the numbers compare like for like.

## Layout of this folder

| Folder | What | Owner |
|---|---|---|
| `prototypes/ui-gpui/` | the slice in GPUI (Zed's framework) | its own Cargo workspace |
| `prototypes/ui-wgpu/` | the slice in a custom wgpu UI (taffy + parley/cosmic-text or similar) | its own Cargo workspace |
| `prototypes/ui-egui/` | the slice in egui/eframe (speed baseline) | its own Cargo workspace |
| `prototypes/term/` | libghostty-vt build, `turingd` pty spike, terminal pane with predictive echo | its own Cargo workspace |
| `prototypes/remote-files/` | remote files and ports comparison note | |
| `prototypes/assets/fonts/` | Inter (Regular, Medium) and JetBrains Mono, OFL; use these, embedded | shared, read-only |
| `prototypes/reference/` | mockup screenshots | shared, read-only |

Each prototype is its **own Cargo workspace** (no shared root workspace), so parallel builds never fight over one `Cargo.lock`.
Each one writes `prototypes/<name>/RESULTS.md` (what was built, exact commands, the numbers printed, what failed).
Don't edit another prototype's folder, `PROGRESS.md` or `TRY-ME.md`; the coordinator merges them.

## The slice (one window, 1440x900 default, Kanagawa Dragon)

Colours (taken from the mockup's computed CSS):

| Token | Value | Use |
|---|---|---|
| bg | `#0e0d0d` | window ground |
| side | `#110f0f` | machine bar (no box; selected item gets a soft fill `fg` at 6 %) |
| pane | `#1e1c1c` | pane fill, radius 12 px |
| line | `#2f2d2d` | hairlines |
| fg | `#c5c9c5` | text |
| mute | `#838683` | muted text |
| focus / cursor | `#c8c093` | focus edge of the active pane (1.5 px, drawn on the pane's outer edge) |
| ok / run / bad / wait | `#8a9a7b` / `#c4b28a` / `#c4746e` / `#8ba4b0` | status green / yellow / red / blue |
| chart series | ANSI 4,3,5,6,2,1 = `#8ba4b0 #c4b28a #a292a3 #8ea4a2 #8a9a7b #c4746e` | |
| hover fills | fg at 4 / 6 / 8 / 11 % | |

Text: Inter 12 and 13 px (weights 400 and 500), JetBrains Mono for numbers/terminal, tabular figures. Spacing on a 4 px grid. Unfocused panes dim to 50 % opacity (focus change fades over 120 ms).

Motion easing: the mockup's spring `--ease` (a critically-damped-ish spring with ~0.3 % overshoot). Approximate it with a spring (stiffness/damping) or the sampled curve; keep durations from the mockup: focus 120 ms, palette 100 ms (fade + 4 px rise), approve FLIP ~620 ms, delete bounce-and-fall.

What's in the window:
1. **Top bar**: Panes / Agents segmented switch (⌘1 / ⌘2; on Windows/Linux use Ctrl as ⌘), search pill "⌘K" at right.
2. **Machine bar** at the left (All, cthulhu with live GPU %), as in `01-panes.png`. Only cthulhu needs to work.
3. **Panes view**: one machine section ("cthulhu", status dot, "GPU 77%") with two panes side by side (or stacked):
   - **Health pane**: ring with the GPU % (accent colour = focus colour), three rows (Memory "47 % of 128 GB unified" 60 GB; Temp 68 °C; Power 86 W, "14 W under the 100 W cap") each with label, detail line, sparkline (last 120 samples), value, thin meter. **Live fake data at 10 Hz** (random walks). Footer "Healthy · 15 runs · up 12 days".
   - **Chart pane**: **10,000,000 points**, one line series (a loss curve: `y = 2.5*exp(-x/2e6) + 0.3 + noise`, noise from xorshift64 seeded with `0x9E3779B97F4A7C15`, amplitude 0.05, plus a slow sine). Drag to pan, wheel to zoom about the cursor, double-click resets. It must draw the full-range view (min/max decimation per pixel column is fine and expected; you must not just draw a fixed subset). Axes with a few tick labels.
   - Clicking a pane focuses it; Ctrl/⌘+Alt+arrows also move focus. Unfocused pane dims to 50 %.
4. **Agents view**: two columns, **Working** and **Needs you**, cards as in `03-board.png` (status icon, loop name, CLI chip, age, one-line question, a sparkline, machine + state line; gate cards have Approve/Deny).
   - **Approve**: button becomes "Approved ✓", the card lifts (small scale-up, slight tilt, shadow) and glides to the top of Working (FLIP, ~620 ms spring), its height morphs as the gate row goes, other cards slide (never jump).
   - **× on hover** (replaces the age): the card bounces up ~24 px then falls off the bottom of the window with gravity, a random tilt and drift, fading at the very end; cards below slide up to close the gap. "Undo" (a small notice, 5 s) drops it back in from above.
   - Provide a "reset board" palette action so the demo can be repeated.
5. **⌘K palette** (Ctrl+K off-Mac): centred box, fade + 4 px rise, type to filter (fuzzy or substring), arrows + Enter. At least: "Switch to Panes", "Switch to Agents", "Toggle perf overlay", "Reset board", "Reset chart view", "Focus next pane", "Run chart pan benchmark". Each row shows its shortcut.
6. **Perf overlay** toggled by **F12** (and by a palette action): live frame time (last, p50, p99 over the last 2 s), FPS, input-to-frame latency (last and p50), backend/adapter name, and RSS.

## Measurements (must be comparable across stacks)

Each app takes `--bench <out.json>`: it opens the window, runs a fixed script, writes JSON, and exits. The script:
1. idle 2 s (Panes view, data ticking) → record idle RSS at the end;
2. **pan** the chart for 5 s with synthetic drag events injected **through the same input path a real mouse uses** (one move event every 4 ms, 300 px/s), then zoom in/out with 20 synthetic wheel events;
3. switch to Agents, approve one card, delete one card, wait 1.5 s;
4. open the palette and type "res" one key every 50 ms.

Definitions:
- **frame_ms**: CPU time from the start of a frame's update/layout to the return of the present/submit call. Report p50 and p99 over phase 2 (pan), and separately over the whole run.
- **interval_ms**: time between consecutive presents during phase 2 (shows whether it holds the display refresh).
- **input_to_frame_ms**: for each injected input, time from injection (or OS event receipt) to the return of the present call of the first frame whose content reflects it. p50/p99. Note in RESULTS.md that this excludes compositor and display scan-out (unknown, not measured).
- **idle_rss_mb**: RSS after phase 1 (`/proc/self/status` VmRSS on Linux; `GetProcessMemoryInfo` working set on Windows).
- Also record: **binary size** of the release build (stripped if that's normal for the stack), **clean release build time** (`cargo clean && time cargo build --release`, say how many jobs), **WASM** yes/no (and if yes, the `.wasm` size).

JSON shape (one object):
```json
{"stack":"egui","platform":"linux-wslg","backend":"gl/d3d12","adapter":"...","frame_ms":{"pan_p50":0,"pan_p99":0,"all_p50":0,"all_p99":0},
 "interval_ms":{"pan_p50":0,"pan_p99":0},"input_to_frame_ms":{"p50":0,"p99":0,"n":0},"idle_rss_mb":0,"frames":0}
```
Present mode: **Fifo/vsync on** for the bench (that's what Owen feels). Also offer `--no-vsync` and report it separately if cheap.

## Where it runs

Owen tests on Cthulhu: Windows 11 on Arm with WSL 2 (aarch64). Prefer a **native Windows-on-Arm .exe** (the GPU is reached through DX12/DX11 there). Fallback: WSLg (Wayland/X11 in WSL).

Known facts about WSLg on this box (checked 7 Dec 2026):
- Vulkan ICDs in WSL are Mesa's only (no `dzn`): Vulkan would be **lavapipe (CPU)**. Don't bench on lavapipe without saying so.
- OpenGL/EGL goes through Mesa's **d3d12** gallium driver (`d3d12_dri.so`) to the real GPU. For wgpu in WSLg, use the GL backend (`WGPU_BACKEND=gl`), and print the adapter name to prove it's the GPU.
- No MSVC on Windows; the coordinator is setting up a Linux → `aarch64-pc-windows-gnullvm` cross toolchain (llvm-mingw). You'll get a message with how to use it; until then build and test on Linux.

Each prototype gets a one-command start: `prototypes/<name>/run.sh` (WSLg), and a Windows `.exe` (or `run.cmd`) if the Windows build works. Any WASM build gets `prototypes/<name>/serve.sh` that serves it on a port you pick (bind 0.0.0.0; don't touch Tailscale config).

## Machine rules (from `~/.claude/CLAUDE.md`)

aarch64 everywhere (check crates build on aarch64); never touch Tailscale, SSH, networking or Windows services; never install NVIDIA drivers; long jobs in tmux; never reboot. Use `CARGO_BUILD_JOBS=6` so four builds can share the 20 cores. Benchmark numbers taken while other builds run are noisy: run your bench, record it, and the coordinator re-runs all benches on a quiet machine at the end.

## Git

Commit on `main`, **never push** (the repo is public). Commit only your own folder: `git add prototypes/<name> && git commit -m "..." -- prototypes/<name>`. If `index.lock` exists, wait a few seconds and retry. Add a `.gitignore` for `target/`. End commit messages with:
`Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`
