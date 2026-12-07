# Hand-off: a native macOS client for Turing (start here on the MacBook)

Paste this file's path, or the file itself, into a new Claude Code session on the Mac.

## Goal
Build a native macOS app on Owen's MacBook that connects to Cthulhu (the RTX Spark box) over the
tailnet. It is the client half of Turing v2. Cthulhu runs the work and `turingd`. The Mac shows the UI.

## Where things stand (8 Dec 2026)
- Repo: `~/code/research/Turing` on Cthulhu, branch `main`. About 10 commits are **not pushed**; the
  GitHub repo is public, so only push when Owen says so.
- Read first: `docs/design/DESIGN.md` (Part H), `prototypes/TRY-ME.md`, `PROGRESS.md`, `prototypes/SPEC.md`.
- Three UI prototypes of the same slice (Health pane, 10M-point chart, board, palette, F12 perf overlay):
  `prototypes/ui-gpui`, `prototypes/ui-wgpu`, `prototypes/ui-egui`. Each has a `RESULTS.md`.
- Current recommendation: **GPUI** (Zed's UI framework). macOS is GPUI's home platform (Metal), so
  the Mac is likely its best case. **Nothing has been measured on a Mac yet.**
- Terminal: `prototypes/term`. `turingd` owns the shell on Cthulhu. The client uses libghostty-vt
  with predictive echo. Echo on: 2–4 ms median typing even with 100 ms of added delay.
- Remote files: `prototypes/remote-files/NOTE.md`. Recommends a turingd-served sync with local copies.
- Owen still has to pick: the UI stack, and the remote-files option (checkpoint 0.8).

## Things that block a Mac client today
1. **`turingd` only listens on 127.0.0.1** with a 0600 token file
   (`~/.local/state/turing/turingd.token`). That was on purpose: an earlier attempt to bind a shell
   to 0.0.0.0 was refused. A Mac needs a safe way in. Options: an SSH tunnel over Tailscale
   (simplest, nothing new exposed), or `tailscale serve` plus the token. Decide with Owen, and never
   expose an unauthenticated shell.
2. **Browser builds don't render in Owen's Mac Chrome.** A probe (`prototypes/gfx-probe`,
   http://cthulhu-wsl:8790/) showed WebGPU, WebGL2 and WebGL1 all missing in Chrome 158 on macOS.
   That points to Chrome's hardware acceleration being off (check `chrome://gpu`). Plain http also
   hides WebGPU. A native app avoids both problems.
3. Getting the code onto the Mac: the commits are only on Cthulhu. Either clone over the tailnet
   (`git clone owen@cthulhu-wsl:code/research/Turing`, if SSH to WSL works; unknown) or have Owen
   approve a push.

## Suggested first steps on the Mac
1. Get the repo. Build `prototypes/ui-gpui` for macOS (`cargo run --release`). Note any Mac-specific fixes.
2. Run its `--bench` (see `SPEC.md`) and add a macOS column to the table in `TRY-ME.md`.
3. Build the terminal client for macOS and connect it to `turingd` through an SSH tunnel.
4. Then decide the app shell: one GPUI app with the Run Viewer, Board and terminal panes.

## Rules carried over
Commit on `main`, no branches or PRs (solo project). Never push without Owen's OK. Plain short
sentences for Owen; say "unknown" instead of guessing. Cthulhu-side rules (no reboot, no
network/Tailscale changes, long jobs in tmux) are in `~/.claude/CLAUDE.md` on Cthulhu.
