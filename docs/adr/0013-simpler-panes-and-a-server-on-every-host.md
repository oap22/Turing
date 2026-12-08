# ADR 0013 — Simpler panes, and a server on every host

- Status: Accepted (Owen, 8 Dec 2026, in the panes talk with the Mac session)
- Date: 2026-12-08
- Amends ADR 0012: decision 4 (where things run) and decision 6 (panes follow
  `prototypes/PANES.md`). Everything else in ADR 0012 stands.

## Why

Owen found the client too busy: too many panes at once, and too much inside each
pane. The prototype opened six panes over three machines at start, and PANES.md
rule 1 made every pane add detail as it grew. Two of the six panes showed machines
that have no data source.

## Decisions

1. **Panes open only by choice.** The first launch shows an empty space with one
   "Open a pane" button (and its key). After that, each launch restores the panes
   that were open when the app was last closed. No default layout opens panes for
   the user.
2. **Essentials, details on demand.** Each pane shows only its few key things at
   every size. Details appear when asked for: hover a row or a metric, or click to
   expand it. A bigger pane gives the same content more room, not more content.
   This replaces PANES.md §1 rule 1 ("never waste the pane") and the S/M/L layouts
   that add detail; the other PANES.md rules (where panes may open, run panes
   following the nearest Runs pane, empty states) stay.
3. **The Chart shows every variant of a batch.** Eval score against step, one mean
   line per variant with a light band for its seeds. The picked run's variant is
   highlighted. Hover shows each variant's values at that step. There is no fixed
   "control" arm; real batches don't have one.
4. **A server on every host, and the GUI where you want it.**
   - The **experiment machine** runs a server: `turingd` on Cthulhu today.
   - The **GUI host** (the MacBook) runs its own small server too. It starts at
     login and keeps running when the app is closed. It stays connected to the
     experiment servers, and when work finishes it opens the app again, with the
     last layout, at what finished.
   - The GUI does not run on the experiment machine unless the user chooses to.
   - This reverses ADR 0012 decision 4's "the Mac is a pure client with no
     `turingd` of its own". The GUI host's server is not a second `turingd`: it
     runs no experiments and serves nothing over the tailnet.

## Proposed, not yet confirmed by Owen

- **Runs essentials:** status dot, name, eval score, and a progress bar only while
  running; grouped by batch. Hover shows step, ETA and fps.
- **"Done" means** a batch finishes (all its runs end), or a run fails. A single
  run finishing inside a batch does not reopen the app.

## Open

- What the GUI host's server is built as (a small new binary, or a mode of
  `turingd`), and how it is installed (a macOS login item via launchd).
- Machines with no server (Rosie, until it has one): the pane picker dims them and
  says "No Turing server on rosie".

## Consequences

- `turing-ui` loses its default layout and gains layout save/restore.
- Each pane's S/M/L code shrinks to one essentials layout plus its hover detail.
- `docs/design/CLIENT-API.md` and `BUILD-PLAN.md` open question 3 are updated to
  point here.
