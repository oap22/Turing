# Panes: what each one is, where it can live, and how it fills any size

**Status: accepted 8 Dec 2026; amended by ADR 0013 the same day** (panes open only by choice; essentials with details on demand replace rule 1 and the detail-adding S/M/L layouts). Owen chose "follow Runs" for linking. Quick look and the size details use the proposals below until he says otherwise. The mockup defines the panes at one size. Owen saw
Batch zoomed to full screen: a thin strip of dots in the middle of a huge empty pane. This
file adds what the mockup leaves out: how every pane uses the space it gets, and where each
pane is allowed. It extends `MOCKUP-CHECKLIST.md` (PAN, HLT, RUN, CHT, BTP, TRM, STA, BAT) and
never removes anything from the mockup.

## 1. Rules for every pane
1. **Never waste the pane.** A pane either scales its content or shows more detail as it
   grows. No pane may leave more than about a third of its body empty at any size.
2. **Three size classes.** They are set from the pane body's size, with a 24 px dead band
   so a class doesn't flicker while you drag a divider:
   - **S:** width < 360 or height < 220.
   - **M:** the mockup's size. Anything that isn't S or L.
   - **L:** width ≥ 900 and height ≥ 520 (zoomed, quick look, a big split).
3. **Changing class** crossfades the body (`fast` 160). Values never jump. Sizes animate
   with the split or zoom that caused them.
4. **Tiny** (under 200 x 120): show only the icon, the title and one key number. Never clip text mid-glyph.
5. **Empty, loading and error states** use the same centred mute style (PAN-21) with one
   action, for example "No runs on rosie", "Pick a run ▾" or "Reconnecting…".

## 2. Two kinds of scope
- **Machine panes:** Health, btop, Terminal, Agent, Runs. They show the machine of their
  section (or of the session).
- **Run panes:** Chart, Batch, State. They show one run or batch, and get it like this:
  - **Session view:** always the session's run.
  - **Panes view:** linked to the nearest Runs pane in the same section. Clicking a row
    there drives them, which is the mockup's behaviour today. With no Runs pane in the
    section, they show the empty state "Pick a run ▾", a menu of that machine's runs, and
    are then pinned. The title shows the link: `carry2x-s1` (linked) or `carry2x-s1 · pinned`.
  - **Quick look:** the focused run pane's run, else the selected run.

## 3. Where each pane can be used

| Pane | Panes view | Session tabs | Quick look | Phone | Created by |
|---|---|---|---|---|---|
| Health | yes | yes | no | yes | picker, start layout, btop ⇄ |
| btop | yes | yes | no | yes (S) | picker, Health tool, `btop` in a terminal |
| Terminal | yes | yes | no | yes | picker, Mod+Shift+D, split-down tool |
| Agent | yes | yes | no | yes | picker, Ctrl+Mod+C, `claude` etc. in a terminal |
| Runs | yes | yes | no | yes | picker, Health's split-right tool |
| Chart | yes | yes | **yes (default)** | yes | picker, Mod+D, split-right tool |
| Batch | yes | yes | yes | yes | picker |
| State | yes | yes | yes | yes (as a top strip) | picker |

Ctrl+Y shows the focused run pane if there is one, else Chart.

### Panes may only open where they are supported (Owen's rule)
Most panes can open in every tab. A pane must never open in a tab that can't support it.
Each place has an allowed set:
- **Session tabs (Overview, Batch, Runs):** all 8 kinds. A session always has a run and a machine.
- **A Panes-view section:** all machine panes. Run panes (Chart, Batch, State) only if that
  section's machine has runs. In the mock data, nyarlathotep has none.
- **Quick look:** run panes only. It is a single floating pane.

How it is enforced, everywhere a pane can be made:
- **Picker (Ctrl+N):** lists all 8. Kinds not allowed here are dimmed, can't be picked, and
  say why: "nyarlathotep has no runs".
- **Split keys and tools:** if the default kind isn't allowed (Mod+D's Chart in nyarlathotep),
  use Terminal instead and show a notice.
- **Changing a section's machine** (chevron menu): run panes that the new machine can't
  support become the empty state "No runs on nyarlathotep". They are never silently closed,
  and they come back if the machine is switched back.
- **Undo close and terminal commands** (`btop`, `claude`): use the same check.
- **Drag/move between places, if it is added later:** use the same check.

## 4. Each pane at S / M / L

### Health
- **S:** the ring plus one line for each of the other three metrics (name and value). No sparklines or top jobs.
- **M:** the mockup.
- **L:**
  - A bigger ring.
  - Each metric gets a wide sparkline with its last-30-minute min/max labelled.
  - Top jobs shows up to 8 rows, with a memory column.
  - The footer adds disk and uptime.

### Runs
- **S:** dot, name, value.
- **M:** the mockup (dot, name, progress, value).
- **L:**
  - Columns: status, name, arm, seed, step / total, progress, value, Δ vs the matching
    control seed, ETA.
  - Grouped by arm, with a header row showing each arm's mean.
  - Click a header to sort. The selected row stays in view.

### Chart
- **S:** lines and bands only. One value label at the end of each line. No axes or readout.
- **M:** the v2 chart (bands, glow lines, end labels, crosshair, step and Δ).
- **L:**
  - Everything in M.
  - A legend row: arms, plus a "seeds" toggle that draws each seed as a thin line.
  - Below the plot, a small readout table: at the cursor step (or the end), each arm's mean,
    min and max across seeds, and Δ.
  - More axis ticks.

### Batch (the one that looked bad)
- **M:**
  - The rows share the body height. Each track is 30 px at the mockup's size and grows to
    56 px. Seed dots grow from 7 to 12 px.
  - The axis labels sit at the top. A faint grid line runs down through every row at each
    tick, so the space reads as one plot.
  - The axis range comes from the data (rounded to 0.02 steps, always including 0 and the
    MDE), not a fixed -0.04..+0.08.
  - Each verdict chip has its numbers under it in mono: `+0.031  [+0.018, +0.044]`.
  - The caption stays at the bottom.
- **L:**
  - Everything in M.
  - Hovering a dot shows "seed 3 · +0.027".
  - Under the tracks, a seed table: seed, control score, then each arm's score and Δ.
    The best and worst Δ are tinted.
  - A running arm shows its progress bar and ETA next to the verdict.
- **S:** one line per arm: name, mean Δ, verdict chip. No track.

### State
- **S:** the headline at 15 px. If the run needs Owen, a "Needs you" chip; clicking it opens the ask as a small popover.
- **M:** the mockup (headline, sub-line, ask box on the right).
- **L:**
  - Everything in M.
  - A short timeline of the run's last loop events (batch started, gate reached, Owen
    answered), each with a time.
  - The ask box gets its full explanation.

### btop
A terminal program, so the grid of cells is its layout:
- **S:** cpu box only.
- **M:** the mockup.
- **L:** all boxes, with more proc rows and a wider cpu history.
The font never scales.

### Terminal and Agent
They reflow by cells. The font size comes from Settings, not from the pane size.
- **S:** the prompt line still fits, wrapping if needed.
- **L:** nothing extra; just more lines.

## 5. Decisions and open questions
1. **Panes view linking:** decided, they follow the nearest Runs pane (Owen, 8 Dec).
2. **Quick look:** should it show the focused run pane (proposed), or always the Chart?
3. Are the size classes and the extra detail at L right, especially Batch and Runs? Anything
   you want added or kept out?
