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
    let b = this.update(cx, |s, _| s.chart_bounds.get()).unwrap();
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
        key(cx, "ctrl-2", None);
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
            s.notice = Some(crate::shell::Notice {
                text: format!("Pan bench: {n} frames · frame p50 {p50:.2} ms · p99 {p99:.2} ms"),
                undo: None,
                start: Instant::now(),
                dur: Duration::from_secs(6),
            });
            cx.notify();
        })
        .ok();
    })
    .detach();
}
