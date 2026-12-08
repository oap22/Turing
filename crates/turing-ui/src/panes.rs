//! Machine sections, split trees and pane operations (split, close, undo close,
//! zoom, focus moves, Health⇄btop, machine focus, section machine swap).
//!
//! Layout itself is GPUI's flexbox (taffy): every tree node is a flex item whose
//! `flex-grow` we animate, like the mockup animates CSS `flex-grow`. GPUI has no
//! layout animation, so each animated number is an [`Anim`] that the view reads
//! every frame while something moves. Time-based steps (remove a closed pane after
//! its fade, swap a pane's kind halfway through a morph) run in [`Panes::tick`]
//! at the start of each frame instead of timers.


use crate::motion::{Anim, Ease, T_CLOSE, T_FAST, T_FOCUS, T_IN, T_SPLIT, T_STAG, T_ZOOM};
use crate::theme::{ANSI, FG};
use std::collections::BTreeMap;
use std::time::Duration;
use web_time::Instant;

pub type PaneId = u32;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Health,
    Runs,
    Chart,
    Btop,
    Term,
    /// session view: headline and the "Batch cap reached" ask
    State,
    /// session view: per-arm difference from control, CI and verdict
    Batch,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Row,
    Col,
}

/// A run of coloured text (terminal and btop lines).
#[derive(Clone, Debug)]
pub struct Seg {
    pub text: String,
    pub col: u32,
    pub bg: Option<u32>,
}
pub fn seg(text: impl Into<String>, col: u32) -> Seg {
    Seg { text: text.into(), col, bg: None }
}
pub type Line = Vec<Seg>;

#[derive(Clone, Default)]
pub struct Term {
    pub lines: Vec<Line>,
    pub buf: String,
    /// agent CLI running in this terminal (index into `data::AGENTS`)
    pub agent: Option<usize>,
}

pub fn prompt(machine: usize) -> Line {
    vec![
        seg(format!("owen@{}", crate::data::mname(machine)), ANSI[2]),
        seg(" ", FG),
        seg("~/code/world-models", ANSI[4]),
        seg(" ", FG),
        seg("❯", ANSI[5]),
        seg(" ", FG),
    ]
}

impl Term {
    /// The mockup's `termBoot`.
    pub fn boot(machine: usize) -> Self {
        let mut first = prompt(machine);
        first.push(seg("turing status", FG));
        Self {
            lines: vec![
                first,
                vec![seg("mem-carry", ANSI[5]), seg("  b03 ", FG), seg("running", ANSI[3]), seg(" · carry2x ahead", FG)],
                vec![seg("gh-fine-tune", ANSI[5]), seg("  b04 ", FG), seg("waiting on you", ANSI[4])],
                vec![],
            ],
            buf: String::new(),
            agent: None,
        }
    }
    /// The mockup's `claudeBoot`: the agent's banner; the prompt becomes "> ".
    pub fn agent_boot(machine: usize, a: usize) -> Self {
        let mut t = Self { lines: vec![], buf: String::new(), agent: None };
        t.start_agent(machine, a);
        t
    }
    fn start_agent(&mut self, machine: usize, a: usize) {
        let ag = crate::data::AGENTS[a];
        let mut first = prompt(machine);
        first.push(seg(ag.2, FG));
        self.lines.push(first);
        self.lines.push(vec![seg(ag.3, ANSI[ag.4]), seg(format!(" {}", ag.1), FG), seg(" · ~/code/world-models", ANSI[8])]);
        self.lines.push(vec![seg("turing skill loaded · loop mem-carry · 2 items need you", ANSI[8])]);
        self.lines.push(vec![seg(format!("(mockup: {} is not really running here)", ag.1), ANSI[8])]);
        self.lines.push(vec![]);
        self.agent = Some(a);
    }
    /// The current input line's prompt.
    pub fn prompt_line(&self, machine: usize) -> Line {
        if self.agent.is_some() { vec![seg("> ", ANSI[8])] } else { prompt(machine) }
    }
}

pub struct Pane {
    pub id: PaneId,
    pub kind: Kind,
    pub machine: usize,
    /// whole-pane opacity: 0 -> 1 when split in, -> 0 when closing
    pub fade: Anim,
    /// 1 -> 0.97 when closing (faked with margins: GPUI has no scale on divs)
    pub scale: Anim,
    pub closing: Option<Instant>,
    /// body opacity for Health⇄btop
    pub body: Anim,
    pub morph: Option<(Kind, Instant)>,
    /// 0 = unfocused, 1 = focused (edge + dimming crossfade)
    pub focus: Anim,
    /// stagger-in progress when entering the Panes view
    pub stag: Anim,
    pub term: Term,
    /// run panes with no Runs pane in their section: the run picked from "Pick a run ▾" (PANES.md §2)
    pub pin: Option<(usize, usize)>,
}

pub struct Node {
    pub id: u32,
    pub grow: Anim,
    pub t: NodeT,
}
pub enum NodeT {
    Leaf(PaneId),
    /// Always two kids with one divider between them (like the mockup's `split()`).
    Split { dir: Dir, kids: Vec<Node>, dv: Anim },
}

pub struct Section {
    pub id: u32,
    pub machine: usize,
    pub root: Node,
    pub grow: f32,
    /// 0 = shown, 1 = hidden by the machine bar
    pub hide: Anim,
    pub area_op: Anim,
    pub swap: Option<(usize, Instant)>,
    /// None = a machine section in the Panes view; Some(t) = workspace tab t of the session view
    pub ws: Option<usize>,
    /// removed after this instant (close section, SEC-05)
    pub closing: Option<Instant>,
}

pub struct Zoom {
    pub pane: PaneId,
    /// pane rect: slot (0) -> whole area (1), spring
    pub rect: Anim,
    /// the other panes' opacity, linear
    pub others: Anim,
}

pub struct UndoClose {
    pub kind: Kind,
    pub machine: usize,
    pub term: Term,
    pub dir: Dir,
    /// The pane it split from on undo; None when it was alone in its section.
    pub near: Option<PaneId>,
    pub at: Instant,
}

fn spec(t: &Tree) -> Spec {
    match t {
        Tree::Pane(k) => Spec::P(*k),
        Tree::Split { dir, a, a_grow, b, b_grow } => Spec::S(*dir, Box::new(spec(a)), *a_grow, Box::new(spec(b)), *b_grow),
    }
}

pub struct Panes {
    pub sections: Vec<Section>,
    pub panes: BTreeMap<PaneId, Pane>,
    pub focus: PaneId,
    next: u32,
    pub zoom: Option<Zoom>,
    pub undo: Vec<UndoClose>,
    /// machine bar: 0 = All, 1.. = NAMES[i-1]
    pub mfocus: usize,
    pub thumb: Anim,
    /// (arm, seed index) picked in Runs; the Chart compares control with this arm
    pub sel: (usize, usize),
    /// something is animating until this instant
    pub busy_until: Instant,
    /// which split trees are live: None = Panes view, Some(t) = session workspace tab t
    pub scope: Option<usize>,
    /// last focused pane per scope (index 0 = Panes, 1.. = tab + 1)
    saved: [PaneId; 4],
    /// the focus ring must jump (no glide) on its next frame (PAN-09)
    pub ring_jump: bool,
    /// ADR 0013: panes open only by choice (the real app). False for the prototype layout.
    pub by_choice: bool,
    /// Saved sections for machines the app does not know now; saved again unchanged.
    kept: Vec<SectionLayout>,
}

/// The session's workspace tabs (the mockup's `WTABS`): name, icon.
pub const WTABS: [(&str, crate::theme::Icon); 3] = [("Overview", crate::theme::Icon::Pulse), ("Batch", crate::theme::Icon::Grid), ("Runs", crate::theme::Icon::List)];

const DV: f32 = 8.0;

/// A saved Panes view (ADR 0013: restore what was open last time).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Layout {
    pub sections: Vec<SectionLayout>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SectionLayout {
    pub machine: String,
    pub grow: f32,
    pub tree: Tree,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tree {
    Pane(Kind),
    Split { dir: Dir, a: Box<Tree>, a_grow: f32, b: Box<Tree>, b_grow: f32 },
}

enum Spec {
    P(Kind),
    S(Dir, Box<Spec>, f32, Box<Spec>, f32),
}

impl Panes {
    /// The prototype's start layout (three machine sections). Used by the bench and the
    /// screenshot harness, which need fixed panes. The app itself starts `empty()`.
    pub fn new() -> Self {
        Self::build_start(true)
    }

    fn build_start(machine_sections: bool) -> Self {
        let now = Instant::now();
        let mut p = Self {
            sections: vec![],
            panes: BTreeMap::new(),
            focus: 0,
            next: 1,
            zoom: None,
            undo: vec![],
            mfocus: 0,
            thumb: Anim::new(0.0),
            sel: (1, 0),
            busy_until: now,
            scope: None,
            saved: [0; 4],
            ring_jump: true,
            by_choice: !machine_sections,
            kept: vec![],
        };
        use Spec::*;
        let col = |a, ga, b, gb| S(Dir::Col, Box::new(P(a)), ga, Box::new(P(b)), gb);
        let s2 = |d, a, ga, b, gb| S(d, Box::new(a), ga, Box::new(b), gb);
        // v2.1: cthulhu is column [Health, row [Runs, Chart]] so the chart is there from the start.
        // The mockup: cthulhu column [Health 1, Runs 1.25] at grow 1.15. v2.1 (coordinator) adds a Chart beside Runs.
        if machine_sections {
            p.add_section(0, s2(Dir::Col, P(Kind::Health), 1.0, s2(Dir::Row, P(Kind::Runs), 1.0, P(Kind::Chart), 1.0), 1.25), 1.15);
            p.add_section(1, col(Kind::Health, 1.0, Kind::Btop, 1.0), 1.0);
            p.add_section(2, P(Kind::Term), 0.9);
        }
        // the session's workspace tabs (WTABS specs), machine cthulhu
        let ws = [
            s2(Dir::Col, P(Kind::State), 0.42, s2(Dir::Row, P(Kind::Chart), 1.7, P(Kind::Runs), 1.0), 1.0),
            s2(Dir::Row, P(Kind::Batch), 1.25, P(Kind::Chart), 1.0),
            s2(Dir::Row, P(Kind::Runs), 1.0, s2(Dir::Col, P(Kind::Chart), 1.7, P(Kind::Term), 1.0), 1.5),
        ];
        for (t, spec) in ws.into_iter().enumerate() {
            let i = p.add_section(0, spec, 1.0);
            p.sections[i].ws = Some(t);
            p.saved[t + 1] = p.first_pane(i).unwrap_or(0);
        }
        p.focus = if machine_sections { p.first_pane(0).unwrap_or(0) } else { 0 };
        if let Some(f) = p.panes.get_mut(&p.focus) {
            f.focus.set(1.0);
        }
        p
    }

    /// ADR 0013: no Panes-view panes until the user opens one. The session view's
    /// workspace tabs are still built, since they only show when a run is opened.
    pub fn empty() -> Self {
        Self::build_start(false)
    }

    /// Open a pane by choice: into the machine's section if the Panes view has one,
    /// else in a new section for that machine. The new pane gets focus.
    pub fn open(&mut self, kind: Kind, machine: usize, now: Instant) -> Option<PaneId> {
        let sec = self.sections.iter().position(|s| s.ws.is_none() && s.closing.is_none() && s.machine == machine);
        match sec {
            Some(i) => {
                let target = self.section_of(self.focus).filter(|&f| f == i).map(|_| self.focus).or_else(|| self.first_pane(i))?;
                self.split(target, Dir::Row, kind, now)
            }
            None => {
                // New machine sections go before the session's workspace sections.
                let at = self.sections.iter().position(|s| s.ws.is_some()).unwrap_or(self.sections.len());
                let i = self.add_section(machine, Spec::P(kind), 1.0);
                let sec = self.sections.remove(i);
                self.sections.insert(at, sec);
                let id = self.first_pane(at)?;
                self.set_focus(id, now);
                Some(id)
            }
        }
    }

    /// The Panes view's sections, by machine name and pane kind, for saving.
    pub fn layout(&self) -> Layout {
        fn tree(p: &Panes, n: &Node) -> Option<Tree> {
            match &n.t {
                NodeT::Leaf(id) => p.panes.get(id).filter(|x| x.closing.is_none()).map(|x| Tree::Pane(x.kind)),
                NodeT::Split { dir, kids, .. } => {
                    let (a, b) = (tree(p, &kids[0]), tree(p, &kids[1]));
                    match (a, b) {
                        (Some(a), Some(b)) => Some(Tree::Split { dir: *dir, a: Box::new(a), a_grow: kids[0].grow.target(), b: Box::new(b), b_grow: kids[1].grow.target() }),
                        (a, b) => a.or(b),
                    }
                }
            }
        }
        let sections = self
            .sections
            .iter()
            .filter(|s| s.ws.is_none() && s.closing.is_none())
            .filter_map(|s| Some(SectionLayout { machine: crate::data::mname(s.machine).to_string(), grow: s.grow, tree: tree(self, &s.root)? }))
            .chain(self.kept.iter().cloned())
            .collect();
        Layout { sections }
    }

    /// Show the kept sections whose machine the app knows now (a device came online),
    /// so they are not saved twice.
    pub fn revive_kept(&mut self) {
        let (back, still): (Vec<_>, Vec<_>) = std::mem::take(&mut self.kept).into_iter().partition(|sl| crate::data::machine_index(&sl.machine).is_some());
        self.kept = still;
        for sl in back {
            if let Some(m) = crate::data::machine_index(&sl.machine) {
                self.add_section(m, spec(&sl.tree), sl.grow);
            }
        }
    }

    /// Replace the Panes view's sections with a saved layout. Sections for machines
    /// the app does not know are not shown, but `layout()` keeps them.
    pub fn restore(&mut self, l: &Layout) {
        let mut gone = vec![];
        self.sections.retain(|s| {
            if s.ws.is_none() {
                Panes::leaves(&s.root, &mut gone);
                false
            } else {
                true
            }
        });
        for id in gone {
            self.panes.remove(&id);
        }
        let mut at = 0;
        self.kept.clear();
        for sl in &l.sections {
            let Some(m) = crate::data::machine_index(&sl.machine) else {
                self.kept.push(sl.clone());
                continue;
            };
            let i = self.add_section(m, spec(&sl.tree), sl.grow);
            let sec = self.sections.remove(i);
            self.sections.insert(at, sec);
            at += 1;
        }
        self.focus = self.first_pane(0).filter(|_| at > 0).unwrap_or(0);
        if let Some(f) = self.panes.get_mut(&self.focus) {
            f.focus.set(1.0);
        }
    }

    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn new_pane(&mut self, kind: Kind, machine: usize) -> PaneId {
        let id = self.id();
        self.panes.insert(
            id,
            Pane {
                id,
                kind,
                machine,
                fade: Anim::new(1.0),
                scale: Anim::new(1.0),
                closing: None,
                body: Anim::new(1.0),
                morph: None,
                focus: Anim::new(0.0),
                stag: Anim::new(1.0),
                term: Term::boot(machine),
                pin: None,
            },
        );
        id
    }

    fn build(&mut self, s: Spec, machine: usize, grow: f32) -> Node {
        let id = self.id();
        match s {
            Spec::P(k) => {
                let p = self.new_pane(k, machine);
                Node { id, grow: Anim::new(grow), t: NodeT::Leaf(p) }
            }
            Spec::S(dir, a, ga, b, gb) => {
                let a = self.build(*a, machine, ga);
                let b = self.build(*b, machine, gb);
                Node { id, grow: Anim::new(grow), t: NodeT::Split { dir, kids: vec![a, b], dv: Anim::new(DV) } }
            }
        }
    }

    fn add_section(&mut self, machine: usize, spec: Spec, grow: f32) -> usize {
        let root = self.build(spec, machine, 1.0);
        let id = self.id();
        self.sections.push(Section { id, machine, root, grow, hide: Anim::new(0.0), area_op: Anim::new(1.0), swap: None, ws: None, closing: None });
        self.sections.len() - 1
    }

    pub fn busy(&mut self, until: Instant) {
        if until > self.busy_until {
            self.busy_until = until;
        }
    }

    // ---------- queries ----------

    pub fn leaves(node: &Node, out: &mut Vec<PaneId>) {
        match &node.t {
            NodeT::Leaf(p) => out.push(*p),
            NodeT::Split { kids, .. } => kids.iter().for_each(|k| Self::leaves(k, out)),
        }
    }
    pub fn first_pane(&self, sec: usize) -> Option<PaneId> {
        let mut v = vec![];
        Self::leaves(&self.sections.get(sec)?.root, &mut v);
        v.into_iter().find(|p| self.panes.get(p).is_some_and(|p| p.closing.is_none()))
    }
    pub fn section_of(&self, pane: PaneId) -> Option<usize> {
        self.sections.iter().position(|s| {
            let mut v = vec![];
            Self::leaves(&s.root, &mut v);
            v.contains(&pane)
        })
    }
    /// Is this section live in the current scope (Panes view filtered by the machine bar, or the session tab)?
    pub fn section_shown(&self, sec: usize) -> bool {
        let s = &self.sections[sec];
        if s.ws != self.scope {
            return false;
        }
        s.ws.is_some() || self.machine_shown(sec)
    }
    /// Panes view only: does the machine bar show this section?
    pub fn machine_shown(&self, sec: usize) -> bool {
        self.mfocus == 0 || self.sections[sec].machine + 1 == self.mfocus
    }
    pub fn ws_section(&self, tab: usize) -> Option<usize> {
        self.sections.iter().position(|s| s.ws == Some(tab))
    }
    /// Switch which trees are live (Panes view or a session tab), remembering focus per scope.
    pub fn set_scope(&mut self, scope: Option<usize>, now: Instant) {
        if scope == self.scope {
            return;
        }
        let slot = |s: Option<usize>| s.map(|t| t + 1).unwrap_or(0);
        self.saved[slot(self.scope)] = self.focus;
        self.unzoom_now();
        self.scope = scope;
        let want = self.saved[slot(scope)];
        let target = if self.visible().contains(&want) { Some(want) } else { self.visible().first().copied() };
        if let Some(t) = target {
            self.set_focus(t, now);
        }
    }
    /// A pane that lives outside every tree (the quick look chart).
    pub fn float_pane(&mut self, kind: Kind, machine: usize) -> PaneId {
        let id = self.new_pane(kind, machine);
        self.panes.get_mut(&id).unwrap().focus.set(1.0);
        id
    }
    /// Panes a user can see and focus, in tree order.
    pub fn visible(&self) -> Vec<PaneId> {
        let mut out = vec![];
        for (i, s) in self.sections.iter().enumerate() {
            if !self.section_shown(i) {
                continue;
            }
            let mut v = vec![];
            Self::leaves(&s.root, &mut v);
            for p in v {
                if self.panes.get(&p).is_some_and(|x| x.closing.is_none()) {
                    if let Some(z) = &self.zoom {
                        if z.rect.target() > 0.5 && self.section_of(z.pane) == Some(i) && z.pane != p {
                            continue;
                        }
                    }
                    out.push(p);
                }
            }
        }
        out
    }

    fn find_leaf(node: &mut Node, pane: PaneId) -> Option<&mut Node> {
        if matches!(node.t, NodeT::Leaf(p) if p == pane) {
            return Some(node);
        }
        if let NodeT::Split { kids, .. } = &mut node.t {
            for k in kids {
                if let Some(n) = Self::find_leaf(k, pane) {
                    return Some(n);
                }
            }
        }
        None
    }
    /// The split whose direct kid is `pane`'s leaf.
    fn find_parent(node: &mut Node, pane: PaneId) -> Option<&mut Node> {
        let hit = match &node.t {
            NodeT::Split { kids, .. } => kids.iter().any(|k| matches!(k.t, NodeT::Leaf(p) if p == pane)),
            _ => false,
        };
        if hit {
            return Some(node);
        }
        if let NodeT::Split { kids, .. } = &mut node.t {
            for k in kids {
                if let Some(n) = Self::find_parent(k, pane) {
                    return Some(n);
                }
            }
        }
        None
    }

    // ---------- operations ----------

    pub fn set_focus(&mut self, id: PaneId, now: Instant) {
        if id == self.focus || !self.panes.contains_key(&id) {
            return;
        }
        if let Some(p) = self.panes.get_mut(&self.focus) {
            p.focus.to(0.0, now, T_FOCUS, Ease::Linear);
        }
        if let Some(p) = self.panes.get_mut(&id) {
            p.focus.to(1.0, now, T_FOCUS, Ease::Linear);
        }
        self.focus = id;
        self.busy(now + crate::motion::dur(T_FOCUS));
    }

    /// The mockup's `split()`: the new pane grows from flex 0 to 1 and fades in.
    pub fn split(&mut self, pane: PaneId, dir: Dir, kind: Kind, now: Instant) -> Option<PaneId> {
        self.split_with(pane, dir, kind, None, None, now)
    }
    /// `split()` with the mockup's `opts`: another machine, or a terminal running an agent CLI.
    pub fn split_with(&mut self, pane: PaneId, dir: Dir, kind: Kind, machine: Option<usize>, agent: Option<usize>, now: Instant) -> Option<PaneId> {
        self.unzoom_now();
        let sec = self.section_of(pane)?;
        let machine = machine.unwrap_or(self.panes.get(&pane)?.machine);
        let np = self.new_pane(kind, machine);
        if let Some(a) = agent {
            self.panes.get_mut(&np).unwrap().term = Term::agent_boot(machine, a);
        }
        let (nid, lid) = (self.id(), self.id());
        {
            let p = self.panes.get_mut(&np).unwrap();
            p.fade.run(0.0, 1.0, now, T_CLOSE, Ease::Linear);
        }
        let leaf = Self::find_leaf(&mut self.sections[sec].root, pane)?;
        let placeholder = Node { id: 0, grow: Anim::new(1.0), t: NodeT::Leaf(0) };
        let mut old = std::mem::replace(leaf, placeholder);
        let grow = old.grow;
        old.grow = Anim::new(1.0);
        let mut g = Anim::new(0.0001);
        g.to(1.0, now, T_SPLIT, Ease::Spring);
        let new_leaf = Node { id: lid, grow: g, t: NodeT::Leaf(np) };
        *leaf = Node { id: nid, grow, t: NodeT::Split { dir, kids: vec![old, new_leaf], dv: Anim::new(DV) } };
        self.set_focus(np, now);
        self.busy(now + crate::motion::dur(T_SPLIT));
        Some(np)
    }

    /// The mockup's `closePane()`. Returns the closed pane's title, or the notice text.
    pub fn close(&mut self, pane: PaneId, now: Instant) -> Result<Kind, &'static str> {
        let sec = self.section_of(pane).ok_or("No pane")?;
        // If the sibling is itself still closing, finish that first.
        let sib_closing = Self::find_parent(&mut self.sections[sec].root, pane).and_then(|parent| {
            let NodeT::Split { kids, .. } = &parent.t else { unreachable!() };
            match kids.iter().find(|k| !matches!(k.t, NodeT::Leaf(p) if p == pane)).map(|k| &k.t) {
                Some(NodeT::Leaf(s)) if self.panes.get(s).is_some_and(|p| p.closing.is_some()) => Some(*s),
                _ => None,
            }
        });
        if let Some(s) = sib_closing {
            self.finalize_close(s);
        }
        if self.zoom.as_ref().is_some_and(|z| z.pane == pane) {
            self.unzoom_now();
        }
        // The only pane in its section: the section closes with it (ADR 0013: an empty board is normal).
        if Self::find_parent(&mut self.sections[sec].root, pane).is_none() {
            let p = self.panes.get(&pane).ok_or("No pane")?;
            let kind = p.kind;
            self.undo.push(UndoClose { kind, machine: p.machine, term: p.term.clone(), dir: Dir::Row, near: None, at: now });
            self.close_section(sec, now)?;
            return Ok(kind);
        }
        let parent = Self::find_parent(&mut self.sections[sec].root, pane).unwrap();
        let NodeT::Split { dir, kids, dv } = &mut parent.t else { unreachable!() };
        let dir = *dir;
        dv.to(0.0, now, T_CLOSE, Ease::Spring);
        let mut near = vec![];
        for k in kids.iter_mut() {
            if matches!(k.t, NodeT::Leaf(p) if p == pane) {
                k.grow.to(0.0001, now, T_SPLIT, Ease::Spring);
            } else {
                Self::leaves(k, &mut near);
            }
        }
        let p = self.panes.get_mut(&pane).unwrap();
        p.fade.to(0.0, now, T_CLOSE, Ease::Linear);
        p.scale.to(0.97, now, T_CLOSE, Ease::Spring);
        p.closing = Some(now + crate::motion::dur(T_CLOSE + Duration::from_millis(20)));
        let kind = p.kind;
        self.undo.push(UndoClose { kind, machine: p.machine, term: p.term.clone(), dir, near: Some(near[0]), at: now });
        if self.focus == pane {
            let f = near[0];
            self.focus = 0;
            self.set_focus(f, now);
        }
        self.busy(now + crate::motion::dur(T_SPLIT + Duration::from_millis(30)));
        Ok(kind)
    }

    fn finalize_close(&mut self, pane: PaneId) {
        let Some(sec) = self.section_of(pane) else { return };
        if let Some(parent) = Self::find_parent(&mut self.sections[sec].root, pane) {
            let NodeT::Split { kids, .. } = &mut parent.t else { return };
            let i = kids.iter().position(|k| matches!(k.t, NodeT::Leaf(p) if p == pane)).unwrap();
            kids.remove(i);
            let mut sib = kids.pop().unwrap();
            sib.grow = parent.grow;
            *parent = sib;
        }
        self.panes.remove(&pane);
    }

    pub fn undo_close(&mut self, now: Instant) -> bool {
        let Some(u) = self.undo.pop() else { return false };
        if now.saturating_duration_since(u.at) > Duration::from_secs(60) {
            return false;
        }
        let live = |p: &Self, id: PaneId| p.panes.get(&id).is_some_and(|x| x.closing.is_none()) && p.visible().contains(&id);
        let target = match u.near {
            Some(n) if live(self, n) => Some(n),
            Some(_) if live(self, self.focus) => Some(self.focus),
            _ => None,
        };
        let np = match target {
            Some(t) => self.split(t, u.dir, u.kind, now),
            None => self.open(u.kind, u.machine, now),
        };
        if let Some(np) = np {
            let p = self.panes.get_mut(&np).unwrap();
            p.machine = u.machine;
            p.term = u.term;
            true
        } else {
            false
        }
    }

    pub fn toggle_zoom(&mut self, now: Instant) {
        let state = self.zoom.as_ref().map(|z| z.rect.target() > 0.5);
        match state {
            Some(true) => self.unzoom(now),
            Some(false) => {
                let z = self.zoom.as_mut().unwrap();
                z.rect.to(1.0, now, T_ZOOM, Ease::Spring);
                z.others.to(0.0, now, T_ZOOM, Ease::Linear);
                self.busy(now + crate::motion::dur(T_ZOOM));
            }
            None => {
                let pane = self.focus;
                if !self.visible().contains(&pane) {
                    return;
                }
                let mut rect = Anim::new(0.0);
                rect.to(1.0, now, T_ZOOM, Ease::Spring);
                let mut others = Anim::new(1.0);
                others.to(0.0, now, T_ZOOM, Ease::Linear);
                self.zoom = Some(Zoom { pane, rect, others });
                self.busy(now + crate::motion::dur(T_ZOOM));
            }
        }
    }
    pub fn unzoom(&mut self, now: Instant) {
        if let Some(z) = &mut self.zoom {
            z.rect.to(0.0, now, T_ZOOM, Ease::Spring);
            z.others.to(1.0, now, T_ZOOM, Ease::Linear);
            self.busy(now + crate::motion::dur(T_ZOOM + Duration::from_millis(20)));
        }
    }
    pub fn zoomed(&self) -> bool {
        self.zoom.as_ref().is_some_and(|z| z.rect.target() > 0.5)
    }
    fn unzoom_now(&mut self) {
        self.zoom = None;
    }

    /// The mockup's `morphPane()`: body fades out (fast 160), kind swaps, fades back in.
    pub fn morph(&mut self, pane: PaneId, kind: Kind, now: Instant) {
        if let Some(p) = self.panes.get_mut(&pane) {
            p.body.to(0.0, now, T_FAST, Ease::Linear);
            p.morph = Some((kind, now + crate::motion::dur(T_FAST)));
            self.busy(now + crate::motion::dur(T_FAST * 2));
        }
    }

    /// The mockup's `focusMachine()`.
    /// Where a new pane goes when nothing says: the machine the bar shows, else the first.
    pub fn default_machine(&self) -> usize {
        self.mfocus.saturating_sub(1)
    }
    pub fn focus_machine(&mut self, k: usize, now: Instant) {
        self.mfocus = k;
        self.thumb.to(k as f32, now, T_FAST, Ease::Spring);
        // The prototype fills an empty machine with Health + btop; by choice, it stays empty.
        if k > 0 && !self.by_choice && !self.sections.iter().any(|s| s.ws.is_none() && s.machine == k - 1) {
            let i = self.add_section(k - 1, Spec::S(Dir::Col, Box::new(Spec::P(Kind::Health)), 1.0, Box::new(Spec::P(Kind::Btop)), 1.0), 1.0);
            self.sections[i].hide.set(1.0);
        }
        for i in 0..self.sections.len() {
            if self.sections[i].ws.is_some() {
                continue;
            }
            let target = if self.machine_shown(i) { 0.0 } else { 1.0 };
            self.sections[i].hide.to(target, now, T_SPLIT, Ease::Spring);
        }
        if let Some(i) = (0..self.sections.len()).find(|&i| self.section_shown(i)).filter(|_| self.scope.is_none()) {
            let keep = self.section_of(self.focus).is_some_and(|s| self.section_shown(s));
            if !keep {
                if let Some(f) = self.first_pane(i) {
                    self.set_focus(f, now);
                }
            }
        }
        self.busy(now + crate::motion::dur(T_SPLIT + Duration::from_millis(20)));
    }

    /// The mockup's add-section (SEC-08): column [Health, Terminal] growing in from flex 0; focus its first pane.
    pub fn add_machine_section(&mut self, m: usize, now: Instant) -> usize {
        let i = self.add_section(m, Spec::S(Dir::Col, Box::new(Spec::P(Kind::Health)), 1.0, Box::new(Spec::P(Kind::Term)), 1.0), 1.0);
        self.sections[i].hide.set(1.0);
        self.sections[i].hide.to(0.0, now, T_SPLIT, Ease::Spring);
        if !self.machine_shown(i) {
            self.mfocus = 0;
            self.thumb.to(0.0, now, T_FAST, Ease::Spring);
            for j in 0..self.sections.len() {
                if self.sections[j].ws.is_none() && j != i {
                    self.sections[j].hide.to(0.0, now, T_SPLIT, Ease::Spring);
                }
            }
        }
        if let Some(f) = self.first_pane(i) {
            self.set_focus(f, now);
        }
        self.busy(now + crate::motion::dur(T_SPLIT + Duration::from_millis(20)));
        i
    }
    /// Close a machine's section and all its panes (SEC-05): shrink to flex 0 and fade, then remove;
    /// focus the first pane left. The last section may close too: ADR 0013 makes the empty view normal.
    pub fn close_section(&mut self, sec: usize, now: Instant) -> Result<(), &'static str> {
        let s = self.sections.get_mut(sec).ok_or("No such section")?;
        s.hide.to(1.0, now, T_SPLIT, Ease::Spring);
        s.closing = Some(now + crate::motion::dur(T_SPLIT + Duration::from_millis(20)));
        let mut v = vec![];
        Self::leaves(&s.root, &mut v);
        if v.contains(&self.focus) {
            if let Some(i) = (0..self.sections.len()).find(|&i| i != sec && self.section_shown(i) && self.sections[i].closing.is_none()) {
                if let Some(f) = self.first_pane(i) {
                    self.set_focus(f, now);
                }
            }
        }
        self.busy(now + crate::motion::dur(T_SPLIT + Duration::from_millis(30)));
        Ok(())
    }

    /// The mockup's `setMachine()`: area fades to 25 %, data swaps, fades back.
    pub fn set_section_machine(&mut self, sec: usize, m: usize, now: Instant) -> bool {
        let Some(s) = self.sections.get_mut(sec) else { return false };
        if s.machine == m {
            return false;
        }
        s.area_op.to(0.25, now, T_FAST, Ease::Linear);
        s.swap = Some((m, now + crate::motion::dur(T_FAST)));
        self.busy(now + crate::motion::dur(T_FAST * 2));
        true
    }

    /// Stagger-in on entering the Panes view: each pane from opacity 0 and 10 px down, `in` 520, 55 ms apart.
    pub fn stagger(&mut self, now: Instant) {
        self.stagger_at(now);
    }
    /// Same, starting at `start` (may be in the future: the session's panes wait for the card expand).
    pub fn stagger_at(&mut self, now: Instant) {
        let v = self.visible();
        for (i, id) in v.iter().enumerate() {
            if let Some(p) = self.panes.get_mut(id) {
                p.stag.run(0.0, 1.0, now + crate::motion::dur(T_STAG) * i as u32, T_IN, Ease::Spring);
            }
        }
        self.busy(now + crate::motion::dur(T_STAG * v.len() as u32 + T_IN));
    }

    /// Run due steps. Returns true while anything is animating.
    pub fn tick(&mut self, now: Instant) -> bool {
        while let Some(i) = self.sections.iter().position(|s| s.closing.is_some_and(|t| t <= now)) {
            let s = self.sections.remove(i);
            let mut v = vec![];
            Self::leaves(&s.root, &mut v);
            for p in v {
                self.panes.remove(&p);
            }
        }
        let due: Vec<PaneId> = self.panes.values().filter(|p| p.closing.is_some_and(|t| t <= now)).map(|p| p.id).collect();
        for id in due {
            self.finalize_close(id);
        }
        let mut busy = vec![];
        for p in self.panes.values_mut() {
            if let Some((k, t)) = p.morph {
                if t <= now {
                    p.kind = k;
                    p.morph = None;
                    p.body.to(1.0, now, T_FAST, Ease::Linear);
                    busy.push(now + crate::motion::dur(T_FAST));
                }
            }
        }
        for i in 0..self.sections.len() {
            if let Some((m, t)) = self.sections[i].swap {
                if t <= now {
                    let s = &mut self.sections[i];
                    s.machine = m;
                    s.swap = None;
                    s.area_op.to(1.0, now, T_FAST, Ease::Linear);
                    let mut v = vec![];
                    Self::leaves(&s.root, &mut v);
                    for id in v {
                        if let Some(p) = self.panes.get_mut(&id) {
                            p.machine = m;
                            if p.kind == Kind::Term {
                                p.term = Term::boot(m);
                            }
                        }
                    }
                    busy.push(now + crate::motion::dur(T_FAST));
                }
            }
        }
        if self.zoom.as_ref().is_some_and(|z| z.rect.target() < 0.5 && !z.rect.active(now)) {
            self.zoom = None;
        }
        for b in busy {
            self.busy(b);
        }
        now < self.busy_until
    }

    /// The mockup's `focusDir()`, on the rects drawn last frame.
    pub fn focus_dir(&mut self, dx: f32, dy: f32, rect: &dyn Fn(PaneId) -> Option<(f32, f32, f32, f32)>, now: Instant) -> bool {
        let Some((x, y, w, h)) = rect(self.focus) else { return false };
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let mut best = None;
        let mut bs = f32::MAX;
        for p in self.visible() {
            if p == self.focus {
                continue;
            }
            let Some((qx, qy, qw, qh)) = rect(p) else { continue };
            let (ex, ey) = (qx + qw / 2.0 - cx, qy + qh / 2.0 - cy);
            let m = if dx != 0.0 { ex * dx } else { ey * dy };
            if m <= 4.0 {
                continue;
            }
            let s = m + 2.0 * if dx != 0.0 { ey.abs() } else { ex.abs() };
            if s < bs {
                bs = s;
                best = Some(p);
            }
        }
        if let Some(b) = best {
            self.set_focus(b, now);
            true
        } else {
            false
        }
    }

    /// Typing into a focused terminal (the mockup's `termKey`). Returns Some(Btop) if the command asks for it.
    pub fn term_key(&mut self, pane: PaneId, key: &str, ch: Option<&str>) -> Option<Kind> {
        let p = self.panes.get_mut(&pane)?;
        let m = p.machine;
        let t = &mut p.term;
        match key {
            "enter" => {
                let cmd = t.buf.trim().to_string();
                let mut l = t.prompt_line(m);
                l.push(seg(std::mem::take(&mut t.buf), FG));
                t.lines.push(l);
                if let Some(a) = t.agent {
                    if !cmd.is_empty() {
                        t.lines.push(vec![seg(format!("(mockup) {} would answer here.", crate::data::AGENTS[a].1), ANSI[8])]);
                    }
                    return None;
                }
                match cmd.as_str() {
                    "" => {}
                    "clear" => t.lines.clear(),
                    "btop" => return Some(Kind::Btop),
                    "ls" => t.lines.push(vec![seg("configs/", ANSI[4]), seg("  ", FG), seg("src/", ANSI[4]), seg("  pyproject.toml", FG)]),
                    c => {
                        if let Some(a) = crate::data::AGENTS.iter().position(|x| x.0 == c) {
                            t.lines.pop();
                            t.start_agent(m, a);
                        } else {
                            t.lines.push(vec![seg(format!("zsh: command not found: {c}"), ANSI[1])])
                        }
                    }
                }
            }
            "backspace" => {
                t.buf.pop();
            }
            _ => {
                let ch = ch?;
                if ch.chars().any(|c| c.is_control()) {
                    return None;
                }
                t.buf.push_str(ch);
            }
        }
        None
    }
}

/// Pane title, with a terminal's agent name (the mockup's `KIND.term[1]`).
pub fn pane_title(p: &Pane, sel: (usize, usize)) -> String {
    match (p.kind, p.term.agent) {
        (Kind::Term, Some(a)) => crate::data::AGENTS[a].1.into(),
        _ => title(p.kind, sel),
    }
}

/// Pane title (the mockup's `KIND[kind][1]`).
pub fn title(kind: Kind, sel: (usize, usize)) -> String {
    match kind {
        Kind::Health => "Health".into(),
        Kind::Runs => "Runs".into(),
        Kind::Chart => format!("{}-s{}", crate::chart::ARMS[sel.0], sel.1 + 1),
        Kind::Btop => "btop".into(),
        Kind::Term => "Terminal".into(),
        Kind::State => "State".into(),
        Kind::Batch => "Batch b03".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Panes the user can see in the Panes view (not the session's workspace tabs).
    fn panes_view_kinds(p: &Panes) -> Vec<(usize, Kind)> {
        let mut out = vec![];
        for s in p.sections.iter().filter(|s| s.ws.is_none() && s.closing.is_none()) {
            let mut v = vec![];
            Panes::leaves(&s.root, &mut v);
            out.extend(v.iter().map(|id| (p.panes[id].machine, p.panes[id].kind)));
        }
        out
    }

    #[test]
    fn the_app_starts_with_no_panes_open() {
        let p = Panes::empty();
        assert!(panes_view_kinds(&p).is_empty());
    }

    #[test]
    fn opening_a_pane_creates_its_machine_section_then_splits_inside_it() {
        let now = Instant::now();
        let mut p = Panes::empty();
        let runs = p.open(Kind::Runs, 0, now).unwrap();
        assert_eq!(panes_view_kinds(&p), vec![(0, Kind::Runs)]);
        assert_eq!(p.focus, runs);

        let chart = p.open(Kind::Chart, 0, now).unwrap();
        assert_eq!(panes_view_kinds(&p), vec![(0, Kind::Runs), (0, Kind::Chart)]);
        assert_eq!(p.focus, chart);
        assert_eq!(p.sections.iter().filter(|s| s.ws.is_none()).count(), 1);

        p.open(Kind::Term, 2, now).unwrap();
        assert_eq!(p.sections.iter().filter(|s| s.ws.is_none()).count(), 2);
    }

    #[test]
    fn a_saved_layout_comes_back_the_same() {
        let now = Instant::now();
        let mut p = Panes::empty();
        p.open(Kind::Runs, 0, now);
        p.open(Kind::Chart, 0, now);
        p.open(Kind::Health, 1, now);
        let saved = p.layout();
        assert_eq!(saved.sections.len(), 2);
        assert_eq!(saved.sections[0].machine, "cthulhu");
        assert!(matches!(&saved.sections[0].tree, Tree::Split { dir: Dir::Row, a, b, .. }
            if **a == Tree::Pane(Kind::Runs) && **b == Tree::Pane(Kind::Chart)));

        let json = serde_json::to_string(&saved).unwrap();
        let mut q = Panes::empty();
        q.restore(&serde_json::from_str(&json).unwrap());
        assert_eq!(panes_view_kinds(&q), vec![(0, Kind::Runs), (0, Kind::Chart), (1, Kind::Health)]);
        assert_eq!(q.layout(), saved);
    }

    #[test]
    fn closing_a_machine_section_closes_all_its_panes_even_the_last_one() {
        let now = Instant::now();
        let mut p = Panes::empty();
        p.open(Kind::Runs, 0, now);
        p.open(Kind::Chart, 0, now);
        p.open(Kind::Health, 1, now);
        let cthulhu = p.sections.iter().position(|s| s.ws.is_none() && s.machine == 0).unwrap();
        assert!(p.close_section(cthulhu, now).is_ok());
        p.tick(now + Duration::from_secs(2));
        assert_eq!(panes_view_kinds(&p), vec![(1, Kind::Health)]);

        let last = p.sections.iter().position(|s| s.ws.is_none()).unwrap();
        assert!(p.close_section(last, now).is_ok());
        p.tick(now + Duration::from_secs(4));
        assert!(panes_view_kinds(&p).is_empty());
        assert!(p.layout().sections.is_empty());
    }

    #[test]
    fn closing_panes_one_by_one_empties_the_board_and_undo_brings_the_last_back() {
        let now = Instant::now();
        let mut p = Panes::empty();
        let runs = p.open(Kind::Runs, 0, now).unwrap();
        let chart = p.open(Kind::Chart, 0, now).unwrap();
        let health = p.open(Kind::Health, 1, now).unwrap();

        assert_eq!(p.close(chart, now), Ok(Kind::Chart));
        p.tick(now + Duration::from_secs(1));
        assert_eq!(panes_view_kinds(&p), vec![(0, Kind::Runs), (1, Kind::Health)]);

        // Each is now the only pane in its section.
        assert_eq!(p.close(runs, now), Ok(Kind::Runs));
        p.tick(now + Duration::from_secs(2));
        assert_eq!(panes_view_kinds(&p), vec![(1, Kind::Health)]);
        assert_eq!(p.close(health, now), Ok(Kind::Health));
        p.tick(now + Duration::from_secs(3));
        assert!(panes_view_kinds(&p).is_empty());
        assert!(p.layout().sections.is_empty());

        assert!(p.undo_close(now + Duration::from_secs(4)));
        assert_eq!(panes_view_kinds(&p), vec![(1, Kind::Health)]);
    }

    #[test]
    fn nested_splits_and_their_sizes_come_back_the_same() {
        let tree = Tree::Split {
            dir: Dir::Col,
            a: Box::new(Tree::Pane(Kind::Health)),
            a_grow: 0.42,
            b: Box::new(Tree::Split { dir: Dir::Row, a: Box::new(Tree::Pane(Kind::Chart)), a_grow: 1.7, b: Box::new(Tree::Pane(Kind::Runs)), b_grow: 1.0 }),
            b_grow: 1.0,
        };
        let l = Layout { sections: vec![SectionLayout { machine: "rosie".into(), grow: 1.25, tree }] };
        let mut p = Panes::empty();
        p.restore(&l);
        assert_eq!(panes_view_kinds(&p), vec![(1, Kind::Health), (1, Kind::Chart), (1, Kind::Runs)]);
        assert_eq!(p.layout(), l);
    }

    #[test]
    fn a_section_for_an_unknown_machine_is_kept_in_the_saved_layout() {
        let gone = SectionLayout { machine: "gone-box".into(), grow: 1.0, tree: Tree::Pane(Kind::Health) };
        let l = Layout { sections: vec![gone.clone()] };
        let mut p = Panes::empty();
        p.restore(&l);
        p.open(Kind::Runs, 0, Instant::now());
        let saved = p.layout();
        assert_eq!(saved.sections.len(), 2);
        assert_eq!(saved.sections[1], gone);
    }

    #[test]
    fn a_kept_section_comes_back_once_when_its_machine_appears() {
        let gone = SectionLayout { machine: "gone-box".into(), grow: 1.0, tree: Tree::Pane(Kind::Health) };
        let mut p = Panes::empty();
        p.restore(&Layout { sections: vec![gone] });
        let mut ms = crate::data::machines();
        let mut extra = crate::data::machines().remove(0);
        extra.name = "gone-box";
        ms.push(extra);
        crate::data::set_mnames(&ms);
        p.revive_kept();
        assert_eq!(panes_view_kinds(&p), vec![(3, Kind::Health)]);
        let names: Vec<String> = p.layout().sections.into_iter().map(|s| s.machine).collect();
        assert_eq!(names, vec!["gone-box".to_string()]);
    }

    #[test]
    fn picking_a_machine_with_no_panes_opens_nothing_and_new_panes_go_there() {
        let now = Instant::now();
        let mut p = Panes::empty();
        p.focus_machine(2, now); // the bar's 2 = machine 1 (rosie)
        assert!(panes_view_kinds(&p).is_empty());
        assert_eq!(p.default_machine(), 1);
        p.focus_machine(0, now);
        assert_eq!(p.default_machine(), 0);
    }

    #[test]
    fn a_layout_for_an_unknown_machine_is_skipped() {
        let l = Layout { sections: vec![SectionLayout { machine: "gone-box".into(), grow: 1.0, tree: Tree::Pane(Kind::Health) }] };
        let mut p = Panes::empty();
        p.restore(&l);
        assert!(panes_view_kinds(&p).is_empty());
    }
}
