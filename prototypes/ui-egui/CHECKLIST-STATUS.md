# ui-egui v3: checklist status

One line per ID in `prototypes/MOCKUP-CHECKLIST.md`, then one line per rule and size in
`prototypes/PANES.md`.

- **Done:** built and exercised by the selftest, a screenshot in `results/v3/`, or a manual run (said which).
- **Partial:** some of it works. The note says what is missing.
- **Faked:** it looks right but isn't driven by the real mechanism.
- **Can't:** egui/eframe can't do it. The note gives the reason.

"shot" means a file in `results/v3/`. "selftest" means `--offscreen --selftest` checks it.
"manual" means I drove it by hand in the native build or through a scene and checked the result, but no automatic check covers it.

## General
- GEN-01 Partial: Inter at 13 px with 1.4 line height. egui can't load the system UI font (-apple-system, Segoe UI) by name, so Inter is bundled.
- GEN-02 Done: JetBrains Mono for numbers and terminals. Its digits are already tabular. Shot: size-runs-l.
- GEN-03 Done: radii 8 (buttons and chips), 12 (panes and cards), 14 (palette, boxes, onboarding card). Shots.
- GEN-04 Partial: only the onboarding primary button scales to 0.97 while pressed. Other buttons don't.
- GEN-05 Done: the mockup's Lucide SVGs, rasterised with resvg at stroke 1.5. Sizes 12/14/16/18. Shots.
- GEN-06 Done: buttons, rows, cards, tabs, menus, the chip, the machine bar, + and × all act on pointerdown (`primary_pressed`). Manual.
- GEN-07 Done: settings save to `turing-mock-4.json` in the config dir (native) or localStorage `turing-mock-4` (web). Every change saves. Manual: restarted and the settings were kept.
- GEN-08 Done: no page scroll. A fixed bg layer sits behind the app.
- GEN-09 Done: n/a in egui. Layout is computed by hand, so children always shrink.
- GEN-10 Done: overlays draw in the mockup's z order (ring < expander < quick look < lifted card < ghost < notices < onboarding < menus/tooltips), using egui layer `Order`s plus draw order inside one layer.
- GEN-11 Done: unused in the mockup, so not drawn here either (no grain, no brand).

## Tokens
- TOK-01 Done: every UI colour comes from one Ghostty theme via `derive()`. Shots: panes-dark, panes-light.
- TOK-02 Done: the dark derivation formulas. theme.rs.
- TOK-03 Done: the light derivation formulas. Shot: panes-light.
- TOK-04 Done: `ensure()` mixes toward fg in 5 % steps until the WCAG ratio is met.
- TOK-05 Done: roles and contrast targets as listed.
- TOK-06 Done: wait-blue for the Agents badge, Needs-you, Approve, the ask box and the State chip. Shots: agents, size-state-s.
- TOK-07 Done: n/a as CSS vars. The same set exists as theme getters (BG(), PANE(), LINE(), FOCUS(), C2(), C3() …).
- TOK-08 Done: `--c3` is set (the decided fix). The Top jobs bars use it.
- TOK-09 Done: defaults Kanagawa Dragon / Kanagawa Lotus. Unknown names fall back to THEMES[1].
- TOK-10 Done: System / Light / Dark. System follows `raw.system_theme` live (native and web). Shot: panes-light.
- TOK-11 Partial: a theme change crossfades every colour over `theme` 200 by blending the old and new palettes. It is one global blend, not a per-element CSS transition. It looks the same.
- TOK-12 Can't (n/a): the mockup never uses the preview hook, so there is nothing to show. Not built.
- TOK-13 Done: 90 themes, 61 dark and 29 light. Shot: settings-themes.
- TOK-14 Partial: Classic works. Glass is a translucent pane fill with no backdrop blur. egui has no backdrop filter (Can't for the blur part).
- TOK-15 Done: status colours and 7 px status dots.

## Motion
- MOT-01 Done: the BASE ms table (anim.rs `dur()`).
- MOT-02 Done: Natural (spring) / Snappy (×0.7 cubic-bezier) / Off (instant).
- MOT-03 Done: Slow motion ×5, from the palette and Settings. Manual.
- MOT-04 Done: spring z=0.88, w=10, settle time where |1−f| < 0.002. Evaluated directly, not sampled into `linear()`.
- MOT-05 Done: n/a (no Web Animations). The board FLIP, delete and incoming animations use the same easing function.
- MOT-06 Done: with Motion Off, everything jumps (ring, cursor, card FLIP, staggers). Manual.
- MOT-07 Partial: the app's Off setting works. The OS "reduce motion" preference is not read. egui doesn't expose it on native; on the web it could be read but isn't wired.
- MOT-08 Done: tweens retarget from the current value (`Tween::set` starts from `get(now)`). Manual: interrupted a split and a ring glide.

## Onboarding
- ONB-01 Done: shown when `onboarded` is false. The app is faded, scaled to .985 and takes no input. The 6 px blur is faked with a dim (Can't blur, as with TOK-14). Shots: onb-0..4.
- ONB-02 Done: progress dots, with the current dot widening to 20 px. Shots.
- ONB-03 Done: Skip finishes at once. Manual.
- ONB-04 Done: centred, max 760, and the shell height morphs over 420. Manual.
- ONB-05 Partial: the enter stagger (opacity, translateY 14, i×delay) works. The blur 8px part is not drawn (Can't).
- ONB-06 Partial: the exit stagger works, without the blur.
- ONB-07 Done: step 1. Shot: onb-0.
- ONB-08 Done: step 2. Shot: onb-1.
- ONB-09 Done: step 3. Shot: onb-2.
- ONB-10 Done: machine checks with spinners, then ticks. Shot: onb-2/onb-3.
- ONB-11 Done: step 4 (QR drawn from icons.rs). Shot: onb-3.
- ONB-12 Done: step 5. Shot: onb-4.
- ONB-13 Done: CTA row (Back hidden on step 1, primary 36 px, Skip). Shots.
- ONB-14 Done: Enter goes next, Esc goes back, and other app keys are blocked. Manual.
- ONB-15 Partial: items leave, onboarding fades, and the app un-hides. The blur parts are missing (Can't).
- ONB-16 Done: the ring is hidden while onboarding shows (`ring_hidden`).

## Top bar
- TOP-01 Done: 46 px bar, left to right as listed. Shots.
- TOP-02 Done: view segment with the badge. Shot: agents.
- TOP-03 Done: the thumb slides over `fast`. Manual.
- TOP-04 Done: the badge shows the Needs-you count and hides at 0. Shots.
- TOP-05 Done: Agents stays lit in the session view. Shot: session-batch.
- TOP-06 Done: Agents closes the session animated. Panes closes it quietly. Manual.
- TOP-07 Done: the crumb fades in with a 6 px slide. Shot: session-batch.
- TOP-08 Done: palette button. Ctrl+K on Win/Linux/web, ⌘K label on macOS.
- TOP-09 Done: gear with tooltip, opens settings.

## Machine bar
- MBR-01 Done: All, separator, machines (icon, name, metric, dot), then +. Shots.
- MBR-02 Done: left/right/top/bottom/off with the listed sizes. Shots: mbar-top, mbar-bottom, mbar-right.
- MBR-03 Done: content insets move with the position (88 / 52 / off). Shots.
- MBR-04 Done: the selected fill slides over fast 160, and snaps when the layout changes. Manual.
- MBR-05 Done: mute text, fg on hover or when selected, mono metric.
- MBR-06 Done: the first metric updates every second.
- MBR-07 Done: tooltips "All machines ⌃1" / "<name> · <sub> · <RTT> ⌃N" (Alt+N labels off macOS, per the key decision). Shot: mbar-tip.
- MBR-08 Done: picking a machine filters the board or focuses its section.
- MBR-09 Done: a machine with no section gets a [Health, btop] section that grows in. Manual.
- MBR-10 Done: picking a machine in a session closes it quietly.
- MBR-11 Done: + opens the machine menu with "Add machine…".
- MBR-12 Done: hidden in the session view (fades over `view`).
- MBR-13 Done: "Move Machine Bar…" picker and Settings › Interface. Manual.
- MBR-14 Done: resizing the window re-places the slider (it snaps on layout change).

## Sections
- SEC-01 Done: side by side, 10 px gaps, flex 1.15 / 1 / 0.9.
- SEC-02 Done: the initial trees. Shot: panes-dark.
- SEC-03 Done: 34 px header with chip, dot and halo, chevron, metric. Shots.
- SEC-04 Done: + and × appear on section hover (90 ms fade), with tooltips. Shot: sec-hover.
- SEC-05 Done: close shrinks and fades. The last section is blocked with the notice. Manual.
- SEC-06 Done: chip menu with machines and "Add machine…". Shot: menu-chip.
- SEC-07 Done: switching the machine reboots terminals, swaps data and shows the notice. Selftest (set_machine).
- SEC-08 Done: dashed add-section column with tooltip and menu.
- SEC-09 Done: nested split tree with sizes.
- SEC-10 Partial: 8 px dividers with the right resize cursor. The 2×28 hover grip is drawn. I didn't compare its exact colour to the mockup.
- SEC-11 Done: live drag clamped to 12–88 %. Manual.
- SEC-12 Done: no area padding. Panes are separated by dividers only.

## Panes
- PAN-01 Done: pane fill, radius 12, inset line ring, clipped.
- PAN-02 Done: 32 px title bar with icon and title (mute, or fg when focused).
- PAN-03 Done: titles. Chart shows the run name, and run panes add " · pinned". Shots.
- PAN-04 Done: kind icons.
- PAN-05 Done: hover tools 24×22 with tooltips. Shot: tool-tip.
- PAN-06 Done: pointerdown focuses. Selftest.
- PAN-07 Done: 1.5 px focus ring overlay, clipped to the sections area. Shot: ring-glide.
- PAN-08 Done: Glide, Draw (a partial path that grows), Fade, Instant. Shots: ring-draw, ring-glide.
- PAN-09 Done: the ring jumps on view, tab and quiet focus changes and at onboarding end. It hides with the expander and onboarding.
- PAN-10 Done: inactive opacity from the setting (Strong/Medium/Subtle/Off), and the fill mixed 70/30.
- PAN-11 Done: split grows from 0 and fades in. Shot (v2): split-mid.
- PAN-12 Done: what a split creates, with the allowed-kind fallback (PANES). Selftest.
- PAN-13 Done: close shrinks, and focus moves to the sibling.
- PAN-14 Done: "This is the last pane here".
- PAN-15 Done: undo stack, 60 s, re-splits next to the sibling. Bound to Ctrl/⌘+Z. Manual.
- PAN-16 Done: zoom from the rect, with a placeholder. Shot (v2): zoomed.
- PAN-17 Done: unzoom back to the placeholder. Esc unzooms.
- PAN-18 Done: focus move by score. Ties are broken by id so it is deterministic. Selftest.
- PAN-19 Done: Health⇄btop morph (body fades, icon and tool swap). Manual.
- PAN-20 Partial: the entering stagger (opacity and translateY) on session open. No blur (Can't).
- PAN-21 Done: centred mute empty state. Shots: link-pick, link-noruns.

## Health
- HLT-01 Done: 104 px hero ring. Shot: size-health-m.
- HLT-02 Done: rows with sparkline and value.
- HLT-03 Done: the `lvl` colour rule.
- HLT-04 Done: TOP JOBS heading with rule, and bars in `--c3`.
- HLT-05 Done: footer.
- HLT-06 Done: ≤330 px narrow layout (now the S class, which follows PANES). Shot: size-health-s.
- HLT-07 Done: description texts.
- HLT-08 Partial: values drift every 1 s. The sparkline history starts flat, because there is no seeded history, so it takes about 30 s to look alive.

## Runs
- RUN-01 Done: 30 px rows with hover and selected fills. Shot: size-runs-m.
- RUN-02 Done: 3 px progress track and a mono value with 3 decimals.
- RUN-03 Partial: cthulhu data as the mockup. Rosie's rows exist, but Rosie runs have no series behind them ("no series in this prototype").
- RUN-04 Done: "No runs on <machine>". Shot: link-noruns.
- RUN-05 Done: clicking a row selects the seed and arm and drives the linked run panes. Selftest (row 12 → carry4x-s3).
- RUN-06 Done: carry4x grows every 700 ms until 200.

## Chart
- CHT-01 Done: margins 44/14/28/22, and nothing drawn under 60×60.
- CHT-02 Done: two arms, 12 % min-max band, mean line.
- CHT-03 Done: the y range eases 25 % per frame.
- CHT-04 Done: four grid lines with mono labels.
- CHT-05 Done: arm name at the line end, flipping left and up when it would overflow.
- CHT-06 Done: crosshair with dots ringed in the pane colour. Shot (v2): chart-hover.
- CHT-07 Done: readout "<step>k  Δ +0.000".
- CHT-08 Done: hover sets a shared step, and every chart eases to it with k = 1 − exp(−dt/(focus×0.9)). Manual.
- CHT-09 Done: `,` / `.` scrub, Shift ×10, not in terminals.
- CHT-10 Done: carry4x grows live.
- CHT-11 Done: pan, wheel zoom, double-click reset and the 10M-point path (from v1).

## btop
- BTP-01 Done: mono text art with 1ch boxes for glyphs. Shot: size-btop-m.
- BTP-02 Done: ¹cpu braille graph coloured by height.
- BTP-03 Done: ²mem box.
- BTP-04 Done: ³net braille that scrolls.
- BTP-05 Done: ⁴proc rows.
- BTP-06 Done: meter colours.

## Terminal
- TRM-01 Done: fake shell, wraps, autoscrolls.
- TRM-02 Done: prompt colours.
- TRM-03 Done: boot lines.
- TRM-04 Done: typing goes to the focused visible terminal. Manual.
- TRM-05 Done: the listed commands (btop, claude etc. use the allowed-kind check).
- TRM-06 Done: agent mode boot.
- TRM-07 Done: agent glyphs and colours.
- TRM-08 Done: open the default agent beside the pane, with a notice.
- TRM-09 Done: "Open Agent…" picker with the default marked.
- TRM-10 Done: default agent setting (palette and Settings › Agents).
- TRM-11 Done: switching machines reboots terminals. Agent panes go back to a shell. Selftest (set_machine).

## Cursor
- CUR-01 Done: block cursor in `cursor`, with bg-coloured text.
- CUR-02 Done: Smooth / Trail / Off.
- CUR-03 Done: lead tau 26 ms × mult, tail tau 26 ms × mult.
- CUR-04 Done: Trail tail tau 95 ms at .75 / .92.
- CUR-05 Done: jumps on first render and after theme or setting changes. Off always jumps.
- CUR-06 Done: hollow when unfocused.
- CUR-07 Partial: resize cursors on dividers, a hand on cards, grabbing while dragging. The terminal doesn't show the I-beam.
- CUR-08 Done: n/a. egui has no text selection on painted cards.

## State
- STA-01 Done: headline with the bold Δ (500 weight drawn as bright fg; there is no semibold font). Shot: size-state-m.
- STA-02 Done: sub-line with the done % and minutes left.
- STA-03 Done: ask box on the right.
- STA-04 Done: both buttons clear the ask, re-render the board and show the notice. Manual.

## Batch
- BAT-01 Partial: the mockup's 72/track/96 grid. The axis is now data-driven per PANES.md, not a fixed -0.04..+0.08, on purpose. Shot: size-batch-m.
- BAT-02 Done: one row per arm with track, CI bar, dots and the MDE line.
- BAT-03 Done: verdict chip text and colour.
- BAT-04 Done: caption.
- BAT-05 Done: dots ease to new values over split 160.

## Board
- BRD-01 Done: three columns plus a 220 px Settled column. Shot: agents.
- BRD-02 Done: column headers with counts.
- BRD-03 Done: cards with hover ring. The column scrolls.
- BRD-04 Done: card enter animation, suppressed on quiet renders.
- BRD-05 Done: card top row (loop, agent chip, age).
- BRD-06 Partial: the question is clamped to 2 lines at 13.5 / 500 weight. The weight is approximated, because there is no semibold font.
- BRD-07 Done: 30 px sparkline with 12 % fill in the column colour.
- BRD-08 Done: footer.
- BRD-09 Done: gate box with Approve (blue) and Deny.
- BRD-10 Done: unread dot that clears on open.
- BRD-11 Done: compact Settled cards.
- BRD-12 Done: Approve and Deny move the card, change its state and show a notice. Manual.
- BRD-13 Done: the badge drops at once.
- BRD-14 Done: FLIP over expand 480.
- BRD-15 Done: drag with a lifted card and a placeholder. Manual.
- BRD-16 Done: the drop glides to the placeholder.
- BRD-17 Done: `Settled “…”` with Undo.
- BRD-18 Done: a click without a drag opens the session.
- BRD-19 Partial: the delete ghost falls and fades. No desaturation filter (egui has none; it is tinted instead).
- BRD-20 Done: delete undo notice for 5 s, and Undo re-inserts the card.
- BRD-21 Done: "Delete Agent Session…" picker.
- BRD-22 Done: incoming Needs-you cards every 14 s.
- BRD-23 Done: dashed empty states.
- BRD-24 Done: machine filter with FLIP.
- BRD-25 Done: the live `mem` card state text.
- BRD-26 Done: the agent per card.

## Session
- SES-01 Done: the card expands to the session. Shots (v2): session-open-*.
- SES-02 Done: the board turns off, and the session turns on at 55 % with the pane stagger.
- SES-03 Done: marks the card read, sets the crumb, fades the machine bar.
- SES-04 Done: Esc and the back button (with tooltip) collapse it back to the card.
- SES-05 Done: quiet close.
- SES-06 Done: 38 px workspace bar with tabs. Shot: session-batch.
- SES-07 Done: tab slide of 20 px with fade.
- SES-08 Done: full split trees inside tabs.
- SES-09 Done: same three workspaces for every session.
- SES-10 Done: `~` palette items open sessions.
- SES-11 Done: view crossfade.
- SES-12 Done: re-entering refocuses the last pane.

## Palette
- PAL-01 Partial: scrim, 14vh, 600 px panel. The panel's backdrop blur is not drawn (Can't); it uses a solid `side` fill. Shot: pal-root.
- PAL-02 Done: title line for pickers and a 15 px input with a bottom rule.
- PAL-03 Done: list max min(380, 50vh) that scrolls, with icon/title/sub/detail.
- PAL-04 Done: mono API names, plus agent and machine subs.
- PAL-05 Done: footer. The note reads "Ctrl where the Mac app uses ⌘" off macOS. Shot: pal-new.
- PAL-06 Done: fuzzy scoring (3 for consecutive, 1 otherwise).
- PAL-07 Done: `>` / `@` / `~` prefixes. Shot: pal-agents.
- PAL-08 Done: arrows / ⌃P⌃N, Enter, Esc, hover selects.
- PAL-09 Done: Mod+P opens with "~", and Mod+Shift+P with no prefix.
- PAL-10 Done: every listed action with icon and shortcut. Manual: ran each one.
- PAL-11 Done: the pickFrom pickers, with the current value marked.
- PAL-12 Done: Ctrl+N new-pane picker. Kinds that aren't allowed are dimmed with the reason (PANES). Shot: newpane-dim.
- PAL-13 Done: second picker for the machine.
- PAL-14 Done: "Switch to machine…".
- PAL-15 Done: `@machine` items.

## Settings
- SET-01 Partial: the sheet and window with fade and scale. No backdrop blur (Can't). Shot: settings-general.
- SET-02 Done: left nav with a Search Settings field that only looks real, as in the mockup.
- SET-03 Done: sticky header and groups.
- SET-04 Done: segmented control.
- SET-05 Done: toggle 38×22 with the knob animating.
- SET-06 Done: app icon choices (appicon.rs). Shot: settings-general.
- SET-07 Done: launch rows.
- SET-08 Done: Machines page. Shot: settings-machines.
- SET-09 Done: Interface › Appearance. Shot: settings-interface.
- SET-10 Done: Interface › Motion.
- SET-11 Done: theme groups with "— Active" and counts. Shot: settings-themes.
- SET-12 Done: 176×100 theme cards in the theme's own colours.
- SET-13 Done: Terminal page.
- SET-14 Done: Shortcuts table. Shot: settings-shortcuts.
- SET-15 Done: Agents page.
- SET-16 Done: Notifications page (Send test only shows a notice, as in the mockup).
- SET-17 Done: init.lua page. Live edits apply. Shot: settings-config. The pre clips long lines instead of scrolling them sideways (a small gap).
- SET-18 Done: every segment writes the setting and re-applies.
- SET-19 Done: re-renders in place, keeping the scroll.

## Notices, tooltips, menus
- NTC-01 Done: bottom-left stack. Shot: reconnect.
- NTC-02 Partial: the texts I checked match. I didn't diff all of them against the list one by one.
- NTC-03 Done: tooltip after 500 ms, 6 px below, centred and clamped. Shots: mbar-tip, tool-tip.
- NTC-04 Partial: the listed strings for the bar, tools, section and machine bar are in. I didn't audit every string.
- NTC-05 Partial: menu fill, radius, padding and shadow. No blur 30 (Can't); `side` at 97 % instead. Shot: menu-chip.
- NTC-06 Done: menu placement below or above, clamped.

## Quick look
- QLK-01 Done: floating run pane, inset 10 %. It shows the focused run pane's kind if there is one, else Chart (PANES). Shot: quicklook.
- QLK-02 Done: a real pane that keeps drawing.

## Add machine
- ADD-01 Done: all four entry points.
- ADD-02 Done: "Add a machine" picker with fake discovery (fake in the mockup too). Shot: pal-add.
- ADD-03 Done: icon picker.
- ADD-04 Done: creates the machine and its section.
- ADD-05 Done: "Change Machine Icon…".

## Reconnect, blur, narrow, keys, live
- RCN-01 Partial: ghost state, the "Reconnecting…" pill and recovery. The desaturation is a dim plus tint (no CSS filter). Shot: reconnect.
- BLR-01 Done: the decided subtle dim on window blur. Manual (native focus loss).
- NAR-01 Done: board columns ≥78 % of the width with horizontal snap scroll (from the v3 board commit). Manual at 700 px.
- NAR-02 Done: sections ≥86 % wide, scrolling sideways and clipped. Shot: narrow.
- NAR-03 Done: settings is one column with the nav hidden.
- NAR-04 Done: crumb hidden at ≤760.
- NAR-05 Can't (n/a): eframe gets no safe-area insets, on native or in a canvas. No padding is added.
- NAR-06 Done: fluid widths for the palette, sheet and onboarding.
- KEY-01 Partial: every row works, with keys mapped per the decision (⌘ on macOS; Ctrl+1/2 for views and Alt+1..4 for machines elsewhere). Some browser-reserved combos (Ctrl+N, Ctrl+W, Ctrl+T) are taken by the browser on the web build before the app sees them.
- KEY-02 Done: keys act on key down. Mod combos are handled before terminal typing. Inputs keep their keys.
- LIVE-01 Done: 700 ms step.
- LIVE-02 Done: 1000 ms metrics.
- LIVE-03 Done: 320 ms Working dots.
- LIVE-04 Done: 14 s incoming cards.
- LIVE-05 Done: dt capped at 64 ms. The ring, chart cursors and terminal cursor tick per frame, and frames are requested only while animating.

## PANES

### Rules
- P-1 never waste the pane: Partial. M and L fill now: Batch rows share the height with tracks up to 56 px, State L has a timeline, Health L has a bigger ring and taller rows. Batch at S still leaves about 40 % empty below the lines in a tall S pane. Shots: size-*-*.
- P-2 three size classes with a 24 px dead band: Done (`sized::class_of`). Shots at S/M/L.
- P-3 class change crossfades over fast 160: Done. The old class is drawn underneath and fades out. Manual (dragging a divider across 360).
- P-4 tiny (<200×120): icon, title and one key number: Done (`tiny_body`). Manual only, with no shot.
- P-5 empty states, centred and mute, with one action: Done. "Pick a run ▾" opens a menu. Shots: link-pick, link-noruns.
- Scope, machine panes: Done.
- Scope, run panes in the session: Done.
- Scope, Panes-view linking to the nearest Runs pane: Done. Selftest (links before and after a row click).
- Scope, no Runs pane → "Pick a run ▾" then pinned, with " · pinned" in the title: Done. Shot: link-pick.
- Scope, quick look shows the focused run pane: Done.
- Allowed, session tabs (all 8): Done.
- Allowed, sections (run panes only where the machine has runs): Done.
- Allowed, quick look (run panes only): Done.
- Enforced, picker dims with the reason: Done. Shot: newpane-dim.
- Enforced, split keys and tools fall back to a Terminal with a notice: Done. Selftest. Shot: split-fallback.
- Enforced, a machine change gives "No runs on X" and comes back when switched back: Done. Selftest.
- Enforced, undo close and terminal commands: Done (same `checked_kind`).

### Sizes
- Health S: Done. Shot: size-health-s.
- Health M: Done. Shot: size-health-m.
- Health L: Partial. Shot: size-health-l. The sparkline min/max labels say "30 min", but the history covers only the time since launch.
- Runs S: Done. Shot: size-runs-s.
- Runs M: Done. Shot: size-runs-m.
- Runs L: Partial. Shot: size-runs-l. Columns, arm groups with means, header sort and the selected row kept in view all work. Rosie rows have no series behind them, so their linked panes show the "no series" empty state.
- Chart S: Done. Shot: size-chart-s.
- Chart M: Done. Shot: size-chart-m.
- Chart L: Done. Shot: size-chart-l. Legend, seeds toggle, readout table and more ticks.
- Batch S: Partial. Shot: size-batch-s. One line per arm as specified, but a tall S pane leaves space below.
- Batch M: Done. Shot: size-batch-m. Rows fill, the axis comes from the data, grid lines run through, chip numbers sit underneath.
- Batch L: Done. Shot: size-batch-l. Dot hover tip, seed table with tints, progress and ETA for the running arm.
- State S: Done. Shot: size-state-s. The chip opens the ask popover.
- State M: Done. Shot: size-state-m.
- State L: Done. Shot: size-state-l. Timeline and full explanation.
- btop S: Done. Shot: size-btop-s.
- btop M: Done. Shot: size-btop-m.
- btop L: Done. Shot: size-btop-l.
- Terminal and Agent S/M/L: Done. They reflow by cells, and the font never scales. Manual, no dedicated shot.
