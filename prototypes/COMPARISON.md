# Which UI stack? GPUI vs custom wgpu vs egui (8 Dec 2026)

All three prototypes were built to the whole mockup: `MOCKUP-CHECKLIST.md` (265 items) and
`PANES.md`. This page compares them so Owen can pick one stack for the real build.

## 1. How much of the mockup each one does

Each builder marked every item as Done, Partial, Faked or Can't. An independent auditor
then checked the **same 40 random items** in each, against the mockup, the code and screenshots.

| | GPUI | Custom wgpu | egui |
|---|---|---|---|
| Builder's claim (Done / Partial / Faked / Can't) | 209 / 33 / 21 / 2 | 233 / 31 / 0 / 1 | 240 / 23 / 0 / 2 (of 270) |
| Audit: claim holds, of 40 | **37** | 32 | 29 |
| Audit: claimed better than it is | 1 | 7 | 9 |
| Rough real Done (claim × audit accuracy) | ~195 (74 %) | ~200 (75 %) | ~190 (72 %) |
| Blur (glass, palette, onboarding, stagger) | **No**: GPUI can't | **Yes, possible** (shader); not all built | **No**: egui can't |
| Rotate / scale (card tilt, 0.97 close, press) | **No**: faked with size | Yes (sprites) | Partly (tilt yes, press scale only on onboarding) |
| Run panes follow Runs (PANES) | Buggy: one global selection, rosie shows cthulhu's run | Simplified: global selection | **Works** |
| Batch fills the pane when large | No (half empty) | No (bottom quarter empty) | No (empty bands) |
| Picker blocks panes that aren't allowed | Yes | Yes | Yes |

**Takeaway:** all three reach about three-quarters of the mockup, with real gaps. GPUI's
labels are the most honest. The differences in fidelity come from what each stack *can*
draw, not from how far it got:
- wgpu can draw anything, including blur and tilt.
- GPUI can't blur, rotate or scale.
- egui can't blur.

## 2. What the real app needs beyond the mockup

| Need | GPUI | Custom wgpu | egui |
|---|---|---|---|
| Text input, selection, clipboard | **Yes** (Zed is a text editor) | **No**: all hand-made; today only first-char keys | Yes (TextEdit) |
| IME (accents, CJK) | **Yes** | **No** | Basic |
| Accessibility (screen readers) | Partial: unknown how much on Mac | **None** | Yes (AccessKit) |
| macOS (Owen's MacBook) | **Home platform** (Metal) | Works (Metal via wgpu) | Works (glow or wgpu) |
| Windows on Arm | Yes (D3D11; needs precompiled shaders) | Yes (DX12) | Yes |
| Web (phone) | Yes (16 MB wasm) | Yes (5.5 MB) | Yes (6 MB) |
| Layout engine | Flexbox (taffy); no layout animation, last-frame rects | **None**: hand-written pixel maths (tree.rs is a mini engine) | None: hand-written |
| Code you own and maintain | Least: the framework does most | Most: about 1.9k lines of toolkit, growing with every widget | Middle |
| Feel | Retained, like a native app | Fully custom | Immediate mode; every animation wired by hand |

## 3. Speed (offscreen or CPU-rendered; real-window numbers still unknown)

| | GPUI | wgpu | egui |
|---|---|---|---|
| v2 animation frame p50 / p99 | 3.7 / 13.4 ms | 15.2 / 66.9 ms (rendered on the CPU) | 1.3 / 3.6 ms |
| Key to first motion | 6.1 ms | 34.1 ms | 26.8 ms |
| Idle memory (v1) | 110 MB | 220–240 MB | 115–118 MB |

None of these is from a real window yet. The first real numbers will come from the Mac session
(`HANDOFF-MACOS.md`, step 2) or from `bench-all.cmd` on the Windows desktop.

## 4. Code as a base for the real app (auditors' notes)
- **All three:** state lives in one big object, and the mock data has leaked into the logic
  (machine names as strings or numbers, global run selection). Each needs a run-ID model,
  per-pane selection, and a data channel from `turingd`. That is moderate work either way.
- **GPUI:** clean, deterministic animation values. Pane rects lag one frame. Hardest gap: no
  transforms or blur.
- **wgpu:** a small, readable toolkit (SDF shader, draw list, sprites, text cache). But every
  widget, all text input and all accessibility are ours to write, forever.
- **egui:** layouts are pure functions of (rect, data), which is nice for size classes. Keyboard
  routing leaks (typing reaches a terminal behind Settings), and idle repaint slows sub-second timers.

## 5. Recommendation: **GPUI**, with one condition
The real app is mostly text: terminals, agent CLIs, the palette, settings and onboarding
forms, and run names. It runs first on a Mac. GPUI already gives what is most expensive to
build ourselves: text input, IME, clipboard, a native Mac app, and a layout engine. Its audit
was also the most honest.

**The condition:** GPUI can't do blur, rotate or scale, and the mockup uses all three
(glass, card tilt, press scale, stagger blur). GPUI is open source, so the first task of the
real build would be a time-boxed spike, about one day:
- add a blur/backdrop pass and a transform to GPUI's renderer, in a small fork;
- see whether they hold on Metal and D3D11.

If the spike fails, you choose: accept the faked versions, or switch.

**When to pick wgpu instead:** if exact visual fidelity matters more than anything else. It is
the only stack that can match the mockup pixel for pixel, but we would also be signing up to
build text editing, IME and accessibility ourselves.

**egui** is not recommended. It can't blur, its fidelity audit was the weakest, and
immediate mode makes every animation hand-wiring.

## 6. Still unknown
- Real-window frame pacing and input latency for all three: no live display yet.
- How much accessibility GPUI gives on macOS.
- Whether a GPUI blur/transform patch is small or deep. The spike answers this.
