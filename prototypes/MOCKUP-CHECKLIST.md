# Mockup checklist: everything in `docs/design/mockups/shell.html`

This is the acceptance list for the three UI prototypes (`prototypes/ui-gpui`, `ui-wgpu`, `ui-egui`).
Owen designed every item here. A prototype is complete when it passes every line.

Made by reading the whole mockup (918 lines: CSS 5 to 368, markup 370 to 393, script 394 to 918).
`[SPEC-v2]` means `prototypes/SPEC-v2.md` already asks for the item. Items without it are still required.

**How to read a line**

`ID` · what the user sees or does · **keys** · **anim** · **src** · `[SPEC-v2]`

- Fields that do not apply are left out.
- **Keys:** `Mod` means ⌘ on Mac and Ctrl on Windows/Linux. In the browser mockup, ⌥ stands in for ⌘, so `mod = metaKey || altKey`. `⌃` means the real Ctrl key on every platform.
- **Timing:** the name of a `BASE` key and its ms value, for example `split 160`. Every timing is `BASE[k] × mult()`: Natural ×1, Snappy ×0.7, Off ×0, and Slow motion ×5 on top (`dur()`, line 429).
- **Easing:** `ease` is `--ease`: Natural is the spring z=0.88, w=10 (`spring()`, line 430), Snappy is `cubic-bezier(.2,.8,.2,1)` and Off is linear. `lin` is linear.
- **Tokens:** `--h4/6/8/11` are fg mixed at 4/6/8/11 % over transparent.
- Line numbers refer to shell.html.

---

## GEN: global look and conventions
- [ ] GEN-01 · Base font is the system UI font (`-apple-system, BlinkMacSystemFont, Inter, "Segoe UI", system-ui`) at 13px/1.4. Inter and JetBrains Mono load from Google Fonts. Antialiased. · src: `body`, `:root --font`
- [ ] GEN-02 · Numbers and terminals use JetBrains Mono with tabular numerals (`.num`, `.mono`). `.tn` gives tabular numerals without the mono font. · src: `.num,.mono`, `.tn`
- [ ] GEN-03 · Radii: `--r` 8px for buttons and chips, `--rp` 12px for panes and cards, 14px for the palette, boxes and onboarding cards, 16px for the settings window. · src: `:root`
- [ ] GEN-04 · Every enabled button scales to 0.97 while pressed. · src: `button:active:not(:disabled)`
- [ ] GEN-05 · Icons are Lucide-style 24-unit strokes: no fill, currentColor stroke, width 1.5, round caps and joins. Sizes are 16 (default), 12, 14 and 18. · src: `svg.i`, `IP` (l.399, 401), `I()`
- [ ] GEN-06 · Actions fire on **pointerdown**, not click, everywhere: buttons, rows, cards, tabs, menus. · src: all handlers
- [ ] GEN-07 · Settings persist to localStorage key `turing-mock-4` (the object `S`). Every `applyAll` saves. · src: `save`, l.420 to 422
- [ ] GEN-08 · Page has no scroll (`body{overflow:hidden}`). `#wall` is a fixed full-window bg layer behind the app. · src: `#wall`, `body`
- [ ] GEN-09 · `box-sizing:border-box; min-width:0` on every element, so flex and grid children can shrink. · src: `*`
- [ ] GEN-10 · All overlays use these z layers: ring 8, expander 12, quick look 20, lifted card 30, deleting ghost 31, notices 35, onboarding 36, settings 38, palette 40, menu 45, tooltip 50. · src: CSS z-index
- [ ] GEN-11 · Unused in the mockup, but defined: `.grain` (SVG noise at 3.5 %) and `.brand` styles (there is no brand element in the markup). Skip both unless Owen asks. · src: `.grain`, `.brand`

## TOK: colour, tokens and themes
- [ ] TOK-01 · All UI colours are **derived from one Ghostty theme** (bg, fg, cursor, selection bg, 16 ANSI colours) by `derive()`. · src: `derive` l.415
- [ ] TOK-02 · Dark derivation: `pane = mix(bg, fg, .035)`; `bg = mix(themeBg, #000, .4)`; `side = mix(themeBg, #000, .3)`; `line = mix(pane, fg, .1)`. · src: `derive`
- [ ] TOK-03 · Light derivation: `pane = mix(bg, #fff, .55)`; `bg = mix(themeBg, #000, .07)`; `side = mix(themeBg, #000, .045)`; `line = mix(pane, fg, .13)`. · src: `derive`
- [ ] TOK-04 · Contrast rule `ensure(c, pane, fg, ratio)` mixes the colour toward fg in 5 % steps until its WCAG contrast against pane reaches the ratio. · src: `ensure`, `contrast`, `lum`
- [ ] TOK-05 · Roles and contrast targets:
  - `mute` = mix(fg, bg, .42), at least 4.5:1.
  - `focus` = cursor colour, at least 3:1.
  - `ok` = ansi2 (green), `run` = ansi3 (yellow), `bad` = ansi1 (red) and `wait` = ansi4 (blue), each at least 3:1.
  - `c1` = mix(fg, bg, .45), at least 2.2:1.
  - `c2` = ansi5 (magenta) and `c3` = ansi6 (cyan), each at least 3:1.
  - `cursor` is the raw theme cursor.

  src: `derive`
- [ ] TOK-06 · **Blue (`wait`) means "waiting on you"** everywhere: the Agents badge, Needs-you icons, Approve buttons, the State ask box border and needs sparklines. · src: file header comment, `.badge`, `.btn.blue`
- [ ] TOK-07 · CSS vars set on `:root`:
  - colours: `--bg --pane --side --fg --line --mute --focus --ok --run --bad --wait --cursor --c2`;
  - `--a0`..`--a15` (ANSI);
  - `--h4/6/8/11`;
  - `--inactive`;
  - `--t-<k>` for every BASE key;
  - `--ease`;
  - `color-scheme`;
  - `data-material`.

  src: `applyAll` l.432
- [ ] TOK-08 · **Mockup defect:** `--c3` is never set as a CSS var, so the Health "Top jobs" bar fill (`.hp .g i{background:var(--c3)}`) renders transparent. Intended colour: `c3`. Canvas and SVG code uses `T.c3` correctly. · src: `applyAll` key list
- [ ] TOK-09 · Default themes: dark **Kanagawa Dragon**, light **Kanagawa Lotus**. The fallback when a name is unknown is `THEMES[1]` (Kanagawa Dragon). · src: `S`, `curTheme`
- [ ] TOK-10 · **Light theme exists.** Appearance is System, Light or Dark. System follows `prefers-color-scheme` and re-applies live when the OS changes (with the theme crossfade). A `data-theme` attribute on `<html>` overrides the system value. · src: `isDark`, `sysDark`, the matchMedia listener
- [ ] TOK-11 · Theme change crossfade: the `.theming` class on root transitions background-color, border-color and color on **every** element over `theme 200`, lin. The class is removed after theme + 60ms. Skipped when motion is Off. · anim: theme 200 lin · src: `.theming`, `applyAll(animate)`
- [ ] TOK-12 · Theme preview hook: `preview` overrides the current theme name. It is unused in the UI, but `curTheme` honours it. · src: `preview`
- [ ] TOK-13 · 90 themes in `RAW` (dark and light flagged), 61 dark and 29 light. See DATA. · src: `RAW` l.406
- [ ] TOK-14 · Pane material **Classic** (solid `--pane`) or **Glass**:
  - panes: pane at 68 % plus `backdrop-filter: blur(26px) saturate(1.45)` and a 1px top highlight of fg at 8 %;
  - cards: 70 %, blur 24 and saturate 1.4;
  - the expander: 80 % and blur 26.

  src: `[data-material=glass] .pane/.card/#expander`
- [ ] TOK-15 · Status colour classes: `.w-ok/.w-run/.w-bad/.w-wait/.w-mute`, status dots `.sd.run/.ok/.bad/.wait` (7px circles), and verdict colours `.v-ok/.v-run/.v-mid`. · src: CSS

## MOT: motion modes
- [ ] MOT-01 · `BASE` ms: split 160, close 130, zoom 180, focus 120, tab 140, float 130, pal 100, act 200, theme 200, fast 160, view 220, expand 480, onb 520, out 200, in 520, morph 420, draw 440, stag 55. · src: `BASE` l.427
- [ ] MOT-02 · Animation style **Natural** (×1, spring easing), **Snappy** (×0.7, `cubic-bezier(.2,.8,.2,1)`) or **Off** (×0: instant, linear). Default Natural. · src: `mult`, `EASE`, `S.motion`
- [ ] MOT-03 · **Slow motion** multiplies every duration by 5. It is toggled from the palette ("Toggle Slow Motion (5×)") or in Settings. · src: `mult`, `client.slowmo`
- [ ] MOT-04 · Spring: z=0.88, w=10. Settle time T0 is found where |1−f| < 0.002. Sampled at 41 points into CSS `linear(...)`. Falls back to Snappy if `linear()` is unsupported. Prototypes implement it as a function. · src: `spring` l.430 · [SPEC-v2]
- [ ] MOT-05 · Web Animations (board FLIP, delete and incoming) read `--ease` and fall back to cubic-bezier if the browser rejects it. · src: `wapiEase`
- [ ] MOT-06 · Motion Off changes behaviour:
  - FLIP is skipped;
  - the session opens and closes instantly (no expander);
  - delete has no fall, it just removes the card and shows Undo;
  - incoming cards and undo-delete have no drop-in;
  - the focus ring jumps;
  - the terminal cursor jumps;
  - the theme crossfade is skipped.

  src: `mult()` checks
- [ ] MOT-07 · `prefers-reduced-motion: reduce` sets every CSS `animation` to none (cardin, drawring, float, spin and so on). The settings copy says Animation style is "Off when Reduce Motion is on". · src: `@media(prefers-reduced-motion)`
- [ ] MOT-08 · Every animation is interruptible: CSS transitions retarget from the current value, and the JS followers (ring, chart cursor, terminal cursor) are exponential. · [SPEC-v2]

## ONB: onboarding
- [ ] ONB-01 · Shown on first run (`S.onboarded` false). It replaces the app: `#app.hidden` (opacity 0, scale .985, blur 6px, no pointer). · anim: onb 520 (opacity lin, transform ease, filter lin) · src: `startOnb`, `#app.hidden`
- [ ] ONB-02 · Progress dots at the top centre (22px plus the safe-area inset): 6px dots at 20 % opacity. The current dot widens to 20px at 70 %. Past dots are 45 %. · anim: width and opacity over in 520 ease · src: `.odots`, `renderDots`
- [ ] ONB-03 · "Skip" at the top right (12px, mute; hover h8 and fg) finishes onboarding at once. · src: `.skipall`, `finishOnb`
- [ ] ONB-04 · Content is centred, max 760px. The shell height morphs between steps. · anim: morph 420 ease · src: `.oshell`, `go`
- [ ] ONB-05 · Enter stagger: every `[data-r]` element starts at opacity 0, translateY(14px), blur 8px and animates in with a delay of i × 55ms. · anim: in 520 ease (filter lin), stag 55 · src: `.ocard.pre`, `enter`
- [ ] ONB-06 · Exit stagger: items go to opacity 0, translateY(−10px), blur 6px with a delay of i × 22ms (stag × 0.4). The next step fills after out + n × 22ms. · anim: out 200 · src: `.ocard.out`, `go`
- [ ] ONB-07 · Step 1:
  - a 120px app icon (dynamic dark or light) floating ±4px on a 6s ease-in-out loop;
  - h1 "Welcome to Turing";
  - lead "Your research loops, judged fairly, on every machine you own. It asks you only when it matters.";
  - CTA "Get started".

  src: `STEPS[0]`, `.big-icon`, `@keyframes float`
- [ ] ONB-08 · Step 2:
  - h1 "Choose a look";
  - lead "Every Ghostty theme, by name. Click one to try it.";
  - an Appearance segment (System, Light, Dark);
  - a horizontal theme-card scroller for the active mode, centred on the selected card.

  Picking Appearance re-renders the scroller for the new mode. Clicking a card applies the theme live (crossfade). CTA "Continue". · src: `STEPS[1]`, `bindStep`, `bindThemeCards`
- [ ] ONB-09 · Step 3:
  - h1 "Which machines can it use?";
  - lead "Turing launches jobs only where you allow it.";
  - three machine cards (34px icon tile, name, sub, segment Off/Ask/Allowed):
    - cthulhu "This machine · RTX Spark" (Ask);
    - rosie "Slurm cluster · over SSH" (Off);
    - nyarlathotep "MacBook · over Tailscale" (Off);
  - footer "✓ Found 38 runs in ~/research-results".

  src: `STEPS[2]`, `.ocardm`
- [ ] ONB-10 · Machine checks: when a machine is not Off, a row "Connected · GPU · Python env" shows spinners (10px ring, 0.8s spin). Each turns into an ok-coloured check with a drawn stroke (dashoffset 24 to 0) one after another. Interval max(220, in × 0.8) ms. Cthulhu's checks start automatically after `in`. Setting Off hides the row. Switching back replays the checks. · anim: in 520 ease for the stroke, fast for colour · src: `checkSeq`, `.chk`, `.sp`
- [ ] ONB-11 · Step 4:
  - h1 "Answer from your phone";
  - lead "Scan to pair. Questions arrive with buttons, so one tap approves a batch.";
  - a 170px white rounded QR (radius 18): seeded dots, three rounded finder squares and the aurora icon in the middle;
  - a per-step "Skip" button next to Continue.

  src: `STEPS[3]`, `qr()`, `.qr`
- [ ] ONB-12 · Step 5:
  - h1 "Let agents drive it";
  - lead "Claude Code, Codex, pi, opencode and Antigravity get the Turing skill and tools, so they can run loops and pull data the same way you do.";
  - card "Turing skill / For every agent CLI it finds" with an **Install** button;
  - a line "Press ⌃⌘C anywhere to open your default agent beside your work.";
  - CTA "Open Turing" and a per-step Skip.

  Install: the button disables and reads "Installing…", then one check per agent CLI runs in sequence, then the button reads "Installed". · src: `STEPS[4]`, `bindStep` `#inst`
- [ ] ONB-13 · CTA row: "Back" (text button, mute; hidden on step 1), the primary button (`.btn.pri`: fg background, bg text, 36px tall, radius 11) and "Skip" on steps 4 and 5. CTA labels: Get started, Continue, Continue, Continue, Open Turing. · src: `fillStep`, `CTA`
- [ ] ONB-14 · Keys: Enter goes to the next step (unless typing in an input), Esc goes back. All other app keys are blocked while onboarding shows. · keys: Enter, Esc · src: keydown l.884
- [ ] ONB-15 · Finish: items leave (out stagger), then the onboarding fades and blurs (opacity 0, blur 8px over onb 520), the app un-hides (onb 520) and `S.onboarded` is saved. Replay from the palette with "Replay Onboarding…" (`client.onboarding`), which also closes the palette and settings. · anim: onb 520 · src: `finishOnb`, `startOnb`, `#onb.gone`
- [ ] ONB-16 · The focus ring is hidden while onboarding shows. · src: `tickRing`

## TOP: top bar
- [ ] TOP-01 · 46px bar, padding 0 12 0 14, gap 10. Left to right: view segment, breadcrumb, spacer, "Reconnecting…" pill (hidden), palette button, gear. · src: `.top`, markup l.372 · [SPEC-v2]
- [ ] TOP-02 · View segment: an h6 track (radius 9, padding 2) holding "Panes" and "Agents" plus a blue badge, each 26px tall with radius 7. The text is mute, and fg when on. · src: `.vseg` · [SPEC-v2]
- [ ] TOP-03 · The segment thumb (pane fill, 1px line ring, small shadow) **slides** left and width to the active button. · anim: fast 160 ease · src: `.vseg .thumb`, `placeThumb`
- [ ] TOP-04 · Agents badge: wait-blue pill with bg-coloured text (10.5px, 600 weight) showing the **Needs you** count. Hidden when the count is 0. Updates on every board render. · src: `.badge`, `renderBoard`
- [ ] TOP-05 · In the session view the segment keeps **Agents** lit. · src: `setView`
- [ ] TOP-06 · Clicking Agents while in a session closes it with the animation. Clicking Panes while in a session closes it quietly, then switches. · src: `#vseg` handler
- [ ] TOP-07 · Breadcrumb: in the session view, "› <loop name>" (chevron 12, name in fg 500) fades and slides in from translateX(−6px). It is hidden otherwise. · anim: fast 160 ease · src: `.crumb`, `setView`
- [ ] TOP-08 · Palette button `.kbtn`: 28px, h6 fill, search icon plus "⌘K" in mono 11px at 65 % opacity. Hover: fg and h8. Opens the root palette. · keys: Mod+K · src: `#palbtn` · [SPEC-v2]
- [ ] TOP-09 · Gear `.ib`: 30×30, mute; hover h8 and fg. Tooltip "Settings ⌘,". Opens settings. · keys: Mod+, · src: `#setbtn` · [SPEC-v2]

## MBR: machine bar
- [ ] MBR-01 · Items: "All" (grid icon), a 1px separator, then one item per machine (icon 18, name, mono metric, 6px ok health dot), then "+" at the end. · src: `renderMbar` · [SPEC-v2]
- [ ] MBR-02 · Position is set by `S.mbar`: **left** (default), right, top, bottom or off. Left and right: a 68px column; items 60×64, stacked, 10.5px text, names capped at 54px, the dot at the top-right corner (8, 9), the + pinned at the bottom (40px). Top and bottom: a 42px row; items 34px with padding 0 12, 12.5px text; vertical separator; + pushed right. · src: `#views[data-mbar=…]` rules
- [ ] MBR-03 · Content insets by position: sections and board get `left: 88px` (left), `right: 88px` (right), `top: 52px` (top) or `bottom: 62px` (bottom). The insets animate when the bar moves. · anim: split 160 ease · src: `.sections`, `.board` transitions
- [ ] MBR-04 · The selected item has a soft fill (pane 80 % / bg, radius 10) that **slides** to the new item's rect. · anim: **fast 160** ease (SPEC-v2 says focus 120; the mockup uses `--t-fast`) · src: `.mbar .mt`, `placeMthumb` · [SPEC-v2]
- [ ] MBR-05 · Item text is mute, and fg on hover or when selected. The metric is mono 10.5 mute. · anim: fast colour · src: `.mbar .mi`
- [ ] MBR-06 · Metric is the machine's first metric: `77%` style for %, otherwise the value plus unit (`27/32`). It updates every second. · src: `mval`, 1s interval
- [ ] MBR-07 · Tooltips: "All machines ⌃1"; per machine "<name> · <sub> · <RTT> ⌃N" (for example "cthulhu · RTX Spark · 128 GB · 9 ms"); + is "Add a machine". · src: `renderMbar` data-tip
- [ ] MBR-08 · Picking a machine:
  - sections for other machines get `.hid` (flex-grow to 0, opacity to 0, margin-right −10px, no pointer);
  - picking All restores them;
  - the board filters to that machine (FLIP);
  - focus goes to the first pane of the first shown section after split 160.

  · keys: ⌃1..⌃9 (real Ctrl, no Shift, Alt or Meta; ignored while the palette or onboarding is open) · anim: split 160 ease (flex), close 130 (opacity) · src: `focusMachine`, `.section.hid` · [SPEC-v2]
- [ ] MBR-09 · Picking a machine that has no section creates one (column [Health, btop]) that grows in from flex 0. · src: `focusMachine`
- [ ] MBR-10 · Picking a machine while in a session closes the session quietly. · src: `focusMachine`
- [ ] MBR-11 · + opens the machine menu (machines plus "Add machine…"). Picking one focuses it. · src: `.madd`
- [ ] MBR-12 · Hidden in the session view (`#views.insess .mbar` opacity 0, no pointer). · anim: view 220 lin · src: `.mbar`, `setView`
- [ ] MBR-13 · Move the bar from the palette ("Move Machine Bar…" with Left, Top, Bottom, Right, Hidden) or Settings › Interface. · src: `client.machine_bar`
- [ ] MBR-14 · Window resize re-places the slider. · src: resize listener

## SEC: sections and the split tree
- [ ] SEC-01 · Sections sit side by side with 10px gaps, inset 0 10 10 (plus the machine-bar inset). Flex-grow: cthulhu 1.15, rosie 1, nyarlathotep 0.9. · src: init l.614 to 616 · [SPEC-v2]
- [ ] SEC-02 · Initial trees:
  - cthulhu: column [Health 1, Runs 1.25];
  - rosie: column [Health 1, btop 1];
  - nyarlathotep: [Terminal].

  SPEC-v2 says Runs 1.1; the mockup says 1.25. · src: l.614 to 616 · [SPEC-v2]
- [ ] SEC-03 · Header `.mhead` (34px): chip button (icon, name, 7px ok dot with a 3px halo of ok at 18 %, 12px chevron; hover h8), then a mute 12px mono metric "GPU 78%" that updates every second. · src: `renderHead` · [SPEC-v2]
- [ ] SEC-04 · Header actions appear on section hover: "+" (tooltip "Add pane ⌘D", splits the first pane right with a Terminal) and "×" (tooltip "Close section"). 26px, radius 7. · anim: opacity 90ms · src: `.mhead .acts`
- [ ] SEC-05 · Close section: shrinks to flex 0 and fades, then is removed and focus moves to the first pane. Blocked with the notice "Keep at least one section" if it is the last. · anim: split 160 ease, close 130 opacity · src: `[data-s=close]`
- [ ] SEC-06 · Chip menu: every machine (icon, name, sub, ok dot), a separator, "Add machine…" ("SSH or Tailscale, with launch permission"), then "Change icon…" ("For <machine>"). · src: `renderHead`, `machineItems` · [SPEC-v2]
- [ ] SEC-07 · Switching a section's machine:
  - the area fades to 25 % opacity;
  - after fast 160 every pane takes the new machine and terminals reboot with the new prompt;
  - the header re-renders and the area fades back in;
  - notice "<icon> Section now shows <m> · section.set_machine";
  - picking the same machine does nothing.

  · anim: fast 160 · src: `setMachine` · [SPEC-v2]
- [ ] SEC-08 · Add-section column: 36px wide, dashed line border, radius 12, top margin 34 (lines up with the areas), + icon, tooltip "Add a machine section". Hover h6 and fg. Opens the machine menu. Picking one adds a section (column [Health, Terminal]) that grows in from flex 0 and focuses its first pane. · anim: split 160 ease · src: `#addsec`, `.addsec` · [SPEC-v2]
- [ ] SEC-09 · Split tree: nested `.split.row` / `.split.col` flex boxes with an optional size list `s` (flex-grow). · src: `build`
- [ ] SEC-10 · Divider: 8px. The cursor is `col-resize` in rows and `row-resize` in columns. On hover a 2×28px (or 28×2) line-coloured handle appears with radius 1. · anim: 90ms background · src: `.dv` · [SPEC-v2]
- [ ] SEC-11 · Dragging a divider resizes live and clamps each side to 12 to 88 % of the pair. `body.dragging` turns off all split and pane transitions while dragging. · src: `divider` · [SPEC-v2]
- [ ] SEC-12 · Areas have no padding. Panes are separated only by the 8px dividers. · src: `.area`, `.split`

## PAN: panes (all kinds)
- [ ] PAN-01 · Pane: pane fill, radius 12, 1px inset `line` ring, clipped. · src: `.pane` · [SPEC-v2]
- [ ] PAN-02 · Title bar 32px: 14px kind icon plus title (12px 500; mute, fg when focused; ellipsis). · src: `.pb` · [SPEC-v2]
- [ ] PAN-03 · Titles: "Health", "btop", "Terminal" (or the agent name, such as "Claude Code"), "Runs", "<arm>-s<seed>" for Chart (such as "carry2x-s1"), "State", "Batch b03". Chart titles follow the Runs selection live. · src: `KIND`, `dirtyAll`
- [ ] PAN-04 · Kind icons: health gauge, btop term, term term, runs list, chart chart, state pulse, batch grid. · src: `KIND`
- [ ] PAN-05 · Hover tools on the right (24×22, radius 6, hover h8 and fg):
  - Health has "Open btop on this machine" first; btop has "Back to Health" first;
  - then every pane has "Split right ⌘D", "Split down ⇧⌘D", "Zoom ⇧⌘↩" and "Close ⌘W".

  · anim: opacity 90ms lin · src: `makePane` · [SPEC-v2]
- [ ] PAN-06 · A pointerdown anywhere on a pane focuses it. · src: `makePane` · [SPEC-v2]
- [ ] PAN-07 · Focused pane: a 1.5px `focus` stroke ring with radius 12, drawn as an overlay SVG (`#ring`) that follows the pane's rect. · src: `#ring`, `tickRing` · [SPEC-v2]
- [ ] PAN-08 · Focus ring modes (Settings › Focus highlight):
  - **Glide** (default): the ring follows exponentially with tau = focus/2.4 ms;
  - **Draw**: the ring jumps, then its stroke draws on (dashoffset 100 to 0) over draw 440 ease;
  - **Fade**: jumps and fades in over focus 120 lin;
  - **Instant**: jumps.

  src: `setFocus`, `tickRing`, `@keyframes drawring/fadein`
- [ ] PAN-09 · The ring jumps (no glide) on view change, tab change, quiet focus, onboarding end and when hidden. It hides (opacity) when the focused pane is not visible, during the card expand, or during onboarding. · anim: fast opacity · src: `ringJump`, `tickRing`
- [ ] PAN-10 · Unfocused panes: every child at opacity `var(--inactive)` and the fill mixed 70 % pane / 30 % bg. Inactive levels: **Strong .5 (default)**, Light .7, None 1. SPEC-v2's 70/30 fill matches. · anim: focus 120 lin · src: `.pane:not(.focused)`, `S.inactive` · [SPEC-v2]
- [ ] PAN-11 · Split right / down: the old pane is wrapped in a new split with the same flex. The new pane starts at flex .0001 and opacity 0, then grows to 1 and fades in. Focus moves to the new pane. It inherits machine and session. · keys: Mod+D, Mod+Shift+D · anim: split 160 ease (flex), close 130 lin (opacity) · src: `split`, `.pane.entering` · [SPEC-v2]
- [ ] PAN-12 · What a split creates:
  - keyboard Mod+D makes a **Chart** and Mod+Shift+D a **Terminal**;
  - the pane-tool split-right makes **Runs** on a Health pane and **Chart** otherwise;
  - pane-tool split-down makes a **Terminal**.

  src: `makePane` handler, keydown
- [ ] PAN-13 · Close:
  - the pane gets `.closing` (opacity 0, scale .97);
  - flex goes to 0;
  - the divider's flex-basis collapses to 0 over close;
  - focus moves quietly to the sibling;
  - after close + 20ms the sibling replaces the split;
  - notice "Closed <title>" with an "Undo ⇧⌘T" button.

  · keys: Mod+W · anim: close 130 (opacity lin, transform ease), split 160 (flex) · src: `closePane` · [SPEC-v2]
- [ ] PAN-14 · The last pane in an area cannot close. Notice: "This is the last pane here". · src: `closePane` · [SPEC-v2]
- [ ] PAN-15 · Undo close works within 60 s, as a stack. It re-splits next to the old sibling (or the focused pane) in the same direction, and restores the kind, machine, terminal lines, agent and prompt. · keys: Mod+Shift+T, or the Undo button · src: `undoClose` · [SPEC-v2]
- [ ] PAN-16 · Zoom:
  - a hidden placeholder keeps the slot;
  - the pane moves to absolute position in its area at its old rect, then animates left, top, width and height to the whole area;
  - the other panes fade to 0.

  Closing a zoomed pane unzooms it first, instantly. · keys: Mod+Shift+Enter, the zoom tool · anim: zoom 180 ease (rect), zoom 180 lin (others' opacity) · src: `toggleZoom`, `.pane.zoomed`, `.area.has-zoom` · [SPEC-v2]
- [ ] PAN-17 · Unzoom animates back to the placeholder's rect, then re-inserts the pane after zoom + 20. Esc unzooms (after closing quick look first). Switching workspace tabs or closing the session unzooms instantly. · keys: Esc, Mod+Shift+Enter · src: `unzoom`, `unzoomNow` · [SPEC-v2]
- [ ] PAN-18 · Focus move: picks the nearest visible pane whose centre is more than 4px in that direction. Score = distance along the axis + 2 × the cross-axis offset. · keys: Mod+←→↑↓ · src: `focusDir` · [SPEC-v2]
- [ ] PAN-19 · Health ⇄ btop morph: the body fades out, the kind swaps (title icon and tool button icon and tip swap too), then it fades back in. A terminal command `btop` also morphs the terminal into btop. · anim: fast 160 · src: `morphPane` · [SPEC-v2]
- [ ] PAN-20 · Entering stagger (session open): each pane starts at opacity 0, translateY(10px), blur 6px, then animates in with a delay of i × 55ms. **The mockup staggers only when a session opens**; SPEC-v2 also asks for it on entering the Panes view. · anim: in 520 (opacity and transform ease, filter lin), stag 55 · src: `stagger`, `.pane.stag` · [SPEC-v2]
- [ ] PAN-21 · Empty state style: centred, mute, 16px padding. · src: `.empty`

## HLT: Health pane
- [ ] HLT-01 · Layout: a 104px **hero ring** on the left (r 49, stroke 7, line-coloured track, round-capped arc from 12 o'clock filled by value/max). In the middle: the value in mono 26/600 with a small unit, and the label (11.5 mute). · src: `drawHealth`, `.hero` · [SPEC-v2]
- [ ] HLT-02 · Rows on the right, gap 10. Each row:
  - a label (12.5/500) and a description from the metric's function (11.5 mute, ellipsis);
  - a 24px sparkline of 30-point history in `c3` with a 12 % fill;
  - the value in mono 15/500 with an 11px mute unit;
  - a 3px meter across the full width.

  The first metric's row is hidden while the hero shows. · src: `.hrow`, `.hrow.h0` · [SPEC-v2]
- [ ] HLT-03 · Colour rule `lvl`:
  - metrics named Memory, Temp, Power or Disk use ok below 70 %, run below 90 % and bad at 90 % or more;
  - other metrics (GPU, CPU, GPUs busy, Queue, Battery) always use `c3`;
  - the hero ring uses the same rule.

  src: `lvl`, `WARN`
- [ ] HLT-04 · "TOP JOBS · SHARE OF GPU" (CPU if the hero metric is CPU): an 11px uppercase heading with 0.05em tracking and a rule after it. Rows 24px: status dot (run if share > 5 %, else ok), mono name, mute "where", a 4px share bar (c3, see TOK-08), mono %. · src: `.hnow`, `.hp`
- [ ] HLT-05 · Footer (bottom 8): an ok dot and "Healthy · <jobs> · up <uptime>". On the right in mono: "<hero label> · <hero description>", for example "GPU · RTX Spark". · src: `p.foot`
- [ ] HLT-06 · Narrow container (pane width ≤ 330px): the hero is hidden, the first row shows, and the job rows drop the "where" and bar columns. · src: `@container (max-width:330px)`
- [ ] HLT-07 · Descriptions (text matters):
  - cthulhu: "RTX Spark", "<n>% of 128 GB unified", "Peak 74 °C today" / "Running hot" (> 80), "<100−v> W under the 100 W cap";
  - rosie: "Across 8 nodes", "Next starts in about <2v> min" / "Queue empty", "Of 4 TB across nodes", "/scratch <x> of 2.5 TB";
  - nyarlathotep: "M3 Pro · 12 cores", "<n>% of 36 GB", "On power, charging", "Cool".

  src: `MACH`
- [ ] HLT-08 · Values drift every 1 s:
  - each metric moves ±2.5 (%, °C, W) or ±1 (others), with a minimum of 1 and a maximum of 99 % or the metric's max;
  - history shifts by one;
  - job shares above 5 drift ±2, clamped 5 to 99.

  src: 1s interval · [SPEC-v2]

## RUN: Runs pane
- [ ] RUN-01 · Rows of 30px in a grid of 14px status dot / name / 64px progress / 46px value, gap 10, radius 7. Hover h6, selected h11. · src: `.rr` · [SPEC-v2]
- [ ] RUN-02 · Progress is a 3px h8 track with an fg fill at 55 % opacity. The value is mono 12 mute, right-aligned, 3 decimals. · src: `.rr .pg`, `.val`
- [ ] RUN-03 · Data:
  - cthulhu: 3 arms × 5 seeds (`control-s1`…`carry4x-s5`), status run while the arm is unfinished (carry4x), ok otherwise; progress len/200; value = the mean of the last 10 steps;
  - rosie: 6 fixed `tok-*` rows;
  - others: empty.

  Session Runs panes always show cthulhu. · src: `machineRuns`, `drawRuns` · [SPEC-v2]
- [ ] RUN-04 · Empty state: "No runs on <machine>". · src: `drawRuns` · [SPEC-v2]
- [ ] RUN-05 · Clicking a cthulhu row selects that seed, and that arm unless the row is control (control keeps the current compared arm). Every chart and pane title follows. Rosie rows are not clickable. · src: `drawRuns` handler · [SPEC-v2]
- [ ] RUN-06 · Live: carry4x grows one step every 700ms until 200. Runs, Chart, State and Batch redraw. · src: 700ms interval

## CHT: Chart pane
- [ ] CHT-01 · Canvas at device pixel ratio. Margins: left 44, right 14, top 28, bottom 22. Nothing is drawn below 60×60. · src: `drawChart`, `setup` · [SPEC-v2]
- [ ] CHT-02 · Two arms: control and the compared arm (`ctx.arm`, default carry2x). Per arm: a min-max band across 5 seeds at 12 % alpha and a 2px mean line. **SPEC-v2 changes:** a 16 % band, a 7px glow at 10 %, colours `#7fb4ca` and `#e6c384`. The mockup colours are control `c1`, other `c2`. · src: `drawChart` · [SPEC-v2]
- [ ] CHT-03 · Y range eases toward data min −0.01 / max +0.01 by 25 % per frame (smooth rescale when the arm changes). · src: `p.ymin/ymax`
- [ ] CHT-04 · Four horizontal grid lines (line colour, 1px, half-pixel aligned). Y labels in mono 11 mute with 2 decimals at x 6. X labels "0k", "100k", "200k" at the bottom. · src: `drawChart` · [SPEC-v2]
- [ ] CHT-05 · Arm name in Inter 500 12 and the arm colour, at the end of each mean line. It flips to the left and up 8px if it would overflow. · src: `drawChart` · [SPEC-v2]
- [ ] CHT-06 · Crosshair: a vertical line at 40 % fg at the cursor step. At each line a 3.5px dot in the arm colour with a 2px pane-coloured ring. Arms that are shorter than the step get no dot. · src: `drawChart` · [SPEC-v2]
- [ ] CHT-07 · Readout at the top left (y 16): "<step>k" in mono 12 mute, then "Δ +0.000" in fg at +48px (Δ = arm mean − control mean, signed with a real minus "−"). · src: `drawChart`, `f3` · [SPEC-v2]
- [ ] CHT-08 · Hover sets a **shared** step (`ctx.stepT`), so all charts move together. Each chart's cursor eases toward it with k = 1 − exp(−dt / (focus × 0.9)). · anim: focus-based exp follow · src: chart pointermove, `frame`
- [ ] CHT-09 · Keyboard scrub: `,` / `.` move the step by −1/+1, and Shift moves by 10, when the focused pane is not a terminal. · keys: , . ⇧, ⇧. · src: keydown l.897
- [ ] CHT-10 · The carry4x line grows live (len 150 to 200). · src: 700ms interval
- [ ] CHT-11 · Pan (drag), zoom (wheel), reset (double-click) and 10M points are **SPEC-v2 additions, not in the mockup**. · [SPEC-v2]

## BTP: btop pane
- [ ] BTP-01 · Static text art in mono 12/1.35 with no wrap. Every non-ASCII glyph is wrapped in a 1ch box so box-drawing and braille align. Sized to the pane: columns = (width−24)/7.2 with a minimum of 40, rows = (height−10)/16.2 with a minimum of 14. Below 160px wide it does not draw. · src: `drawBtop`, `.term.btop i.bc` · [SPEC-v2]
- [ ] BTP-02 · Box ¹cpu (green, ansi2): a braille graph (⣀⣤⣶⣿) of the hero metric history, 2 to 5 rows, coloured by height (green, yellow, red). Title-right shows "┤1000ms├". When wider than 56 cols, a side column lists every metric: an 8-char name, a 7-cell ■ meter and the value. · src: `drawBtop` · [SPEC-v2]
- [ ] BTP-03 · Box ²mem (yellow, ansi3) on the left half: "Total: <mt> GiB", Used, Free and Disk meters with %. · src: `drawBtop` · [SPEC-v2]
- [ ] BTP-04 · Box ³net (blue, ansi4) on the right half: a 3-row braille graph of 240 random-walk samples that **scrolls** one sample per redraw (about every 1 s), plus "▼ x MiB/s ▲ y MiB/s". · src: `p.net` · [SPEC-v2]
- [ ] BTP-05 · Box ⁴proc (red, ansi1): a "Pid Program Command Cpu%" header, the machine's jobs (`python3 train.py --arm carry4x --seed 3` and so on), then tailscaled, sshd, zsh and systemd. The first row is highlighted (ansi4 at 32 %, fg). Rows above 20 % are yellow. Title-right shows "┤↑↓ select├". · src: `drawBtop` · [SPEC-v2]
- [ ] BTP-06 · Meter colours: under 50 % green, under 80 % yellow, otherwise red. Empty cells use ansi8. · src: `gc`, `meter`

## TRM: terminal and agent CLIs
- [ ] TRM-01 · Fake shell in mono 12.5/1.45, wrapping, padding 6 12, `cursor:text`. Auto-scrolls to the bottom. · src: `.term`, `renderTerm` · [SPEC-v2]
- [ ] TRM-02 · Prompt: `owen@<machine>` (ansi2), ` ~/code/world-models` (ansi4), ` ❯ ` (ansi5). · src: `PROMPT` · [SPEC-v2]
- [ ] TRM-03 · Boot lines: "<prompt>turing status", "mem-carry  b03 running · carry2x ahead" ("running" in ansi3), "gh-fine-tune  b04 waiting on you" ("waiting on you" in ansi4), then a blank line. · src: `termBoot` · [SPEC-v2]
- [ ] TRM-04 · Typing goes to the focused, visible terminal pane (not when an input has focus): printable keys append, Backspace deletes, and Enter submits. Mod-key combos are handled first. · src: `termKey`, keydown · [SPEC-v2]
- [ ] TRM-05 · Commands:
  - `clear` empties the screen;
  - `ls` prints "configs/  src/  pyproject.toml" (folders in ansi4);
  - `btop` morphs the pane into btop;
  - an agent id (`claude`, `codex`, `pi`, `opencode`, `antigravity`) boots that agent;
  - anything else prints "zsh: command not found: <cmd>" in ansi1;
  - an empty line just reprints the prompt.

  src: `termKey` · [SPEC-v2]
- [ ] TRM-06 · Agent mode: the boot prints the agent command, then "<glyph> <Name> · ~/code/world-models", "turing skill loaded · loop mem-carry · 2 items need you" and "(mockup: <Name> is not really running here)". The prompt becomes "> " (ansi8). Enter with text prints "(mockup) <Name> would answer here.". The title becomes the agent name. · src: `claudeBoot`, `termKey`
- [ ] TRM-07 · Agents (glyph and colour): Claude Code `✻` ansi3, Codex `>_` ansi6, pi `π` ansi5, opencode `◧` ansi4, Antigravity `▲` ansi2. · src: `AGENTS`
- [ ] TRM-08 · Open the default agent beside the focused pane (split right, Terminal in agent mode). Notice "<sparkle> <Name> opened beside your pane · agent.open --cli <id>". With no focused pane it switches to Panes first. · keys: ⌃Mod+C (⌃⌘C) · src: `openClaude`
- [ ] TRM-09 · "Open Agent…" picker: every agent with "runs <cmd> · <status>". The default is marked "default". · src: `agent.open.pick`
- [ ] TRM-10 · Default agent setting: palette "Change Default Agent…" or Settings › Agents. Default `claude`. · src: `client.default_agent`, `S.agent`
- [ ] TRM-11 · Switching a section's machine reboots its terminals with the new prompt (agent panes go back to a plain shell). · src: `setMachine`

## CUR: cursor behaviour
- [ ] CUR-01 · Terminal block cursor in the theme `cursor` colour with bg-coloured text. When the pane is unfocused it is hollow: transparent with a 1px inset cursor-coloured outline. · src: `.term .cur`, `.pane:not(.focused) .term .cur` · [SPEC-v2]
- [ ] CUR-02 · **Cursor animation** setting:
  - Smooth (default);
  - Smooth + trail;
  - Off.

  With animation on, the inline cursor is invisible and an overlay `.tcur` (radius 1.5, opacity .92) moves instead. · src: `.tcur`, `renderTerm`, `S.tcursor`
- [ ] CUR-03 · Smooth: a lead point follows the target with tau 26ms × mult and a tail point with tau 26ms. The drawn box is the bounding box of lead and tail, so it stretches slightly while it moves. · anim: exp follow · src: `tickCursor`
- [ ] CUR-04 · Trail: the tail tau is 95ms, so it stretches visibly along the path, at opacity .75 while moving and .92 at rest. · src: `tickCursor`
- [ ] CUR-05 · The cursor jumps (no glide) on the first render and after a theme or setting change. Motion Off means it always jumps. · src: `aimCursor`, `p.jump`, `applyAll`
- [ ] CUR-06 · The overlay cursor is also hollow when unfocused. · src: `.pane:not(.focused) .tcur`
- [ ] CUR-07 · Mouse cursors: the terminal shows text; dividers show col-resize or row-resize; cards and run rows show default; palette items show default; buttons show pointer. · src: CSS `cursor`
- [ ] CUR-08 · Cards and the board use `user-select:none`. · src: `.card`

## STA: State pane
- [ ] STA-01 · Headline (19px/1.3, 500, −0.015em, max 46ch): "carry2x is ahead of control by **+0.0xx**." The number is mono in `ok`. · src: `drawState` · [SPEC-v2]
- [ ] STA-02 · Sub-line (mute): "carry4x is N% done, about M min left." (M = (200 − len) × 0.7), or once finished "All arms finished. The verdict is ready to review." · src: `drawState` · [SPEC-v2]
- [ ] STA-03 · Ask box on the right (width min(300px, 40 %), radius 12, 1px border of wait 45 % / line): blue msg icon, "Batch cap reached. Continue?", then the buttons **Continue** (blue) and **Stop here**. It shows while session `mem` has `ask`. · src: `.state .need` · [SPEC-v2]
- [ ] STA-04 · Clicking either button clears the ask, re-renders the board and shows the notice "✓ <Continue|Stop here> · loop.escalation.answer". The click does not focus the pane. · src: `drawState` handler · [SPEC-v2]

## BAT: Batch pane
- [ ] BAT-01 · Top axis: a 72px / track / 96px grid. Mono 11 labels "-0.04", "0.00", "+0.04", "+0.08". The first label is left-aligned, the last right-aligned, the rest centred. · src: `drawBatch`, `.axis` · [SPEC-v2]
- [ ] BAT-02 · One row per arm (carry2x, carry4x): the name (500 weight), then a 30px track holding:
  - a line-coloured zero line;
  - a dashed `c2` MDE line at +0.02;
  - a CI bar (6px, fg at 16 %);
  - a 7px `c2` dot at 85 % for each seed;
  - a 3×16 fg mean tick.

  src: `.track` · [SPEC-v2]
- [ ] BAT-03 · Verdict chip text and colour:
  - "Running" (run colour) while the arm is unfinished;
  - otherwise "Better" (ok) if lo > 0;
  - otherwise "No real gain" (mute) if hi < MDE;
  - otherwise "Not sure yet" (mute).

  Uses `stats()`: the 95 % t-interval with 2.776 × sd / √5. · src: `stats` · [SPEC-v2]
- [ ] BAT-04 · Caption: "Difference from control, each dot one seed. Dashed line: smallest gain worth having." · src: `drawBatch` · [SPEC-v2]
- [ ] BAT-05 · Seed dots animate `left` when values change. · anim: split 160 ease · src: `.track .sdot`

## BRD: Agents board
- [ ] BRD-01 · Grid of three equal columns plus a 220px **Settled** column, gap 10, inset 0 10 10 (plus the machine-bar inset). · src: `.board` · [SPEC-v2]
- [ ] BRD-02 · Columns: Working, Needs you, Review, Settled. Header 34px: name (12/500 mute), a 1px rule at 70 %, then the count (tabular). · src: `COLS`, `.colm .ch` · [SPEC-v2]
- [ ] BRD-03 · Cards: pane fill, radius 12, 1px ring, padding 12 12 10, gap 8, column scrolls. Hover: ring at fg 22 % and the shadow 0 6 20 at 12 %. · anim: 140ms transform, shadow, opacity · src: `.card` · [SPEC-v2]
- [ ] BRD-04 · Card enter animation on render: from opacity 0 and translateY(6px). It is suppressed on quiet re-renders (`.noanim`). · anim: act 200 ease · src: `@keyframes cardin`
- [ ] BRD-05 · Card top row (12px mute), left to right:
  - the status icon:
    - Working: three 3px dots stepping every 320ms in run colour;
    - Needs you: wait-blue shield if it has a gate, else a msg icon;
    - Review: ok done-circle;
    - Settled: mute check;
  - the loop name;
  - an agent chip (10.5px, h6, radius 5, such as "Claude Code");
  - the time ("2m");
  - × delete on hover. On hover the time hides and the delete button shows (20px, hover bad colour), with tooltip "Delete".

  src: `cardHTML`, `.dots`, `.cdel`
- [ ] BRD-06 · Question: 13.5/500, clamped to 2 lines. · src: `.card .q`
- [ ] BRD-07 · A 30px sparkline with a 12 % fill: wait colour in Needs you, ok in Review, c2 otherwise. The `mem` card's spark is **live** (carry2x seed 1, every 10th step, growing with carry4x). · src: `cardHTML`
- [ ] BRD-08 · Footer: machine icon and name (fg 80 %) · state text (ellipsis). · src: `.card .ft`
- [ ] BRD-09 · Gate box (Needs you): a top border, the question (12.5px), then **Approve** (blue) and **Deny**. · src: `.card .ask` · [SPEC-v2]
- [ ] BRD-10 · Unread: a 4px ok dot at left 5, top 16. It clears when the session opens. · src: `.card.unread`, `openSession`
- [ ] BRD-11 · Settled cards are compact (padding 8 10, opacity .75, 1 on hover): top row plus a 1-line 12.5px question, no spark or footer. · src: `.colm.settled .card`
- [ ] BRD-12 · Approve / Deny:
  - both buttons disable;
  - the clicked one turns ok-filled and reads "✓ Approved" or "✓ Denied";
  - after fast + 180ms the card FLIP-moves to the **top of Working** with state "Approved · agent is on it" or "Denied · agent will propose another plan";
  - notice "✓ Approved · loop.gate.approve" (or deny).

  · anim: fast 160 then FLIP (BRD-14) · src: `bindCard` · [SPEC-v2]
- [ ] BRD-13 · The badge count drops at once after approve or deny. · src: `renderBoard`
- [ ] BRD-14 · FLIP for board changes: cards that moved slide from their old rect over expand 480 ease. The **moved card** arcs over expand × 1.3:
  - at 45 % it is at translate(dx × .45, dy × .45 − 26px), scale 1.04, rotate ±1.5° (sign follows dx), shadow 0 22 50 at 35 %;
  - then it lands;
  - its height morphs if the size changed;
  - it is raised (z 5) while flying.

  New cards fade from translateY(8px) scale .98 over expand × 0.8. Columns allow overflow while flipping. · src: `flipBoard` · [SPEC-v2]
- [ ] BRD-15 · Drag:
  - it starts after 5px of movement;
  - a dashed placeholder of the card's height is left behind;
  - the card lifts (fixed position, rotate 1.2°, scale 1.02, shadow 0 18 40 at 30 %, z 30, no pointer) and follows the pointer;
  - the column under the pointer highlights (cards area h4; the placeholder's border goes to fg 45 % with h4 fill);
  - the placeholder moves to the slot by card midpoints;
  - empty-state boxes are removed while hovering.

  src: `bindCard` mv, `.card.lift`, `.ph`, `.colm.target` · [SPEC-v2]
- [ ] BRD-16 · Drop: the card glides to the placeholder (left, top and transform over fast 160 ease), then the board re-renders quietly in the dropped order. Dropping outside any column returns the card to its own column. · anim: fast 160 · src: `bindCard` up
- [ ] BRD-17 · Dropping into Settled from another column shows the notice `Settled “<first 40 chars>”` with an "Undo ⌘Z" button that FLIPs the card back. **⌘Z is shown but not bound to a key in the mockup.** · src: `bindCard` up
- [ ] BRD-18 · A click without a drag opens the session view for that card (see SES). · src: `bindCard` up · [SPEC-v2]
- [ ] BRD-19 · Delete:
  - a ghost copy of the card is fixed in place and the real card is hidden;
  - the ghost bounces up (translateY −24px, scale 1.03, rotate −dir × 2° at 20 %, easing `cubic-bezier(.2,.9,.3,1)`), then falls off the bottom of the window with a random sideways drift (20 to 70px) and rotation (10 to 22°), easing `cubic-bezier(.5,0,1,.5)`;
  - the opacity holds until 70 %, then fades;
  - the other cards FLIP-close the gap at 24 %.

  · anim: expand × 2.2 = 1056 ms · src: `deleteCard` · [SPEC-v2]
- [ ] BRD-20 · Delete undo: notice (5 s) `Deleted “<first 36>” · loop.delete` with "Undo". Undo re-inserts the card at its old index (FLIP) and drops it in from translateY(−48px) scale .96. With motion Off, delete is instant and still offers Undo. · anim: expand 480 · src: `deleteCard` · [SPEC-v2]
- [ ] BRD-21 · Delete is also in the palette: "Delete Agent Session…" picker (`loop.delete`). It switches to the board first. · src: `ACTS`
- [ ] BRD-22 · Incoming questions:
  - every 14 s, if fewer than 4 cards are in Needs you and nothing is being dragged or expanded, the next `INCOMING` card is inserted at the top of Needs you, marked unread;
  - it drops in from translateY(−28px), scale .97, blur 4px;
  - notice "<shield> Needs you · <question>";
  - four incoming cards in total.

  · anim: expand 480 ease · src: `INCOMING` interval
- [ ] BRD-23 · Empty states (dashed line box, 22px padding, 12px mute):
  - "All clear. Agents ask here when they need you." in Needs you;
  - "Nothing here" in the other columns;
  - "Nothing on <machine>" when filtered by the machine bar.

  src: `renderBoard`, `.colm .cards>.empty`
- [ ] BRD-24 · The machine-bar filter shows only cards for that machine, with a FLIP. · src: `renderBoard`, `focusMachine`
- [ ] BRD-25 · The live `mem` card state reads "b03 · <len>/200k · carry2x ahead", then "b03 finished · verdict ready". The card re-renders in place every 5 steps (no enter animation), only while the board is visible and idle. · src: `renderBoardSoft`
- [ ] BRD-26 · Agent per card: mem Claude Code, gh opencode, nan Claude Code, exam pi, b02 Claude Code, oom Codex, exam2 pi, disk Antigravity, all others Codex. · src: `AGOF`

## SES: session view and workspace tabs
- [ ] SES-01 · Open:
  - a fixed `#expander` (pane fill, radius 12, shadow 0 20 60 at 25 %) holding a copy of the card starts at the card's rect;
  - it grows to the session area (inset 10px sides, 10px bottom) over expand 480 ease;
  - the copy's contents fade out over fast 160 while it grows, and the copy keeps the card width (`--cw`) so text does not reflow;
  - the card's slot stays empty (hidden).

  src: `openSession`, `#expander` · [SPEC-v2]
- [ ] SES-02 · The board view turns off at once. At 55 % of expand the session view turns on and its panes **stagger** in (PAN-20). At 100 % the expander fades over fast 160 and the card reappears on the board. · src: `openSession` · [SPEC-v2]
- [ ] SES-03 · Opening marks the session read and sets the breadcrumb to "› <loop>". The machine bar fades out. With motion Off the view switches instantly. · src: `openSession`, `setView`
- [ ] SES-04 · Close with Esc or the `‹` back button (tooltip "Back to agents Esc"):
  - the board renders and the card is hidden;
  - the expander starts at the session rect with its copy invisible and shrinks to the card's current rect over expand 480;
  - the copy fades back in from 45 %;
  - at 100 % the card shows and the expander fades out.

  · keys: Esc · src: `closeSession` · [SPEC-v2]
- [ ] SES-05 · A quiet close (switching to Panes, the machine bar, palette actions) goes straight to the board with no expander. · src: `closeSession(true)`
- [ ] SES-06 · Workspace bar `.wbar`, 38px: back button, then tabs **Overview** (pulse icon), **Batch** (grid) and **Runs** (list). Tabs are 28px, radius 8, mute; hover h8 and fg; on h11 and fg. · src: `renderWbar`, `.wtab` · [SPEC-v2]
- [ ] SES-07 · Switching tabs: the old area slides 20px the opposite way and fades, and the new one slides in from 20px and fades in. Focus goes to the tab's last focused pane. A zoom unzooms instantly. · keys: Mod+Shift+[ / Mod+Shift+]; **also Mod+1/2/3 go to tab 1/2/3 while in a session** · anim: tab 140 (opacity lin, transform ease) · src: `goW` · [SPEC-v2]
- [ ] SES-08 · Layouts, which are full split trees with split, close, zoom and focus working inside:
  - Overview: column [State .42, row [Chart 1.7, Runs 1]];
  - Batch: row [Batch 1.25, Chart 1];
  - Runs: row [Runs **1, 1.5**, column [Chart 1.7, Terminal 1]].

  SPEC-v2 omits Runs' 1.5. · src: `WTABS` · [SPEC-v2]
- [ ] SES-09 · Every session uses the same three workspaces (the mockup does not swap data per card). Runs and Chart show the cthulhu run. The session terminal is on cthulhu. · src: `WTABS` build · [SPEC-v2]
- [ ] SES-10 · Opening from the palette: the `~` items (non-settled sessions, sub "agent · <loop>") switch to the board and then open with the expand. · keys: Mod+P opens the palette with the `~` filter · src: `ACTS ~` · [SPEC-v2]
- [ ] SES-11 · View crossfade between Panes, Agents and Session: the old view fades out and the new one fades in from scale .985 to 1. SPEC-v2 says "small slide"; the mockup uses scale. · keys: Mod+1 Panes, Mod+2 Agents (outside a session) · anim: view 220 (opacity lin, transform ease) · src: `.view`, `setView` · [SPEC-v2]
- [ ] SES-12 · Re-entering the session view refocuses the active tab's last focused pane, and the Panes view refocuses its last focused pane. · src: `setView`

## PAL: palette and pickers
- [ ] PAL-01 · Scrim: fixed, full window, content 14vh from the top, fades. The panel (600px max, `side` at 90 % plus blur 30 and saturate 1.5, 1px line border, radius 14, shadow 0 20 60 at 35 %) goes from translateY(4px) scale .995 to none. · keys: Mod+K · anim: pal 100 (scrim lin, panel ease) · src: `.scrim`, `.pal` · [SPEC-v2]
- [ ] PAL-02 · Optional title line (12px mute) for pickers, then a 15px input with no border except a bottom line. Placeholder "Search actions, ~agents, @machines, settings". · src: `openRoot`
- [ ] PAL-03 · List max min(380px, 50vh), scrolls. Items: 16px icon / title (fg) / sub (11.5) / detail (mono 11, right, spanning 2 rows). Text is mute. The selected item is h11. · src: `.it`
- [ ] PAL-04 · Sub shows the API name in mono (such as `pane.split.right`), or "agent · <loop>" / "machine · <sub>". Detail shows the shortcut (⌘D and so on). · src: `openRoot`
- [ ] PAL-05 · Footer: "↑↓ move", "↩ run" and, right-aligned, "Mockup: press ⌥ where the app uses ⌘". The prototypes should show the real platform hint instead. · src: markup l.390
- [ ] PAL-06 · Fuzzy match: in-order characters, consecutive matches score 3, others 1. Results are sorted by score, capped at 50. "No match" when empty. · src: `fuzzy`, `palRender`
- [ ] PAL-07 · Prefixes: `>` actions only, `@` machines, `~` agent sessions. The rest of the query is fuzzy-matched. · src: `openRoot`
- [ ] PAL-08 · Keys: ↑/↓ or ⌃P/⌃N move the selection (scrolls into view), Enter runs, Esc closes. Hovering an item selects it, pointerdown runs it, and clicking the scrim closes. Typing resets the selection to the first item. · src: keydown l.883, `palRender` · [SPEC-v2]
- [ ] PAL-09 · Mod+P opens the palette pre-filled with "~" (agents). Mod+Shift+P opens it with no prefix. · keys: Mod+P, Mod+Shift+P · src: keydown
- [ ] PAL-10 · Action list (all must exist, with icons and shortcuts):

  | Action | Shortcut | API name |
  |---|---|---|
  | New Pane… | ⌘N | `pane.new` |
  | New Pane Below… | ⇧⌘N | `pane.new.down` |
  | Split Right | ⌘D | `pane.split.right` |
  | Split Down | ⇧⌘D | `pane.split.down` |
  | Zoom Pane | ⇧⌘↩ | `pane.zoom` |
  | Close Pane | ⌘W | `pane.close` |
  | Undo Close | ⇧⌘T | `session.undo_close` |
  | Open Default Agent | ⌃⌘C | `agent.open` |
  | Open Agent… | | `agent.open.pick` |
  | Change Default Agent… | | `client.default_agent` |
  | Switch to Machine… | ⌃1 | `machine.focus` |
  | Move Machine Bar… | | `client.machine_bar` |
  | Add Machine… | | `machine.add` |
  | Change Machine Icon… | | `machine.icon` |
  | Open Config (init.lua) | | `client.config.open` |
  | Delete Agent Session… | | `loop.delete` |
  | New Terminal | | `term.open` |
  | Open btop | | `term.btop` |
  | Open Health/Runs/Chart/Batch/State Pane (Chart's label shows the current chart title) | | `pane.open.<kind>` |
  | Add Machine Section… | | `section.add` |
  | Show Panes | ⌘1 | `client.view.panes` |
  | Show Agents | ⌘2 | `client.view.agents` |
  | Quick Look | ⌘Y | `client.quick_look` |
  | Settings… | ⌘, | `client.settings` |
  | Change Theme… | | `theme.set` |
  | Change Appearance… | | `client.appearance` |
  | Change Pane Material… | | `client.material` |
  | Change Animation Style… | | `client.motion` |
  | Change Terminal Cursor Animation… | | `client.terminal_cursor` |
  | Toggle Slow Motion (5×) | | `client.slowmo` |
  | Replay Onboarding… | | `client.onboarding` |
  | Simulate Lost Connection | | `client.reconnect_demo` |

  Then `~` sessions and `@` machines. · src: `ACTS` l.727 · [SPEC-v2]
- [ ] PAL-11 · `pickFrom` pickers (Appearance, Pane material, Animation style, Terminal cursor animation, Machine bar, Default agent): the title ends with "…", the current value has a check icon and the others an arrow. Picking applies with the theme crossfade. · src: `pickFrom`
- [ ] PAL-12 · **Ctrl+N new pane picker** ("New pane to the right…" or, with Shift, "New pane below…"; placeholder "Pane type"). The eight kinds, each with a description and a detail API name:
  - Health: "GPU, memory, temperature and power at a glance";
  - btop: "Runs btop on the machine in a terminal";
  - Terminal: "A shell on the machine";
  - Agent: "Claude Code, Codex, pi, opencode or Antigravity, pointed at the loop";
  - Runs: "Runs on the machine, with progress";
  - Chart: "The linked run against control";
  - Batch: "Each arm against control, one dot per seed";
  - State: "What is happening, in one sentence".

  keys: Mod+N, Mod+Shift+N · src: `newPanePicker`, `PKINDS`
- [ ] PAL-13 · After a kind is picked in the Panes view (except Batch, State and Chart), a second picker asks "<Kind> on which machine?". The focused section's machine is marked "this section". The pane is created in that machine's section (or retargeted to that machine) and terminals boot for it. If the focused pane is not visible, it switches to Panes first. · src: `newPanePicker`
- [ ] PAL-14 · "Switch to machine…" picker: "All machines" plus each machine with its sub. · src: `machine.focus`
- [ ] PAL-15 · `@machine` items switch to Panes and focus that machine's section. · src: `ACTS @`

## SET: settings sheet
- [ ] SET-01 · Sheet: full window, black at 22 %, fades. The window (920×640 max, 92vh, `side` fill, 1px line, radius 16, shadow 0 30 90 at 45 %) goes from scale .97 translateY(6px) to none. Esc or clicking outside closes it. · keys: Mod+, · anim: float 130 (scrim lin, window ease) · src: `.sheet`, `.swin`
- [ ] SET-02 · Left nav (220px, fg at 2 % tint, right border): a "Search Settings" field (looks only, not functional), then the pages with 24px gradient tiles (white glyph, inner highlight), in groups separated by gaps:
  - General, Machines;
  - Interface, Themes;
  - Terminal, Shortcuts, Agents, Notifications;
  - init.lua.

  Rows are 36px, radius 9; hover h6, on h11. · src: `PAGES`, `.snav`, `tile`
- [ ] SET-03 · Body: sticky 56px header with the page name (17/600). Groups have h3 15/600 titles and rounded boxes (h4 fill, line border, radius 14). Rows: title, optional 12px mute description, and a control on the right. 1px separators. · src: `.sbody`, `.shead`, `.sgrp`, `.box`, `.srow`
- [ ] SET-04 · Segmented control: h8 track, 24px buttons, the on button gets a pane fill with ring and shadow. Wraps. · src: `.seg`
- [ ] SET-05 · Toggle: 38×22. Off is h11; on is `ok` with the white knob moved 16px. · anim: fast background, fast ease knob · src: `.tog`
- [ ] SET-06 · **General** › App Icon:
  - "Dynamic": a set of light, dark and tinted 64px icons, labelled "**Converge** · Default";
  - "Alternates": Aurora, Ember, Paper.

  The selected set has a 2px side / 4px fg double ring. Choosing one changes the icon used in onboarding. Then the row "Show app icon" (Dock and menu bar / Dock only). · src: `B.general`, `icon()`
- [ ] SET-07 · **General** › Launch: "Show window on launch" (toggle, on) and "Open to: The view the app starts on" (Panes / Agents). · src: `B.general`
- [ ] SET-08 · **Machines**: an "Add machine…" button in the header. One box per machine:
  - an icon and name row with "<sub> · <RTT>" and the segment No access / Approve each / Allowed;
  - an "Icon" row ("Shown in the machine bar, section headers and cards") with a grid of eight 32px icon buttons (on: h11 with a 1.5px fg ring; tooltip with the icon name).

  Picking an icon updates the bar, headers and cards live and shows the notice "<name> icon changed · machine.set_icon". · src: `B.machines`, `setMachineIcon`
- [ ] SET-09 · **Interface** › Appearance:
  - Appearance (System / Light / Dark, "System follows your Mac");
  - Pane material (Glass / Classic, "Classic is solid. Glass lets the theme background show through");
  - Inactive panes (Strong / Light / None, "How much other panes fade");
  - Machine bar (Left / Top / Bottom / Right / Off, "Switch machines from it. ⌃1 to ⌃9 also work").

  src: `B.interface`
- [ ] SET-10 · **Interface** › Motion:
  - Animation style (Natural / Snappy / Off, "Off when Reduce Motion is on");
  - Focus highlight (Glide / Draw / Fade / Instant, "How the active edge moves");
  - Slow motion (Off / On, "5× slower, for inspecting").

  src: `B.interface`
- [ ] SET-11 · **Themes**: "Light Mode" and "Dark Mode" groups, with "— Active" on the current one and "N themes" on the right. Each has a horizontal theme scroller (scroll-snap, edge fade mask 16px, auto-centred on the selection) and the toggle "Use extended theme palette" ("Off uses a standard set of extended colours"). Then "Import Theme": "Import a Ghostty or iTerm theme file" / "Saved to ~/.config/turing/themes" / Import button. · src: `B.themes`
- [ ] SET-12 · Theme card 176×100 (radius 14) in the theme's own colours:
  - "Aa" in fg, 26/600;
  - a "~/" tag in ansi4 on a 22 % ansi4 tint;
  - an 11×24 cursor-colour block;
  - eight overlapping 17px palette dots with a bg ring;
  - the name below.

  Hover lifts it 2px. Selected: a double ring and a bold name. Clicking sets that slot's theme **and** switches Appearance to that mode, with the crossfade. Re-renders keep the scroll positions. · anim: fast · src: `themeCard`, `.tc`, `.tcard`
- [ ] SET-13 · **Terminal**:
  - Font "JetBrains Mono 12.5" with a Change… button;
  - Cursor "Block, no blink (from your Ghostty config)" (Block / Bar);
  - Cursor animation "The cursor glides to where you type, like Rex and Zed. Trail stretches it as it moves" (Off / Smooth / Smooth + trail);
  - Renderer "libghostty-vt with our GPU renderer" showing "vt 1.0.2".

  src: `B.terminal`
- [ ] SET-14 · **Shortcuts**: a table of every action with a shortcut: name / API name (mono 11.5 mute) / keys (mono 12 mute, right), plus "Command palette · client.palette.toggle · ⌘K". · src: `B.shortcuts`
- [ ] SET-15 · **Agents**:
  - Default agent (a segment of the five agents, "⌃⌘C opens it beside the focused pane, pointed at the loop");
  - "Agent CLIs — each gets the Turing skill and tools": one row per CLI with "<cmd> · <status>" and a toggle (all on except Antigravity, "Not found on this Mac");
  - "Agents may arrange panes" ("They call the same actions you do", Allowed / Ask / Off).

  src: `B.agents`, `AGSTAT`
- [ ] SET-16 · **Notifications**: Phone "Paired over your ntfy server" with Send test, and "Notify me for" (Needs you / Everything). · src: `B.notifications`
- [ ] SET-17 · **init.lua**:
  - header "Config file — ~/.config/turing/init.lua" with "Open in editor" (notice "Would open init.lua in $EDITOR · client.config.open") and "Copy" (notice "Copied init.lua");
  - a note "Settings here, turing config set and agents all edit this one file. Turing reloads it on save, and a bad edit is refused with the line number, so the last good config stays live.";
  - a syntax-coloured `pre` (comments mute, strings a2, keywords a5, `turing` a4, numbers a3) generated **live from current settings and machines**.

  src: `luaText`, `luaHTML`
- [ ] SET-18 · Every segment writes `S[key]` and re-applies everything. Settings without a mockup effect (dock, startView, perm_*, cursorStyle, agentsView, notify) still store their value and highlight. Toggles flip visually only. · src: `renderSettings`
- [ ] SET-19 · Settings re-render in place (keeping scroll) when the theme or machine icons change while the sheet is open. · src: `applyAll`, `setMachineIcon`

## NTC: notices, tooltips and menus
- [ ] NTC-01 · Notices stack at the bottom-left (16px), gap 8. Each has a `side` fill, line border, radius 12, shadow 0 10 30 at 25 %, 12.5px text and padding 7 8 7 12. They enter with cardin (translateY 6px), last 3.2 s by default (5 s for delete), and leave by fading and moving 4px down. Buttons marked `data-x` dismiss on press. · anim: act 200 ease in, fast 160 out · src: `notice`, `.notice` · [SPEC-v2]
- [ ] NTC-02 · Notice texts (exact):
  - "This is the last pane here";
  - "Closed <title>" plus "Undo ⇧⌘T";
  - "Keep at least one section";
  - "Section now shows <m> · section.set_machine";
  - "Settled “…”" plus "Undo ⌘Z";
  - "Deleted “…” · loop.delete" plus "Undo";
  - "Approved · loop.gate.approve" / "Denied · loop.gate.deny";
  - "Needs you · <q>";
  - "<Continue|Stop here> · loop.escalation.answer";
  - "<Agent> opened beside your pane · agent.open --cli <id>";
  - "Added <k> · connected, checks passed · machine.add";
  - "<k> icon changed · machine.set_icon";
  - "Would open init.lua in $EDITOR · client.config.open";
  - "Copied init.lua";
  - "Reconnected · replayed 42 events".

  API names are shown in mono at 70 % opacity. · src: all `notice(` calls
- [ ] NTC-03 · Tooltip: appears 500ms after hovering any `[data-tip]`. It sits 6px below the element, centred, and is clamped 8px from the window edges. fg background with bg text, 11.5px, radius 6, padding 3 8. An optional shortcut after "|" shows as a mono kbd hint at 65 %. Pointerdown hides it. · anim: 90ms lin · src: `#tip`, pointerover handler
- [ ] NTC-04 · Tooltip strings:
  - "Settings ⌘,";
  - "Add a machine section";
  - "Add pane ⌘D"; "Close section";
  - "Open btop on this machine"; "Back to Health";
  - "Split right ⌘D"; "Split down ⇧⌘D"; "Zoom ⇧⌘↩"; "Close ⌘W";
  - "All machines ⌃1"; "<m> · <sub> · <rtt> ⌃N"; "Add a machine";
  - "Delete" (card ×);
  - "Back to agents Esc";
  - the icon names in Settings › Machines.

  src: data-tip attributes
- [ ] NTC-05 · Menu: fixed, at least 250px wide, `side` at 92 % plus blur 30, radius 12, padding 5, shadow. It opens with opacity and translateY(−4px) scale .98 to none from the top left. Items have an 18px icon, the title, a sub (11.5 mute) and an optional 7px status dot. `hr` separators. Hover h8. Clicking outside closes it. · anim: fast 160 ease · src: `.menu`, `openMenu`
- [ ] NTC-06 · Menu placement:
  - below the anchor, 6px gap;
  - flips above if it would overflow;
  - beside the anchor (vertically centred) when the anchor is taller than 160px;
  - beside it when the anchor is narrower than 90px and near a side edge (machine-bar +, add-section);
  - clamped 8px inside the window.

  src: `openMenu`

## QLK: quick look
- [ ] QLK-01 · A floating Chart pane (always shown focused) over the middle of the window, inset 10 % top/bottom and 12 % left/right, z 20. It scales from .96 and fades in. It works from any view. · keys: Mod+Y toggles; Esc closes (Esc closes quick look before unzoom or closing the session) · anim: float 130 (opacity lin, transform ease) · src: `quickLook`, `.ql` · [SPEC-v2]
- [ ] QLK-02 · The quick-look chart is a real pane (title, tools, hover crosshair) and keeps drawing while open. Palette "Quick Look". · src: `quickLook`, `frame`

## ADD: add machine
- [ ] ADD-01 · Entry points: the palette "Add Machine…", the section chip menu, the add-section menu, the machine-bar + menu, and the Settings › Machines button (closes settings first). · src: `addMachineFlow`
- [ ] ADD-02 · Picker "Add a machine", placeholder "Found on Tailscale and in ~/.ssh/config, or type a host". It lists found hosts that are not added yet:
  - yog-sothoth "Tailscale · RTX 4090 desktop";
  - lambda-h100 "~/.ssh/config · 1× H100";
  - pi5 "Tailscale · Raspberry Pi 5".

  Typing an unknown host adds "Connect to <q>" / "Over SSH". · src: `FOUND`, `addMachineFlow`
- [ ] ADD-03 · Second picker "Pick an icon for <host>": the eight icons (Server, GPU box, Desktop, Laptop, Cluster or cloud, Container or small board, Rocket, Zap). The suggested one is listed first with detail "suggested". · src: `MICONS`
- [ ] ADD-04 · Adding creates the machine:
  - GPU kind: GPU 12 % "Idle, ready for jobs", Memory 9/64 GB, Temp 41 °C "Cool", Power 60/450 W "Mostly idle"; RTT 14 ms;
  - CPU kind: CPU 8 % "4 cores", Memory 2/8 GB, Temp 48 "Cool", Disk 30 % "64 GB SD card"; RTT 31 ms;
  - both: one job turingd; "no runs yet"; up "just now".

  Then the machine bar re-renders, the notice "Added <k> · connected, checks passed · machine.add" shows, and the app focuses that machine (creating a [Health, btop] section). · src: `addMachine`
- [ ] ADD-05 · Change icon: the palette "Change Machine Icon…" asks "Change the icon for which machine?", then "Icon for <k>" (current one marked "current"). The chip menu "Change icon…" goes straight to the second picker. · src: `pickMachineIcon`, `setMachineIcon`

## RCN: reconnect demo
- [ ] RCN-01 · Palette "Simulate Lost Connection" (`client.reconnect_demo`): the app gets `.ghost`:
  - the top-bar pill "Reconnecting…" (24px, radius 12, h6, 12px mute) fades in;
  - the views dim to 45 % and desaturate to 40 %;
  - after 2.6 s it clears and the notice "Reconnected · replayed 42 events" shows.

  · anim: fast 160 · src: `reconnectDemo`, `.ghost .pill`, `.ghost #views`

## BLR: window blur state
- [ ] BLR-01 · On window blur, `html` gets the class `blurred`, and on focus it is removed. **The mockup has no CSS for `.blurred`**, so there is no visible change. What Owen wants it to look like is unknown. Builders should wire the state and ask Owen. · src: blur/focus listeners l.900

## NAR: narrow / phone layout (≤ 760px)
- [ ] NAR-01 · The board becomes 4 columns of at least 78vw each, scrolled horizontally with mandatory snap to each column's start. · src: `@media(max-width:760px)`
- [ ] NAR-02 · Sections scroll horizontally, each at least 86vw. · src: same
- [ ] NAR-03 · The settings window is one column and the nav is hidden. · src: same
- [ ] NAR-04 · The top-bar breadcrumb is hidden (so is the brand label). · src: same
- [ ] NAR-05 · Safe-area insets pad the app (`env(safe-area-inset-*)`, viewport-fit cover). The onboarding dots and Skip are offset by the top inset. · src: `#app`, `.odots`, `.skipall`, meta l.2
- [ ] NAR-06 · Fluid widths: palette min(600px, 100 %), sheet min(920px, 100 %) × min(640px, 92vh), onboarding min(760px, 100 %), theme scroller min(760px, 94vw). · src: CSS

## KEY: complete key map (Mod = ⌘, or ⌥ in the browser mockup)

| Context | Key | Effect |
|---|---|---|
| Palette open | Esc | Close |
| | ↑ / ⌃P | Move up |
| | ↓ / ⌃N | Move down |
| | Enter | Run |
| Onboarding | Enter | Next |
| | Esc | Back |
| Settings open | Esc | Close |
| Global | ⌃Mod+C | Open default agent |
| | Mod+K | Palette |
| | Mod+P / Mod+⇧P | Palette with `~` / no prefix |
| | Mod+N / Mod+⇧N | New pane right / below |
| | Mod+D / Mod+⇧D | Split right with a Chart / split down with a Terminal |
| | Mod+⇧Enter | Zoom toggle |
| | Mod+W | Close pane |
| | Mod+⇧T | Undo close |
| | Mod+arrows | Focus move |
| | Mod+⇧[ / Mod+⇧] | Previous / next workspace tab (session only) |
| | Mod+1 / Mod+2 | Panes / Agents, or tab 1 / 2 in a session |
| | Mod+3 | Tab 3 in a session |
| | Mod+Y | Quick look |
| | Mod+, | Settings |
| | ⌃1..⌃9 | Machine bar item (outside palette and onboarding) |
| Terminal focused | Typing, Backspace, Enter | Go to the shell |
| Otherwise | Esc | Close quick look, else unzoom, else close the session |
| | , / . | Chart step −1 / +1 |
| | ⇧, / ⇧. | Chart step −10 / +10 |

- [ ] KEY-01 · Every row in the table above works. · src: keydown l.882 to 897, l.632 · [SPEC-v2 for the pane, view, palette and quick-look rows]
- [ ] KEY-02 · Keys act on **key down**. Mod combos are handled before terminal typing. Keys typed in an input never reach panes. · src: keydown

## LIVE: timers
- [ ] LIVE-01 · 700ms: carry4x advances one step until 200. Data panes are marked dirty. The `mem` state text updates, and the board soft-refreshes every 5 steps. · src: l.902
- [ ] LIVE-02 · 1000ms: machine metrics, job shares, sparkline history, section header metrics and machine-bar values all update. · src: l.904 · [SPEC-v2]
- [ ] LIVE-03 · 320ms: the Working dots step. · src: l.906
- [ ] LIVE-04 · 14000ms: incoming Needs-you cards (BRD-22). · src: l.692
- [ ] LIVE-05 · Frame loop: dt is capped at 64ms. It ticks the focus ring, chart cursors and terminal cursors, and redraws only dirty, visible panes (or the quick-look pane). Each pane redraws on resize through a ResizeObserver. · src: `frame`

## Where SPEC-v2 and the mockup differ (the mockup wins unless SPEC-v2 says "change")
- Chart colours, glow, band alpha, 10M points, pan, zoom and reset: SPEC-v2 **changes** these on purpose.
- Machine-bar slider timing: mockup fast 160, SPEC-v2 focus 120.
- cthulhu Runs grow: mockup 1.25, SPEC-v2 1.1.
- Session Runs tab: mockup row sizes [1, 1.5], SPEC-v2 gives no sizes.
- Panes-view stagger: only on session open in the mockup; SPEC-v2 adds it when entering Panes.
- View switch: the mockup uses scale .985, SPEC-v2 says "small slide".
- Keys: the mockup uses ⌃1..9 for machines and Mod+1/2 for views (different modifiers). SPEC-v2 writes "Ctrl+1..4" and "Ctrl+1/Ctrl+2" for both, which collide on Windows/Linux. Ask Owen.
- Unfocused dimming default: the mockup uses `.5` (Strong), and the CSS fallback is `.7`.

---

## DATA: mock data tables (copy from shell.html at these lines)

| Table | Line | Contents |
|---|---|---|
| `IP` and `Object.assign(IP…)` | 399, 401 | Lucide-style SVG path strings for every icon name used (search, chev, chevL, chevR, check, clock, undo, gear, x, max, cols, rows, shield, alert, done, msg, term, chart, grid, list, pulse, gauge, server, laptop, cloud, phone, bot, eye, command, plus, palette, bell, app, globe, sparkle, import, arrow, flask, chip, monitor, box, rocket, zap). |
| `MICONS` | 402 | The 8 machine icons with labels. |
| `RAW` | 406 | 90 Ghostty themes. Each is `[name, family, dark(1/0), bg, fg, cursor, selectionBg, 16 ANSI colours as one 96-hex string]`. |
| `S` | 420 | Default settings: appearance system, darkTheme Kanagawa Dragon, lightTheme Kanagawa Lotus, material classic, motion natural, slow false, focus glide, inactive .5, iconStyle dynamic, tcursor smooth, mbar left, agent claude. |
| `BASE` | 427 | Durations (MOT-01). |
| Run data | 474 to 480 | Park-Miller rnd seed 7. N=200, SEEDS 1 to 5, ARMS control, carry2x, carry4x. EFF {0, .034, .012}. MDE .02. len {200, 200, 150}. The curve generator, `score` (mean of the last 10 steps), `stats` (t 2.776) and `f3`. |
| `ctx` | 482 | arm carry2x, seed 0, stepT 150. |
| `RTT` | 483 | cthulhu 9 ms, rosie 24 ms, nyarlathotep local. |
| `MLUA` | 484 | Per-machine init.lua host lines. |
| `MACH` | 485 to 490 | 3 machines: icon, sub, mem total (`mt`), disk %, 4 metrics `[label, value, unit, max, describe()]`, procs `[name, where, share, mem]`, jobs, uptime. Starting values: cthulhu GPU 78 %, Mem 61/128 GB, Temp 71 °C, Power 88 W; rosie GPUs 27/32, Queue 4 jobs, Mem 58 %, Disk 71 %; nyarlathotep CPU 22 %, Mem 14/36 GB, Battery 84 %, Temp 44 °C. |
| `hist` | 491 | 30 points per metric. |
| `RUNS` | 492 | rosie `tok-bpe-s1..3` and `tok-unigram-s1..3`: the first 4 are ok and finished, the last 2 are running at 60 %. Values .40 to .45. |
| `KIND` | 496 | Pane icon and title. |
| `AGENTS` / `AGSTAT` | 546 to 547 | 5 CLIs: name, cmd, glyph, ANSI colour, install status. |
| `SESS` | 634 to 643 | 13 board cards: mem, tok (Working); gh, nan, oom, exam2, disk (Needs you, with gates); exam, b02 (Review); s1, s2, s3 (Settled). Each has loop, question, machine, state, time, spark, gate, ask and unread. |
| `AGOF` | 644 | Card to agent. |
| `COLS` | 645 | The 4 columns. |
| `INCOMING` | 686 to 690 | 4 queued Needs-you cards: lr, seeds, quota, nan2. |
| `WTABS` | 697 | The 3 workspace layouts. |
| `ACTS` | 727 to 744 | The action registry `[api, title, icon, keys, run, sub]`. |
| `PKINDS` | 745 | The 8 new-pane kinds with descriptions. |
| `FOUND` | 767 | 3 discoverable hosts. |
| `luaText` | 778 | The init.lua template. |
| `PAGES` | 815 | Settings pages with tile gradients: General #8e8e93→#636366, Machines #a35cf0→#6a5cf0, Interface #3a3a3c→#1c1c1e, Themes #ff8a5c→#ff4fa1, Terminal #2c8a4b→#1d5e33, Shortcuts #8e8e93→#48484a, Agents #5b74f5→#3a4fd0, Notifications #ff6b5c→#e0453a, init.lua #3b6fd8→#22449a. |
| `STEPS` / `CTA` | 858 to 864 | The onboarding copy. |
| `icon()` / `spiralPts` | 446 to 461 | The app-icon spiral (140 points, 3.5 turns) and the 6 icon palettes (dark, light, tinted, aurora, ember, paper). |
| `qr()` | 854 | The seeded fake QR code (seed 11, 25×25). |
