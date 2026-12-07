//! Headless screenshots, frame-cost bench and hit test, using GPUI's headless
//! app context and the wgpu offscreen renderer (llvmpipe on this box).

use crate::demo::{Demo, View};
use gpui::{AppContext, HeadlessAppContext, Modifiers, MouseMoveEvent, PlatformInput, Pixels, point, px, size};
use std::path::PathBuf;
use std::sync::Arc;
use web_time::Instant;

const W: f32 = 1440.0;
const H: f32 = 900.0;

fn context() -> HeadlessAppContext {
    let text = Arc::new(gpui_wgpu::CosmicTextSystem::new("Inter"));
    let cx = HeadlessAppContext::with_platform(text, Arc::new(crate::demo::Assets), || {
        // Use the wgpu renderer on every OS (gpui_platform picks none on Windows),
        // so the same effects code is measured on llvmpipe here and the real GPU on Windows.
        gpui_wgpu::WgpuHeadlessRenderer::new().map(|r| Some(Box::new(r) as Box<dyn gpui::PlatformHeadlessRenderer>))
    });
    cx
}

pub fn screenshot(out: PathBuf, view: &str, effects: bool, t: f32) {
    let mut cx = context();
    cx.update(|app| crate::load_fonts(app));
    let view = View::parse(view);
    let win = cx
        .open_window(size(px(W), px(H)), move |window, app| app.new(|cx| Demo::new(view, effects, Some(t), window, cx)))
        .expect("open headless window");
    cx.run_until_parked();
    // Images load asynchronously; draw again once they are in.
    cx.update(|app| win.update(app, |_, window, cx| { cx.notify(); window.refresh(); }).ok());
    cx.run_until_parked();
    let image = cx.capture_screenshot(win.into()).expect("capture");
    image.save(&out).expect("save png");
    eprintln!("wrote {}", out.display());
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    values[values.len() / 2]
}

/// For each variant: time a full redraw (layout + paint + scene + renderer submit)
/// and a render-to-image (GPU work + readback), median of N runs.
pub fn bench(out: PathBuf) {
    // (name, effects, transforms, blurs, minimal layout, stagger time)
    let variants: [(&str, bool, bool, bool, bool, f32); 6] = [
        ("baseline_minimal_effects_off", false, true, true, true, 1.0),
        ("minimal_1backdrop_only", true, false, true, true, 1.0),
        ("minimal_3transforms_only", true, true, false, true, 1.0),
        ("minimal_1backdrop_3transforms", true, true, true, true, 1.0),
        ("baseline_all_effects_off", false, true, true, false, 0.3),
        ("all_3backdrops_3transforms_2blurred_panes", true, true, true, false, 0.3),
    ];
    let runs = 30;
    let mut results = Vec::new();
    for scale in [1.0f32, 2.0] {
        for (name, effects, transforms, blurs, minimal, t) in variants {
            let mut cx = context();
            cx.update(|app| crate::load_fonts(app));
            let win = cx
                .open_window(size(px(W), px(H)), move |window, app| {
                    app.new(|cx| {
                        let mut demo = Demo::new(View::All, effects, Some(t), window, cx);
                        demo.minimal = minimal;
                        demo.transforms = transforms;
                        demo.blurs = blurs;
                        demo
                    })
                })
                .expect("open headless window");
            cx.simulate_window_scale_factor_change(win.into(), scale);
            cx.run_until_parked();
            let mut frame = Vec::new();
            let mut render = Vec::new();
            for i in 0..runs + 5 {
                let start = Instant::now();
                cx.update(|app| win.update(app, |_, window, cx| { cx.notify(); window.refresh(); }).ok());
                cx.run_until_parked();
                let frame_ms = start.elapsed().as_secs_f64() * 1000.0;
                let start = Instant::now();
                let image = cx.capture_screenshot(win.into()).expect("capture");
                let render_ms = start.elapsed().as_secs_f64() * 1000.0;
                if i == 0 {
                    assert_eq!(image.width() as f32, W * scale, "scale factor took effect");
                }
                if i >= 5 {
                    frame.push(frame_ms);
                    render.push(render_ms);
                }
            }
            let (f, r) = (median(&mut frame), median(&mut render));
            eprintln!("@{scale}x {name:44} frame (layout+paint+submit) {f:6.2} ms   render+readback {r:7.2} ms");
            results.push(format!(
                "  \"{name}@{scale}x\": {{\"frame_ms_median\": {f:.3}, \"render_readback_ms_median\": {r:.3}}}"
            ));
        }
    }
    let json = format!(
        "{{\n  \"note\": \"1440x900 logical (1x = 1440x900 px, 2x = 2880x1800 px), headless wgpu on llvmpipe (CPU rasteriser, 20 cores), median of {runs}. frame = notify+refresh+layout+paint+scene+renderer submit; render+readback = one full offscreen render plus copy to CPU.\",\n{}\n}}\n",
        results.join(",\n")
    );
    std::fs::write(&out, json).expect("write bench json");
    eprintln!("wrote {}", out.display());
}

/// Rotates the lifted card by an extra 20 degrees, then moves the mouse to a
/// point only the rotated card covers and to one only the unrotated box covers.
pub fn hit_test() {
    let mut cx = context();
    cx.update(|app| crate::load_fonts(app));
    let win = cx
        .open_window(size(px(W), px(H)), move |window, app| {
            app.new(|cx| {
                let mut demo = Demo::new(View::Board, true, Some(1.0), window, cx);
                demo.card_extra_rotate = 20.0;
                demo
            })
        })
        .expect("open headless window");
    cx.run_until_parked();
    let (bounds, rotate, scale) = cx.update(|app| {
        let demo = win.read(app).expect("demo");
        (demo.card_bounds.get().expect("card bounds"), demo.card_rotate + demo.card_extra_rotate, demo.card_scale)
    });
    let center = bounds.center();
    let (sin, cos) = rotate.to_radians().sin_cos();
    let to_screen = |lx: f32, ly: f32| {
        let (dx, dy) = ((lx - f32::from(center.x)) * scale, (ly - f32::from(center.y)) * scale);
        point(px(f32::from(center.x) + dx * cos - dy * sin), px(f32::from(center.y) + dx * sin + dy * cos))
    };
    let inside = |p: gpui::Point<Pixels>| bounds.contains(&p);
    // Rotated card's top-right corner region (inset a little) is outside the
    // unrotated box; the unrotated top-left corner is outside the rotated card.
    let right = f32::from(bounds.right());
    let top = f32::from(bounds.top());
    let only_rotated = to_screen(right - 4.0, top + 4.0);
    let only_unrotated = point(bounds.left() + px(3.0), bounds.top() + px(3.0));
    let mut report = Vec::new();
    for (name, position, expect) in [
        ("inside rotated card only", only_rotated, true),
        ("inside unrotated box only", only_unrotated, false),
        ("card center", center, true),
    ] {
        cx.update_window(win.into(), |_, window, cx| {
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::default() }),
                cx,
            );
        })
        .ok();
        cx.run_until_parked();
        let hovered = cx.update(|app| win.read(app).map(|d| d.card_hovered).unwrap_or(false));
        let ok = hovered == expect;
        report.push(format!(
            "{name:28} at ({:6.1},{:6.1}) in layout box: {:5}  hovered: {hovered:5} expected: {expect:5} {}",
            f32::from(position.x),
            f32::from(position.y),
            inside(position),
            if ok { "OK" } else { "FAIL" }
        ));
    }
    println!("{}", report.join("\n"));
}
