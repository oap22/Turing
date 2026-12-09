//! Frame and input timing.
//!
//! GPUI gives app code no hook around "draw + present", so we measure:
//! - frame start: when the root view's `render()` is called (first step of
//!   `Window::draw`; the root view re-renders every frame);
//! - frame end: a foreground task spawned during that render. GPUI draws and
//!   presents synchronously inside one platform frame callback, so the task
//!   can only run after `present()` has returned. It is an upper bound on the
//!   present-return time (adds the event-loop hop, normally a few µs).
//! - paint done: a canvas deferred to paint last calls `paint_done`. The app's
//!   own work for a frame is start to paint done. After it, GPUI encodes the
//!   scene and waits in `nextDrawable` for a free display buffer; at the display's
//!   refresh rate that wait fills the frame, so it is reported, not judged
//!   (Owen, 2026-12-08: the 8 ms budgets judge the app's own work).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub start: Instant,
    pub end: Instant,
    /// paint finished: the end of the app's own work (`end` if no paint was seen)
    pub work_end: Instant,
    pub phase: u8,
    /// something was animating in this frame
    pub anim: bool,
}

impl Frame {
    /// The app's own work: render, layout and paint.
    pub fn work(&self) -> Duration {
        self.work_end.saturating_duration_since(self.start)
    }
    /// Encode, then the wait for a display buffer, until present returned.
    pub fn wait(&self) -> Duration {
        self.end.saturating_duration_since(self.work_end)
    }
}

#[derive(Default)]
pub struct Metrics {
    pub frames: Vec<Frame>,
    /// (input -> paint done of the frame that drew it, phase)
    pub inputs: Vec<(Duration, u8)>,
    /// (input -> present returned for that frame, phase): reported, not judged
    pub inputs_shown: Vec<(Duration, u8)>,
    open_paint: Option<Instant>,
    pending_inputs: Vec<Instant>,
    in_flight: Vec<Instant>,
    pub phase: u8,
    pub last_input_latency: Option<Duration>,
    open_start: Option<Instant>,
    open_anim: bool,
    /// input that started an animation, waiting for its first animating frame
    motion_pending: Vec<Instant>,
    motion_in_flight: Vec<Instant>,
    /// (input -> end of first frame that drew the animation moving, phase)
    pub motion: Vec<(Duration, u8)>,
}

pub type SharedMetrics = Rc<RefCell<Metrics>>;

impl Metrics {
    /// An input that will change what is drawn arrived at `t`.
    pub fn input(&mut self, t: Instant) {
        self.pending_inputs.push(t);
    }

    /// Called at the top of the root render. Returns true if a frame-end task should be spawned.
    pub fn motion_input(&mut self, t: Instant) {
        self.motion_pending.push(t);
    }

    /// Called at the end of the root render with whether anything is animating.
    pub fn frame_anim(&mut self, animating: bool) {
        self.open_anim = animating;
        if animating {
            self.motion_in_flight.append(&mut self.motion_pending);
        }
    }

    pub fn frame_begin(&mut self, now: Instant) -> bool {
        if self.open_start.is_some() {
            // A second render in the same draw (shouldn't happen); keep the first start.
            return false;
        }
        self.open_start = Some(now);
        self.in_flight = std::mem::take(&mut self.pending_inputs);
        true
    }

    /// Paint of the open frame finished (the last call in a frame wins).
    pub fn paint_done(&mut self, now: Instant) {
        if self.open_start.is_some() {
            self.open_paint = Some(now);
        }
    }

    pub fn frame_end(&mut self, now: Instant) {
        let Some(start) = self.open_start.take() else { return };
        let work_end = self.open_paint.take().unwrap_or(now);
        self.frames.push(Frame { start, end: now, work_end, phase: self.phase, anim: self.open_anim });
        for t in self.motion_in_flight.drain(..) {
            self.motion.push((now.saturating_duration_since(t), self.phase));
        }
        for t in self.in_flight.drain(..) {
            let d = work_end.saturating_duration_since(t);
            self.inputs.push((d, self.phase));
            self.inputs_shown.push((now.saturating_duration_since(t), self.phase));
            self.last_input_latency = Some(d);
        }
        // Keep memory bounded when running interactively for hours.
        if self.frames.len() > 200_000 {
            self.frames.drain(..100_000);
        }
        if self.inputs.len() > 200_000 {
            self.inputs.drain(..100_000);
        }
        if self.inputs_shown.len() > 200_000 {
            self.inputs_shown.drain(..100_000);
        }
    }

    /// Frames that began at or after `t`, the one still drawing included.
    pub fn frames_started_since(&self, t: Instant) -> usize {
        let ended = self.frames.iter().rev().take_while(|f| f.start >= t).count();
        ended + usize::from(self.open_start.is_some_and(|s| s >= t))
    }

    /// End of the first finished frame that began at or after `t`.
    pub fn first_frame_end_since(&self, t: Instant) -> Option<Instant> {
        self.frames.iter().find(|f| f.start >= t).map(|f| f.end)
    }

    /// Frame times (ms) of frames that ended in the last `window`.
    pub fn recent(&self, window: Duration) -> Vec<f64> {
        let now = Instant::now();
        let cut = now.checked_sub(window).unwrap_or(now);
        self.frames.iter().rev().take_while(|f| f.end >= cut).map(|f| ms(f.work())).collect()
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
    #[cfg(target_os = "macos")]
    {
        mac_rss_mb()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        0.0
    }
}

/// Resident size from one kernel call (`proc_pid_rusage`, libSystem). The shell calls this
/// every second on the main thread, so it must not start a process (`ps` took about 7 ms).
#[cfg(target_os = "macos")]
fn mac_rss_mb() -> f64 {
    /// `struct rusage_info_v0` from <sys/resource.h>.
    #[repr(C)]
    #[derive(Default)]
    struct RusageInfoV0 {
        uuid: [u8; 16],
        user_time: u64,
        system_time: u64,
        pkg_idle_wkups: u64,
        interrupt_wkups: u64,
        pageins: u64,
        wired_size: u64,
        resident_size: u64,
        phys_footprint: u64,
        proc_start_abstime: u64,
        proc_exit_abstime: u64,
    }
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut RusageInfoV0) -> i32;
    }
    const RUSAGE_INFO_V0: i32 = 0;
    let mut info = RusageInfoV0::default();
    // SAFETY: `info` is a valid, writable rusage_info_v0 for the V0 flavor.
    let rc = unsafe { proc_pid_rusage(std::process::id() as i32, RUSAGE_INFO_V0, &mut info) };
    if rc == 0 { info.resident_size as f64 / (1024.0 * 1024.0) } else { 0.0 }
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
    let mut pan: Vec<f64> = m.frames.iter().filter(|f| f.phase == 2).map(|f| ms(f.work())).collect();
    let mut all: Vec<f64> = m.frames.iter().filter(|f| f.phase >= 1).map(|f| ms(f.work())).collect();
    let mut present: Vec<f64> = m.frames.iter().filter(|f| f.phase >= 1).map(|f| ms(f.end - f.start)).collect();
    let mut wait: Vec<f64> = m.frames.iter().filter(|f| f.phase >= 1).map(|f| ms(f.wait())).collect();
    let mut shown: Vec<f64> = m.inputs_shown.iter().filter(|(_, p)| *p >= 1).map(|(d, _)| ms(*d)).collect();
    let drop = dropped(m);
    let pan_frames: Vec<&Frame> = m.frames.iter().filter(|f| f.phase == 2).collect();
    let mut iv: Vec<f64> = pan_frames.windows(2).map(|w| ms(w[1].end - w[0].end)).collect();
    let mut inp: Vec<f64> = m.inputs.iter().filter(|(_, p)| *p >= 1).map(|(d, _)| ms(*d)).collect();
    let r = |x: f64| (x * 1000.0).round() / 1000.0;
    serde_json::json!({
        "stack": "gpui",
        "platform": platform,
        "backend": backend,
        "adapter": adapter,
        "frame_ms_note": "frame_ms is the app's work (render start to paint done); present_ms adds encode and the display-buffer wait",
        "frame_ms": {
            "pan_p50": r(pct(&mut pan, 50.0)), "pan_p99": r(pct(&mut pan, 99.0)),
            "all_p50": r(pct(&mut all, 50.0)), "all_p99": r(pct(&mut all, 99.0)),
        },
        "present_ms": {"all_p50": r(pct(&mut present, 50.0)), "all_p99": r(pct(&mut present, 99.0))},
        "display_wait_ms": {"p50": r(pct(&mut wait, 50.0)), "p99": r(pct(&mut wait, 99.0))},
        "dropped": {"frames": drop.0, "of_moving": drop.1, "refresh_ms_est": r(drop.2)},
        "interval_ms": {"pan_p50": r(pct(&mut iv, 50.0)), "pan_p99": r(pct(&mut iv, 99.0))},
        "input_to_frame_ms": {"p50": r(pct(&mut inp, 50.0)), "p99": r(pct(&mut inp, 99.0)), "n": inp.len()},
        "input_to_present_ms": {"p50": r(pct(&mut shown, 50.0)), "p99": r(pct(&mut shown, 99.0))},
        "idle_rss_mb": r(idle_rss),
        "frames": all.len(),
        "pan_frames": pan_frames.len(),
        "anim": anim_json(m, ANIM_PHASE),
        "loc": loc(),
        "loc_added_v2": loc() as i64 - V1_LOC,
        "loc_added_v2_1": loc() as i64 - V2_LOC,
    })
}

/// Phase number used while the v2 animation script runs.
pub const ANIM_PHASE: u8 = 10;
/// Lines of Rust in src/ at the v1 commit (51e9cd8).
pub const V1_LOC: i64 = 2806;
/// lines at the v2 commit (1d35ac0)
pub const V2_LOC: i64 = 5391;

/// Lines of Rust in src/ of this build (counted from the sources compiled in).
pub fn loc() -> usize {
    [
        include_str!("appicon.rs"),
        include_str!("bench.rs"),
        include_str!("board.rs"),
        include_str!("btop.rs"),
        include_str!("chart.rs"),
        include_str!("chrome.rs"),
        include_str!("data.rs"),
        include_str!("kinds.rs"),
        include_str!("main.rs"),
        include_str!("metrics.rs"),
        include_str!("motion.rs"),
        include_str!("onboarding.rs"),
        include_str!("overlays.rs"),
        include_str!("palette.rs"),
        include_str!("panes.rs"),
        include_str!("settings.rs"),
        include_str!("settings_view.rs"),
        include_str!("shell.rs"),
        include_str!("shot.rs"),
        include_str!("sized.rs"),
        include_str!("theme.rs"),
        include_str!("view_board.rs"),
        include_str!("view_chart.rs"),
        include_str!("view_panes.rs"),
        include_str!("view_session.rs"),
        include_str!("widgets.rs"),
    ]
    .iter()
    .map(|s| s.lines().count())
    .sum()
}

/// Dropped frames while something moves (a pan in phase 2, or an animation): an interval between
/// two moving frames over 1.5x the refresh period. GPUI does not expose the refresh rate, so the
/// period is the 10th percentile of those intervals, clamped to 4..34 ms.
/// Returns (dropped, moving intervals, refresh period ms).
pub fn dropped(m: &Metrics) -> (usize, usize, f64) {
    let moving = |f: &Frame| f.phase >= 1 && (f.anim || f.phase == 2);
    let mut iv: Vec<f64> = m.frames.windows(2).filter(|w| moving(&w[0]) && moving(&w[1])).map(|w| ms(w[1].end - w[0].end)).collect();
    if iv.is_empty() {
        return (0, 0, 0.0);
    }
    let n = iv.len();
    let refresh = pct(&mut iv, 10.0).clamp(4.0, 34.0);
    (iv.iter().filter(|&&x| x > 1.5 * refresh).count(), n, refresh)
}

/// The `anim` block: frames drawn while something animated during the animation script.
/// Dropped = interval between consecutive animating frames > 1.5x the refresh period.
/// GPUI does not expose the display's refresh rate, so the period is estimated as the
/// 10th percentile of those intervals (clamped to 4..34 ms) and reported.
pub fn anim_json(m: &Metrics, phase: u8) -> serde_json::Value {
    let fr: Vec<&Frame> = m.frames.iter().filter(|f| f.phase == phase && f.anim).collect();
    let mut ft: Vec<f64> = fr.iter().map(|f| ms(f.work())).collect();
    // intervals only between frames that are both animating and adjacent in the frame list
    let all: Vec<&Frame> = m.frames.iter().filter(|f| f.phase == phase).collect();
    let mut iv: Vec<f64> = all.windows(2).filter(|w| w[0].anim && w[1].anim).map(|w| ms(w[1].end - w[0].end)).collect();
    let mut sorted = iv.clone();
    let refresh = pct(&mut sorted, 10.0).clamp(4.0, 34.0);
    let dropped = iv.iter().filter(|&&x| x > 1.5 * refresh).count();
    let mut mo: Vec<f64> = m.motion.iter().filter(|(_, p)| *p == phase).map(|(d, _)| ms(*d)).collect();
    let r = |x: f64| (x * 1000.0).round() / 1000.0;
    serde_json::json!({
        "frames": fr.len(),
        "frame_ms_p50": r(pct(&mut ft, 50.0)),
        "frame_ms_p99": r(pct(&mut ft, 99.0)),
        "dropped": dropped,
        "interval_ms_p50": r(pct(&mut iv, 50.0)),
        "refresh_ms_est": r(refresh),
        "input_to_first_motion_ms_p50": r(pct(&mut mo, 50.0)),
        "input_to_first_motion_n": mo.len(),
    })
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn rss_on_the_mac_matches_ps_and_is_quick() {
        let ps = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
        let ps_mb = String::from_utf8(ps.stdout).unwrap().trim().parse::<f64>().unwrap() / 1024.0;
        // One kernel call, not a process start: far under a frame. Fastest of 5, so a busy
        // machine does not fail it.
        let fastest = (0..5)
            .map(|_| {
                let t = std::time::Instant::now();
                std::hint::black_box(super::rss_mb());
                t.elapsed()
            })
            .min()
            .unwrap();
        assert!(fastest < std::time::Duration::from_millis(1), "took {fastest:?}");
        let ours = super::rss_mb();
        assert!(ours > 1.0 && (ours - ps_mb).abs() / ps_mb < 0.25, "ours {ours:.1} MB, ps {ps_mb:.1} MB");
    }
}
