# SPEC v2: the full Panes view, in all three stacks

v1 (`SPEC.md`) tested speed on a small slice. Owen tried it and said it is not enough of the app
to tell which stack is better. v2 rebuilds the mockup's **whole Panes view, with its animations**,
in GPUI, custom wgpu and egui, so he can compare feel, not just numbers.

**Source of truth:** `docs/design/mockups/shell.html` (open it in a browser; the code is in one
`<script>`). Target picture: `prototypes/reference/01-panes.png`. Where this spec and the mockup
disagree, the mockup wins, except where this spec says "change".

Everything in `SPEC.md` still holds (tokens, fonts, folder rules, `--bench` JSON shape, git rules)
unless changed here.

## 1. Layout (match 01-panes.png at 1440x900)
- **Top bar:** `Panes` / `Agents N` segmented tabs at left; search pill `⌘K`/`Ctrl K` and a gear button at right.
- **Machine bar** (left, 60 px items): `All`, then `cthulhu`, `rosie`, `nyarlathotep`, each with icon,
  name, health dot and one metric (`77%`, `28/32`, `20%`). The selected item has a soft fill (`fg` at
  6 %) that **slides** to the new item (`focus` 120 ms). `+` at the bottom.
- **Three machine sections** side by side, 10 px gaps. Each has a header (icon, name, dot, chevron,
  one mono metric) and an area holding a **split tree** of panes. A dashed empty column with `+` at the far right.
- Initial trees:
  - cthulhu: column [Health (grow 1), Runs (grow 1.1)]
  - rosie: column [Health, btop]
  - nyarlathotep: [Terminal]
- Data: use the mockup's `MACH`, `RUNS`, `ARMS`, `SEEDS` tables (copy the numbers). Health
  values drift slowly as in the mockup (sparklines keep 30 points of history).

## 2. Pane kinds
Every pane: title bar (14 px icon + title), tools appear on hover at the right (split right,
split down, zoom, close; Health also has "open btop", btop has "back to Health").
Focused pane: 1.5 px `focus` edge and bright title. Unfocused panes: fill mixes 70 % pane / 30 % bg.
- **Health:** already built in v1. Per machine (GPU ring or the machine's first metric, 3 rows with
  sparkline + meter, top jobs, footer).
- **Runs:** rows from `machineRuns()` (cthulhu: 3 arms x 5 seeds; rosie: `RUNS.rosie`; others empty
  → "No runs on X"). Each row: status dot, mono name, progress bar, mono value. Selected row has a
  soft fill. **Clicking a row selects that arm and seed and the Chart follows.**
- **Chart:** the v2 chart style. Reference implementation: `prototypes/ui-gpui/src/chart.rs` and
  `render_chart` in `prototypes/ui-gpui/src/shell.rs` (commit d0d9478):
  - 10,000,000 points: 2 arms x 5 seeds x 1M steps, stored as f64 prefix sums.
  - Per pixel column, take each seed's mean over the column. Draw a band (min to max across
    seeds) at 16 % alpha and the mean line at 2 px, with a 7 px glow under it at 10 %.
  - Colours: control `#7fb4ca`, the other arm `#e6c384`. Change from the mockup: brighter, so
    the lines pop. Keep the pane background flat.
  - Four grid lines, mono axis labels, and arm names at the right end of each line (nudged
    apart if they overlap).
  - Hover crosshair: a 40 % fg vertical line, plus a dot on each line with a pane-coloured ring.
  - Top-left readout: step and `Δ ±0.000`.
  - Drag to pan, wheel to zoom, double-click to reset.
  - The compared arm is whichever arm Runs selected (control vs carry2x or carry4x). Generate
    carry4x too (effect .012) if you have the memory. Otherwise map carry4x to carry2x and say so.
- **btop:** static monospace text art like the mockup's `drawBtop` (cpu box with a braille or
  block graph that scrolls slowly, mem/net boxes, proc table with one highlighted row), sized to the pane.
- **Terminal:** fake shell like `termBoot`/`termKey`: the boot lines from the mockup, a prompt,
  typed keys echo when the pane is focused, Enter prints a canned reply, block cursor (hollow
  when unfocused). No real pty here (that's `prototypes/term`).

## 3. Operations and animations (the point of v2)
Timings are the mockup's `BASE` in ms. Easing is the mockup's "natural" spring (z = 0.88, w = 10,
see `spring()` in shell.html) unless noted. Implement the spring as a function, not CSS.
Every animation must be **interruptible**: starting a new one mid-flight continues from the current value.

| Action | Keys (Ctrl on Win/Linux, ⌘ on Mac) | Animation |
|---|---|---|
| Split right / down | Ctrl+D / Ctrl+Shift+D, or pane tool | New pane grows from flex 0 to 1 and fades in, `split` 160 |
| Close pane | Ctrl+W, or pane tool | Fades out and scales to 0.97 (`close` 130), then the sibling grows into the space (`split` 160). The last pane in an area can't close: show a notice |
| Undo close | Ctrl+Shift+T (within 60 s) | Re-splits it back, same as split |
| Zoom / unzoom | Ctrl+Shift+Enter, pane tool; Esc unzooms | Pane animates from its rect to the whole area (`zoom` 180); the others fade to 0 (linear) |
| Focus move | Ctrl+arrows (nearest pane in that direction, like `focusDir`); click | Focus edge and dimming crossfade, `focus` 120 |
| Health ⇄ btop | pane tool | Body fades out (`fast` 160), kind swaps, fades back in |
| Machine bar | Ctrl+1..4 or click | Selected fill slides (`focus` 120). Picking a machine hides the other sections: they shrink to flex 0 and fade (`split` 160); `All` brings them back |
| Section machine | header chevron menu | Area fades to 25 % (`fast` 160), swaps machine data, fades back |
| Panes ⇄ Agents | Ctrl+1 / Ctrl+2, or top tabs | Crossfade with a small slide, `view` 220 |
| Enter Panes view | on switching to Panes | Stagger in: each pane from opacity 0, 10 px down, blur 6 px if the stack can (else skip blur and say so), `in` 520 each, 55 ms apart |
| Resize | drag the 8 px dividers | Live, no animation; the divider shows a 2x28 px handle on hover |

Keep everything from v1: the Agents board and its approve/delete motions, the Ctrl+K palette (add
entries for the new actions), F12 perf overlay, notices.

## 4. Bench (extends v1's `--bench`)
Keep v1's JSON fields so `bench-all.ps1` still works. Add an `anim` block: run this script
twice and record per-frame time and dropped frames (frame interval > 1.5x refresh) **during
animations only**:
split right, split down, focus moves x4, zoom, unzoom, close x2, undo close, Health→btop,
btop→Health, machine bar cthulhu, then All, Panes→Agents→Panes (with the stagger).

Fields:
- `anim.frames`
- `anim.frame_ms_p50` and `anim.frame_ms_p99`
- `anim.dropped`
- `anim.input_to_first_motion_ms_p50`: from key event to the first frame where the
  animation has visibly moved.

Also add `loc` (lines of Rust in `src/`) and `loc_added_v2`.

## 5. Done means
- Native Linux build runs (`run.sh`).
- Web build is served on the same port as v1. Rebuild the files and the running tmux server
  picks them up.
- Windows-on-Arm `.exe` rebuilt with `prototypes/windows-env.sh` and copied to
  `$TURING_WIN_DIR/<same folder as v1>`.
- Screenshots in `results/v2/`:
  - `panes.png` (compare with 01-panes.png)
  - `zoomed.png`
  - `split-mid.png` (about halfway through a split)
  - `machine-focus.png`
  - `btop.png`
  - `chart-hover.png`
  Use offscreen capture if the stack has it, otherwise WSLg. If you can't capture, say so.
- A `bench-v2.json` from a WSL or offscreen run. It will be throttled, so say so. Owen's
  `bench-all.cmd` gives the real numbers.
- `RESULTS.md` gets a **v2** section:
  - what works;
  - what is missing or faked;
  - what was hard in this stack, with honest examples (this is the main input to the
    stack choice);
  - lines added;
  - build time.
- Commit only your own prototype folder, on `main`, with clear messages. **Never push.**
  Never touch other prototypes' folders, `TRY-ME.md`, or `bench-all.*`. The coordinator
  updates those.

## 6. v2.1: open a run (the session view). Owen: "the click and zoom in of the current run is not available"
In the mockup, clicking an agent card on the **Agents board** zooms that card up into a
full **session view** for that run. This was left out of v2. Add it. Source:
`openSession`, `closeSession`, `stagger`, `goW`, `renderWbar`, `WTABS`, `drawState`, `drawBatch`
and `quickLook` in shell.html, plus the CSS for `.wbar`, `.wtab`, `.state`, `.batch` and `.ql`.

- **Open:** click a card (a click without a drag; dragging still moves cards), or pick it from
  the palette (`~` items).
  - A copy of the card grows from the card's rect to the session area (`expand` 480,
    spring). Its contents fade out as it grows.
  - At 55 % of the way, the session view turns on and its panes **stagger in** (the same
    stagger as the Panes view).
  - Then the copy fades out (`fast` 160).
  - The card's slot on the board stays empty while the copy is in flight.
- **Close:** Esc or the `‹` back button. The reverse: the session rect shrinks back into the
  card's current rect on the board, then the card reappears.
- **Workspace tabs bar** (`.wbar`, 38 px): the back button, then tabs Overview / Batch / Runs, each
  with an icon. Ctrl+Shift+[ and Ctrl+Shift+] (or clicking a tab) switch tabs. The old area
  slides 20 px out and fades, the new one slides 20 px in (`tab` 140).
- **Layouts** (the `WTABS` specs, as split trees, so split/close/zoom/focus all work inside):
  - Overview: column [State (0.42), row [Chart (1.7), Runs (1)]]
  - Batch: row [Batch (1.25), Chart (1)]
  - Runs: row [Runs (1), column [Chart (1.7), Terminal (1)]]
- **New pane kinds:**
  - **State:** a large headline, "carry2x is ahead of control by +0.0xx" (number in `ok`
    colour), and a muted sub-line. If the run is waiting on Owen, a "Batch cap reached.
    Continue?" box with Continue / Stop here buttons. Clicking one clears the ask, updates
    the card on the board, and shows a notice.
  - **Batch:** per arm (carry2x, carry4x), a horizontal track from -0.04 to +0.08. On it:
    a zero line, a dashed MDE line at 0.02, a CI bar, one dot per seed, a mean tick, and a
    verdict chip ("Better", "Not sure yet", "No real gain", "Running"). Add the axis labels
    and the caption. Use `stats()` from the mockup.
  - The session's Runs and Chart panes show that run's data (cthulhu runs, like Panes view).
- **Quick look:** Ctrl+Y toggles a floating Chart over the middle of the window (inset 10 % /
  12 %), scaling from 0.96 and fading (`float` 130). It works from any view.
- **Bench:** add to the anim script: open session, Ctrl+Shift+] twice, Ctrl+Shift+[ once,
  quick look on and off, close session. Keep the same `anim` fields.
- **Screenshots** in `results/v2/`: `session-overview.png`, `session-batch.png`,
  `session-open-mid.png` (about halfway through the expand), `quicklook.png`.
- Add a **v2.1** paragraph to RESULTS.md.
