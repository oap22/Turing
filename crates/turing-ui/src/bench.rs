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

fn key(cx: &mut AsyncWindowContext, spec: &str, ch: Option<&str>) {
    // GPUI's parser wants a 'static string; the bench sends a few dozen keys, so leak them.
    let spec: &'static str = Box::leak(spec.to_string().into_boxed_str());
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

/// The app's command modifier: ⌘ on the Mac, Ctrl elsewhere (`Shell::on_key`'s `md`).
#[cfg(target_os = "macos")]
pub const MOD: &str = "cmd";
#[cfg(not(target_os = "macos"))]
pub const MOD: &str = "ctrl";

pub fn start(out: PathBuf, platform: String, window: &mut Window, cx: &mut Context<Shell>) {
    // macOS draws no frames for a covered window, which would time every input in seconds.
    cx.activate(true);
    window.activate_window();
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
        key(cx, &format!("{MOD}-k"), None);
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
        // 6. pane open from the replica (PERF-UI-pane-open, first half)
        set_phase(&this, cx, OPEN_PHASE);
        let opens = pane_opens(&this, cx).await;
        // 7. a live Chart opened cold against turingd (second half); demo panes become live
        #[cfg(not(target_family = "wasm"))]
        let (warm, fetched) = live_chart_opens(&this, cx).await;
        #[cfg(target_family = "wasm")]
        let (warm, fetched): (Vec<u32>, Option<Vec<f64>>) = (vec![], None);
        let opens: Vec<u32> = opens.into_iter().chain(warm).collect();
        set_phase(&this, cx, 9);
        let (json, v) = this
            .update(cx, |s, _| {
                let m = s.metrics.borrow();
                // Warm opens are asked for only when turingd answered (then `fetched` is Some).
                let expected = SPLIT_OPENS + if fetched.is_some() { WARM_OPENS } else { 0 };
                (metrics::bench_json(&m, &platform, &s.backend, &s.adapter, idle_rss), verdicts_n(&m, &opens, expected, fetched.as_deref()))
            })
            .unwrap();
        let mut json = json;
        json["contract"] = serde_json::json!(v.iter().map(|x| serde_json::json!({
            "id": x.id, "value": x.value, "budget": x.budget, "status": format!("{:?}", x.status).to_uppercase(),
        })).collect::<Vec<_>>());
        let text = serde_json::to_string_pretty(&json).unwrap();
        println!("{text}");
        if let Err(e) = std::fs::write(&out, &text) {
            eprintln!("bench: cannot write {}: {e}", out.display());
        }
        this.update(cx, |s, _| {
            let m = s.metrics.borrow();
            let pan = m.frames.iter().filter(|f| f.phase == 2).count();
            if pan < 150 {
                eprintln!("bench: only {pan} frames in the 5 s pan: the window was probably covered or hidden, so timings are not the app's");
            }
            print_offenders(&m);
        })
        .ok();
        print_verdicts(&v);
        let code = exit_code(&v);
        cx.update(|_, app| app.quit()).ok();
        std::process::exit(code);
    })
    .detach();
}

/// Phase of the replica pane-open measurement (its frames count toward the frame rule).
const OPEN_PHASE: u8 = 13;

/// Pane opens the bench asks for: splits through the key path, and warm live Chart opens.
pub const SPLIT_OPENS: usize = 10;
pub const WARM_OPENS: usize = 5;

/// Pane ids restart after a reset, and hit boxes are never removed, so a new pane's close
/// tool may already have an entry from an earlier pane: clear it before any frame.
fn forget_hit(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext, id: crate::panes::PaneId) {
    this.update(cx, |s, _| s.hits.borrow_mut().remove(&format!("c-{id}"))).ok();
}

/// Frames that began after `t0` until pane `id`'s close tool was laid out (it is drawn).
/// 99 when not drawn within 500 ms, which fails the rule.
async fn wait_drawn(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext, id: crate::panes::PaneId, t0: Instant) -> u32 {
    for _ in 0..500 {
        let n = this
            .update(cx, |s, _| s.hits.borrow().contains_key(&format!("c-{id}")).then(|| s.metrics.borrow().frames_started_since(t0)))
            .ok()
            .flatten();
        // 0 frames begun cannot have drawn it: keep waiting.
        if let Some(n) = n.filter(|&n| n > 0) {
            return n as u32;
        }
        sleep(cx, Duration::from_millis(1)).await;
    }
    99
}

/// Split a pane 10 times with the real key path; for each, count the frames that began
/// after the key until the new pane's close tool was laid out (it is drawn).
async fn pane_opens(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) -> Vec<u32> {
    use crate::panes::PaneId;
    use std::collections::HashSet;
    let mut out = vec![];
    this.update(cx, |s, cx| {
        s.reset_panes();
        s.set_view(ViewKind::Panes);
        s.panes.focus_machine(0, Instant::now());
        cx.notify();
    })
    .ok();
    sleep(cx, Duration::from_millis(600)).await;
    for _ in 0..SPLIT_OPENS {
        let before: HashSet<PaneId> = this.update(cx, |s, _| s.panes.panes.keys().copied().collect()).unwrap_or_default();
        let t0 = Instant::now();
        key(cx, &format!("{MOD}-d"), None);
        let new = this.update(cx, |s, _| s.panes.panes.keys().copied().find(|k| !before.contains(k))).ok().flatten();
        let Some(id) = new else {
            let why = this.update(cx, |s, _| format!("view {:?}, {} panes, {} visible, focus {:?}", s.view, s.panes.panes.len(), s.panes.visible().len(), s.panes.focus)).unwrap_or_default();
            eprintln!("bench: {MOD}-d opened no pane ({why})");
            break; // fewer opens than asked for: the verdict fails
        };
        forget_hit(this, cx, id);
        out.push(wait_drawn(this, cx, id, t0).await);
        sleep(cx, Duration::from_millis(450)).await;
        key(cx, &format!("{MOD}-w"), None);
        sleep(cx, Duration::from_millis(600)).await;
    }
    out
}

/// Connect to turingd and let the chart data load ahead. Then 5 warm opens: a Chart beside
/// a cthulhu pane, counted in frames until drawn (its data is already here). Then 5 cold
/// opens: drop all chart data first, and time to the end of the first frame drawn after
/// all its runs' data arrived. The cold half is None when turingd does not answer.
#[cfg(not(target_family = "wasm"))]
async fn live_chart_opens(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) -> (Vec<u32>, Option<Vec<f64>>) {
    let Some(live) = live_connect(this, cx).await else { return (vec![], None) };
    // Wait for the load-ahead to finish (about 7 MB over the tailnet).
    let t_wait = Instant::now();
    while t_wait.elapsed() < Duration::from_secs(60) {
        let done = cx
            .update(|_, app| {
                let m = &live.read(app).model;
                crate::live::view::prefetch_order(m, crate::live::client::PREFETCH_CAP).iter().all(|r| m.series.contains_key(r))
            })
            .unwrap_or(false);
        if done {
            break;
        }
        sleep(cx, Duration::from_millis(100)).await;
    }
    eprintln!("bench: chart data loaded ahead in {:.1} s", t_wait.elapsed().as_secs_f64());
    let mut warm = vec![];
    for _ in 0..WARM_OPENS {
        let t0 = Instant::now();
        let Some(id) = split_chart(this, cx) else { break };
        forget_hit(this, cx, id);
        let ready = this
            .update(cx, |s, cx| {
                let pick = s.live_pick(id, cx)?;
                let m = &live.read(cx).model;
                Some(crate::live::view::chart_runs(m, &pick).iter().all(|r| m.series.contains_key(r)))
            })
            .ok()
            .flatten()
            .unwrap_or(false);
        if !ready {
            eprintln!("bench: a warm Chart open found its data missing");
        }
        let frames = wait_drawn(this, cx, id, t0).await;
        warm.push(if ready { frames } else { 99 });
        this.update(cx, |s, cx| s.close(id, cx)).ok();
        sleep(cx, Duration::from_millis(700)).await;
    }
    let cold = live_chart_cold_opens(this, cx, &live).await;
    (warm, cold)
}

/// Split a Chart in beside the first visible cthulhu pane.
#[cfg(not(target_family = "wasm"))]
fn split_chart(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) -> Option<crate::panes::PaneId> {
    use crate::panes::{Dir, Kind};
    let id = this
        .update(cx, |s, cx| {
            let vis = s.panes.visible();
            let at = *vis.iter().find(|p| s.panes.panes[*p].machine == 0)?;
            let id = s.panes.split(at, Dir::Row, Kind::Chart, Instant::now());
            cx.notify();
            id
        })
        .ok()
        .flatten();
    if id.is_none() {
        eprintln!("bench: no cthulhu pane to split");
    }
    id
}

/// Start the live connection in the bench window and wait for the first snapshot.
#[cfg(not(target_family = "wasm"))]
async fn live_connect(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) -> Option<gpui::Entity<crate::live::client::Live>> {
    use crate::live::client::Status;
    let live = this
        .update(cx, |s, cx| {
            let live = crate::live::client::Live::start(cx);
            cx.observe(&live, |_, _, cx| cx.notify()).detach();
            s.live = Some(live.clone());
            s.reset_panes();
            s.set_view(ViewKind::Panes);
            s.panes.focus_machine(0, Instant::now());
            cx.notify();
            live
        })
        .ok()?;
    let t_conn = Instant::now();
    loop {
        let ready = cx.update(|_, app| live.read(app).status == Status::Live && !live.read(app).model.runs.is_empty()).ok()?;
        if ready {
            break;
        }
        if t_conn.elapsed() > Duration::from_secs(15) {
            eprintln!("bench: no turingd within 15 s");
            return None;
        }
        sleep(cx, Duration::from_millis(50)).await;
    }
    sleep(cx, Duration::from_millis(500)).await;
    Some(live)
}

/// 5 cold opens: drop all chart data, open a Chart, time to the first frame with all of it.
#[cfg(not(target_family = "wasm"))]
async fn live_chart_cold_opens(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext, live: &gpui::Entity<crate::live::client::Live>) -> Option<Vec<f64>> {
    let mut out = vec![];
    for _ in 0..5 {
        cx.update(|_, app| live.update(app, |l, _| l.forget_series())).ok()?;
        let t0 = Instant::now();
        let Some(id) = split_chart(this, cx) else {
            out.push(f64::INFINITY); // measured as a failure, not skipped
            continue;
        };
        let mut t_data = None;
        let t_limit = Instant::now() + Duration::from_secs(10);
        while Instant::now() < t_limit {
            let done = this
                .update(cx, |s, cx| {
                    let pick = s.live_pick(id, cx)?;
                    let m = &live.read(cx).model;
                    let need = crate::live::view::chart_runs(m, &pick);
                    Some(!need.is_empty() && need.iter().all(|r| m.series.contains_key(r)))
                })
                .ok()
                .flatten()
                .unwrap_or(false);
            if done {
                t_data = Some(Instant::now());
                break;
            }
            sleep(cx, Duration::from_millis(1)).await;
        }
        let Some(td) = t_data else {
            let why = this
                .update(cx, |s, cx| {
                    let pick = s.live_pick(id, cx);
                    let m = &live.read(cx).model;
                    let need = pick.as_ref().map(|p| crate::live::view::chart_runs(m, p)).unwrap_or_default();
                    let have = need.iter().filter(|r| m.series.contains_key(r)).count();
                    format!("pick {pick:?}, {have} of {} runs loaded, visible {}", need.len(), s.panes.visible().contains(&id))
                })
                .unwrap_or_default();
            eprintln!("bench: chart data did not arrive in 10 s ({why})");
            out.push(f64::INFINITY);
            continue;
        };
        // The frame that drew the last data may have begun before this poll saw it, and
        // nothing else may change after it: ask for one more frame (overstates by <= 1 frame).
        this.update(cx, |_, cx| cx.notify()).ok();
        let mut end = None;
        for _ in 0..200 {
            end = this.update(cx, |s, _| s.metrics.borrow().first_frame_end_since(td)).ok().flatten();
            if end.is_some() {
                break;
            }
            sleep(cx, Duration::from_millis(1)).await;
        }
        out.push(end.map(|e| metrics::ms(e - t0)).unwrap_or(f64::INFINITY));
        this.update(cx, |s, cx| s.close(id, cx)).ok();
        sleep(cx, Duration::from_millis(700)).await;
    }
    Some(out)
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
    /// a key with the app's command modifier (`MOD`), e.g. `Mod("shift-d")`
    Mod(&'static str),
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
        Mod("d"),
        Wait(400),
        Mod("shift-d"),
        Wait(400),
        Mod("left"),
        Wait(250),
        Mod("up"),
        Wait(250),
        Mod("right"),
        Wait(250),
        Mod("down"),
        Wait(250),
        Mod("shift-enter"),
        Wait(400),
        Key("escape"),
        Wait(400),
        Mod("w"),
        Wait(450),
        Mod("w"),
        Wait(450),
        Mod("shift-t"),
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
        Mod("shift-]"),
        Wait(400),
        Mod("shift-]"),
        Wait(400),
        Mod("shift-["),
        Wait(400),
        Mod("y"),
        Wait(300),
        Mod("y"),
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
            Step::Mod(k) => key(cx, &format!("{MOD}-{k}"), None),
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
            let mut v: Vec<f64> = m.frames[n0..].iter().map(|f| metrics::ms(f.work())).collect();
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

// ---- contract rules (spec/contract.toml, budgets from DESIGN.md §13 / H2 0.2 / C11) ----

/// Input to the first changed frame, p99 (PERF-UI-input-to-frame).
pub const INPUT_P99_MS: f64 = 8.0;
/// Frame time p99, and no frame over the cap (PERF-UI-frame-p99).
pub const FRAME_P99_MS: f64 = 8.0;
pub const FRAME_MAX_MS: f64 = 32.0;
/// A pane opens within 1 frame from the data the app holds, and within 100 ms when its
/// data is fetched from turingd (PERF-UI-pane-open).
pub const OPEN_FRAMES: u32 = 1;
pub const OPEN_FETCHED_MS: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    /// Not measured (no input, no turingd). Never counts as a pass.
    Skip,
}

#[derive(Debug)]
pub struct Verdict {
    pub id: &'static str,
    pub value: String,
    pub budget: String,
    pub status: Status,
}

fn judge(ok: bool) -> Status {
    if ok { Status::Pass } else { Status::Fail }
}

/// Judge the three PERF-UI rules. `opens`: frames each replica pane open took to draw.
/// `fetched`: ms from opening a live Chart to the first frame with all its data, or None
/// when turingd could not be reached.
pub fn verdicts(m: &metrics::Metrics, opens: &[u32], fetched: Option<&[f64]>) -> Vec<Verdict> {
    verdicts_n(m, opens, opens.len(), fetched)
}

/// `verdicts`, where `expected` pane opens were asked for: fewer measured is a FAIL.
pub fn verdicts_n(m: &metrics::Metrics, opens: &[u32], expected: usize, fetched: Option<&[f64]>) -> Vec<Verdict> {
    let r = |x: f64| (x * 100.0).round() / 100.0;
    let mut inp: Vec<f64> = m.inputs.iter().filter(|(_, p)| *p >= 1).map(|(d, _)| metrics::ms(*d)).collect();
    // Judged on the app's own work (Owen, 2026-12-08); the wait for a display buffer is reported.
    let mut fr: Vec<f64> = m.frames.iter().filter(|f| f.phase >= 1).map(|f| metrics::ms(f.work())).collect();
    let mut wait: Vec<f64> = m.frames.iter().filter(|f| f.phase >= 1).map(|f| metrics::ms(f.wait())).collect();
    let mut shown: Vec<f64> = m.inputs_shown.iter().filter(|(_, p)| *p >= 1).map(|(d, _)| metrics::ms(*d)).collect();
    let (dropped, moving, _) = metrics::dropped(m);
    let mut out = vec![];

    out.push(if inp.is_empty() {
        Verdict { id: "PERF-UI-input-to-frame", value: "no inputs".into(), budget: format!("p99 <= {INPUT_P99_MS} ms"), status: Status::Skip }
    } else {
        let (p50, p99) = (metrics::pct(&mut inp, 50.0), metrics::pct(&mut inp, 99.0));
        Verdict {
            id: "PERF-UI-input-to-frame",
            value: format!("p99 {} ms (p50 {}, n {}); to present p50 {} ms", r(p99), r(p50), inp.len(), r(metrics::pct(&mut shown, 50.0))),
            budget: format!("p99 <= {INPUT_P99_MS} ms"),
            status: judge(p99 <= INPUT_P99_MS),
        }
    });

    out.push(if fr.is_empty() {
        Verdict { id: "PERF-UI-frame-p99", value: "no frames".into(), budget: String::new(), status: Status::Skip }
    } else {
        let (p99, max) = (metrics::pct(&mut fr, 99.0), fr.iter().cloned().fold(0.0, f64::max));
        let over = fr.iter().filter(|&&x| x > FRAME_MAX_MS).count();
        Verdict {
            id: "PERF-UI-frame-p99",
            value: format!(
                "work p99 {} ms, max {} ms, {over} over {FRAME_MAX_MS} ms (n {}); display wait p50 {} ms; dropped {dropped} of {moving} moving",
                r(p99),
                r(max),
                fr.len(),
                r(metrics::pct(&mut wait, 50.0))
            ),
            budget: format!("p99 <= {FRAME_P99_MS} ms, none over {FRAME_MAX_MS} ms"),
            status: judge(p99 <= FRAME_P99_MS && max <= FRAME_MAX_MS),
        }
    });

    let budget = format!("<= {OPEN_FRAMES} frame from the replica, <= {OPEN_FETCHED_MS} ms fetched");
    let worst = opens.iter().copied().max();
    let mut fetched_v: Vec<f64> = fetched.map(<[f64]>::to_vec).unwrap_or_default();
    let fetched_max = fetched_v.iter().cloned().fold(f64::NAN, f64::max);
    let short = opens.len() < expected;
    let replica = match worst {
        Some(w) => format!("replica worst {w} frame(s) ({} of {expected} opens)", opens.len()),
        None => "replica not measured".into(),
    };
    let fetch = match fetched {
        Some(_) if !fetched_v.is_empty() => format!("fetched max {} ms, p50 {} ms (n {})", r(fetched_max), r(metrics::pct(&mut fetched_v, 50.0)), fetched_v.len()),
        _ => "fetched not measured (no turingd)".into(),
    };
    let status = match (worst, fetched.filter(|f| !f.is_empty())) {
        _ if short => Status::Fail,
        (Some(w), _) if w > OPEN_FRAMES => Status::Fail,
        (_, Some(_)) if fetched_max > OPEN_FETCHED_MS => Status::Fail,
        (Some(_), Some(_)) => Status::Pass,
        _ => Status::Skip,
    };
    out.push(Verdict { id: "PERF-UI-pane-open", value: format!("{replica}; {fetch}"), budget, status });
    out
}

/// 0 = all pass, 1 = any FAIL, 3 = nothing failed but something was not measured.
pub fn exit_code(v: &[Verdict]) -> i32 {
    if v.iter().any(|x| x.status == Status::Fail) {
        1
    } else if v.iter().any(|x| x.status == Status::Skip) {
        3
    } else {
        0
    }
}

/// Where the time went: frames over the cap and inputs over budget, by bench phase
/// (1 idle, 2 pan, 3 agents, 4 palette, 10 animations, 13 pane open).
pub fn print_offenders(m: &metrics::Metrics) {
    use std::collections::BTreeMap;
    let mut slow_frames: BTreeMap<u8, Vec<f64>> = BTreeMap::new();
    for f in m.frames.iter().filter(|f| f.phase >= 1) {
        let d = metrics::ms(f.work());
        if d > FRAME_P99_MS {
            slow_frames.entry(f.phase).or_default().push(d);
        }
    }
    let mut slow_inputs: BTreeMap<u8, Vec<f64>> = BTreeMap::new();
    for (d, p) in m.inputs.iter().filter(|(_, p)| *p >= 1) {
        let d = metrics::ms(*d);
        if d > INPUT_P99_MS {
            slow_inputs.entry(*p).or_default().push(d);
        }
    }
    let show = |v: &Vec<f64>| {
        let mut v = v.clone();
        v.sort_by(|a, b| b.partial_cmp(a).unwrap());
        v.iter().take(5).map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(", ")
    };
    for (p, v) in &slow_frames {
        eprintln!("bench: phase {p}: {} frames over {FRAME_P99_MS} ms, worst {}", v.len(), show(v));
    }
    for (p, v) in &slow_inputs {
        eprintln!("bench: phase {p}: {} inputs over {INPUT_P99_MS} ms, worst {}", v.len(), show(v));
    }
}

pub fn print_verdicts(v: &[Verdict]) {
    for x in v {
        let s = match x.status {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Skip => "SKIP",
        };
        println!("{s}  {}  {}  budget {}", x.id, x.value, x.budget);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::{Frame, Metrics};

    /// `n` frames of `ms` each, in phase 1, back to back.
    fn metrics(frame_ms: &[f64], input_ms: &[f64]) -> Metrics {
        let t0 = Instant::now();
        let mut m = Metrics::default();
        let mut t = t0;
        for &f in frame_ms {
            let end = t + Duration::from_secs_f64(f / 1000.0);
            m.frames.push(Frame { start: t, end, work_end: end, phase: 1, anim: false });
            t = end;
        }
        m.inputs = input_ms.iter().map(|&x| (Duration::from_secs_f64(x / 1000.0), 1)).collect();
        m
    }

    fn status(v: &[Verdict], id: &str) -> Status {
        v.iter().find(|x| x.id == id).unwrap().status
    }

    #[test]
    fn a_fast_run_passes_every_rule() {
        let m = metrics(&[4.0; 200], &[3.0; 50]);
        let v = verdicts(&m, &[1; 10], Some(&[60.0, 70.0, 80.0, 90.0, 95.0]));
        assert_eq!(v.iter().map(|x| x.id).collect::<Vec<_>>(), ["PERF-UI-input-to-frame", "PERF-UI-frame-p99", "PERF-UI-pane-open"]);
        assert!(v.iter().all(|x| x.status == Status::Pass), "{v:?}");
        assert_eq!(exit_code(&v), 0);
    }

    #[test]
    fn frame_and_input_rules_judge_the_apps_work_not_the_wait_for_the_display() {
        // 3 ms of work, then 13 ms waiting for a display buffer, each frame.
        let mut m = Metrics::default();
        m.phase = 1;
        let t0 = Instant::now();
        let at = |x: f64| t0 + Duration::from_secs_f64(x / 1000.0);
        for i in 0..200 {
            let s = 17.0 * i as f64;
            m.input(at(s));
            m.frame_begin(at(s));
            m.paint_done(at(s + 3.0));
            m.frame_end(at(s + 16.0));
        }
        let v = verdicts(&m, &[1; 10], Some(&[50.0]));
        assert_eq!(status(&v, "PERF-UI-frame-p99"), Status::Pass, "{v:?}");
        assert_eq!(status(&v, "PERF-UI-input-to-frame"), Status::Pass, "{v:?}");
        let frame = v.iter().find(|x| x.id == "PERF-UI-frame-p99").unwrap();
        assert!(frame.value.contains("display wait p50 13 ms"), "{}", frame.value);
    }

    #[test]
    fn one_frame_over_32_ms_fails_even_with_a_low_p99() {
        let mut f = vec![4.0; 999];
        f.push(40.0);
        let v = verdicts(&metrics(&f, &[3.0; 50]), &[1; 10], Some(&[50.0]));
        assert_eq!(status(&v, "PERF-UI-frame-p99"), Status::Fail);
        assert_eq!(exit_code(&v), 1);
    }

    #[test]
    fn slow_input_fails_input_to_frame() {
        let v = verdicts(&metrics(&[4.0; 200], &[12.0; 50]), &[1; 10], Some(&[50.0]));
        assert_eq!(status(&v, "PERF-UI-input-to-frame"), Status::Fail);
        assert_eq!(status(&v, "PERF-UI-frame-p99"), Status::Pass);
    }

    #[test]
    fn a_pane_that_needs_two_frames_or_a_slow_fetch_fails_pane_open() {
        let m = metrics(&[4.0; 200], &[3.0; 50]);
        assert_eq!(status(&verdicts(&m, &[1, 2, 1], Some(&[50.0])), "PERF-UI-pane-open"), Status::Fail);
        assert_eq!(status(&verdicts(&m, &[1, 1, 1], Some(&[50.0, 140.0])), "PERF-UI-pane-open"), Status::Fail);
    }

    #[test]
    fn fewer_pane_opens_than_asked_for_fails() {
        // The key path opened nothing (as Ctrl on the Mac did): 5 other opens must not pass it.
        let m = metrics(&[4.0; 200], &[3.0; 50]);
        let v = verdicts_n(&m, &[1; 5], 15, Some(&[50.0]));
        assert_eq!(status(&v, "PERF-UI-pane-open"), Status::Fail);
        assert!(v[2].value.contains("5 of 15"), "{}", v[2].value);
    }

    #[test]
    fn nothing_measured_is_not_a_pass() {
        // No turingd: the fetched half of pane-open is not measured.
        let m = metrics(&[4.0; 200], &[3.0; 50]);
        let v = verdicts(&m, &[1; 10], None);
        assert_eq!(status(&v, "PERF-UI-pane-open"), Status::Skip);
        assert_eq!(exit_code(&v), 3);
        // No inputs or no pane opens at all: not measured either.
        let v = verdicts(&metrics(&[4.0; 200], &[]), &[], Some(&[50.0]));
        assert_eq!(status(&v, "PERF-UI-input-to-frame"), Status::Skip);
        assert_eq!(status(&v, "PERF-UI-pane-open"), Status::Skip);
    }
}

/// Exercise the native window without reading or saving the operator's layout.
#[cfg(feature = "shot")]
pub fn workspace_check(window: &mut Window, cx: &mut Context<Shell>) {
    use crate::panes::Kind;
    cx.spawn_in(window, async move |this, cx| {
        for step in 0..crate::onboarding::CTA.len() {
            sleep(cx, Duration::from_millis(800)).await;
            this.update(cx, |s, _| assert_eq!(s.onb.as_ref().map(|o| o.step), Some(step))).unwrap();
            key(cx, "enter", None);
        }
        sleep(cx, Duration::from_millis(1000)).await;
        this.update(cx, |s, _| {
            assert!(s.settings.onboarded && s.onb.is_none());
            assert!(s.panes.visible().is_empty());
        }).unwrap();
        for (query, kind) in [("runs", Kind::Runs), ("chart", Kind::Chart), ("health", Kind::Health)] {
            key(cx, &format!("{MOD}-n"), None);
            for ch in query.chars() {
                key(cx, &ch.to_string(), Some(&ch.to_string()));
            }
            key(cx, "enter", None);
            sleep(cx, Duration::from_millis(500)).await;
            this.update(cx, |s, _| {
                assert_eq!(s.panes.panes[&s.panes.focus].kind, kind);
                assert!(s.panes.visible().contains(&s.panes.focus));
            }).unwrap();
        }
        key(cx, &format!("{MOD}-k"), None);
        sleep(cx, Duration::from_millis(350)).await;
        this.update(cx, |s, _| {
            assert!(s.palette.is_some());
            assert!(!s.acts().iter().any(|a| matches!(a.0, "client.reconnect_demo" | "client.view.agents" | "~")));
        }).unwrap();
        key(cx, "escape", None);
        key(cx, &format!("{MOD}-w"), None);
        sleep(cx, Duration::from_millis(600)).await;
        this.update(cx, |s, _| {
            assert!(s.palette.is_none());
            assert_eq!(s.panes.visible().len(), 2);
            let mut restored = crate::panes::Panes::empty();
            restored.restore(&s.panes.layout());
            assert_eq!(restored.layout(), s.panes.layout());
        }).unwrap();
        #[cfg(target_os = "macos")]
        {
            key(cx, &format!("{MOD}-d"), None);
            sleep(cx, Duration::from_millis(300)).await;
            this.update(cx, |s, _| assert!(s.devices.open)).unwrap();
            if let Ok(name) = std::env::var("TURING_CHECK_DASHBOARD") {
                for _ in 0..100 {
                    if this.update(cx, |s, cx| !s.devices.hosts.as_ref().unwrap().read(cx).scanning).unwrap() {break}
                    sleep(cx, Duration::from_millis(100)).await;
                }
                this.update(cx, |s,cx|{
                    let i=s.devices.hosts.as_ref().unwrap().read(cx).hosts.iter().position(|h|h.device.name()==name).unwrap();
                    s.connect_device(i,false,cx);
                    assert!(!s.devices.open);
                    assert_eq!(s.panes.panes[&s.panes.focus].kind, Kind::Runs);
                }).unwrap();
                sleep(cx, Duration::from_secs(2)).await;
                this.update(cx, |s,cx|{
                    let live=s.live.as_ref().unwrap().read(cx);
                    assert_eq!(live.status,crate::live::client::Status::Live);
                    println!("dashboard check: {} real runs",live.model.runs.len());
                }).unwrap();
            } else {
                key(cx, "escape", None);
                this.update(cx, |s, _| assert!(!s.devices.open)).unwrap();
            }
        }
        println!("workspace-check: onboarding, pane search, splits, command palette, close and restore passed");
        std::process::exit(0);
    }).detach();
}
