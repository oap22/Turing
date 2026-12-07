//! The Panes view: machine bar, machine sections, split trees of panes, and
//! every pane operation with its animation (split, close, undo close, zoom,
//! focus, Health⇄btop, machine focus, section machine swap, stagger-in).
//!
//! egui is immediate mode and has no layout engine for this, so the split
//! tree, the flex maths and all animation state live here. Each animated value
//! is a `Tween` (anim.rs) that can be retargeted mid-flight from the value on
//! screen. egui's own `animate_bool_with_time` is only used for the 90 ms
//! hover fade of the pane tools.

use crate::anim::{Tween, ease, lerp};
use crate::chart::{self, Series};
use crate::kinds;
use crate::sized;
use crate::model::{self, Lcg, Machine};
use crate::theme::*;
use egui::emath::TSTransform;
use egui::epaint::RectShape;
use egui::{Align2, Color32, CursorIcon, Event, Id, LayerId, Order, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use std::collections::HashMap;

pub type Pid = u32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Health,
    Runs,
    Chart,
    Btop,
    Term,
    /// session Overview: headline + the "Batch cap reached" ask
    State,
    /// session Batch tab: per-arm CI tracks and verdicts
    Batch,
}

pub struct Pane {
    pub id: Pid,
    pub kind: Kind,
    pub machine: usize,
    /// focus crossfade, linear, 0 = unfocused, 1 = focused
    pub foc: Tween,
    /// body opacity for the Health⇄btop morph
    pub body: Tween,
    pub morph_to: Option<Kind>,
    pub enter_t0: Option<f64>,
    pub closing: Option<f64>,
    pub stag_t0: Option<f64>,
    pub lines: Vec<Vec<kinds::Span>>,
    pub buf: String,
    pub net: Vec<f32>,
    pub scroll: f32,
    pub cview: chart::View,
    /// agent CLI running in this terminal (`p.claude`), with the "> " prompt
    pub agent: Option<&'static str>,
    /// chart cursor: eased toward the shared step (`ctx.stepT`)
    pub cur_step: Option<f32>,
    /// chart y range, eased 25 % per frame (CHT-03)
    pub yr: Option<(f32, f32)>,
    /// terminal cursor follower (lead, tail) and its target
    pub tc: Option<(Pos2, Pos2)>,
    pub tc_jump: bool,
    // ---- PANES.md ----
    /// size class with hysteresis (S/M/L), and what is shown (S/M/L or 3 = tiny)
    pub szc: Option<u8>,
    pub shown: u8,
    /// class crossfade: (old shown class, t0)
    pub xf: Option<(u8, f64)>,
    /// Runs: the selected row (drives the linked run panes in its section)
    pub sel_row: Option<usize>,
    /// Runs L: sort key and direction
    pub sort: (u8, bool),
    /// run panes with no Runs pane in the section: the pinned run (machine, row)
    pub pin: Option<(usize, usize)>,
    /// Chart L: thin per-seed lines
    pub seeds_on: bool,
    /// State S "Needs you" popover / run-pane "Pick a run" menu open
    pub pop: bool,
    /// last selection made visible (Runs L keeps the selected row in view)
    pub sel_seen: Option<(usize, (u8, bool))>,
}

/// How a run pane gets its run (PANES.md §2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    /// machine, row in `machine_runs`, pinned
    Run(usize, usize, bool),
    /// no Runs pane in the section: "Pick a run ▾"
    Pick(usize),
    /// the section's machine has no runs
    NoRuns(usize),
}

pub fn is_run_kind(k: Kind) -> bool {
    matches!(k, Kind::Chart | Kind::Batch | Kind::State)
}

#[derive(Clone, Copy, Debug)]
pub enum MenuReq {
    Chip(usize, Rect),
    AddSec(Rect),
    MbarAdd(Rect),
}

pub enum Node {
    Leaf(Pid),
    Split { row: bool, kids: Vec<Child> },
}

pub struct Child {
    pub node: Node,
    /// flex-grow from resizing
    pub grow: f32,
    /// 0..1 multiplier on grow, animated on split/close (the mockup animates flex-grow from .0001)
    pub size: Tween,
}

impl Child {
    fn leaf(p: Pid) -> Self {
        Child { node: Node::Leaf(p), grow: 1.0, size: Tween::fixed(1.0) }
    }
    fn split(row: bool, kids: Vec<Child>) -> Self {
        Child { node: Node::Split { row, kids }, grow: 1.0, size: Tween::fixed(1.0) }
    }
}

pub struct Section {
    /// a session workspace tab (Overview / Batch / Runs), not a machine section
    pub ws: bool,
    pub machine: usize,
    pub grow: f32,
    pub root: Child,
    /// shown/hidden by the machine bar: flex (spring, `split`) and opacity (linear, `close`)
    pub vis: Tween,
    pub op: Tween,
    /// machine swap: area fades to .25 (`fast`), swaps, fades back
    pub area: Tween,
    pub swap_to: Option<usize>,
    pub zoom: Option<Pid>,
    /// zoomed pane rect: 0 = in the tree, 1 = whole area (spring, `zoom`)
    pub zt: Tween,
    /// other panes fade out (linear, `zoom`)
    pub zf: Tween,
}

struct Closed {
    kind: Kind,
    machine: usize,
    row: bool,
    near: Pid,
    at: f64,
    lines: Vec<Vec<kinds::Span>>,
}

pub enum NoticeReq {
    Text(String),
    /// text, API name (mono), icon
    Note(String, Option<String>, Option<&'static str>),
    Closed(String),
    /// the State pane's ask was answered (true = Continue)
    Answered(bool),
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Targets {
    pub health_tool: Option<Pos2>,
    pub runs_title: Option<Pos2>,
    pub health_title: Option<Pos2>,
    pub chart: Option<Pos2>,
    pub ask: Option<Pos2>,
    /// "Pick a run ▾" button (scenes)
    pub pick: Option<Pos2>,
    /// a section's "+" header action (scenes)
    pub sec_add: Option<Pos2>,
}

struct Div {
    rect: Rect,
    row: bool,
    sec: usize,
    path: Vec<usize>,
    i: usize,
    a_px: f32,
    b_px: f32,
}

struct Drag {
    sec: usize,
    path: Vec<usize>,
    i: usize,
    row: bool,
    sa: f32,
    tot: f32,
    sum: f32,
    start: f32,
}

pub struct Panes {
    pub secs: Vec<Section>,
    pub panes: HashMap<Pid, Pane>,
    pub focus: Pid,
    next: Pid,
    pub mfocus: usize,
    /// machine-bar thumb rect (x, y, w, h), slides over `fast` (MBR-04)
    mt: [Tween; 4],
    mt_go: bool,
    /// machine-bar item rects this frame (All, machines, +)
    pub mbar_rects: Vec<Rect>,
    pending_focus: Option<(f64, usize)>,
    undo: Vec<Closed>,
    /// the arm the chart compares with control (1 = carry2x, 2 = carry4x) and the selected seed
    pub arm: usize,
    pub seed: usize,
    pub ms: Vec<Machine>,
    rng: Lcg,
    last_drift: f64,
    pub rects: HashMap<Pid, Rect>,
    divs: Vec<Div>,
    drag: Option<Drag>,
    pub notices: Vec<NoticeReq>,
    /// set when an action started an animation this frame (bench: input → first motion)
    pub anim_started: bool,
    cols: Vec<chart::Col>,
    pub targets: Targets,
    pub chart_changed: bool,
    // ---- v2.1: the session view (open a run) ----
    /// the session view is showing (its tab section is the visible one)
    pub sess: bool,
    /// current workspace tab: 0 Overview, 1 Batch, 2 Runs
    pub wcur: usize,
    /// tab switch slide: (old tab, t0, direction)
    wslide: Option<(usize, f64, f32)>,
    /// index of the first workspace section in `secs`
    ws0: usize,
    /// remembered focus: Panes view, and each workspace tab
    pfocus: Pid,
    wfocus: [Pid; 3],
    /// mem-carry waits on Owen ("Batch cap reached. Continue?")
    pub ask: bool,
    /// a floating rect (quick look) that panes underneath must not react to
    pub block: Option<Rect>,
    /// the quick-look Chart pane (in `panes`, but in no section)
    pub ql: Pid,
    // ---- v3 ----
    /// a menu the app should open (chip, add-section, machine-bar +)
    pub menu_req: Option<MenuReq>,
    /// the section whose chip menu is open (hover fill)
    pub chip_open: Option<usize>,
    pub addsec_rect: Rect,
    /// the State ask was answered (keeps the live card text)
    pub ask_state_text: Option<bool>,
    /// shared chart step (`ctx.stepT`), in data points; None = no cursor
    pub step_t: Option<f32>,
    /// keyboard scrub position (CHT-09), in mockup steps 0..200
    pub kstep: Option<i32>,
    /// focus ring follower (PAN-07/08): current rect, and the draw/fade start
    pub ring: Option<Rect>,
    pub ring_t0: f64,
    pub ring_jump: bool,
    pub ring_vis: Tween,
    /// the pane the ring is on (a change restarts Draw / Fade)
    ring_id: Pid,
    /// the app hides the ring (card expand, onboarding)
    pub ring_hidden: bool,
    ring_anim: bool,
    /// a terminal cursor is still gliding (keep repainting)
    pub cursor_moving: bool,
    /// NAR-02: horizontal scroll of the sections on a narrow window
    hscroll: f32,
    /// each machine section's clip this frame (the ring is clipped like its pane)
    sec_clip: HashMap<usize, Rect>,
    /// section close in progress: (section, t0)
    sec_closing: Vec<(usize, f64)>,
    /// machine-bar inset tweens (left, right, top, bottom)
    pub inset: [Tween; 4],
    pub dt: f32,
    pub last_t: f64,
    /// quick look: the run it shows (machine, row), set when it opens
    pub ql_link: Option<(usize, usize)>,
    /// an L Batch pane's first dot (scenes hover it)
    pub batch_dot: Option<Pos2>,
    /// last frame's pane rects (nearest-Runs linking needs rects of panes not drawn yet)
    prev_rects: HashMap<Pid, Rect>,
}

pub const WTABS: [&str; 3] = ["Overview", "Batch", "Runs"];

const AREA_TOP: f32 = 34.0; // section header height

impl Panes {
    pub fn new() -> Self {
        let mut s = Panes {
            secs: vec![],
            panes: HashMap::new(),
            focus: 0,
            next: 1,
            mfocus: 0,
            mt: [Tween::fixed(14.0), Tween::fixed(50.0), Tween::fixed(60.0), Tween::fixed(64.0)],
            mt_go: false,
            mbar_rects: vec![],
            pending_focus: None,
            undo: vec![],
            arm: 1,
            seed: 0,
            ms: model::machines(),
            rng: Lcg(7),
            last_drift: 0.0,
            rects: HashMap::new(),
            divs: vec![],
            drag: None,
            notices: vec![],
            anim_started: false,
            cols: vec![],
            targets: Targets::default(),
            chart_changed: false,
            sess: false,
            wcur: 0,
            wslide: None,
            ws0: 0,
            pfocus: 0,
            wfocus: [0; 3],
            ask: true,
            block: None,
            ql: 0,
            menu_req: None,
            chip_open: None,
            addsec_rect: Rect::NOTHING,
            ask_state_text: None,
            step_t: None,
            kstep: None,
            ring: None,
            ring_t0: 0.0,
            ring_jump: true,
            ring_vis: Tween::lin(1.0),
            ring_id: 0,
            ring_hidden: false,
            ring_anim: false,
            cursor_moving: false,
            hscroll: 0.0,
            sec_clip: HashMap::new(),
            sec_closing: vec![],
            inset: [Tween::fixed(88.0), Tween::fixed(0.0), Tween::fixed(0.0), Tween::fixed(0.0)],
            dt: 0.016,
            last_t: 0.0,
            ql_link: None,
            batch_dot: None,
            prev_rects: HashMap::new(),
        };
        s.reset();
        s
    }

    /// The mockup's initial trees.
    pub fn reset(&mut self) {
        self.panes.clear();
        self.secs.clear();
        self.undo.clear();
        self.mfocus = 0;
        self.mt_go = false;
        let h0 = self.new_pane(Kind::Health, 0);
        let r0 = self.new_pane(Kind::Runs, 0);
        let h1 = self.new_pane(Kind::Health, 1);
        let b1 = self.new_pane(Kind::Btop, 1);
        let t2 = self.new_pane(Kind::Term, 2);
        let mk = |machine, grow, root| Section {
            ws: false,
            machine,
            grow,
            root,
            vis: Tween::fixed(1.0),
            op: Tween::css(1.0),
            area: Tween::css(1.0),
            swap_to: None,
            zoom: None,
            zt: Tween::fixed(0.0),
            zf: Tween::lin(0.0),
        };
        let mut c0 = Child::split(false, vec![Child::leaf(h0), Child::leaf(r0)]);
        if let Node::Split { kids, .. } = &mut c0.node {
            kids[1].grow = 1.25; // the mockup uses s:[1,1.25] (SPEC says 1.1; the reference PNG matches 1.25)
        }
        self.secs.push(mk(0, 1.15, c0));
        self.secs.push(mk(1, 1.0, Child::split(false, vec![Child::leaf(h1), Child::leaf(b1)])));
        self.secs.push(mk(2, 0.9, Child::leaf(t2)));
        self.focus = h0;
        self.pfocus = h0;
        self.panes.get_mut(&h0).unwrap().foc.snap(1.0);
        // the session workspace tabs (the mockup's WTABS), all on cthulhu
        self.ws0 = self.secs.len();
        let lf = |id: Pid, grow: f32| {
            let mut c = Child::leaf(id);
            c.grow = grow;
            c
        };
        let sp = |row: bool, grow: f32, kids: Vec<Child>| {
            let mut c = Child::split(row, kids);
            c.grow = grow;
            c
        };
        // Overview: column [State .42, row [Chart 1.7, Runs 1]]
        let (st, c1, r1) = (self.new_pane(Kind::State, 0), self.new_pane(Kind::Chart, 0), self.new_pane(Kind::Runs, 0));
        let ov = sp(false, 1.0, vec![lf(st, 0.42), sp(true, 1.0, vec![lf(c1, 1.7), lf(r1, 1.0)])]);
        // Batch: row [Batch 1.25, Chart 1]
        let (b2, c2) = (self.new_pane(Kind::Batch, 0), self.new_pane(Kind::Chart, 0));
        let bt = sp(true, 1.0, vec![lf(b2, 1.25), lf(c2, 1.0)]);
        // Runs: row [Runs 1, column [Chart 1.7, Terminal 1]] (column grow 1.5, as in the mockup)
        let (r3, c3, t3) = (self.new_pane(Kind::Runs, 0), self.new_pane(Kind::Chart, 0), self.new_pane(Kind::Term, 0));
        let rn = sp(true, 1.0, vec![lf(r3, 1.0), sp(false, 1.5, vec![lf(c3, 1.7), lf(t3, 1.0)])]);
        for root in [ov, bt, rn] {
            let mut sec = mk(0, 1.0, root);
            sec.ws = true;
            self.secs.push(sec);
        }
        self.wfocus = [st, b2, r3];
        self.wcur = 0;
        self.wslide = None;
        self.sess = false;
        self.ask = true;
        self.ql = self.new_pane(Kind::Chart, 0);
        self.panes.get_mut(&self.ql).unwrap().foc.snap(1.0);
    }

    fn new_pane(&mut self, kind: Kind, machine: usize) -> Pid {
        let id = self.next;
        self.next += 1;
        let mut p = Pane {
            id,
            kind,
            machine,
            foc: Tween::lin(0.0),
            body: Tween::css(1.0),
            morph_to: None,
            enter_t0: None,
            closing: None,
            stag_t0: None,
            lines: vec![],
            buf: String::new(),
            net: (0..240).map(|i| 4.0 + 3.0 * (i as f32 / 7.0).sin() + ((i * 7919) % 100) as f32 / 50.0).collect(),
            scroll: 0.0,
            cview: chart::View::default(),
            agent: None,
            cur_step: None,
            yr: None,
            tc: None,
            tc_jump: true,
            szc: None,
            shown: 1,
            xf: None,
            sel_row: None,
            sort: (0, false),
            pin: None,
            seeds_on: false,
            pop: false,
            sel_seen: None,
        };
        if kind == Kind::Runs {
            p.sel_row = Some(if self.ms[machine].key == "cthulhu" { self.arm * chart::SEEDS + self.seed } else { 0 });
        }
        if kind == Kind::Term {
            p.lines = kinds::term_boot(self.ms[machine].key);
        }
        self.panes.insert(id, p);
        id
    }

    pub fn kind_title(&self, p: &Pane) -> String {
        match p.kind {
            Kind::Health => "Health".into(),
            Kind::Runs => "Runs".into(),
            Kind::Chart | Kind::Batch | Kind::State => {
                let base = match p.kind {
                    Kind::Batch => "Batch b03",
                    Kind::State => "State",
                    _ => "Chart",
                };
                match self.link_for(p) {
                    Link::Run(m, row, pinned) => {
                        let name = model::run_name(self.ms[m].key, row);
                        let t = if p.kind == Kind::Chart { name } else { base.to_string() };
                        if pinned { format!("{t} · pinned") } else { t }
                    }
                    _ => base.into(),
                }
            }
            Kind::Btop => "btop".into(),
            Kind::Term => p.agent.map_or("Terminal".into(), |a| crate::model::agent(a).1.into()),
        }
    }

    // ---------------- PANES.md: run linking and allowed kinds ----------------
    /// The run a run pane shows: session → the session's run; Panes view → the nearest Runs
    /// pane in the same section; else its pin; else "Pick a run".
    pub fn link_of(&self, id: Pid) -> Link {
        match self.panes.get(&id) {
            Some(p) => self.link_for(p),
            None => Link::Pick(0),
        }
    }
    pub fn link_for(&self, pane: &Pane) -> Link {
        let id = pane.id;
        let global = (0, self.arm * chart::SEEDS + self.seed);
        if id == self.ql {
            let (m, r) = self.ql_link.unwrap_or(global);
            return Link::Run(m, r, false);
        }
        let Some(si) = self.sec_of(id) else { return Link::Run(global.0, global.1, false) };
        if self.secs[si].ws {
            return Link::Run(global.0, global.1, false);
        }
        let m = pane.machine;
        if !model::has_runs(self.ms[m].key) {
            return Link::NoRuns(m);
        }
        let rect_of = |q: Pid| self.rects.get(&q).or_else(|| self.prev_rects.get(&q)).copied();
        let me = rect_of(id).map(|r| r.center());
        let mut v = vec![];
        leaves(&self.secs[si].root, &mut v);
        let best = v
            .iter()
            .filter_map(|q| self.panes.get(q))
            .filter(|q| q.kind == Kind::Runs && q.closing.is_none() && q.machine == m)
            .min_by(|a, b| {
                let d = |x: &Pane| match (me, rect_of(x.id)) {
                    (Some(c), Some(r)) => c.distance(r.center()),
                    _ => 0.0,
                };
                d(a).partial_cmp(&d(b)).unwrap()
            });
        if let Some(r) = best {
            return Link::Run(m, r.sel_row.unwrap_or(0), false);
        }
        match pane.pin {
            Some((pm, row)) if pm == m => Link::Run(m, row, true),
            _ => Link::Pick(m),
        }
    }
    /// The (arm, seed) a cthulhu run row stands for.
    pub fn arm_seed(row: usize) -> (usize, usize) {
        (row / chart::SEEDS, row % chart::SEEDS)
    }
    /// Can `kind` open in section `si`? Err = the reason (PANES.md §3).
    pub fn allowed_in(&self, kind: Kind, si: Option<usize>) -> Result<(), String> {
        let Some(si) = si else { return Ok(()) };
        if !is_run_kind(kind) || self.secs[si].ws {
            return Ok(());
        }
        let m = self.secs[si].swap_to.unwrap_or(self.secs[si].machine);
        if model::has_runs(self.ms[m].key) { Ok(()) } else { Err(format!("{} has no runs", self.ms[m].key)) }
    }
    /// The section a new pane would go to (the focused one, else the first visible).
    pub fn target_section(&self) -> Option<usize> {
        self.split_target().and_then(|t| self.sec_of(t))
    }
    /// Check before opening `kind` by a key or command: a disallowed kind becomes a Terminal,
    /// with a notice (PANES.md §3).
    fn checked_kind(&mut self, kind: Kind, si: Option<usize>) -> Kind {
        match self.allowed_in(kind, si) {
            Ok(()) => kind,
            Err(why) => {
                self.notices.push(NoticeReq::Note(format!("{why} · opened a Terminal instead"), Some("pane.open.term".into()), Some("term")));
                Kind::Term
            }
        }
    }
    /// Selftest: every visible pane's class and, for run panes, its link and title.
    pub fn debug_links(&self) -> String {
        let mut v = vec![];
        for id in self.leaves_in_order() {
            let Some(p) = self.panes.get(&id) else { continue };
            let c = ["S", "M", "L", "tiny"][p.shown as usize];
            if is_run_kind(p.kind) {
                v.push(format!("{id}:{:?}/{c} {:?} \"{}\"", p.kind, self.link_for(p), self.kind_title(p)));
            } else {
                v.push(format!("{id}:{:?}/{c}", p.kind));
            }
        }
        v.join("  ")
    }
    /// Selftest: the centre of row `i` of the first visible Runs pane (M layout).
    pub fn debug_runs_row(&self, i: usize) -> Option<Pos2> {
        let id = self.leaves_in_order().into_iter().find(|p| self.panes.get(p).is_some_and(|q| q.kind == Kind::Runs))?;
        let r = self.rects.get(&id).or_else(|| self.prev_rects.get(&id))?;
        let body = Rect::from_min_max(pos2(r.left(), r.top() + 32.0), r.max);
        let rr = kinds::run_row_rect(body, i, self.panes[&id].scroll);
        body.contains(rr.center()).then_some(rr.center())
    }
    /// The quick look shows the focused run pane's kind and run, else a Chart of the selected run.
    pub fn ql_prepare(&mut self) {
        let f = self.focus;
        let (kind, link) = match self.panes.get(&f) {
            Some(p) if is_run_kind(p.kind) && self.visible(f) => match self.link_for(p) {
                Link::Run(m, r, _) => (p.kind, Some((m, r))),
                _ => (Kind::Chart, None),
            },
            _ => (Kind::Chart, None),
        };
        self.ql_link = link;
        if let Some(q) = self.panes.get_mut(&self.ql) {
            q.kind = kind;
        }
    }

    // ---------------- tree helpers ----------------
    fn sec_of(&self, id: Pid) -> Option<usize> {
        self.secs.iter().position(|s| contains(&s.root, id))
    }

    /// Panes in the visible sections, in tree order.
    pub fn leaves_in_order(&self) -> Vec<Pid> {
        let mut v = vec![];
        for (i, s) in self.secs.iter().enumerate() {
            if self.visible_sec(i) {
                leaves(&s.root, &mut v);
            }
        }
        v
    }

    fn visible_sec(&self, i: usize) -> bool {
        if self.secs[i].ws {
            self.sess && i == self.ws0 + self.wcur
        } else {
            !self.sess && (self.mfocus == 0 || self.secs[i].machine + 1 == self.mfocus)
        }
    }

    // ---------------- operations ----------------
    pub fn set_focus(&mut self, id: Pid, now: f64) {
        if id == self.focus || !self.panes.contains_key(&id) {
            return;
        }
        if let Some(p) = self.panes.get_mut(&self.focus) {
            p.foc.set(0.0, now, T_FOCUS());
        }
        self.focus = id;
        self.panes.get_mut(&id).unwrap().foc.set(1.0, now, T_FOCUS());
        if let Some(si) = self.sec_of(id) {
            if self.secs[si].ws {
                self.wfocus[si - self.ws0] = id;
            } else {
                self.pfocus = id;
            }
        }
        self.anim_started = true;
    }

    // ---------------- the session view ----------------
    /// Show the session workspace (the caller runs the card expand around this).
    pub fn open_session(&mut self, now: f64) {
        self.ring_jump = true;
        self.sess = true;
        let f = self.tab_focus(self.wcur);
        self.set_focus(f, now);
    }

    /// Back to the Panes/Agents views: unzoom the workspace, restore the Panes focus.
    pub fn close_session(&mut self, now: f64) {
        self.ring_jump = true;
        if !self.sess {
            return;
        }
        for i in self.ws0..self.secs.len() {
            self.unzoom_now(i);
        }
        self.sess = false;
        self.wslide = None;
        let f = if self.panes.contains_key(&self.pfocus) && self.sec_of(self.pfocus).is_some() { self.pfocus } else { self.leaves_in_order().first().copied().unwrap_or(self.focus) };
        self.set_focus(f, now);
    }

    fn tab_focus(&self, i: usize) -> Pid {
        let si = self.ws0 + i;
        let f = self.wfocus[i];
        if self.panes.get(&f).is_some_and(|p| p.closing.is_none()) && contains(&self.secs[si].root, f) {
            return f;
        }
        let mut v = vec![];
        leaves(&self.secs[si].root, &mut v);
        v.first().copied().unwrap_or(self.focus)
    }

    /// The mockup's `goW`: the old area slides 20 px out and fades, the new one slides in (`tab`).
    pub fn go_tab(&mut self, i: usize, now: f64) {
        self.ring_jump = true;
        if !self.sess || i == self.wcur || i >= WTABS.len() {
            return;
        }
        let d = if i > self.wcur { 1.0 } else { -1.0 };
        self.unzoom_now(self.ws0 + self.wcur);
        self.wslide = Some((self.wcur, now, d));
        self.wcur = i;
        let f = self.tab_focus(i);
        self.set_focus(f, now);
        self.anim_started = true;
    }

    pub fn split(&mut self, target: Pid, row: bool, kind: Kind, now: f64) -> Option<Pid> {
        let si = self.sec_of(target)?;
        if self.panes[&target].closing.is_some() {
            return None;
        }
        let machine = self.panes[&target].machine;
        let np = self.new_pane(kind, machine);
        self.panes.get_mut(&np).unwrap().enter_t0 = Some(now);
        let c = find_leaf_mut(&mut self.secs[si].root, target)?;
        let old = std::mem::replace(&mut c.node, Node::Leaf(0));
        let mut newc = Child::leaf(np);
        newc.size.run(0.0, 1.0, now, T_SPLIT());
        c.node = Node::Split { row, kids: vec![Child { node: old, grow: 1.0, size: Tween::fixed(1.0) }, newc] };
        // a split while zoomed shows the result in the tree
        if self.secs[si].zoom.is_some() {
            self.unzoom_now(si);
        }
        self.set_focus(np, now);
        self.anim_started = true;
        Some(np)
    }

    /// Split the focused pane: right makes Runs from Health, else Chart; down makes a Terminal.
    pub fn split_focused(&mut self, row: bool, now: f64) {
        let Some(p) = self.panes.get(&self.focus) else { return };
        let kind = if row {
            if p.kind == Kind::Health { Kind::Runs } else { Kind::Chart }
        } else {
            Kind::Term
        };
        let si = self.sec_of(self.focus);
        let kind = self.checked_kind(kind, si);
        self.split(self.focus, row, kind, now);
    }

    pub fn close(&mut self, id: Pid, now: f64) {
        let Some(si) = self.sec_of(id) else { return };
        if self.panes[&id].closing.is_some() {
            return;
        }
        let Some((row, sib)) = parent_info(&self.secs[si].root, id) else {
            self.notices.push(NoticeReq::Text("This is the last pane here".into()));
            return;
        };
        if self.secs[si].zoom == Some(id) {
            self.unzoom_now(si);
        }
        let p = &self.panes[&id];
        let title = self.kind_title(p);
        self.undo.push(Closed { kind: p.kind, machine: p.machine, row, near: sib, at: now, lines: p.lines.clone() });
        self.panes.get_mut(&id).unwrap().closing = Some(now);
        if let Some(c) = find_leaf_mut(&mut self.secs[si].root, id) {
            c.size.set(0.0, now, T_SPLIT());
        }
        if self.focus == id {
            let mut v = vec![];
            leaves(&self.secs[si].root, &mut v);
            // the sibling (first pane in it)
            let to = first_leaf_of_sibling(&self.secs[si].root, id).unwrap_or(sib);
            let _ = v;
            self.set_focus(to, now);
        }
        self.notices.push(NoticeReq::Closed(title));
        self.anim_started = true;
    }

    pub fn close_focused(&mut self, now: f64) {
        self.close(self.focus, now);
    }

    pub fn undo_close(&mut self, now: f64) -> bool {
        let Some(u) = self.undo.pop() else { return false };
        if now - u.at > 60.0 {
            return false;
        }
        let target = if self.sec_of(u.near).is_some() && self.panes.get(&u.near).is_some_and(|p| p.closing.is_none()) { u.near } else { self.focus };
        let kind = self.checked_kind(u.kind, self.sec_of(target));
        if let Some(np) = self.split(target, u.row, kind, now) {
            let p = self.panes.get_mut(&np).unwrap();
            p.machine = u.machine;
            if !u.lines.is_empty() {
                p.lines = u.lines;
            }
            return true;
        }
        false
    }

    pub fn toggle_zoom(&mut self, now: f64) {
        let Some(si) = self.sec_of(self.focus) else { return };
        let s = &mut self.secs[si];
        if s.zoom == Some(self.focus) && s.zt.to > 0.5 {
            s.zt.set(0.0, now, T_ZOOM());
            s.zf.set(0.0, now, T_ZOOM());
        } else {
            if s.zoom.is_some() && s.zoom != Some(self.focus) {
                s.zt.snap(0.0);
                s.zf.snap(0.0);
            }
            s.zoom = Some(self.focus);
            s.zt.set(1.0, now, T_ZOOM());
            s.zf.set(1.0, now, T_ZOOM());
        }
        self.anim_started = true;
    }

    /// Esc: unzoom whichever section is zoomed. Returns true if something unzoomed.
    pub fn unzoom(&mut self, now: f64) -> bool {
        let mut any = false;
        for s in &mut self.secs {
            if s.zoom.is_some() && s.zt.to > 0.5 {
                s.zt.set(0.0, now, T_ZOOM());
                s.zf.set(0.0, now, T_ZOOM());
                any = true;
            }
        }
        self.anim_started |= any;
        any
    }

    fn unzoom_now(&mut self, si: usize) {
        let s = &mut self.secs[si];
        s.zoom = None;
        s.zt.snap(0.0);
        s.zf.snap(0.0);
    }

    /// The mockup's `focusDir`: nearest pane in that direction, scored by distance + 2x off-axis.
    pub fn focus_dir(&mut self, dx: f32, dy: f32, now: f64) -> bool {
        let Some(r) = self.rects.get(&self.focus).copied() else { return false };
        let c = r.center();
        let mut best = None;
        let mut bs = f32::MAX;
        // sorted by id, so ties always go the same way (HashMap order is random per run)
        let mut cands: Vec<(Pid, Rect)> = self.rects.iter().map(|(a, b)| (*a, *b)).collect();
        cands.sort_by_key(|x| x.0);
        for (id, q) in cands {
            let q = &q;
            if id == self.focus || self.panes.get(&id).is_none_or(|p| p.closing.is_some()) {
                continue;
            }
            if !self.sec_of(id).is_some_and(|si| self.visible_sec(si)) {
                continue;
            }
            let e = q.center() - c;
            let m = if dx != 0.0 { e.x * dx } else { e.y * dy };
            if m <= 4.0 {
                continue;
            }
            let sc = m + 2.0 * if dx != 0.0 { e.y.abs() } else { e.x.abs() };
            if sc < bs {
                bs = sc;
                best = Some(id);
            }
        }
        if let Some(b) = best {
            self.set_focus(b, now);
            return true;
        }
        false
    }

    /// Health ⇄ btop: body fades out (`fast`), kind swaps, fades back in.
    pub fn morph(&mut self, id: Pid, now: f64) {
        let Some(p) = self.panes.get_mut(&id) else { return };
        let other = match p.kind {
            Kind::Health => Kind::Btop,
            Kind::Btop => Kind::Health,
            _ => return,
        };
        match p.morph_to {
            // mid fade-out and asked again: go back, from the current opacity
            Some(_) => {
                p.morph_to = None;
                p.body.set(1.0, now, T_FAST());
            }
            None => {
                p.morph_to = Some(other);
                p.body.set(0.0, now, T_FAST());
            }
        }
        self.anim_started = true;
    }

    /// Machine bar: 0 = All, 1.. = a machine. Other sections shrink to flex 0 and fade.
    pub fn focus_machine(&mut self, k: usize, now: f64) {
        if k > self.ms.len() {
            return;
        }
        self.mfocus = k;
        self.mt_go = true;
        // MBR-09: a machine with no section gets one ([Health, btop]) growing in from flex 0
        if k > 0 && !(0..self.ws0).any(|i| self.secs[i].machine == k - 1 && !self.sec_closing.iter().any(|c| c.0 == i)) {
            self.push_section(k - 1, Kind::Btop, now);
        }
        for i in 0..self.secs.len() {
            if self.secs[i].ws {
                continue;
            }
            let show = self.mfocus == 0 || self.secs[i].machine + 1 == self.mfocus;
            let s = &mut self.secs[i];
            s.vis.set(if show { 1.0 } else { 0.0 }, now, T_SPLIT());
            s.op.set(if show { 1.0 } else { 0.0 }, now, T_CLOSE());
        }
        if let Some(si) = (0..self.ws0).find(|&i| self.visible_sec(i)) {
            self.pending_focus = Some((now + T_SPLIT(), si));
        }
        self.anim_started = true;
    }

    /// Section chevron menu: area fades to 25 %, machine swaps, fades back.
    pub fn set_machine(&mut self, si: usize, m: usize, now: f64) {
        let s = &mut self.secs[si];
        if s.machine == m && s.swap_to.is_none() {
            return;
        }
        s.swap_to = Some(m);
        s.area.set(0.25, now, T_FAST());
        self.notices.push(NoticeReq::Note(format!("Section now shows {}", self.ms[m].key), Some("section.set_machine".into()), Some(self.ms[m].icon)));
        self.anim_started = true;
    }

    /// Entering the Panes view: each pane from opacity 0 and 10 px down, `in` each, `stag` apart.
    pub fn stagger(&mut self, now: f64) {
        let order: Vec<Pid> = self
            .secs
            .iter()
            .enumerate()
            .filter(|(i, _)| self.visible_sec(*i))
            .flat_map(|(_, s)| {
                let mut v = vec![];
                leaves(&s.root, &mut v);
                v
            })
            .collect();
        for (i, id) in order.iter().enumerate() {
            if let Some(p) = self.panes.get_mut(id) {
                p.stag_t0 = Some(now + i as f64 * T_STAG());
            }
        }
        self.anim_started = true;
    }

    // ---------------- v3 helpers ----------------
    /// The Chart title (follows the Runs selection).
    pub fn secs_machine(&self, si: usize) -> usize {
        self.secs[si].machine
    }
    pub fn chart_title(&self) -> String {
        format!("{}-s{}", chart::ARMS[self.arm], self.seed + 1)
    }
    pub fn visible(&self, id: Pid) -> bool {
        self.sec_of(id).is_some_and(|si| self.visible_sec(si)) && self.panes.get(&id).is_some_and(|p| p.closing.is_none())
    }
    pub fn focused_section_machine(&self) -> Option<usize> {
        self.sec_of(self.focus).filter(|&si| !self.secs[si].ws).map(|si| self.secs[si].machine)
    }
    pub fn focused_is_term(&self) -> bool {
        self.panes.get(&self.focus).is_some_and(|p| p.kind == Kind::Term)
    }
    /// `@machine`: focus the first pane of that machine's section (if any).
    pub fn focus_section_of(&mut self, m: usize, now: f64) {
        if let Some(si) = (0..self.ws0).find(|&i| self.secs[i].machine == m && self.visible_sec(i)) {
            let mut v = vec![];
            leaves(&self.secs[si].root, &mut v);
            if let Some(&f) = v.first() {
                self.set_focus(f, now);
            }
        }
    }
    /// A visible pane to split from: the focused one, else the first visible pane.
    fn split_target(&self) -> Option<Pid> {
        if self.visible(self.focus) {
            return Some(self.focus);
        }
        self.leaves_in_order().into_iter().find(|&p| self.visible(p))
    }
    /// Keyboard and palette splits (PAN-12: Mod+D Chart, Mod+Shift+D Terminal).
    pub fn split_kind(&mut self, row: bool, kind: Kind, now: f64) {
        if let Some(t) = self.split_target() {
            let kind = self.checked_kind(kind, self.sec_of(t));
            self.split(t, row, kind, now);
        }
    }
    /// The new-pane pickers: split in machine `m`'s section (or retarget), with an agent.
    pub fn new_pane_in(&mut self, row: bool, kind: Kind, m: Option<usize>, agent: Option<&'static str>, now: f64) {
        let mut target = self.split_target();
        if let Some(m) = m
            && !self.sess
        {
            let in_sec = target.and_then(|t| self.sec_of(t)).is_some_and(|si| self.secs[si].machine == m);
            if !in_sec && let Some(si) = (0..self.ws0).find(|&i| self.secs[i].machine == m && self.visible_sec(i)) {
                let mut v = vec![];
                leaves(&self.secs[si].root, &mut v);
                target = v.into_iter().find(|p| self.panes.get(p).is_some_and(|q| q.closing.is_none()));
            }
        }
        let Some(t) = target else { return };
        let kind = self.checked_kind(kind, self.sec_of(t));
        if let Some(np) = self.split(t, row, kind, now) {
            let mk = m.map(|m| self.ms[m].key);
            let p = self.panes.get_mut(&np).unwrap();
            if let Some(m) = m {
                p.machine = m;
            }
            if agent.is_some() {
                p.agent = agent;
            }
            if kind == Kind::Term {
                let key = mk.unwrap_or(self.ms[p.machine].key);
                p.lines = match p.agent {
                    Some(a) => kinds::agent_boot(key, a),
                    None => kinds::term_boot(key),
                };
            }
        }
    }
    /// Add a section for machine `m` (column [Health, Terminal]) growing in from flex 0 (SEC-08).
    pub fn add_section(&mut self, m: usize, now: f64) {
        self.push_section(m, Kind::Term, now);
    }
    fn push_section(&mut self, m: usize, second: Kind, now: f64) -> usize {
        let a = self.new_pane(Kind::Health, m);
        let b = self.new_pane(second, m);
        let mut sec = Section {
            ws: false,
            machine: m,
            grow: 1.0,
            root: Child::split(false, vec![Child::leaf(a), Child::leaf(b)]),
            vis: Tween::fixed(0.0),
            op: Tween::css(0.0),
            area: Tween::css(1.0),
            swap_to: None,
            zoom: None,
            zt: Tween::fixed(0.0),
            zf: Tween::lin(0.0),
        };
        sec.vis.set(1.0, now, T_SPLIT());
        sec.op.set(1.0, now, T_CLOSE());
        self.secs.insert(self.ws0, sec);
        let si = self.ws0;
        self.ws0 += 1;
        self.set_focus(a, now);
        self.anim_started = true;
        si
    }
    /// Close a section (SEC-05): shrink and fade, then remove; blocked for the last one.
    pub fn close_section(&mut self, si: usize, now: f64) {
        let live = (0..self.ws0).filter(|&i| !self.sec_closing.iter().any(|c| c.0 == i)).count();
        if live <= 1 {
            self.notices.push(NoticeReq::Text("Keep at least one section".into()));
            return;
        }
        if self.sec_closing.iter().any(|c| c.0 == si) {
            return;
        }
        self.secs[si].vis.set(0.0, now, T_SPLIT());
        self.secs[si].op.set(0.0, now, T_CLOSE());
        self.sec_closing.push((si, now));
        self.anim_started = true;
    }
    /// Settings changed: terminal cursors jump (CUR-05), the bar insets move (MBR-03).
    pub fn settings_changed(&mut self, now: f64) {
        for p in self.panes.values_mut() {
            p.tc_jump = true;
        }
        let pos = crate::settings::get("mbar");
        let want = match pos.as_str() {
            "right" => [0.0, 88.0, 0.0, 0.0],
            "top" => [0.0, 0.0, 52.0, 0.0],
            "bottom" => [0.0, 0.0, 0.0, 62.0],
            "off" => [0.0; 4],
            _ => [88.0, 0.0, 0.0, 0.0],
        };
        for (t, w) in self.inset.iter_mut().zip(want) {
            t.set(w, now, T_SPLIT());
        }
        self.ring_jump = true;
    }
    /// `,` / `.` scrub the shared chart step by 1 or 10 (of 200).
    pub fn scrub(&mut self, d: i32, _now: f64) {
        let lk = (chart::len(self.arm) / (chart::N / 200)) as i32;
        let cur = self.kstep.unwrap_or_else(|| self.step_t.map_or(lk / 2, |s| (s / (chart::N as f32 / 200.0)) as i32));
        let v = (cur + d).clamp(0, 199);
        self.kstep = Some(v);
        self.step_t = Some(v as f32 * chart::N as f32 / 200.0);
        self.chart_changed = true;
    }
    fn sec_tick(&mut self, now: f64) {
        let done: Vec<usize> = self.sec_closing.iter().filter(|c| now - c.1 > T_SPLIT().max(T_CLOSE()) + 0.02).map(|c| c.0).collect();
        if done.is_empty() {
            return;
        }
        let mut done = done;
        done.sort_unstable_by(|a, b| b.cmp(a));
        for si in done {
            let mut v = vec![];
            leaves(&self.secs[si].root, &mut v);
            for id in v {
                self.panes.remove(&id);
            }
            self.secs.remove(si);
            self.ws0 -= 1;
            self.sec_closing.retain(|c| c.0 != si);
            for c in &mut self.sec_closing {
                if c.0 > si {
                    c.0 -= 1;
                }
            }
        }
        if !self.panes.contains_key(&self.focus) {
            if let Some(f) = self.leaves_in_order().first().copied() {
                self.set_focus(f, now);
            }
        }
    }

    // ---------------- per-frame bookkeeping ----------------
    pub fn tick(&mut self, now: f64) {
        self.dt = ((now - self.last_t) as f32).clamp(0.0, 0.064);
        self.last_t = now;
        self.sec_tick(now);
        if self.last_drift == 0.0 {
            self.last_drift = now;
        }
        while now - self.last_drift >= 1.0 {
            self.last_drift += 1.0;
            model::drift(&mut self.ms, &mut self.rng);
            for p in self.panes.values_mut() {
                if p.kind == Kind::Btop {
                    let last = *p.net.last().unwrap();
                    p.net.push((last + (self.rng.next() - 0.5) * 3.0).max(0.5));
                    p.net.remove(0);
                }
            }
        }
        // closes that finished: remove the leaf, the sibling takes the parent's place
        let done: Vec<Pid> = self.panes.values().filter(|p| p.closing.is_some_and(|t| now - t > T_CLOSE() + 0.02)).map(|p| p.id).collect();
        for id in done {
            if let Some(si) = self.sec_of(id) {
                remove_leaf(&mut self.secs[si].root, id);
            }
            self.panes.remove(&id);
        }
        // morph swaps at the bottom of the fade
        for p in self.panes.values_mut() {
            if let Some(k) = p.morph_to
                && p.body.progress(now) >= 1.0
            {
                p.kind = k;
                p.morph_to = None;
                p.body.set(1.0, now, T_FAST());
            }
            if p.enter_t0.is_some_and(|t| now - t > T_CLOSE()) {
                p.enter_t0 = None;
            }
            if p.stag_t0.is_some_and(|t| now - t > T_IN()) {
                p.stag_t0 = None;
            }
        }
        for si in 0..self.secs.len() {
            let s = &mut self.secs[si];
            if let Some(m) = s.swap_to
                && s.area.progress(now) >= 1.0
            {
                s.machine = m;
                s.swap_to = None;
                s.area.set(1.0, now, T_FAST());
                let mut v = vec![];
                leaves(&s.root, &mut v);
                for id in v {
                    if let Some(p) = self.panes.get_mut(&id) {
                        p.machine = m;
                        if p.kind == Kind::Term {
                            // TRM-11: agent panes become a plain shell on the new machine
                            p.agent = None;
                            p.lines = kinds::term_boot(self.ms[m].key);
                            p.buf.clear();
                        }
                        if p.kind == Kind::Runs {
                            p.sel_row = Some(if self.ms[m].key == "cthulhu" { self.arm * chart::SEEDS + self.seed } else { 0 });
                            p.scroll = 0.0;
                        }
                    }
                }
            }
            let s = &mut self.secs[si];
            if s.zoom.is_some() && s.zt.to < 0.5 && !s.zt.active(now) {
                s.zoom = None;
            }
        }
        if self.wslide.is_some_and(|w| now - w.1 > T_TAB()) {
            self.wslide = None;
        }
        if let Some((t, si)) = self.pending_focus
            && now >= t
        {
            self.pending_focus = None;
            let mut v = vec![];
            leaves(&self.secs[si].root, &mut v);
            if let Some(&f) = v.first()
                && !self.sess
                && self.sec_of(self.focus) != Some(si)
            {
                self.set_focus(f, now);
            }
        }
        self.undo.retain(|u| now - u.at <= 60.0);
    }

    pub fn animating(&self, now: f64) -> bool {
        self.panes.values().any(|p| p.foc.active(now) || p.body.active(now) || p.morph_to.is_some() || p.enter_t0.is_some() || p.closing.is_some() || p.stag_t0.is_some() || p.xf.is_some())
            || self.secs.iter().any(|s| {
                s.vis.active(now) || s.op.active(now) || s.area.active(now) || s.swap_to.is_some() || s.zt.active(now) || s.zf.active(now) || tree_active(&s.root, now)
            })
            || self.mt.iter().any(|t| t.active(now))
            || self.pending_focus.is_some()
            || self.wslide.is_some()
            || self.ring_vis.active(now)
            || self.ring_anim
            || self.cursor_moving
            || self.inset.iter().any(|t| t.active(now))
            || !self.sec_closing.is_empty()
    }

    /// Has some started animation visibly moved this frame?
    pub fn moved(&self, now: f64) -> bool {
        self.panes.values().any(|p| {
            p.foc.moved(now)
                || p.body.moved(now)
                || p.closing.is_some_and(|t| now > t)
                || p.enter_t0.is_some_and(|t| now > t)
                || p.stag_t0.is_some_and(|t| now > t && ease(((now - t) / T_IN()) as f32) > 0.002)
        }) || self.secs.iter().any(|s| s.vis.moved(now) || s.op.moved(now) || s.area.moved(now) || s.zt.moved(now) || s.zf.moved(now) || tree_moved(&s.root, now))
            || self.mt[1].moved(now)
            || self.wslide.is_some_and(|w| now > w.1)
    }

    // ---------------- input ----------------
    /// Typing into the focused terminal (and Enter / Backspace).
    pub fn term_input(&mut self, events: &[Event], now: f64) {
        let id = self.focus;
        let Some(p) = self.panes.get(&id) else { return };
        if p.kind != Kind::Term || p.closing.is_some() {
            return;
        }
        let machine = self.ms[p.machine].key;
        let mut to_btop = false;
        let p = self.panes.get_mut(&id).unwrap();
        for e in events {
            match e {
                Event::Text(t) => p.buf.push_str(t),
                Event::Key { key: egui::Key::Backspace, pressed: true, modifiers, .. } if !modifiers.ctrl && !modifiers.command => {
                    p.buf.pop();
                }
                Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. } if !modifiers.ctrl && !modifiers.command && !modifiers.shift => {
                    let c = p.buf.trim().to_string();
                    let mut l = kinds::prompt_for(machine, p.agent);
                    l.push((p.buf.clone(), FG()));
                    p.lines.push(l);
                    p.buf.clear();
                    if let Some(a) = p.agent {
                        if !c.is_empty() {
                            p.lines.push(vec![(format!("(mockup) {} would answer here.", crate::model::agent(a).1), ANSI()[8])]);
                            p.lines.push(vec![]);
                        }
                        continue;
                    }
                    if let Some(a) = crate::model::AGENTS.iter().find(|a| a.0 == c) {
                        p.agent = Some(a.0);
                        kinds::agent_lines(&mut p.lines, machine, a.1, a.2, a.3, a.4, false);
                        continue;
                    }
                    match c.as_str() {
                        "" => {}
                        "clear" => p.lines.clear(),
                        "ls" => p.lines.push(vec![("configs/".into(), ANSI()[4]), ("  ".into(), FG()), ("src/".into(), ANSI()[4]), ("  pyproject.toml".into(), FG())]),
                        "btop" => to_btop = true,
                        _ => p.lines.push(vec![(format!("zsh: command not found: {c}"), ANSI()[1])]),
                    }
                }
                _ => {}
            }
        }
        if to_btop {
            // like the mockup: `btop` in a terminal turns the pane into btop
            let p = self.panes.get_mut(&id).unwrap();
            p.morph_to = Some(Kind::Btop);
            p.body.set(0.0, now, T_FAST());
            self.anim_started = true;
        }
    }

    /// One line of state for the self-test.
    pub fn debug_state(&self, agents: bool) -> String {
        let mut out = format!("view={} mfocus={} focus={} ", if agents { "agents" } else { "panes" }, self.mfocus, self.focus);
        for (i, s) in self.secs.iter().enumerate() {
            if self.visible_sec(i) || (!self.sess && !s.ws) {
                let name = if s.ws { WTABS[i - self.ws0] } else { self.ms[s.machine].key };
                out.push_str(&format!("[{}:{} z={:?}] ", name, tree_str(&s.root, &self.panes), s.zoom));
            }
        }
        if let Some(p) = self.panes.get(&self.focus)
            && p.kind == Kind::Term
        {
            out.push_str(&format!("term_last={:?}", p.lines.last().map(|l| l.iter().map(|x| x.0.clone()).collect::<String>())));
        }
        out
    }


    // ---------------- machine bar ----------------
    /// The machine bar at `S.mbar` (MBR-01..07, 11): left/right columns of 60×64 items, or a
    /// 42 px row of 34 px items at the top or bottom; hidden when off.
    pub fn mbar(&mut self, ui: &Ui, p: &Painter, screen: Rect, now: f64, live: bool) {
        let pos = crate::settings::get("mbar");
        if pos == "off" {
            self.mbar_rects.clear();
            return;
        }
        let vert = pos != "top" && pos != "bottom";
        let n = self.ms.len();
        let mut rects: Vec<Rect> = vec![];
        let mut seps: Vec<[Pos2; 2]> = vec![];
        let views_top = 46.0;
        if vert {
            let x = if pos == "right" { screen.right() - 10.0 - 68.0 + 4.0 } else { 14.0 };
            for k in 0..=n {
                let (y, hh) = mbar_item(k);
                rects.push(Rect::from_min_size(pos2(x, y), vec2(60.0, hh)));
            }
            let (y0, h0) = mbar_item(0);
            seps.push([pos2(x + 10.0, y0 + h0 + 5.0), pos2(x + 50.0, y0 + h0 + 5.0)]);
            rects.push(Rect::from_min_size(pos2(x, screen.bottom() - 10.0 - 4.0 - 40.0), vec2(60.0, 40.0)));
        } else {
            let y = if pos == "top" { views_top + 4.0 } else { screen.bottom() - 10.0 - 42.0 + 4.0 };
            let mut x = 14.0;
            for k in 0..=n {
                let w = if k == 0 {
                    12.0 + 18.0 + 7.0 + p.layout_no_wrap("All".into(), f(12.5), FG()).size().x + 12.0
                } else {
                    let m = &self.ms[k - 1];
                    12.0 + 18.0 + 7.0 + p.layout_no_wrap(m.key.into(), f(12.5), FG()).size().x + 7.0 + p.layout_no_wrap(m.short(), mono(10.5), FG()).size().x + 7.0 + 6.0 + 12.0
                };
                rects.push(Rect::from_min_size(pos2(x, y), vec2(w, 34.0)));
                x += w + 2.0;
                if k == 0 {
                    seps.push([pos2(x + 3.0, y + 8.0), pos2(x + 3.0, y + 26.0)]);
                    x += 8.0;
                }
            }
            rects.push(Rect::from_min_size(pos2(screen.right() - 14.0 - 34.0, y), vec2(34.0, 34.0)));
        }
        // thumb: slides on a focus change, follows layout changes (resize, position) at once
        let tr = rects[self.mfocus.min(n)];
        let tv = [tr.left(), tr.top(), tr.width(), tr.height()];
        let go = std::mem::take(&mut self.mt_go);
        for (t, v) in self.mt.iter_mut().zip(tv) {
            if go {
                t.set(v, now, T_FAST());
            } else if !t.active(now) && (t.get(now) - v).abs() > 0.01 {
                t.snap(v);
            }
        }
        let thumb = Rect::from_min_size(pos2(self.mt[0].get(now), self.mt[1].get(now)), vec2(self.mt[2].get(now), self.mt[3].get(now)));
        let mut out = vec![Shape::Rect(RectShape::filled(thumb, 10.0, mix(PANE(), BG(), 0.2)))];
        let (hover, pressed) = ui.ctx().input(|i| (i.pointer.hover_pos(), if i.pointer.primary_pressed() { i.pointer.interact_pos() } else { None }));
        let mut clicked = None;
        for s in &seps {
            out.push(Shape::line_segment(*s, Stroke::new(1.0, LINE())));
        }
        for (k, r) in rects.iter().enumerate() {
            let r = *r;
            let add = k == n + 1;
            let on = self.mfocus == k && !add;
            let hov = hover.is_some_and(|q| r.contains(q));
            let col = if on || hov { FG() } else { MUTE() };
            let tipk = |i: usize| crate::keys::show(&format!("⌃{}", i + 1));
            if add {
                icon_plus(&mut out, r.center(), col, 5.5);
                if live {
                    crate::tip::tip(hover, r, "Add a machine");
                }
            } else if k == 0 {
                if vert {
                    icon_grid(&mut out, pos2(r.center().x, r.top() + 24.0), col);
                    txt(&mut out, p, pos2(r.center().x, r.top() + 41.0), Align2::CENTER_CENTER, "All", f(10.5), col);
                } else {
                    icon_grid(&mut out, pos2(r.left() + 21.0, r.center().y), col);
                    txt(&mut out, p, pos2(r.left() + 37.0, r.center().y), Align2::LEFT_CENTER, "All", f(12.5), col);
                }
                if live {
                    crate::tip::tip(hover, r, &format!("All machines|{}", tipk(0)));
                }
            } else {
                let m = &self.ms[k - 1];
                if vert {
                    icon_machine(&mut out, m.icon, pos2(r.center().x, r.top() + 17.0), col);
                    out.push(Shape::circle_filled(pos2(r.right() - 11.0, r.top() + 12.0), 3.0, OK()));
                    let nm = txt_clip(p, m.key, f(10.5), col, 54.0, 1, None);
                    let nw = nm.size().x;
                    out.push(Shape::galley(pos2(r.center().x - nw / 2.0, r.top() + 29.0), nm, col));
                    txt(&mut out, p, pos2(r.center().x, r.top() + 51.0), Align2::CENTER_CENTER, &m.short(), mono(10.5), MUTE());
                } else {
                    icon_machine(&mut out, m.icon, pos2(r.left() + 21.0, r.center().y), col);
                    let nr = txt(&mut out, p, pos2(r.left() + 37.0, r.center().y), Align2::LEFT_CENTER, m.key, f(12.5), col);
                    let vr = txt(&mut out, p, pos2(nr.right() + 7.0, r.center().y), Align2::LEFT_CENTER, &m.short(), mono(10.5), MUTE());
                    out.push(Shape::circle_filled(pos2(vr.right() + 10.0, r.center().y), 3.0, OK()));
                }
                if live {
                    crate::tip::tip(hover, r, &format!("{} · {} · {}|{}", m.key, m.sub, model::rtt(m.key), tipk(k)));
                }
            }
            // actions on pointerdown (GEN-06)
            if live && pressed.is_some_and(|q| r.contains(q)) {
                if add {
                    self.menu_req = Some(MenuReq::MbarAdd(r));
                } else {
                    clicked = Some(k);
                }
            }
        }
        p.extend(out);
        self.mbar_rects = rects;
        if let Some(k) = clicked
            && k != self.mfocus
        {
            self.focus_machine(k, now);
        }
    }

    // ---------------- the view ----------------
    /// Once per frame, before `ui` / `ui_session`.
    pub fn begin_frame(&mut self) {
        self.prev_rects = std::mem::take(&mut self.rects);
        self.cursor_moving = false;
        self.sec_clip.clear();
        self.divs.clear();
        self.targets = Targets::default();
    }

    /// Pointer hover and press position, minus anything under a floating rect (quick look).
    fn pointer(&self, ui: &Ui) -> (Option<Pos2>, Option<Pos2>) {
        let ctx = ui.ctx();
        let hover = ctx.input(|i| i.pointer.hover_pos());
        let pressed = ctx.input(|i| if i.pointer.primary_pressed() { i.pointer.interact_pos() } else { None });
        let ok = |q: Option<Pos2>| q.filter(|q| !self.block.is_some_and(|b| b.contains(*q)));
        (ok(hover), ok(pressed))
    }

    pub fn ui(&mut self, ui: &Ui, p: &Painter, area: Rect, now: f64, live: bool, series: &Series) {
        // sections side by side; hidden ones shrink to flex 0 and give back their 10 px gap
        let add_w = 36.0;
        let ns = self.ws0;
        let gaps: f32 = self.secs[..ns].iter().map(|s| 10.0 * s.vis.get(now).clamp(0.0, 1.0)).sum();
        let avail = (area.width() - add_w - gaps).max(0.0);
        let effs: Vec<f32> = self.secs[..ns].iter().map(|s| s.grow * s.vis.get(now).max(1e-4)).collect();
        let denom = effs.iter().sum::<f32>().max(1.0);
        // NAR-02: on a narrow window each section is at least 86 % of the window wide and the
        // row scrolls sideways (wheel or trackpad)
        let screen_w = ui.ctx().content_rect().width();
        let narrow = screen_w <= 760.0;
        let mut x = area.left() - if narrow { self.hscroll } else { 0.0 };
        let mut sec_rects = vec![];
        for (i, s) in self.secs[..ns].iter().enumerate() {
            let mut w = avail * effs[i] / denom;
            if narrow {
                w = w.max(screen_w * 0.86 * s.vis.get(now).clamp(0.0, 1.0));
            }
            sec_rects.push(Rect::from_min_max(pos2(x, area.top()), pos2(x + w, area.bottom())));
            x += w + 10.0 * s.vis.get(now).clamp(0.0, 1.0);
        }
        if narrow {
            let total = x + self.hscroll - area.left();
            let max_hs = (total - (area.width() - add_w)).max(0.0);
            if live && ui.ctx().input(|i| i.pointer.hover_pos()).is_some_and(|q| area.contains(q)) {
                let d = ui.ctx().input(|i| i.smooth_scroll_delta);
                // horizontal wheel, or a vertical wheel over the section headers
                let over_head = ui.ctx().input(|i| i.pointer.hover_pos()).is_some_and(|q| q.y < area.top() + AREA_TOP);
                self.hscroll -= d.x + if over_head { d.y } else { 0.0 };
            }
            self.hscroll = self.hscroll.clamp(0.0, max_hs);
        } else {
            self.hscroll = 0.0;
        }
        // the dashed "add section" column
        let addr = Rect::from_min_max(pos2(area.right() - add_w, area.top() + AREA_TOP), area.max);
        let (hover, pressed) = self.pointer(ui);
        // SEC-08: hover h6 and fg, tooltip, opens the machine menu on pointerdown
        let add_hv = live && hover.is_some_and(|q| addr.contains(q));
        if add_hv {
            p.add(RectShape::filled(addr, 12.0, h(6.0)));
        }
        dashed_rect(p, addr, alpha(LINE(), 1.0));
        let mut o = vec![];
        icon_plus(&mut o, addr.center(), if add_hv { FG() } else { MUTE() }, 5.5);
        p.extend(o);
        self.addsec_rect = addr;
        if live {
            crate::tip::tip(hover, addr, "Add a machine section");
            if pressed.is_some_and(|q| addr.contains(q)) {
                self.menu_req = Some(MenuReq::AddSec(addr));
            }
        }

        let mut actions: Vec<Action> = vec![];

        for si in 0..ns {
            let sr = sec_rects[si];
            let s_op = self.secs[si].op.get(now).clamp(0.0, 1.0);
            if s_op < 0.002 || sr.width() < 1.0 {
                continue;
            }
            let mut clip = sr.expand2(vec2(2.0, 0.0)).intersect(p.clip_rect());
            if narrow {
                clip = clip.intersect(Rect::from_min_max(pos2(area.left() - 2.0, area.top()), pos2(area.right() - add_w - 4.0, area.bottom() + 2.0)));
            }
            self.sec_clip.insert(si, clip);
            let sp = p.with_clip_rect(clip);
            let mut sp = sp;
            sp.multiply_opacity(s_op);
            let slive = live && self.visible_sec(si) && s_op > 0.5;
            // header
            let m_idx = self.secs[si].machine;
            let hy = sr.top() + AREA_TOP / 2.0;
            let mut out = vec![];
            let chip_x = sr.left() + 4.0;
            let m = &self.ms[m_idx];
            icon_machine(&mut out, m.icon, pos2(chip_x + 16.0, hy), FG());
            let nr = txt(&mut out, &sp, pos2(chip_x + 32.0, hy), Align2::LEFT_CENTER, m.key, fm(13.0), FG());
            out.push(Shape::circle_filled(pos2(nr.right() + 11.5, hy), 6.5, alpha(OK(), 0.18)));
            out.push(Shape::circle_filled(pos2(nr.right() + 11.5, hy), 3.5, OK()));
            icon_chev(&mut out, pos2(nr.right() + 29.0, hy), MUTE());
            let chip = Rect::from_min_max(pos2(chip_x, hy - 14.0), pos2(nr.right() + 39.0, hy + 14.0));
            if hover.is_some_and(|q| chip.contains(q)) || self.chip_open == Some(si) {
                sp.add(RectShape::filled(chip, 8.0, h(6.0)));
            }
            txt(&mut out, &sp, pos2(chip.right() + 8.0, hy), Align2::LEFT_CENTER, &m.head(), mono(12.0), MUTE());
            sp.extend(out);
            if slive && pressed.is_some_and(|q| chip.contains(q)) {
                self.menu_req = Some(MenuReq::Chip(si, chip));
            }
            // SEC-04: "+" and "×" appear on section hover (opacity over 90 ms)
            let sec_hv = slive && hover.is_some_and(|q| sr.contains(q));
            let acts_a = ui.ctx().animate_bool_with_time(Id::new(("sec-acts", si)), sec_hv, 0.09);
            if acts_a > 0.0 {
                let xr = Rect::from_center_size(pos2(sr.right() - 4.0 - 13.0, hy), vec2(26.0, 26.0));
                let pr = xr.translate(vec2(-28.0, 0.0));
                let mut ao = vec![];
                for (r, plus) in [(pr, true), (xr, false)] {
                    let hv = hover.is_some_and(|q| r.contains(q));
                    if hv {
                        ao.push(Shape::Rect(RectShape::filled(r, 7.0, h(8.0))));
                    }
                    let col = if hv { FG() } else { MUTE() };
                    if plus {
                        icon_plus(&mut ao, r.center(), col, 5.0);
                    } else {
                        icon_x(&mut ao, r.center(), col, 3.8);
                    }
                }
                let mut ap = sp.clone();
                ap.multiply_opacity(acts_a);
                ap.extend(ao);
                if sec_hv {
                    if self.targets.sec_add.is_none() {
                        self.targets.sec_add = Some(pr.center());
                    }
                    crate::tip::tip(hover, pr, &format!("Add pane|{}", crate::keys::show("⌘D")));
                    crate::tip::tip(hover, xr, "Close section");
                    if pressed.is_some_and(|q| pr.contains(q)) {
                        let mut v = vec![];
                        leaves(&self.secs[si].root, &mut v);
                        if let Some(&first) = v.iter().find(|p| self.panes.get(p).is_some_and(|q| q.closing.is_none())) {
                            self.split(first, true, Kind::Term, now);
                        }
                    } else if pressed.is_some_and(|q| xr.contains(q)) {
                        self.close_section(si, now);
                    }
                }
            }
            // tree
            let ar = Rect::from_min_max(pos2(sr.left(), sr.top() + AREA_TOP), sr.max);
            self.draw_tree(ui, &sp, si, ar, now, slive, hover, pressed, series, &mut actions);
        }
        self.finish(ui, p, now, live, actions);
        self.draw_ring(p, now, false);
    }

    /// The focus ring (PAN-07..09): one 1.5 px overlay stroke that follows the focused pane.
    /// Glide follows exponentially (tau = focus / 2.4); Draw jumps and draws its stroke on over
    /// `draw`; Fade jumps and fades in over `focus`; Instant jumps.
    fn draw_ring(&mut self, p: &Painter, now: f64, session: bool) {
        let f = self.focus;
        let on_view = self.sec_of(f).is_some_and(|si| self.secs[si].ws == session && self.visible_sec(si));
        if !on_view {
            if self.sess == session {
                self.ring_jump = true;
            }
            return;
        }
        let Some(target) = self.rects.get(&f).copied() else { return };
        let closing = self.panes.get(&f).is_none_or(|q| q.closing.is_some());
        let show = !self.ring_hidden && !closing;
        if (self.ring_vis.to > 0.5) != show {
            self.ring_vis.set(if show { 1.0 } else { 0.0 }, now, T_FOCUS());
            if !show {
                self.ring_jump = true;
            }
        }
        let vis = self.ring_vis.get(now).clamp(0.0, 1.0);
        let mode = crate::settings::get("focus");
        if f != self.ring_id {
            self.ring_id = f;
            self.ring_t0 = now;
        }
        let cur = match self.ring {
            Some(r) if !self.ring_jump && mode == "glide" => {
                let tau = (T_FOCUS() / 2.4).max(1e-6) as f32;
                let k = 1.0 - (-self.dt / tau).exp();
                let nr = lerp_rect(r, target, k.clamp(0.0, 1.0));
                if (nr.min - target.min).length() + (nr.max - target.max).length() < 0.3 { target } else { nr }
            }
            _ => target,
        };
        if self.ring_jump {
            self.ring_t0 = now;
        }
        self.ring_jump = false;
        self.ring = Some(cur);
        self.ring_anim = cur != target || (mode == "draw" && now - self.ring_t0 < dur("draw")) || (mode == "fade" && now - self.ring_t0 < T_FOCUS());
        if vis <= 0.001 {
            return;
        }
        let col = FOCUS();
        let since = now - self.ring_t0;
        let clipped;
        let p = match self.sec_of(f).and_then(|si| self.sec_clip.get(&si)) {
            Some(c) if !session => {
                clipped = p.with_clip_rect(c.expand(1.0));
                &clipped
            }
            _ => p,
        };
        match mode.as_str() {
            "draw" => {
                let k = ease((since / dur("draw").max(1e-6)) as f32).clamp(0.0, 1.0);
                let pts = rrect_path(cur.shrink(0.75), 12.0);
                let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
                let mut left = total * k;
                let mut out = vec![pts[0]];
                for w in pts.windows(2) {
                    let d = w[0].distance(w[1]);
                    if left >= d {
                        out.push(w[1]);
                        left -= d;
                    } else {
                        out.push(w[0] + (w[1] - w[0]) * (left / d.max(1e-6)));
                        break;
                    }
                }
                if out.len() >= 2 {
                    p.add(Shape::line(out, Stroke::new(1.5, alpha(col, vis))));
                }
            }
            m => {
                let a = if m == "fade" { ((since / T_FOCUS().max(1e-6)) as f32).clamp(0.0, 1.0) } else { 1.0 };
                p.add(RectShape::stroke(cur, 12.0, Stroke::new(1.5, alpha(col, vis * a)), StrokeKind::Inside));
            }
        }
    }

    /// The session view (`#vSession`): the `.wbar` tabs bar and the current tab's split tree.
    /// `view` is the whole view box; the tree area is inset 38 / 10 / 10 / 10 like `.wstage`.
    pub fn ui_session(&mut self, ui: &Ui, p: &Painter, view: Rect, now: f64, live: bool, series: &Series) -> bool {
        let (hover, pressed) = self.pointer(ui);
        let mut actions: Vec<Action> = vec![];
        // wbar: back button, then the tabs
        let mut out = vec![];
        let y = view.top() + 19.0;
        let back = Rect::from_center_size(pos2(view.left() + 12.0 + 14.0, y), vec2(28.0, 28.0));
        let hb = hover.is_some_and(|q| back.contains(q));
        if hb {
            out.push(Shape::Rect(RectShape::filled(back, 8.0, h(8.0))));
        }
        icon_chev_left(&mut out, back.center(), if hb { FG() } else { MUTE() });
        let mut x = back.right() + 4.0;
        let mut tab_rects = vec![];
        for (i, name) in WTABS.iter().enumerate() {
            let g = p.layout_no_wrap(name.to_string(), fm(13.0), FG());
            let w = 11.0 + 14.0 + 7.0 + g.size().x + 11.0;
            let r = Rect::from_min_size(pos2(x, y - 14.0), vec2(w, 28.0));
            let on = i == self.wcur;
            let hv = hover.is_some_and(|q| r.contains(q));
            if on {
                out.push(Shape::Rect(RectShape::filled(r, 8.0, h(11.0))));
            } else if hv {
                out.push(Shape::Rect(RectShape::filled(r, 8.0, h(8.0))));
            }
            let col = if on || hv { FG() } else { MUTE() };
            let ic = pos2(r.left() + 11.0 + 7.0, y);
            match i {
                0 => icon_pulse(&mut out, ic, col),
                1 => icon_grid_s(&mut out, ic, col),
                _ => icon_list(&mut out, ic, col),
            }
            let g = p.layout_no_wrap(name.to_string(), fm(13.0), col);
            let gh = g.size().y;
            out.push(Shape::galley(pos2(r.left() + 32.0, y - gh / 2.0), g, col));
            tab_rects.push(r);
            x = r.right() + 4.0;
        }
        p.extend(out);
        let mut back_clicked = false;
        if live {
            back_clicked = ui.interact(back, Id::new("wback"), Sense::click()).is_pointer_button_down_on() && pressed.is_some();
            for (i, r) in tab_rects.iter().enumerate() {
                if ui.interact(*r, Id::new(("wtab", i)), Sense::click()).is_pointer_button_down_on() && pressed.is_some() {
                    self.go_tab(i, now);
                }
            }
        }
        let stage = Rect::from_min_max(pos2(view.left() + 10.0, view.top() + 38.0), pos2(view.right() - 10.0, view.bottom() - 10.0));
        // tab slide: old area out by -20 px * dir and fading, new one in from +20 px (`tab` 140)
        let (k, e, d) = match self.wslide {
            Some((_, t0, d)) => {
                let k = (((now - t0) / T_TAB()) as f32).clamp(0.0, 1.0);
                (k, ease(k), d)
            }
            None => (1.0, 1.0, 0.0),
        };
        if let Some((old, _, _)) = self.wslide {
            let mut sp = p.with_clip_rect(stage.expand(4.0).intersect(p.clip_rect()));
            sp.multiply_opacity(1.0 - k);
            let ar = stage.translate(vec2(-20.0 * d * e, 0.0));
            self.draw_tree(ui, &sp, self.ws0 + old, ar, now, false, None, None, series, &mut actions);
        }
        let mut sp = p.with_clip_rect(stage.expand(4.0).intersect(p.clip_rect()));
        sp.multiply_opacity(k);
        let ar = stage.translate(vec2(20.0 * d * (1.0 - e), 0.0));
        self.draw_tree(ui, &sp, self.ws0 + self.wcur, ar, now, live, hover, pressed, series, &mut actions);
        self.finish(ui, p, now, live, actions);
        self.draw_ring(p, now, true);
        back_clicked
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tree(&mut self, ui: &Ui, sp: &Painter, si: usize, ar: Rect, now: f64, slive: bool, hover: Option<Pos2>, pressed: Option<Pos2>, series: &Series, actions: &mut Vec<Action>) {
        {
            let mut prs = vec![];
            let mut path = vec![];
            let closing: HashMap<Pid, f64> = self.panes.values().filter_map(|p| p.closing.map(|t| (p.id, t))).collect();
            layout(&self.secs[si].root, ar, now, &closing, &mut path, si, &mut prs, &mut self.divs);
            let a_op = self.secs[si].area.get(now);
            let (zoom, zt, zf) = (self.secs[si].zoom, self.secs[si].zt.get(now), self.secs[si].zf.get(now).clamp(0.0, 1.0));
            // zoomed pane last so it draws on top
            prs.sort_by_key(|(id, _)| Some(*id) == zoom);
            for (id, r) in prs {
                let r = if Some(id) == zoom { lerp_rect(r, ar, zt) } else { r };
                self.rects.insert(id, r);
                let other_fade = if zoom.is_some() && Some(id) != zoom { 1.0 - zf } else { 1.0 };
                let on_top = zoom.is_none() || Some(id) == zoom;
                let plive = slive && on_top;
                self.draw_pane(ui, sp, id, r, a_op * other_fade, now, plive, hover, pressed, series, actions);
            }
        }
    }

    /// The quick-look Chart (Ctrl+Y): one free-floating pane, drawn by the caller's painter.
    pub fn ui_float(&mut self, ui: &Ui, p: &Painter, r: Rect, now: f64, live: bool, series: &Series) {
        let ctx = ui.ctx();
        let hover = ctx.input(|i| i.pointer.hover_pos());
        let mut actions = vec![];
        let id = self.ql;
        self.draw_pane(ui, p, id, r, 1.0, now, live, hover, None, series, &mut actions);
        for a in actions {
            if matches!(a, Action::Select(..) | Action::RunsSel(..) | Action::Answer(_)) {
                self.run_action(a, now);
            }
        }
    }

    fn finish(&mut self, ui: &Ui, p: &Painter, now: f64, live: bool, actions: Vec<Action>) {
        let ctx = ui.ctx().clone();
        // dividers: live resize, 2x28 handle on hover
        let mut dv_shapes = vec![];
        for (k, d) in self.divs.iter().enumerate() {
            if !live || d.rect.width() < 1.0 || d.rect.height() < 1.0 || self.secs[d.sec].zoom.is_some() || !self.visible_sec(d.sec) {
                continue;
            }
            let resp = ui.interact(d.rect, Id::new(("div", d.sec, &d.path, d.i)), Sense::drag());
            let active = self.drag.as_ref().is_some_and(|g| g.sec == d.sec && g.path == d.path && g.i == d.i);
            if resp.hovered() || active {
                ctx.set_cursor_icon(if d.row { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
                let hr = if d.row { Rect::from_center_size(d.rect.center(), vec2(2.0, 28.0)) } else { Rect::from_center_size(d.rect.center(), vec2(28.0, 2.0)) };
                dv_shapes.push(Shape::Rect(RectShape::filled(hr, 1.0, LINE())));
            }
            if resp.drag_started() {
                let ptr = resp.interact_pointer_pos().unwrap_or(d.rect.center());
                self.drag = Some(Drag {
                    sec: d.sec,
                    path: d.path.clone(),
                    i: d.i,
                    row: d.row,
                    sa: d.a_px,
                    tot: d.a_px + d.b_px,
                    sum: 0.0,
                    start: if d.row { ptr.x } else { ptr.y },
                });
                let _ = k;
            }
            if resp.drag_stopped() {
                self.drag = None;
            }
        }
        p.extend(dv_shapes);
        if let Some(g) = &mut self.drag {
            if let Some(ptr) = ctx.input(|i| i.pointer.interact_pos()) {
                let cur = if g.row { ptr.x } else { ptr.y };
                let fr = ((g.sa + cur - g.start) / g.tot.max(1.0)).clamp(0.12, 0.88);
                if let Some(Node::Split { kids, .. }) = node_at(&mut self.secs[g.sec].root, &g.path) {
                    if g.sum == 0.0 {
                        g.sum = kids[g.i].grow + kids[g.i + 1].grow;
                    }
                    kids[g.i].grow = fr * g.sum;
                    kids[g.i + 1].grow = (1.0 - fr) * g.sum;
                }
            }
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.drag = None;
            }
        }
        for a in actions {
            self.run_action(a, now);
        }
    }

    fn run_action(&mut self, a: Action, now: f64) {
        match a {
            Action::Focus(id) => self.set_focus(id, now),
            Action::SplitR(id) => {
                self.set_focus(id, now);
                self.split_focused(true, now);
            }
            Action::SplitD(id) => {
                self.set_focus(id, now);
                self.split_focused(false, now);
            }
            Action::Zoom(id) => {
                self.set_focus(id, now);
                self.toggle_zoom(now);
            }
            Action::Close(id) => self.close(id, now),
            Action::Morph(id) => {
                self.set_focus(id, now);
                self.morph(id, now);
            }
            Action::Answer(yes) => {
                if self.ask {
                    self.ask = false;
                    self.notices.push(NoticeReq::Answered(yes));
                }
            }
            Action::RunsSel(id, row) => {
                let cth = self.panes.get(&id).is_some_and(|p| self.ms[p.machine].key == "cthulhu");
                if let Some(p) = self.panes.get_mut(&id) {
                    p.sel_row = Some(row);
                }
                if cth {
                    let (a, seed) = Self::arm_seed(row);
                    if a != 0 {
                        self.arm = a;
                    }
                    self.seed = seed;
                }
                self.chart_changed = true;
            }
            Action::Select(arm, seed) => {
                if arm != 0 {
                    self.arm = arm;
                }
                self.seed = seed;
                self.chart_changed = true;
            }
        }
    }

    /// A popover above the panes (State S ask, "Pick a run" menu): its own Foreground layer.
    fn popover(ctx: &egui::Context, id: Pid, r: Rect, shapes: Vec<Shape>) {
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new(("pop", id))));
        p.add(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(70) }.as_shape(r, 10));
        p.add(RectShape::new(r, 10.0, SIDE(), Stroke::new(1.0, LINE()), StrokeKind::Inside));
        p.extend(shapes);
    }

    /// One pane body at size class `cls` (S/M/L or tiny). With `live` false it only paints
    /// (the outgoing side of a class crossfade).
    #[allow(clippy::too_many_arguments)]
    fn paint_body(&mut self, ui: &Ui, sp: &Painter, pane: &mut Pane, r: Rect, body: Rect, cls: u8, live: bool, hover: Option<Pos2>, pressed: Option<Pos2>, series: &Series, actions: &mut Vec<Action>, now: f64, foc: f32) -> Vec<Shape> {
        let _ = now;
        let ctx = ui.ctx().clone();
        let id = pane.id;
        let mut bs: Vec<Shape> = vec![];
        let tiny = cls == sized::TINY;
        let hv = if live { hover } else { None };
        let m = &self.ms[pane.machine];
        // run panes: resolve the run first (PANES.md §2)
        let mut run: Option<(usize, usize)> = None;
        if is_run_kind(pane.kind) {
            match self.link_for(pane) {
                Link::NoRuns(mm) => {
                    sized::empty(&mut bs, sp, body, &format!("No runs on {}", self.ms[mm].key), None, hv);
                    return bs;
                }
                Link::Pick(mm) => {
                    let ar = sized::empty(&mut bs, sp, body, &format!("Not linked to a run on {}", self.ms[mm].key), Some("Pick a run ▾"), hv);
                    if let Some(ar) = ar
                        && live
                    {
                        self.targets.pick = Some(ar.center());
                        let names = model::run_names(self.ms[mm].key);
                        if pressed.is_some_and(|q| ar.contains(q)) {
                            pane.pop = !pane.pop;
                        } else if pane.pop {
                            let mut ps = vec![];
                            let (pr, rows) = sized::pick_menu(&mut ps, sp, ar, &names, hover, ctx.content_rect());
                            Self::popover(&ctx, id, pr, ps);
                            if let Some(q) = pressed {
                                if let Some(i) = rows.iter().position(|x| x.contains(q)) {
                                    pane.pin = Some((mm, i));
                                    pane.pop = false;
                                    self.notices.push(NoticeReq::Note(format!("Pinned to {}", names[i]), Some("pane.pin_run".into()), Some("chart")));
                                } else if !pr.contains(q) {
                                    pane.pop = false;
                                }
                            }
                        }
                    }
                    return bs;
                }
                Link::Run(mm, row, _) => {
                    if self.ms[mm].key != "cthulhu" {
                        let name = model::run_name(self.ms[mm].key, row);
                        sized::empty(&mut bs, sp, body, &format!("{name}: no series in this prototype"), None, hv);
                        return bs;
                    }
                    run = Some(Self::arm_seed(row));
                }
            }
        }
        match pane.kind {
            Kind::Health => {
                let h0 = &m.m[0];
                match cls {
                    sized::TINY => sized::tiny_body(&mut bs, sp, body, &format!("{}{}", h0.v, if h0.unit == "%" { "%" } else { "" }), h0.name),
                    sized::S => sized::health_s(&mut bs, sp, body, m),
                    sized::L => sized::health_l(&mut bs, sp, body, m),
                    _ => kinds::health(&mut bs, sp, body, m),
                }
            }
            Kind::Btop => {
                if tiny {
                    sized::tiny_body(&mut bs, sp, body, &format!("{}%", m.m[0].v), "cpu");
                } else {
                    kinds::btop(&mut bs, sp, body, m, &pane.net, cls);
                }
            }
            Kind::Term => {
                let cr = kinds::term(&mut bs, sp, body, &pane.lines, &pane.buf, m.key, pane.agent, foc, false);
                // CUR-02..06: the cursor is an overlay that follows its cell. Smooth: lead and
                // tail chase the target (tau 26 ms × mult); Trail: the tail lags (95 ms) and the
                // box is drawn at .75 while moving; Off or motion Off: it jumps.
                let mode = crate::settings::get("tcursor");
                let mult = (T_FOCUS() / 120.0) as f32;
                let target = cr.min;
                let (mut lead, mut tail) = match pane.tc {
                    Some(v) if !pane.tc_jump && mode != "off" && mult > 0.0 => v,
                    _ => (target, target),
                };
                pane.tc_jump = false;
                if live || foc < 1.0 {
                    let dt = self.dt.max(1e-4);
                    let kl = 1.0 - (-dt / (0.026 * mult).max(1e-4)).exp();
                    let kt = 1.0 - (-dt / (if mode == "trail" { 0.095 } else { 0.026 } * mult).max(1e-4)).exp();
                    lead += (target - lead) * kl;
                    tail += (target - tail) * kt;
                    if (lead - target).length() < 0.2 && (tail - target).length() < 0.2 {
                        lead = target;
                        tail = target;
                    }
                }
                pane.tc = Some((lead, tail));
                let sz = cr.size();
                let bx = Rect::from_min_size(lead, sz).union(Rect::from_min_size(tail, sz));
                let moving = lead != target || tail != target;
                if moving {
                    self.cursor_moving = true;
                }
                let op = if mode == "trail" { if moving { 0.75 } else { 0.92 } } else { 1.0 };
                kinds::cursor_shapes(&mut bs, bx, foc, op);
            }
            Kind::Batch => {
                if tiny {
                    let st = chart::stats(series, 1);
                    sized::tiny_body(&mut bs, sp, body, &chart::f3(st.m), "carry2x vs control");
                } else {
                    let out = sized::batch(&mut bs, sp, body, series, cls, hv);
                    if live && out.first_dot.is_some() {
                        self.batch_dot = out.first_dot;
                    }
                    if let Some((at, t)) = out.hover_tip {
                        let g = sp.layout_no_wrap(t, mono(11.5), FG());
                        let tr = Rect::from_min_size(pos2(at.x - g.size().x / 2.0 - 8.0, at.y - 34.0), g.size() + vec2(16.0, 10.0));
                        bs.push(Shape::Rect(RectShape::new(tr, 6.0, SIDE(), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                        bs.push(Shape::galley(tr.min + vec2(8.0, 5.0), g, FG()));
                    }
                }
            }
            Kind::State => match cls {
                sized::TINY => {
                    let st = chart::stats(series, 1);
                    sized::tiny_body(&mut bs, sp, body, &chart::f3(st.m), if self.ask { "Needs you" } else { "carry2x ahead" });
                }
                sized::S => {
                    let chip = sized::state_s(&mut bs, sp, body, series, self.ask, hv);
                    if !self.ask {
                        pane.pop = false;
                    }
                    if let Some(cr) = chip
                        && live
                    {
                        if pressed.is_some_and(|q| cr.contains(q)) {
                            pane.pop = !pane.pop;
                        } else if pane.pop {
                            let mut ps = vec![];
                            let (pr, cb, sb) = sized::ask_pop(&mut ps, sp, cr, hover, ctx.content_rect());
                            Self::popover(&ctx, id, pr, ps);
                            if let Some(q) = pressed {
                                if cb.contains(q) {
                                    actions.push(Action::Answer(true));
                                    pane.pop = false;
                                } else if sb.contains(q) {
                                    actions.push(Action::Answer(false));
                                    pane.pop = false;
                                } else if !pr.contains(q) {
                                    pane.pop = false;
                                }
                            }
                        }
                    }
                }
                _ => {
                    let big = cls == sized::L;
                    if let Some((cb, sb)) = kinds::state(&mut bs, sp, body, series, self.ask, hv, big)
                        && live
                    {
                        // pointer-down, like the mockup's buttons
                        if pressed.is_some_and(|q| cb.contains(q)) {
                            actions.push(Action::Answer(true));
                        }
                        if pressed.is_some_and(|q| sb.contains(q)) {
                            actions.push(Action::Answer(false));
                        }
                        if self.targets.ask.is_none() {
                            self.targets.ask = Some(cb.center());
                        }
                    }
                    if big {
                        let tr = Rect::from_min_max(pos2(body.left() + 20.0, body.top() + 12.0 + 190.0 + 16.0), body.max - vec2(20.0, 12.0));
                        sized::state_timeline(&mut bs, sp, tr, self.ask, self.ask_state_text);
                    }
                }
            },
            Kind::Runs => {
                let rows = model::machine_runs(m.key, series);
                let ws = id == self.ql || self.sec_of(id).is_some_and(|si| self.secs[si].ws);
                let sel_row = if ws { Some(self.arm * chart::SEEDS + self.seed) } else { pane.sel_row };
                let sel = match sel_row {
                    Some(i) if m.key == "cthulhu" => Self::arm_seed(i),
                    _ => (usize::MAX, usize::MAX),
                };
                if tiny {
                    let n = rows.iter().filter(|r| r.running).count();
                    sized::tiny_body(&mut bs, sp, body, &format!("{}", rows.len()), &format!("{n} running"));
                    return bs;
                }
                let items = (cls == sized::L).then(|| sized::runs_l_items(&rows, series, pane.sort));
                let list_top = if items.is_some() { body.top() + 32.0 } else { body.top() };
                let content_h = match &items {
                    Some(it) => sized::runs_l_y(it, it.items.len()) + 12.0,
                    None => rows.len() as f32 * kinds::RUN_ROW + 10.0,
                };
                let view_h = body.bottom() - list_top;
                let max_scroll = (content_h - view_h).max(0.0);
                if live && hover.is_some_and(|q| body.contains(q)) {
                    let wheel = ctx.input(|i| i.smooth_scroll_delta.y);
                    pane.scroll = (pane.scroll - wheel).clamp(0.0, max_scroll);
                }
                // L: the selected row stays in view (after a sort or a new selection)
                if let (Some(it), Some(sr)) = (&items, sel_row)
                    && live
                    && pane.sel_seen != Some((sr, pane.sort))
                {
                    pane.sel_seen = Some((sr, pane.sort));
                    if let Some(k) = it.items.iter().position(|x| *x == Some(sr)) {
                        let y = sized::runs_l_y(it, k);
                        if y < pane.scroll {
                            pane.scroll = (y - sized::L_HEAD).max(0.0);
                        } else if y + sized::L_ROW > pane.scroll + view_h {
                            pane.scroll = y + sized::L_ROW - view_h + 6.0;
                        }
                    }
                }
                pane.scroll = pane.scroll.clamp(0.0, max_scroll);
                let row_rects: Vec<(usize, Rect)> = match &items {
                    Some(it) => it
                        .items
                        .iter()
                        .enumerate()
                        .filter_map(|(k, x)| x.map(|i| (i, Rect::from_min_size(pos2(body.left() + 6.0, list_top - pane.scroll + sized::runs_l_y(it, k)), vec2(body.width() - 12.0, sized::L_ROW)))))
                        .collect(),
                    None => (0..rows.len()).map(|i| (i, kinds::run_row_rect(body, i, pane.scroll))).collect(),
                };
                let clip = Rect::from_min_max(pos2(body.left(), list_top), body.max);
                let mut hov_row = None;
                for (i, rr) in &row_rects {
                    let rr = rr.intersect(clip);
                    if rr.height() <= 0.0 || !live {
                        continue;
                    }
                    if hover.is_some_and(|q| rr.contains(q)) {
                        hov_row = Some(*i);
                    }
                    if pressed.is_some_and(|q| rr.contains(q)) {
                        if ws {
                            let row = &rows[*i];
                            if let Some(a) = row.arm
                                && (a != self.arm || row.seed != self.seed)
                                && (a != 0 || row.seed != self.seed)
                            {
                                actions.push(Action::Select(a, row.seed));
                            }
                        } else if pane.sel_row != Some(*i) {
                            actions.push(Action::RunsSel(id, *i));
                        }
                    }
                }
                match &items {
                    Some(it) => {
                        if live {
                            for (hr, k) in sized::runs_l_header_hits(body) {
                                if pressed.is_some_and(|q| hr.contains(q)) {
                                    pane.sort = if pane.sort.0 != k {
                                        (k, false)
                                    } else if !pane.sort.1 {
                                        (k, true)
                                    } else {
                                        (0, false)
                                    };
                                }
                            }
                        }
                        // rows can't be drawn into the header band
                        let mut rs = vec![];
                        sized::runs_l(&mut rs, sp, body, &rows, series, it, sel, hov_row, pane.scroll, pane.sort, hv);
                        bs.extend(rs);
                    }
                    None if cls == sized::S => sized::runs_s(&mut bs, sp, body, &rows, sel, hov_row, pane.scroll),
                    None => kinds::runs(&mut bs, sp, body, &rows, m.key, sel, hov_row, pane.scroll),
                }
                if self.targets.runs_title.is_none() && m.key == "cthulhu" && live {
                    self.targets.runs_title = Some(pos2(r.left() + 60.0, r.top() + 16.0));
                }
            }
            Kind::Chart => {
                let (a, _seed) = run.unwrap_or((self.arm, self.seed));
                let arm = a.max(1);
                if tiny {
                    let st = chart::stats(series, arm);
                    sized::tiny_body(&mut bs, sp, body, &chart::f3(st.m), &format!("{} vs control", chart::ARMS[arm]));
                    return bs;
                }
                let plot = kinds::plot_rect_c(body, cls);
                if live {
                    let resp = ui.interact(body, Id::new(("chart", id)), Sense::click_and_drag());
                    let before = pane.cview;
                    if resp.dragged() {
                        let d = resp.drag_delta();
                        if d.x != 0.0 {
                            pane.cview.pan_px(d.x as f64, plot.width().max(1.0) as f64);
                        }
                    }
                    if resp.double_clicked() {
                        pane.cview = chart::View::default();
                    }
                    if let Some(hp) = hover
                        && body.contains(hp)
                    {
                        let wheel: f32 = ctx.input(|i| {
                            i.events
                                .iter()
                                .map(|e| match e {
                                    Event::MouseWheel { delta, unit, .. } => {
                                        let k = match unit {
                                            egui::MouseWheelUnit::Line => 40.0,
                                            egui::MouseWheelUnit::Page => 400.0,
                                            _ => 1.0,
                                        };
                                        delta.y * k
                                    }
                                    _ => 0.0,
                                })
                                .sum()
                        });
                        if wheel != 0.0 {
                            let frac = ((hp.x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0) as f64;
                            pane.cview.zoom_about((-wheel as f64 * 0.003).exp(), frac);
                        }
                    }
                    if pane.cview != before {
                        self.chart_changed = true;
                    }
                    if self.targets.chart.is_none() {
                        self.targets.chart = Some(plot.center());
                    }
                }
                // CHT-08: hovering sets the shared step; each chart's cursor eases toward it
                if live
                    && let Some(hp) = hover
                    && hp.x >= plot.left()
                    && hp.x <= plot.right()
                    && hp.y >= plot.top() - kinds::PLOT_T
                    && hp.y <= plot.bottom() + kinds::PLOT_B
                {
                    let fx = ((hp.x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0) as f64;
                    self.step_t = Some((pane.cview.x0 + fx * pane.cview.span()) as f32);
                    self.kstep = None;
                }
                if let Some(t) = self.step_t {
                    let c = pane.cur_step.unwrap_or(t);
                    let k = 1.0 - (-self.dt as f64 / (T_FOCUS() * 0.9).max(1e-6)).exp();
                    let mut nc = c + (t - c) * k as f32;
                    if (nc - t).abs() < chart::N as f32 * 1e-4 {
                        nc = t;
                    } else {
                        self.cursor_moving = true;
                    }
                    pane.cur_step = Some(nc);
                }
                let out = kinds::chart(&mut bs, sp, body, series, [0, arm], pane.cview, &mut self.cols, hv, cls, pane.seeds_on, &mut pane.yr, pane.cur_step);
                if out.easing {
                    self.cursor_moving = true;
                }
                if live
                    && let Some(t) = out.seeds_toggle
                    && pressed.is_some_and(|q| t.contains(q))
                {
                    pane.seeds_on = !pane.seeds_on;
                }
            }
        }
        bs
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pane(
        &mut self,
        ui: &Ui,
        sp: &Painter,
        id: Pid,
        r: Rect,
        extra_op: f32,
        now: f64,
        live: bool,
        hover: Option<Pos2>,
        pressed: Option<Pos2>,
        series: &Series,
        actions: &mut Vec<Action>,
    ) {
        let ctx = ui.ctx().clone();
        let Some(mut pane) = self.panes.remove(&id) else { return };
        let foc = pane.foc.get(now).clamp(0.0, 1.0);
        let mut op = extra_op;
        let mut scale = 1.0;
        let mut dy = 0.0;
        if let Some(t) = pane.enter_t0 {
            op *= (((now - t) / T_CLOSE()) as f32).clamp(0.0, 1.0);
        }
        if let Some(t) = pane.closing {
            let k = (((now - t) / T_CLOSE()) as f32).clamp(0.0, 1.0);
            op *= 1.0 - k;
            scale = 1.0 - 0.03 * ease(k);
        }
        if let Some(t) = pane.stag_t0 {
            let k = ease(((now - t) / T_IN()) as f32);
            op *= k.clamp(0.0, 1.0);
            dy = 10.0 * (1.0 - k);
        }
        let c = r.center();
        let xf = TSTransform::new(vec2(c.x * (1.0 - scale), c.y * (1.0 - scale) + dy), scale);
        let emit = |clip: Rect, o: f32, shapes: Vec<Shape>| {
            if o <= 0.001 {
                return;
            }
            let mut q = sp.with_clip_rect(xf.mul_rect(clip).intersect(sp.clip_rect()));
            q.multiply_opacity(o);
            for mut s in shapes {
                s.transform(xf);
                q.add(s);
            }
        };
        let live = live && pane.closing.is_none() && op > 0.3;
        // focus on pointer-down anywhere in the pane (like the mockup)
        if live && pressed.is_some_and(|q| r.contains(q)) && self.focus != id && id != self.ql {
            actions.push(Action::Focus(id));
        }
        let hovered = hover.is_some_and(|q| r.contains(q));
        // PAN-10: unfocused children at the inactive level (Strong .5, Light .7, None 1)
        let inactive = crate::settings::get("inactive").parse::<f32>().unwrap_or(0.5).clamp(0.0, 1.0);
        let child_op = lerp(inactive, 1.0, foc);
        // frame
        let fill = mix(PANE(), BG(), 0.3 * (1.0 - foc));
        emit(r.expand(2.0), op, vec![Shape::Rect(RectShape::new(r, 12.0, fill, Stroke::new(1.0, LINE()), StrokeKind::Inside))]);
        // title bar
        let mut bar = vec![];
        let bc = pos2(r.left() + 19.0, r.top() + 16.0);
        let icol = MUTE();
        match pane.kind {
            Kind::Health => icon_gauge(&mut bar, bc, icol),
            Kind::Runs => icon_list(&mut bar, bc, icol),
            Kind::Chart => icon_chart(&mut bar, bc, icol),
            Kind::Btop | Kind::Term => icon_term(&mut bar, bc, icol),
            Kind::State => icon_pulse(&mut bar, bc, icol),
            Kind::Batch => icon_grid_s(&mut bar, bc, icol),
        }
        let title = self.kind_title(&pane);
        let tcol = mix(MUTE(), FG(), foc);
        let tg = txt_clip(sp, &title, fm(12.0), tcol, (r.width() - 46.0).max(1.0), 1, None);
        let th = tg.size().y;
        bar.push(Shape::galley(pos2(r.left() + 34.0, r.top() + 16.0 - th / 2.0), tg, tcol));
        // tools (fade in on hover, 90 ms linear: egui's built-in animate_bool)
        let tools_a = ctx.animate_bool_with_time(Id::new(("tools", id)), hovered && live, 0.09);
        let mut tools: Vec<(Rect, Tool)> = vec![];
        let mut tx = r.right() - 6.0;
        let mut list = vec![Tool::Close, Tool::Zoom, Tool::SplitD, Tool::SplitR];
        match pane.kind {
            Kind::Health => list.push(Tool::Btop),
            Kind::Btop => list.push(Tool::Health),
            _ => {}
        }
        for t in list {
            let tr = Rect::from_min_max(pos2(tx - 24.0, r.top() + 5.0), pos2(tx, r.top() + 27.0));
            tools.push((tr, t));
            tx -= 25.0;
        }
        if tools_a > 0.0 {
            let mut ts = vec![];
            for (tr, t) in &tools {
                let hov = hover.is_some_and(|q| tr.contains(q));
                if hov {
                    ts.push(Shape::Rect(RectShape::filled(*tr, 6.0, h(8.0))));
                }
                let col = if hov { FG() } else { MUTE() };
                let cc = tr.center();
                match t {
                    Tool::Close => icon_x(&mut ts, cc, col, 3.8),
                    Tool::Zoom => icon_max(&mut ts, cc, col),
                    Tool::SplitD => icon_rows(&mut ts, cc, col),
                    Tool::SplitR => icon_cols(&mut ts, cc, col),
                    Tool::Btop => icon_term(&mut ts, cc, col),
                    Tool::Health => icon_gauge(&mut ts, cc, col),
                }
            }
            emit(r, op * child_op * tools_a, ts);
        }
        emit(r, op * child_op, bar);
        // body: size class with a dead band (PANES.md §1), crossfading on a change
        let body = Rect::from_min_max(pos2(r.left(), r.top() + 32.0), r.max);
        let first = pane.szc.is_none();
        let szc = sized::class_of(pane.szc, r.width(), r.height());
        pane.szc = Some(szc);
        let shown = if sized::tiny(r.width(), r.height()) { sized::TINY } else { szc };
        if shown != pane.shown {
            if !first && pane.kind != Kind::Term {
                pane.xf = Some((pane.shown, now));
            }
            pane.shown = shown;
        }
        let bop = op * child_op * pane.body.get(now).clamp(0.0, 1.0);
        let mut kf = 1.0;
        if let Some((old, t0)) = pane.xf {
            let k = (((now - t0) / T_FAST().max(1e-6)) as f32).clamp(0.0, 1.0);
            if k >= 1.0 {
                pane.xf = None;
            } else {
                let old_s = self.paint_body(ui, sp, &mut pane, r, body, old, false, None, None, series, actions, now, foc);
                emit(body, bop * (1.0 - k), old_s);
                kf = k;
            }
        }
        let bs = self.paint_body(ui, sp, &mut pane, r, body, shown, live, hover, pressed, series, actions, now, foc);
        emit(body, bop * kf, bs);
        let m = &self.ms[pane.machine];
        if pane.kind == Kind::Health && m.key == "cthulhu" && self.targets.health_title.is_none() {
            self.targets.health_title = Some(pos2(r.left() + 60.0, r.top() + 16.0));
            self.targets.health_tool = tools.iter().find(|t| t.1 == Tool::Btop).map(|t| t.0.center());
        }
        if pane.kind == Kind::Btop && m.key == "cthulhu" && self.targets.health_tool.is_none() {
            self.targets.health_tool = tools.iter().find(|t| t.1 == Tool::Health).map(|t| t.0.center());
        }
        // the quick look is always shown focused (the ring overlay covers the views)
        if foc > 0.0 && id == self.ql {
            emit(r.expand(2.0), op, vec![Shape::Rect(RectShape::stroke(r, 12.0, Stroke::new(1.5, alpha(FOCUS(), foc)), StrokeKind::Inside))]);
        }
        // tool clicks (registered last so they sit above the body)
        if live && tools_a > 0.05 {
            for (tr, t) in &tools {
                let ks = crate::keys::show;
                let tip = match t {
                    Tool::Close => format!("Close|{}", ks("⌘W")),
                    Tool::Zoom => format!("Zoom|{}", ks("⇧⌘↩")),
                    Tool::SplitD => format!("Split down|{}", ks("⇧⌘D")),
                    Tool::SplitR => format!("Split right|{}", ks("⌘D")),
                    Tool::Btop => "Open btop on this machine".into(),
                    Tool::Health => "Back to Health".into(),
                };
                crate::tip::tip(hover, *tr, &tip);
                if ui.interact(*tr, Id::new(("tool", id, *t as u8)), Sense::click()).clicked() {
                    actions.push(match t {
                        Tool::Close => Action::Close(id),
                        Tool::Zoom => Action::Zoom(id),
                        Tool::SplitD => Action::SplitD(id),
                        Tool::SplitR => Action::SplitR(id),
                        Tool::Btop | Tool::Health => Action::Morph(id),
                    });
                }
            }
        }
        self.panes.insert(id, pane);
    }

}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Close,
    Zoom,
    SplitD,
    SplitR,
    Btop,
    Health,
}

enum Action {
    Focus(Pid),
    SplitR(Pid),
    SplitD(Pid),
    Zoom(Pid),
    Close(Pid),
    Morph(Pid),
    Select(usize, usize),
    Answer(bool),
    /// a Runs pane row was clicked (Panes view): that pane's selection, linked panes follow
    RunsSel(Pid, usize),
}

/// Machine bar item k (0 = All): (top y, height). 60 x 64 items, 2 px gap, a 6 px separator after All.
pub fn mbar_item(k: usize) -> (f32, f32) {
    if k == 0 { (50.0, 64.0) } else { (50.0 + 64.0 + 10.0 + (k - 1) as f32 * 66.0, 64.0) }
}

/// A rounded rect outline as one polyline, clockwise from the top-left corner's end.
fn rrect_path(r: Rect, rad: f32) -> Vec<Pos2> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let mut v = vec![];
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -FRAC_PI_2),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), FRAC_PI_2),
        (pos2(r.left() + rad, r.top() + rad), PI),
    ];
    v.push(pos2(r.left() + rad, r.top()));
    for (c, a0) in corners {
        for i in 0..=8 {
            let a = a0 + i as f32 / 8.0 * FRAC_PI_2;
            v.push(c + vec2(a.cos(), a.sin()) * rad);
        }
    }
    v.push(pos2(r.left() + rad, r.top()));
    v
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * t, a.max + (b.max - a.max) * t)
}

fn dashed_rect(p: &Painter, r: Rect, col: Color32) {
    let s = Stroke::new(1.0, col);
    let r = r.shrink(0.5);
    let rad = 12.0;
    let segs = [
        [pos2(r.left() + rad, r.top()), pos2(r.right() - rad, r.top())],
        [pos2(r.left() + rad, r.bottom()), pos2(r.right() - rad, r.bottom())],
        [pos2(r.left(), r.top() + rad), pos2(r.left(), r.bottom() - rad)],
        [pos2(r.right(), r.top() + rad), pos2(r.right(), r.bottom() - rad)],
    ];
    for sg in segs {
        p.extend(Shape::dashed_line(&sg, s, 3.0, 3.0));
    }
    // corners as quarter arcs
    for (c, a0) in [
        (pos2(r.left() + rad, r.top() + rad), std::f32::consts::PI),
        (pos2(r.right() - rad, r.top() + rad), -std::f32::consts::FRAC_PI_2),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), std::f32::consts::FRAC_PI_2),
    ] {
        let pts: Vec<Pos2> = (0..=6).map(|i| c + vec2((a0 + i as f32 / 6.0 * std::f32::consts::FRAC_PI_2).cos(), (a0 + i as f32 / 6.0 * std::f32::consts::FRAC_PI_2).sin()) * rad).collect();
        p.add(Shape::line(pts, s));
    }
}

// ---------------- tree functions ----------------
fn tree_str(c: &Child, panes: &HashMap<Pid, Pane>) -> String {
    match &c.node {
        Node::Leaf(p) => format!("{}{:?}", p, panes.get(p).map(|x| x.kind)),
        Node::Split { row, kids } => format!("{}({})", if *row { "R" } else { "C" }, kids.iter().map(|k| tree_str(k, panes)).collect::<Vec<_>>().join(",")),
    }
}

fn contains(c: &Child, id: Pid) -> bool {
    match &c.node {
        Node::Leaf(p) => *p == id,
        Node::Split { kids, .. } => kids.iter().any(|k| contains(k, id)),
    }
}

fn leaves(c: &Child, out: &mut Vec<Pid>) {
    match &c.node {
        Node::Leaf(p) => out.push(*p),
        Node::Split { kids, .. } => kids.iter().for_each(|k| leaves(k, out)),
    }
}

fn find_leaf_mut(c: &mut Child, id: Pid) -> Option<&mut Child> {
    if matches!(c.node, Node::Leaf(p) if p == id) {
        return Some(c);
    }
    if let Node::Split { kids, .. } = &mut c.node {
        for k in kids {
            if let Some(x) = find_leaf_mut(k, id) {
                return Some(x);
            }
        }
    }
    None
}

/// (direction of the parent split, first leaf of a sibling) for a leaf that has a parent.
fn parent_info(c: &Child, id: Pid) -> Option<(bool, Pid)> {
    if let Node::Split { row, kids } = &c.node {
        if let Some(i) = kids.iter().position(|k| matches!(k.node, Node::Leaf(p) if p == id)) {
            let j = if i + 1 < kids.len() { i + 1 } else { i - 1 };
            let mut v = vec![];
            leaves(&kids[j], &mut v);
            return Some((*row, v[0]));
        }
        for k in kids {
            if let Some(x) = parent_info(k, id) {
                return Some(x);
            }
        }
    }
    None
}

fn first_leaf_of_sibling(c: &Child, id: Pid) -> Option<Pid> {
    parent_info(c, id).map(|x| x.1)
}

fn remove_leaf(c: &mut Child, id: Pid) -> bool {
    if let Node::Split { kids, .. } = &mut c.node {
        if let Some(i) = kids.iter().position(|k| matches!(k.node, Node::Leaf(p) if p == id)) {
            kids.remove(i);
            if kids.len() == 1 {
                let k = kids.pop().unwrap();
                c.node = k.node; // the sibling takes the parent's flex
            }
            return true;
        }
        for k in kids.iter_mut() {
            if remove_leaf(k, id) {
                return true;
            }
        }
    }
    false
}

fn node_at<'a>(c: &'a mut Child, path: &[usize]) -> Option<&'a mut Node> {
    let mut cur = c;
    for &i in path {
        match &mut cur.node {
            Node::Split { kids, .. } => cur = kids.get_mut(i)?,
            Node::Leaf(_) => return None,
        }
    }
    Some(&mut cur.node)
}

fn tree_active(c: &Child, now: f64) -> bool {
    c.size.active(now)
        || match &c.node {
            Node::Split { kids, .. } => kids.iter().any(|k| tree_active(k, now)),
            _ => false,
        }
}
fn tree_moved(c: &Child, now: f64) -> bool {
    c.size.moved(now)
        || match &c.node {
            Node::Split { kids, .. } => kids.iter().any(|k| tree_moved(k, now)),
            _ => false,
        }
}

/// CSS-flex-like layout: kids share the space by grow x size (if the grows add up to less
/// than 1 they only get that share, as in CSS); 8 px dividers that shrink with a closing pane.
#[allow(clippy::too_many_arguments)]
fn layout(c: &Child, r: Rect, now: f64, closing: &HashMap<Pid, f64>, path: &mut Vec<usize>, sec: usize, out: &mut Vec<(Pid, Rect)>, divs: &mut Vec<Div>) {
    match &c.node {
        Node::Leaf(p) => out.push((*p, r)),
        Node::Split { row, kids } => {
            let n = kids.len();
            let dvf = |k: &Child| match k.node {
                Node::Leaf(p) => closing.get(&p).map_or(1.0, |t| 1.0 - (((now - t) / T_CLOSE()) as f32).clamp(0.0, 1.0)),
                _ => 1.0,
            };
            let dw: Vec<f32> = (0..n.saturating_sub(1)).map(|i| 8.0 * dvf(&kids[i]).min(dvf(&kids[i + 1]))).collect();
            let total = if *row { r.width() } else { r.height() };
            let avail = (total - dw.iter().sum::<f32>()).max(0.0);
            let effs: Vec<f32> = kids.iter().map(|k| k.grow * k.size.get(now).max(1e-4)).collect();
            let denom = effs.iter().sum::<f32>().max(1.0);
            let mut pos = if *row { r.left() } else { r.top() };
            let sizes: Vec<f32> = effs.iter().map(|e| avail * e / denom).collect();
            for (i, k) in kids.iter().enumerate() {
                let len = sizes[i];
                let kr = if *row {
                    Rect::from_min_max(pos2(pos, r.top()), pos2(pos + len, r.bottom()))
                } else {
                    Rect::from_min_max(pos2(r.left(), pos), pos2(r.right(), pos + len))
                };
                path.push(i);
                layout(k, kr, now, closing, path, sec, out, divs);
                path.pop();
                pos += len;
                if i + 1 < n {
                    let d = dw[i];
                    let dr = if *row {
                        Rect::from_min_max(pos2(pos, r.top()), pos2(pos + d, r.bottom()))
                    } else {
                        Rect::from_min_max(pos2(r.left(), pos), pos2(r.right(), pos + d))
                    };
                    divs.push(Div { rect: dr, row: *row, sec, path: path.clone(), i, a_px: sizes[i], b_px: sizes[i + 1] });
                    pos += d;
                }
            }
        }
    }
}
