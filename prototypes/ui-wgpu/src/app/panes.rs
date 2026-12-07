//! The Panes view: machine sections side by side, each with a split tree of panes, the pane
//! chrome (title bar, hover tools with tooltips, dimming), the focus ring overlay, the
//! terminal cursor overlay, run-pane linking ("follow the nearest Runs pane"), the S/M/L size
//! classes (PANES.md) and the per-pane animations (split-in, close, zoom, morph, stagger).
//!
//! Hits owned here use `Hit::Ui(4, a, b)`: a=1 section "+", 2 section "×" (b = section),
//! 3 "Pick a run ▾" (b = pane), 1000+i a run in that menu, 2000+c Runs sort column,
//! 6 Chart "seeds" toggle, 7 State "Needs you" chip.

use super::chart::{self, fmt_count, nice_step, ColVal, N, SEEDS};
use super::model::Mach;
use super::term::{self, Cur};
use super::theme::*;
use super::tree::{dur, is_tiny, size_class, Dir, Kind, Pid, CLS_L, CLS_S, WS_PANES, WS_QL};
use super::{btop, icons, svgicon, App, Hit, Tool, ViewKind};
use crate::gfx::anim::{ease, lerp};
use crate::gfx::paint::{alpha, mix, Align, Painter, Rect, Rgba};
use crate::gfx::text::{Font, TStyle};
use std::collections::VecDeque;
use std::f32::consts::PI;

pub const UI: u8 = 4;
pub const A_SEC_ADD: u16 = 1;
pub const A_SEC_CLOSE: u16 = 2;
pub const A_PICK: u16 = 3;
pub const A_SEEDS: u16 = 6;
pub const A_NEED: u16 = 7;
pub const A_PICK_ROW: u16 = 1000;
pub const A_SORT: u16 = 2000;

const HEAD: f32 = 34.0;
const ADD_W: f32 = 36.0;
const GAP: f32 = 10.0;

pub const M13: TStyle = TStyle::new(Font::Mono, 13.0).lh(17.0);
pub const M20: TStyle = TStyle::new(Font::Mono, 20.0).lh(24.0);
pub const M38: TStyle = TStyle::new(Font::Mono, 38.0).lh(42.0);
pub const T15M: TStyle = TStyle::new(Font::SansMed, 15.0).lh(20.0);
pub const T14: TStyle = TStyle::new(Font::Sans, 14.0).lh(19.0);

/// Where a run pane gets its run (PANES.md §2).
#[derive(Clone, Debug, PartialEq)]
pub enum RunSrc {
    /// compared arm (1 or 2), seed, the run's name, pinned from "Pick a run ▾"
    Run { arm: usize, seed: usize, name: String, pinned: bool },
    /// Panes view, no Runs pane in the section and nothing pinned yet
    Pick,
    /// the section's machine has no runs
    NoRuns(&'static str),
    /// runs exist but the mock has no curves for them (rosie)
    NoData(&'static str),
}

pub fn f3(v: f32) -> String {
    format!("{}{:.3}", if v >= 0.0 { "+" } else { "−" }, v.abs())
}

/// The mockup's lvl(): warning-type metrics go green/yellow/red by fill, others use c3.
fn lvl(f: f32, name: &str) -> Rgba {
    let warn = matches!(name, "Memory" | "Temp" | "Power" | "Disk");
    if !warn {
        C3()
    } else if f < 0.7 {
        OK()
    } else if f < 0.9 {
        RUN()
    } else {
        BAD()
    }
}

/// Memory per job (the mockup's MACH procs, 4th column), shown at L.
fn proc_mem(name: &str) -> &'static str {
    match name {
        "carry4x-s3" => "12 GB",
        "carry4x-s5" => "11 GB",
        "turingd" => "0.2 GB",
        "tok-unigram-s2" => "31 GB",
        "tok-unigram-s3" => "30 GB",
        "hf-eval" => "18 GB",
        "ghostty" => "0.4 GB",
        "turing" => "0.3 GB",
        _ => "—",
    }
}

fn sparkline(p: &mut Painter, r: Rect, data: &VecDeque<f32>) {
    if data.len() < 2 || r.w < 2.0 {
        return;
    }
    let mn = data.iter().cloned().fold(f32::MAX, f32::min);
    let mx = data.iter().cloned().fold(f32::MIN, f32::max);
    // keep a floor on the range (10% of the value) so tiny jitter is not blown up to full
    // height; a near-flat history then sits as a calm line around the middle
    let floor = (mx.abs().max(mn.abs()) * 0.1).max(1.0);
    let rg = (mx - mn).max(floor);
    let mn = (mx + mn) * 0.5 - rg * 0.5;
    let n = data.len();
    let pts: Vec<[f32; 2]> = data.iter().enumerate().map(|(i, v)| [r.x + r.w * i as f32 / (n - 1) as f32, r.y + r.h - 2.0 - (v - mn) / rg * (r.h - 4.0)]).collect();
    let c = alpha(C3(), 0.12);
    p.area(&pts, r.b(), c, c);
    p.polyline(&pts, 1.5, C3());
}

/// A soft glow under a polyline: a triangle strip, opaque-ish at the centre, 0 at the edges.
fn glow(p: &mut Painter, pts: &[[f32; 2]], half: f32, c: Rgba) {
    if pts.len() < 2 {
        return;
    }
    let edge = alpha(c, 0.0);
    let normal = |i: usize| -> [f32; 2] {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(pts.len() - 1)];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt().max(1e-4);
        [-dy / l * half, dx / l * half]
    };
    let mut prev = (pts[0], normal(0));
    for i in 1..pts.len() {
        let cur = (pts[i], normal(i));
        let (a, na) = prev;
        let (b, nb) = cur;
        for s in [1.0f32, -1.0] {
            let ao = [a[0] + na[0] * s, a[1] + na[1] * s];
            let bo = [b[0] + nb[0] * s, b[1] + nb[1] * s];
            p.tri(a, b, bo, c, c, edge);
            p.tri(a, bo, ao, c, edge, edge);
        }
        prev = cur;
    }
}

/// Dashed rounded outline (the "add section" column). The SDF shader has no dashes, so: rects.
fn dashed(p: &mut Painter, r: Rect, rad: f32, c: Rgba) {
    let (d, g) = (4.0f32, 3.0f32);
    let mut x = r.x + rad;
    while x < r.r() - rad {
        let w = d.min(r.r() - rad - x);
        p.rect(Rect::new(x, r.y, w, 1.0), 0.0, c);
        p.rect(Rect::new(x, r.b() - 1.0, w, 1.0), 0.0, c);
        x += d + g;
    }
    let mut y = r.y + rad;
    while y < r.b() - rad {
        let h = d.min(r.b() - rad - y);
        p.rect(Rect::new(r.x, y, 1.0, h), 0.0, c);
        p.rect(Rect::new(r.r() - 1.0, y, 1.0, h), 0.0, c);
        y += d + g;
    }
    for (cx, cy, st) in [(r.x + rad, r.y + rad, 1.5 * PI), (r.r() - rad, r.y + rad, 0.0), (r.r() - rad, r.b() - rad, 0.5 * PI), (r.x + rad, r.b() - rad, PI)] {
        p.arc(cx, cy, rad - 0.5, 1.0, st + 0.3, 0.9, c);
    }
}

/// A vertical dashed line (MDE marker).
pub fn vdash(p: &mut Painter, x: f32, y0: f32, y1: f32, c: Rgba) {
    let mut y = y0;
    while y < y1 {
        p.rect(Rect::new(x, y, 1.0, 3.0f32.min(y1 - y)), 0.0, c);
        y += 6.0;
    }
}

/// Points around a rounded rect, clockwise from the end of the top-left corner (like an SVG
/// rect's path), for the focus ring's Draw mode.
fn perimeter(r: Rect, rad: f32) -> Vec<[f32; 2]> {
    let rad = rad.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    let mut v = Vec::with_capacity(48);
    let corner = |v: &mut Vec<[f32; 2]>, cx: f32, cy: f32, a0: f32| {
        for i in 0..=8 {
            let a = a0 + i as f32 / 8.0 * PI * 0.5;
            v.push([cx + rad * a.cos(), cy + rad * a.sin()]);
        }
    };
    v.push([r.x + rad, r.y]);
    corner(&mut v, r.r() - rad, r.y + rad, -PI * 0.5);
    corner(&mut v, r.r() - rad, r.b() - rad, 0.0);
    corner(&mut v, r.x + rad, r.b() - rad, PI * 0.5);
    corner(&mut v, r.x + rad, r.y + rad, PI);
    v
}

/// The first `frac` of a polyline by length.
fn partial(pts: &[[f32; 2]], frac: f32) -> Vec<[f32; 2]> {
    let lens: Vec<f32> = pts.windows(2).map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt()).collect();
    let total: f32 = lens.iter().sum();
    let mut left = total * frac.clamp(0.0, 1.0);
    let mut out = vec![pts[0]];
    for (i, l) in lens.iter().enumerate() {
        if left >= *l {
            out.push(pts[i + 1]);
            left -= l;
        } else {
            let t = if *l > 0.0 { left / l } else { 0.0 };
            out.push([lerp(pts[i][0], pts[i + 1][0], t), lerp(pts[i][1], pts[i + 1][1], t)]);
            break;
        }
    }
    out
}

fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Health => "gauge",
        Kind::Runs => "list",
        Kind::Chart => "chart",
        Kind::Btop | Kind::Term => "term",
        Kind::State => "pulse",
        Kind::Batch => "grid",
    }
}

fn draw_icon(p: &mut Painter, name: &str, x: f32, y: f32, s: f32, c: Rgba) {
    if svgicon::has(name) {
        svgicon::icon(p, name, x, y, s, c);
        return;
    }
    match name {
        "gauge" => icons::gauge(p, x, y, s, c),
        "list" => icons::list(p, x, y, s, c),
        "chart" => icons::chart_icon(p, x, y, s, c),
        "pulse" => icons::pulse(p, x, y, s, c),
        "grid" => icons::grid(p, x, y, s, c),
        "cols" => icons::cols(p, x, y, s, c),
        "rows" => icons::rows(p, x, y, s, c),
        "max" => icons::maxi(p, x, y, s, c),
        "x" => icons::cross(p, x + s * 0.5, y + s * 0.5, s, c),
        "plus" => icons::plus(p, x + s * 0.5, y + s * 0.5, s, c),
        _ => icons::term(p, x, y, s, c),
    }
}

impl App {
    // ---------------- per-frame shell sync ----------------

    /// Once per frame: follower clock, prefs the shell needs, machines with runs, notices
    /// raised by the shell, cursor jumps after a theme or setting change, screenshot steps.
    pub fn panes_frame(&mut self) {
        if self.sh.frame_no == self.frames {
            return;
        }
        self.sh.frame_no = self.frames;
        let now = self.now;
        self.sh.frame_dt = ((now - self.sh.last_t).max(0.0) as f32).min(0.064);
        self.sh.last_t = now;
        self.sh.following = false;
        self.sh.menu_req = None;
        self.sh.pop_req = None;
        self.sh.focus_mode = match self.prefs.get("focus") {
            "draw" => 1,
            "fade" => 2,
            "instant" => 3,
            _ => 0,
        };
        for i in 0..self.world.machs.len() {
            let has = !self.world.runs(i).is_empty();
            if i < self.sh.mach_runs.len() {
                self.sh.mach_runs[i].0 = has;
            } else {
                let why: &'static str = Box::leak(format!("{} has no runs", self.world.machs[i].name).into_boxed_str());
                self.sh.mach_runs.push((has, why));
            }
        }
        for n in std::mem::take(&mut self.sh.pending_notice) {
            self.notice(n, false, 2.6);
        }
        if self.term_jump {
            for p in self.sh.panes.iter_mut() {
                p.cur_jump = true;
            }
            self.term_jump = false;
        }
        if self.view == ViewKind::Agents {
            self.sh.ring_jump = true;
        }
        let due: Vec<u8> = self.sh.shot_steps.iter().filter(|s| s.0 <= now).map(|s| s.1).collect();
        self.sh.shot_steps.retain(|s| s.0 > now);
        for a in due {
            self.shot_step(a);
        }
    }

    fn inactive_level(&self) -> f32 {
        match self.prefs.get("inactive") {
            ".7" | "0.7" => 0.7,
            "1" | "1.0" => 1.0,
            _ => 0.5,
        }
    }

    /// Shortcut hint in the platform style: "⇧⌘D" on macOS, "Ctrl+Shift+D" elsewhere.
    pub fn key_hint(&self, shift: bool, k: &str) -> String {
        if self.mac {
            format!("{}⌘{}", if shift { "⇧" } else { "" }, k)
        } else {
            let k = if k == "↩" { "Enter" } else { k };
            format!("Ctrl+{}{}", if shift { "Shift+" } else { "" }, k)
        }
    }

    // ---------------- run linking (PANES.md §2) ----------------

    /// The run a run pane shows: the session's run in session tabs, the nearest Runs pane's
    /// selection in a Panes-view section, else its pinned run or "Pick a run ▾"; the quick
    /// look shows the focused run pane's run, else the selected run.
    pub fn run_src(&self, id: Pid) -> RunSrc {
        let Some(pn) = self.sh.try_pane(id) else { return RunSrc::Pick };
        let sec = &self.sh.sections[pn.sec];
        let selected = || RunSrc::Run { arm: self.world.arm, seed: self.world.seed, name: format!("{}-s{}", chart::ARMS[self.world.arm], self.world.seed + 1), pinned: false };
        match sec.ws {
            WS_QL => {
                if let Some(src) = self.sh.ql_src.filter(|&s| s != id) {
                    if let Some(q) = self.sh.try_pane(src) {
                        if q.kind.is_run() && self.sh.sections[q.sec].ws != WS_QL {
                            if let r @ RunSrc::Run { .. } = self.run_src(src) {
                                return r;
                            }
                        }
                    }
                }
                selected()
            }
            WS_PANES => {
                let m = sec.machine;
                if !self.sh.machine_has_runs(m) {
                    return RunSrc::NoRuns(self.world.machs.get(m).map(|x| x.name).unwrap_or("this machine"));
                }
                let curves = self.world.machs.get(m).map(|x| x.name == "cthulhu").unwrap_or(false);
                let mut ids = Vec::new();
                self.sh.panes_in(sec.root, &mut ids);
                let c = [pn.rect.cx(), pn.rect.cy()];
                let near = ids
                    .iter()
                    .filter_map(|&i| self.sh.try_pane(i))
                    .filter(|q| q.kind == Kind::Runs && q.closing.is_none())
                    .map(|q| (q.rect.cx() - c[0]).powi(2) + (q.rect.cy() - c[1]).powi(2))
                    .fold(None, |a: Option<f32>, d| Some(a.map_or(d, |a| a.min(d))));
                if near.is_some() {
                    return if curves { selected() } else { RunSrc::NoData(self.world.machs[m].name) };
                }
                match pn.pin {
                    Some(i) => {
                        let rows = self.world.runs(m);
                        match rows.get(i) {
                            Some(r) => match r.arm {
                                Some(a) => RunSrc::Run { arm: if a == 0 { self.world.arm } else { a }, seed: r.seed, name: r.name.clone(), pinned: true },
                                None => RunSrc::NoData(self.world.machs[m].name),
                            },
                            None => RunSrc::Pick,
                        }
                    }
                    None => RunSrc::Pick,
                }
            }
            _ => selected(),
        }
    }

    /// Pane title (PAN-03), with the link state for run panes: "carry2x-s1" or "… · pinned".
    pub fn pane_title(&self, id: Pid) -> String {
        let pn = self.sh.pane(id);
        let src = if pn.kind.is_run() { Some(self.run_src(id)) } else { None };
        let pinned = matches!(src, Some(RunSrc::Run { pinned: true, .. }));
        let base = match pn.kind {
            Kind::Chart => match &src {
                Some(RunSrc::Run { name, .. }) => name.clone(),
                _ => "Chart".to_string(),
            },
            Kind::Batch => "Batch b03".to_string(),
            Kind::Term => pn.term.title().to_string(),
            k => k.title().to_string(),
        };
        if pinned && pn.kind == Kind::Chart {
            format!("{} · pinned", base)
        } else if pinned {
            format!("{} · {}", base, match &src {
                Some(RunSrc::Run { name, .. }) => name.as_str(),
                _ => "",
            })
        } else {
            base
        }
    }

    // ---------------- actions ----------------

    /// Split `id` making `want`, or a Terminal plus a notice if `want` isn't allowed there
    /// (PANES.md §3). The split keys and pane tools should call this.
    pub fn split_checked(&mut self, id: Pid, dir: Dir, want: Kind) -> Pid {
        let sec = self.sh.pane(id).sec;
        let (kind, why) = self.sh.fallback_kind(want, sec);
        if let Some(why) = why {
            self.notice(format!("{} · opened a Terminal instead", why), false, 2.6);
        }
        let nid = self.sh.split(id, dir, kind, self.now);
        if kind == Kind::Chart {
            self.active_chart = Some(nid);
        }
        nid
    }

    /// TRM-08: open an agent CLI (None = the default agent) in a terminal split right of the
    /// focused pane. From the Agents board it switches to Panes first.
    pub fn open_agent_impl(&mut self, cli: Option<&str>) {
        let id = cli.map(|s| s.to_string()).unwrap_or_else(|| self.prefs.get("agent").to_string());
        let ai = term::agent_index(&id).unwrap_or(0);
        if self.view == ViewKind::Agents {
            self.set_view(ViewKind::Panes);
        }
        let mut f = self.sh.focus;
        let ok = self.sh.try_pane(f).map(|p| p.closing.is_none() && self.sh.section_visible(p.sec)).unwrap_or(false);
        if !ok {
            match self.sh.visible_panes().first() {
                Some(&v) => f = v,
                None => return,
            }
        }
        let m = self.sh.sections[self.sh.pane(f).sec].machine;
        let pid = self.sh.split(f, Dir::Row, Kind::Term, self.now);
        let p = self.sh.pane_mut(pid);
        p.term = term::Term::boot_agent(m, ai);
        p.cur_jump = true;
        let a = &term::AGENTS[ai];
        self.notice(format!("◆ {} opened beside your pane · agent.open --cli {}", a.name, a.id), false, 2.6);
    }

    /// CHT-09: `,` / `.` move the shared chart step by one mockup step (Shift: 10, pass ±10).
    /// Does nothing while a terminal has the keyboard.
    pub fn chart_scrub(&mut self, d: i32) {
        if self.sh.try_pane(self.sh.focus).map(|p| p.kind == Kind::Term).unwrap_or(false) {
            return;
        }
        let step = (N / 200) as f64;
        self.sh.step_t = (self.sh.step_t + d as f64 * step).clamp(0.0, N as f64);
        self.needs_redraw = true;
    }

    /// Clicks on the hits this file owns (`Hit::Ui(4, ..)`), and closing open menus and
    /// popovers on any other click. Returns true when the click was used.
    pub fn panes_down(&mut self, h: Option<Hit>) -> bool {
        let now = self.now;
        let keeps_menu = matches!(h, Some(Hit::Ui(UI, a, _)) if a == A_PICK || (A_PICK_ROW..A_SORT).contains(&a));
        let keeps_pop = matches!(h, Some(Hit::Ui(UI, A_NEED, _)) | Some(Hit::StateAnswer(_)));
        for p in self.sh.panes.iter_mut() {
            if !keeps_menu {
                p.menu = false;
            }
            if !keeps_pop {
                p.pop = false;
            }
        }
        let Some(Hit::Ui(UI, a, b)) = h else { return false };
        match a {
            A_SEC_ADD => {
                let si = b as usize;
                if si < self.sh.sections.len() {
                    let first = self.sh.first_pane(self.sh.sections[si].root);
                    self.sh.split(first, Dir::Row, Kind::Term, now);
                }
            }
            A_SEC_CLOSE => {
                if let Err(m) = self.sh.close_section(b as usize, now) {
                    self.notice(m, false, 2.2);
                }
            }
            A_PICK => {
                let id = b as Pid;
                self.sh.set_focus(id, now);
                if let Some(p) = self.sh.panes.iter_mut().find(|p| p.id == id) {
                    p.menu = !p.menu;
                }
            }
            A_SEEDS => {
                let id = b as Pid;
                self.sh.set_focus(id, now);
                if let Some(p) = self.sh.panes.iter_mut().find(|p| p.id == id) {
                    p.chart.seeds = !p.chart.seeds;
                }
            }
            A_NEED => {
                let id = b as Pid;
                if let Some(p) = self.sh.panes.iter_mut().find(|p| p.id == id) {
                    p.pop = !p.pop;
                }
            }
            x if (A_PICK_ROW..A_SORT).contains(&x) => {
                let id = b as Pid;
                if let Some(p) = self.sh.panes.iter_mut().find(|p| p.id == id) {
                    p.pin = Some((x - A_PICK_ROW) as usize);
                    p.menu = false;
                }
                self.sh.set_focus(id, now);
            }
            x if x >= A_SORT => {
                let id = b as Pid;
                let col = (x - A_SORT) as u8;
                self.sh.set_focus(id, now);
                if let Some(p) = self.sh.panes.iter_mut().find(|p| p.id == id) {
                    p.sort = if p.sort.0 == col { (col, !p.sort.1) } else { (col, false) };
                }
            }
            _ => return false,
        }
        true
    }

    /// CUR-07: the mouse cursor for what's under the pointer. 0 default, 1 pointer (buttons),
    /// 2 text (terminal), 3 col-resize, 4 row-resize.
    pub fn mouse_cursor(&self) -> u8 {
        match self.hover {
            Some(Hit::Divider(n, _)) => match self.sh.nodes.get(n).and_then(|x| x.as_ref()).map(|x| &x.k) {
                Some(super::tree::NodeK::Split(Dir::Row, _)) => 3,
                _ => 4,
            },
            Some(Hit::Pane(id)) => {
                let term = self.sh.try_pane(id).map(|p| p.kind == Kind::Term && self.mouse[1] > p.rect.y + 32.0).unwrap_or(false);
                if term { 2 } else { 0 }
            }
            Some(Hit::RunRow(..)) | Some(Hit::Card(_)) | Some(Hit::PalRow(_)) | Some(Hit::ChartPlot(_)) | None => 0,
            Some(Hit::BoardBg) | Some(Hit::Scrim) | Some(Hit::MenuScrim) | Some(Hit::QlBox) | Some(Hit::PalBox) => 0,
            Some(_) => 1,
        }
    }

    // ---------------- the Panes view ----------------

    pub fn draw_panes(&mut self, p: &mut Painter, area: Rect) {
        self.panes_frame();
        let now = self.now;
        let div0 = self.sh.dividers.len();
        let current = self.view == ViewKind::Panes;
        // ---- sections, side by side (flex with animated grows; hidden ones also lose their gap)
        let n = self.sh.sections.len();
        // phone width: only the focused pane's section is shown (no animation)
        let narrow_sec = if self.narrow { self.sh.try_pane(self.sh.focus).map(|p| p.sec) } else { None };
        let grows: Vec<f32> = self
            .sh
            .sections
            .iter()
            .enumerate()
            .map(|(i, s)| match narrow_sec {
                _ if s.ws != WS_PANES => 0.0,
                Some(ns) => if i == ns { s.base } else { 0.0 },
                None => s.grow.get(now).max(0.0),
            })
            .collect();
        let gapf: Vec<f32> = self.sh.sections.iter().zip(&grows).map(|(s, g)| (g / s.base).clamp(0.0, 1.0)).collect();
        let gaps: f32 = gapf.iter().map(|g| g * GAP).sum();
        let add_w = if self.narrow { -GAP } else { ADD_W };
        let free = (area.w - add_w - gaps).max(0.0);
        let sum: f32 = grows.iter().sum::<f32>().max(1e-6);
        let mut x = area.x;
        for i in 0..n {
            let w = free * grows[i] / sum;
            let r = Rect::new(x, area.y, w, area.h);
            self.sh.sections[i].head = Rect::new(r.x, r.y, r.w, HEAD);
            self.sh.sections[i].area = Rect::new(r.x, r.y + HEAD, r.w, r.h - HEAD);
            x += w + gapf[i] * GAP;
        }
        // add-section column
        let add = Rect::new(area.r() - ADD_W, area.y + HEAD, ADD_W, area.h - HEAD);
        if !self.narrow {
            self.draw_add_column(p, add);
        }

        let zoomed = self.sh.zoom;
        let zt = self.sh.zoom_t.get(now);
        let zf = self.sh.zoom_fade.get(now);
        for si in 0..n {
            let sec_op = self.sh.sections[si].op.get(now);
            let hr = self.sh.sections[si].head;
            if self.sh.sections[si].ws != WS_PANES || hr.w < 2.0 || sec_op <= 0.001 {
                continue;
            }
            p.save();
            p.opacity *= sec_op;
            p.clip_to(Rect::new(hr.x - 2.0, hr.y, hr.w + 4.0, area.h));
            self.draw_section_head(p, si, hr, current);
            p.opacity *= self.sh.sections[si].area_op.get(now);
            self.draw_section_body(p, si, zoomed, zf, sec_op > 0.5);
            p.restore();
        }
        self.draw_divider_handles(p, div0);
        // zoomed pane on top (layer 1, so it covers the other panes' text too)
        if let Some(z) = zoomed {
            if self.sh.sections[self.sh.pane(z).sec].ws == WS_PANES {
                self.draw_zoomed(p, z, zt);
            }
        }
        if current {
            self.draw_overlays(p);
        }
    }

    /// Popups that must sit above every pane (run menu, State popover) and the focus ring.
    pub fn draw_overlays(&mut self, p: &mut Painter) {
        self.draw_run_menu(p);
        self.draw_need_pop(p);
        self.draw_ring(p);
    }

    /// Lay out one section's tree in its area and draw its panes (not the zoomed one).
    pub fn draw_section_body(&mut self, p: &mut Painter, si: usize, zoomed: Option<Pid>, zf: f32, live: bool) {
        let now = self.now;
        let ar = self.sh.sections[si].area;
        let root = self.sh.sections[si].root;
        self.sh.layout(root, ar, now);
        let mut ids = Vec::new();
        self.sh.panes_in(root, &mut ids);
        let has_zoom = zoomed.map(|z| self.sh.pane(z).sec == si).unwrap_or(false);
        for id in ids {
            if Some(id) == zoomed {
                continue;
            }
            let r = self.sh.pane(id).rect;
            let a = if has_zoom { 1.0 - zf } else { 1.0 };
            self.draw_pane_animated(p, id, r, a, a > 0.5 && live);
        }
    }

    /// Divider hit rects (and the hover handle) for dividers laid out since index `from`.
    pub fn draw_divider_handles(&mut self, p: &mut Painter, from: usize) {
        let divs: Vec<_> = self.sh.dividers[from.min(self.sh.dividers.len())..].to_vec();
        for (r, nid, k, dir) in divs {
            let h = Hit::Divider(nid, k);
            if self.hover == Some(h) || matches!(self.drag_divider(), Some((a, b)) if a == nid && b == k) {
                let hr = if dir == Dir::Row { Rect::new(r.cx() - 1.0, r.cy() - 14.0, 2.0, 28.0) } else { Rect::new(r.cx() - 14.0, r.cy() - 1.0, 28.0, 2.0) };
                p.rect(hr, 1.0, LINE());
            }
            self.hits.push((r, h));
        }
    }

    /// The zoomed pane grows from its rect to its section's area, in layer 1 (above the
    /// other panes' text).
    pub fn draw_zoomed(&mut self, p: &mut Painter, z: Pid, zt: f32) {
        let now = self.now;
        let pane = self.sh.pane(z);
        let si = pane.sec;
        let from = pane.rect;
        let to = self.sh.sections[si].area;
        let r = Rect::new(lerp(from.x, to.x, zt), lerp(from.y, to.y, zt), lerp(from.w, to.w, zt), lerp(from.h, to.h, zt));
        p.save();
        p.layer(1);
        p.opacity *= self.sh.sections[si].op.get(now) * self.sh.sections[si].area_op.get(now);
        self.draw_pane_animated(p, z, r, 1.0, true);
        p.restore();
    }

    fn draw_add_column(&mut self, p: &mut Painter, add: Rect) {
        let hov = self.hover == Some(Hit::AddSec);
        if hov {
            p.rect(add, 12.0, H6());
        }
        dashed(p, add, 12.0, LINE());
        icons::plus(p, add.cx(), add.cy(), 16.0, if hov { FG() } else { MUTE() });
        self.hits.push((add, Hit::AddSec));
        self.tip(add, "Add a machine section");
    }

    fn drag_divider(&self) -> Option<(usize, usize)> {
        match &self.drag {
            Some(super::Drag::Divider { node, k, .. }) => Some((*node, *k)),
            _ => None,
        }
    }

    /// SEC-03/04: chip (icon, name, ok dot, chevron), live metric, and the hover actions
    /// "+" (Add pane) and "×" (Close section).
    fn draw_section_head(&mut self, p: &mut Painter, si: usize, hr: Rect, live: bool) {
        let now = self.now;
        let m = &self.world.machs[self.sh.sections[si].machine];
        let (icon, name, head) = (m.icon, m.name, m.head());
        let cy = hr.cy();
        let nw = p.measure(name, &T13M)[0];
        let chip = Rect::new(hr.x + 4.0, cy - 14.0, 8.0 + 16.0 + 8.0 + nw + 8.0 + 7.0 + 8.0 + 12.0 + 10.0, 28.0);
        if self.hover == Some(Hit::SecChip(si)) {
            p.rect(chip, 8.0, H8());
        }
        icons::machine(p, icon, chip.x + 8.0, cy - 8.0, 16.0, FG());
        let tx = chip.x + 32.0;
        p.text_mid(tx, cy, name, &T13M, FG(), Align::Left);
        let dx = tx + nw + 8.0 + 3.5;
        p.circle(dx, cy, 6.5, alpha(OK(), 0.18));
        p.circle(dx, cy, 3.5, OK());
        icons::chevron(p, dx + 3.5 + 8.0 + 6.0, cy, 12.0, MUTE());
        p.text_mid(chip.r() + 8.0, cy, &head, &M12, MUTE(), Align::Left);
        self.hits.push((chip, Hit::SecChip(si)));
        // hover actions (opacity 90 ms)
        let s = &self.sh.sections[si];
        let whole = Rect::new(hr.x, hr.y, hr.w, hr.h + s.area.h);
        let on = live && !s.removing && whole.contains(self.mouse) && self.menu.is_none();
        self.sh.sections[si].hover_f.set(if on { 1.0 } else { 0.0 }, now, 0.09);
        let hf = self.sh.sections[si].hover_f.get(now);
        if hf <= 0.001 {
            return;
        }
        let close = Rect::new(hr.r() - 4.0 - 26.0, cy - 13.0, 26.0, 26.0);
        let plus = Rect::new(close.x - 2.0 - 26.0, cy - 13.0, 26.0, 26.0);
        if plus.x < chip.r() + 8.0 {
            return;
        }
        p.save();
        p.opacity *= hf;
        for (r, a) in [(plus, A_SEC_ADD), (close, A_SEC_CLOSE)] {
            let h = Hit::Ui(UI, a, si as u16);
            let hov = self.hover == Some(h);
            if hov {
                p.rect(r, 7.0, H8());
            }
            let c = if hov { FG() } else { MUTE() };
            draw_icon(p, if a == A_SEC_ADD { "plus" } else { "x" }, r.cx() - 7.0, r.cy() - 7.0, 14.0, c);
            if on {
                self.hits.push((r, h));
            }
        }
        p.restore();
        if on {
            let k = self.key_hint(false, "D");
            self.tip(plus, format!("Add pane|{}", k));
            self.tip(close, "Close section");
        }
    }

    /// Draw a pane with its entrance/exit animation. Closing (scale) and stagger (blur) go
    /// through an offscreen sprite: glyphon text can't be scaled or blurred in place.
    pub fn draw_pane_animated(&mut self, p: &mut Painter, id: Pid, r: Rect, a: f32, live: bool) {
        let now = self.now;
        let pane = self.sh.pane(id);
        let mut op = a * pane.enter.get(now);
        let mut scale = 1.0;
        let mut dy = 0.0;
        let mut blur = 0.0;
        let mut sprite = false;
        if let Some(t0) = pane.closing {
            let t = (((now - t0) as f32) / dur::CLOSE).clamp(0.0, 1.0);
            op *= 1.0 - t;
            scale = 1.0 - 0.03 * ease(t);
            sprite = true;
        }
        if let Some(t0) = pane.stag {
            let t = (((now - t0) as f32) / dur::IN).clamp(0.0, 1.0);
            let e = ease(t);
            op *= e.clamp(0.0, 1.0);
            dy = 10.0 * (1.0 - e);
            blur = 6.0 * (1.0 - t);
            sprite = true;
        }
        let live = live && pane.closing.is_none();
        if op <= 0.002 || r.w < 1.0 || r.h < 1.0 {
            return;
        }
        // where the focus ring should go (screen space)
        if a > 0.5 {
            let frames = self.frames;
            let pm = self.sh.pane_mut(id);
            pm.vis = r.translate(p.origin[0], p.origin[1]);
            pm.vis_frame = frames;
        }
        if !sprite {
            p.save();
            p.opacity *= op;
            self.draw_pane(p, id, r, live);
            p.restore();
            return;
        }
        let m = 16.0;
        let hits = self.hits.len();
        let s = p.begin_sprite(r.w + 2.0 * m, r.h + 2.0 * m);
        self.draw_pane(p, id, Rect::new(m, m, r.w, r.h), false);
        p.end_sprite();
        self.hits.truncate(hits);
        p.draw_sprite_blur(s, r.cx(), r.cy() + dy, 0.0, scale, op, blur);
        if live {
            // still clickable while it fades in
            self.hits.push((r, Hit::Pane(id)));
        }
    }

    pub fn draw_pane(&mut self, p: &mut Painter, id: Pid, r: Rect, live: bool) {
        self.panes_frame();
        let now = self.now;
        let hits0 = self.hits.len();
        let (f, hov, kind, body_op, sec) = {
            let pn = self.sh.pane(id);
            (pn.focus_f.get(now), pn.hover_f.get(now), pn.kind, pn.body.get(now), pn.sec)
        };
        let machine = self.sh.sections[sec].machine;
        let ql = self.sh.sections[sec].ws == WS_QL;
        let f = if ql { 1.0 } else { f };
        // unfocused: fill 70 % pane / 30 % bg and every child at the inactive level (PAN-10)
        let dim = lerp(self.inactive_level(), 1.0, f);
        let bg = mix(mix(PANE(), BG(), 0.3), PANE(), f);
        p.rect_border(r, 12.0, bg, 1.0, LINE());
        self.hits.push((r, Hit::Pane(id)));
        p.save();
        p.clip_to(r);
        p.opacity *= dim;
        let tiny = is_tiny(r.w, r.h);
        let body = Rect::new(r.x, r.y + 32.0, r.w, (r.h - 32.0).max(0.0));
        // size class with the dead band; a change crossfades the body (fast 160)
        let cls = {
            let pn = self.sh.pane_mut(id);
            let c = size_class(body.w, body.h, if pn.class_set { Some(pn.class) } else { None });
            if !pn.class_set {
                pn.class = c;
                pn.class_prev = c;
                pn.class_set = true;
            } else if c != pn.class {
                pn.class_prev = pn.class;
                pn.class = c;
                pn.class_t = now;
            }
            c
        };
        // title bar
        let title = self.pane_title(id);
        self.sh.pane_mut(id).title = title.clone();
        let tc = mix(MUTE(), FG(), f);
        let cy = r.y + 16.0;
        draw_icon(p, kind_icon(kind), r.x + 12.0, cy - 7.0, 14.0, tc);
        let mut tools: Vec<Tool> = Vec::new();
        match kind {
            Kind::Health => tools.push(Tool::Btop),
            Kind::Btop => tools.push(Tool::Health),
            _ => {}
        }
        tools.extend([Tool::SplitRight, Tool::SplitDown, Tool::Zoom, Tool::Close]);
        let tw = tools.len() as f32 * 25.0;
        let show_tools = !tiny && (hov > 0.0 || live);
        let key_num = if tiny { self.key_number(id, kind, machine) } else { String::new() };
        let knw = if key_num.is_empty() { 0.0 } else { p.measure(&key_num, &M12)[0] + 12.0 };
        let room = r.w - 34.0 - 8.0 - knw - if show_tools && hov > 0.0 { tw } else { 0.0 };
        if room > 12.0 {
            p.text_box(r.x + 34.0, cy - 8.0, room, 1, &title, &T12M, tc);
        }
        if tiny && !key_num.is_empty() && body.h < 30.0 {
            p.text_mid(r.r() - 10.0, cy, &key_num, &M12, FG(), Align::Right);
        }
        if show_tools {
            let mut x = r.r() - 6.0 - tw;
            for t in tools {
                let b = Rect::new(x, cy - 11.0, 24.0, 22.0);
                let bh = self.hover == Some(Hit::Tool(id, t));
                p.save();
                p.opacity *= hov;
                if bh {
                    p.rect(b, 6.0, H8());
                }
                let c = if bh { FG() } else { MUTE() };
                let (ix, iy) = (b.cx() - 7.0, b.cy() - 7.0);
                let name = match t {
                    Tool::Btop => "term",
                    Tool::Health => "gauge",
                    Tool::SplitRight => "cols",
                    Tool::SplitDown => "rows",
                    Tool::Zoom => "max",
                    Tool::Close => "x",
                };
                draw_icon(p, name, ix, iy, 14.0, c);
                p.restore();
                // tools stay clickable at opacity 0, like CSS
                self.hits.push((b, Hit::Tool(id, t)));
                if live && hov > 0.5 {
                    let tip = match t {
                        Tool::Btop => "Open btop on this machine".to_string(),
                        Tool::Health => "Back to Health".to_string(),
                        Tool::SplitRight => format!("Split right|{}", self.key_hint(false, "D")),
                        Tool::SplitDown => format!("Split down|{}", self.key_hint(true, "D")),
                        Tool::Zoom => format!("Zoom|{}", self.key_hint(true, "↩")),
                        Tool::Close => format!("Close|{}", self.key_hint(false, "W")),
                    };
                    self.tip(b, tip);
                }
                x += 25.0;
            }
        }
        // body
        p.save();
        p.opacity *= body_op;
        p.clip_to(body);
        if tiny && kind != Kind::Term {
            if body.h >= 30.0 && !key_num.is_empty() {
                p.text_mid(body.cx(), body.cy() - 4.0, &key_num, &M20, FG(), Align::Center);
            }
        } else {
            let (prev, t0) = {
                let pn = self.sh.pane(id);
                (pn.class_prev, pn.class_t)
            };
            let k = (((now - t0) as f32) / dur::FAST).clamp(0.0, 1.0);
            if k < 1.0 && prev != cls {
                let h0 = self.hits.len();
                let mr = self.sh.menu_req;
                p.save();
                p.opacity *= 1.0 - k;
                self.draw_body(p, id, kind, machine, body, prev);
                p.restore();
                self.hits.truncate(h0);
                self.sh.menu_req = mr;
                p.save();
                p.opacity *= k;
                self.draw_body(p, id, kind, machine, body, cls);
                p.restore();
            } else {
                self.draw_body(p, id, kind, machine, body, cls);
            }
        }
        p.restore();
        p.restore();
        if !live {
            self.hits.truncate(hits0);
        }
    }

    /// The one number a tiny pane shows (PANES.md §1.4).
    fn key_number(&self, id: Pid, kind: Kind, mi: usize) -> String {
        match kind {
            Kind::Health | Kind::Btop => self.world.machs[mi].mval(),
            Kind::Runs => {
                let n = self.world.runs(mi).len();
                if n == 0 { "no runs".into() } else { format!("{} runs", n) }
            }
            Kind::Term => String::new(),
            _ => match self.run_src(id) {
                RunSrc::Run { arm, .. } => f3(self.world.stats(arm).m),
                _ => "—".into(),
            },
        }
    }

    fn draw_body(&mut self, p: &mut Painter, id: Pid, kind: Kind, mi: usize, body: Rect, cls: u8) {
        let mut arm = self.world.arm;
        if kind.is_run() {
            match self.run_src(id) {
                RunSrc::Run { arm: a, .. } => arm = a,
                other => {
                    self.draw_run_empty(p, id, mi, body, other);
                    return;
                }
            }
        }
        match kind {
            Kind::Health => self.draw_health(p, mi, body, cls),
            Kind::Runs => self.draw_runs(p, id, mi, body, cls),
            Kind::Chart => self.draw_chart(p, id, body, cls, arm),
            Kind::Btop => btop::draw(p, &self.world.machs[mi], &self.world.net[mi], body, cls),
            Kind::Term => self.draw_term(p, id, body),
            Kind::State => self.draw_state(p, id, body, cls),
            Kind::Batch => self.draw_batch(p, id, body, cls),
        }
    }

    // ---------------- empty states (PAN-21) ----------------

    /// Centred, mute, 16 px padding, with at most one action button below the text.
    pub fn empty_state(&mut self, p: &mut Painter, body: Rect, text: &str, action: Option<(&str, Hit)>) -> Option<Rect> {
        let c = body.inset(16.0);
        if c.w < 20.0 || c.h < 10.0 {
            return None;
        }
        let tw = p.measure(text, &T13)[0];
        let one = tw <= c.w;
        let th = if one { 18.0 } else { p.measure_box(c.w, 3, text, &T13)[1] };
        let ah = if action.is_some() { 10.0 + 26.0 } else { 0.0 };
        let y = c.cy() - (th + ah) * 0.5;
        if one {
            p.text(c.cx(), y, text, &T13, MUTE(), Align::Center);
        } else {
            p.text_box(c.x, y, c.w, 3, text, &T13, MUTE());
        }
        let (label, h) = action?;
        let bw = p.measure(label, &T12M)[0] + 22.0;
        let b = Rect::new(c.cx() - bw * 0.5, y + th + 10.0, bw, 26.0);
        let hov = self.hover == Some(h);
        p.rect(b, 7.0, if hov { H11() } else { H8() });
        p.text_mid(b.cx(), b.cy(), label, &T12M, FG(), Align::Center);
        self.hits.push((b, h));
        Some(b)
    }

    fn draw_run_empty(&mut self, p: &mut Painter, id: Pid, mi: usize, body: Rect, src: RunSrc) {
        match src {
            RunSrc::Pick => {
                let b = self.empty_state(p, body, "No Runs pane in this section", Some(("Pick a run ▾", Hit::Ui(UI, A_PICK, id as u16))));
                if let Some(b) = b {
                    if self.sh.pane(id).menu {
                        let o = p.origin;
                        self.sh.menu_req = Some((id, b.translate(o[0], o[1])));
                    }
                }
            }
            RunSrc::NoRuns(m) => {
                self.empty_state(p, body, &format!("No runs on {}", m), None);
            }
            RunSrc::NoData(m) => {
                let _ = mi;
                self.empty_state(p, body, &format!("No curves for {} runs in this mockup", m), None);
            }
            RunSrc::Run { .. } => {}
        }
    }

    /// The "Pick a run ▾" menu: that machine's runs; picking pins the pane to it.
    fn draw_run_menu(&mut self, p: &mut Painter) {
        let Some((id, anchor)) = self.sh.menu_req else { return };
        let Some(pn) = self.sh.try_pane(id) else { return };
        let mi = self.sh.sections[pn.sec].machine;
        let rows = self.world.runs(mi);
        if rows.is_empty() {
            return;
        }
        let rh = 26.0;
        let w = 210.0;
        let va = self.view_area;
        let h = (rows.len() as f32 * rh + 8.0).min(va.h - 20.0);
        let mut x = anchor.cx() - w * 0.5;
        x = x.clamp(va.x + 4.0, va.r() - w - 4.0);
        let mut y = anchor.b() + 6.0;
        if y + h > va.b() - 4.0 {
            y = (anchor.y - 6.0 - h).max(va.y + 4.0);
        }
        let r = Rect::new(x, y, w, h);
        p.save();
        p.layer(2);
        p.origin = [0.0, 0.0];
        p.clip = None;
        p.shadow(r, 10.0, 8.0, 24.0, [0.0, 0.0, 0.0, 0.25]);
        p.rect_border(r, 10.0, PANE(), 1.0, LINE());
        self.hits.push((r, Hit::Ui(UI, A_PICK, id as u16)));
        p.clip_to(r);
        for (i, row) in rows.iter().enumerate() {
            let rr = Rect::new(r.x + 4.0, r.y + 4.0 + i as f32 * rh, w - 8.0, rh);
            if rr.b() > r.b() {
                break;
            }
            let h = Hit::Ui(UI, A_PICK_ROW + i as u16, id as u16);
            if self.hover == Some(h) {
                p.rect(rr, 6.0, H8());
            }
            p.circle(rr.x + 10.0, rr.cy(), 3.0, if row.running { RUN() } else { OK() });
            p.text_mid(rr.x + 22.0, rr.cy(), &row.name, &T13, FG(), Align::Left);
            p.text_mid(rr.r() - 8.0, rr.cy(), &format!("{:.3}", row.val), &M11, MUTE(), Align::Right);
            self.hits.push((rr, h));
        }
        p.restore();
    }

    // ---------------- focus ring overlay (PAN-07..09) ----------------

    pub fn draw_ring(&mut self, p: &mut Painter) {
        let now = self.now;
        let f = self.sh.focus;
        let vis = self
            .sh
            .try_pane(f)
            .filter(|q| q.vis_frame == self.frames && q.closing.is_none() && self.sh.section_visible(q.sec) && self.sh.sections[q.sec].ws != WS_QL)
            .map(|q| q.vis);
        let ok = vis.is_some() && self.exp.is_none() && self.app_hidden() <= 0.0;
        self.sh.ring_op.set(if ok { 1.0 } else { 0.0 }, now, dur::FAST);
        if let Some(tg) = vis.filter(|_| ok) {
            let m = self.prefs.mult();
            let k = if self.sh.focus_mode != 0 || m <= 0.0 || self.sh.ring_jump { 1.0 } else { 1.0 - (-self.sh.frame_dt / (dur::FOCUS / 2.4)).exp() };
            self.sh.ring_jump = false;
            let t = [tg.x, tg.y, tg.w, tg.h];
            for i in 0..4 {
                self.sh.ring[i] += (t[i] - self.sh.ring[i]) * k;
                if (t[i] - self.sh.ring[i]).abs() < 0.05 {
                    self.sh.ring[i] = t[i];
                } else {
                    self.sh.following = true;
                }
            }
        } else {
            self.sh.ring_jump = true;
        }
        let mut op = self.sh.ring_op.get(now);
        if op <= 0.001 {
            return;
        }
        let rr = self.sh.ring;
        let r = Rect::new(rr[0], rr[1], rr[2].max(0.0), rr[3].max(0.0));
        let mut frac = 1.0;
        match self.sh.ring_anim {
            Some((1, t0)) => frac = ease((((now - t0) as f32) / dur::DRAW).clamp(0.0, 1.0)),
            Some((2, t0)) => op *= (((now - t0) as f32) / dur::FOCUS).clamp(0.0, 1.0),
            _ => {}
        }
        p.save();
        p.layer(1);
        p.origin = [0.0, 0.0];
        p.clip = None;
        p.opacity = op;
        if frac >= 0.999 {
            p.rect_border(r, 12.0, [0.0; 4], 1.5, FOCUS());
        } else if frac > 0.0 {
            let pts = perimeter(r.inset(0.75), 11.25);
            p.polyline(&partial(&pts, frac), 1.5, FOCUS());
        }
        p.restore();
    }

    // ---------------- terminal with the cursor overlay (CUR-01..06) ----------------

    fn draw_term(&mut self, p: &mut Painter, id: Pid, body: Rect) {
        let now = self.now;
        let focused = self.sh.focus == id || self.sh.sections[self.sh.pane(id).sec].ws == WS_QL;
        let mode = self.prefs.get("tcursor").to_string();
        if mode == "off" {
            let t = &self.sh.pane(id).term;
            term::draw(p, t, body, focused, Cur::Inline);
            return;
        }
        let trail = mode == "trail";
        let m = self.prefs.mult();
        let target = term::cursor_target(&self.sh.pane(id).term, body);
        let pn = self.sh.pane_mut(id);
        let tg = [target.x, target.y];
        let mut moving = false;
        if pn.cur_jump || m <= 0.0 || pn.cur_t < 0.0 {
            pn.cur_lead = tg;
            pn.cur_tail = tg;
            pn.cur_jump = false;
        } else if now > pn.cur_t {
            let dt = ((now - pn.cur_t) as f32).min(0.064);
            let fast = 1.0 - (-dt / 0.026).exp();
            let slow = 1.0 - (-dt / if trail { 0.095 } else { 0.026 }).exp();
            for i in 0..2 {
                pn.cur_lead[i] += (tg[i] - pn.cur_lead[i]) * fast;
                pn.cur_tail[i] += (tg[i] - pn.cur_tail[i]) * slow;
                if (tg[i] - pn.cur_tail[i]).abs() > 0.3 {
                    moving = true;
                } else {
                    pn.cur_tail[i] = tg[i];
                }
                if (tg[i] - pn.cur_lead[i]).abs() <= 0.3 {
                    pn.cur_lead[i] = tg[i];
                }
            }
        } else {
            moving = (0..2).any(|i| (tg[i] - pn.cur_tail[i]).abs() > 0.3);
        }
        pn.cur_t = now;
        let (l, t) = (pn.cur_lead, pn.cur_tail);
        let x0 = l[0].min(t[0]);
        let y0 = l[1].min(t[1]);
        let x1 = l[0].max(t[0]) + target.w;
        let y1 = l[1].max(t[1]) + target.h;
        let op = if trail && moving { 0.75 } else { 0.92 };
        if moving {
            self.sh.following = true;
        }
        let t = &self.sh.pane(id).term;
        term::draw(p, t, body, focused, Cur::Overlay(Rect::new(x0, y0, x1 - x0, y1 - y0), op));
    }

    // ---------------- Health (HLT, PANES.md §4) ----------------

    fn draw_health(&mut self, p: &mut Painter, mi: usize, body: Rect, cls: u8) {
        match cls {
            CLS_S => self.draw_health_s(p, mi, body),
            CLS_L => self.draw_health_l(p, mi, body),
            _ => self.draw_health_m(p, mi, body),
        }
    }

    fn hero_ring(p: &mut Painter, m: &Mach, cx: f32, cy: f32, d: f32, num: &TStyle, unit: &TStyle, label: Option<&TStyle>) {
        let h0 = &m.m[0];
        let hf = (h0.val / h0.max).min(1.0);
        // r 49 / stroke 7 in a 112 box drawn at 104 px
        let k = d / 112.0;
        let (rad, th) = (49.0 * k, 7.0 * k);
        p.arc(cx, cy, rad, th, 0.0, PI * 2.0, LINE());
        if hf > 0.0 {
            p.arc(cx, cy, rad, th, 0.0, PI * 2.0 * hf, lvl(hf, h0.name));
            // round caps
            p.circle(cx, cy - rad, th * 0.5, lvl(hf, h0.name));
            let a = PI * 2.0 * hf - PI * 0.5;
            p.circle(cx + rad * a.cos(), cy + rad * a.sin(), th * 0.5, lvl(hf, h0.name));
        }
        let s = format!("{:.0}", h0.val);
        let nw = p.measure(&s, num)[0];
        let uw = p.measure(h0.unit, unit)[0];
        let tx = cx - (nw + uw + 1.0) * 0.5;
        let lh = label.map(|l| l.line_h + 4.0).unwrap_or(0.0);
        let ty = cy - (num.line_h + lh) * 0.5;
        p.text(tx, ty, &s, num, FG(), Align::Left);
        p.text(tx + nw + 1.0, ty + num.line_h - unit.line_h - 1.0, h0.unit, unit, MUTE(), Align::Left);
        if let Some(l) = label {
            p.text(cx, ty + num.line_h + 4.0, h0.name, l, MUTE(), Align::Center);
        }
    }

    /// S: the ring plus one line per other metric (name and value). No sparklines or jobs.
    fn draw_health_s(&mut self, p: &mut Painter, mi: usize, body: Rect) {
        let m: &Mach = &self.world.machs[mi];
        let c = body.pad(12.0, 6.0, 12.0, 10.0);
        let d = c.h.min(c.w * 0.4).min(104.0);
        let ring = d >= 56.0;
        let rows: Vec<usize> = if ring { vec![1, 2, 3] } else { vec![0, 1, 2, 3] };
        if ring {
            let (num, lab) = if d >= 90.0 { (&M26, Some(&T115)) } else { (&M15, None) };
            Self::hero_ring(p, m, c.x + d * 0.5, c.cy(), d, num, &T11, lab);
        }
        let rx = if ring { c.x + d + 14.0 } else { c.x };
        let rw = c.r() - rx;
        let lh = 24.0f32.min(c.h / rows.len() as f32);
        let mut y = c.cy() - lh * rows.len() as f32 * 0.5;
        for &i in &rows {
            let mt = &m.m[i];
            let cy = y + lh * 0.5;
            let uw = p.measure(mt.unit, &T11)[0];
            let v = format!("{:.0}", mt.val);
            let vw = p.measure(&v, &M13)[0];
            p.text_box(rx, cy - 8.0, (rw - vw - uw - 10.0).max(8.0), 1, mt.name, &T125M, FG());
            p.text_mid(c.r(), cy + 1.0, mt.unit, &T11, MUTE(), Align::Right);
            p.text_mid(c.r() - uw - 2.0, cy, &v, &M13, FG(), Align::Right);
            let frac = (mt.val / mt.max).min(1.0);
            p.rect(Rect::new(c.r() - uw - 2.0 - vw - 10.0 - 3.0, cy - 2.5, 5.0, 5.0), 2.5, lvl(frac, mt.name));
            y += lh;
        }
    }

    /// M: the mockup (HLT-01..07), with HLT-06's compact layout at ≤ 330 px.
    fn draw_health_m(&mut self, p: &mut Painter, mi: usize, body: Rect) {
        let m: &Mach = &self.world.machs[mi];
        let content = body.pad(14.0, 6.0, 14.0, 28.0 + 4.0);
        let compact = body.w - 28.0 <= 330.0;
        let rows: Vec<usize> = if compact { vec![0, 1, 2, 3] } else { vec![1, 2, 3] };
        let row_h = 38.0;
        let rows_h = rows.len() as f32 * row_h + (rows.len() as f32 - 1.0) * 10.0;
        let hx_h = if compact { rows_h } else { rows_h.max(104.0) };
        let hnow_h = 19.0 + m.procs.len() as f32 * 24.0;
        let total = hx_h + 14.0 + hnow_h;
        let top = content.y + ((content.h - total) * 0.5).max(0.0);
        let h0 = &m.m[0];
        if !compact {
            Self::hero_ring(p, m, content.x + 52.0, top + hx_h * 0.5, 104.0, &M26, &T12, Some(&T115));
        }
        let rx = if compact { content.x } else { content.x + 104.0 + 20.0 };
        let rw = content.r() - rx;
        let spark_w = (rw - 70.0 - 24.0 - 64.0).clamp(40.0, 96.0);
        let k_w = (rw - 70.0 - 24.0 - spark_w).max(0.0);
        let mut y = top + (hx_h - rows_h) * 0.5;
        for &i in &rows {
            let mt = &m.m[i];
            let frac = (mt.val / mt.max).min(1.0);
            p.text_box(rx, y, k_w.max(8.0), 1, mt.name, &T125M, FG());
            p.text_box(rx, y + 16.0, k_w.max(8.0), 1, &m.detail(i), &T115, MUTE());
            sparkline(p, Rect::new(rx + k_w + 12.0, y + 4.0, spark_w, 24.0), &m.hist[i]);
            let vr = rx + rw;
            let uw = p.text(vr, y + 11.0, mt.unit, &T11, MUTE(), Align::Right)[0];
            p.text(vr - uw - 2.0, y + 7.0, &format!("{:.0}", mt.val), &M15, FG(), Align::Right);
            let my = y + 35.0;
            p.rect(Rect::new(rx, my, rw, 3.0), 1.5, H6());
            p.rect(Rect::new(rx, my, rw * frac, 3.0), 1.5, lvl(frac, mt.name));
            y += row_h + 10.0;
        }
        // top jobs
        let hy = top + hx_h + 14.0;
        let lab = if h0.name.contains("CPU") { "TOP JOBS · SHARE OF CPU" } else { "TOP JOBS · SHARE OF GPU" };
        let lw = p.text(content.x, hy, lab, &T11M, MUTE(), Align::Left)[0];
        p.hline(content.x + lw + 10.0, content.r(), hy + 7.0, LINE());
        let mut y = hy + 19.0;
        for q in &m.procs {
            let cy = y + 12.0;
            p.circle(content.x + 4.0, cy, 3.0, if q.share > 5.0 { RUN() } else { OK() });
            let cols_w = content.w - 8.0 - 40.0 - if compact { 20.0 } else { 56.0 + 40.0 };
            let col = if compact { cols_w } else { cols_w * 0.5 };
            p.text_box(content.x + 18.0, cy - 8.0, col.max(8.0), 1, q.name, &M12, FG());
            if !compact {
                p.text_box(content.x + 18.0 + col + 10.0, cy - 8.0, col.max(8.0), 1, q.what, &T12, MUTE());
                let gx = content.r() - 40.0 - 10.0 - 56.0;
                p.rect(Rect::new(gx, cy - 2.0, 56.0, 4.0), 2.0, H6());
                p.rect(Rect::new(gx, cy - 2.0, 56.0 * q.share / 100.0, 4.0), 2.0, C3());
            }
            p.text_mid(content.r(), cy, &format!("{:.0}%", q.share), &M12, MUTE(), Align::Right);
            y += 24.0;
        }
        self.health_footer(p, m, body, false);
    }

    fn health_footer(&self, p: &mut Painter, m: &Mach, body: Rect, more: bool) {
        let h0 = &m.m[0];
        let fy = body.b() - 16.0;
        p.circle(body.x + 17.0, fy, 3.0, OK());
        let ft = if more { format!("Healthy · {} · up {} · disk {:.0}%", m.jobs, m.up, m.disk) } else { format!("Healthy · {} · up {}", m.jobs, m.up) };
        let fw = p.text_mid(body.x + 28.0, fy, &ft, &T12, MUTE(), Align::Left)[0];
        let right = format!("{} · {}", h0.name, m.detail(0));
        let room = body.r() - 10.0 - (body.x + 28.0 + fw + 12.0);
        if room > 40.0 {
            let rw = p.measure(&right, &M11)[0].min(room);
            p.text_box(body.r() - 10.0 - rw, fy - 7.0, rw + 1.0, 1, &right, &M11, MUTE());
        }
    }

    /// L: a bigger ring, wide sparklines with their min/max, up to 8 jobs with a memory
    /// column, and disk and uptime in the footer. Everything scales with the body.
    fn draw_health_l(&mut self, p: &mut Painter, mi: usize, body: Rect) {
        let m: &Mach = &self.world.machs[mi];
        let c = body.pad(24.0, 14.0, 24.0, 40.0);
        let jobs = m.procs.len().min(8);
        let jobs_h = 26.0 + jobs as f32 * 30.0;
        let top_h = (c.h - jobs_h - 28.0).clamp(170.0, 560.0);
        let d = (top_h * 0.8).clamp(150.0, 240.0);
        let y0 = c.y + ((c.h - top_h - 28.0 - jobs_h) * 0.5).max(0.0);
        Self::hero_ring(p, m, c.x + d * 0.5, y0 + top_h * 0.5, d, &M38, &T15M, Some(&T14));
        let rx = c.x + d + 40.0;
        let rw = c.r() - rx;
        let gap = 16.0;
        let row_h = (top_h - 2.0 * gap) / 3.0;
        let mut y = y0;
        for i in 1..4 {
            let mt = &m.m[i];
            let frac = (mt.val / mt.max).min(1.0);
            let h = &m.hist[i];
            p.text(rx, y, mt.name, &T13M, FG(), Align::Left);
            p.text_box(rx, y + 18.0, (rw * 0.6).max(8.0), 1, &m.detail(i), &T12, MUTE());
            let uw = p.text(rx + rw, y + 6.0, mt.unit, &T12, MUTE(), Align::Right)[0];
            p.text(rx + rw - uw - 3.0, y, &format!("{:.0}", mt.val), &M20, FG(), Align::Right);
            let sy = y + 40.0;
            let sh = (row_h - 40.0 - 12.0).max(16.0);
            let mn = h.iter().cloned().fold(f32::MAX, f32::min);
            let mx = h.iter().cloned().fold(f32::MIN, f32::max);
            let lw = p.measure("last 30", &M11)[0].max(p.measure(&format!("max {:.0}", mx), &M11)[0]);
            sparkline(p, Rect::new(rx, sy, rw - lw - 16.0, sh), h);
            p.text(rx + rw, sy, &format!("max {:.0}", mx), &M11, MUTE(), Align::Right);
            p.text(rx + rw, sy + sh - 14.0, &format!("min {:.0}", mn), &M11, MUTE(), Align::Right);
            p.text(rx + rw, sy + sh * 0.5 - 7.0, "last 30", &M11, alpha(MUTE(), 0.7), Align::Right);
            let my = y + row_h - 4.0;
            p.rect(Rect::new(rx, my, rw, 3.0), 1.5, H6());
            p.rect(Rect::new(rx, my, rw * frac, 3.0), 1.5, lvl(frac, mt.name));
            y += row_h + gap;
        }
        // top jobs, with a memory column
        let hy = y0 + top_h + 28.0;
        let lab = if m.m[0].name.contains("CPU") { "TOP JOBS · SHARE OF CPU" } else { "TOP JOBS · SHARE OF GPU" };
        let lw = p.text(c.x, hy, lab, &T11M, MUTE(), Align::Left)[0];
        p.hline(c.x + lw + 10.0, c.r(), hy + 7.0, LINE());
        let mut y = hy + 22.0;
        let (pct_w, bar_w, mem_w) = (48.0, (c.w * 0.18).clamp(80.0, 220.0), 80.0);
        let col = (c.w - 18.0 - pct_w - bar_w - mem_w - 40.0) * 0.5;
        for q in m.procs.iter().take(8) {
            let cy = y + 14.0;
            p.circle(c.x + 4.0, cy, 3.5, if q.share > 5.0 { RUN() } else { OK() });
            p.text_box(c.x + 18.0, cy - 8.0, col.max(8.0), 1, q.name, &M12, FG());
            p.text_box(c.x + 18.0 + col + 10.0, cy - 8.0, col.max(8.0), 1, q.what, &T12, MUTE());
            let mx = c.x + 18.0 + 2.0 * col + 20.0;
            p.text_mid(mx + mem_w, cy, proc_mem(q.name), &M12, MUTE(), Align::Right);
            let gx = mx + mem_w + 10.0;
            p.rect(Rect::new(gx, cy - 2.0, bar_w, 4.0), 2.0, H6());
            p.rect(Rect::new(gx, cy - 2.0, bar_w * q.share / 100.0, 4.0), 2.0, C3());
            p.text_mid(c.r(), cy, &format!("{:.0}%", q.share), &M12, MUTE(), Align::Right);
            y += 30.0;
        }
        self.health_footer(p, m, body, true);
    }

    // ---------------- Runs (RUN, PANES.md §4) ----------------

    fn draw_runs(&mut self, p: &mut Painter, id: Pid, mi: usize, body: Rect, cls: u8) {
        let rows = self.world.runs(mi);
        if rows.is_empty() {
            let name = self.world.machs[mi].name;
            self.empty_state(p, body, &format!("No runs on {}", name), None);
            return;
        }
        if cls == CLS_L {
            self.draw_runs_l(p, id, body, rows);
            return;
        }
        let small = cls == CLS_S;
        let content_h = 2.0 + rows.len() as f32 * 30.0 + 8.0;
        let max_scroll = (content_h - body.h).max(0.0);
        let sel_i = rows.iter().position(|r| r.arm.is_some() && r.arm == Some(self.world.arm) && r.seed == self.world.seed);
        let pane = self.sh.pane_mut(id);
        let sel = sel_i.map(|i| (i, 0));
        if sel != pane.last_sel {
            // the selected row stays in view
            if let Some(i) = sel_i {
                let y = 2.0 + i as f32 * 30.0;
                if y < pane.scroll {
                    pane.scroll = y;
                } else if y + 30.0 > pane.scroll + body.h {
                    pane.scroll = y + 30.0 - body.h;
                }
            }
            pane.last_sel = sel;
        }
        pane.scroll = pane.scroll.clamp(0.0, max_scroll);
        let scroll = pane.scroll;
        for (i, r) in rows.iter().enumerate() {
            let y = body.y + 2.0 + i as f32 * 30.0 - scroll;
            if y + 30.0 < body.y || y > body.b() {
                continue;
            }
            let row = Rect::new(body.x + 6.0, y, body.w - 12.0, 30.0);
            let sel = Some(i) == sel_i;
            if sel {
                p.rect(row, 7.0, H11());
            } else if self.hover == Some(Hit::RunRow(id, i)) {
                p.rect(row, 7.0, H6());
            }
            self.hits.push((row.intersect(&body), Hit::RunRow(id, i)));
            let cy = row.cy();
            p.circle(row.x + 8.0 + 7.0, cy, 3.0, if r.running { RUN() } else { OK() });
            let vx = row.r() - 8.0;
            let pgx = if small { vx - 46.0 } else { vx - 46.0 - 10.0 - 64.0 };
            let nx = row.x + 8.0 + 14.0 + 10.0;
            p.text_box(nx, cy - 9.0, (pgx - 10.0 - nx).max(8.0), 1, &r.name, &T13, FG());
            if !small {
                p.rect(Rect::new(pgx, cy - 1.5, 64.0, 3.0), 1.5, H8());
                p.rect(Rect::new(pgx, cy - 1.5, 64.0 * r.progress, 3.0), 1.5, alpha(FG(), 0.55));
            }
            p.text_mid(vx, cy, &format!("{:.3}", r.val), &M12, MUTE(), Align::Right);
        }
    }

    /// L: a table grouped by arm (header row with the arm's mean), sortable columns.
    fn draw_runs_l(&mut self, p: &mut Painter, id: Pid, body: Rect, rows: Vec<super::model::RunRow>) {
        let c = body.pad(10.0, 2.0, 10.0, 6.0);
        let sort = self.sh.pane(id).sort;
        // groups by arm, in order of appearance
        let arm_of = |n: &str| n.rsplit_once("-s").map(|x| x.0.to_string()).unwrap_or_else(|| n.to_string());
        let seed_of = |n: &str| n.rsplit_once("-s").map(|x| x.1.to_string()).unwrap_or_default();
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            let a = arm_of(&r.name);
            match groups.iter_mut().find(|g| g.0 == a) {
                Some(g) => g.1.push(i),
                None => groups.push((a, vec![i])),
            }
        }
        let control: Vec<f32> = groups.iter().find(|g| g.0 == "control").map(|g| g.1.iter().map(|&i| rows[i].val).collect()).unwrap_or_default();
        let delta = |i: usize| -> Option<f32> {
            let r = &rows[i];
            if control.is_empty() || arm_of(&r.name) == "control" {
                return None;
            }
            control.get(r.seed).map(|c| r.val - c)
        };
        let eta = |i: usize| -> Option<f32> {
            let r = &rows[i];
            if r.running { Some(((1.0 - r.progress) * 200.0 * 0.7).round()) } else { None }
        };
        for g in groups.iter_mut() {
            match sort.0 {
                1 => g.1.sort_by(|a, b| rows[*a].name.cmp(&rows[*b].name)),
                2 => g.1.sort_by(|a, b| rows[*a].val.partial_cmp(&rows[*b].val).unwrap()),
                3 => g.1.sort_by(|a, b| delta(*a).unwrap_or(0.0).partial_cmp(&delta(*b).unwrap_or(0.0)).unwrap()),
                4 => g.1.sort_by(|a, b| eta(*a).unwrap_or(-1.0).partial_cmp(&eta(*b).unwrap_or(-1.0)).unwrap()),
                _ => {}
            }
            if sort.1 {
                g.1.reverse();
            }
        }
        // columns: status, name, arm, seed, step / total, progress, value, Δ, ETA
        let widths = [14.0, 0.0, 84.0, 44.0, 110.0, 0.0, 64.0, 76.0, 64.0];
        let fixed: f32 = widths.iter().sum::<f32>() + 9.0 * 12.0;
        let flex = (c.w - 16.0 - fixed).max(60.0);
        let mut w = widths;
        w[1] = flex * 0.55;
        w[5] = flex * 0.45;
        let mut xs = [0.0f32; 9];
        let mut x = c.x + 8.0;
        for i in 0..9 {
            xs[i] = x;
            x += w[i] + 12.0;
        }
        // header
        let hy = c.y + 14.0;
        let heads = ["", "Run", "Arm", "Seed", "Step", "Progress", "Value", "Δ control", "ETA"];
        let sortable = [0u8, 1, 0, 0, 0, 0, 2, 3, 4];
        for i in 1..9 {
            let right = i >= 6;
            let tx = if right { xs[i] + w[i] } else { xs[i] };
            let s = sortable[i];
            let mut label = heads[i].to_string();
            if s != 0 && sort.0 == s {
                label.push_str(if sort.1 { " ▼" } else { " ▲" });
            }
            let h = Hit::Ui(UI, A_SORT + s as u16, id as u16);
            let hov = s != 0 && self.hover == Some(h);
            p.text_mid(tx, hy, &label, &T11M, if hov || sort.0 == s && s != 0 { FG() } else { MUTE() }, if right { Align::Right } else { Align::Left });
            if s != 0 {
                self.hits.push((Rect::new(xs[i] - 4.0, hy - 11.0, w[i] + 8.0, 22.0), h));
            }
        }
        p.hline(c.x, c.r(), c.y + 27.0, LINE());
        // rows
        let list = Rect::new(c.x, c.y + 29.0, c.w, c.h - 29.0);
        let mut items: Vec<(bool, usize)> = Vec::new();
        for (gi, g) in groups.iter().enumerate() {
            items.push((true, gi));
            for &i in &g.1 {
                items.push((false, i));
            }
        }
        let item_h = |hdr: bool| if hdr { 28.0 } else { 30.0 };
        let total: f32 = items.iter().map(|x| item_h(x.0)).sum::<f32>() + 6.0;
        let sel_i = rows.iter().position(|r| r.arm.is_some() && r.arm == Some(self.world.arm) && r.seed == self.world.seed);
        let mut sel_y = None;
        let mut yy = 0.0;
        for it in &items {
            if !it.0 && Some(it.1) == sel_i {
                sel_y = Some(yy);
            }
            yy += item_h(it.0);
        }
        {
            let pane = self.sh.pane_mut(id);
            let sel = sel_i.map(|i| (i, 1));
            if sel != pane.last_sel {
                if let Some(y) = sel_y {
                    if y < pane.scroll {
                        pane.scroll = y;
                    } else if y + 30.0 > pane.scroll + list.h {
                        pane.scroll = y + 30.0 - list.h;
                    }
                }
                pane.last_sel = sel;
            }
            pane.scroll = pane.scroll.clamp(0.0, (total - list.h).max(0.0));
        }
        let scroll = self.sh.pane(id).scroll;
        p.save();
        p.clip_to(list);
        let mut y = list.y - scroll;
        for (hdr, i) in items {
            let h = item_h(hdr);
            if y + h < list.y || y > list.b() {
                y += h;
                continue;
            }
            let cy = y + h * 0.5;
            if hdr {
                let g = &groups[i];
                let mean = g.1.iter().map(|&k| rows[k].val).sum::<f32>() / g.1.len().max(1) as f32;
                let gw = p.text_mid(c.x + 8.0, cy + 2.0, &g.0, &T12M, FG(), Align::Left)[0];
                p.text_mid(c.x + 8.0 + gw + 10.0, cy + 2.0, &format!("mean {:.3} · {} seeds", mean, g.1.len()), &M11, MUTE(), Align::Left);
                p.hline(c.x + 8.0 + gw + 10.0 + 170.0, c.r() - 8.0, cy + 2.0, alpha(LINE(), 0.6));
            } else {
                let r = &rows[i];
                let row = Rect::new(c.x, y, c.w, h);
                if Some(i) == sel_i {
                    p.rect(row, 7.0, H11());
                } else if self.hover == Some(Hit::RunRow(id, i)) {
                    p.rect(row, 7.0, H6());
                }
                self.hits.push((row.intersect(&list), Hit::RunRow(id, i)));
                p.circle(xs[0] + 7.0, cy, 3.0, if r.running { RUN() } else { OK() });
                p.text_box(xs[1], cy - 9.0, w[1], 1, &r.name, &T13, FG());
                p.text_box(xs[2], cy - 8.0, w[2], 1, &arm_of(&r.name), &T12, MUTE());
                p.text_mid(xs[3], cy, &seed_of(&r.name), &M12, MUTE(), Align::Left);
                let steps = (r.progress * N as f32) as f64;
                p.text_mid(xs[4], cy, &format!("{} / {}", fmt_count(steps.round()), fmt_count(N as f64)), &M12, MUTE(), Align::Left);
                p.rect(Rect::new(xs[5], cy - 1.5, w[5], 3.0), 1.5, H8());
                p.rect(Rect::new(xs[5], cy - 1.5, w[5] * r.progress, 3.0), 1.5, alpha(FG(), 0.55));
                p.text_mid(xs[6] + w[6], cy, &format!("{:.3}", r.val), &M12, FG(), Align::Right);
                match delta(i) {
                    Some(d) => p.text_mid(xs[7] + w[7], cy, &f3(d), &M12, if d > 0.0 { OK() } else { MUTE() }, Align::Right),
                    None => p.text_mid(xs[7] + w[7], cy, "—", &M12, MUTE(), Align::Right),
                };
                let e = eta(i).map(|m| format!("{:.0} min", m)).unwrap_or_else(|| "done".into());
                p.text_mid(xs[8] + w[8], cy, &e, &M12, MUTE(), Align::Right);
            }
            y += h;
        }
        p.restore();
    }

    // ---------------- Chart (CHT, PANES.md §4) ----------------

    fn draw_chart(&mut self, p: &mut Painter, id: Pid, body: Rect, cls: u8, arm: usize) {
        if body.w < 60.0 || body.h < 60.0 {
            return;
        }
        let now = self.now;
        let lens = [self.world.len[0], self.world.len[arm]];
        let seeds_on = self.sh.pane(id).chart.seeds;
        // margins: the mockup's 44 / 14 / 28 / 22; S has no axes; L adds the readout table
        let table_h = 3.0 * 20.0 + 12.0;
        let plot = match cls {
            CLS_S => body.pad(10.0, 10.0, 52.0, 10.0),
            CLS_L => body.pad(52.0, 34.0, 18.0, 26.0 + table_h),
            _ => body.pad(44.0, 28.0, 14.0, 22.0),
        };
        let cols_n = plot.w.max(1.0) as usize;
        let (v, hover_x) = {
            let c = &mut self.sh.pane_mut(id).chart;
            c.plot = plot;
            (c.view, c.hover_x)
        };
        self.hits.push((Rect::new(plot.x, plot.y - 20.0, plot.w, plot.h + 30.0).intersect(&body), Hit::ChartPlot(id)));
        if plot.w < 10.0 || plot.h < 10.0 {
            return;
        }
        // hover sets the shared step; every chart's cursor eases toward it (CHT-08)
        if let Some(hx) = hover_x {
            self.sh.step_t = (v.x0 + (hx / plot.w).clamp(0.0, 1.0) as f64 * v.span()).clamp(0.0, N as f64);
        }
        let target = self.sh.step_t;
        let m = self.prefs.mult();
        let cur = {
            let c = &mut self.sh.pane_mut(id).chart;
            if c.cur_t <= 0.0 || m <= 0.0 {
                c.cur = target;
            } else if now > c.cur_t {
                let dt = ((now - c.cur_t) as f32).min(0.064);
                let k = 1.0 - (-dt / (dur::FOCUS * 0.9)).exp();
                c.cur += (target - c.cur) * k as f64;
                if (target - c.cur).abs() < 50.0 {
                    c.cur = target;
                }
            }
            c.cur_t = now.max(1e-6);
            c.cur
        };
        if (target - cur).abs() > 0.0 {
            self.sh.following = true;
        }
        let mut cols: Vec<[ColVal; 2]> = std::mem::take(&mut self.col_buf);
        let (lo, hi) = chart::decimate(&self.world.series, v, cols_n, [0, arm], lens, &mut cols);
        let pad = (hi - lo).max(1e-3) * 0.04;
        let (tlo, thi) = (lo - pad, hi + pad);
        let (lo, hi) = {
            // y range follows the data, smoothed like the mockup (25 % per frame)
            let c = &mut self.sh.pane_mut(id).chart;
            if !c.yinit {
                c.ylo = tlo;
                c.yhi = thi;
                c.yinit = true;
            }
            c.ylo += (tlo - c.ylo) * 0.25;
            c.yhi += (thi - c.yhi) * 0.25;
            if (c.ylo - tlo).abs() < 1e-4 {
                c.ylo = tlo;
            }
            if (c.yhi - thi).abs() < 1e-4 {
                c.yhi = thi;
            }
            if c.ylo != tlo || c.yhi != thi {
                self.chart_settling = true;
            }
            (c.ylo, c.yhi.max(c.ylo + 1e-4))
        };
        let ymap = |y: f32| plot.y + (1.0 - (y - lo) / (hi - lo)) * plot.h;
        if cls != CLS_S {
            // grid lines + y labels (mono 11 mute, 2 decimals, at x 6); L has more ticks
            let gl = if cls == CLS_L { 6 } else { 3 };
            for i in 0..=gl {
                let py = (plot.y + plot.h * i as f32 / gl as f32).round();
                p.rect(Rect::new(plot.x, py, plot.w, 1.0), 0.0, alpha(LINE(), 0.7));
                let yv = lo + (hi - lo) * (1.0 - i as f32 / gl as f32);
                p.text_mid(body.x + 6.0, py, &format!("{:.2}", yv), &M11, MUTE(), Align::Left);
            }
            // x labels
            let per = if cls == CLS_L { 70.0 } else { 90.0 };
            let step = nice_step(v.span(), (plot.w as f64 / per).clamp(2.0, 12.0));
            let mut xv = (v.x0 / step).ceil() * step;
            let ly = plot.b() + 5.0;
            while xv <= v.x1 + 1e-6 {
                let fx = ((xv - v.x0) / v.span()) as f32 * plot.w;
                let al = if fx < 10.0 { Align::Left } else { Align::Center };
                p.text(plot.x + fx, ly, &fmt_count(xv), &M11, MUTE(), al);
                xv += step;
            }
        }
        let n = cols.len();
        let xs = |i: usize| plot.x + i as f32 + 0.5;
        p.save();
        p.clip_to(plot);
        let mut end = [None::<(usize, f32, f32)>; 2];
        if seeds_on && cls == CLS_L {
            let mut sv = Vec::new();
            for k in 0..2 {
                let a = if k == 0 { 0 } else { arm };
                chart::decimate_seeds(&self.world.series, v, cols_n, a, lens[k], &mut sv);
                for s in 0..SEEDS {
                    let line: Vec<[f32; 2]> = sv.iter().enumerate().filter_map(|(i, x)| x.map(|m| [xs(i), ymap(m[s])])).collect();
                    p.polyline(&line, 1.0, alpha(ARM_COL[k], 0.45));
                }
            }
        }
        for k in 0..2 {
            let col = ARM_COL[k];
            let band = alpha(col, 0.16);
            let mut line: Vec<[f32; 2]> = Vec::with_capacity(n);
            for i in 0..n {
                let Some((mn, mx, mean)) = cols[i][k] else { continue };
                if i + 1 < n && !(seeds_on && cls == CLS_L) {
                    if let Some((mn2, mx2, _)) = cols[i + 1][k] {
                        let (a0, b0, a1, b1) = (ymap(mx), ymap(mn), ymap(mx2), ymap(mn2));
                        p.tri([xs(i), a0], [xs(i + 1), a1], [xs(i + 1), b1], band, band, band);
                        p.tri([xs(i), a0], [xs(i + 1), b1], [xs(i), b0], band, band, band);
                    }
                }
                line.push([xs(i), ymap(mean)]);
                end[k] = Some((i, ymap(mean), mean));
            }
            glow(p, &line, 3.5, alpha(col, 0.10));
            p.polyline(&line, 2.0, col);
        }
        p.restore();
        // arm names (or S: values) at the right end of each line, nudged apart if they collide
        let names = [chart::ARMS[0], chart::ARMS[arm]];
        let mut ys = [end[0].map(|e| e.1).unwrap_or(plot.y), end[1].map(|e| e.1).unwrap_or(plot.y)];
        if (ys[0] - ys[1]).abs() < 16.0 {
            let mid = (ys[0] + ys[1]) * 0.5;
            let up = if ys[1] < ys[0] { 1 } else { 0 };
            ys[up] = mid - 9.0;
            ys[1 - up] = mid + 9.0;
        }
        for k in 0..2 {
            let Some((i, _, val)) = end[k] else { continue };
            let ex = xs(i);
            let label = if cls == CLS_S { format!("{:.3}", val) } else { names[k].to_string() };
            let st = if cls == CLS_S { &M11 } else { &T12M };
            let tw = p.measure(&label, st)[0];
            if ex + 6.0 + tw < body.r() - 4.0 {
                p.text_mid(ex + 6.0, ys[k], &label, st, ARM_COL[k], Align::Left);
            } else {
                // flip to the left and up 8 px (CHT-05)
                p.text_mid(ex - 4.0, ys[k] - 8.0, &label, st, ARM_COL[k], Align::Right);
            }
        }
        if cls == CLS_S {
            self.col_buf = cols;
            return;
        }
        // crosshair at the eased step, dots on each arm that reaches it (CHT-06)
        let mut vals = [None; 2];
        let cx = plot.x + ((cur - v.x0) / v.span()) as f32 * plot.w;
        if n > 0 && cx >= plot.x - 0.5 && cx <= plot.r() + 0.5 {
            let i = ((cx - plot.x).max(0.0) as usize).min(n - 1);
            let x = cx.round() + 0.5;
            p.rect(Rect::new(x - 0.5, plot.y, 1.0, plot.h), 0.0, alpha(FG(), 0.4));
            for k in 0..2 {
                if (cur as usize) > lens[k] {
                    continue;
                }
                if let Some((_, _, mean)) = cols[i][k] {
                    vals[k] = Some(mean);
                    let y = ymap(mean);
                    p.circle(x, y, 5.5, PANE());
                    p.circle(x, y, 3.5, ARM_COL[k]);
                }
            }
        }
        // readout: "<step>k" mute, "Δ +0.000" in fg at +48 (CHT-07)
        let ry = body.y + 16.0;
        let sw = p.text_mid(plot.x, ry, &fmt_count(cur.round()), &M12, MUTE(), Align::Left)[0];
        if let (Some(a), Some(b)) = (vals[0], vals[1]) {
            p.text_mid(plot.x + sw.max(38.0) + 10.0, ry, &format!("Δ {}", f3(b - a)), &M12, FG(), Align::Left);
        }
        if cls == CLS_L {
            self.chart_legend(p, id, body, ry, arm, seeds_on);
            self.chart_table(p, body, plot, arm, cur, lens);
        }
        self.col_buf = cols;
    }

    /// L: arms with their colours, then the "seeds" toggle (right-aligned in the top row).
    fn chart_legend(&mut self, p: &mut Painter, id: Pid, body: Rect, cy: f32, arm: usize, on: bool) {
        let label = "seeds";
        let tw = p.measure(label, &T12M)[0];
        let tb = Rect::new(body.r() - 18.0 - tw - 30.0, cy - 11.0, tw + 30.0, 22.0);
        let h = Hit::Ui(UI, A_SEEDS, id as u16);
        let hov = self.hover == Some(h);
        p.rect(tb, 11.0, if on { H11() } else if hov { H8() } else { H4() });
        p.rect_border(Rect::new(tb.x + 8.0, cy - 5.0, 10.0, 10.0), 3.0, if on { FG() } else { [0.0; 4] }, 1.0, if on { FG() } else { MUTE() });
        p.text_mid(tb.x + 22.0, cy, label, &T12M, if on || hov { FG() } else { MUTE() }, Align::Left);
        self.hits.push((tb, h));
        self.tip(tb, "Draw each seed as a thin line");
        let mut x = tb.x - 14.0;
        for k in (0..2).rev() {
            let name = chart::ARMS[if k == 0 { 0 } else { arm }];
            let w = p.measure(name, &T12M)[0];
            x -= w;
            p.text_mid(x, cy, name, &T12M, FG(), Align::Left);
            p.rect(Rect::new(x - 18.0, cy - 1.0, 12.0, 2.0), 1.0, ARM_COL[k]);
            x -= 32.0;
        }
    }

    /// L: at the cursor step, each arm's mean, min and max across seeds, and Δ.
    fn chart_table(&mut self, p: &mut Painter, body: Rect, plot: Rect, arm: usize, cur: f64, lens: [usize; 2]) {
        let y0 = plot.b() + 26.0;
        let x0 = plot.x;
        let cw = ((plot.w - 140.0) / 4.0).clamp(70.0, 140.0);
        let heads = ["mean", "min", "max", "Δ"];
        p.hline(x0, x0 + 140.0 + 4.0 * cw, y0 + 2.0, LINE());
        p.text_mid(x0, y0 + 12.0, &format!("at {}", fmt_count(cur.round())), &T11M, MUTE(), Align::Left);
        for (j, h) in heads.iter().enumerate() {
            p.text_mid(x0 + 140.0 + (j as f32 + 1.0) * cw, y0 + 12.0, h, &T11M, MUTE(), Align::Right);
        }
        let t = cur.round() as usize;
        let ctrl = chart::at_step(&self.world.series, 0, t.min(lens[0]));
        for k in 0..2 {
            let a = if k == 0 { 0 } else { arm };
            let y = y0 + 22.0 + k as f32 * 20.0 + 10.0;
            p.rect(Rect::new(x0, y - 1.0, 12.0, 2.0), 1.0, ARM_COL[k]);
            p.text_mid(x0 + 20.0, y, chart::ARMS[a], &T12M, FG(), Align::Left);
            if t > lens[k] {
                p.text_mid(x0 + 140.0 + cw, y, "not there yet", &T12, MUTE(), Align::Right);
                continue;
            }
            let (mean, mn, mx) = chart::at_step(&self.world.series, a, t);
            for (j, v) in [mean, mn, mx].iter().enumerate() {
                p.text_mid(x0 + 140.0 + (j as f32 + 1.0) * cw, y, &format!("{:.3}", v), &M12, FG(), Align::Right);
            }
            let d = if k == 0 { "—".to_string() } else { f3(mean - ctrl.0) };
            p.text_mid(x0 + 140.0 + 4.0 * cw, y, &d, &M12, if k == 1 && mean > ctrl.0 { OK() } else { MUTE() }, Align::Right);
        }
        let _ = body;
    }

    // ---------------- screenshots ----------------

    fn shot_step(&mut self, a: u8) {
        let now = self.now;
        match a {
            // cursor-trail: type into the focused terminal just before the capture
            1 => {
                let f = self.sh.focus;
                for c in "turing status --watch".chars() {
                    self.sh.pane_mut(f).term.key_char(c);
                }
            }
            // ring-draw: move focus so the ring draws on
            2 => {
                let ids = self.sh.visible_panes();
                if let Some(&t) = ids.iter().find(|&&i| self.sh.pane(i).sec != self.sh.pane(self.sh.focus).sec) {
                    self.sh.set_focus(t, now);
                }
            }
            _ => {}
        }
    }

    /// Headless screenshot scenarios for the panes (called at t=0 with phase 0 and at t=0.5
    /// with phase 1; the capture is at t=1.2): `pane-<kind>-<s|m|l>` for batch, runs, chart,
    /// health, state, btop, term; `ring-draw`, `term-agent`, `cursor-trail`.
    pub fn panes_shot(&mut self, view: &str, phase: u8) {
        let now = self.now;
        let cth = self.sh.sections.iter().position(|s| s.ws == WS_PANES && s.machine == 0).unwrap_or(0);
        let ny = self.sh.sections.iter().position(|s| s.ws == WS_PANES && s.machine == 2).unwrap_or(0);
        if let Some(rest) = view.strip_prefix("pane-") {
            let Some((k, size)) = rest.rsplit_once('-') else { return };
            let kind = match k {
                "batch" => Kind::Batch,
                "runs" => Kind::Runs,
                "chart" => Kind::Chart,
                "health" => Kind::Health,
                "state" => Kind::State,
                "btop" => Kind::Btop,
                "term" => Kind::Term,
                _ => return,
            };
            if phase == 0 {
                let first = self.sh.first_pane(self.sh.sections[cth].root);
                self.sh.pane_mut(first).kind = kind;
                self.sh.set_focus_quiet(first, now);
                match size {
                    "l" => {
                        self.focus_machine(1);
                        self.sh.set_focus_quiet(first, now);
                        self.sh.toggle_zoom(now);
                    }
                    "s" => {
                        self.sh.split(first, Dir::Row, Kind::Term, now);
                        self.sh.set_focus_quiet(first, now);
                    }
                    _ => {}
                }
            }
            return;
        }
        match (view, phase) {
            ("ring-draw", 0) => {
                self.prefs.set("focus", "draw");
                self.sh.shot_steps.push((1.0, 2));
            }
            ("term-agent", 1) => {
                let t = self.sh.first_pane(self.sh.sections[ny].root);
                self.sh.set_focus_quiet(t, now);
                for cmd in ["claude", "what is b03 waiting on?"] {
                    for c in cmd.chars() {
                        self.sh.pane_mut(t).term.key_char(c);
                    }
                    let _ = self.sh.pane_mut(t).term.enter();
                }
                self.open_agent_impl(Some("codex"));
            }
            ("cursor-trail", 0) => {
                self.prefs.set("tcursor", "trail");
                let t = self.sh.first_pane(self.sh.sections[ny].root);
                self.sh.set_focus_quiet(t, now);
                self.sh.shot_steps.push((1.13, 1));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tree::WS_PANES;

    fn frame(app: &mut App, p: &mut Painter, t: f64) {
        app.update(t);
        p.begin_frame();
        app.build(p);
        p.text.end_frame();
    }

    #[test]
    fn run_panes_follow_the_nearest_runs_pane() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        let mut p = Painter::new();
        frame(&mut app, &mut p, 0.0);
        let cth = app.sh.sections.iter().position(|s| s.ws == WS_PANES && s.machine == 0).unwrap();
        let ny = app.sh.sections.iter().position(|s| s.ws == WS_PANES && s.machine == 2).unwrap();
        // a Chart next to cthulhu's Runs pane follows it (and the Runs selection)
        let health = app.sh.first_pane(app.sh.sections[cth].root);
        let ch = app.split_checked(health, Dir::Row, Kind::Chart);
        frame(&mut app, &mut p, 0.5);
        assert!(matches!(app.run_src(ch), RunSrc::Run { arm: 1, seed: 0, pinned: false, .. }));
        assert_eq!(app.pane_title(ch), "carry2x-s1");
        app.world.arm = 2;
        app.world.seed = 3;
        assert_eq!(app.pane_title(ch), "carry4x-s4");
        // close the Runs pane: the chart now needs a pick, then is pinned
        let runs = app.sh.panes.iter().find(|q| q.kind == Kind::Runs && q.sec == cth).unwrap().id;
        app.sh.close(runs, 0.6).unwrap();
        frame(&mut app, &mut p, 1.0);
        assert_eq!(app.run_src(ch), RunSrc::Pick);
        assert!(app.panes_down(Some(Hit::Ui(UI, A_PICK, ch as u16))));
        assert!(app.sh.pane(ch).menu);
        assert!(app.panes_down(Some(Hit::Ui(UI, A_PICK_ROW + 6, ch as u16))));
        assert_eq!(app.pane_title(ch), "carry2x-s2 · pinned");
        assert!(!app.sh.pane(ch).menu);
        // nyarlathotep: Mod+D falls back to a Terminal; a run pane there says why
        let t = app.sh.first_pane(app.sh.sections[ny].root);
        let n = app.split_checked(t, Dir::Row, Kind::Chart);
        assert_eq!(app.sh.pane(n).kind, Kind::Term);
        assert!(app.notices.iter().any(|x| x.text.contains("nyarlathotep has no runs")));
        app.sh.pane_mut(n).kind = Kind::Batch;
        assert_eq!(app.run_src(n), RunSrc::NoRuns("nyarlathotep"));
        // session tabs always show the session's run
        let tab = app.sh.ws_section(2);
        let b = app.sh.first_pane(app.sh.sections[tab].root);
        assert!(matches!(app.run_src(b), RunSrc::Run { arm: 2, seed: 3, .. }));
    }

    #[test]
    fn agent_opens_beside_the_focused_pane() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        let mut p = Painter::new();
        frame(&mut app, &mut p, 0.0);
        let before = app.sh.panes.len();
        app.open_agent_impl(None);
        assert_eq!(app.sh.panes.len(), before + 1);
        let f = app.sh.focus;
        assert_eq!(app.sh.pane(f).kind, Kind::Term);
        assert_eq!(app.sh.pane(f).term.title(), "Claude Code");
        assert!(app.notices.iter().any(|x| x.text.contains("agent.open --cli claude")));
        frame(&mut app, &mut p, 0.5);
        assert_eq!(app.pane_title(f), "Claude Code");
        // the chart scrub ignores a focused terminal, works elsewhere
        let s0 = app.sh.step_t;
        app.chart_scrub(1);
        assert_eq!(app.sh.step_t, s0);
        let h = app.sh.visible_panes()[0];
        app.sh.set_focus(h, 0.6);
        app.chart_scrub(-10);
        assert_eq!(app.sh.step_t, s0 - 50_000.0);
    }
}
