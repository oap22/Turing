//! `--bench out.json`: the fixed script from SPEC.md, driven through
//! `Window::dispatch_event`, the same entry point the platform layer calls for
//! real mouse and keyboard events (hit-testing, hover, listeners all run).

use crate::metrics;
use crate::shell::{Shell, ViewKind};
use gpui::{
    AsyncWindowContext, Context, KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PlatformInput, Point, ScrollDelta, ScrollEvent, TouchPhase, WeakEntity, Window, point, px,
};
use std::path::PathBuf;
use std::time::Duration;
use web_time::Instant;

async fn sleep(cx: &mut AsyncWindowContext, d: Duration) {
    cx.background_executor().timer(d).await;
}

fn send(cx: &mut AsyncWindowContext, ev: PlatformInput) {
    cx.update(|window, app| {
        window.dispatch_event(ev, app);
    })
    .ok();
}

fn mv(cx: &mut AsyncWindowContext, p: Point<gpui::Pixels>, pressed: bool) {
    send(cx, PlatformInput::MouseMove(MouseMoveEvent { position: p, pressed_button: pressed.then_some(MouseButton::Left), modifiers: Modifiers::default() }));
}

fn down(cx: &mut AsyncWindowContext, p: Point<gpui::Pixels>) {
    send(cx, PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: p, modifiers: Modifiers::default(), click_count: 1, first_mouse: false }));
}

fn up(cx: &mut AsyncWindowContext, p: Point<gpui::Pixels>) {
    send(cx, PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: p, modifiers: Modifiers::default(), click_count: 1 }));
}

async fn click(cx: &mut AsyncWindowContext, p: Point<gpui::Pixels>) {
    mv(cx, p, false);
    sleep(cx, Duration::from_millis(16)).await;
    down(cx, p);
    sleep(cx, Duration::from_millis(30)).await;
    up(cx, p);
}

fn key(cx: &mut AsyncWindowContext, spec: &'static str, ch: Option<&str>) {
    let mut ks = Keystroke::parse(spec).expect("keystroke");
    ks.key_char = ch.map(|s| s.to_string());
    send(cx, PlatformInput::KeyDown(KeyDownEvent { keystroke: ks, is_held: false, prefer_character_input: false }));
}

fn set_phase(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext, p: u8) {
    this.update(cx, |s, _| s.metrics.borrow_mut().phase = p).ok();
}

async fn pan_phase(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) {
    let Some(b) = this.update(cx, |s, _| s.chart_bounds()).ok().flatten() else {
        eprintln!("bench: no chart pane");
        return;
    };
    let cy = b.origin.y + b.size.height / 2.0;
    let cx0 = f32::from(b.origin.x + b.size.width / 2.0);
    // 300 px/s, back and forth over 375 px so the pointer stays inside the window.
    let start = cx0 - 187.0;
    down(cx, point(px(start), cy));
    let t0 = Instant::now();
    loop {
        sleep(cx, Duration::from_millis(4)).await;
        let t = t0.elapsed().as_secs_f32();
        if t >= 5.0 {
            break;
        }
        let d = (t * 300.0) % 750.0;
        let x = if d < 375.0 { start + d } else { start + 750.0 - d };
        mv(cx, point(px(x), cy), true);
    }
    up(cx, point(px(start), cy));
    // 20 wheel steps about the centre: 10 in, 10 out.
    for i in 0..20 {
        let dy = if i < 10 { 1.0 } else { -1.0 };
        send(
            cx,
            PlatformInput::Scroll(ScrollEvent {
                position: point(px(cx0), cy),
                delta: ScrollDelta::Lines(point(0.0, dy)),
                touch_phase: TouchPhase::Moved,
                ..Default::default()
            }),
        );
        sleep(cx, Duration::from_millis(30)).await;
    }
}

pub fn start(out: PathBuf, platform: String, window: &mut Window, cx: &mut Context<Shell>) {
    cx.spawn_in(window, async move |this, cx| {
        sleep(cx, Duration::from_millis(300)).await; // first frames, font atlas warm-up
        // v2's initial layout has no Chart pane: split one in (Runs' "split right" tool) so phase 2 can pan it.
        this.update(cx, |s, cx| {
            s.ensure_chart();
            cx.notify();
        })
        .ok();
        sleep(cx, Duration::from_millis(500)).await;
        // 1. idle 2 s
        set_phase(&this, cx, 1);
        sleep(cx, Duration::from_secs(2)).await;
        let idle_rss = metrics::rss_mb();
        // 2. pan 5 s + 20 wheel events
        set_phase(&this, cx, 2);
        pan_phase(&this, cx).await;
        sleep(cx, Duration::from_millis(200)).await;
        // 3. agents: approve one, delete one, wait 1.5 s
        set_phase(&this, cx, 3);
        key(cx, VIEW_AGENTS, None);
        sleep(cx, Duration::from_millis(400)).await;
        let ok = this.update(cx, |s, _| s.hits.borrow().get("ok-gh").copied()).ok().flatten();
        if let Some(b) = ok {
            click(cx, b.center()).await;
        } else {
            eprintln!("bench: approve button not found");
        }
        sleep(cx, Duration::from_millis(1100)).await; // 340 ms delay + 624 ms flight
        // hover the "nan" card so its × shows, then click it
        let card = this.update(cx, |s, _| s.board.visuals(Instant::now()).get("nan").copied()).ok().flatten();
        if let Some(r) = card {
            mv(cx, point(px(r.x + r.w / 2.0), px(r.y + 40.0)), false);
            sleep(cx, Duration::from_millis(100)).await;
            let del = this.update(cx, |s, _| s.hits.borrow().get("del-nan").copied()).ok().flatten();
            if let Some(b) = del {
                click(cx, b.center()).await;
            } else {
                eprintln!("bench: delete button not found");
            }
        }
        sleep(cx, Duration::from_millis(1500)).await;
        // 4. palette, type "res" one key every 50 ms
        set_phase(&this, cx, 4);
        key(cx, "ctrl-k", None);
        for ch in ["r", "e", "s"] {
            sleep(cx, Duration::from_millis(50)).await;
            let spec: &'static str = match ch { "r" => "r", "e" => "e", _ => "s" };
            key(cx, spec, Some(ch));
        }
        sleep(cx, Duration::from_millis(400)).await;
        key(cx, "escape", None);
        // 5. v2 animation script, twice
        for _ in 0..2 {
            run_steps(&this, cx, &anim_steps()).await;
        }
        set_phase(&this, cx, 9);
        let json = this
            .update(cx, |s, _| metrics::bench_json(&s.metrics.borrow(), &platform, &s.backend, &s.adapter, idle_rss))
            .unwrap();
        let text = serde_json::to_string_pretty(&json).unwrap();
        println!("{text}");
        if let Err(e) = std::fs::write(&out, &text) {
            eprintln!("bench: cannot write {}: {e}", out.display());
        }
        cx.update(|_, app| app.quit()).ok();
    })
    .detach();
}

#[cfg(target_os = "macos")]
pub const VIEW_PANES: &str = "cmd-1";
#[cfg(target_os = "macos")]
pub const VIEW_AGENTS: &str = "cmd-2";
#[cfg(not(target_os = "macos"))]
pub const VIEW_PANES: &str = "alt-1";
#[cfg(not(target_os = "macos"))]
pub const VIEW_AGENTS: &str = "alt-2";

/// One step of the v2 animation script (SPEC-v2.md section 4).
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Key(&'static str),
    /// click a pane tool ("btop" / "health") on a Health or btop pane
    Tool(&'static str),
    Wait(u64),
    ResetPanes,
    Phase(u8),
}

/// split right, split down, focus moves x4, zoom, unzoom, close x2, undo close, Health→btop,
/// btop→Health, machine bar cthulhu, then All, Panes→Agents→Panes (with the stagger);
/// v2.1: open session, Ctrl+Shift+] twice, Ctrl+Shift+[ once, quick look on and off, close session.
pub fn anim_steps() -> Vec<Step> {
    use Step::*;
    vec![
        ResetPanes,
        Wait(400),
        Phase(metrics::ANIM_PHASE),
        Key("ctrl-d"),
        Wait(400),
        Key("ctrl-shift-d"),
        Wait(400),
        Key("ctrl-left"),
        Wait(250),
        Key("ctrl-up"),
        Wait(250),
        Key("ctrl-right"),
        Wait(250),
        Key("ctrl-down"),
        Wait(250),
        Key("ctrl-shift-enter"),
        Wait(400),
        Key("escape"),
        Wait(400),
        Key("ctrl-w"),
        Wait(450),
        Key("ctrl-w"),
        Wait(450),
        Key("ctrl-shift-t"),
        Wait(400),
        Tool("btop"),
        Wait(500),
        Tool("health"),
        Wait(500),
        Key("ctrl-2"),
        Wait(400),
        Key("ctrl-1"),
        Wait(400),
        Key(VIEW_AGENTS),
        Wait(450),
        Key(VIEW_PANES),
        Wait(1200),
        // v2.1: open a run from the board, tabs, quick look, close
        Key(VIEW_AGENTS),
        Wait(450),
        Tool("card-mc"),
        Wait(1300),
        Key("ctrl-shift-]"),
        Wait(400),
        Key("ctrl-shift-]"),
        Wait(400),
        Key("ctrl-shift-["),
        Wait(400),
        Key("ctrl-y"),
        Wait(300),
        Key("ctrl-y"),
        Wait(300),
        Key("escape"),
        Wait(900),
        Phase(11),
    ]
}

/// Where to click for a `Tool` step: prefer cthulhu's Health/btop pane, else any.
pub fn tool_bounds(s: &Shell, tool: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    use crate::panes::Kind;
    if tool != "btop" && tool != "health" {
        return s.hits.borrow().get(tool).copied();
    }
    let want = if tool == "btop" { Kind::Health } else { Kind::Btop };
    let vis = s.panes.visible();
    let mut ids: Vec<_> = s.panes.panes.values().filter(|p| p.kind == want && vis.contains(&p.id)).map(|p| (p.machine, p.id)).collect();
    ids.sort();
    let id = ids.first()?.1;
    s.hits.borrow().get(&format!("{tool}-{id}")).copied()
}

pub async fn run_steps(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext, steps: &[Step]) {
    for st in steps {
        match *st {
            Step::Key(k) => key(cx, k, None),
            Step::Wait(ms) => sleep(cx, Duration::from_millis(ms)).await,
            Step::Phase(p) => set_phase(this, cx, p),
            Step::ResetPanes => {
                this.update(cx, |s, cx| {
                    s.reset_panes();
                    s.set_view(ViewKind::Panes);
                    s.panes.focus_machine(0, Instant::now());
                    cx.notify();
                })
                .ok();
            }
            Step::Tool(t) => {
                let b = this.update(cx, |s, _| tool_bounds(s, t)).ok().flatten();
                match b {
                    Some(b) => click(cx, b.center()).await,
                    None => eprintln!("bench: tool {t} not found"),
                }
            }
        }
    }
}

/// Palette action "Run animation benchmark": the anim script once, result in a notice.
pub fn start_anim_only(window: &mut Window, cx: &mut Context<Shell>) {
    cx.spawn_in(window, async move |this, cx| {
        sleep(cx, Duration::from_millis(200)).await;
        let mut steps = anim_steps();
        steps.retain(|s| !matches!(s, Step::Phase(_)));
        set_phase(&this, cx, 12);
        run_steps(&this, cx, &steps).await;
        this.update(cx, |s, cx| {
            let j = metrics::anim_json(&s.metrics.borrow(), 12);
            s.metrics.borrow_mut().phase = 0;
            let text = format!(
                "Anim bench: {} frames · p50 {} ms · p99 {} ms · dropped {} · first motion p50 {} ms",
                j["frames"], j["frame_ms_p50"], j["frame_ms_p99"], j["dropped"], j["input_to_first_motion_ms_p50"]
            );
            s.notify_text(text, None, Duration::from_secs(8), cx);
            cx.notify();
        })
        .ok();
    })
    .detach();
}

/// Palette action "Run chart pan benchmark": only phase 2, result shown in the overlay/notice.
pub fn start_pan_only(window: &mut Window, cx: &mut Context<Shell>) {
    cx.spawn_in(window, async move |this, cx| {
        let n0 = this.update(cx, |s, _| {
            s.overlay = true;
            s.view = ViewKind::Panes;
            s.metrics.borrow().frames.len()
        }).unwrap_or(0);
        sleep(cx, Duration::from_millis(200)).await;
        pan_phase(&this, cx).await;
        this.update(cx, |s, cx| {
            let m = s.metrics.borrow();
            let mut v: Vec<f64> = m.frames[n0..].iter().map(|f| metrics::ms(f.end - f.start)).collect();
            let n = v.len();
            let p50 = metrics::pct(&mut v, 50.0);
            let p99 = metrics::pct(&mut v, 99.0);
            drop(m);
            s.notify_text(format!("Pan bench: {n} frames · frame p50 {p50:.2} ms · p99 {p99:.2} ms"), None, Duration::from_secs(6), cx);
            cx.notify();
        })
        .ok();
    })
    .detach();
}
