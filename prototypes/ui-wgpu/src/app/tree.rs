//! Split trees of panes per machine section, with animated flex grows. This is the "layout
//! engine" for the Panes view: an arena of nodes, a recursive flex-like pass every frame, and
//! the operations (split, close, undo close, zoom, directional focus, divider drag).

use super::chart;
use super::term::Term;
use crate::gfx::anim::Tween;
use crate::gfx::paint::Rect;

pub type Nid = usize;
pub type Pid = u32;

/// The mockup's BASE timings, in seconds.
pub mod dur {
    pub const SPLIT: f32 = 0.16;
    pub const CLOSE: f32 = 0.13;
    pub const ZOOM: f32 = 0.18;
    pub const FOCUS: f32 = 0.12;
    pub const FAST: f32 = 0.16;
    pub const VIEW: f32 = 0.22;
    pub const IN: f32 = 0.52;
    pub const STAG: f64 = 0.055;
    pub const TAB: f32 = 0.14;
    pub const FLOAT: f32 = 0.13;
    pub const EXPAND: f32 = 0.48;
    pub const PAL: f32 = 0.10;
    pub const ACT: f32 = 0.20;
    pub const THEME: f32 = 0.20;
    pub const ONB: f32 = 0.52;
    pub const OUT: f32 = 0.20;
    pub const MORPH: f32 = 0.42;
    pub const DRAW: f32 = 0.44;
}

/// Which area a section belongs to: the Panes view, a session tab, or the quick look.
pub const WS_PANES: u8 = 0;
pub const WS_QL: u8 = 4;
/// a closed section (kept as a tombstone so pane section indices stay valid)
pub const WS_DEAD: u8 = 9;

/// Size classes (PANES.md §1): S, M (the mockup's size), L (zoomed, quick look, big splits).
pub const CLS_S: u8 = 0;
pub const CLS_M: u8 = 1;
pub const CLS_L: u8 = 2;
/// The dead band: a class only changes once the size is this far past the boundary.
pub const BAND: f32 = 24.0;

fn raw_class(w: f32, h: f32) -> u8 {
    if w < 360.0 || h < 220.0 {
        CLS_S
    } else if w >= 900.0 && h >= 520.0 {
        CLS_L
    } else {
        CLS_M
    }
}

/// Size class of a pane body `w` x `h`, given the class it has now (None on the first frame).
/// Growing needs the size to be BAND px past the boundary, and shrinking BAND px below it, so
/// dragging a divider across a boundary doesn't flicker.
pub fn size_class(w: f32, h: f32, cur: Option<u8>) -> u8 {
    let r = raw_class(w, h);
    let Some(c) = cur else { return r };
    if r > c {
        let r2 = raw_class(w - BAND, h - BAND);
        if r2 > c { r2 } else { c }
    } else if r < c {
        let r2 = raw_class(w + BAND, h + BAND);
        if r2 < c { r2 } else { c }
    } else {
        c
    }
}

/// Tiny panes (under 200 x 120) show only the icon, the title and one key number.
pub fn is_tiny(w: f32, h: f32) -> bool {
    w < 200.0 || h < 120.0
}


pub const DIV: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dir {
    Row,
    Col,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Health,
    Runs,
    Chart,
    Btop,
    Term,
    State,
    Batch,
}

impl Kind {
    /// Run panes show one run or batch (Chart, Batch, State); the rest are machine panes.
    pub fn is_run(self) -> bool {
        matches!(self, Kind::Chart | Kind::Batch | Kind::State)
    }
    pub fn title(self) -> &'static str {
        match self {
            Kind::Health => "Health",
            Kind::Runs => "Runs",
            Kind::Chart => "Chart",
            Kind::Btop => "btop",
            Kind::Term => "Terminal",
            Kind::State => "State",
            Kind::Batch => "Batch",
        }
    }
}

pub enum NodeK {
    Leaf(Pid),
    Split(Dir, Vec<Nid>),
}

pub struct Node {
    pub k: NodeK,
    pub grow: Tween,
    /// divider factor next to this node (1 = 8 px; animates to 0 when the node closes)
    pub dv: Tween,
    pub parent: Option<Nid>,
}

#[derive(Default)]
pub struct ChartState {
    pub view: chart::View,
    pub hover_x: Option<f32>,
    pub plot: Rect,
    pub ylo: f32,
    pub yhi: f32,
    pub yinit: bool,
    /// the crosshair step, easing toward the shared step (CHT-08)
    pub cur: f64,
    pub cur_t: f64,
    /// L: draw every seed as a thin line
    pub seeds: bool,
}

pub struct Pane {
    pub id: Pid,
    pub kind: Kind,
    pub node: Nid,
    pub sec: usize,
    pub focus_f: Tween,
    pub hover_f: Tween,
    /// opacity while entering (split)
    pub enter: Tween,
    pub closing: Option<f64>,
    /// body opacity (Health <-> btop morph)
    pub body: Tween,
    pub morph: Option<(Kind, f64)>,
    /// stagger-in start time
    pub stag: Option<f64>,
    pub scroll: f32,
    pub chart: ChartState,
    pub term: Term,
    /// rect from the last layout pass
    pub rect: Rect,
    /// where it was drawn on screen this frame (zoom and slides included) and which frame
    pub vis: Rect,
    pub vis_frame: u64,
    /// the title shown last frame (for the "Closed <title>" notice)
    pub title: String,
    /// run panes: the run picked from "Pick a run ▾" (row index in the machine's runs)
    pub pin: Option<usize>,
    /// size class, the class before it, and when it changed (body crossfade, fast 160)
    pub class: u8,
    pub class_prev: u8,
    pub class_t: f64,
    pub class_set: bool,
    /// terminal cursor overlay: lead and tail points (body-local), last update time
    pub cur_lead: [f32; 2],
    pub cur_tail: [f32; 2],
    pub cur_t: f64,
    pub cur_jump: bool,
    /// "Pick a run ▾" menu open; State "Needs you" popover open
    pub menu: bool,
    pub pop: bool,
    /// Runs at L: sort column (0 none, 1 name, 2 value, 3 Δ, 4 ETA) and descending
    pub sort: (u8, bool),
    pub last_sel: Option<(usize, usize)>,
    /// Batch seed dots (BAT-05: they animate when values change)
    pub dots: Vec<Tween>,
}

pub struct Section {
    pub machine: usize,
    pub root: Nid,
    pub base: f32,
    pub grow: Tween,
    pub op: Tween,
    /// area opacity for the "section machine" swap
    pub area_op: Tween,
    pub swap: Option<(usize, f64)>,
    pub area: Rect,
    pub head: Rect,
    pub removing: bool,
    /// WS_PANES, 1..=3 = session tab, WS_QL
    pub ws: u8,
    /// header actions (+ and ×) fade in on section hover (90 ms)
    pub hover_f: Tween,
    pub closed_at: Option<f64>,
}

pub struct Undo {
    pub kind: Kind,
    pub dir: Dir,
    pub near: Pid,
    pub at: f64,
    pub term: Term,
}

pub struct Shell {
    pub nodes: Vec<Option<Node>>,
    pub panes: Vec<Pane>,
    pub sections: Vec<Section>,
    pub focus: Pid,
    pub zoom: Option<Pid>,
    pub zoom_t: Tween,
    pub zoom_fade: Tween,
    pub undo: Vec<Undo>,
    pub dividers: Vec<(Rect, Nid, usize, Dir)>,
    /// the area that has the keyboard (WS_PANES or a session tab)
    pub ctx: u8,
    /// remembered focus per area
    pub ctx_focus: [Pid; 5],
    next_pid: Pid,
    /// the shared chart step (`ctx.stepT`), in steps
    pub step_t: f64,
    /// focus ring overlay (PAN-07..09): current rect, jump next frame, draw/fade start
    pub ring: [f32; 4],
    pub ring_jump: bool,
    pub ring_anim: Option<(u8, f64)>,
    pub ring_op: Tween,
    /// Settings › Focus highlight: 0 glide, 1 draw, 2 fade, 3 instant
    pub focus_mode: u8,
    /// per machine: has runs, and the reason shown when run panes aren't allowed
    pub mach_runs: Vec<(bool, &'static str)>,
    /// notices raised inside the shell (flushed by the app each frame)
    pub pending_notice: Vec<String>,
    /// a follower (ring, chart cursor, terminal cursor) is still moving
    pub following: bool,
    pub last_t: f64,
    pub frame_dt: f32,
    /// State "Needs you" popover to draw on top this frame: pane, chip rect
    pub pop_req: Option<(Pid, Rect)>,
    pub frame_no: u64,
    /// "Pick a run ▾" menu to draw on top this frame: pane, button rect
    pub menu_req: Option<(Pid, Rect)>,
    /// the run pane the quick look shows (the focused run pane when it opened)
    pub ql_src: Option<Pid>,
    /// the State ask was answered: Continue?, when (real time)
    pub answered: Option<(bool, f64)>,
    /// scheduled screenshot steps (anim time, action) run by panes_frame
    pub shot_steps: Vec<(f64, u8)>,
}

/// Machines and whether they have runs (the mock data: nyarlathotep has none).
pub fn default_mach_runs() -> Vec<(bool, &'static str)> {
    vec![(true, "cthulhu has no runs"), (true, "rosie has no runs"), (false, "nyarlathotep has no runs")]
}

pub enum Spec {
    P(Kind),
    S(Dir, Vec<(f32, Spec)>),
}

impl Shell {
    pub fn new() -> Self {
        let mut s = Shell {
            nodes: Vec::new(),
            panes: Vec::new(),
            sections: Vec::new(),
            focus: 0,
            zoom: None,
            zoom_t: Tween::new(0.0),
            zoom_fade: Tween::linear(0.0),
            undo: Vec::new(),
            dividers: Vec::new(),
            ctx: WS_PANES,
            ctx_focus: [0; 5],
            next_pid: 1,
            step_t: 750_000.0,
            ring: [0.0; 4],
            ring_jump: true,
            ring_anim: None,
            ring_op: Tween::linear(1.0),
            focus_mode: 0,
            mach_runs: default_mach_runs(),
            pending_notice: Vec::new(),
            following: false,
            last_t: 0.0,
            frame_dt: 0.0,
            pop_req: None,
            frame_no: u64::MAX,
            menu_req: None,
            ql_src: None,
            answered: None,
            shot_steps: Vec::new(),
        };
        use Spec::*;
        s.add_section(0, S(Dir::Col, vec![(1.0, P(Kind::Health)), (1.25, P(Kind::Runs))]), 1.15, 0.0, false);
        s.add_section(1, S(Dir::Col, vec![(1.0, P(Kind::Health)), (1.0, P(Kind::Btop))]), 1.0, 0.0, false);
        s.add_section(2, P(Kind::Term), 0.9, 0.0, false);
        // the session view's tabs (the mockup's WTABS) and the quick look, all on cthulhu
        let tabs = [
            S(Dir::Col, vec![(0.42, P(Kind::State)), (1.0, S(Dir::Row, vec![(1.7, P(Kind::Chart)), (1.0, P(Kind::Runs))]))]),
            S(Dir::Row, vec![(1.25, P(Kind::Batch)), (1.0, P(Kind::Chart))]),
            S(Dir::Row, vec![(1.0, P(Kind::Runs)), (1.5, S(Dir::Col, vec![(1.7, P(Kind::Chart)), (1.0, P(Kind::Term))]))]),
            P(Kind::Chart),
        ];
        for (i, spec) in tabs.into_iter().enumerate() {
            let si = s.add_section(0, spec, 1.0, 0.0, false);
            s.sections[si].ws = i as u8 + 1;
            s.ctx_focus[i + 1] = s.first_pane(s.sections[si].root);
        }
        let ql = s.ctx_focus[WS_QL as usize];
        s.pane_mut(ql).focus_f.snap(1.0);
        s.focus = s.first_pane(s.sections[0].root);
        s.ctx_focus[0] = s.focus;
        s.pane_mut(s.focus).focus_f.snap(1.0);
        s
    }

    /// The section of a session tab (1..=3) or the quick look.
    pub fn ws_section(&self, ws: u8) -> usize {
        self.sections.iter().position(|s| s.ws == ws).unwrap()
    }

    /// Move the keyboard to another area; each area remembers its own focused pane.
    pub fn switch_ctx(&mut self, c: u8) {
        if c == self.ctx {
            return;
        }
        self.unzoom_now();
        self.ctx_focus[self.ctx as usize] = self.focus;
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == self.focus) {
            p.focus_f.snap(0.0);
        }
        self.ctx = c;
        self.ring_jump = true;
        let mut f = self.ctx_focus[c as usize];
        if !self.try_pane(f).map(|p| p.closing.is_none() && self.section_visible(p.sec)).unwrap_or(false) {
            f = self.visible_panes().first().copied().unwrap_or(f);
        }
        self.focus = f;
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == f) {
            p.focus_f.snap(1.0);
        }
    }

    pub fn add_section(&mut self, machine: usize, spec: Spec, base: f32, now: f64, entering: bool) -> usize {
        let si = self.sections.len();
        let root = self.build(spec, None, si, machine);
        let mut grow = Tween::new(base);
        let mut op = Tween::linear(1.0);
        if entering {
            grow = Tween { from: 0.0001, to: base, start: now, dur: dur::SPLIT, linear: false };
            op = Tween { from: 0.0, to: 1.0, start: now, dur: dur::CLOSE, linear: true };
        }
        self.sections.push(Section {
            machine,
            root,
            base,
            grow,
            op,
            area_op: Tween::linear(1.0),
            swap: None,
            area: Rect::default(),
            head: Rect::default(),
            removing: false,
            ws: WS_PANES,
            hover_f: Tween::linear(0.0),
            closed_at: None,
        });
        si
    }

    fn build(&mut self, spec: Spec, parent: Option<Nid>, sec: usize, machine: usize) -> Nid {
        match spec {
            Spec::P(k) => {
                let pid = self.new_pane(k, sec, machine);
                let n = self.push_node(NodeK::Leaf(pid), parent, 1.0);
                self.pane_mut(pid).node = n;
                n
            }
            Spec::S(d, kids) => {
                let n = self.push_node(NodeK::Split(d, Vec::new()), parent, 1.0);
                let mut ids = Vec::new();
                for (g, k) in kids {
                    let c = self.build(k, Some(n), sec, machine);
                    self.node_mut(c).grow.snap(g);
                    ids.push(c);
                }
                self.node_mut(n).k = NodeK::Split(d, ids);
                n
            }
        }
    }

    fn push_node(&mut self, k: NodeK, parent: Option<Nid>, grow: f32) -> Nid {
        self.nodes.push(Some(Node { k, grow: Tween::new(grow), dv: Tween::new(1.0), parent }));
        self.nodes.len() - 1
    }

    fn new_pane(&mut self, kind: Kind, sec: usize, machine: usize) -> Pid {
        let id = self.next_pid;
        self.next_pid += 1;
        self.panes.push(Pane {
            id,
            kind,
            node: 0,
            sec,
            focus_f: Tween::linear(0.0),
            hover_f: Tween::linear(0.0),
            enter: Tween::linear(1.0),
            closing: None,
            body: Tween::linear(1.0),
            morph: None,
            stag: None,
            scroll: 0.0,
            chart: ChartState::default(),
            term: Term::boot(machine),
            rect: Rect::default(),
            vis: Rect::default(),
            vis_frame: u64::MAX,
            title: String::new(),
            pin: None,
            class: CLS_M,
            class_prev: CLS_M,
            class_t: -10.0,
            class_set: false,
            cur_lead: [0.0; 2],
            cur_tail: [0.0; 2],
            cur_t: -1.0,
            cur_jump: true,
            menu: false,
            pop: false,
            sort: (0, false),
            last_sel: None,
            dots: Vec::new(),
        });
        id
    }

    pub fn node(&self, n: Nid) -> &Node {
        self.nodes[n].as_ref().unwrap()
    }
    pub fn node_mut(&mut self, n: Nid) -> &mut Node {
        self.nodes[n].as_mut().unwrap()
    }
    pub fn pane(&self, id: Pid) -> &Pane {
        self.panes.iter().find(|p| p.id == id).unwrap()
    }
    pub fn pane_mut(&mut self, id: Pid) -> &mut Pane {
        self.panes.iter_mut().find(|p| p.id == id).unwrap()
    }
    pub fn try_pane(&self, id: Pid) -> Option<&Pane> {
        self.panes.iter().find(|p| p.id == id)
    }

    pub fn first_pane(&self, n: Nid) -> Pid {
        match &self.node(n).k {
            NodeK::Leaf(p) => *p,
            NodeK::Split(_, k) => self.first_pane(k[0]),
        }
    }

    /// Panes of a subtree in reading order.
    pub fn panes_in(&self, n: Nid, out: &mut Vec<Pid>) {
        match &self.node(n).k {
            NodeK::Leaf(p) => out.push(*p),
            NodeK::Split(_, k) => {
                for &c in k {
                    self.panes_in(c, out);
                }
            }
        }
    }

    pub fn section_visible(&self, si: usize) -> bool {
        let s = &self.sections[si];
        s.ws == self.ctx && s.op.to > 0.5 && !s.removing
    }

    /// Visible panes (for focus moves, stagger).
    pub fn visible_panes(&self) -> Vec<Pid> {
        let mut v = Vec::new();
        for (si, s) in self.sections.iter().enumerate() {
            if self.section_visible(si) {
                self.panes_in(s.root, &mut v);
            }
        }
        v.retain(|&p| self.pane(p).closing.is_none());
        v
    }

    // ---------------- layout ----------------

    /// Lay out one section's tree inside `r`. Writes pane rects and divider hit rects.
    pub fn layout(&mut self, n: Nid, r: Rect, now: f64) {
        let (dir, kids) = match &self.node(n).k {
            NodeK::Leaf(p) => {
                let p = *p;
                self.pane_mut(p).rect = r;
                return;
            }
            NodeK::Split(d, k) => (*d, k.clone()),
        };
        let total = if dir == Dir::Row { r.w } else { r.h };
        let grows: Vec<f32> = kids.iter().map(|&c| self.node(c).grow.get(now).max(0.0)).collect();
        let dvs: Vec<f32> = kids.iter().map(|&c| self.node(c).dv.get(now).clamp(0.0, 1.0)).collect();
        let mut div_w = Vec::new();
        for i in 1..kids.len() {
            div_w.push(DIV * dvs[i - 1].min(dvs[i]));
        }
        let free = (total - div_w.iter().sum::<f32>()).max(0.0);
        let sum: f32 = grows.iter().sum::<f32>().max(1e-6);
        // CSS flex quirk: if the grows sum to < 1, only that fraction of the free space is used.
        let used = free * sum.min(1.0).max(0.0) / sum;
        let mut pos = if dir == Dir::Row { r.x } else { r.y };
        for (i, &c) in kids.iter().enumerate() {
            let size = used * grows[i];
            let cr = if dir == Dir::Row { Rect::new(pos, r.y, size, r.h) } else { Rect::new(r.x, pos, r.w, size) };
            self.layout(c, cr, now);
            pos += size;
            if i + 1 < kids.len() {
                let d = div_w[i];
                let dr = if dir == Dir::Row { Rect::new(pos, r.y, d, r.h) } else { Rect::new(r.x, pos, r.w, d) };
                if d > 4.0 {
                    self.dividers.push((dr, n, i + 1, dir));
                }
                pos += d;
            }
        }
    }

    // ---------------- operations ----------------

    pub fn set_focus(&mut self, id: Pid, now: f64) {
        if self.try_pane(id).is_none() || id == self.focus {
            return;
        }
        // panes outside the active area (the quick look) don't take focus
        if self.sections[self.pane(id).sec].ws != self.ctx {
            return;
        }
        let old = self.focus;
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == old) {
            p.focus_f.set(0.0, now, dur::FOCUS);
        }
        self.focus = id;
        self.pane_mut(id).focus_f.set(1.0, now, dur::FOCUS);
        // Draw and Fade restart their animation and jump (PAN-08)
        if self.focus_mode == 1 || self.focus_mode == 2 {
            self.ring_anim = Some((self.focus_mode, now));
            self.ring_jump = true;
        }
    }

    /// A quiet focus change (close, section close): the ring jumps (PAN-09).
    pub fn set_focus_quiet(&mut self, id: Pid, now: f64) {
        self.set_focus(id, now);
        self.ring_jump = true;
    }

    /// PANES.md §3: the section machine has runs?
    pub fn machine_has_runs(&self, m: usize) -> bool {
        self.mach_runs.get(m).map(|x| x.0).unwrap_or(false)
    }

    /// The kind to make when `want` was asked for in section `sec`: `want` if allowed, else
    /// a Terminal and the reason (the split keys' fallback).
    pub fn fallback_kind(&self, want: Kind, sec: usize) -> (Kind, Option<&'static str>) {
        match self.kind_allowed(want, sec) {
            Ok(()) => (want, None),
            Err(why) => (Kind::Term, Some(why)),
        }
    }

    /// Close a Panes-view section: it shrinks to flex 0 and fades, then is dropped (SEC-05).
    pub fn close_section(&mut self, si: usize, now: f64) -> Result<(), &'static str> {
        let live = self.sections.iter().filter(|s| s.ws == WS_PANES && !s.removing).count();
        if live < 2 {
            return Err("Keep at least one section");
        }
        if self.zoom.map(|z| self.pane(z).sec == si).unwrap_or(false) {
            self.unzoom_now();
        }
        {
            let s = &mut self.sections[si];
            s.removing = true;
            s.closed_at = Some(now);
            s.grow.set(0.0001, now, dur::SPLIT);
            s.op = Tween { from: s.op.get(now), to: 0.0, start: now, dur: dur::CLOSE, linear: true };
        }
        let in_sec = self.try_pane(self.focus).map(|p| p.sec == si).unwrap_or(true);
        if in_sec {
            if let Some(r) = self.sections.iter().find(|s| s.ws == WS_PANES && !s.removing).map(|s| s.root) {
                let f = self.first_pane(r);
                self.set_focus_quiet(f, now);
            }
        }
        Ok(())
    }

    /// Split pane `id` in `dir`, new pane of `kind` grows in from flex 0 and fades in.
    pub fn split(&mut self, id: Pid, dir: Dir, kind: Kind, now: f64) -> Pid {
        let (leaf, sec) = {
            let p = self.pane(id);
            (p.node, p.sec)
        };
        let machine = self.sections[sec].machine;
        let parent = self.node(leaf).parent;
        let lg = self.node(leaf).grow.clone_now(now);
        // new split node takes the leaf's place
        let s = self.push_node(NodeK::Split(dir, Vec::new()), parent, 1.0);
        self.node_mut(s).grow = lg;
        match parent {
            Some(par) => {
                if let NodeK::Split(_, k) = &mut self.node_mut(par).k {
                    let i = k.iter().position(|&c| c == leaf).unwrap();
                    k[i] = s;
                }
            }
            None => self.sections[sec].root = s,
        }
        let pid = self.new_pane(kind, sec, machine);
        let nn = self.push_node(NodeK::Leaf(pid), Some(s), 1.0);
        self.node_mut(nn).grow = Tween { from: 0.0001, to: 1.0, start: now, dur: dur::SPLIT, linear: false };
        {
            let l = self.node_mut(leaf);
            l.parent = Some(s);
            l.grow.snap(1.0);
        }
        self.node_mut(s).k = NodeK::Split(dir, vec![leaf, nn]);
        {
            let p = self.pane_mut(pid);
            p.node = nn;
            p.enter = Tween { from: 0.0, to: 1.0, start: now, dur: dur::CLOSE, linear: true };
        }
        self.set_focus(pid, now);
        pid
    }

    /// Start closing; returns Err(msg) if it's the last pane in its area.
    pub fn close(&mut self, id: Pid, now: f64) -> Result<String, &'static str> {
        let p = self.pane(id);
        if p.closing.is_some() {
            return Err("");
        }
        let leaf = p.node;
        let Some(par) = self.node(leaf).parent else { return Err("This is the last pane here") };
        if self.zoom == Some(id) {
            self.unzoom_now();
        }
        let (dir, sib) = match &self.node(par).k {
            NodeK::Split(d, k) => (*d, *k.iter().find(|&&c| c != leaf).unwrap()),
            _ => unreachable!(),
        };
        let near = self.first_pane(sib);
        let kind = self.pane(id).kind;
        let title = if self.pane(id).title.is_empty() { kind.title().to_string() } else { self.pane(id).title.clone() };
        let term = self.pane(id).term.clone();
        self.undo.push(Undo { kind, dir, near, at: now, term });
        {
            let n = self.node_mut(leaf);
            n.grow.set(0.0001, now, dur::SPLIT);
            n.dv = Tween { from: n.dv.get(now), to: 0.0, start: now, dur: dur::CLOSE, linear: false };
        }
        self.pane_mut(id).closing = Some(now);
        if self.focus == id {
            self.set_focus_quiet(near, now);
        }
        Ok(title)
    }

    /// Remove panes whose close animation is done; collapse single-child splits.
    pub fn reap(&mut self, now: f64) {
        let done: Vec<Pid> = self.panes.iter().filter(|p| p.closing.map(|t| now - t > dur::SPLIT as f64 + 0.01).unwrap_or(false)).map(|p| p.id).collect();
        for id in done {
            let leaf = self.pane(id).node;
            let sec = self.pane(id).sec;
            let par = self.node(leaf).parent.unwrap();
            let sib = if let NodeK::Split(_, k) = &mut self.node_mut(par).k {
                k.retain(|&c| c != leaf);
                if k.len() == 1 { Some(k[0]) } else { None }
            } else {
                None
            };
            self.nodes[leaf] = None;
            self.panes.retain(|p| p.id != id);
            if let Some(sib) = sib {
                let pg = self.node(par).grow.clone_now(now);
                let gp = self.node(par).parent;
                {
                    let s = self.node_mut(sib);
                    s.parent = gp;
                    s.grow = pg;
                    s.dv.snap(1.0);
                }
                match gp {
                    Some(g) => {
                        if let NodeK::Split(_, k) = &mut self.node_mut(g).k {
                            let i = k.iter().position(|&c| c == par).unwrap();
                            k[i] = sib;
                        }
                    }
                    None => self.sections[sec].root = sib,
                }
                self.nodes[par] = None;
            }
        }
    }

    pub fn undo_close(&mut self, now: f64) -> bool {
        let Some(u) = self.undo.pop() else { return false };
        if now - u.at > 60.0 {
            return false;
        }
        let target = if self.try_pane(u.near).map(|p| p.closing.is_none() && self.section_visible(p.sec)).unwrap_or(false) { u.near } else { self.focus };
        let Some(sec) = self.try_pane(target).map(|p| p.sec) else { return false };
        // the same check as the pickers: never reopen where the kind isn't supported
        let (kind, why) = self.fallback_kind(u.kind, sec);
        if let Some(why) = why {
            self.pending_notice.push(format!("{} · reopened as a Terminal", why));
        }
        let pid = self.split(target, u.dir, kind, now);
        let m = self.sections[sec].machine;
        let p = self.pane_mut(pid);
        p.term = u.term;
        if p.term.machine != m {
            p.term = Term::boot(m);
        }
        true
    }

    pub fn toggle_zoom(&mut self, now: f64) {
        if self.zoom.is_some() && self.zoom_t.to > 0.5 {
            self.zoom_t.set(0.0, now, dur::ZOOM);
            self.zoom_fade.set(0.0, now, dur::ZOOM);
        } else {
            if self.zoom != Some(self.focus) {
                self.zoom = Some(self.focus);
            }
            self.zoom_t.set(1.0, now, dur::ZOOM);
            self.zoom_fade.set(1.0, now, dur::ZOOM);
        }
    }
    pub fn unzoom(&mut self, now: f64) -> bool {
        if self.zoom.is_some() && self.zoom_t.to > 0.5 {
            self.toggle_zoom(now);
            true
        } else {
            false
        }
    }
    pub fn unzoom_now(&mut self) {
        self.zoom = None;
        self.zoom_t.snap(0.0);
        self.zoom_fade.snap(0.0);
    }

    /// Nearest pane in a direction (the mockup's focusDir).
    pub fn focus_dir(&mut self, dx: f32, dy: f32, now: f64) {
        let Some(fp) = self.try_pane(self.focus) else { return };
        let r = fp.rect;
        let (cx, cy) = (r.cx(), r.cy());
        let mut best = None;
        let mut bs = f32::MAX;
        for id in self.visible_panes() {
            if id == self.focus {
                continue;
            }
            let q = self.pane(id).rect;
            let (ex, ey) = (q.cx() - cx, q.cy() - cy);
            let m = if dx != 0.0 { ex * dx } else { ey * dy };
            if m <= 4.0 {
                continue;
            }
            let s = m + 2.0 * if dx != 0.0 { ey.abs() } else { ex.abs() };
            if s < bs {
                bs = s;
                best = Some(id);
            }
        }
        if let Some(b) = best {
            self.set_focus(b, now);
        }
    }

    /// Health <-> btop: body fades out (fast), kind swaps, fades back in.
    pub fn morph(&mut self, id: Pid, to: Kind, now: f64) {
        let p = self.pane_mut(id);
        p.body.set(0.0, now, dur::FAST);
        p.morph = Some((to, now + dur::FAST as f64));
    }

    pub fn update(&mut self, now: f64) {
        for p in &mut self.panes {
            if let Some((k, t)) = p.morph {
                if now >= t {
                    p.kind = k;
                    p.morph = None;
                    p.scroll = 0.0;
                    p.body.set(1.0, now, dur::FAST);
                }
            }
            if let Some(t) = p.stag {
                if now - t > dur::IN as f64 {
                    p.stag = None;
                }
            }
        }
        for si in 0..self.sections.len() {
            if let Some((m, t)) = self.sections[si].swap {
                if now >= t {
                    self.sections[si].swap = None;
                    self.sections[si].machine = m;
                    self.sections[si].area_op.set(1.0, now, dur::FAST);
                    let mut ids = Vec::new();
                    self.panes_in(self.sections[si].root, &mut ids);
                    for id in ids {
                        let p = self.pane_mut(id);
                        // terminals reboot with the new prompt; agent panes go back to a shell
                        p.term = Term::boot(m);
                        p.scroll = 0.0;
                        p.pin = None;
                        p.menu = false;
                        p.cur_jump = true;
                    }
                }
            }
        }
        for s in self.sections.iter_mut() {
            if let Some(t) = s.closed_at {
                if now - t > dur::SPLIT as f64 + 0.02 {
                    s.ws = WS_DEAD;
                    s.closed_at = None;
                }
            }
        }
        if self.zoom.is_some() && self.zoom_t.to < 0.5 && !self.zoom_t.active(now) {
            self.zoom = None;
        }
        self.reap(now);
    }

    pub fn animating(&self, now: f64) -> bool {
        self.panes.iter().any(|p| {
            p.focus_f.active(now) || p.hover_f.active(now) || p.enter.active(now) || p.closing.is_some() || p.body.active(now) || p.morph.is_some() || p.stag.is_some()
        }) || self.nodes.iter().flatten().any(|n| n.grow.active(now) || n.dv.active(now))
            || self.sections.iter().any(|s| s.grow.active(now) || s.op.active(now) || s.area_op.active(now) || s.swap.is_some())
            || self.zoom_t.active(now)
            || self.zoom_fade.active(now)
            || self.following
            || self.ring_op.active(now)
            || self.ring_anim.map(|(m, t)| now - t < if m == 1 { dur::DRAW as f64 } else { dur::FOCUS as f64 }).unwrap_or(false)
            || self.panes.iter().any(|p| now - p.class_t < dur::FAST as f64 || p.dots.iter().any(|d| d.active(now)))
            || self.sections.iter().any(|s| s.hover_f.active(now) || s.closed_at.is_some())
    }
}

trait CloneNow {
    fn clone_now(&self, now: f64) -> Tween;
}
impl CloneNow for Tween {
    /// A copy that keeps animating toward the same target from where it is now.
    fn clone_now(&self, now: f64) -> Tween {
        if self.active(now) {
            *self
        } else {
            let mut t = *self;
            t.snap(self.get(now));
            t
        }
    }
}

impl Shell {
    /// PANES.md: may a pane of `kind` live in section `sec`? Err holds the reason shown
    /// in pickers (dimmed row).
    /// - session tabs: all kinds (a session always has a run and a machine);
    /// - a Panes-view section: machine panes always, run panes only if its machine has runs;
    /// - quick look: run panes only.
    pub fn kind_allowed(&self, kind: Kind, sec: usize) -> Result<(), &'static str> {
        let Some(s) = self.sections.get(sec) else { return Err("No such section") };
        match s.ws {
            WS_QL => {
                if kind.is_run() {
                    Ok(())
                } else {
                    Err("Quick look shows run panes only")
                }
            }
            WS_PANES => {
                if !kind.is_run() {
                    return Ok(());
                }
                match self.mach_runs.get(s.machine) {
                    Some((true, _)) => Ok(()),
                    Some((false, why)) => Err(why),
                    None => Err("This machine has no runs"),
                }
            }
            WS_DEAD => Err("This section is closed"),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_classes_and_dead_band() {
        assert_eq!(size_class(359.0, 400.0, None), CLS_S);
        assert_eq!(size_class(360.0, 220.0, None), CLS_M);
        assert_eq!(size_class(900.0, 520.0, None), CLS_L);
        assert_eq!(size_class(899.0, 600.0, None), CLS_M);
        // S stays S until 24 px past the boundary
        assert_eq!(size_class(370.0, 400.0, Some(CLS_S)), CLS_S);
        assert_eq!(size_class(383.0, 400.0, Some(CLS_S)), CLS_S);
        assert_eq!(size_class(384.0, 400.0, Some(CLS_S)), CLS_M);
        // M stays M until 24 px below the boundary
        assert_eq!(size_class(350.0, 400.0, Some(CLS_M)), CLS_M);
        assert_eq!(size_class(336.0, 400.0, Some(CLS_M)), CLS_M);
        assert_eq!(size_class(335.0, 400.0, Some(CLS_M)), CLS_S);
        assert_eq!(size_class(500.0, 200.0, Some(CLS_M)), CLS_M);
        assert_eq!(size_class(500.0, 195.0, Some(CLS_M)), CLS_S);
        // M <-> L with the band on both edges
        assert_eq!(size_class(910.0, 600.0, Some(CLS_M)), CLS_M);
        assert_eq!(size_class(924.0, 544.0, Some(CLS_M)), CLS_L);
        assert_eq!(size_class(890.0, 600.0, Some(CLS_L)), CLS_L);
        assert_eq!(size_class(875.0, 600.0, Some(CLS_L)), CLS_M);
        // a zoom can jump S -> L in one go
        assert_eq!(size_class(1200.0, 800.0, Some(CLS_S)), CLS_L);
        assert_eq!(size_class(200.0, 800.0, Some(CLS_L)), CLS_S);
        assert!(is_tiny(199.0, 300.0) && is_tiny(300.0, 119.0) && !is_tiny(200.0, 120.0));
    }

    #[test]
    fn kinds_allowed_per_place() {
        let sh = Shell::new();
        let ny = sh.sections.iter().position(|s| s.ws == WS_PANES && s.machine == 2).unwrap();
        let ct = sh.sections.iter().position(|s| s.ws == WS_PANES && s.machine == 0).unwrap();
        let ql = sh.ws_section(WS_QL);
        let tab = sh.ws_section(2);
        for k in [Kind::Health, Kind::Runs, Kind::Btop, Kind::Term] {
            assert!(sh.kind_allowed(k, ny).is_ok());
            assert!(sh.kind_allowed(k, ct).is_ok());
            assert!(sh.kind_allowed(k, tab).is_ok());
            assert!(sh.kind_allowed(k, ql).is_err());
        }
        for k in [Kind::Chart, Kind::Batch, Kind::State] {
            assert_eq!(sh.kind_allowed(k, ny), Err("nyarlathotep has no runs"));
            assert!(sh.kind_allowed(k, ct).is_ok());
            assert!(sh.kind_allowed(k, tab).is_ok());
            assert!(sh.kind_allowed(k, ql).is_ok());
        }
        assert_eq!(sh.fallback_kind(Kind::Chart, ny), (Kind::Term, Some("nyarlathotep has no runs")));
        assert_eq!(sh.fallback_kind(Kind::Chart, ct), (Kind::Chart, None));
    }

    #[test]
    fn close_section_keeps_one() {
        let mut sh = Shell::new();
        assert!(sh.close_section(0, 0.0).is_ok());
        assert!(sh.close_section(1, 0.0).is_ok());
        assert_eq!(sh.close_section(2, 0.0), Err("Keep at least one section"));
        sh.update(1.0);
        assert_eq!(sh.sections[0].ws, WS_DEAD);
        assert_eq!(sh.pane(sh.focus).sec, 2);
    }
}
