# Hand-off: Turing on the MacBook (start here)

Give this file to a new Claude Code session on the Mac: "Read `prototypes/HANDOFF-MACOS.md` and start."

## Goal
Turing v2 is a native app. Cthulhu (the RTX Spark box, on the tailnet) runs the work and the
`turingd` daemon. The MacBook (nyarlathotep, Apple M4 Pro) runs the UI. Owen designed the whole
UI in an HTML mockup. **Doing everything in the mockup matters most to him.**

## Where things stand (8 Dec 2026, evening)
- Repo: github.com/oap22/Turing, branch `main`. On the Mac:
  `git clone git@github.com:oap22/Turing.git`, then `git pull` to get later work.
- Design: `docs/design/DESIGN.md` (Part H is the v2 plan). The mockup is
  `docs/design/mockups/shell.html`; open it in a browser. It is the spec.
- Three prototypes of the same app, one per UI stack, to choose the stack:
  - `prototypes/ui-gpui`: GPUI, Zed's framework. macOS (Metal) is its home platform.
  - `prototypes/ui-wgpu`: a hand-made UI on wgpu.
  - `prototypes/ui-egui`: egui/eframe.
- The acceptance lists the prototypes are built against:
  - `prototypes/MOCKUP-CHECKLIST.md`: 265 items covering every feature of the mockup.
  - `prototypes/PANES.md`: where each pane may open, and how it fills small, normal and
    large sizes. Accepted. Owen decided that Chart, Batch and State follow the Runs selection.
  - Specs: `prototypes/SPEC.md` (v1), `prototypes/SPEC-v2.md` (Panes view, session view).
- Progress per stack:

  | Stack | State on 8 Dec |
  |---|---|
  | wgpu | Finished. Checklist 233 Done, 31 Partial, 1 Can't; PANES 25 Done, 5 Partial |
  | egui | Finished. Checklist 240 Done, 23 Partial, 2 Can't (of 270 IDs; it added 5 LIVE items); PANES 32 Done, 4 Partial |
  | GPUI | Finished. Checklist 209 Done, 33 Partial, 21 Faked, 2 Can't; PANES 29 Done, 4 Partial |

  Each writes `CHECKLIST-STATUS.md` and a `RESULTS.md` v3 section, with screenshots in
  `results/v3/`.
- **Next decision (Owen's):** all three are finished and audited. Read `prototypes/COMPARISON.md`:
  it recommends GPUI, with a one-day spike to add blur and transforms. Owen then **picks one stack**. After that comes the real
  build, with all the functionality on real data:
  - Health and btop from the real machines;
  - Runs, Chart, Batch and State from the real world-models runs;
  - a real terminal and the agent CLIs through `turingd`;
  - the Agents board from the real loop;
  - checkpoint 0.1's `crates/` workspace.
- Try them now in the browser: http://cthulhu-wsl:8093 (GPUI), :8781 (wgpu), :8782 (egui).
  Open them in Chrome with graphics acceleration on; Safari also works. Plain http means
  WebGPU is off, but WebGL2 works. `prototypes/TRY-ME.md` has the keys and what to try.
- Terminal: `prototypes/term`. libghostty-vt plus `turingd` with predictive echo. Typing shows up
  in 2–4 ms (median) even with 100 ms of added delay. Reconnect passed 3 of 3.
- Remote files: `prototypes/remote-files/NOTE.md` recommends a turingd-served sync with local
  copies. Owen hasn't decided yet (checkpoint 0.8).
- Keys decided:
  - macOS: exactly the mockup (⌘1/⌘2 switch views, Ctrl+1..4 pick machines).
  - Windows, Linux and web: Ctrl+1/2 switch views, Alt+1..4 pick machines.

## Good work for the Mac session now
The prototype folders are still being edited by agents on Cthulhu. **Don't edit `prototypes/ui-*`
until Owen has picked a stack**, or you'll get merge conflicts. Do this instead:
1. Build each prototype natively on macOS (`cargo run --release` in each `prototypes/ui-*`).
   Note what breaks. GPUI should just work, and the others should too, via winit/Metal and glow.
   Put your notes in a new file, `prototypes/MACOS-NOTES.md`.
2. Run each one's `--bench` on the Mac (see the RESULTS.md files). These will be the **first
   numbers from a real window on a real display**; everything so far was measured offscreen or
   throttled. Add a macOS table to `MACOS-NOTES.md`.
3. Try each one by hand against `MOCKUP-CHECKLIST.md`, and note where the feel differs. Owen's
   own impressions go in the same file.
4. Plan the Mac → Cthulhu connection for the real build. **`turingd` listens only on 127.0.0.1**
   with a 0600 token (`~/.local/state/turing/turingd.token` on Cthulhu). That is on purpose:
   never expose an unauthenticated shell. The simplest safe path is an SSH tunnel over
   Tailscale, which exposes nothing new. Decide this with Owen before building it.

## GPUI was chosen (8 Dec); the Metal port is a Mac job
Owen picked GPUI. The blur/transform spike works on GPUI's wgpu renderer. See
`prototypes/gpui-spike/SPIKE.md`; the patches are in `prototypes/gpui-spike/patches/`,
against Zed rev `344bcda`. Metal has only a skip stub. Porting the effect and backdrop passes
to Metal (about 1–2 days) needs the Mac, so it belongs here. The plan is in
`docs/design/BUILD-PLAN.md`.

## Rules
- Commit on `main`, with no branches or PRs (solo project). Push only when Owen says so;
  the repo is public.
- Pull before you start, and often: Cthulhu's sessions commit to the same `main`.
- Owen is a student. Use plain short sentences, and say "unknown" instead of guessing.
- Cthulhu's own rules (no reboot, no network or Tailscale changes, long jobs in tmux) are in
  `~/.claude/CLAUDE.md` on Cthulhu. They apply to anything you run there over SSH.
