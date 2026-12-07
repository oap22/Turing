//! The `--bench` script (SPEC "Measurements"), native only.
//!
//! A script thread produces synthetic `egui::Event`s with the time they were
//! made, into a queue. `App::raw_input_hook` drains the queue into the frame's
//! `RawInput` (the same list egui-winit fills from real OS events), so the
//! events go through egui's normal input handling: pointer state, drag
//! detection, hit testing, key handling.

use egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, Vec2, pos2};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use web_time::Instant;

#[derive(Default, Clone, Copy)]
pub struct Targets {
    pub chart: Option<Pos2>,
    pub approve: Option<Pos2>,
    pub del_card: Option<Pos2>,
    pub del_x: Option<Pos2>,
    pub runs_title: Option<Pos2>,
    pub health_title: Option<Pos2>,
    pub health_tool: Option<Pos2>,
    pub open_card: Option<Pos2>,
}

#[derive(Default)]
pub struct Shared {
    pub queue: Mutex<VecDeque<(Instant, Event)>>,
    pub phase: AtomicU8,
    pub targets: Mutex<Targets>,
    pub idle_rss_mb: Mutex<f64>,
    pub done: AtomicBool,
}

pub fn rss_mb() -> f64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = std::fs::read_to_string("/proc/self/status") {
            for l in s.lines() {
                if let Some(r) = l.strip_prefix("VmRSS:") {
                    let kb: f64 = r.trim().trim_end_matches("kB").trim().parse().unwrap_or(0.0);
                    return kb / 1024.0;
                }
            }
        }
        0.0
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        unsafe {
            let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) != 0 {
                return c.WorkingSetSize as f64 / (1024.0 * 1024.0);
            }
        }
        0.0
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        0.0
    }
}

struct Script {
    sh: Arc<Shared>,
    ctx: egui::Context,
}

impl Script {
    fn push(&self, e: Event) {
        self.sh.queue.lock().unwrap().push_back((Instant::now(), e));
        self.ctx.request_repaint();
    }
    fn sleep_until(&self, t: Instant) {
        loop {
            let now = Instant::now();
            if now >= t {
                return;
            }
            let d = t - now;
            if d > Duration::from_micros(1500) {
                std::thread::sleep(d - Duration::from_micros(1000));
            } else {
                std::hint::spin_loop();
            }
        }
    }
    fn wait(&self, s: f64) {
        self.sleep_until(Instant::now() + Duration::from_secs_f64(s));
    }
    fn click(&self, p: Pos2) {
        self.push(Event::PointerMoved(p));
        self.wait(0.12);
        self.push(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        self.wait(0.06);
        self.push(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    }
    fn key(&self, key: Key, m: Modifiers) {
        self.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m });
        self.wait(0.01);
        self.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: m });
    }
    fn targets(&self) -> Targets {
        *self.sh.targets.lock().unwrap()
    }

    fn pan_and_zoom(&self) {
        self.sh.phase.store(2, Ordering::SeqCst);
        let c = self.targets().chart.unwrap_or(pos2(1000.0, 480.0));
        let x0 = c.x - 150.0;
        let start = pos2(x0, c.y);
        self.push(Event::PointerMoved(start));
        self.wait(0.02);
        self.push(Event::PointerButton { pos: start, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        // 5 s, one move every 4 ms, 300 px/s: a 300 px zigzag (1 s each way).
        let t0 = Instant::now();
        let mut last = start;
        for i in 1..=1250u32 {
            self.sleep_until(t0 + Duration::from_micros(4000 * i as u64));
            let t = i as f32 * 0.004;
            let ph = t % 2.0;
            let off = if ph < 1.0 { ph * 300.0 } else { (2.0 - ph) * 300.0 };
            last = pos2(x0 + off, c.y);
            self.push(Event::PointerMoved(last));
        }
        self.push(Event::PointerButton { pos: last, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        self.wait(0.05);
        // 20 wheel events: 10 in, 10 out, 50 ms apart
        for i in 0..20 {
            let dy = if i < 10 { 60.0 } else { -60.0 };
            self.push(Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: Vec2::new(0.0, dy),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            });
            self.wait(0.05);
        }
        self.wait(0.1);
    }

    fn key_m(&self, key: Key, m: Modifiers, wait: f64) {
        self.key(key, m);
        self.wait(wait);
    }

    /// v2: make a Chart pane (focus cthulhu's Runs, Ctrl+D) so v1's pan phase has a chart.
    fn setup_chart(&self) {
        if let Some(p) = self.targets().runs_title {
            self.click(p);
        }
        self.wait(0.2);
        self.key_m(Key::D, Modifiers::COMMAND, 0.6);
        // make the chart big enough for v1's 300 px zigzag: show only cthulhu, zoom the chart
        self.key_m(Key::Num2, Modifiers::ALT, 0.5);
        self.key_m(Key::Enter, Modifiers { shift: true, ..Modifiers::COMMAND }, 0.6);
    }

    /// v2 anim script (SPEC-v2 §4), one pass.
    fn anim_pass(&self) {
        let ctrl = Modifiers::COMMAND;
        let cs = Modifiers { shift: true, ..Modifiers::COMMAND };
        let alt = Modifiers::ALT;
        // start from cthulhu's Health
        if let Some(p) = self.targets().health_title {
            self.click(p);
        }
        self.wait(0.4);
        self.key_m(Key::D, ctrl, 0.5); // split right
        self.key_m(Key::D, cs, 0.5); // split down
        for k in [Key::ArrowLeft, Key::ArrowRight, Key::ArrowDown, Key::ArrowUp] {
            self.key_m(k, ctrl, 0.4); // focus moves
        }
        self.key_m(Key::Enter, cs, 0.5); // zoom
        self.key_m(Key::Escape, Modifiers::NONE, 0.5); // unzoom
        self.key_m(Key::W, ctrl, 0.5); // close
        self.key_m(Key::W, ctrl, 0.5); // close
        self.key_m(Key::T, cs, 0.5); // undo close
        // Health -> btop -> Health with the pane tool
        if let Some(p) = self.targets().health_title {
            self.push(Event::PointerMoved(p));
            self.wait(0.25);
        }
        if let Some(p) = self.targets().health_tool {
            self.click(p);
            self.wait(0.6);
        }
        if let Some(p) = self.targets().health_tool {
            self.click(p);
            self.wait(0.6);
        }
        self.key_m(Key::Num2, alt, 0.5); // machine bar: cthulhu
        self.key_m(Key::Num1, alt, 0.6); // All
        self.key_m(Key::Num2, ctrl, 0.5); // Panes -> Agents
        self.key_m(Key::Num1, ctrl, 1.4); // -> Panes, with the stagger
        // v2.1 (SPEC-v2 §6): open a run, switch tabs, quick look, close the run
        self.key_m(Key::Num2, ctrl, 0.6); // -> Agents
        if let Some(p) = self.targets().open_card {
            self.click(p); // card expand
            self.wait(1.3);
        }
        self.key_m(Key::CloseBracket, cs, 0.5); // -> Batch
        self.key_m(Key::CloseBracket, cs, 0.5); // -> Runs
        self.key_m(Key::OpenBracket, cs, 0.5); // -> Batch
        self.key_m(Key::Y, ctrl, 0.5); // quick look on
        self.key_m(Key::Y, ctrl, 0.5); // quick look off
        self.key_m(Key::Escape, Modifiers::NONE, 1.0); // close the run (reverse expand)
        self.key_m(Key::Num1, ctrl, 1.4); // -> Panes for the next pass
    }

    fn run_full(&self) {
        self.setup_chart();
        self.sh.phase.store(1, Ordering::SeqCst);
        self.wait(2.0);
        *self.sh.idle_rss_mb.lock().unwrap() = rss_mb();
        self.pan_and_zoom();
        // phase 3: agents, approve one, delete one
        self.sh.phase.store(3, Ordering::SeqCst);
        self.key(Key::Num2, Modifiers::COMMAND);
        self.wait(0.45);
        if let Some(p) = self.targets().approve {
            self.click(p);
        }
        self.wait(1.0);
        if let Some(p) = self.targets().del_card {
            self.push(Event::PointerMoved(p));
            self.wait(0.15);
            if let Some(x) = self.targets().del_x {
                self.click(x);
            }
        }
        self.wait(1.5);
        // phase 4: palette, type "res"
        self.sh.phase.store(4, Ordering::SeqCst);
        self.key(Key::K, Modifiers::COMMAND);
        for ch in ["r", "e", "s"] {
            self.wait(0.05);
            self.push(Event::Text(ch.into()));
        }
        self.wait(0.5);
        // phase 6: v2 animations (twice), after closing the palette and returning to Panes
        self.key_m(Key::Escape, Modifiers::NONE, 0.2);
        self.key_m(Key::Num1, Modifiers::COMMAND, 1.5);
        self.key_m(Key::Escape, Modifiers::NONE, 0.4); // unzoom the chart
        self.key_m(Key::Num1, Modifiers::ALT, 0.6); // all machines again
        self.sh.phase.store(6, Ordering::SeqCst);
        self.anim_pass();
        self.anim_pass();
        self.sh.phase.store(5, Ordering::SeqCst);
        self.sh.done.store(true, Ordering::SeqCst);
        self.ctx.request_repaint();
    }

    fn run_pan_only(&self) {
        self.pan_and_zoom();
        self.sh.phase.store(5, Ordering::SeqCst);
        self.sh.done.store(true, Ordering::SeqCst);
        self.ctx.request_repaint();
    }
}

pub fn spawn(ctx: egui::Context, pan_only: bool) -> Arc<Shared> {
    let sh = Arc::new(Shared::default());
    let s = Script { sh: sh.clone(), ctx };
    std::thread::spawn(move || {
        // let the window settle first
        std::thread::sleep(Duration::from_millis(if pan_only { 100 } else { 800 }));
        if pan_only { s.run_pan_only() } else { s.run_full() }
    });
    sh
}

/// One frame's record.
#[derive(Clone)]
pub struct FrameRec {
    pub start: Instant,
    pub cpu_ms: f64, // NaN until known (eframe reports it one frame later)
    pub phase: u8,
    pub reflected: Vec<Instant>,
    /// an animation (v2 panes/view) was running in this frame
    pub anim: bool,
    /// anim-phase inputs whose first visible motion is in this frame
    pub motion: Vec<Instant>,
}

pub fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((v.len() - 1) as f64 * p).round() as usize;
    v[i]
}

pub struct Summary {
    pub pan_p50: f64,
    pub pan_p99: f64,
    pub all_p50: f64,
    pub all_p99: f64,
    pub int_p50: f64,
    pub int_p99: f64,
    pub lat_p50: f64,
    pub lat_p99: f64,
    pub lat_n: usize,
    pub frames: usize,
}

pub fn summarize(frames: &[FrameRec]) -> Summary {
    let done: Vec<&FrameRec> = frames.iter().filter(|f| !f.cpu_ms.is_nan() && f.phase >= 1 && f.phase <= 5).collect();
    let present = |f: &FrameRec| f.start + Duration::from_secs_f64(f.cpu_ms / 1000.0);
    let mut pan: Vec<f64> = done.iter().filter(|f| f.phase == 2).map(|f| f.cpu_ms).collect();
    let mut all: Vec<f64> = done.iter().map(|f| f.cpu_ms).collect();
    let pans: Vec<&&FrameRec> = done.iter().filter(|f| f.phase == 2).collect();
    let mut ints: Vec<f64> = pans.windows(2).map(|w| (present(w[1]) - present(w[0])).as_secs_f64() * 1000.0).collect();
    let mut lat: Vec<f64> = Vec::new();
    for f in &done {
        let p = present(f);
        for &t in &f.reflected {
            lat.push(p.saturating_duration_since(t).as_secs_f64() * 1000.0);
        }
    }
    Summary {
        pan_p50: pct(&mut pan, 0.5),
        pan_p99: pct(&mut pan, 0.99),
        all_p50: pct(&mut all, 0.5),
        all_p99: pct(&mut all, 0.99),
        int_p50: pct(&mut ints, 0.5),
        int_p99: pct(&mut ints, 0.99),
        lat_n: lat.len(),
        lat_p50: pct(&mut lat, 0.5),
        lat_p99: pct(&mut lat, 0.99),
        frames: done.len(),
    }
}

/// v2 `anim` block: frames during animations in phase 6 only.
pub struct AnimSummary {
    pub frames: usize,
    pub p50: f64,
    pub p99: f64,
    pub dropped: usize,
    pub refresh_ms: f64,
    pub lat_p50: f64,
    pub lat_p99: f64,
    pub lat_n: usize,
}

pub fn summarize_anim(frames: &[FrameRec], refresh_ms: f64) -> AnimSummary {
    let done: Vec<&FrameRec> = frames.iter().filter(|f| !f.cpu_ms.is_nan() && f.phase == 6).collect();
    let present = |f: &FrameRec| f.start + Duration::from_secs_f64(f.cpu_ms / 1000.0);
    let mut ms: Vec<f64> = done.iter().filter(|f| f.anim).map(|f| f.cpu_ms).collect();
    let mut dropped = 0;
    for w in done.windows(2) {
        if w[0].anim && w[1].anim {
            let iv = (present(w[1]) - present(w[0])).as_secs_f64() * 1000.0;
            if iv > 1.5 * refresh_ms {
                dropped += 1;
            }
        }
    }
    let mut lat: Vec<f64> = vec![];
    for f in &done {
        let p = present(f);
        for &t in &f.motion {
            lat.push(p.saturating_duration_since(t).as_secs_f64() * 1000.0);
        }
    }
    AnimSummary {
        frames: ms.len(),
        p50: pct(&mut ms, 0.5),
        p99: pct(&mut ms, 0.99),
        dropped,
        refresh_ms,
        lat_n: lat.len(),
        lat_p50: pct(&mut lat, 0.5),
        lat_p99: pct(&mut lat, 0.99),
    }
}

/// Lines of Rust in src/ (compiled in, so the .exe can report it).
pub fn loc() -> usize {
    [
        include_str!("anim.rs"),
        include_str!("app.rs"),
        include_str!("bench.rs"),
        include_str!("chart.rs"),
        include_str!("headless.rs"),
        include_str!("kinds.rs"),
        include_str!("main.rs"),
        include_str!("model.rs"),
        include_str!("panes.rs"),
        include_str!("shots.rs"),
        include_str!("theme.rs"),
    ]
    .iter()
    .map(|s| s.lines().count())
    .sum()
}
/// v1's src/ line count (commit 9f34882-era egui slice).
pub const LOC_V1: usize = 2384;
