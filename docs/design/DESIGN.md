# Research workspace: system design (v5, approved for hand-off 7 Dec 2026)

Approved by Owen. Nothing here is built yet. **Builders: start with Part H below.** Earlier note: v4 puts **the research loop at the center** (Owen: "the research loop stuff should be the biggest thing"). Everything else serves it. §19 lists what changed since v3.

Name: **Turing** (Owen, 6 Dec 2026; §17).

# H. Hand-off: read this first (7 Dec 2026)

**Status.** Owen approved this design and the shell mockup (`mockups/shell.html`, artifact Version 7). You are trusted to build it. Inside each checkpoint, *how* is your call: crates, structure, tests and refactors. Stop and ask Owen only at the **Owen** stops below, or when a choice would change what he sees, what runs on his GPUs or clusters, or a decision recorded here.

**Start with H4:** the morning prototypes come first. This file and the mockup live in `~/code/research/world-models-job-viewer/` (`DESIGN.md`, `mockups/shell.html`); copy them into the Turing repo as part of checkpoint 0.1.

**How to read this file.** It grew in rounds, so later text wins:
- **Appendix D, newest round first (D11 → D1), beats Appendix C, which beats §0–§19.** Sections that a later round replaced are marked *Superseded*.
- **The mockup is the visual and motion reference.** Where the mockup and the text disagree on look or motion, the mockup wins. Where they disagree on behaviour, the text wins. Open the mockup headless (any Chromium) to get reference screenshots.
- **Two big reversals to keep in mind:**
  - §0, §1 and §9 say "terminals stay in Rex" and "nothing installed remotely". D7 and D10 replaced both: Turing has its own terminal panes, and `turingd` runs on each machine and owns the ptys. Rex stays Owen's main multiplexer.
  - §6 says Turing never starts agents. D8 and D10 changed that: Turing opens agent CLIs in its own terminal panes, still under Owen's normal permission settings, never with permission flags.

**Ground rules.**
- Machine rules: `~/.claude/CLAUDE.md` and `~/cthulhu-setup/CLAUDE.md` (Arm64 everywhere; no torch from PyPI; long jobs in tmux; never touch Tailscale, SSH, networking or drivers).
- Code lives in the Turing repo, [oap22/Turing](https://github.com/oap22/Turing) (§1, Appendix B). It isn't cloned on Cthulhu yet; clone it to `~/code/research/Turing`. Owen works solo: commit straight to `main` at the end of each checkpoint, no branches or PRs.
- **The repo is public.** Commit locally as you go, but push only when Owen says so.
- Keep `PROGRESS.md` in the repo. For every checkpoint, record what you built, the exact commands you ran to verify it, and the numbers they printed. A checkpoint is done only when its checks pass and the evidence is in `PROGRESS.md`.
- Budgets (§13, D10) are hard checks, not hopes. Measure them with a harness that you commit, so they can be re-run.
- Never submit to Rosie, never launch GPU jobs beyond a smoke test, and never approve a gate. Gates need a human token, and you are not human.

## H1. Unknowns, settled

- **Antigravity CLI:** the command is `agy` (Owen).
- **Lua runtime:** use **`mlua`** with **Lua 5.4**, vendored (it builds from source, so aarch64 is fine). Check whether 0.12 is final when you start; 0.11.6 is the last stable release I confirmed.
  - **Sandbox:** open only `string`, `table`, `math` and `utf8` (no `io`, `os`, `package` or `debug`). Set a memory limit and an instruction-count hook so a runaway config stops.
  - **Edits that keep comments and order:** **`full_moon`** (a lossless Lua parser) for `config.set`.
  - **Where it runs:** `init.lua` is evaluated natively (by `turingd` or the native client). WASM clients receive the resolved settings over the protocol, so they need no Lua.
  - **Fallback:** if the sandbox proves leaky, Luau (mlua's `luau` feature) has a built-in sandbox mode.
- **Remote files and ports (open design problem).** Owen called this "an interesting problem with hopefully a good solution". The goal: files on the remote open in Owen's local editor and save back as if they were local, and ports a run opens show up as local links, all over Tailscale. It must survive a dropped connection without losing an edit. Compare at least: sshfs or a FUSE mount, an editor-remote protocol (like VS Code Remote or Zed remote), and a `turingd`-served sync with local copies. Measure open and save latency and the disconnect behaviour. Write a one-page note, then an **Owen** stop.
- **Separate Unix user for the judge (§18 question 1): not decided.** Owen wants to talk about it. Build nothing that assumes either answer. It's needed by checkpoint 2c at the latest.
- **The language and UI stack: decided** (H3). The UI layer is chosen from the morning prototypes (H4).

## H2. Checkpoints

Each checkpoint lists what to build and how you verify it yourself. **Owen** marks a stop where he decides or tries something. Phases 5 to 8: before starting each one, write its checkpoints in this same shape and get Owen's OK.

### Phase 0: spikes (throwaway code is fine; the numbers are the deliverable)

| # | Build | Verify yourself |
|---|---|---|
| 0.1 | Workspace and toolchain on Cthulhu (aarch64): Rust workspace per Appendix B; libghostty-vt `vt-1.0.2` built with Zig 0.17 from the release tarball; Rust bindings (`libghostty-vt` crate, or your own bindgen). | Clean build from a fresh clone with one command. A test feeds bytes into a vt terminal and reads back cells and the cursor. |
| 0.2 | GPU chart and UI spike in **both GPUI and a custom wgpu UI** (H3, H4): 10M points, pan and zoom, native and WASM where the framework allows. | A committed frame-time harness prints p50/p99 frame time and input-to-first-changed-frame. Budgets: ≤ 8 ms native, ≤ 16 ms web, display refresh while panning. **Owen:** confirm the UI stack with the numbers and a short screen recording. |
| 0.3 | Terminal spike: `turingd` owns a pty and the true vt state; a client renders one pane on the GPU; predictive local echo. | Automated keystroke-to-glyph measurement, local and from another machine to Cthulhu over Tailscale (≤ 16 ms with echo). Reconnect test: kill the client mid-output and reattach; the client's screen must equal the daemon's cell for cell. |
| 0.4 | Op-log replica on real data: index the world-models results and a research-loop results root. | Randomised disconnect test: the replica's state hash equals the daemon's after every reconnect. Catch-up after a simulated hour offline ≤ 300 ms. |
| 0.5 | ntfy with action buttons, self-hosted on Cthulhu (Tailscale and loopback only). | Post a test card; simulate the button press through the API; the single-use token works once and is refused the second time. **Owen:** confirm it arrives on his phone and the buttons work. |
| 0.6 | Agent CLIs: find how `claude`, `codex`, `pi`, `opencode` and `agy` each load skills, instructions and MCP servers. | Each installed CLI on Cthulhu calls `turing api list` through its own route. Record each route in D10. Where a CLI has no route, say so. |
| 0.7 | Lua config per H1. | Tests: `os.execute`, `io.open`, `require`, an infinite loop and a memory bomb are all refused or stopped. `config.set` round-trips: the file is byte-identical except the edited value. A bad edit reports its line, and the last good config stays live. |
| 0.8 | Remote files and ports per H1. | The measured comparison note. **Owen:** talk it through and pick. |

**Owen** stop at the end of phase 0: review `PROGRESS.md`.

### Phase 1: core and contract (§16 phase 1)

| # | Build | Verify yourself |
|---|---|---|
| 1.1 | `turing-core`: op log, replica, and the action registry (D2) with JSON schemas and permission classes. | The D2 test: every action has a CLI form and a schema, and no client code path changes state without an action. |
| 1.2 | Adapters: research-loop contract, TensorBoard, HF `trainer_state.json`, world-models. Honest status (§4). | Golden tests on real directories. Status tests: a killed process becomes "ended (unknown)", NaN becomes "nan", a quiet run becomes "stalled" with hysteresis. |
| 1.3 | `turingd` as a service on Cthulhu, with ntfy. The current Svelte UI becomes a client of the new protocol. | A `local-fine-tune` run and a `log_run.py` run show up live. Their done notifications reach the ntfy topic (checked through ntfy's API). Daemon RSS ≤ 80 MB with 500 runs indexed. |
| 1.4 | `turing` CLI and the `turing` skill v1 (§6). | A fresh subagent given only the skill completes the phase's task: list runs, tail one, pull scalars as JSON. |

### Phase 2: the research loop (§3)

| # | Build | Verify yourself |
|---|---|---|
| 2a | Judge existing batches: world-models adapter yields batches, arms and seeds; `turing compare BATCH --json`; refusals (A3); `paired_t3` (A4); the Batch pane. | Reproduces `report.py`'s numbers on `gh395_mem_rerun` exactly. Injected confounds (an extra config change, a mixed host, a changed scorer) are each refused with the right code. The statistics match a scipy reference to 1e-9. |
| 2b | Loops and gates: `project.toml`, Design/Cost/Promote gates as board cards and ntfy buttons, `turing propose` and `launch` on Cthulhu. | A toy loop end to end on Cthulhu: propose, a gate card appears, an agent token is refused when it tries to approve, a test human token approves, a smoke run launches, the verdict posts. **Owen:** approves one real batch from his phone. |
| 2c | Exam, stop rules, escalations, the resume hook (§3.4). | Scripted scenarios: caps can only grow (enforced by the type), an exam runs once (a second attempt is refused), escalations accept exactly three answers. **Owen:** the judge-user decision (H1) must be made before this ships. |

### Phase 3: compute and onboarding (§9, D5)

| # | Build | Verify yourself |
|---|---|---|
| 3.1 | ssh and slurm targets, launch permissions and limits, the audit log. | Against a fake `sbatch`/`squeue` shim, every limit is enforced, including Rosie's rules (≤ 23:59:00, ≤ 4 running, no `--qos=normal`, no `--pty`). Every launch shows up in the audit log. Nothing reaches the real Rosie. |
| 3.2 | `turingd` installed on a remote machine through onboarding (`turing setup compute`). | On nyarlathotep (or a container), the install runs, connects and reports health. Uninstall leaves nothing behind. **Owen:** before installing anything on Rosie, since a daemon on a cluster login node may break its rules. |

### Phase 4: the native and WASM client (the mockup made real)

| # | Build | Verify yourself |
|---|---|---|
| 4.1 | Themes: every Ghostty theme, the colour derivation (D1, D10, D11), light/dark slots. | A unit test over every bundled theme: muted text ≥ 4.5:1 and status colours ≥ 3:1 against the pane. |
| 4.2 | Shell: Panes / Agents switch, sections by machine, machine bar in all 5 positions, pane tree, focus and dimming, palette, keys (D3). | Screenshot comparison against the mockup at fixed states (same theme, same fake data): Panes view, each bar position, Health, btop. Differences are reviewed and either fixed or explained in `PROGRESS.md`. |
| 4.3 | Agents board: columns, machine filter, cards, approve/deny, drag, settle, delete with undo, card expand (D9–D11). | Motion has a test mode that records each frame's layout. Check that cards move by FLIP with no layout jump, the approve move takes about 620 ms, and delete bounces then falls. Every control is an action (the D2 test still passes). |
| 4.4 | Terminal panes, btop, agent panes (`agent.open` for all 5 CLIs), cursor animation. | The 0.3 latency harness, now inside the real client. Each CLI opens in a pane in the loop's folder with `TURING_LOOP` set. |
| 4.5 | Settings window, onboarding, init.lua page, add-machine flow and machine icons. | Every setting round-trips through `init.lua` (change in the UI, then read the file; edit the file, then the UI updates). Onboarding runs start to finish with motion on and off. |
| 4.6 | WASM web and phone client. | The same screenshot set in a headless browser. The ≤ 16 ms web input budget holds. |

**Owen** stop at the end of phase 4: he tries the feel against Rex. Then retire Svelte.

## H3. Stack (decided with Owen, 7 Dec 2026)

Pretty, powerful, lightweight and fast, in that order of visibility and the reverse order of difficulty.

| Layer | Language | Why |
|---|---|---|
| `turingd`, `turing-core`, `turing-stats`, CLI | **Rust** | No GC pauses, small memory (80 MB budget), first-class on aarch64; the Run Viewer daemon is already Rust. |
| Renderer and clients | **Rust + WGSL** on wgpu | One codebase for Mac, Windows, Linux and WASM (web, phone). Clients run the daemon's own replica code, so reads are local and instant. |
| Terminal | **libghostty-vt** via its C ABI | Ghostty's terminal core. Built with Zig; we never write Zig. |
| Config | **Lua 5.4** (mlua, full_moon) | Easy for humans and agents to edit; can be sandboxed (H1). |
| Agent and notebook side | **Python** (thin `turing-client`) | Where Owen's ML work lives; returns DataFrames. |
| Web host page | **TypeScript**, minimal | Only hosts the WASM app. Svelte is retired after phase 4. |

**Ruled out:** Electron and Tauri (a webview is heavy and adds input latency), Go (GC pauses, weak GPU UI), C++ (slow and risky for a solo project), SwiftUI (Mac only), Flutter (a second language; terminals are awkward).

**Chosen 8 Dec 2026: GPUI** (Owen, after the v3 prototypes and audit in `prototypes/COMPARISON.md`), conditional on the blur/transform spike (`prototypes/gpui-spike/SPIKE.md`). The build order is in `docs/design/BUILD-PLAN.md`. The options as they stood:

**The UI layer inside Rust is chosen by Owen from the morning prototypes (H4):**
- **GPUI** (Zed's framework): very fast and polished, and Zed's feel is the target. Whether it can target WASM is unknown; find out and say so plainly. If it can't, say what the web and phone clients would cost.
- **Custom UI on wgpu** (for example taffy for layout and parley for text): full control and every target, including WASM. The most work.
- **egui:** fallback only, and a cheap speed baseline.

## H4. Morning prototypes (Owen tests them on the morning of 8 Dec 2026)

Owen wants a series of prototypes built overnight and ready to test, so he can choose between the options. This comes **before** everything else in H2 and overrides the order there. Work unattended: where H2 says **Owen**, prepare what he needs to decide and move on; don't wait.

**What to build, in priority order** (if time runs short, finish the earlier ones properly rather than all of them badly):
1. **The UI stack, side by side.** The same small demo in GPUI and in the custom wgpu UI, plus egui as a speed baseline. The demo is one slice of the mockup, in Kanagawa Dragon:
   - one machine section with a Health pane (ring, three rows with sparklines, live fake data);
   - a chart pane with 10M points that pans and zooms;
   - one Agents board column where Approve moves a card with the FLIP motion and × deletes with the bounce-and-fall;
   - pane focus and dimming, and the ⌘K palette with a few actions;
   - a key that toggles an overlay with live frame time and input latency.
2. **The terminal feel.** One libghostty terminal pane talking to `turingd` on Cthulhu, with predictive local echo that can be switched on and off, in whichever stack builds first (both if time allows). Owen should feel the difference with echo on and off.
3. **Remote files and ports** (H1), only if 1 and 2 are done: the measured comparison note and a way to try the leading option.

**Where they run.** Owen tests on Cthulhu (Windows 11 on Arm, with WSL). Each prototype must start with one command or a double-click. Prefer a native Windows-on-Arm build; if that isn't possible overnight, use WSLg and say why. Any prototype that builds for WASM is also served over Tailscale so Owen can open it on his phone.

**What Owen finds in the morning:** `prototypes/TRY-ME.md` in the Turing repo, short and in plain words:
- how to start each prototype;
- what to try in each (a few concrete things, 5 minutes in total);
- a table of measured numbers per option (p50/p99 frame time, input-to-frame, idle memory, binary size, build time, WASM yes or no);
- what didn't work or is unknown, said plainly;
- your recommendation, and why.

Commit it all locally (don't push), with the evidence in `PROGRESS.md` as usual.

---

## 0. Vision

**An instrument for running the research loop on ML, driven by agents and supervised by Owen.**
- The loop is Turing's (goal + frozen verifier, escalations, caps, stopping rules), reshaped into batches and an exam for ML (§3), combined with the `research-loop` skill's discipline (gates, the four numbers, journal).
- It is rebuilt for GPU training runs that take hours, run with seeds, and sit on a local box or a Slurm cluster.
- The engine underneath is Rex-grade: a server that never stops, native GPU clients, everything instant.

**The loop it exists for** (detail in §3):
```
question ─► agreed brief ─► loop (decision rule, smallest meaningful effect, caps, stop rule)
   ─► batch: control + arms × 5 practice seeds, one commit, on allowed compute
        │  daemon watches runs, checks like-for-like, computes paired CIs,
        │  pushes the verdict to Owen's phone
        ▼
   Owen promotes a winner (next batch's control) or redirects; an agent proposes the next batch
   ─► exam: frozen candidate on held-out seeds, run once, project's own pass rule
   ─► CONFIRMED / FAILED; the agent writes journal / dead-ends / open questions
   Owen: approves gates, answers escalations (continue / abandon / extend_cap),
         reviews one prepared view per batch, sets direction.
```

**Non-goals:** terminals (Rex), editing project code, a cloud service, accounts.

## 1. Decisions

| Decision | Who / when |
|---|---|
| Build on the Run Viewer's Rust daemon | Owen, 6 Dec |
| Terminals stay in Rex | Owen, 6 Dec |
| A server keeps running and owns the state; clients are thin replicas | Owen, 6 Dec |
| General for any ML workflow; runs on all of Owen's devices | Owen, 6 Dec |
| Agent-driven is a main pillar; learn from Rex | Owen, 6 Dec |
| ntfy (self-hosted on Cthulhu, over Tailscale) for notifications | Owen, 6 Dec |
| Watch any configured compute live, incl. Slurm; set up in onboarding | Owen, 6 Dec |
| Launching only on GPU compute Owen grants, set in onboarding | Owen, 6 Dec |
| Moonshot: Rex-grade engine, research autopilot, agent lab notebook, world-model panes | Owen, 6 Dec |
| **The research loop is the biggest thing**; reuse a lot of Turing, not all | Owen, 6 Dec |
| A skill that lets agents drive the app | Owen, 6 Dec |
| Second source in phase 1: `local-fine-tune` (Hugging Face) | Owen, 6 Dec |
| Name: **Turing**; the code lives **in the Turing repo** | Owen, 6 Dec |
| May draft one skills-repo PR (turing skill, `log_run.py` fields, trajectory v2 writer) | Owen, 6 Dec |
| **world-models: watch and launch only on the Spark box (Cthulhu).** No Rosie polling or launching for world-models; no `AGENTS.md` change | Owen, 6 Dec |

## 2. What we take from where

| From | Take | Leave |
|---|---|---|
| **Turing loop** (`src/turing/research/`, ADR 0011) | (goal, frozen verifier) projects; the agent may invent its own metrics, but the official score is always the judge's measurement; per-type/split cells, never averaged; REFUSED_* verdicts (no parent, no floor, eval set changed, attempt lost); lineage + eval-set hash + config digest; escalation as the only exit, with exactly three answers and no free text; caps that only grow through `extend_cap`; resumable attempts; append-only trajectory; hash-chained `metrics.jsonl`; cheat checks (verifier lock, self-report vs measured, sandbox escape) | the 1σ single-draw noise test (≈24% false "improving"); the noise floor taken from earlier rounds (failed on 2026-09-10); inline "verify after every step" (wrong for hours-long runs); Python-level verifier freeze (theatre without process isolation); two near-duplicate loops; Kaggle/speedup problem specs; the dormant fleet stack; very long defensive docstrings |
| **Skills repo** (`oap22/skills`: research-question, run-design, research-loop, rosie, turing) | the **file contract** (`<results-root>/<run>/run.json`, `metrics.json`, `metrics.jsonl`, `notes.md`, `loop-<slug>/trajectory.json`, `research/JOURNAL.md`, `DEAD-ENDS.md`, `OPEN-QUESTIONS.md`, `briefs/`); `log_run.py`; the four gates (Design, Cost, Surprise, Environment); the four numbers per round; "noise floor first"; stop rule fixed before round 1; secondary axis against Goodhart | nothing; the app reads what they write |
| **Turing desktop** | split-tree layout logic; pane ideas (metrics, images, trajectory timeline, agent transcripts); `.viewer.json`; 16 ms change batching | 50 ms polling; base64 images over IPC; Tauri; saves on every drag |
| **Rex** | protocol-is-the-product; same engine on server and clients; GPU drawing; named actions + palette; `api`/`events`/`wait`/`--json`/skill; zoom as a view; undo close | its code (proprietary); its terminals (we use Rex itself) |
| **Run Viewer** | Rust daemon; the 17 speed rules; world-models adapter; tfevents parser; clips; Matplotlib-style export; `perfcheck` | the fixed screen; drawers, overlays, KPI cards |

## 3. The research loop (the spine)

Revised 6 Dec 2026 after a review against real world-models batches (`gh395_mem_rerun`) and the research-loop skill. §19 has the details.

### 3.1 The shape: batches, then an exam

Real ML research doesn't run as a chain of rounds. It runs as **batches**: one control arm plus k test arms (siblings or leave-one-out ablations), all at one pinned commit on one host class, with seeds that may be added later. A winner gets **promoted** to be the next batch's control. Only a separate one-shot **exam** turns a practice result into "confirmed".

```
question ─► agreed brief ─► loop (project.toml: decision rule, MDE, caps, stop rule)
  batch 1: control + arms × practice seeds  ─► judge: like-for-like checks, paired CIs
     └─ promote winner ─► batch 2: control = winner of batch 1 … (lineage optional)
  exam: frozen candidate vs every baseline on held-out seeds, run once,
        project's own pass rule ─► CONFIRMED / FAILED (logged either way)
```

| Object | What it is | Lives in |
|---|---|---|
| **Brief** | agreed question, falsifier, smallest meaningful effect (MDE), budget | the project's `research/briefs/` (or its own state doc) |
| **Loop** | brief + decision rule + MDE + primary cell + guardrail cells + caps + stop rule + practice/exam seed sets | `<results-root>/loop-<slug>/project.toml`; changes only through a new **verifier epoch** that Owen approves (e.g. the world-models pass mark is "0.9 for now") |
| **Batch** | concurrent control + k arms, one commit, one host class, N practice seeds per arm (default 5); "add seeds" allowed | the project's own layout (world-models `jobs/<batch>/`) or `<results-root>/` runs named `<arm>-s<seed>` |
| **Run** | one process's results directory | as the project writes it; the daemon never writes inside run directories |
| **Cell** | one (type, split) score. **One primary cell is declared up front**; the others are guardrails with a non-inferiority margin | computed by the judge |
| **Exam** | one-shot run of a frozen candidate on held-out seeds (world-models: 13–15, run on Rosie and submitted by Owen by hand; judged once the outputs are on Cthulhu), judged by the project's own pass rule (world-models `#391`: ratio ≥ 0.9 and beats every baseline on all 3 seeds) | `loop-<slug>/exam/` |
| **Escalation** | stuck: continue / abandon / extend_cap | `loop-<slug>/escalations/` (file drop, as in Turing) |

**Files are the record.** The daemon's SQLite is an index and cache that can always be rebuilt from the files.

### 3.2 The judge checks like-for-like (and reads; it doesn't run evals)

The failures world-models actually had were **confounds**, not tampering:
- speed options left on
- a Pong-specific mask
- fp16 gradient overflow
- wrong replay actions
- mixed commits or hosts
- a CPU re-score next to GPU scores

A hash lock catches none of these. So the judge **reads the scorer's output** (the eval that already runs inside or after training) and **refuses** a comparison unless all of these hold:
- the config diff between arms is **exactly** the declared change (as world-models' `batch_summary.py` does)
- same commit, same host class (Spark and Rosie never mixed)
- every run exited 0, no resumed runs unless declared, balanced seed counts
- scorer version identical across arms
- no exam seeds in a practice batch
- the eval-set hash unchanged
- Turing's REFUSED_* reasons: no control, a run lost, eval set changed

An agent's self-reported number is shown next to the judge's and flagged if they differ. Checkpoints are kept, so a new scorer version can re-score old runs as a new, labelled result.

Process isolation (a separate Unix user, daemon-launched evals) is **later**, and needed only before a self-improving loop 2.

### 3.3 Statistics: sound for 5 seeds

- **No separate noise-floor phase.** The concurrent control arm *is* the noise measurement. That saves about a batch's worth of GPU time.
- **Paired by seed, reported honestly:** per arm vs control, the paired differences, their mean, **SD(diff)**, the pair correlation (pairing helps some metrics and not others), and a **paired t-interval** (t₀.₉₇₅,₄ = 2.78 for 5 seeds). No percentile bootstrap at n = 5: it gives intervals that are too narrow.
- **Three pre-registered outcomes** against the brief's MDE:
  - **IMPROVING**: lower bound > 0 and point estimate ≥ MDE
  - **NO EFFECT**: upper bound < MDE
  - **INCONCLUSIVE**: everything else (never reported as "saturated")
- **Smallest detectable effect** is printed with every verdict, given the observed SD(diff) and seed count (as world-models' `report.py` already does).
- **Many arms, many cells:** the verdict is on the declared primary cell; guardrail cells pass or fail on non-inferiority; every cell is always shown; nothing is averaged.
- **The decision rule is pluggable.** The generic rule above is the default for practice batches. A project can supply its own predicate (world-models' exam rule).
- **The four numbers** per batch: primary (with CI), Δ vs control, cost per unit gain (GPU-hours), human-gate load.
- Stopping an arm early from its learning curve is a separate, later feature (phase 6), and only ever a labelled suggestion.

### 3.4 Gates, escalations and who wakes whom

The research-loop skill's gates become **approval cards** in the app and on the phone (ntfy action buttons):

| Gate | Trigger | Decides |
|---|---|---|
| **Design** | creating a loop or a new verifier epoch | Owen |
| **Cost** | a batch or exam launch | within a target's `allowed` limits: automatic; else Owen; Rosie always Owen |
| **Surprise** | the judge sees an effect far beyond what earlier batches showed, or a guardrail cell breaks | the loop pauses; the agent diagnoses; Owen sees it |
| **Environment** | install / upgrade / data change | Owen |
| **Promote** | a winner becomes the next control, or a candidate goes to the exam | Owen |
| **Escalation** | caps exhausted, harness failure, no viable approach | Owen: continue / abandon / extend_cap |

**Batches take about a day, so no agent sits waiting.** Agents are stateless between batches: everything they need is read back from the files (`turing loop status`). When the judge posts a verdict:
1. Owen gets an ntfy with the verdict and buttons.
2. Optionally, a **resume hook** that Owen enabled for this loop starts a fresh agent session in a Rex block, with "continue loop X". It runs under Owen's normal permission settings, never with permission checks bypassed.

Until that hook exists and is trusted, the loop is **supervised, not autonomous**, and the design says so plainly.

### 3.5 Caps and stopping

- Caps per loop: GPU-hours, wall clock, **queue-wait** (counted separately), batches B.
- Caps only grow through `extend_cap`, with a visible extension count.
- Stop rule in `project.toml`, from the skill's template: the primary stays INCONCLUSIVE or NO EFFECT for N batches, a guardrail fails, cost per point is over a threshold, or B is reached. The judge evaluates it after each batch and pauses the loop for Owen.

### 3.6 Loop 2 (later)

Turing's self-improving scaffold. It needs a measured loop-1 baseline and a separately-run judge first. The app's job then is to measure it: solve rate per batch, cost per point, and escalations per batch trending to zero.

## 4. Data model and adapters

```
Target ─► Results root / Source ─► Loop ─► Batch (or Exam) ─► Arm ─► Run ─► Streams
```
- **Run ID** = the conventions' `YYYY-MM-DD-<slug>` where `log_run.py` wrote it; otherwise `target:relative/path`. Every command accepts an ID or a path.
- **Streams:** scalars (`metrics.jsonl`), final metrics (`metrics.json`), media (plots, clips), `stdout.log`, config, `notes.md`, status, rollouts (§7.4), transcript links.
- **Adapters, auto-detected:** the research-loop contract (first-class), TensorBoard, Hugging Face `trainer_state.json`, world-models (its own layout and queue). CSV/MLflow/wandb later. Per-project rules in TOML.
- **Status, honest:** running / idle / stalled (with hysteresis) / nan / done / failed / ended (unknown) / queued. `run.json`'s `exit_code` and `finished_at` make done/failed exact for runs started through `log_run.py`.
- **Repo-native layouts are first-class.** world-models has its own (`jobs/`, `run-data/`, `report.py`, `research-state.md`, no `log_run.py`), and the conventions say to follow a repo's own layout. So the world-models adapter must produce batches, arms and seeds by itself, and phase 2 is validated on `gh395_mem_rerun`, not only on `local-fine-tune`.
- **Small additions to `log_run.py`** (skills repo, Owen's call): optional `--loop`, `--batch`, `--arm`, `--started-by` in `run.json`. Without them the judge infers arm and seed from `<arm>-s<seed>` names.
- **`trajectory.json` v2.** Today a `log_run.py trajectory` row has one backing run, one primary and one noise-floor scalar, which can't hold arms × seeds × cells. The daemon becomes the single writer of a versioned v2 schema (one row per batch/exam, cells, CIs, refusals). It still reads v1 files. Each verdict is also recorded as an aggregate run (`seed: "not-applicable: aggregate of …"`), so it's citable under the conventions. The daemon never writes inside run directories. The research-loop skill's single-writer rule is updated to say so.

## 5. The engine (Rex-grade)

Unchanged from v3 in substance:
- **One Rust workspace:** `turing-core` (model, op log, replica, status), `turing-stats` (§3.3), `turing-render` (wgpu GPU charts), `turing-ui` (panes, layout, actions, palette, motion). These compile into the daemon, a native app (Mac/Windows/Linux) and WASM (web, phone).
- **Replication:** the daemon emits an ordered op log with revision numbers. Clients are replicas that apply ops with the same code, so every read is local and instant, and offline catch-up resumes from revision N.
- **GPU charts:** 10M points at display refresh. Text from a glyph atlas. The same renderer runs natively and in WebGPU/WebGL2.
- **Phase 0 spike** picks egui vs a small custom UI on wgpu, on measured frame time and feel.

## 6. Agents drive it (and the skill Owen asked for)

**CLI `turing`**, same action table as the UI:

| Group | Commands |
|---|---|
| Loop | `turing loop new BRIEF` (drafts `project.toml` for the Design gate), `turing loop status` (everything an agent needs to resume), `turing loop promote`, `turing loop stop` |
| Runs | `turing ls`, `turing summary`, `turing tail`, `turing log`, `turing compare BATCH --json` (per arm vs control: paired diffs, SD(diff), t-CI, outcome, smallest detectable effect, refusals) |
| Waiting | `turing wait RUN\|BATCH --for done\|verdict\|gate\|escalation [--timeout 9m]`: for short waits only. Checks the current state first, fixed exit codes, resumes after a dropped connection. Day-long batches use the resume pattern in §3.4, not waiting |
| Launch | `turing propose batch.toml` (arms, seeds, target, resources) → returns a gate ID; `turing launch` only after the gate passes; `turing seeds add BATCH` |
| View | `turing show …` (drives Owen's panes), `turing layout apply` |
| Discovery | `turing api list/describe`, `turing events --json`, `turing mcp` |

**The skill.** Owen asked for a skill that lets agents drive the app. It's built **with each phase, not at the end**, because agents are the main users:
- It **replaces the current `turing` skill** in `oap22/skills`: same name, same file contract, plus the `turing` commands, the waiting pattern (Claude Code caps a foreground command at about 10 minutes, so loop `turing wait --timeout 9m` or run it in the background), and "never write a score; the judge does".
- It hands off to `research-loop` (discipline), `run-design` (designing runs), `rosie` (cluster details) and `research-principles` exactly as now. Those skills only gain links to `turing` commands.
- `turing skill setup` installs it into Claude Code and Codex on any machine.
- Each phase's check (§16) includes "an agent, given only the skill, completes the phase's task".

**Safety:** Turing's RSI engine ran `claude -p --permission-mode bypassPermissions` inside a git sandbox. The new design never starts agents itself. Agents run in Rex under Owen's normal permission settings, and the app only offers them commands with checked arguments.

## 7. Panes (loop-first)

1. **Loop timeline:** batches and the exam in order, the primary cell's Δ vs control with t-CIs and the MDE line, outcome glyphs (improving / no effect / inconclusive / refused), promotions, gates and escalations marked, guardrail cells underneath. (Turing's trajectory pane, done right.)
2. **Batch:** arms × seeds grid, paired diffs per seed, SD(diff), CI per cell, refusals with their reason (e.g. "config diff has 2 changes, declared 1"), status of every run.
3. **Run:** chart(s), media/clips, log, config, notes, linked to the selected run.
4. **Inbox:** approval cards (Design, Cost, Surprise, Environment) and escalations, answerable with one key. The same cards arrive on the phone through ntfy.
5. **Journal:** the project's `JOURNAL.md`, `DEAD-ENDS.md`, `OPEN-QUESTIONS.md`, brief, rendered and searchable, read-only. Agents write them through the skill.
6. **System:** GPU/CPU/RAM/disk and queue state for every target.
7. **Agents:** transcripts (Claude Code / Codex) linked to the runs and batches they started, scrubbable in time.
8. **World model:** dream vs reality, drift over the imagined horizon, object tracks from the project's own scorer (v5 research question).

**Time travel:** one scrubber moves every linked pane, including the agent transcript, to the same moment.

## 8. Notifications

ntfy, self-hosted on Cthulhu, Tailscale + loopback only. It carries gate approvals and escalations with **action buttons** (approve / deny; continue / abandon / extend_cap), plus run done / failed / nan / stalled and loop stopped / saturated. A button press calls the daemon's API with a single-use token. Unknown until tried: how promptly iOS delivers pushes from a self-hosted ntfy server.

## 9. Compute targets, onboarding, launching

As in v3:
- **Targets:** `local` / `ssh` / `slurm`, one ssh connection each, nothing installed remotely.
- **Onboarding:** connect, test, roots, poll interval, then **launch permission** (`off` / `approve each` / `allowed`) with required limits: max concurrent jobs, GPUs per job, wall time, partitions/QOS, working dirs, daily GPU-hour budget, GPU jobs only.
- **Launch:** `local` through a Rex block; `slurm` via `sbatch` over ssh, from the `rosie` skill's templates; Rosie is forced to `approve each` and to its rules (≤ 23:59:00, ≤ 4 running, no `--qos=normal`, no `--pty`).
- **world-models is Spark-only** (Owen, 6 Dec 2026): for that project the tool watches and launches only on Cthulhu. It never polls or submits to Rosie, so world-models' `AGENTS.md` stays as it is. World-models exams, which run on Rosie, stay manual (Owen submits them as today). The tool judges them once their outputs are on Cthulhu (copied into `results/GH-<n>/` as the repo's rules say). Other projects may add a `slurm` target for a cluster under that cluster's own rules.
- **Exam jobs** on a permitted target use the same launch path and limits.

## 10. Clients and feel

- Native app (Mac / Windows incl. Arm / Linux) and WASM web/phone from the same crates. No Tauri.
- Input to first changed frame ≤ 8 ms native, ≤ 16 ms web.
- Motion is drawn in the renderer (panes slide, axes ease), 120–160 ms springs, one switch to turn it off.
- Workspaces 1–9, split tree, zoom as a view, undo close, focus history, ⌘K palette.
- Hidden panes cost nothing.

## 11. Paper pipeline

Any chart becomes a Matplotlib house-style figure stamped with run IDs, batch, eval-set hash and git SHA. `turing fig` regenerates every figure of a writeup. The `research-loop` skill's `writing.md` rule ("every number cites a run ID") becomes checkable.

## 12. Security

- Tailscale + loopback only.
- Reads open on the tailnet; writes need a token; launches need token + target permission + gate.
- Append-only audit log.
- All run, note and transcript text is untrusted (never HTML, never in a shell command). Launch commands come only from validated templates.
- Optional separate-user judge (§3.2).

## 13. Budgets

Keep `SPEC.md` §3. Add:

| What | Budget |
|---|---|
| Input to first changed frame | ≤ 8 ms native, ≤ 16 ms web |
| Chart pan/zoom with 10M points | display refresh |
| Last run of a batch finished → verdict posted | ≤ 10 s after the scorer output exists |
| Gate/escalation → phone | ≤ 5 s |
| `turing wait` return after the condition | ≤ 1 s |
| Replica catch-up after an hour offline | ≤ 300 ms |
| Daemon RSS, 500 runs indexed | ≤ 80 MB |

The native frame and input budgets judge the app's own work (Owen, 2026-12-08). A frame runs from the root `render()` until paint is done. Input to frame runs from the input until paint is done for the frame that draws it. After paint, GPUI waits for a free display buffer; at the display's refresh rate that wait fills the rest of the frame, so the bench reports it (display wait, input to present) and does not judge it. Jank is counted as dropped frames: a moving frame that misses a refresh.

## 14. Risks

| Risk | Plan |
|---|---|
| A year+ of work for one person | Every phase ships something used daily (§16) |
| Agent and judge as the same user | Detection now; separate user before loop 2 |
| Statistics misused | CIs and spread always shown; suggestions only; refusals over guesses |
| Launching wastes GPU or breaks cluster rules | Off by default; limits; approve-each on Rosie; audit log |
| Custom GPU UI cost | Phase 0 spike decides |
| Transcript formats change | Lenient, versioned adapters |

## 15. Reuse from the Turing repo, concretely

| Turing file | Use |
|---|---|
| `research/loop/metrics.py` (cells, deltas, REFUSED_* logic, saturation) | port the refusal logic to `turing-stats`; replace the 1σ test with paired t-CIs (§3.3) |
| `research/loop/trajectory.py` (row encoder) | port the schema (keep reading old `trajectory.json` files) |
| `research/loop/escalation.py` (reasons, three-word decisions, file drop, re-push) | port nearly as is |
| `research/loop/integrity.py` (`_chain`) | keep as an optional check on `metrics.jsonl` |
| `research/rsi/verifier.py` (hash lock) + `cheat.py` (lock change, symlink escape, self-report gap) | port into the judge |
| `research/contracts.py` (Cap, Attempt, Verifier shapes) | port the shapes to Rust types; make "caps only grow" true in the type itself, which Turing's §17 lists as a gap |
| `desktop/…/layout.ts`, `fs_dispatch.rs`, `fsroots.rs` `fs_tail` | port the layout logic and the tail/batch ideas |
| `research/rsi/*` engine, `solver/`, `backends/`, `problems/` | leave; agents run in Rex instead |

## 16. Build order

> **Superseded by H2 (7 Dec 2026)** for the checkpoints and checks. The phase order still holds.

Each phase ends with something Owen uses, then a stop. The skill grows in every phase.

- **0. Spikes:** GPU chart (egui vs custom, native + WASM); op-log replica on real data; ntfy with action buttons on Owen's phone. *Stop: pick the UI toolkit.*
- **1. Core + contract.** `turing-core` with the op log; the daemon reads the research-loop file contract, TensorBoard, HF and world-models; honest status; ntfy; install as a service. The Svelte UI is a client of the new protocol. *Check: a `local-fine-tune` run and a `log_run.py` run show up live and the phone buzzes when they finish.*
- **2a. Judge existing batches.** The world-models adapter yields batches/arms/seeds; `turing compare BATCH --json` with the like-for-like refusals (§3.2) and paired t-CIs (§3.3); the Batch pane on the current UI; the `turing` skill v1. *Check: an agent given only the skill reproduces `report.py`'s numbers on `gh395_mem_rerun` and refuses an injected confound (an extra config change, a mixed host).*
- **2b. Loops and gates.** `project.toml`, Design/Cost/Promote gates as Inbox cards and ntfy buttons, `turing propose` / `launch` on Cthulhu (Rex blocks), `turing loop status`. *Check: Owen approves a batch from his phone; it runs; the verdict arrives on his phone.*
- **2c. Exam, stop rules, escalations,** and the optional resume hook (§3.4).
- **3. Compute + onboarding + launching.** ssh/slurm targets, permissions, limits, Rex-block and sbatch launches, audit log. *Check: an ssh target is added through onboarding, and a batch launched there with approval shows up live.*
- **4. Native + WASM client.** Loop timeline, Batch, Run, Inbox, Journal, System panes; palette, keys, motion; Svelte retired. *Stop: Owen tries the feel against Rex.*
- **5. Time travel + Agents pane.**
- **6. Autopilot v2:** stop-arm suggestions from learning curves (labelled suggestions only), add-seeds suggestions from the smallest detectable effect, anomalies.
- **7. World-model panes.**
- **8. Paper pipeline; separate-user judge; loop 2 measurement; more adapters; ask Superlogical about a custom Rex block.**

## 17. Name

**Recommendation: keep "Turing".** The research loop (the heart) is Turing's. The skills already say `turing` and `TURING_RESEARCH_RESULTS_ROOT`, and the `turing` skill already describes "the app that renders runs live". This is Turing's next version: the loop kept, the desktop and fleet replaced. The old repo becomes its history (or the new code moves into it).

If you want a fresh name, ideas that fit the box's naming (Cthulhu, nyarlathotep) or the loop:
- **Yog** (Yog-Sothoth "knows all times": time travel; short CLI: `yog wait`)
- **Ratchet** (progress only counts when it clears the noise)
- **Assay** (testing against a frozen standard)

Names not checked for clashes yet.

## 18. Open questions for Owen

1. Separate Unix user for the judge: before loop 2 only (current plan), or sooner?
2. Answered 6 Dec 2026: name Turing; code in the Turing repo; skills-repo PR allowed; world-models Spark-only (no `AGENTS.md` PR).

## 19. What changed since v3

| Change | Why |
|---|---|
| The research loop became the spine (§3) | Owen: the loop is the biggest thing |
| The file contract from the skills repo, instead of an invented `run.json` | It already exists and agents already follow it |
| The daemon is the judge; the agent can't write scores | Turing's ADR: only isolation enforces a frozen verifier |
| Paired, seed-matched CI replaces the 1σ test; floor never from earlier rounds | Turing's test gives ≈24% false "improving"; its journal shows the floor failure |
| **v4.1, after a review against real world-models batches:** | |
| Rounds → batches (control + k arms, one commit, one host class) + promotion + a one-shot exam | That's how `gh395_mem_rerun` and real ablations run; only an exam on held-out seeds can confirm |
| The judge reads scorer output and checks like-for-like, instead of running evals behind a hash lock | world-models' real failures were confounds (config, host, commit, scorer), not tampering |
| Paired t-interval, SD(diff), three outcomes vs the MDE, smallest detectable effect; no percentile bootstrap at n = 5 | A bootstrap on 5 points gives intervals that are too narrow; "saturated" mixed up "no effect" with "can't tell" |
| No separate noise-floor phase; no confidence sequences in v1 | The concurrent control is the noise measurement; seeds finish in parallel, not as a stream |
| One primary cell + guardrail cells; pluggable decision rule | Several arms and cells are a multiple-comparison problem; world-models has its own pass rule |
| Agents stateless between batches; ntfy + an optional resume hook | Batches take about a day; waiting in a session doesn't work |
| `trajectory.json` v2 with the daemon as single writer; repo-native layouts first-class | The skill's v1 schema can't hold arms × seeds × cells; world-models doesn't use `log_run.py` |
| Phase 2 split into 2a/2b/2c, first proving value on real batches | It was about 12 subsystems checked only on a toy task |
| Async verification, queue-wait cap, GPU-hour caps | ML runs take hours and sit in queues |
| Gates → approval cards with ntfy action buttons | The research-loop skill's gates, answerable from a phone |
| Notebook = the project's own journal files, not a DB | Files are the record; the DB is only an index |
| Skill built every phase; replaces the `turing` skill | Owen asked for a skill that drives the app |
| Name: keep Turing | §17 |

---

# Appendix A: loop contracts (draft, 6 Dec 2026)

These are the files and outputs agents and the daemon agree on. Values in examples are illustrative, not real world-models settings, unless marked.

## A1. `loop-<slug>/project.toml` (frozen; changed only by a new epoch through the Design gate)

```toml
schema = "turing.loop/1"
slug   = "mem-carry"
brief  = "world-models:docs/research-state.md#research-question-version-5"   # repo:path#anchor
epoch  = 1                     # bump = new verifier epoch; earlier batches stay judged under their epoch

[decision]
primary_cell = "pong/practice:dream_recall"   # "<type>/<split>:<metric>"
direction    = "higher"         # or "lower"; the judge flips sign internally
mde          = 0.05             # smallest meaningful effect, in the metric's units
rule         = "paired_t3"      # default three-outcome rule (A4); or a project plugin

[[guardrail]]                   # non-inferiority: arm − control must not be below −margin
cell   = "pong/practice:return"
margin = 1.0

[seeds]
practice = [10, 11, 12, 16, 17] # illustrative
exam     = [13, 14, 15]         # never allowed in a practice batch (REFUSED_EXAM_SEED)

[exam]
rule   = "plugin:world_models.pass_391"   # project's own predicate
target = "manual"               # world-models exams: submitted by Owen; judged when outputs land

[like_for_like]
host_class   = "spark"          # all runs in a batch must match
max_declared_changes = 1        # config keys an arm may differ from control by
ignore_keys  = ["run.notes", "run.purpose", "seed", "logdir"]

[compute]
targets = ["cthulhu"]           # world-models: Spark only (Owen, 6 Dec 2026)

[caps]                          # only grow via extend_cap
gpu_hours        = 200
wall_days        = 14
queue_wait_hours = 48
batches          = 6

[stop]                          # judged after every batch; pauses the loop for Owen
non_improving_batches = 2       # consecutive NO_EFFECT or INCONCLUSIVE on the primary
guardrail_failures    = 1
max_gpu_hours_per_point = 40
```

## A2. `batch.toml` (an agent's proposal; becomes a Cost gate)

```toml
schema  = "turing.batch/1"
loop    = "mem-carry"
batch   = "b03"
parent  = "b02"                  # optional lineage; control = b02's promoted winner
commit  = "a1b2c3d"              # pinned; the judge checks every run used it
target  = "cthulhu"
command = "jobs/common/train.sh {arm} {seed}"   # from a validated template; no free shell

[[arm]]
name    = "control"
changes = {}
[[arm]]
name    = "carry2x"
changes = { "model.detail_stream.memory" = 2 }  # exactly the declared change

seeds     = "practice"           # or an explicit subset
resources = { gpus = 1, wall = "20h" }
estimate  = { gpu_hours = 100 }  # shown on the approval card
```

## A3. Refusal codes (the judge's like-for-like checks)

| Code | Meaning |
|---|---|
| `NO_CONTROL` | batch has no control arm, or control runs are missing |
| `CONFIG_DIFF_MISMATCH` | an arm's config differs from control by anything other than its declared change |
| `MIXED_COMMIT` | runs used different commits |
| `MIXED_HOST` | runs on different host classes |
| `RUN_FAILED` | a run's exit code ≠ 0 (rerun it with the same config and seed; cite the rerun) |
| `RUN_LOST` | a run vanished or never finished |
| `RESUMED_UNDECLARED` | a run resumed (steps went backwards) and the batch didn't declare resumes allowed |
| `UNBALANCED_SEEDS` | an arm has seeds the control lacks, or vice versa (pairing uses the intersection; this is a warning below 3 shared seeds, a refusal at < 3) |
| `TOO_FEW_SEEDS` | fewer than 3 paired seeds |
| `EXAM_SEED` | an exam seed appears in a practice batch |
| `SCORER_MISMATCH` | scorer version differs between arms |
| `EVAL_SET_CHANGED` | eval-set hash differs from the loop's epoch |
| `SELF_REPORT_GAP` | an agent-reported number differs from the judge's by > 5% (a flag, not a refusal) |

A refused batch is still logged with its reason. It is never silently dropped.

## A4. The default rule `paired_t3`

For an arm vs control on a cell, over the seeds both have (n ≥ 3):

```
d_s   = sign · (arm_s − control_s)        sign = +1 if direction = higher, −1 if lower
mean  = average of d_s
sd    = sample standard deviation of d_s
se    = sd / √n
t     = Student-t 97.5% quantile, n − 1 degrees of freedom   (n = 5 → 2.776)
CI    = [mean − t·se, mean + t·se]

IMPROVING     if CI.low > 0 and mean ≥ mde
NO_EFFECT     if CI.high < mde
INCONCLUSIVE  otherwise
smallest detectable effect ≈ (t + t₈₀) · se      t₈₀ = Student-t 80% quantile, n − 1 df (approximate, 80% power)
```

Also reported: the pair correlation between arm and control across seeds, and the unpaired spread of each arm. Guardrail cells: PASS if `CI.low > −margin`, else FAIL. Several test arms: every arm is reported. A winner is promoted only by Owen (Promote gate), which shows how many arms were tried. That keeps "best of k" visible instead of hiding it.

## A5. `trajectory.json` v2 (single writer: the daemon)

```json
{
  "schema": "turing.trajectory/2",
  "loop": "mem-carry",
  "rows": [
    {
      "kind": "batch", "batch": "b03", "parent": "b02", "epoch": 1,
      "commit": "a1b2c3d", "host_class": "spark", "eval_set_sha256": "9f2c…",
      "arms": [
        { "arm": "carry2x", "n": 5,
          "cells": {
            "pong/practice:dream_recall": { "mean": 0.071, "sd": 0.030, "ci": [0.034, 0.108],
              "outcome": "IMPROVING", "sde": 0.052, "pair_r": 0.81 },
            "pong/practice:return":       { "mean": -0.4, "ci": [-0.9, 0.1], "guardrail": "PASS" } } }
      ],
      "refusals": [],
      "cost": { "gpu_hours": 98.5, "queue_wait_hours": 0 },
      "human_gate_load": 2,
      "aggregate_run": "2026-12-20-mem-carry-b03-verdict",
      "judged_at": "2026-12-20T09:14:00-06:00"
    }
  ]
}
```

Readers accept `turing.trajectory/2` and the skill's v1 rows. Rows are append-only. A correction is a new row that points back, like the journal.

## A6. `turing` CLI behaviour

- `--json` on every command; IDs in all output.
- **Exit codes for `turing wait`:** 0 condition met · 1 condition can never be met (run failed, batch refused) · 2 timeout · 3 daemon unreachable after retries · 4 bad arguments.
- `turing loop status --json` returns everything an agent needs to resume with no memory: the loop, the latest batch and its verdict, open gates, open escalations, caps used, stop-rule state, and the next allowed actions.
- Every write needs the token; every launch also needs the target's permission and a passed gate.

## A7. Op-log event types (daemon → clients, also `turing events --json`)

`run_added` · `points_appended` · `media_added` · `status_changed` · `batch_judged` · `gate_opened` · `gate_decided` · `escalation_opened` · `escalation_decided` · `loop_paused` · `loop_stopped` · `launch_started` · `launch_finished` · `note_added` · `layout_changed` · `target_health`. Each carries a revision number. A client resumes with "since revision N".

---

# Appendix B: the Turing repo after the merge (draft)

```
turing/
  Cargo.toml                 Rust workspace
  crates/
    turing-core/             model, op log, replica, status, adapters' shared types
    turing-stats/            paired_t3, refusals, guardrails, smallest detectable effect
    turing-adapters/         research-loop contract, TensorBoard, HF, world-models (from runviewer)
    turing-render/           wgpu charts, media, text          (after phase 0)
    turing-ui/               panes, layout, actions, palette    (after phase 0)
    turingd/                 the daemon (from runviewer's src/)
    turing-cli/              `turing`
  web/                       today's Svelte client until phase 4, then the WASM host page
  skills/turing/             source of the `turing` skill (synced to oap22/skills by the one PR)
  docs/adr/0012-*.md         this design, as Turing's next ADR
  legacy/                    the Python research loop, deleted piece by piece as §15 ports land
```

**Order of moves:**
1. Copy the runviewer code (the checkpoint commit `ec94611` here) into `crates/turingd` and `web/`, with its history noted in the commit message.
2. Write this design as ADR 0012, superseding ADR 0011's operator surface and keeping its loop decisions (§1 frozen verifier, §3 per-type scores, §4 escalation, §5 caps), with the statistics replaced (§3.3).
3. Move the dormant fleet stack and the Tauri desktop into `legacy/` in one commit, so `main` builds without them.

---

# Appendix C: panes and the Rex feel (draft, 6 Dec 2026)

Rex's model, read from its 231 client actions (6 Dec 2026), mapped onto research. Rex's default key bindings aren't exposed by its API, and Owen has no `init.lua`, so the keys below are **Ghostty-style guesses, not checked against Rex**. They live in one keymap file with a "rex" preset that Owen adjusts once. **Update (D3): Rex's real Mac defaults are now known and replace these guesses.**

## C1. Window anatomy

> **Superseded by D9–D11 and the mockup** (Panes / Agents views, sections by machine, the machine bar).

```
┌ sidebar ────────────┬ tabs: [Overview ●] [Batch b03 ◐] [Runs] [Journal] + ─────────┐
│ LOOPS (= sessions)  │┌ Loop timeline ─────────────────────┬ Inbox ───────────────┐│
│ ▸ mem-carry   ◐     ││ b01  b02  b03…   exam               │ ● Cost gate: b04      ││
│   gh-fine-tune ●    ││  Δ dream_recall, t-CI, MDE line     │   2 arms × 5 seeds    ││
│                     ││                                     │   ~100 GPU-h [A]/[D]  ││
│ ACTIVITY            │├ Batch b03 ─────────────┬ Run carry2x-s11 ───────────────────┤│
│ Needs you      2    ││ arm × seed grid        │ chart (linked)                     ││
│ Problems       1    ││ paired Δ, CI, refusals │ ────── step cursor ──────          ││
│ Running        9    ││                        │                                    ││
│ New results    1    │└────────────────────────┴────────────────────────────────────┘│
│ cthulhu GPU 78% ▂▅▇ │ ⌘K palette · ⌘P go to · 3 hidden panes                     │
└─────────────────────┴───────────────────────────────────────────────────────────────┘
```

| Rex | Turing |
|---|---|
| Session | **Loop** (a research question). "Change Session…" → switch loop. A "Scratch" session holds runs that belong to no loop. |
| Tab | A view inside the loop: Overview, a batch, runs, journal. Status dot + unread mark, like Rex tabs. |
| Pane (block) | A pane (§C2), in a split tree; floating and minimized panes too. |
| Activity sidebar (by priority / by session) | **Activity**: Needs you (gates, escalations) · Problems (failed, NaN, stalled, refused) · Running · New results (unread verdicts). Same two groupings. |
| Block status working / blocked / error / done | running / **waiting on you** / failed / done. Same four colours everywhere: yellow, blue, red, green. |
| Go to Anything | Go to: a loop, batch, arm, run, series, pane or action (§C5). |
| Quick terminal | **Quick look** (a floating pane over everything): the latest verdict, or a run's live chart. Space on any run. |
| Undo close, focus history | the same: 60 s undo; Back/Forward through focus. |
| Key sequence hints | the same: after a leader key, a hint strip shows the next keys. |

## C2. Pane catalogue

Every pane: a title bar of 26 px (type glyph, subject, **linked ⛓ / pinned 📌** state, zoom/close buttons on hover), a clear empty state, and no data work while hidden.

| Pane | Shows | Keys inside |
|---|---|---|
| **Loop timeline** | batches and exam in order; the primary cell's Δ vs control with t-CI bars and the MDE line; outcome glyph per batch; promotions as arrows; gates/escalations as markers; guardrail cells as a thin strip under it | ←/→ batch, Enter open batch tab |
| **Batch** | arm × seed grid (cell = the seed's score, colour = paired diff vs control); per arm: mean Δ, SD(diff), CI, outcome, smallest detectable effect; refusals with plain reasons ("config differs in 2 keys, declared 1") | arrows move, Enter opens that run, `c` config diff vs control |
| **Chart** | one or more series for the linked run(s); seed bands in Compare mode; the shared step cursor; Matplotlib export | `s` pick series, `m` mean/bands, `l` log y, `e` export |
| **Media** | clips and images by step, follow-latest; dream vs reality side by side when the run has rollouts | ,/. step, `f` follow |
| **Log** | stdout tail, search, jump to first traceback | `/` search, `G` end |
| **Config** | the run's config; diff vs control or any run, only differences by default | `d` toggle diff |
| **Inbox** | approval cards and escalations, newest first; one key each | `a` approve, `d` deny; `1/2/3` continue/abandon/extend_cap |
| **Journal** | the project's JOURNAL / DEAD-ENDS / OPEN-QUESTIONS / brief, rendered, searchable, read-only | `/` search |
| **System** | per target: GPU util/mem/temp/power, CPU, RAM, disk, queue; history charts, all visible (Owen's earlier request) | — |
| **Agents** | agent transcripts linked to runs and batches; follows the step cursor in time | ,/. step |
| **World model** | dream vs reality frames, difference heat map, drift curve, object tracks | ,/. frame |

## C3. Linking and the shared cursor

Each tab has one **focus context**: `{loop, batch, arm, run, series, step}`. Selecting something in any pane updates the context, and every **linked** pane in the tab follows it on the next frame. A **pinned** pane keeps its subject (toggle with `p`). The **step cursor** is part of the context, so scrubbing one chart moves the clips, the log line, the transcript and the System sample to the same moment (time travel).

## C4. Actions and keys

Action names reuse Rex's where they exist, so the vocabulary is shared. Keys are configurable in `~/.config/turing/keys.toml`; preset `rex` (below, unverified Ghostty-style guesses) or `vim-leader` (Ctrl+Space, then a letter; the default in browsers, where the browser owns ⌘W/⌘T/⌘1–9).

| Action | Rex name | Key (preset `rex`, unverified) |
|---|---|---|
| Split right / down / best fit | `pane.split.right` / `.down` / `.auto` | ⌘D / ⌘⇧D / ⌘⌥D |
| Focus left/right/up/down | `pane.focus.*` | ⌘⌥ arrows (and ⌘⌥ h/j/k/l) |
| Move pane | `pane.move.*` | ⌘⌃⇧ arrows |
| Zoom | `pane.zoom` | ⌘⇧Enter |
| Balance splits | `pane.balance` | ⌘⌃= |
| Resize mode | `client.mode.enter resize` | ⌘⌃R, then arrows, Esc |
| Close pane / undo close | `pane.close` / `session.undo_close` | ⌘W / ⌘⇧T |
| Float / minimize floating | `pane.float` / `pane.minimize_floating` | ⌘⌥F / ⌘M |
| New tab / go to tab 1–9 / next/prev | `client.tab.*` | ⌘T / ⌘1–9 / ⌘⇧] ⌘⇧[ |
| Switch loop | `session.switch` | ⌘⌃S |
| Command palette / Go to anything | `client.palette.toggle` / `pane.go_to` | ⌘⇧P (and ⌘K) / ⌘P |
| Activity sidebar / focus Activity | `client.sidebar.activity.toggle` | ⌘⇧A |
| Back / forward (focus history) | `focus_history.*` | ⌘[ / ⌘] |
| Quick look | `turing.quick_look` | Space on a run; ⌘⌥Space anywhere |
| Next / previous run in list | `turing.run.next/prev` | j / k |
| Scrub step | `turing.cursor.step` | , / . (⇧ = ×10) |
| Approve / deny focused gate | `turing.gate.approve/deny` | a / d (in Inbox), confirm with Enter |
| Escalation answer | `turing.escalation.*` | 1 continue · 2 abandon · 3 extend_cap |
| Export figure | `turing.chart.export` | ⌘E |

Rule from the Run Viewer spec: **act on key/pointer down, never on release.**

## C5. Palette and Go to Anything

- One box, opened in the same frame as the key, results updated per keystroke ≤ 16 ms (the index lives in the client replica).
- **Prefixes:** `>` actions · `@` runs · `#` batches · `~` loops · `:` series (opens a chart) · `?` journal text.
- **No prefix:** everything, ranked by recent use, then fuzzy score.
- Every action row shows its key, so the palette teaches the keys (as Rex's does).
- Enter runs it; ⌘Enter runs it in a new split; ⌥Enter in a floating pane.

## C6. Motion

All motion is drawn by the renderer, so charts animate their own geometry and nothing is ever stretched. One setting (and the OS "reduce motion") makes every change instant.

| Change | What moves | Duration / curve |
|---|---|---|
| Split | the new pane grows from the split edge; its sibling shrinks; content of both re-lays out once, at the end | 140 ms, spring (critically damped) |
| Close | siblings expand into the gap; the closed pane fades and scales to 97% | 120 ms |
| Zoom / unzoom | the pane's frame grows to fill the tab; other panes fade to 0 behind it | 160 ms |
| Focus change | the active border fades in on the new pane; the old one dims to 85% | 90 ms |
| Tab switch | the whole tab layer slides by 24 px in the direction of travel and fades | 120 ms |
| Floating pane / Quick look | scale 96% → 100% + fade, with a soft shadow | 110 ms |
| Palette | fade + 4 px rise | 90 ms |
| Axis range change (new data out of range) | axes ease to the new range; at most once a second, so live data never jitters | 160 ms |
| New Activity item | slides in at the top of its group; its dot pulses **once** | 180 ms |
| Live data | new points appear without animation, the next frame | — |

**Calm rules:** nothing blinks or flashes, numbers don't "count up", there are no loading spinners for data the client already has, and nothing moves that you didn't cause, except new Activity items and live points.

## C7. Look

> **Superseded by D1, D10 and D11** (colours derived from the theme; darker background, lighter panes).

- The neutral graphite dark and light themes Owen approved for the Run Viewer, and the same status colours: green done, yellow running, red failed, plus **blue for "waiting on you"** (Rex's "blocked").
- Numbers in tabular monospace figures; units always shown.
- Dense by default: 26 px pane bars, 22 px list rows; a "comfortable" density setting.
- Pane chrome can hide entirely (Rex-like), leaving a 1 px divider and the active border.

## C8. Default layouts per tab

| Tab | Layout |
|---|---|
| Overview (per loop) | Loop timeline (left 65%) │ Inbox (right); below the timeline: the latest batch's summary strip |
| Batch | Batch grid (left 45%) │ Chart (right top) ─ Log (right bottom, 30%) |
| Runs | run list (sidebar-like pane) │ Chart │ Media |
| Journal | Journal (left) │ Batch summary of the entry under the cursor (right) |
| Scratch | Chart │ Log │ System |

Agents can open a prepared layout with `turing show` / `turing layout apply` (for example "review b03": Batch + Chart in Compare mode + Config diff).

## C9. Phone

- One pane at a time; swipe left/right through the tab's panes; the bottom bar holds Inbox · Loops · Activity · Search.
- **Inbox first:** the phone's main job is answering gates and escalations and glancing at verdicts. The ntfy buttons reach the same actions.
- Charts: pinch to zoom, drag to scrub the step cursor.

## C10. Persistence

- The layout per tab is stored by the daemon as ops. Each device has its own layout for each tab, because a phone can't show a 4-pane split. The desktop layout is the default for new devices.
- Undo close keeps the pane's full state for 60 s.
- Focus history: up to 100 entries per tab.
- Scroll positions, zoom levels and series choices are part of a pane's state and survive restarts.

## C11. Per-pane performance rules

- A pane subscribes to data only while visible; zoomed-over and other-tab panes unsubscribe after 2 s (so quick toggles don't refetch).
- Charts redraw only when data, size or cursor changed; at most once per frame.
- Media decode off the main thread; an image swaps in only after it has decoded.
- Each pane type has a budget in `perfcheck`: open ≤ 1 frame when the data is in the replica; ≤ 100 ms when it must be fetched.

# Appendix D: Owen's feedback on the shell mockup (6 Dec 2026)

Owen liked the motion settings and the feel. Changes he asked for:

1. **As many common named themes as we can find.**
2. **A terminal pane built on libghostty** if possible. This reverses "leave terminals to Rex" for one pane type only; Rex stays the main multiplexer.
3. **Rex-level polish.** The mockup looked "vibe coded", so study Rex's small details (D3).
4. **Onboarding:** smooth and appealing, one thing at a time, with fades between steps (D5).
5. **The sidebar** should look nicer, with sections that collapse and threads that can be *settled*, like T3 Code (D4).
6. **No key hints in a bottom bar.** Commands live in the palette (D6).
7. **Every action through the API**, so agents can do everything, including pulling data (D2).

## D1. Themes: every Ghostty theme, by name

- **Source:** the theme files Ghostty ships (from iTerm2-Color-Schemes, MIT licence), one file per theme, with the theme's name. That gives every common theme under its usual name (Catppuccin, Tokyo Night, Kanagawa, Gruvbox, Nord, Rosé Pine, Solarized, Dracula, …), several hundred in total.
- **The terminal pane and the UI use the same theme**, so the app matches Owen's terminals. The default is Owen's own **Kanagawa Dragon** (from `cthulhu-setup/dotfiles/ghostty`).
- **The UI colours are derived from the theme file, never hand-picked per theme:**
  - The ground, the pane fill and the bar colour are mixes of the background toward the foreground (for example 0%, 3% and 6%).
  - Lines are 12% foreground and muted text is 55% foreground.
  - Status colours come from the ANSI colours: green = 2, yellow = 3, red = 1, blue = 4 ("waiting on you"). The bright variants are used when a colour fails contrast.
  - Chart series come from ANSI 4, 3, 5, 6, 2 and 1, then the bright ones.
  - The focus ring is the foreground (neutral) by default, so blue keeps meaning "waiting on you".
- **A contrast check runs on each theme:** muted text must reach 4.5:1 against the pane, and each status colour 3:1. If a colour fails, it moves toward the foreground until it passes. One function, unit-tested over every bundled theme.
- **Followed automatically:** a light/dark pair (for example "Kanagawa Lotus" by day, "Kanagawa Dragon" by night) follows the OS setting. `turing theme set NAME`, or the palette's `Theme:` entries, preview the theme live while you move through the list.
- **Custom themes:** drop a Ghostty-format file in `~/.config/turing/themes/`.

## D2. Every action is an API call

The rule: **the UI has no private powers.** Every button, key and palette entry calls a named action through the same daemon API that agents use. A test enforces it: every action in the registry has a CLI form and a JSON schema, and the client contains no code path that changes state without an action.

- **One action registry** in `turing-core`. Each action has:
  - a name (Rex style, for example `pane.split.right`, `loop.gate.approve`, `run.tag`);
  - typed arguments with a JSON Schema;
  - a permission class: read, view, write or launch;
  - its result type.
- **Three doors, one table:**
  - the HTTP/WebSocket API (`POST /api/do {action, args}`);
  - the CLI (`turing do ACTION --arg …`, plus friendly verbs like `turing compare`);
  - MCP tools (`turing mcp`).
  - `turing api list|describe ACTION` prints the schema. The palette lists the same actions.
- **View actions (the UI itself) work on any client:**
  - **Tabs and panes:** `tab.new`, `tab.focus`, `pane.split.*`, `pane.focus`, `pane.zoom`, `pane.close`, `pane.set_subject`.
  - **Moving through runs:** `cursor.step`, `theme.set`, `layout.apply`.
  - **Picking a client:** `--client` picks which one, like Rex's `-C`, so an agent can arrange Owen's screen for review ("open b03 with the config diff").
  - **Seeing the screen:** `client.state` returns what each client shows.
- **Pulling data (read class, no approval needed):**
  - `data.runs` (filter by loop, batch, arm, status, tag; fields chosen by the caller).
  - `data.scalars RUN… --series S… --every K --since STEP`, as JSON, CSV or Arrow IPC. Arrow is for large pulls into pandas or polars.
  - `data.media RUN --step N`, `data.log RUN --grep RE --tail N`, `data.config RUN [--diff OTHER]`.
  - `data.batch BATCH` (the judge's numbers: paired diffs, CIs, outcomes, refusals) and `data.trajectory LOOP`.
  - `data.system TARGET --since T` and `data.journal LOOP`.
  - `data.query SQL` (read-only SQL over the index tables, with a row limit) for anything else.
  - Python: `turing.client` (a thin wrapper, `pip install turing-client`) returns DataFrames.
- **Watching:**
  - `turing events --json --filter …` streams the op log.
  - `turing wait` covers short waits, as before.
- **Writing and launching** go through gates exactly as in §3: an agent can *propose* anything, and only an approval *launches*. Approve and deny are actions too, but the daemon accepts them only from a human-held client token (agents can't approve their own gates).
- **Every action is logged** with who called it (client, agent session, or the UI), so the time-travel view can show "agent arranged these panes at 14:02".

## D3. Polish: what Rex does (docs, changelog and CLI, 6 Dec 2026), and our rules

**From Rex, adopted:**
- **Motion style:** a single setting: **Snappy / Natural / Off**, forced Off by Reduce Motion. Status cues (working dots) still step when motion is off, so state is never hidden.
- **Focus:**
  - The active pane gets an **edge highlight drawn once along the pane's outer edge, above the dividers**. It is not a box inside the pane.
  - **Inactive panes fade to about 70%**, content and surface faded separately.
  - When the window loses focus, the chrome **dims by half**.
- **Tab and thread status:**
  - Working = **dots that light in turn**.
  - Progress = a small **pie**.
  - Blocked = an attention dot. The icon bounces only when blocked (can be turned off).
  - Done = a dot until seen.
- **Activity rows:**
  - The session (for us, the loop) is named under each title.
  - A running thread's latest message types out in a small capsule.
  - A blocked thread's question shows in a box under the row.
- **The palette holds every action *and* every simple setting** ("Change Animation Style…"). Each row shows its shortcut, and **⌘↩ rebinds the shortcut in place**.
- **Prompts reuse the palette**, with one row shape: icon, title, quieter subtitle, right-aligned detail.
- **Copy:** titles end in "…" when they open a prompt ("Change Loop…", "Go to Anything…"). Plain, specific words.
- **Losing the connection:** show the last screen faded under a slim "Reconnecting…" strip, never a blank page.
- **Closing busy work:**
  - Closing something busy shows a small card naming what's running (Return closes, Escape cancels).
  - Undo close is always there.
- **Tint with theme:** UI surfaces take the terminal theme's colours (our D1 derivation). Light and dark theme slots are separate.
- **Hover:**
  - Buttons show their shortcut on hover.
  - A tab's hover card lists its panes, and you can click one to jump.
- **Header behaviour:**
  - Sidebar headers collapse, and the collapse is remembered across restarts.
  - Hovering a header reveals its + button.
  - The list fades at its scroll edges.
  - A collapsed sidebar's toggle shows an attention dot.
- **Pane headers:** shown always, on hover, or hidden (a setting). Pane density is Comfortable or Compact.
- **Self-reported status:**
  - Programs report their own status (Rex's OSC 7501), instead of the app guessing from screen output.
  - For us, `log_run.py` and the daemon's adapters report status. We never scrape it from logs.

**Rex's real default keys (Mac).** They replace the guesses in C4:
- **Tabs and sessions:** ⌘T new tab, ⌘W close, ⇧⌘T undo close, ⇧⌘[ / ⇧⌘] switch tab.
- **Splits:** ⌘D split right, ⇧⌘D split down, ⌘↩ best-fit split.
- **Pane focus and layout:** ⌥⌘arrows focus pane, ⇧⌘↩ zoom, ⌥⌘↩ float, ⌥⌘M minimise.
- **Navigation:** ⌘[ / ⌘] next/previous pane, ⌥⌘[ / ⌥⌘] focus history back/forward.
- **Palettes and pickers:** ⇧⌘P command palette, ⌘P Go to Anything, ⌘K Change Session (for us, **Change Loop…**), ⌘Y Quick Look.
- **Other:** ⌘F find, ⌘, settings.

Turing uses the same keys for the same actions. Its own keys go only where Rex has none: `,` / `.` step, `a`/`d` gates, `1/2/3` escalations, and ⌘E export. ⌘B (sidebar) and ⌘⇧S (settle) follow T3 Code.

**Our rules on top:**
- **One spacing scale (4 px).**
  - Radii: 8 px for controls and rows, 10 px for panes and cards.
  - Borders: hairlines only (foreground at 8%).
  - Shadows only on floating things.
- **One icon set:** Lucide line icons, 16 px, 1.5 px stroke. Never Unicode symbols or emoji.
- **Text:**
  - The system UI font (SF Pro / Inter).
  - Two sizes in the chrome (12 and 13 px) and one weight change (400 → 500).
  - Tabular figures everywhere. Nothing in capitals.
- **Every control has hover, press and focus states, and acts on press.**
- **Every state is designed: empty, loading and error.** Data the client already has never shows a spinner.

## D4. Sidebar (modelled on T3 Code's; its source read on 6 Dec 2026)

> **Superseded by D9 (7 Dec 2026).** Owen dropped the sidebar for a kanban board of agent sessions. We keep the settle-with-undo, snooze and hover-action details from this section on the board's cards.

T3 Code's sidebar isn't a tree. It's one inbox-style list split into **shelves**, and we copy that.

- **Top:**
  - a search row (Search icon plus "Search", `⌘K` opens the full palette);
  - a "New loop" pen button;
  - a loop switcher when there is more than one loop.
- **Shelves:**
  - **Pinned** and **Active** at the top.
  - **Waiting**, **Snoozed** and **Settled** pushed to the bottom.
  - Each shelf header:
    - is 32 px high, in 12 px muted text;
    - has a hairline rule after the label that disappears when a count shows;
    - has a 12 px chevron that rotates −90° when collapsed (150 ms);
    - remembers its open state per device.
  - Settled shows 10 threads, then "Show 25 more".
- **Thread rows:**
  - A *thread* is a batch, an agent session, an escalation, an exam or an investigation.
  - Active, Pinned and Waiting use two-line "card" rows: title, then a meta line in 12 px muted text (loop · arm count · target).
  - Snoozed and Settled use one-line "slim" rows (36 px).
  - Rows are separated by 1 px, with an 8 px radius.
  - Hover, active and selected rows are filled with the foreground at 8 / 11 / 7 % (no borders, except a faint ring on the active row in light themes).
- **Status:**
  - a coloured line icon plus a short word: Running, Waiting, **Approval**, **Input**, Failed, Woke, Done;
  - unread "Done" is green until opened;
  - loop headers roll their threads up into one 6 px dot.
- **Time:** relative time ("4m", "2h") right-aligned in tabular figures.
- **Hover actions:**
  - on hover the timestamp fades out and **Snooze** and **Settle** (check) fade into its slot. They never cover the title.
  - Settled rows show **Un-settle**. Snoozed rows show their wake time and "Wake now".
- **Settle:**
  - `thread.settle` (⌘⇧S, or `e` on a focused row), with an undo notice and ⌘Z.
  - Settled rows sit in muted text until hovered.
  - By default an agent only *suggests* settling: the row shows "Suggest: settle" and you confirm.
  - Finished batches whose verdict you've opened can settle themselves after a day (a setting).
- **Snooze** (`thread.snooze`, presets: 1 h, tonight, tomorrow, when the batch finishes) hides a thread until its time or event, then it comes back marked *Woke*.
- **Drag** rows between Pinned, Active and Settled. A dashed placeholder appears and tints when targeted.
- **Archive** is separate from settle and lives in Settings, with Unarchive and Delete.
- **Collapse:**
  - ⌘B collapses the whole sidebar off-canvas (width animates 160 ms ease-out).
  - The sidebar is resizable by a 2 px rail shown on hover. Default width 256 px.
- **Footer:** compute targets as small live meters (GPU %, health dot), then Settings. Nothing else.
- **Keys:**
  - ⌘⇧[ / ⌘⇧] previous / next thread.
  - ⌘1–9 jumps to a thread, with number badges that appear on rows while ⌘ is held.
- **Fine details:**
  - a faint grain texture on the sidebar (opacity 0.035);
  - tabular figures everywhere;
  - `content-visibility: auto` on rows, so long lists stay fast.

## D5. Onboarding: one thing at a time

Full-window, centred, one question per screen. Each step **fades out (120 ms) and the next fades in with a 6 px rise (180 ms)**. A thin progress line at the top fills as you go. Back is always available (⌘[ or a text link). Steps:

1. **Welcome:** the name, one sentence, and a Continue button. Nothing else.
2. **Theme:** a live grid of theme previews (a mini shell drawn in each theme). Hovering or arrowing changes the whole window instantly, and Kanagawa Dragon is pre-selected. A search box filters by name.
3. **Results folder:** the default `~/research-results` is detected and shown with its count ("38 runs found"), or you pick another.
4. **Compute:**
   - **Detection:** this machine is found (cthulhu · RTX Spark · 128 GB), and Tailscale/SSH hosts are listed as cards.
   - **Access:** for each, you choose *No access*, *Approve each launch* or *Allowed*. Defaults: this machine is *Approve each launch*, others *No access*.
   - **Checking a host:** a test connection runs with live check marks (ssh ✓, GPU ✓, python env ✓).
5. **Phone:** a QR code to pair the phone and the ntfy topic, with a test-notification button. Skippable.
6. **Agents:** "Install the Turing skill for Claude Code and Codex" with one button (runs `turing skill setup`), showing what it will write before writing.
7. **First loop:** start one from a brief, open an existing project, or "just look around".
8. **Done:** the shell fades in behind the card, and the card shrinks away into the sidebar.

Every step is also a CLI command (`turing setup theme|results|compute|phone|agents`). That way an agent can set up a new machine, and the onboarding UI is just a front for those actions (D2).

## D6. No status bar of key hints

- The bottom bar is removed. Its jobs move:
  - **Keys** are taught by the palette (every row shows its key) and by key-sequence hints after a leader key.
  - **Compute meters** move to the bottom of the sidebar.
  - **Background state** (connection lost, replaying) shows as a small pill in the tab bar, only when something is wrong.
- The Feel settings become a Settings page in the palette (`> Settings: Motion`), not a floating panel.

## D7. Terminal pane on libghostty (research notes, 6 Dec 2026; check again at the spike)

- **What we can use:**
  - **libghostty-vt** (1.0 on 6 Nov 2026, stable C ABI, MIT, latest `vt-1.0.2`) covers the parser, screen and scrollback, a per-frame render state with dirty tracking, key and mouse encoders, selection, search, kitty graphics, and snapshot/restore.
  - It **doesn't draw and doesn't own a pty.**
  - The full embedding API (`ghostty.h`) is internal to Ghostty's macOS app. Not for us.
- **Architecture** (the same split Rex uses: the server owns the shells, the clients render):
  - **Daemon:**
    - owns each pty;
    - feeds the bytes into its own libghostty-vt terminal, which holds the truth and answers terminal queries;
    - keeps a byte ring buffer;
    - on attach, sends a snapshot (or a bounded replay) plus a sequence number, then live bytes;
    - only the daemon replies to the pty.
  - **Native client:**
    - one libghostty-vt terminal per pane, fed the same bytes;
    - our own wgpu cell renderer reading the render state (dirty rows only), with a glyph atlas and font shaping;
    - libghostty's encoders turn keys and mouse input into bytes sent to the daemon.
  - **Web client:**
    - short term, `ghostty-web` (Coder, MIT, ~400 KB WASM, xterm.js-compatible) in a DOM layer over the pane;
    - long term, libghostty-vt compiled to WASM plus the same Rust cell renderer on WebGPU.
- **Rust bindings:**
  - `libghostty-vt` / `libghostty-vt-sys` (uzaaft/libghostty-rs, active). The last crates.io release, 0.2.2, may lag the 1.0 ABI.
  - Fallback: our own bindgen over the clean C headers.
  - Treat a terminal as single-threaded.
- **Risks:**
  - The build pins Zig 0.17, and there are no Linux aarch64 prebuilts, so we build from the release tarball.
  - The snapshot format is outside the ABI promise, so we pin one libghostty version across daemon and clients.
  - Our own renderer is real work: shaping, emoji, ligatures, images, selection.
  - Phone soft-keyboard input.
- **Terminal panes are actions too:**
  - `term.open CMD --cwd`, `term.send`, `term.capture`, `term.wait` (like Rex's `run`/`send`/`capture`/`wait`).
  - An agent can open a shell next to a chart and read it back.
  - `term.send` to a pane the agent didn't open needs the view permission class plus Owen's per-pane OK, because typing into a human's shell is risky.
- **Rex stays the main multiplexer.** The Turing terminal pane is for "a shell beside the research views" (tail a job, poke a checkpoint). `turing` can also *attach a Rex block* in a pane later, if Rex exposes its stream (unknown).
- **Phase 0 spike:** build `vt-1.0.2` with Zig 0.17 on aarch64, render one pane in wgpu, and measure keystroke-to-glyph latency (budget: ≤ 1 frame on a local daemon).

## D8. Owen's second round (7 Dec 2026)

- **Glass panes, optional.**
  - **Pane material:** **Glass** (default) or **Classic**.
  - **Glass:**
    - Panes, the sidebar and the palette are translucent, tinted with the theme, and blur what's behind them.
    - Behind them is a soft wallpaper made from the theme's ANSI blue, magenta and cyan.
    - Each pane gets a 1 px inner top light.
  - **Classic:** solid fills.
  - In the native client, glass is a wgpu blur pass. On macOS it may use the system material, like Rex's Liquid Glass. The phone and web clients use CSS `backdrop-filter`.
- **Appearance:**
  - **System / Light / Dark**, with a separate **light theme** and **dark theme** slot (defaults: Kanagawa Lotus and Kanagawa Dragon), like Rex.
  - Changing the appearance or theme crossfades colours over 180 ms.
  - Theme pickers preview on hover or highlight, and Esc reverts.
- **App icon.** The bracket-T icon is replaced. Three directions, all built on the macOS 1024-grid squircle with a top light and a hairline edge:
  1. **Tape:** a Turing-machine tape with a lit current cell under the read head.
  2. **Converge:** a loop spiralling into a result.
  3. **Interval:** three batch intervals, the last clearing the dashed MDE line.
  - Owen picks one. A designer-quality redraw then follows (Icon Composer layers for macOS 26, plus ico/png/svg).
- **⌃⌘C opens Claude Code** (`agent.claude.open`):
  - It splits the focused pane with a libghostty terminal running `claude` in the loop's project folder, with `TURING_LOOP` and `TURING_CLIENT` set. The Turing skill then knows the context: "you're in mem-carry, b03 is running, two items need you".
  - Its arguments: `--loop`, `--cwd`, `--prompt` (prefill), `--float`.
  - Agents can call it too, for example to open a second agent next to a failing run.
  - The Claude session runs under Owen's normal permission settings. Turing never passes permission flags.

## D9. Owen's third round (7 Dec 2026)

Mockup v3: `mockups/shell.html`, published as Version 3 at https://claude.ai/artifact/HygwdxgQrRji4CZuBM8Ng2.

**Less is more.** Panes show only what's vital: graphs, runs, health and state. Detail lives one step away, in Quick Look (⌘Y), the palette or the API (`data.*`), never on the default surface.

- **Two top-level views**, picked with a segmented control in the title bar (⌘1 / ⌘2):
  - **Panes:** the default. A pane manager.
  - **Agents:** a kanban board. Its badge counts the items that need you.
- **Pane manager, by machine** (like Rex hosts):
  - The window is split into **sections**. Each section belongs to one machine (cthulhu, rosie, nyarlathotep, …) and holds its own pane tree.
  - The section header has a machine chip with a live status dot and one headline number (for example GPU 75 %). Clicking the chip switches the machine, and the panes crossfade to the new data.
  - A "+" at the right edge adds a section.
  - Actions: `section.new`, `section.set_machine`, `section.close`.
- **Agent board** (replaces the D4 sidebar):
  - **Columns:**
    - Working;
    - Needs you;
    - Review;
    - Settled (compact cards).
  - **Each card holds only:**
    - a status icon;
    - the loop;
    - the age;
    - the question in one line;
    - one sparkline;
    - the machine and a one-line state;
    - for a gate, the question plus inline Approve/Deny (human token only, as in D2).
  - **Dragging:** cards drag between columns with a lifted card and a dashed placeholder. Dropping a card in Settled is `loop.settle` with an undo notice.
  - **Card expand:** clicking a card grows it (FLIP, 480 ms, spring) to fill the window while the board fades. The session's workspace panes then stagger in (55 ms apart, a fade with a slight lift and blur). Esc or the back chevron shrinks it back to the card.
  - **Session tabs:**
    - Overview: state, chart and runs;
    - Batch: batch dot-plot and chart;
    - Runs: runs, chart and a terminal on the run's machine.
- **Health pane and btop:**
  - **Health** shows 4 big numbers with sparklines (GPU, memory, temperature and power, or queue and disk on Slurm) and one health line.
  - Its "btop" button morphs the pane into a real `btop` running in a libghostty terminal on that machine (D7). That's real btop, not a copy.
  - If btop is missing, Turing offers to install it (asking first, as usual).
  - Action: `pane.open.btop --machine`.
- **Settings look like Rex's** (a window with a sidebar of coloured icon tiles):
  - General: App Icon, with Dynamic (light/dark/tinted) and Alternates.
  - Machines, Interface, Themes, Terminal, Shortcuts, Agents and Notifications.
  - **Themes:** Light Mode and Dark Mode rows of named cards. Each card shows "Aa", a `~/` chip, a cursor bar and 8 palette dots. There's a count per row, an "extended palette" toggle and Import.
- **App icon:** the default is the **Converge** spiral, as a Dynamic icon (light, dark and tinted variants). Alternates: aurora, ember and paper. Tape and Interval are dropped unless Owen asks for them.
- **Onboarding motion** (this replaces the motion notes in D5; the steps stay the same):
  - **Items:** each item enters 55 ms after the last (opacity 0→1, 14 px rise, 8 px blur → 0). Items leave upward with a shorter fade.
  - **Card:** its height morphs between steps.
  - **Progress:** the progress dots morph into a pill.
  - **Background:** blurred blobs drift slowly behind it.
  - **Checks:** machine checks spin, then draw a tick.
  - **Finish:** onboarding blurs out while the app scales in.
  - Motion Off makes all of this instant.
- **Terminal cursor animation** (like Rex and Zed):
  - Setting: Terminal → Cursor animation: **Off / Smooth / Smooth + trail**.
  - Action: `client.terminal_cursor`.
  - **How it moves:** the cursor is drawn as an overlay quad. A lead point eases to the target (τ 26 ms) and a tail eases more slowly (τ 95 ms with trail). The quad covers both points, so a long jump stretches and snaps back, like Neovide.
  - **Re-measuring:** the target is re-measured every frame, so reflow and resize never leave it behind.
  - **Unfocused:** an unfocused pane shows a hollow cursor.
  - **Native client:** this is a wgpu quad in the renderer, not part of libghostty-vt.
- **Command palette (⌘K, ⇧⌘P)** stays the one place for actions. The status bar remains gone (D6).
  - **`pane.new` (⌘N; ⇧⌘N splits down):** a two-step prompt.
    1. Pick the pane type: Health, btop, Terminal, Claude Code, Runs, Chart, Batch or State.
    2. For types tied to a machine, pick "on which machine?". In the Panes view, it splits inside that machine's section.
  - **Shortcuts:** every pane type also has a direct `pane.open.<kind>` action, so agents and keyboard users skip the prompt.
  - **Prefixes:** `>` actions, `~` agent sessions, `@` machines.


## D10. Owen's fourth round (7 Dec 2026)

Mockup v4 is published as Version 4 at the same link. `mockups/shell.html` is now the only source; the old scratchpad template is retired.

**The biggest goal: the remote machine should feel local.** Owen should forget that the GPU is on another machine. Every design choice gets checked against that. In practice:

- **Work happens on the remote.** `turingd` runs on each machine and owns the ptys, the terminals' vt state (libghostty-vt), the runs and the loop state. The client only draws. Closing the laptop or losing Wi-Fi never kills anything. On reconnect, the client gets a snapshot and carries on. The "Reconnecting…" ghost covers the gap.
- **Typing never waits on the network.**
  - Terminals echo keystrokes locally, like mosh's predictive echo, and confirm them when the remote catches up.
  - UI actions are optimistic: a card moves at once, and it rolls back with a notice if the daemon refuses.
- **Data is already there.**
  - The client keeps a local cache of metrics, run curves and logs, and streams only deltas.
  - Charts open from the cache at once, then fill in.
- **Ports and files just work.**
  - Ports a run opens (TensorBoard, Jupyter, a dev server) are forwarded automatically and show as links.
  - Files on the remote open in your local editor through a mounted view (sshfs-like; the exact method is chosen at the spike).
- **Same environment everywhere.**
  - The same shell, dotfiles, themes, keys and `turing` CLI on every machine.
  - Agent CLIs run on the machine that holds the code, so tool calls are local to the code. You still drive them from your own window.
- **Latency budget:** keystroke to glyph under 16 ms (local echo); action to visible change under 50 ms; reconnect to a usable view under 1 s.
  - Round-trip time shows only in a machine's tooltip in the machine bar (`9 ms`). It's never in your face.

**Look** (the colours were reversed in D11: background darker, panes lighter):
- **Background:** no gradient or blob wallpaper.
- **Unfocused panes:** the whole pane dims (default 50 %, "Strong"; "Light" is 70 %), so it's obvious which pane you're on.
- **Focus edge:** drawn in the theme's cursor colour.
- **Default pane material:** Classic. Glass stays an option.

**Machine bar:**
- **What it is:** it switches between machines: All, then each machine (icon, name, status dot and one live number).
- **Where it sits:** at the **left (default), top, bottom or right**, or hidden. Set it in Settings → Interface, from the palette (`client.machine_bar`) or in init.lua (`machine_bar`).
- **Switching:** picking a machine collapses the other sections with a slide and shows that machine's section. If it has none yet, one is created with Health and btop. A sliding highlight moves to the picked item.
- **Shortcuts:** ⌃1 to ⌃9 pick an item; `machine.focus` does the same from the palette or an agent.

**Health pane:**
- **Main ring:** shows the main metric (GPU, GPUs busy or CPU). It's in the accent colour, because high use is good.
- **Three rows:** each has a label, a one-line detail ("47 % of 128 GB unified", "15 W under the 100 W cap"), a trend sparkline, the value and a thin meter against its limit. Only memory, temperature, power and disk turn amber or red.
- **"Running now":** lists the top processes or jobs with their share.
- **Footer:** health, run count and uptime.
- **Narrow panes:** the ring folds into a row.

**btop:** in the app, the btop pane is real `btop` in a libghostty terminal on that machine. The mockup imitates its layout: cpu graph with a side meter panel, mem and net side by side, then the proc table with a selected row and btop's box colours.

**Board motion:**
- **Approve or Deny:**
  1. The button turns into "Approved ✓".
  2. The card lifts and glides to the top of Working (FLIP: lift, a slight tilt, a shadow, then settle, about 620 ms with the spring easing).
  3. Its height morphs as the gate row goes away.
  4. Other cards slide out of the way rather than redrawing.
- **Settle (drag):** dropping a card also redraws without the entry animation, so the board no longer stutters.
- **Delete:**
  - **How:** hover a card and press × (it replaces the time), or use `loop.delete` from the palette.
  - **Animation:** the card bounces up about 24 px, then falls off the bottom of the screen with gravity easing, a random tilt and drift. It fades at the very end. Cards below slide up to close the gap.
  - **Undo:** Undo puts the card back, dropping in from above.
  - **API:** `loop.delete` is a soft delete with 5 s undo in the UI. For a running loop it also stops the agent (asking first, as usual).

**Agent CLIs:**
- **Which:** Claude Code (`claude`), Codex (`codex`), pi (`pi`), opencode (`opencode`) and Antigravity (`agy`).
  - Antigravity's command is `agy` (Owen, 7 Dec 2026).
- **Default agent:**
  - ⌃⌘C runs `agent.open` and opens the default agent. Pick the default in Settings → Agents or with `client.default_agent`.
  - "Open Agent…" (`agent.open.pick`) opens any of them.
  - The pane type "Agent" uses the default.
- **Integration:**
  - **How:** each CLI gets the Turing skill or instructions plus the MCP tools or the `turing` CLI, whichever it supports. How each CLI loads skills or MCP servers is unknown for pi and Antigravity, and is checked at the spike.
  - **Where it shows:** cards show which CLI runs each session (a small label next to the loop name).
  - **Onboarding:** installs for every CLI it finds.

**Config in Lua (`~/.config/turing/init.lua`):**
- **One file for humans and agents.**
  - The Settings window, `turing config set` (the `config.set` action) and agents all edit the same file.
  - Turing reloads on save. A bad edit is refused with its line number, and the last good config stays live.
  - Edits made by the app keep the file's comments and order.
- **The API:**
  - `turing.setup{…}`: appearance, themes, material, motion, inactive panes, machine bar, terminal and default agent;
  - `turing.machine(name, {host, gpu, scheduler, launch})`;
  - `turing.keymap{…}`: any palette action, with arguments;
  - `turing.layout(name, …)`: a section's starting panes;
  - `turing.on(event, fn)`: hooks on op-log events, for example `gate.opened`.
- **Runtime:** sandboxed embedded Lua 5.4 through `mlua`, with `full_moon` for comment-keeping edits (H1). The file can't run shell commands unless a hook calls a Turing action, and those keep their normal permission checks.
- **In the UI:** Settings has an "init.lua" page showing the live file, generated from the current settings, plus `client.config.open`.

**Fixed:** the Batch pane's axis labels overlapped in the arm-name column (Owen's comment on the artifact).

## D11. Owen's fifth round (7 Dec 2026)

- **Look (replaces the D10 look notes):** the background and the machine bar are darker. Panes are lighter than the background, so they stand out. The machine bar has no box of its own: it sits on the background, and only the selected machine gets a soft fill.
- **No logo in the top left.** The top bar starts with the Panes / Agents switch.
- **The plus on the machine bar works.** Menus now measure themselves and open beside a side bar, or below (or above) a top or bottom bar, and they always stay on screen.
- **Add machine:** "Add machine…" (on the bar's plus, in Settings → Machines, or `machine.add`) is two steps: pick a host that Turing found on the tailnet or in `~/.ssh/config`, then pick an icon. The likely icon is listed first.
- **Machine icons:** 8 to choose from (server, cloud, laptop, desktop, chip, box, rocket, bolt). Change one in Settings → Machines, from the machine's name menu ("Change icon…"), or with `machine.icon`. In Lua: `turing.machine("cthulhu", { icon = "server" })`.
- **Machine bar filters the Agents board.** Picking a machine shows only the agents that run on it. "All" shows every agent. An empty column says "Nothing on <machine>".
