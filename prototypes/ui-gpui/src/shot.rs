//! `--screenshot out.png --view panes|agents|palette|approve|delete`
//!
//! Renders the real Shell view offscreen with GPUI's HeadlessAppContext and
//! the wgpu headless renderer, then reads the frame back. Used to check the
//! look against prototypes/reference/*.png without a working display.

use crate::board::Col;
use crate::chart::Series;
use crate::shell::{Palette, Shell, ViewKind};
use gpui::{AppContext, HeadlessAppContext, px, size};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

pub fn run(series: Arc<Series>, out: PathBuf, view: &str, w: f32, h: f32) {
    let text = Arc::new(gpui_wgpu::CosmicTextSystem::new("Inter"));
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(()), gpui_platform::current_headless_renderer);
    cx.update(|app| crate::load_fonts(app));
    let metrics = Rc::new(RefCell::new(crate::metrics::Metrics::default()));
    let win = cx
        .open_window(size(px(w), px(h)), |window, app| app.new(|cx| Shell::new(series.clone(), metrics.clone(), window, cx)))
        .expect("open headless window");
    cx.run_until_parked();
    let view = view.to_string();
    cx.update(|app| {
        win.update(app, |s, window, cx| {
            let old = Instant::now() - Duration::from_secs(2);
            s.view_changed = old;
            s.focus_changed = old;
            s.overlay = view.contains("overlay");
            match view.trim_end_matches("+overlay") {
                "agents" => s.view = ViewKind::Agents,
                "palette" => s.palette = Some(Palette { query: String::new(), sel: 0, opened: old }),
                "palette-res" => s.palette = Some(Palette { query: "res".into(), sel: 0, opened: old }),
                "chart" => s.pane_focus = 1,
                "approve" => {
                    s.view = ViewKind::Agents;
                    // render once so line counts exist, then start the flip 280 ms in the past
                    s.board.q_lines.clear();
                }
                "delete" => s.view = ViewKind::Agents,
                _ => {}
            }
            cx.notify();
            window.refresh();
        })
        .ok();
    });
    cx.run_until_parked();
    let v = view.trim_end_matches("+overlay").to_string();
    if v == "approve" || v == "delete" {
        cx.update(|app| {
            win.update(app, |s, window, cx| {
                let t = Instant::now() - Duration::from_millis(if v == "approve" { 280 } else { 350 });
                if v == "approve" {
                    s.board.flip(t, Some("gh"), |b| {
                        if let Some(i) = b.cards.iter().position(|c| c.id == "gh") {
                            let mut c = b.cards.remove(i);
                            c.gate = None;
                            c.col = Col::Working;
                            c.approved = true;
                            c.state = "Approved · agent is on it".into();
                            b.cards.insert(0, c);
                        }
                    });
                } else {
                    s.delete("nan", window, cx);
                    for g in &mut s.board.ghosts {
                        g.start = t;
                    }
                }
                cx.notify();
                window.refresh();
            })
            .ok();
        });
        cx.run_until_parked();
    }
    let img = cx.capture_screenshot(win.into()).expect("capture");
    img.save(&out).expect("save png");
    eprintln!("wrote {} ({}x{})", out.display(), img.width(), img.height());
}

/// `--bench-headless out.json`: no display needed. Same Shell, same input path
/// (`Window::dispatch_event`), drawn by GPUI's headless test platform with the wgpu
/// offscreen renderer (llvmpipe/lavapipe on this box, i.e. CPU rasterisation).
/// One iteration = inject event(s), then let GPUI draw + render one frame.
/// Measures CPU cost per frame only; there is no display, so no vsync/interval.
pub fn bench_headless(series: Arc<Series>, out: PathBuf, w: f32, h: f32, scale: f32) {
    use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, PlatformInput, point};
    let text = Arc::new(gpui_wgpu::CosmicTextSystem::new("Inter"));
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(()), gpui_platform::current_headless_renderer);
    cx.update(|app| crate::load_fonts(app));
    let metrics = Rc::new(RefCell::new(crate::metrics::Metrics::default()));
    let win = cx
        .open_window(size(px(w), px(h)), |window, app| app.new(|cx| Shell::new(series.clone(), metrics.clone(), window, cx)))
        .expect("open headless window");
    cx.simulate_window_scale_factor_change(win.into(), scale);
    cx.run_until_parked();
    let mut frame = |cx: &mut HeadlessAppContext, ev: Option<PlatformInput>| -> f64 {
        let t = Instant::now();
        cx.update_window(win.into(), |_, window, app| {
            if let Some(ev) = ev {
                window.dispatch_event(ev, app);
            }
            window.refresh();
        })
        .ok();
        cx.run_until_parked();
        t.elapsed().as_secs_f64() * 1000.0
    };
    // warm-up
    for _ in 0..10 {
        frame(&mut cx, None);
    }
    let b = cx.update(|app| win.update(app, |s, _, _| s.chart_bounds.get()).unwrap());
    let cy = b.origin.y + b.size.height / 2.0;
    let x0 = f32::from(b.origin.x + b.size.width / 2.0) - 187.0;
    let mut pan = vec![];
    metrics.borrow_mut().phase = 2;
    frame(&mut cx, Some(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: point(px(x0), cy), modifiers: Modifiers::default(), click_count: 1, first_mouse: false })));
    // 300 frames of drag (one 4 ms move each would be 1.2 px; we move 5 px/frame = 300 px/s at 60 fps)
    for i in 0..300 {
        let d = (i as f32 * 5.0) % 750.0;
        let x = if d < 375.0 { x0 + d } else { x0 + 750.0 - d };
        pan.push(frame(&mut cx, Some(PlatformInput::MouseMove(MouseMoveEvent { position: point(px(x), cy), pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() }))));
    }
    // idle frames (no input, data unchanged): pure re-layout + paint cost of the Panes view
    let mut idle = vec![];
    for _ in 0..100 {
        idle.push(frame(&mut cx, None));
    }
    // board view frames
    cx.update(|app| win.update(app, |s, _, cx| { s.view = ViewKind::Agents; cx.notify(); }).ok());
    let mut board = vec![];
    for _ in 0..100 {
        board.push(frame(&mut cx, None));
    }
    let p = |v: &mut Vec<f64>, q: f64| (crate::metrics::pct(v, q) * 1000.0).round() / 1000.0;
    let adapter = crate::SELECTED.lock().unwrap().clone();
    let m = metrics.borrow();
    let mut f: Vec<f64> = m.frames.iter().filter(|f| f.phase == 2).map(|f| crate::metrics::ms(f.end - f.start)).collect();
    let json = serde_json::json!({
        "stack": "gpui", "platform": "linux-headless", "backend": crate::backend_name(), "adapter": adapter,
        "note": "headless test platform + wgpu offscreen renderer (CPU rasteriser), no display: CPU frame cost only",
        "size": format!("{w}x{h}@{scale}x"),
        "iteration_ms": {"pan_p50": p(&mut pan, 50.0), "pan_p99": p(&mut pan, 99.0), "idle_p50": p(&mut idle, 50.0), "board_p50": p(&mut board, 50.0), "board_p99": p(&mut board, 99.0)},
        "frame_ms_render_to_task": {"pan_p50": p(&mut f, 50.0), "pan_p99": p(&mut f, 99.0), "n": f.len()},
        "rss_mb": crate::metrics::rss_mb(),
    });
    let s = serde_json::to_string_pretty(&json).unwrap();
    println!("{s}");
    std::fs::write(&out, s).ok();
}
