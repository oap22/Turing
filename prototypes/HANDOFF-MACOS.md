# Hand-off: Turing on the MacBook (start here)

Give this file to a new Claude Code session on the Mac: "Read `prototypes/HANDOFF-MACOS.md` and start."

## Goal
Turing v2 is a native app. Cthulhu (the RTX Spark box, on the tailnet) runs the work and the
`turingd` daemon. The MacBook (nyarlathotep, Apple M4 Pro) runs the UI. Owen designed the whole
UI in an HTML mockup. **Doing everything in the mockup matters most to him.**

## Where things stand (8 Dec 2026, evening; real build started, see below)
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

## The real build has started (8 Dec, decided by Owen)
- **The split:** Cthulhu runs the server side: `turingd`, training, agent CLIs. The Mac is a
  pure client, with no `turingd` of its own. Client work happens **on the Mac**.
- **Who edits what, so sessions don't collide:**
  - The Mac session owns `crates/turing-ui`.
  - Cthulhu sessions own `crates/turingd`, `crates/turing-term` and the coming
    `turing-core` crates.
  - `prototypes/` is frozen; it is reference only now.
- **Read first:** `docs/adr/0012-turing-v2-research-workspace.md`,
  `docs/design/BUILD-PLAN.md`, `docs/design/CLIENT-API.md`.

## Mac session: what to do, in order
1. **Build and run.** `git pull`, then run `cargo run --release` at the repo root. That builds
   `crates/turing-ui`, the GPUI app copied from the prototype. Write what breaks, and the first
   real-window numbers (`--bench`), in `prototypes/MACOS-NOTES.md`.
2. **Connect it to real data.** Replace the fake data (`src/gen_data.rs`, `src/data.rs`) with a
   client of `turingd` at `http://cthulhu-wsl:7878`:
   - `/api/snapshot` for Runs and Health;
   - `/api/runs/<id>/series.bin` for Chart;
   - `/ws` for live points.

   That port is read-only and already reachable over the tailnet, with nothing new to open. Do
   it pane by pane: Runs, then Chart, then Health. Keep `gen_data` behind `--demo`, so the
   screenshot harness still works with no network.
3. **Fix the audit's must-fixes while porting:**
   - one Runs selection per Runs pane, not one global one;
   - real IDs instead of strings;
   - Batch at large size following the PANES.md rule.
4. **The Metal port of the blur/transform spike:**
   - The patches are in `prototypes/gpui-spike/patches/`, against Zed rev `344bcda`.
   - On the Mac: clone Zed at that rev, apply the patches, and port the effect and backdrop
     passes to Metal.
   - Point Cargo at that checkout from **your user-level** `~/.cargo/config.toml`, with a
     `[patch."https://github.com/zed-industries/zed"]` entry for `gpui`, `gpui_platform` and
     `gpui_wgpu`. Don't commit a Mac path into the repo.
   - Whether the fork goes on GitHub is Owen's call.
5. **Terminal pane and the SSH tunnel.** These come after step 2. Check first whether
   `ssh cthulhu-wsl true` works from the Mac. If it doesn't, ask Owen; don't set it up
   yourself. Then follow CLIENT-API.md §2.

## Rules
- Commit on `main`, with no branches or PRs (solo project). Push only when Owen says so;
  the repo is public.
- Pull before you start, and often: Cthulhu's sessions commit to the same `main`.
- Owen is a student. Use plain short sentences, and say "unknown" instead of guessing.
- Cthulhu's own rules (no reboot, no network or Tailscale changes, long jobs in tmux) are in
  `~/.claude/CLAUDE.md` on Cthulhu. They apply to anything you run there over SSH.

## Mac session status (8 Dec 2026, evening)
- Step 1 done: `prototypes/MACOS-NOTES.md` (build fixes, first real-window numbers).
  Build on this Mac: `PATH=~/.cargo/bin:$PATH cargo run --release -p turing-ui --features gpui_platform/runtime_shaders`
  (no Xcode here, so shaders compile at runtime).
- Step 2, first slice done: `crates/turing-ui/src/live/` reads turingd (snapshot, `/ws`,
  `series.bin`) on Zed's HTTP stack; `turing-ui --live-check` proves it. No pane uses it yet.
- **ADR 0013 changes the target** (Owen, 8 Dec): panes open only by choice (empty first
  launch, restore after), essentials with details on demand, the Chart shows every variant
  of a batch, and the Mac runs its own small server that reopens the app when work finishes.
- Next, in order: empty start + restore layout; Runs on live data; Chart on live data; the Mac
  server (ask Owen: new binary or a turingd mode); then steps 4 and 5.
- SSH from the Mac works as `owen@cthulhu-wsl` (not as the Mac user name).
