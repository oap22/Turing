//! Frame/latency bookkeeping and the F12 overlay.

use super::theme::*;
use super::App;
use crate::gfx::paint::{alpha, Align, Painter, Rect};
use std::collections::VecDeque;

pub struct FrameRec {
    pub start: f64,
    /// when the work (update..present/submit) returned
    pub end: f64,
    /// when the frame is considered on screen (= end with a real swapchain)
    pub shown: f64,
    pub phase: u8,
}

pub struct Perf {
    pub recent: VecDeque<(f64, f32)>,
    pub lat_recent: VecDeque<(f64, f32)>,
    pending: Vec<f64>,
    pub record: bool,
    pub frames: Vec<FrameRec>,
    pub lat: Vec<f32>,
    /// bench anim block: input times waiting for the first frame that moved
    pub motion_pending: Vec<f64>,
    pub motion_lat: Vec<f32>,
    pub last_lat: f32,
    pub rss_mb: f32,
    rss_at: f64,
}

pub fn pct(v: &mut Vec<f32>, q: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((v.len() - 1) as f32 * q).round() as usize;
    v[i]
}

pub fn rss_mb() -> f32 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = std::fs::read_to_string("/proc/self/status") {
            for l in s.lines() {
                if let Some(v) = l.strip_prefix("VmRSS:") {
                    let kb: f32 = v.trim().trim_end_matches("kB").trim().parse().unwrap_or(0.0);
                    return kb / 1024.0;
                }
            }
        }
        0.0
    }
    #[cfg(windows)]
    {
        crate::win_rss_mb()
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        0.0
    }
}

impl Perf {
    pub fn new() -> Self {
        Perf { recent: VecDeque::new(), lat_recent: VecDeque::new(), pending: Vec::new(), record: false, frames: Vec::new(), lat: Vec::new(), motion_pending: Vec::new(), motion_lat: Vec::new(), last_lat: 0.0, rss_mb: 0.0, rss_at: -10.0 }
    }
    pub fn input_at(&mut self, t: f64) {
        self.pending.push(t);
    }
    /// Called right after present() returns.
    pub fn on_present(&mut self, start: f64, end: f64, phase: u8) {
        self.on_present2(start, end, end, phase)
    }
    pub fn on_present2(&mut self, start: f64, work_end: f64, end: f64, phase: u8) {
        let ms = ((work_end - start) * 1000.0) as f32;
        self.recent.push_back((end, ms));
        while self.recent.front().map(|f| end - f.0 > 2.0).unwrap_or(false) {
            self.recent.pop_front();
        }
        // every input that arrived before this frame started is reflected in it
        let mut keep = Vec::new();
        for &t in &self.pending {
            if t <= start {
                let l = ((end - t) * 1000.0) as f32;
                self.last_lat = l;
                self.lat_recent.push_back((end, l));
                if self.record {
                    self.lat.push(l);
                }
            } else {
                keep.push(t);
            }
        }
        self.pending = keep;
        while self.lat_recent.front().map(|f| end - f.0 > 2.0).unwrap_or(false) {
            self.lat_recent.pop_front();
        }
        if phase == 3 {
            let (done, keep): (Vec<f64>, Vec<f64>) = self.motion_pending.iter().partition(|&&t| t <= start);
            for t in done {
                self.motion_lat.push(((end - t) * 1000.0) as f32);
            }
            self.motion_pending = keep;
        }
        if self.record {
            self.frames.push(FrameRec { start, end: work_end, shown: end, phase });
        }
        if end - self.rss_at > 0.5 {
            self.rss_mb = rss_mb();
            self.rss_at = end;
        }
    }
}

impl App {
    pub fn draw_perf(&mut self, p: &mut Painter) {
        let a = self.perf_f.get(self.now);
        if a <= 0.0 {
            return;
        }
        let pf = &self.perf;
        let mut ms: Vec<f32> = pf.recent.iter().map(|x| x.1).collect();
        let last = ms.last().cloned().unwrap_or(0.0);
        let fps = if pf.recent.len() > 1 {
            let span = pf.recent.back().unwrap().0 - pf.recent.front().unwrap().0;
            if span > 0.0 { (pf.recent.len() - 1) as f64 / span } else { 0.0 }
        } else {
            0.0
        };
        let p50 = pct(&mut ms, 0.5);
        let p99 = pct(&mut ms, 0.99);
        let mut lat: Vec<f32> = pf.lat_recent.iter().map(|x| x.1).collect();
        let l50 = pct(&mut lat, 0.5);
        let lines = [
            format!("frame  {:5.2} ms  p50 {:5.2}  p99 {:5.2}", last, p50, p99),
            format!("fps    {:5.1}   (frames drawn in last 2 s)", fps),
            format!("input→frame  last {:5.1} ms  p50 {:5.1}", pf.last_lat, l50),
            format!("backend  {}", self.backend),
            format!("adapter  {}", self.adapter),
            format!("rss    {:.0} MB   scale {:.2}   {}x{}", pf.rss_mb, self.scale, self.size[0] as i32, self.size[1] as i32),
            format!("redraw: on demand (10 Hz idle tick), Fifo vsync"),
        ];
        p.save();
        p.layer(7);
        p.opacity = a;
        let w = 380.0;
        let r = Rect::new(self.size[0] - w - 12.0, 48.0, w, 20.0 + lines.len() as f32 * 16.0);
        p.shadow(r, 10.0, 8.0, 24.0, [0.0, 0.0, 0.0, 0.3]);
        p.rect_border(r, 10.0, alpha(SIDE(), 0.94), 1.0, LINE());
        for (i, l) in lines.iter().enumerate() {
            p.text_box(r.x + 12.0, r.y + 10.0 + i as f32 * 16.0, w - 24.0, 1, l, &M11, if i == 0 { FG() } else { MUTE() }, );
        }
        // frame-time graph of the last 2 s
        let g = Rect::new(r.x, r.b() + 6.0, w, 40.0);
        p.rect_border(g, 8.0, alpha(SIDE(), 0.94), 1.0, LINE());
        let n = pf.recent.len();
        if n > 1 {
            let t1 = pf.recent.back().unwrap().0;
            let pts: Vec<[f32; 2]> = pf.recent.iter().map(|(t, ms)| [g.r() - 6.0 - ((t1 - t) as f32 / 2.0) * (w - 12.0), g.b() - 4.0 - (ms / 33.3).min(1.0) * (g.h - 8.0)]).collect();
            let y16 = g.b() - 4.0 - (16.7 / 33.3) * (g.h - 8.0);
            p.hline(g.x + 6.0, g.r() - 6.0, y16, alpha(OK(), 0.4));
            p.polyline(&pts, 1.2, FOCUS());
        }
        p.text(g.x + 8.0, g.y + 3.0, "frame ms (line = 16.7)", &M10, alpha(MUTE(), 0.8), Align::Left);
        p.restore();
    }
}
