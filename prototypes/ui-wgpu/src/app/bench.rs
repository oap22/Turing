//! The fixed --bench script (SPEC "Measurements"). Synthetic inputs go through App::input,
//! the same function real winit/browser events are routed to.

use super::board::Col;
use super::perf::pct;
use super::{App, Hit, Input, Tool, K};
use crate::gfx::paint::Rect;

type Finder = fn(&App) -> Option<Rect>;

/// Lines of Rust in src/ (counted by build.rs) and in v1 (commit 9f34882).
pub const LOC: i64 = include!(concat!(env!("OUT_DIR"), "/loc.rs"));
pub const LOC_V1: i64 = 4497;

pub enum Step {
    In(Input),
    /// an input that starts an animation (counted for input_to_first_motion)
    Anim(Input),
    Act(fn(&mut App)),
    Click(Finder),
    Hover(Finder),
    Rss,
    Finish,
}

pub struct Script {
    pub t0: f64,
    steps: Vec<(f64, Step)>,
    next: usize,
    pub full: bool,
    pub done: bool,
    pub idle_rss: f32,
    pub pan: (f64, f64),
    pub anim: (f64, f64),
}

fn plot_point(a: &App, fx: f32) -> [f32; 2] {
    let r = a.active_chart.and_then(|id| a.sh.try_pane(id)).map(|p| p.chart.plot).unwrap_or_default();
    [r.x + r.w * fx, r.y + r.h * 0.5]
}

fn first_approve(a: &App) -> Option<Rect> {
    a.hits.iter().find(|(_, h)| matches!(h, Hit::Approve(_))).map(|(r, _)| *r)
}
fn needs_card(a: &App) -> Option<Rect> {
    let id = a.board.cards.iter().find(|c| c.col == Col::Needs && c.decided.is_none() && c.deleting.is_none())?.id;
    a.hit_rect(Hit::Card(id)).map(|r| Rect::new(r.r() - 40.0, r.y + 4.0, 20.0, 20.0))
}
fn tool(a: &App, t: Tool) -> Option<Rect> {
    a.hits.iter().rev().find(|(_, h)| matches!(h, Hit::Tool(_, x) if *x == t)).map(|(r, _)| *r)
}
fn tool_btop(a: &App) -> Option<Rect> {
    tool(a, Tool::Btop)
}
fn tool_health(a: &App) -> Option<Rect> {
    tool(a, Tool::Health)
}
fn mach1(a: &App) -> Option<Rect> {
    a.hit_rect(Hit::Machine(1))
}
fn mach0(a: &App) -> Option<Rect> {
    a.hit_rect(Hit::Machine(0))
}

/// The mem-carry card (opens the session view).
fn card_mem(a: &App) -> Option<Rect> {
    a.hit_rect(Hit::Card(1)).map(|r| Rect::new(r.x + 20.0, r.y + 40.0, 10.0, 10.0))
}

fn delete_btn(a: &App) -> Option<Rect> {
    a.hits.iter().find(|(_, h)| matches!(h, Hit::Delete(_))).map(|(r, _)| *r)
}

impl Script {
    fn pan_steps(steps: &mut Vec<(f64, Step)>, t: f64) {
        // 5 s of drag, one move every 4 ms at 300 px/s (direction flips each second to stay in the plot)
        steps.push((t, Step::In(Input::Move([-1.0, -1.0])))); // placeholder: replaced at dispatch by plot point
        steps.push((t, Step::In(Input::Down([-1.0, -1.0]))));
        let n = 1250;
        for i in 1..=n {
            steps.push((t + i as f64 * 0.004, Step::In(Input::Move([-2.0, i as f32]))));
        }
        steps.push((t + 5.0, Step::In(Input::Up([-1.0, -1.0]))));
        // 20 wheel events: 10 in, 10 out, about the plot centre
        for i in 0..20 {
            let dy = if i < 10 { 1.0 } else { -1.0 };
            steps.push((t + 5.05 + i as f64 * 0.05, Step::In(Input::Wheel([-1.0, -1.0], dy))));
        }
    }

    pub fn full(now: f64) -> Self {
        let t0 = now + 0.2;
        let mut s = Vec::new();
        s.push((t0 - 0.1, Step::Act(|a: &mut App| {
            a.ensure_chart();
        })));
        s.push((t0 + 2.0, Step::Rss));
        Self::pan_steps(&mut s, t0 + 2.0);
        let t = t0 + 2.0 + 5.05 + 20.0 * 0.05 + 0.2;
        let key = |c: char, ctrl: bool| Step::In(Input::Key { key: K::Char(c), ctrl, alt: false, shift: false, meta: false });
        s.push((t, key('2', true)));
        s.push((t + 0.5, Step::Click(first_approve)));
        s.push((t + 1.5, Step::Hover(needs_card)));
        s.push((t + 1.7, Step::Click(delete_btn)));
        let t2 = t + 1.7 + 1.5;
        s.push((t2, key('k', true)));
        for (i, c) in "res".chars().enumerate() {
            s.push((t2 + 0.25 + i as f64 * 0.05, key(c, false)));
        }
        // anim block (SPEC-v2 §4): close the palette, back to Panes, then the script twice
        let t3 = t2 + 1.0;
        s.push((t3, Step::In(Input::Key { key: K::Escape, ctrl: false, alt: false, shift: false, meta: false })));
        s.push((t3 + 0.1, key('1', true)));
        let a0 = t3 + 1.2;
        let mut t = a0;
        let k = |key: K, shift: bool| Step::Anim(Input::Key { key, ctrl: true, alt: false, shift, meta: false });
        for _ in 0..2 {
            let seq: Vec<Step> = vec![
                k(K::Char('d'), false),
                k(K::Char('D'), true),
                k(K::Left, false),
                k(K::Right, false),
                k(K::Up, false),
                k(K::Down, false),
                k(K::Enter, true),
                Step::Anim(Input::Key { key: K::Escape, ctrl: false, alt: false, shift: false, meta: false }),
                k(K::Char('w'), false),
                k(K::Char('w'), false),
                k(K::Char('T'), true),
                Step::Click(tool_btop),
                Step::Click(tool_health),
                Step::Click(mach1),
                Step::Click(mach0),
                k(K::Char('2'), false),
                // v2.1: open the run, switch tabs, quick look, close
                Step::Click(card_mem),
                k(K::Char(']'), true),
                k(K::Char(']'), true),
                k(K::Char('['), true),
                k(K::Char('y'), false),
                k(K::Char('y'), false),
                Step::Anim(Input::Key { key: K::Escape, ctrl: false, alt: false, shift: false, meta: false }),
                k(K::Char('1'), false),
            ];
            for st in seq {
                // opening a session: expand 480 + the stagger, so wait longer after it
                let gap = if matches!(st, Step::Click(f) if f as usize == card_mem as usize) { 1.4 } else { 0.6 };
                s.push((t, st));
                t += gap;
            }
            t += 0.6; // let the stagger finish
        }
        s.push((t, Step::Finish));
        Script { t0, steps: s, next: 0, full: true, done: false, idle_rss: 0.0, pan: (t0 + 2.0, t0 + 7.0), anim: (a0, t) }
    }

    pub fn pan_only(now: f64) -> Self {
        let t0 = now + 0.3;
        let mut s = Vec::new();
        Self::pan_steps(&mut s, t0);
        s.push((t0 + 6.2, Step::Finish));
        Script { t0, steps: s, next: 0, full: false, done: false, idle_rss: 0.0, pan: (t0, t0 + 5.0), anim: (-1.0, -1.0) }
    }

    /// 2 = pan phase, 3 = a frame of the anim block where something is animating.
    pub fn phase(&self, t: f64, animating: bool) -> u8 {
        if t >= self.pan.0 && t < self.pan.1 {
            2
        } else if t >= self.anim.0 && t < self.anim.1 && animating {
            3
        } else {
            0
        }
    }

    pub fn next_due(&self) -> Option<f64> {
        self.steps.get(self.next).map(|s| s.0)
    }
}

impl App {
    /// Feed all due scripted inputs. Injection time = scheduled time (so queueing delay counts).
    pub fn bench_dispatch(&mut self, now: f64) {
        let Some(mut b) = self.bench.take() else { return };
        self.perf.record = true;
        let mut drag_x = 0.0f32;
        while b.next < b.steps.len() && b.steps[b.next].0 <= now {
            let t = b.steps[b.next].0;
            let step = std::mem::replace(&mut b.steps[b.next].1, Step::Rss);
            b.next += 1;
            match step {
                Step::In(ev) => {
                    let ev = match ev {
                        Input::Move([x, y]) if x == -1.0 && y == -1.0 => Input::Move(plot_point(self, 0.5)),
                        Input::Down([x, y]) if x == -1.0 && y == -1.0 => Input::Down(plot_point(self, 0.5)),
                        Input::Up([x, y]) if x == -1.0 && y == -1.0 => Input::Up(self.mouse),
                        Input::Wheel([x, y], d) if x == -1.0 && y == -1.0 => Input::Wheel(plot_point(self, 0.5), d),
                        Input::Move([x, i]) if x == -2.0 => {
                            // triangle wave: 300 px/s, flips every second
                            let k = i as i32;
                            let sec = (k - 1) / 250;
                            let dir = if sec % 2 == 0 { -1.0 } else { 1.0 };
                            drag_x = dir * 1.2;
                            Input::Move([self.mouse[0] + drag_x, self.mouse[1]])
                        }
                        e => e,
                    };
                    self.input(ev, t);
                }
                Step::Act(f) => f(self),
                Step::Anim(ev) => {
                    self.perf.motion_pending.push(t);
                    self.input(ev, t);
                }
                Step::Click(f) => {
                    if let Some(r) = f(self) {
                        if t >= b.anim.0 {
                            self.perf.motion_pending.push(t);
                        }
                        let p = [r.cx(), r.cy()];
                        self.input(Input::Move(p), t);
                        self.input(Input::Down(p), t);
                        self.input(Input::Up(p), t);
                    } else {
                        log::warn!("bench: click target not found at t={:.2} view={:?} hover={:?}", t - b.t0, self.view, self.hover);
                    }
                }
                Step::Hover(f) => {
                    if let Some(r) = f(self) {
                        self.input(Input::Move([r.cx(), r.cy()]), t);
                    }
                }
                Step::Rss => {
                    b.idle_rss = super::perf::rss_mb();
                }
                Step::Finish => {
                    b.done = true;
                }
            }
        }
        let _ = drag_x;
        self.bench = Some(b);
    }

    pub fn bench_result_json(&self, platform: &str, no_vsync: bool) -> String {
        let b = self.bench.as_ref().unwrap();
        let fr = &self.perf.frames;
        let ms = |f: &super::perf::FrameRec| ((f.end - f.start) * 1000.0) as f32;
        let mut pan: Vec<f32> = fr.iter().filter(|f| f.phase == 2).map(ms).collect();
        let mut all: Vec<f32> = fr.iter().map(ms).collect();
        let pan_frames: Vec<&super::perf::FrameRec> = fr.iter().filter(|f| f.phase == 2).collect();
        let mut iv: Vec<f32> = pan_frames.windows(2).map(|w| ((w[1].shown - w[0].shown) * 1000.0) as f32).collect();
        let mut lat = self.perf.lat.clone();
        let n_lat = lat.len();
        // anim block: frames where something animated; a drop = interval > 1.5 x 16.67 ms
        // between two consecutive animating frames
        let mut anim_ms: Vec<f32> = fr.iter().filter(|f| f.phase == 3).map(ms).collect();
        let anim_frames = anim_ms.len();
        let dropped = fr.windows(2).filter(|w| w[0].phase == 3 && w[1].phase == 3 && (w[1].shown - w[0].shown) * 1000.0 > 1.5 * 1000.0 / 60.0).count();
        let mut mot = self.perf.motion_lat.clone();
        let pan_fps = if pan_frames.len() > 1 { (pan_frames.len() - 1) as f64 / (pan_frames.last().unwrap().shown - pan_frames[0].shown) } else { 0.0 };
        format!(
            concat!(
                "{{\"stack\":\"wgpu-custom\",\"platform\":\"{}\",\"backend\":\"{}\",\"adapter\":\"{}\",",
                "\"frame_ms\":{{\"pan_p50\":{:.3},\"pan_p99\":{:.3},\"all_p50\":{:.3},\"all_p99\":{:.3}}},",
                "\"interval_ms\":{{\"pan_p50\":{:.3},\"pan_p99\":{:.3}}},",
                "\"input_to_frame_ms\":{{\"p50\":{:.3},\"p99\":{:.3},\"n\":{}}},",
                "\"idle_rss_mb\":{:.1},\"frames\":{},\"pan_frames\":{},\"pan_fps\":{:.1},\"vsync\":{},\"scale\":{},",
                "\"anim\":{{\"frames\":{},\"frame_ms_p50\":{:.3},\"frame_ms_p99\":{:.3},\"dropped\":{},\"input_to_first_motion_ms_p50\":{:.3},\"input_to_first_motion_n\":{}}},",
                "\"loc\":{},\"loc_added_v2\":{}}}"
            ),
            platform,
            self.backend,
            self.adapter.replace('"', "'"),
            pct(&mut pan, 0.5),
            pct(&mut pan, 0.99),
            pct(&mut all, 0.5),
            pct(&mut all, 0.99),
            pct(&mut iv, 0.5),
            pct(&mut iv, 0.99),
            pct(&mut lat, 0.5),
            pct(&mut lat, 0.99),
            n_lat,
            b.idle_rss,
            fr.len(),
            pan_frames.len(),
            pan_fps,
            !no_vsync,
            self.scale,
            anim_frames,
            pct(&mut anim_ms, 0.5),
            pct(&mut anim_ms, 0.99),
            dropped,
            pct(&mut mot, 0.5),
            mot.len(),
            LOC,
            LOC as i64 - LOC_V1
        )
    }

    pub fn pan_summary(&self) -> String {
        let fr = &self.perf.frames;
        let mut pan: Vec<f32> = fr.iter().filter(|f| f.phase == 2).map(|f| ((f.end - f.start) * 1000.0) as f32).collect();
        let pf: Vec<&super::perf::FrameRec> = fr.iter().filter(|f| f.phase == 2).collect();
        let mut iv: Vec<f32> = pf.windows(2).map(|w| ((w[1].shown - w[0].shown) * 1000.0) as f32).collect();
        format!("Pan bench: frame p50 {:.2} / p99 {:.2} ms · interval p50 {:.1} / p99 {:.1} ms", pct(&mut pan, 0.5), pct(&mut pan, 0.99), pct(&mut iv, 0.5), pct(&mut iv, 0.99))
    }
}
