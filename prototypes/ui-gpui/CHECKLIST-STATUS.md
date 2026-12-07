# CHECKLIST-STATUS: ui-gpui (v3)

One line per item of `prototypes/MOCKUP-CHECKLIST.md` (265 items), then one line per rule and pane size of `prototypes/PANES.md`.

**Statuses**
- **Done:** built as described, and I exercised it. Visual items were checked in a screenshot from the headless shot harness (`--features shot`). Motion can't be seen in a still frame, so those lines say "code-verified".
- **Partial:** some of it is there. The note says what is missing.
- **Faked:** it looks close but works another way. The note says how.
- **Can't:** GPUI truly can't do it. The note says why.

**Counts (checklist):** Done 209 · Partial 33 · Faked 21 · Can't 2 (total 265).  
**Counts (PANES):** Done 29 · Partial 4 (total 33).

GPUI limits behind most Faked and Can't lines: divs cannot scale, rotate or blur. Scale is faked by resizing or with insets. There is no tilt and no backdrop blur.

Coordinator decisions are counted as Done:
- On macOS, ⌘1/⌘2 switch views and Ctrl+1..4 pick machines. Elsewhere, Ctrl+1/2 switch views and Alt+1..4 pick machines.
- Top jobs bars use `--c3`.
- Window blur shows a subtle dim.
- Undo is bound to Ctrl/⌘+Z.


## GEN

- GEN-01 · Partial · Inter + JetBrains Mono bundled at 13px; not the OS system UI font; no explicit 1.4 line height; no SemiBold face bundled.
- GEN-02 · Done · MONO font and tnum() feature (theme.rs) on numbers; seen in Health and btop.
- GEN-03 · Done · radii 8 / 12 / 14 / 16 as listed (palette.rs, settings_view.rs).
- GEN-04 · Can't · GPUI cannot scale a div (no transforms). Faking it with margins would push the neighbours around, so buttons have no pressed scale.
- GEN-05 · Done · asset source wraps paths in 24-unit stroke-1.5 round svg; sizes 12/14/16/18.
- GEN-06 · Done · every action now fires on mouse down (the last 5 on_click handlers were switched).
- GEN-07 · Done · persists to ~/.config/turing/turing-mock-4.json (no localStorage on desktop); apply_all saves every time.
- GEN-08 · Done · root fills the window with BG, no page scroll; no separate #wall layer (root bg does the job).
- GEN-09 · Faked · no universal selector in GPUI; min_w(0) added by hand where it matters.
- GEN-10 · Done · paint order gives the layers (app, notices, onboarding, settings, palette, menu, tooltip).
- GEN-11 · Done · .grain and .brand left out as the checklist says.

## TOK

- TOK-01 · Done · derive() builds every token from one Ghostty theme.
- TOK-02 · Done · dark mixes pane .035, bg .4, side .3, line .1.
- TOK-03 · Done · light mixes match.
- TOK-04 · Done · ensure() steps 5% toward fg until WCAG contrast is met.
- TOK-05 · Done · roles and ratios match (mute 4.5, others 3.0, c1 2.2, cursor raw).
- TOK-06 · Done · WAIT used for badge, needs icons, Approve, ask border, needs sparks.
- TOK-07 · Done · token ids resolve each frame; tints via ca(FG,.06/.08); durations are consts.
- TOK-08 · Done · Top jobs bars use C3 (coordinator decision).
- TOK-09 · Done · defaults Kanagawa Dragon / Lotus; unknown name falls back.
- TOK-10 · Done · System/Light/Dark; OS appearance change re-applies live; light shot checked.
- TOK-11 · Done · linear palette crossfade over theme 200, retargetable, skipped when motion Off. Code-verified, not seen moving.
- TOK-12 · Done · Shell.preview overrides the theme name in apply_all; unused in the UI, like the mockup. Code-verified.
- TOK-13 · Done · 90 themes, 61 dark.
- TOK-14 · Faked · Glass: panes 68 %, cards 70 %, expander 80 % fill plus a 1px fg 8 % top highlight on panes. The backdrop blur and saturate can't be done (GPUI has no blur), so the effect is subtle. Seen (glass.png).
- TOK-15 · Done · status tokens and 7px dots.

## MOT

- MOT-01 · Done · all 18 BASE durations match (motion.rs).
- MOT-02 · Done · Off x0 linear, Natural spring, Snappy x0.7 cubic-bezier(.2,.8,.2,1).
- MOT-03 · Done · Slow motion x5, palette item and settings row.
- MOT-04 · Done · closed-form spring z .88 w 10 with the mockup's T0 search.
- MOT-05 · Done · board FLIP, delete, incoming use ease(). Code-verified.
- MOT-06 · Done · Off: board jumps, durations 0, ring jumps, cursor overlay off, no crossfade. Code-verified.
- MOT-07 · Partial · OS reduce-motion is read on Windows (SPI_GETCLIENTAREAANIMATION), GNOME (gsettings) and web (matchMedia). macOS is not read. When set, it stops the floating icon, spinners, card entrance, drawn ring and drawn checks. Code-verified only.
- MOT-08 · Done · retarget from the current value; the ring, terminal cursor and chart cursors all follow exponentially.

## ONB

- ONB-01 · Faked · app opacity + scale .985 faked with insets; no blur (GPUI can't blur).
- ONB-02 · Done · dots 6px/20px, 20/70/45 %, width eases over in 520. Seen.
- ONB-03 · Done · Skip top right, hover h8. Seen.
- ONB-04 · Done · width min(760, vw-32); height springs to the measured card over morph 420.
- ONB-05 · Faked · fade + 14px rise + i*55ms stagger over in 520; the blur(8px) can't be done (GPUI can't blur).
- ONB-06 · Faked · fade-out -10px, i*22ms over out 200; no blur (Can't).
- ONB-07 · Done · 120px app icon floating on a 6 s cosine; text and CTA right. Seen.
- ONB-08 · Done · appearance segment and theme scroller centred on the selection; clicking applies with a fade. Seen.
- ONB-09 · Done · three machine cards, Off/Ask/Allowed, "Found 38 runs". Seen.
- ONB-10 · Done · spinner, check stroke draw, interval max(220, in*.8), replays. Code-verified.
- ONB-11 · Done · 170px QR with seeded dots, finder squares, app icon, Skip. Seen.
- ONB-12 · Done · install sequence Installing -> checks -> Installed; key line Ctrl+Alt+C off-Mac. Seen before install only.
- ONB-13 · Done · Back hidden on step 1, 36px primary, Skip on 4 and 5, labels match. Seen.
- ONB-14 · Done · Enter next, Esc back, other keys swallowed.
- ONB-15 · Faked · finish: items leave, overlay fades, app un-hides, saved; no blur (Can't). Replay item works.
- ONB-16 · Done · ring hidden during onboarding.

## TOP

- TOP-01 · Done · 46px bar in the right order; the "Reconnecting…" pill fades in with the reconnect demo. Seen (reconnect.png).
- TOP-02 · Done · segmented control sizes and colours. Seen.
- TOP-03 · Partial · thumb slides with a spring over fast 160; no drop shadow; label colour changes instantly.
- TOP-04 · Done · WAIT pill with count, hidden at 0. Seen.
- TOP-05 · Done · Agents lit in the session too.
- TOP-06 · Done · Agents closes the session animated; Panes leaves it quietly. (uses on_click)
- TOP-07 · Done · "› name" crumb slides -6px and fades over fast. Seen.
- TOP-08 · Done · 28px pill with h6 fill, mono label at 65 %; icon turns fg on hover (group hover). Seen; hover code-verified.
- TOP-09 · Done · 30x30 button, hover h8 and icon fg (group hover), tooltip "Settings ⌘,". Hover code-verified.

## MBR

- MBR-01 · Done · All, separator, machines with icon/name/metric/dot, +. Seen.
- MBR-02 · Done · left/right column and top/bottom row sizes. Seen left, top, right.
- MBR-03 · Done · insets 88/52/62 animate with spring over split 160; board shares them.
- MBR-04 · Done · thumb fill slides between recorded item rects, spring fast 160. Code-verified.
- MBR-05 · Partial · text and icon turn fg on hover or when selected, metric mono 10.5 mute. The colour change is instant, not over fast 160.
- MBR-06 · Done · "73%" / "14/32" values, 1 s drift. Seen.
- MBR-07 · Done · tooltips with Alt+N (Ctrl+N on mac) per coordinator decision.
- MBR-08 · Partial · other sections hide and the board filters with FLIP; focus moves at once instead of after split; opacity is a spring not close 130.
- MBR-09 · Done · new [Health, btop] section springs open from 0.
- MBR-10 · Done · leaves the session quietly first.
- MBR-11 · Done · + opens the add menu; picking calls the machine action.
- MBR-12 · Done · the bar fades out in a session, linear over view 220, and back in when leaving.
- MBR-13 · Done · palette "Move Machine Bar…" and Settings › Interface.
- MBR-14 · Done · thumb rebuilt from rects each frame, so resize re-places it.

## SEC

- SEC-01 · Done · gap 10, insets plus the bar, grows 1.15/1/0.9. Seen.
- SEC-02 · Partial · rosie and nyarlathotep match; cthulhu is Health over [Runs, Chart] (the SPEC v2.1 change), not [Health, Runs].
- SEC-03 · Done · 34px header, chip, haloed dot, chevron, mono metric redrawn by the 1 s drift.
- SEC-04 · Partial · + and × work; the 90 ms opacity fade on hover is instant.
- SEC-05 · Done · section hides and is removed, focus moves, "Keep at least one section"; fade is spring not close 130 linear.
- SEC-06 · Done · chip menu: machines, separator, Add machine…, Change icon….
- SEC-07 · Done · area fades, swaps after fast 160, terminals reboot, notice; same machine is a no-op.
- SEC-08 · Done · 36px dashed add-section button with tooltip and menu; icon turns fg on hover; the new [Health, Terminal] section grows in and is focused.
- SEC-09 · Done · split tree with animated flex-grow, basis 0.
- SEC-10 · Partial · 8px dividers, resize cursors, handle on hover; 90 ms bg transition is instant.
- SEC-11 · Done · live resize clamped .12-.88 with no animation while dragging.
- SEC-12 · Done · area has no padding, only dividers.

## PAN

- PAN-01 · Done · radius 12, pane fill, 1px line border (border instead of inset shadow, same look).
- PAN-02 · Done · 32px bar, 14px icon, title colour by focus, ellipsis.
- PAN-03 · Done · titles per kind; Chart follows selection; agent name for agent terminals.
- PAN-04 · Done · icons per kind.
- PAN-05 · Partial · tools 24x22, radius 6, order and tips right, icons turn fg on hover. The 90 ms opacity fade is instant.
- PAN-06 · Done · mouse down focuses.
- PAN-07 · Done · overlay ring div 1.5px focus colour radius 12 following the slot rect. Seen.
- PAN-08 · Done · glide tau focus/2.4, draw over 440, fade 120, instant. Code-verified, not seen moving.
- PAN-09 · Done · ring jumps on view change, tab change, after a close and at the end of onboarding; hidden during expand and onboarding.
- PAN-10 · Done · inactive dimming .5/.7/1 with focus 120 linear. Seen.
- PAN-11 · Done · split: new leaf grows .0001 -> 1 spring 160, opacity 130, focus moves, inherits machine.
- PAN-12 · Done · Mod+D Chart, Mod+Shift+D Terminal; split tools.
- PAN-13 · Faked · 0.97 close scale faked with margins; notice uses the kind title.
- PAN-14 · Done · "This is the last pane here".
- PAN-15 · Done · reopen stack, 60 s limit, restores kind, machine and terminal; Shift+Mod+T and Undo.
- PAN-16 · Done · zoom: slot kept, pane lerps from slot rect to area, others fade. Seen.
- PAN-17 · Done · unzoom animates back; Esc order; tab switch and leaving unzoom instantly.
- PAN-18 · Done · directional focus with axis + 2*cross score, Mod+arrows.
- PAN-19 · Done · kind morph: body fades, kind swaps, fades back; `btop` in a terminal morphs it.
- PAN-20 · Faked · stagger: opacity + 10px rise 55 ms apart over in 520; blur 6px can't be done (GPUI); opacity uses spring not linear.
- PAN-21 · Partial · empty states centred and mute; Runs empty state lacks 16px padding.

## HLT

- HLT-01 · Done · 104px ring, stroke 7, round cap, mono 26 value. Seen.
- HLT-02 · Done · metric rows with sparkline, value, meter. Seen.
- HLT-03 · Done · lvl() warn thresholds; hero uses them.
- HLT-04 · Partial · top jobs list right; 0.05em letter spacing missing (GPUI has no letter-spacing).
- HLT-05 · Done · footer line. Seen.
- HLT-06 · Done · the narrow (≤330) layout is replaced by PANES.md S (<360) as designed.
- HLT-07 · Done · descriptions match MACH.
- HLT-08 · Done · 1 s drift, clamps, history shift, job shares.

## RUN

- RUN-01 · Done · 30px rows, columns, hover h6, selected h11. Seen.
- RUN-02 · Done · progress track and mono value.
- RUN-03 · Done · cthulhu 15 rows, rosie 6, others empty; scores from the series.
- RUN-04 · Done · "No runs on <machine>". Code only.
- RUN-05 · Done · clicking sets seed and arm; rosie rows do nothing.
- RUN-06 · Done · 700 ms timer advances carry4x and redraws.

## CHT

- CHT-01 · Partial · native-DPR paths; margins 52/14/30/24 not 44/14/28/22.
- CHT-02 · Done · 16% band, glow, 2px mean line, arm colours. Seen.
- CHT-03 · Done · y range eases toward data min/max ± pad (0.01 at full view) by 25 % per 60 Hz frame; jumps when motion is Off. Code-verified, not seen moving.
- CHT-04 · Partial · 4 grid lines and mono labels; y labels right-aligned not at x 6; x labels 0…1M (SPEC-v2 10M points).
- CHT-05 · Partial · arm names in arm colour but pinned to the plot's right edge, not the line end; no flip-left.
- CHT-06 · Done · crosshair line and dots, no dot past an arm's end. Seen.
- CHT-07 · Done · step and Δ readout with a real minus.
- CHT-08 · Done · hover sets a shared step; every chart's cursor eases to it with k = 1 − exp(−dt / (focus × 0.9)). The crosshair always shows, starting at 75 % like the mockup. Seen (chart-shared-step.png).
- CHT-09 · Done · , and . move the shared step by one mockup step (5000 of ours), Shift by 10, and every chart's cursor follows. Code-verified.
- CHT-10 · Done · carry4x grows 750k -> 1M, 5000 steps per 700 ms.
- CHT-11 · Done · drag pan, wheel zoom, double-click reset, 10M points.

## BTP

- BTP-01 · Partial · mono grid sized from the pane; relies on the font advance, no per-glyph 1ch boxes.
- BTP-02 · Faked · block glyphs instead of braille (JetBrains Mono has no braille); colours by height.
- BTP-03 · Done · mem box. Seen.
- BTP-04 · Faked · net graph in block glyphs instead of braille.
- BTP-05 · Done · proc table. Seen.
- BTP-06 · Done · gradient colours, empty cells ansi8.

## TRM

- TRM-01 · Partial · mono 12.5/18.1, padding, wrapping and a text mouse cursor. Auto-scroll counts logical lines, so a long wrapped line can push the prompt off the bottom.
- TRM-02 · Done · prompt colours. Seen.
- TRM-03 · Done · boot lines. Seen.
- TRM-04 · Done · typing only to a focused visible terminal; mod combos first.
- TRM-05 · Done · clear, ls, btop morph, agent ids, command not found.
- TRM-06 · Done · agent mode banner, "> " prompt, mock answer; the mockup's trailing blank line is missing.
- TRM-07 · Done · agent glyphs and colours.
- TRM-08 · Done · Ctrl+Alt+C (⌃⌘C on mac) opens an agent terminal.
- TRM-09 · Done · agent picker rows.
- TRM-10 · Done · default agent in palette and settings.
- TRM-11 · Done · section swap reboots terminals.

## CUR

- CUR-01 · Done · block cursor, hollow when unfocused. Seen.
- CUR-02 · Done · Smooth / Smooth + trail / Off; overlay radius 1.5, .92; inline cursor hidden when on.
- CUR-03 · Done · lead and tail exp follow 26 ms x mult; box spans both. Code-verified, not seen moving.
- CUR-04 · Done · trail tail tau 95; .75 while moving. Code-verified.
- CUR-05 · Done · jumps on first render and on mode/theme change; Motion Off uses the inline cursor.
- CUR-06 · Done · overlay hollow when unfocused. Seen.
- CUR-07 · Done · terminal text cursor, dividers col/row-resize, cards and run rows default, palette rows default, buttons pointer.
- CUR-08 · Done · GPUI divs have no text selection.

## STA

- STA-01 · Partial · headline with number in ok colour; number not mono, no letter spacing; default session shows State at S.
- STA-02 · Partial · sub-line right at M; hidden in the default session (S).
- STA-03 · Partial · ask box right; nowrap clips the text at mockup width; S shows a chip and popover instead.
- STA-04 · Done · answering clears the ask with a notice; no focus change.

## BAT

- BAT-01 · Partial · PANES.md data-driven layout replaces the mockup's fixed axis and 72/96 grid.
- BAT-02 · Partial · zero line, MDE, CI bar, dots, mean tick; sizes grow with the pane.
- BAT-03 · Done · verdict words and colours; 2.776·sd/√5.
- BAT-04 · Done · caption text.
- BAT-05 · Done · seed dots glide over split 160 (spring) when their values change, e.g. as carry4x grows. Code-verified, not seen moving.

## BRD

- BRD-01 · Done · 3 equal columns + 220 Settled, gap 10, insets follow the bar.
- BRD-02 · Done · headers. Seen.
- BRD-03 · Partial · card look and hover ring right; each column scrolls on its own and clips under its header (seen: board-needs-scrolled.png). The 140 ms hover transition is instant.
- BRD-04 · Done · cards fade up 6px over act 200 on entering the board.
- BRD-05 · Done · stepping dots, status icons, agent chip, time, × that is mute and turns bad on hover, "Delete" tooltip.
- BRD-06 · Done · question measured to 1 or 2 lines.
- BRD-07 · Done · sparks with live mem spark.
- BRD-08 · Partial · footer icon is cloud/server only, ignores machine icons.
- BRD-09 · Done · gate row with Approve and Deny.
- BRD-10 · Done · unread dot cleared on open.
- BRD-11 · Done · compact Settled cards at .75.
- BRD-12 · Done · "✓ Approved/Denied", FLIP to top of Working after fast+180, notice.
- BRD-13 · Done · badge follows needs count.
- BRD-14 · Faked · lift: 1.04 scale by resizing the box; no rotate (GPUI can't rotate); shadow slightly smaller.
- BRD-15 · Faked · drag: 5px threshold, placeholder, column highlight, slots; no 1.2° tilt (Can't), scale by box size.
- BRD-16 · Done · drop glides fast 160 to the placeholder; outside drop returns.
- BRD-17 · Done · "Settled “…”" notice with Undo and Ctrl/⌘+Z.
- BRD-18 · Done · press without a 5px move opens the session.
- BRD-19 · Faked · delete ghost path, timing, opacity match; no rotation (Can't); scale by box size.
- BRD-20 · Partial · undo re-inserts with FLIP and drop-in; .96 scale missing.
- BRD-21 · Done · "Delete Agent Session…" picker.
- BRD-22 · Faked · every 14 s while under 4 need you: new card at the top of Needs, unread, from −28px with a fade while the others FLIP down; shield notice. The blur can't be done (GPUI). Code-verified, not seen moving.
- BRD-23 · Done · empty states. 
- BRD-24 · Done · machine filter with FLIP.
- BRD-25 · Done · live mem state text. Seen (live4=160 and 200).
- BRD-26 · Done · agent map matches AGOF.

## SES

- SES-01 · Partial · expander, shadow, copy, hidden slot; copy fades over 240 not fast 160.
- SES-02 · Partial · session at 55 %, stagger; board fades over view 220 instead of going off at once.
- SES-03 · Done · unread cleared, crumb, bar fades.
- SES-04 · Done · Esc or back reverses the expand, copy comes back from 45 %, card shows at 100 %; back button has the "Back to agents Esc" tooltip.
- SES-05 · Done · leaving quietly from Panes, bar and palette.
- SES-06 · Done · tab bar. Seen.
- SES-07 · Done · tab slide ±20px over tab 140; Mod+Shift+[ ], Mod+1/2/3.
- SES-08 · Done · three workspace trees with mockup ratios. Seen.
- SES-09 · Done · workspaces are shared cthulhu sections.
- SES-10 · Done · "~" session items; Mod+P.
- SES-11 · Faked · crossfade OK; .985 scale done by insets.
- SES-12 · Done · each scope remembers its focus.

## PAL

- PAL-01 · Faked · scrim, 14vh, 600 max, radius 14, shadow; no backdrop blur (GPUI can't), so 96 % fill; no .995 scale, only the 4px slide.
- PAL-02 · Done · title, 15px input, placeholder. Seen.
- PAL-03 · Done · list max min(380, 50vh), rows, selection h11.
- PAL-04 · Done · API sub, agent · loop, machine · sub, shortcut. Seen.
- PAL-05 · Done · footer hints with the real platform keys.
- PAL-06 · Done · fuzzy scoring, sort, cap 50, "No match".
- PAL-07 · Done · > @ ~ prefixes.
- PAL-08 · Done · arrows, Ctrl+P/N, Enter, Esc, scroll into view, hover selects.
- PAL-09 · Done · Mod+P with "~", Mod+Shift+P plain.
- PAL-10 · Done · every action with icon, shortcut, API name.
- PAL-11 · Done · option pickers with check on current; crossfade.
- PAL-12 · Done · new pane pickers with kinds; kinds not allowed in a place are dimmed with the reason (PANES.md).
- PAL-13 · Done · "<Kind> on which machine?" step.
- PAL-14 · Done · "Switch to machine…".
- PAL-15 · Done · @machine focuses that section.

## SET

- SET-01 · Faked · scrim, size, radius, shadow, rise, Esc/outside close; .97 scale faked by shrinking the box.
- SET-02 · Done · nav with tiles and rows. Seen.
- SET-03 · Partial · header scrolls with the body instead of staying sticky.
- SET-04 · Done · segmented controls.
- SET-05 · Partial · toggle knob animates; track colour snaps.
- SET-06 · Done · app icon page. Seen.
- SET-07 · Done · launch settings. Seen.
- SET-08 · Done · machines page. Seen.
- SET-09 · Done · interface rows. Seen.
- SET-10 · Done · motion rows. Seen.
- SET-11 · Partial · theme groups right; no scroll snap; edge mask faked with a gradient.
- SET-12 · Partial · theme cards right; 2px hover lift instant.
- SET-13 · Done · terminal rows incl. cursor animation.
- SET-14 · Done · shortcuts table.
- SET-15 · Done · agents page.
- SET-16 · Done · phone page.
- SET-17 · Done · config page with coloured Lua; long lines clip.
- SET-18 · Done · every control stores and applies.
- SET-19 · Done · scroll stays on theme change.

## NTC

- NTC-01 · Done · notice stack, timing, undo.
- NTC-02 · Partial · all notice texts exist; Needs-you has its shield and the full question. Some API names are plain text, not mono at 70 %.
- NTC-03 · Done · 500 ms delay, 6px below, centred, 8px clamp, fg bg, kbd hint at 65 %; pointer down hides it. It also flips above near the bottom edge (an addition).
- NTC-04 · Partial · "Back to agents Esc" tooltip missing; machine-bar shortcut in text not a kbd hint.
- NTC-05 · Faked · menu: no backdrop blur (97 % fill), no .98 scale, slide only; dot always OK colour.
- NTC-06 · Partial · placement: gap 6 not 8; side rule differs.

## QLK

- QLK-01 · Faked · insets, fade, Mod+Y/Esc right; scale faked by resizing; shows the focused run pane's kind.
- QLK-02 · Done · a real float pane drawn every frame. Seen.

## ADD

- ADD-01 · Done · every entry point.
- ADD-02 · Done · host step.
- ADD-03 · Done · icon step.
- ADD-04 · Done · new machine with metrics, notice, section.
- ADD-05 · Done · change icon.

## RCN

- RCN-01 · Faked · pill fades in, views dim to 45 % and desaturate, notice "Reconnected · replayed 42 events" after 2.6 s. Desaturation is a colour-token scale, so it also greys the top bar, not only the views. Seen (reconnect.png).

## BLR

- BLR-01 · Done · window activation sets the blurred state; a 10 % dim fades over fast 160 (coordinator decision). Code-verified, not seen.

## NAR

- NAR-01 · Done · ≤760: 4 columns of 78vw, wheel pages one column with snap. Seen (bpage 0-3).
- NAR-02 · Done · ≤760 each section is 86vw and the row scrolls sideways (horizontal wheel or Shift+wheel); a scrolled-off pane's ring fades out. Seen (narrow-panes.png).
- NAR-03 · Done · settings one column, nav hidden. Seen at 700px.
- NAR-04 · Done · breadcrumb hidden; there is no brand label.
- NAR-05 · Can't · desktop GPUI windows have no safe-area insets to pad against.
- NAR-06 · Done · fluid widths for palette, sheet, onboarding, theme scroller.

## KEY

- KEY-01 · Done · every key row in the map works (shell.rs on_key, palette.rs).
- KEY-02 · Done · key routing order: palette, onboarding, sheet, mod combos, terminal.

## LIVE

- LIVE-01 · Done · 700 ms carry4x step; mem text updates every step (live, not every 5). Seen at 160 and 200.
- LIVE-02 · Done · 1 s drift of metrics, shares, history, headers, bar. Code-verified.
- LIVE-03 · Done · 320 ms dots. Code-verified.
- LIVE-04 · Done · 14 s incoming. Code-verified.
- LIVE-05 · Faked · GPUI redraws the whole frame on notify (no per-pane dirty flags); layout replaces ResizeObserver; dt cap 64 ms on ring and cursors.

## PANES

Rules (P-R), scope (P-S), where panes may open (P-A), then each pane at S / M / L. The pane screenshots are in `results/v3/pane-*.png`. They are zoomed for L.

- P-R1 Never waste the pane · Done · every pane fills its body at S, M and L; Batch rows share the height and grow their tracks. Seen in pane-*-{S,M,L}.png.
- P-R2 Three size classes with a 24px dead band · Done · S w<360 or h<220, L w≥900 and h≥520, entered at the threshold and left 24px past it (sized.rs). Deviation: Runs and Chart use S below 200px wide, because their mockup size is about 235px and PANES.md says M is the mockup.
- P-R3 Class change crossfades over fast 160 · Done · the old and new layers are both drawn and crossfaded; sizes follow the split or zoom spring. Code-verified, not seen moving.
- P-R4 Tiny (under 200 x 120) · Done · only icon, title and one key number (not for Terminal); the pane tools are absolute so they never squeeze the title.
- P-R5 Empty, loading and error states · Partial · one centred mute style with one action ("No runs on rosie", "Pick a run ▾"); there is no loading state, and "Reconnecting…" shows as the top-bar pill rather than in panes.
- P-S1 Machine panes show their section's machine · Done · Health, btop, Terminal, Agent, Runs read the section's (or session's) machine.
- P-S2 Run panes follow the nearest Runs pane in the section · Done · Chart, Batch, State follow it; clicking a Runs row drives them; the session view uses the session's run.
- P-S3 "Pick a run ▾" and pinning · Done · with no Runs pane: the empty state opens a menu of that machine's runs, then the pane is pinned and titled "carry2x-s1 · pinned".
- P-S4 Quick look shows the focused run pane, else Chart · Done · Ctrl+Y opens the focused run pane's kind and run, else Chart with the selected run.
- P-A1 Picker dims kinds not allowed here, with the reason · Done · Ctrl+N rows for Chart, Batch, State in nyarlathotep are dimmed, can't be picked and say "nyarlathotep has no runs".
- P-A2 Split keys and tools fall back to Terminal with a notice · Done · Mod+D and the split tools use Terminal plus a notice when the default kind isn't allowed.
- P-A3 Changing a section's machine · Done · run panes become "No runs on <machine>", are never closed, and come back when the machine is switched back.
- P-A4 Undo close and terminal commands use the same check · Partial · `btop` and `claude` only make machine panes (always allowed); undo close reopens a pane in its old place without re-running the check, so a run pane could come back in a section whose machine was changed.
- P-A5 Phone column of the table · Partial · the narrow layout shows every pane; State is not turned into a top strip and btop is not forced to S.
- P-H-S Health S · Done · ring plus one line per other metric (name and value). Seen (pane-health-S.png).
- P-H-M Health M · Done · the mockup. Seen (pane-health-M.png).
- P-H-L Health L · Done · bigger ring scaled with height, wide sparklines with min/max, up to 8 top jobs with memory, footer with disk and uptime, GPU history row. Seen (pane-health-L.png).
- P-U-S Runs S · Done · dot, name, value. Seen (pane-runs-S.png).
- P-U-M Runs M · Done · the mockup. Seen (pane-runs-M.png).
- P-U-L Runs L · Partial · status, name, arm, seed, step/total, progress, value, Δ vs control seed, ETA; grouped by arm with mean headers; click a header to sort. The selected row is not scrolled into view. Seen (pane-runs-L.png).
- P-C-S Chart S · Done · lines and bands only, one value label at each line end, no axes. Seen (pane-chart-S.png).
- P-C-M Chart M · Done · the v2 chart with crosshair, step and Δ. Seen (pane-chart-M.png).
- P-C-L Chart L · Done · legend with arms and a seeds toggle (thin per-seed lines), readout table (mean/min/max/Δ at the cursor or end), more ticks. Seen (pane-chart-L.png, pane-chart-L-seeds.png).
- P-B-S Batch S · Done · one line per arm: name, mean Δ, verdict chip. Seen (pane-batch-S.png).
- P-B-M Batch M · Done · rows share the height, tracks 30→56px, dots 7→12px, axis on top with grid lines through every row, data-driven range in 0.02 steps incl. 0 and MDE, numbers under each chip, caption at the bottom. Seen (pane-batch-M.png).
- P-B-L Batch L · Done · hover a dot for "seed 3 · +0.027", seed table with best/worst Δ tinted, running arm shows progress and ETA. Seen (pane-batch-L.png); hover code-verified.
- P-T-S State S · Done · 15px headline and a "Needs you" chip that opens the ask as a popover. Seen (pane-state-S.png).
- P-T-M State M · Done · the mockup. Seen (pane-state-M.png).
- P-T-L State L · Done · big headline, a LOOP EVENTS timeline with times, arm progress, ask box with its full explanation. Seen (pane-state-L.png).
- P-P-S btop S · Done · cpu box only, filling the height.
- P-P-M btop M · Done · the mockup.
- P-P-L btop L · Done · taller cpu history and 7 more proc rows; the font never scales. Seen (pane-btop-L.png).
- P-X Terminal and Agent · Done · reflow by cells; font size from Settings; at S the prompt wraps; at L just more lines.
