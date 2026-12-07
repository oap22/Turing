# ADR 0012 — Turing v2: a native research workspace (Rust, GPUI client, `turingd` on Cthulhu)

- Status: Accepted (Owen, 7–8 Dec 2026)
- Date: 2026-12-08
- Relates to: ADR 0011 (autonomous research agent), ADR 0010 (ntfy alerts).
  **Supersedes** ADR 0011's operator surface (the webui and the Python operator
  path). **Keeps** ADR 0011's loop decisions: §1 the frozen `(goal, verifier)`
  project, §3 per-type scores, §4 escalation, §5 caps. Its statistics are
  replaced by `docs/design/DESIGN.md` §3.3 (`paired_t3`, Appendix A4).
- Source of record: `docs/design/DESIGN.md` (v5). **That document, not this ADR,
  holds the rationale.** This ADR records the decisions and what they change in
  the repo. The order of work is in `docs/design/BUILD-PLAN.md`.

## Decisions

1. **Turing is a research workspace.** The research loop (`DESIGN.md` §3) is the
   spine. Runs, batches, gates and the journal are its data. Agents drive it
   through the same actions the UI uses (D2: every UI control is an API call).
2. **Rust, one Cargo workspace** at the repo root (`Cargo.toml`, `crates/`).
   - `turingd`: the daemon. It starts as the Run Viewer (checkpoint
     `ec94611` of `world-models-job-viewer`) and grows into the op-log server
     (Appendix A7).
   - `turing-ui`: the client.
   - `turing-term`: the terminal (libghostty-vt plus a pty daemon with predictive
     echo).
   - To come: `turing-core`, `turing-stats`, `turing-adapters`, `turing-cli`.
3. **The client is GPUI** (Zed's framework, pinned at rev `344bcda`), chosen over a
   hand-made wgpu UI and egui after three full prototypes were built and audited
   (`prototypes/COMPARISON.md`). The mockup needs blur and transforms, and GPUI
   lacks them. A small fork adds them (`prototypes/gpui-spike/`). It works on the
   wgpu renderer. The Metal (Mac) and D3D11 (Windows) ports are still to do.
4. **Where things run.** Cthulhu runs `turingd`, the training jobs and the agent
   CLIs. The MacBook runs the client and is a pure client at first: it has no
   `turingd` of its own (Owen, 8 Dec 2026).
5. **How the Mac connects, without exposing anything new:**
   - Read-only data (runs, metrics, health, clips): `turingd`'s HTTP/WebSocket
     API on the tailnet, port 7878. This is the same surface the Run Viewer
     already serves. A Host/Origin guard is in front of it, and it has no write
     routes.
   - Anything that writes or opens a shell (the terminal, agents, actions): only
     on 127.0.0.1 with the 0600 token, reached from the Mac through
     `ssh -L` over Tailscale.
6. **Panes follow `prototypes/PANES.md`.** Run panes follow the nearest Runs pane.
   The mockup (`docs/design/mockups/shell.html`) and `prototypes/MOCKUP-CHECKLIST.md`
   are the acceptance list for the client.

## Consequences

- The Python package (`src/turing`, `pyproject.toml`) stays where it is for now.
  BUILD-PLAN step 1 moves the dormant fleet stack and the Tauri desktop to
  `legacy/`. The research-loop pieces are ported to Rust one at a time (§15),
  then deleted.
- `cargo run --release` at the root builds and starts the client. The daemons are
  built on Cthulhu with `-p turingd` and `-p turing-term`.
- Rebasing the GPUI fork onto newer Zed is real work each time. Keep the patch
  set small, and bump the rev on purpose, never by accident.
- The Run Viewer's live copy keeps running from its own repo until `turingd` from
  this workspace replaces it on Cthulhu.
