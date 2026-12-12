//! `--screenshot out.png --view panes|agents|palette|approve|delete`
//!
//! Renders the real Shell view offscreen with GPUI's HeadlessAppContext and
//! the wgpu headless renderer, then reads the frame back. Used to check the
//! look against prototypes/reference/*.png without a working display.

use crate::board::Col;
use crate::chart::Series;
use crate::panes::{Dir, Kind, NodeT};
use crate::shell::{Palette, Shell, ViewKind};
use gpui::{AppContext, HeadlessAppContext, px, size};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

/// About halfway through the 160 ms split spring (value ≈ 0.5).
const SPLIT_MID_MS: u64 = 28;
/// about halfway through the 480 ms expand, allowing ~50 ms for the frame to be drawn after this is set
const SESSION_MID_MS: u64 = 190;

/// Snap every animated flex-grow to its target (the chart split in stage 1 is otherwise mid-flight).
fn reset_grows(s: &mut Shell) {
    fn walk(n: &mut crate::panes::Node) {
        let t = n.grow.target();
        n.grow.set(t);
        if let NodeT::Split { kids, .. } = &mut n.t {
            kids.iter_mut().for_each(walk);
        }
    }
    for sec in &mut s.panes.sections {
        walk(&mut sec.root);
    }
}

pub fn run(series: Arc<Series>, out: PathBuf, view: &str, w: f32, h: f32) {
    let text = Arc::new(gpui_wgpu::CosmicTextSystem::new("Inter"));
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(crate::theme::Assets), gpui_platform::current_headless_renderer);
    cx.update(|app| crate::load_fonts(app));
    let metrics = Rc::new(RefCell::new(crate::metrics::Metrics::default()));
    let win = cx
        .open_window(size(px(w), px(h)), |window, app| app.new(|cx| Shell::new(series.clone(), metrics.clone(), crate::shot::shot_settings(), window, cx)))
        .expect("open headless window");
    cx.run_until_parked();
    let view = view.to_string();
    let v = view.trim_end_matches("+overlay").to_string();
    let past = |ms: u64| Instant::now() - Duration::from_millis(ms);
    // stage 1: set the scene (with animation start times in the past so it is settled)
    cx.update(|app| {
        win.update(app, |s, window, cx| {
            let old = past(2000);
            s.overlay = view.contains("overlay");
            match v.as_str() {
                "agents" => {
                    s.view = ViewKind::Agents;
                    s.view_op.set(1.0);
                    s.view_slide.set(1.0);
                    s.seg_t.set(1.0);
                }
                "palette" => s.palette = Some({ let mut p = Palette::new(crate::palette::Picker::Root, ""); p.opened = old; p }),
                "palette-res" => s.palette = Some({ let mut p = Palette::new(crate::palette::Picker::Root, "res"); p.opened = old; p }),
                "approve" => {
                    s.view = ViewKind::Agents;
                    s.view_op.set(1.0);
                    s.view_slide.set(1.0);
                    s.seg_t.set(1.0);
                    s.board.q_lines.clear();
                }
                "session-overview" | "session-batch" | "session-open-mid" => {
                    s.view = ViewKind::Agents;
                    s.view_op.set(1.0);
                    s.view_slide.set(1.0);
                    s.seg_t.set(1.0);
                }
                "quicklook" => {
                    s.toggle_quick_look();
                    s.ql_op.set(1.0);
                    s.ql_sc.set(1.0);
                }
                "delete" => {
                    s.view = ViewKind::Agents;
                    s.view_op.set(1.0);
                    s.view_slide.set(1.0);
                    s.seg_t.set(1.0);
                }
                "machine-focus" => s.panes.focus_machine(1, old),
                "btop" => s.panes.focus_machine(2, old),
                "chart-hover" => {
                    s.ensure_chart();
                    s.panes.sel = (2, 2);
                    for p in s.panes.panes.values_mut() {
                        p.fade.set(1.0);
                        p.focus.set(if p.kind == Kind::Chart { 1.0 } else { 0.0 });
                    }
                    s.panes.busy_until = Instant::now();
                    reset_grows(s);
                }
                _ => v3_scene(s, &v, old, window, cx),
            }
            cx.notify();
            window.refresh();
        })
        .ok();
    });
    cx.run_until_parked();
    // stage 2: things that need last frame's bounds, or a mid-animation time
    cx.update(|app| {
        win.update(app, |s, window, cx| {
            match v.as_str() {
                "approve" => {
                    let t = past(280);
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
                }
                "delete" => {
                    s.delete("nan", window, cx);
                    let t = past(350);
                    for g in &mut s.board.ghosts {
                        g.start = t;
                    }
                }
                "zoomed" => {
                    let f = s.panes.focus;
                    s.panes.set_focus(f, past(2000));
                    s.panes.toggle_zoom(past(2000));
                }
                "split-mid" => {
                    let f = s.panes.focus;
                    s.panes.split(f, Dir::Row, Kind::Chart, past(SPLIT_MID_MS));
                }
                "session-overview" => s.open_session_at("mc", past(2500), cx),
                "session-batch" => {
                    s.open_session_at("mc", past(2500), cx);
                    s.go_tab_at(1, past(1500));
                }
                "session-open-mid" => s.open_session_at("mc", past(SESSION_MID_MS), cx),
                "chart-hover" => {
                    if let Some(b) = s.chart_bounds() {
                        let id = s.panes.visible().into_iter().find(|p| s.panes.panes[p].kind == Kind::Chart).unwrap();
                        s.chart.hover = Some((id, f32::from(b.size.width) * 0.62));
                        s.step_t = Some(s.chart.view.x0 + 0.62 * s.chart.view.span());
                    }
                }
                _ => v3_stage2(s, &v, window, cx),
            }
            cx.notify();
            window.refresh();
        })
        .ok();
    });
    cx.run_until_parked();
    // stage 3: one more frame so labels placed from last frame's layout are current
    if v != "split-mid" && v != "session-open-mid" {
        cx.update(|app| {
            win.update(app, |s, window, cx| {
                // the focus ring follows last frame's rect; a still shot shows it settled
                if !v.contains("focus=glide-mid") {
                    s.panes.ring_jump = true;
                }
                // size classes settle at once in a still shot (no crossfade in flight)
                s.szs.borrow_mut().clear();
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
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(crate::theme::Assets), gpui_platform::current_headless_renderer);
    cx.update(|app| crate::load_fonts(app));
    let metrics = Rc::new(RefCell::new(crate::metrics::Metrics::default()));
    let win = cx
        .open_window(size(px(w), px(h)), |window, app| app.new(|cx| Shell::new(series.clone(), metrics.clone(), crate::shot::shot_settings(), window, cx)))
        .expect("open headless window");
    cx.simulate_window_scale_factor_change(win.into(), scale);
    cx.run_until_parked();
    let frame = |cx: &mut HeadlessAppContext, ev: Option<PlatformInput>| -> f64 {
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
    // v2's initial layout has no Chart: split one in from Runs (as the live bench does)
    cx.update(|app| win.update(app, |s, _, cx| { s.ensure_chart(); cx.notify(); }).ok());
    for _ in 0..30 {
        frame(&mut cx, None);
    }
    let b = cx.update(|app| win.update(app, |s, _, _| s.chart_bounds()).unwrap()).expect("chart bounds");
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
    cx.update(|app| win.update(app, |s, _, cx| { s.set_view(ViewKind::Agents); cx.notify(); }).ok());
    for _ in 0..30 {
        frame(&mut cx, None);
    }
    let mut board = vec![];
    for _ in 0..100 {
        board.push(frame(&mut cx, None));
    }
    // v2 animation script, twice, paced in wall time at 60 Hz (one refresh + draw per 16.7 ms tick)
    let mut iters: Vec<(f64, bool)> = vec![];
    for _ in 0..2 {
        for st in crate::bench::anim_steps() {
            use crate::bench::Step;
            let mut ev: Vec<PlatformInput> = vec![];
            let mut wait = 0u64;
            match st {
                Step::Key(k) | Step::Mod(k) => {
                    let mut ks = gpui::Keystroke::parse(k).expect("keystroke");
                    if matches!(st, Step::Mod(_)) {
                        ks.modifiers.platform = cfg!(target_os = "macos");
                        ks.modifiers.control = !ks.modifiers.platform;
                    }
                    ev.push(PlatformInput::KeyDown(gpui::KeyDownEvent { keystroke: ks, is_held: false, prefer_character_input: false }));
                }
                Step::Tool(t) => {
                    if let Some(b) = cx.update(|app| win.update(app, |s, _, _| crate::bench::tool_bounds(s, t)).ok().flatten()) {
                        let p = b.center();
                        ev.push(PlatformInput::MouseMove(MouseMoveEvent { position: p, pressed_button: None, modifiers: Modifiers::default() }));
                        ev.push(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: p, modifiers: Modifiers::default(), click_count: 1, first_mouse: false }));
                        ev.push(PlatformInput::MouseUp(gpui::MouseUpEvent { button: MouseButton::Left, position: p, modifiers: Modifiers::default(), click_count: 1 }));
                    } else {
                        eprintln!("headless bench: tool {t} not found");
                    }
                }
                Step::Wait(ms) => wait = ms,
                Step::Phase(p) => metrics.borrow_mut().phase = p,
                Step::ResetPanes => {
                    cx.update(|app| win.update(app, |s, _, cx| { s.reset_panes(); s.set_view(ViewKind::Panes); s.panes.focus_machine(0, Instant::now()); cx.notify(); }).ok());
                }
            }
            for e in ev {
                cx.update_window(win.into(), |_, window, app| { window.dispatch_event(e, app); }).ok();
            }
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_millis(wait) {
                let tick = Instant::now();
                let anim = cx.update(|app| win.update(app, |s, _, _| s.panes.busy_until > Instant::now()).unwrap_or(false));
                let ms = frame(&mut cx, None);
                if metrics.borrow().phase == crate::metrics::ANIM_PHASE {
                    iters.push((ms, anim));
                }
                let spent = tick.elapsed();
                if spent < Duration::from_micros(16_667) {
                    std::thread::sleep(Duration::from_micros(16_667) - spent);
                }
            }
        }
    }
    let mut anim_iter: Vec<f64> = iters.iter().filter(|x| x.1).map(|x| x.0).collect();
    let over = anim_iter.iter().filter(|&&x| x > 1.5 * 16.667).count();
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
        "anim": crate::metrics::anim_json(&m, crate::metrics::ANIM_PHASE),
        "anim_iteration_ms": {"p50": p(&mut anim_iter, 50.0), "p99": p(&mut anim_iter, 99.0), "n": anim_iter.len(), "over_25ms": over},
        "anim_note": "anim.* comes from the app's own frame timer (render start -> task after draw). There is no display, so frames are paced by a 60 Hz wall-clock loop and anim.dropped counts late ticks of that loop, not missed vsyncs. anim_iteration_ms is one refresh+draw+offscreen render per tick (CPU rasteriser).",
        "loc": crate::metrics::loc(),
        "loc_added_v2": crate::metrics::loc() as i64 - crate::metrics::V1_LOC,
        "loc_added_v2_1": crate::metrics::loc() as i64 - crate::metrics::V2_LOC,
    });
    let s = serde_json::to_string_pretty(&json).unwrap();
    println!("{s}");
    std::fs::write(&out, s).ok();
}

/// Shots and the headless bench: dark Turing Graphite, onboarding done, nothing saved.
pub fn shot_settings() -> crate::settings::Settings {
    crate::settings::Settings { onboarded: true, appearance: "dark".into(), ..Default::default() }
}

/// v3 shot scenes, stage 1 (set state, animations settled).
fn v3_scene(s: &mut Shell, v: &str, old: Instant, window: &mut gpui::Window, cx: &mut gpui::Context<Shell>) {
    let _ = cx;
    let words: Vec<&str> = v.split('+').collect();
    for w in &words {
        if let Some(m) = w.strip_prefix("light") {
            let _ = m;
            s.settings.appearance = "light".into();
            s.apply_all(false, window);
        }
        if *w == "glass" {
            s.settings.material = "glass".into();
            s.apply_all(false, window);
        }
        if let Some(th) = w.strip_prefix("theme=") {
            s.settings.dark_theme = th.replace('_', " ");
            s.apply_all(false, window);
        }
    }
    for w in &words {
        if let Some(k) = w.strip_prefix("needsy=").and_then(|k| k.parse::<f32>().ok()) {
            // BRD-03: the Needs column scrolled down by k px
            s.board.h = s.viewport.1 - 46. - 10.;
            s.board.scroll_col(1, k);
        }
        if *w == "ghost" {
            // RCN-01: mid reconnect demo (fully faded in)
            s.ghost = Some((old, None));
        }
        if *w == "board" {
            s.view = ViewKind::Agents;
            s.view_op.set(1.0);
            s.view_slide.set(1.0);
            s.seg_t.set(1.0);
        }
        if let Some(k) = w.strip_prefix("bpage=").and_then(|k| k.parse::<f32>().ok()) {
            // NAR-01: the narrow board scrolled to column k
            s.board.vw = s.viewport.0;
            s.board.narrow = true;
            s.board.sx_anim.set(k * (s.viewport.0 * 0.78 + crate::board::COL_GAP));
        }
        if let Some(k) = w.strip_prefix("secx=").and_then(|k| k.parse::<f32>().ok()) {
            s.sec_sx = k;
        }
        if let Some(k) = w.strip_prefix("live4=").and_then(|k| k.parse::<usize>().ok()) {
            // LIVE-01: carry4x at k of 200 mockup steps
            crate::chart::set_len4(k * 5000);
            s.runs[0] = crate::data::machine_runs(0, &s.series);
        }
        if let Some(m) = w.strip_prefix("mbar=") {
            s.settings.mbar = m.into();
            s.mbar_ins = std::array::from_fn(|_| crate::motion::Anim::new(-1.0));
            s.panes.ring_jump = true;
        }
        if let Some(k) = w.strip_prefix("kind=") {
            let kind = match k {
                "batch" => Kind::Batch,
                "state" => Kind::State,
                "chart" => Kind::Chart,
                "runs" => Kind::Runs,
                "btop" => Kind::Btop,
                "term" => Kind::Term,
                _ => Kind::Health,
            };
            let f = s.panes.focus;
            if let Some(p) = s.panes.panes.get_mut(&f) {
                p.kind = kind;
            }
        }
        if *w == "solo" {
            s.panes.focus_machine(1, old);
        }
        if *w == "seeds" {
            s.chart_seeds = true;
        }
        if let Some(m) = w.strip_prefix("focus=") {
            s.settings.focus = m.into();
        }
        if let Some(m) = w.strip_prefix("motion=") {
            s.settings.motion = m.into();
            s.apply_all(false, window);
        }
    }
    let v = words[0];
    #[cfg(target_os="macos")]
    if matches!(v,"launcher"|"devices"|"onb-2") {
        let live=crate::live::client::Live::preview(cx);
        s.panes=crate::panes::Panes::empty();
        s.live=Some(live.clone());
        if v=="devices" {
            s.devices.hosts=Some(crate::live::hosts::Hosts::preview(live,cx));
            s.devices.open=true;
        }
    }
    if let Some(n) = v.strip_prefix("onb-") {
        let n = n.parse::<usize>().unwrap_or(0).min(crate::onboarding::CTA.len() - 1);
        s.start_onboarding();
        if let Some(o) = &mut s.onb {
            o.step = n;
            o.prev_step = n;
            o.enter_at = old;
            o.dots_at = old;
            o.shown_at = old;
        }
    }
    if let Some(page) = v.strip_prefix("settings-") {
        let page: &'static str = Box::leak(page.to_string().into_boxed_str());
        s.open_settings(Some(page));
        if let Some(sh) = &mut s.sheet {
            sh.opened = old;
        }
    }
}
/// v3 shot scenes, stage 2 (needs last frame's bounds).
fn v3_stage2(s: &mut Shell, v: &str, _window: &mut gpui::Window, _cx: &mut gpui::Context<Shell>) {
    let past = |ms: u64| Instant::now() - Duration::from_millis(ms);
    if v.split('+').any(|w| w == "zoom") {
        let f = s.panes.focus;
        s.panes.set_focus(f, past(2000));
        s.panes.toggle_zoom(past(2000));
    }
}
