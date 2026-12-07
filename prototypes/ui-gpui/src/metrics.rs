//! Frame and input timing.
//!
//! GPUI gives app code no hook around "draw + present", so we measure:
//! - frame start: when the root view's `render()` is called (first step of
//!   `Window::draw`; the root view re-renders every frame);
//! - frame end: a foreground task spawned during that render. GPUI draws and
//!   presents synchronously inside one platform frame callback, so the task
//!   can only run after `present()` has returned. It is an upper bound on the
//!   present-return time (adds the event-loop hop, normally a few µs).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub start: Instant,
    pub end: Instant,
    pub phase: u8,
}

#[derive(Default)]
pub struct Metrics {
    pub frames: Vec<Frame>,
    /// (latency, phase)
    pub inputs: Vec<(Duration, u8)>,
    pending_inputs: Vec<Instant>,
    in_flight: Vec<Instant>,
    pub phase: u8,
    pub last_input_latency: Option<Duration>,
    open_start: Option<Instant>,
}

pub type SharedMetrics = Rc<RefCell<Metrics>>;

impl Metrics {
    /// An input that will change what is drawn arrived at `t`.
    pub fn input(&mut self, t: Instant) {
        self.pending_inputs.push(t);
    }

    /// Called at the top of the root render. Returns true if a frame-end task should be spawned.
    pub fn frame_begin(&mut self, now: Instant) -> bool {
        if self.open_start.is_some() {
            // A second render in the same draw (shouldn't happen); keep the first start.
            return false;
        }
        self.open_start = Some(now);
        self.in_flight = std::mem::take(&mut self.pending_inputs);
        true
    }

    pub fn frame_end(&mut self, now: Instant) {
        let Some(start) = self.open_start.take() else { return };
        self.frames.push(Frame { start, end: now, phase: self.phase });
        for t in self.in_flight.drain(..) {
            let d = now.saturating_duration_since(t);
            self.inputs.push((d, self.phase));
            self.last_input_latency = Some(d);
        }
        // Keep memory bounded when running interactively for hours.
        if self.frames.len() > 200_000 {
            self.frames.drain(..100_000);
        }
        if self.inputs.len() > 200_000 {
            self.inputs.drain(..100_000);
        }
    }

    /// Frame times (ms) of frames that ended in the last `window`.
    pub fn recent(&self, window: Duration) -> Vec<f64> {
        let now = Instant::now();
        let cut = now.checked_sub(window).unwrap_or(now);
        self.frames.iter().rev().take_while(|f| f.end >= cut).map(|f| ms(f.end - f.start)).collect()
    }

    pub fn input_p50(&self) -> Option<f64> {
        let mut v: VecDeque<f64> = self.inputs.iter().rev().take(200).map(|(d, _)| ms(*d)).collect();
        if v.is_empty() {
            return None;
        }
        let mut v: Vec<f64> = v.drain(..).collect();
        Some(pct(&mut v, 50.0))
    }
}

pub fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

pub fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let idx = ((p / 100.0) * (v.len() - 1) as f64).round() as usize;
    v[idx.min(v.len() - 1)]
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
    #[cfg(target_os = "windows")]
    {
        win_rss_mb()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        0.0
    }
}

#[cfg(target_os = "windows")]
fn win_rss_mb() -> f64 {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct Pmc {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(p: isize, c: *mut Pmc, cb: u32) -> i32;
    }
    let mut c: Pmc = unsafe { std::mem::zeroed() };
    c.cb = std::mem::size_of::<Pmc>() as u32;
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    if ok != 0 { c.WorkingSetSize as f64 / (1024.0 * 1024.0) } else { 0.0 }
}

pub fn bench_json(m: &Metrics, platform: &str, backend: &str, adapter: &str, idle_rss: f64) -> serde_json::Value {
    let mut pan: Vec<f64> = m.frames.iter().filter(|f| f.phase == 2).map(|f| ms(f.end - f.start)).collect();
    let mut all: Vec<f64> = m.frames.iter().filter(|f| f.phase >= 1).map(|f| ms(f.end - f.start)).collect();
    let pan_frames: Vec<&Frame> = m.frames.iter().filter(|f| f.phase == 2).collect();
    let mut iv: Vec<f64> = pan_frames.windows(2).map(|w| ms(w[1].end - w[0].end)).collect();
    let mut inp: Vec<f64> = m.inputs.iter().filter(|(_, p)| *p >= 1).map(|(d, _)| ms(*d)).collect();
    let r = |x: f64| (x * 1000.0).round() / 1000.0;
    serde_json::json!({
        "stack": "gpui",
        "platform": platform,
        "backend": backend,
        "adapter": adapter,
        "frame_ms": {
            "pan_p50": r(pct(&mut pan, 50.0)), "pan_p99": r(pct(&mut pan, 99.0)),
            "all_p50": r(pct(&mut all, 50.0)), "all_p99": r(pct(&mut all, 99.0)),
        },
        "interval_ms": {"pan_p50": r(pct(&mut iv, 50.0)), "pan_p99": r(pct(&mut iv, 99.0))},
        "input_to_frame_ms": {"p50": r(pct(&mut inp, 50.0)), "p99": r(pct(&mut inp, 99.0)), "n": inp.len()},
        "idle_rss_mb": r(idle_rss),
        "frames": all.len(),
        "pan_frames": pan_frames.len(),
    })
}
