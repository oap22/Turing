# GPUI transforms + blur spike

Question: can GPUI (Zed main `344bcda`) get element transforms, content blur
and backdrop blur in a small fork, good enough for Turing v2?

Short answer: **yes on wgpu, with limits. Not yet on D3D11 or Metal.** wgpu was checked
on Linux (llvmpipe) and on the real RTX GPU on Windows (Vulkan, headless).
The scene and element API are renderer-neutral. Each native renderer needs its
own port of about the same size as the wgpu one (~1,000 lines).

Fork: `~/code/research/zed-gpui-fork`, branch `turing-spike` (not pushed).
Patches: `patches/`. Demo: this crate (`src/demo.rs`, `src/shot.rs`).

## Verdicts

| Feature | Verdict | Where it works |
|---|---|---|
| Transforms (rotate, scale, translate, origin) on any subtree | **Works with limits** | wgpu (llvmpipe on Linux, RTX via Vulkan on Windows) |
| Hit-testing follows the transform | **Works** | all (CPU side) |
| `.backdrop_blur(r)` behind a rounded rect + tint on top | **Works** | wgpu |
| `.blur(r)` content blur, animatable 6px to 0 | **Works** | wgpu |
| D3D11 (Windows native renderer) | **No** (compiles, draws nothing inside effects) | - |
| Metal (macOS) | **No** (one match arm added, untested) | - |

## API

```rust
div().rotate(1.2).scale(1.02)              // card while dragged
div().scale(0.97).opacity(0.55)            // pane closing
div().active(|s| s.scale(0.97))            // button pressed
div().backdrop_blur(px(30.)).bg(tint)      // palette glass
div().blur(px(6. * (1. - progress)))       // stagger-in
div().transform(ElementTransform { scale, rotate_degrees, translate, origin })
div().transform_origin(0., 0.)             // fractions of the box, default centre
```

They are ordinary `Style` fields, so they work in `.hover()`, `.active()` and
animations like any other style.

## How it works

- **Scene.** `Window::with_effect` paints a subtree into its own draw list.
  The parent list gets one `Effect` primitive at the subtree's draw order.
  `paint_backdrop_blur` adds a `Backdrop` primitive. Cached views replay the
  new `StartEffect` / `EndEffect` paint operations like any other primitive.
- **Renderer (wgpu).** Each effect list renders into an offscreen texture
  (innermost first). It is then drawn into the parent with the inverse affine
  transform, optional gaussian blur, and the element's clip. A backdrop splits
  the main pass: draw everything below it, copy that region of the target, blur
  it, draw it back inside the rounded rect, then go on. Blur = box downsample
  by a power of two (max 16x) so the gaussian sigma stays <= 3 texels, then a
  separable 2-pass gaussian.
- **Hit-testing.** Each hitbox stores the inverse of its cumulative transform.
  `hit_test` maps the mouse point through it. Cost is one 2x3 matrix per
  transformed hitbox.

## Evidence

Screenshots (headless, 1440x900 at 2x, wgpu on llvmpipe) in `results/`:

- `glass-off-vs-on.png`: command palette over the busy Health chart. Left: plain
  90% tint. Right: 30px backdrop blur + 62% tint. Glass panes top right blur
  the wallpaper blobs.
- `board-off-vs-on.png`: lifted card rotated 1.2 deg + scaled 1.02, with text,
  SVG icon, image and path chart inside; closing pane at 0.97; pressed button.
- `stagger-sequence.png`: four panes at t = 0, 0.2, 0.4, 0.6, 1. Blur goes 6px to 0.
- `all-on.png` / `all-off.png`: the full demo.
- `hit-test.txt`: a point inside the rotated card but outside its layout box
  hovers (OK); a point inside the layout box but outside the rotated card does
  not (OK); the centre hovers (OK).

## Cost per frame

`results/bench.json`, median of 30. Two numbers per case:

- **frame**: CPU work, notify + layout + paint + scene build + submit.
- **render**: one full offscreen render plus copy back to the CPU.

The only headless adapter here is **llvmpipe (CPU rasteriser)**, so render times
are CPU-raster times, not GPU times. They show relative cost, not real cost.

| 1440x900 | frame 1x | render 1x | frame 2x | render 2x |
|---|---|---|---|---|
| baseline, effects off | 4.40 ms | 21.9 ms | 5.67 ms | 52.6 ms |
| 1 backdrop blur | 4.85 | 36.2 | 5.76 | 68.5 |
| 3 transforms | 5.26 | 28.8 | 5.71 | 67.8 |
| **1 backdrop + 3 transforms** | **5.53** | **43.9** | **5.98** | **81.9** |
| full demo, all on (3 backdrops, 3 transforms, 2 blurred panes) | 5.42 | 76.6 | 5.58 | 130.8 |

Read: CPU cost of the feature is about +0.3 to 1.1 ms per frame. Render cost on
llvmpipe grows by about 22 ms at 1x.

**Real GPU.** The same headless code, cross-built for Windows on Arm
(`windows-env.sh`), runs on the RTX Spark N1X through wgpu's Vulkan backend
with no desktop window (`results/bench-windows-rtx.json`,
`results/windows-rtx-all-on.png`; the image matches the Linux one, and the
hit test passes there too):

| 1440x900, RTX N1X | frame 1x | render 1x | frame 2x | render 2x |
|---|---|---|---|---|
| baseline, effects off | 3.56 ms | 3.87 ms | 4.00 ms | 6.60 ms |
| 1 backdrop blur | 3.95 | 4.80 | 3.85 | 9.81 |
| 3 transforms | 3.33 | 4.42 | 3.95 | 8.73 |
| **1 backdrop + 3 transforms** | **3.55** | **6.02** | **3.88** | **9.52** |
| full demo, effects off | 3.62 | 5.83 | 4.38 | 10.43 |
| full demo, all on | 3.66 | 5.36 | 4.19 | 8.99 |

Here "render" is mostly the copy of the frame back to the CPU (20 MB at 2x)
and waiting for it, and the numbers are noisy: "all on" came out faster than
"all off". So the effects cost on a real GPU is lost in that noise. An upper
bound from the 1x row is about 2 ms for 1 backdrop + 3 transforms; the true
GPU time is likely much lower but was not measured (no GPU timestamp queries).
These are headless numbers; a real window with vsync and present was not
measured.


Known waste, easy to fix later: every effect layer uses a full-viewport texture
and clears it (should be sized to the element's bounds); a uniform buffer and
bind group are made per pass per frame; each layer is its own queue submit.

## Limits

- Transformed content is drawn into a texture, then resampled. Text and lines
  inside a rotated or scaled element are slightly soft (bilinear). Fine for
  a 1.2 deg tilt during a drag; not fine for a static rotated label.
- Content outside the viewport before the transform is lost.
- Clips from ancestors apply before the transform, not after.
- A backdrop inside a transformed or blurred element only sees content in that
  same layer (like CSS's backdrop root), not the whole window.
- Backdrop blur needs a surface that allows `COPY_SRC`. If the surface does not,
  the blur is skipped and only the tint shows. Unknown which real drivers lack it.
- Animated sprites (GIF frames) inside an effect are drawn static.
- No `saturate()` or other filters; only gaussian blur.
- WebGL path is untested.

## D3D11 and Metal

Both renderers got one match arm so they compile: they **skip** `Backdrop` and
`Effect` batches. On those backends a transformed or blurred element is not
drawn at all. That is worse than ignoring the effect; if this ships before the
ports, the scene should fall back to painting effects inline (no transform,
no blur) when the renderer says it cannot do them. About 50 lines.

What each port needs (same shape as `gpui_wgpu/src/wgpu_effects.rs`):

- Shaders: `vs_rect`, `fs_downsample`, `fs_blur`, `fs_composite` (155 lines of
  WGSL in `effects.wgsl`) in HLSL / MSL.
- Offscreen render targets per effect list, plus ping-pong blur targets.
- Backdrop: copy a region of the back buffer (`CopySubresourceRegion` on D3D11;
  a blit encoder on Metal, with `framebufferOnly = false` on the layer).
- Split the main pass at backdrops; keep depth across the split.
- D3D11 release builds need precompiled `.cso` shaders
  (`prototypes/ui-gpui/tools/hlsl-compile` does this from Windows).

Estimate: 1 to 2 days each, plus testing on the real machine. Metal must be
done in a Mac session.

## Size and risk

`git diff --stat 344bcda..turing-spike`: 12 files, +1,688 / -132.

- gpui core (scene, window, style, styled, div): +602 / -73.
- gpui_wgpu (renderer + new effects module + WGSL): +1,078 / -59.
- D3D11 + Metal: +3 lines each. README marker (Zed's AGENTS.md rule): +2.

Rebase risk: **medium-high**. `scene.rs` and `wgpu_renderer.rs` change often
upstream, and the patch restructures both (scene now holds several draw lists;
the wgpu frame is split into segments and layers). `div.rs` and `window.rs`
hunks are small. Expect a few hours of conflict work per upstream month.

Upstreaming: unknown (I did not check Zed's issues or their appetite). At
`344bcda` GPUI has only per-sprite transforms, no general element transform
or blur. The design here (offscreen layers) is what browsers do; it would need
D3D11 and Metal ports and the waste fixes above before a PR is credible.

## Recommendation

GPUI is viable for Turing v2's motion and glass, on these terms:

1. Use wgpu on Windows too (this spike ran it on the RTX through Vulkan), so
   only one renderer needs the effects. GPUI's Windows platform uses D3D11
   by default; switching a live window to wgpu is not done and its effort is
   unknown. The headless path already works.
2. Keep transforms to short, small moves (drag tilt, press, close). Do not
   rotate text that sits still.
3. Budget the D3D11 / Metal ports and the per-month rebase as real costs, or
   add the inline fallback so other backends degrade instead of losing content.

## Commands

```bash
cargo build --release --features shot
./target/release/gpui-spike --screenshot out.png --view all|board|glass|stagger [--off] [--t 0.3]
./target/release/gpui-spike --bench results/bench.json
./target/release/gpui-spike --hit-test
./target/release/gpui-spike          # live window
```
