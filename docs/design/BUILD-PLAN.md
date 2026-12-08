# Real build plan: Turing v2 in GPUI (draft for Owen, 8 Dec 2026)

**Decision (Owen, 8 Dec 2026):** the UI is **GPUI**, conditional on the blur/transform spike
(`prototypes/gpui-spike/SPIKE.md`). The comparison behind it is in `prototypes/COMPARISON.md`.
This plan follows `DESIGN.md` H2's phases and checks. It only adds the order of work, what
carries over from the prototypes, and where Owen is needed.

"All the functionality" means two things:
- the whole mockup: `prototypes/MOCKUP-CHECKLIST.md` plus `prototypes/PANES.md`;
- running on **real data**: real machines, real world-models runs, a real terminal, the real
  research loop and its gates.

## Step 0: finish the decision (now)
- The spike is done (`prototypes/gpui-spike/SPIKE.md`, 8 Dec):
  - **Results on the wgpu renderer (Linux and web):** transforms work (text is slightly soft when
    rotated), hit-testing follows the transform, and backdrop blur and content blur both work.
    The fork is 12 files, +1,688 / −132 lines.
  - **Still to do:** the **Metal** port (Mac) and the **D3D11** port (Windows), about 1–2 days each.
    Both need an inline fallback (~50 lines) so nothing disappears in the meantime.
  - **Risk:** rebasing onto newer Zed is medium-high work.
  - The Metal port is done and tested by the Mac session, early in step 4. The patches are in
    `prototypes/gpui-spike/patches/`, against Zed `344bcda`.
- Write the design as ADR 0012, including the GPUI choice (Appendix B, move 2). **Done:**
  `docs/adr/0012-turing-v2-research-workspace.md`.

## Step 1: workspace (checkpoint 0.1, finishing it)
The Appendix B layout, in one Cargo workspace:
- `turing-core`, `turing-stats`, `turing-adapters`, `turingd` (moved from runviewer at
  `ec94611`, with its history noted), `turing-cli`;
- `turing-ui`: GPUI, started from `prototypes/ui-gpui`;
- `turing-term`: libghostty-vt plus the client half of `prototypes/term`.

The dormant fleet stack and Tauri move to `legacy/` in one commit. Check: a clean build from a
fresh clone with one command, on Cthulhu and on the Mac.

**Started 8 Dec.** The root `Cargo.toml` has three crates so far:
- `crates/turingd`: Run Viewer `ec94611`, renamed. Config at `~/.config/turing/turingd.toml`
  (falls back to the old runviewer one); state in `~/.local/state/turing`.
- `crates/turing-ui`: copied from `prototypes/ui-gpui`.
- `crates/turing-term`: the library plus the pty daemon, renamed `turing-ptyd` so it doesn't
  clash with `turingd`. The wgpu test pane stays in `prototypes/term`.

`cargo run --release` at the root starts the app. Still to do: the `legacy/` move, and
`turing-core`, `turing-stats`, `turing-adapters` and `turing-cli` (they come with step 3).

## Step 2: the rest of phase 0, in parallel (each is its own small spike)
- 0.4 op-log replica on real data;
- 0.5 ntfy with buttons on Cthulhu;
- 0.6 how each agent CLI loads skills and MCP;
- 0.7 the Lua config sandbox.

**Owen:** pick the remote-files option (0.8; `prototypes/remote-files/NOTE.md` recommends the
turingd-served sync).

## Step 3: data before pixels (phase 1)
1.1 core, op log, replica and actions → 1.2 adapters on real directories → 1.3 `turingd` as a
service with ntfy → 1.4 CLI and the `turing` skill. Every UI control later becomes an action
(the D2 test), so the UI never pokes state directly.

**Mac link (decided 8 Dec):** the Mac is a pure client of Cthulhu. Read-only data comes from
`turingd` on the tailnet (port 7878, as the Run Viewer does today). The terminal and all writes
go through an SSH tunnel to 127.0.0.1 with the token. See `docs/design/CLIENT-API.md`.

## Step 4: the client (phase 4), reusing the prototype
Order:
1. 4.1 themes;
2. 4.2 shell and panes;
3. 4.3 board;
4. 4.4 terminal and agent panes;
5. 4.5 settings and onboarding;
6. 4.6 web and phone.

Each pane is connected to real data as it is ported. What carries over from `prototypes/ui-gpui`:
- the `Anim` system and spring;
- the split tree;
- the palette;
- the chart renderer;
- the S/M/L pane layouts;
- the screenshot harness.

What gets rewritten, because the audits found these problems in all three prototypes:
- **One state object holding everything:** split it into a replica-backed model plus view state.
- **Machine names and arms as numbers or strings:** replace with real IDs from `turing-core`.
- **One global run selection:** make it per Runs pane, which fixes the rosie link bug.
- **Batch leaving half the pane empty when large:** fix to the PANES.md rule.

Check: the 4.2 screenshot comparison against the mockup, plus every MOCKUP-CHECKLIST item marked
with the same audited honesty as v3. **Owen:** tries it against Rex at the end of phase 4.

## Step 5: the research loop (phase 2) and compute (phase 3)
These follow phase 4 in the client, but their back-end parts can start right after step 3:
- 2a the judge on existing batches, which reproduces `report.py` exactly;
- 2b loops and gates;
- 2c the exam;
- 3.1 ssh/slurm with Rosie's rules, against a shim only;
- 3.2 remote install.

These need Owen:
- approving a real batch from his phone (2b);
- the judge-user decision (2c);
- anything touching Rosie (3.2).

## Where the Mac comes in
- The Mac session (`prototypes/HANDOFF-MACOS.md`) gives the first real-window numbers and tests
  the Metal side of the spike.
- From step 4 on, the client is built and tried on the Mac every day.
- Cthulhu builds and tests everything headless, and runs `turingd`.

## Open questions for Owen
1. ~~Is this order right?~~ **Yes (Owen, 8 Dec)**, with client work starting on the Mac
   right away against the real data `turingd` already serves. It puts data before pixels: phase 1 before most of phase 4, so panes
   come to life on real data and are never rebuilt around fake data.
2. Remote files (0.8): take the recommendation?
3. ~~Should the Mac run its own `turingd`?~~ **No (Owen, 8 Dec):** `turingd` runs on Cthulhu,
   and the Mac is a pure client. Client work happens on the Mac from now on.
   **Changed (Owen, 8 Dec, later):** every host runs a server. Cthulhu runs `turingd`; the Mac
   runs a small server of its own that keeps going when the app is closed and reopens the app
   when work finishes. See `docs/adr/0013-simpler-panes-and-a-server-on-every-host.md`.
