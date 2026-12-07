//! The window: top bar, machine bar, the Panes and Agents views, ⌘K palette,
//! notices, the section machine menu, and the F12 perf overlay.
//! Pane rendering lives in `view_panes.rs` / `kinds.rs` / `view_chart.rs`,
//! the board in `view_board.rs`.

pub use crate::theme::*;

use crate::board::{self, Board, Col};
use crate::chart::{self, Series};
use crate::data::{self, Machine, NAMES, RunRow, Rnd};
use crate::metrics::{self, SharedMetrics};
use crate::motion::{Anim, Ease, T_FAST, T_PAL, T_VIEW, ease, lerp, progress};
use crate::panes::{Dir, Kind, PaneId, Panes};
use crate::widgets::{BoundsMap, rec};
use gpui::{
    AnyElement, Bounds, BoxShadow, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels,
    SharedString, Window, div, point, prelude::*, px,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewKind {
    Panes,
    Agents,
    /// an opened run (v2.1), shown where the board is
    Session,
}

/// Keys for bounds recorded during prepaint (read next frame and by input handlers).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BKey {
    /// a pane's slot in its split tree
    Slot(PaneId),
    /// a pane's body (below the title bar)
    Body(PaneId),
    /// a split-tree node
    Node(u32),
    /// a section's pane area
    Area(u32),
    /// a section's machine chip
    Chip(u32),
}

// ---- palette ----
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Panes,
    Agents,
    Overlay,
    ResetBoard,
    ResetChart,
    FocusNext,
    PanBench,
    SplitRight,
    SplitDown,
    ClosePane,
    UndoClose,
    Zoom,
    Btop,
    Machine(usize),
    ResetPanes,
    AnimBench,
    QuickLook,
    /// open a run from the palette (`~` items)
    Open(&'static str),
}
pub fn actions() -> Vec<(Act, &'static str, &'static str, String)> {
    vec![
        (Act::Panes, "Switch to Panes", "view.panes", format!("{VMOD}1")),
        (Act::Agents, "Switch to Agents", "view.agents", format!("{VMOD}2")),
        (Act::SplitRight, "Split right", "pane.split_right", format!("{MOD}D")),
        (Act::SplitDown, "Split down", "pane.split_down", format!("{MOD}Shift D")),
        (Act::ClosePane, "Close pane", "pane.close", format!("{MOD}W")),
        (Act::UndoClose, "Reopen closed pane", "pane.undo_close", format!("{MOD}Shift T")),
        (Act::Zoom, "Zoom pane", "pane.zoom", format!("{MOD}Shift ↵")),
        (Act::Btop, "Health ⇄ btop", "pane.morph", String::new()),
        (Act::QuickLook, "Quick look", "client.quick_look", format!("{MOD}Y")),
        (Act::FocusNext, "Focus next pane", "pane.focus_next", format!("{MOD}→")),
        (Act::Machine(0), "Show all machines", "machine.all", "Ctrl 1".into()),
        (Act::Machine(1), "Show cthulhu", "machine.cthulhu", "Ctrl 2".into()),
        (Act::Machine(2), "Show rosie", "machine.rosie", "Ctrl 3".into()),
        (Act::Machine(3), "Show nyarlathotep", "machine.nyarlathotep", "Ctrl 4".into()),
        (Act::Overlay, "Toggle perf overlay", "debug.perf_overlay", "F12".into()),
        (Act::ResetBoard, "Reset board", "board.reset", String::new()),
        (Act::ResetPanes, "Reset panes", "panes.reset", String::new()),
        (Act::ResetChart, "Reset chart view", "chart.reset", "dbl-click".into()),
        (Act::PanBench, "Run chart pan benchmark", "bench.pan", String::new()),
        (Act::AnimBench, "Run animation benchmark", "bench.anim", String::new()),
    ]
}
fn matches(q: &str, s: &str) -> bool {
    let q = q.to_lowercase();
    let s = s.to_lowercase();
    if s.contains(&q) {
        return true;
    }
    let mut it = s.chars();
    q.chars().all(|ch| it.any(|c| c == ch))
}

pub struct Palette {
    pub query: String,
    pub sel: usize,
    pub opened: Instant,
}

pub enum Undo {
    Card(board::Card, usize),
    Pane,
}

pub struct Notice {
    pub text: String,
    pub undo: Option<Undo>,
    pub start: Instant,
    #[allow(dead_code)]
    pub dur: Duration,
}

/// Per chart pane: what the canvas learned this frame, for next frame's labels and input.
#[derive(Default)]
pub struct ChartCache {
    pub plot: Bounds<Pixels>,
    pub cols: Vec<chart::Col>,
    pub y_range: (f32, f32),
    pub end_y: [Option<f32>; 2],
    pub end_v: [f32; 2],
    pub hover: Option<(f64, [Option<f32>; 2])>,
}

pub struct ChartState {
    pub view: chart::View,
    pub hover: Option<(PaneId, f32)>,
    pub drag: Option<(PaneId, f32, chart::View)>,
}

pub struct DvDrag {
    pub sec: usize,
    pub node: u32,
    pub row: bool,
    pub start: f32,
    pub sa: f32,
    pub tot: f32,
    pub sum: f32,
}

pub struct Shell {
    pub focus: FocusHandle,
    pub view: ViewKind,
    /// 0 = Panes shown, 1 = Agents shown: opacity (linear) and slide (spring)
    pub view_op: Anim,
    pub view_slide: Anim,
    pub seg_t: Anim,
    pub machines: Vec<Machine>,
    pub net: Vec<Vec<f32>>,
    rnd: Rnd,
    pub runs: Vec<Vec<RunRow>>,
    pub series: Arc<Series>,
    pub chart: ChartState,
    pub cache: Rc<RefCell<HashMap<PaneId, ChartCache>>>,
    pub panes: Panes,
    pub bounds: BoundsMap<BKey>,
    pub dv_drag: Option<DvDrag>,
    pub menu: Option<usize>,
    pub board: Board,
    pub rng: u64,
    pub palette: Option<Palette>,
    pub overlay: bool,
    pub notice: Option<Notice>,
    pub metrics: SharedMetrics,
    pub adapter: String,
    pub rss: f64,
    pub hover_x: Option<&'static str>,
    /// cards removed from view while their ghost falls (slot kept until 24 %)
    pub hidden: Vec<&'static str>,
    /// on-screen bounds of some buttons, for the bench to click through the real input path
    pub hits: BoundsMap<String>,
    pub backend: String,
    // ---- v2.1: the session view ----
    pub session: Option<crate::view_session::SessionUi>,
    pub ex: Option<crate::view_session::Expand>,
    /// session layer opacity; the board's fade while a session is open; the machine bar's and crumb's fades
    pub sess_on: Anim,
    pub board_off: Anim,
    pub mbar_off: Anim,
    pub crumb: Anim,
    pub ql: Option<PaneId>,
    pub ql_open: bool,
    pub ql_op: Anim,
    pub ql_sc: Anim,
    /// window size, refreshed every frame
    pub viewport: (f32, f32),
}

impl Shell {
    pub fn new(series: Arc<Series>, metrics: SharedMetrics, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let adapter = window
            .gpu_specs()
            .map(|g| format!("{} ({}{})", g.device_name, g.driver_name, if g.is_software_emulated { ", software" } else { "" }))
            .unwrap_or_else(|| "unknown".into());
        eprintln!("window open; gpu: {adapter}; backend: {}", crate::backend_name());
        // The mockup's 1 s drift.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let ok = this
                    .update(cx, |s, cx| {
                        data::drift(&mut s.machines, &mut s.rnd);
                        for n in &mut s.net {
                            let last = *n.last().unwrap();
                            n.push((last + (s.rnd.next() - 0.5) * 3.0).max(0.5));
                            n.remove(0);
                        }
                        s.rss = metrics::rss_mb();
                        cx.notify();
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        })
        .detach();
        let mut rnd = Rnd(7);
        let net = (0..NAMES.len())
            .map(|_| (0..240).map(|i| 4.0 + 3.0 * (i as f32 / 7.0).sin() + rnd.next() * 2.0).collect())
            .collect();
        let runs = (0..NAMES.len()).map(|m| data::machine_runs(m, &series)).collect();
        // Start as if the app had been open for half a minute, so the sparklines have shape.
        let mut machines = data::machines();
        for _ in 0..data::HIST {
            data::drift(&mut machines, &mut rnd);
        }
        Self {
            focus,
            view: ViewKind::Panes,
            view_op: Anim::new(0.0),
            view_slide: Anim::new(0.0),
            seg_t: Anim::new(0.0),
            machines,
            net,
            rnd,
            runs,
            series,
            chart: ChartState { view: chart::View::default(), hover: None, drag: None },
            cache: Default::default(),
            panes: Panes::new(),
            bounds: Default::default(),
            dv_drag: None,
            menu: None,
            board: Board::new(),
            rng: 0xA5A5_1234_5555_7777,
            palette: None,
            overlay: false,
            notice: None,
            metrics,
            adapter,
            rss: metrics::rss_mb(),
            hover_x: None,
            hidden: vec![],
            hits: Default::default(),
            backend: crate::backend_name(),
            session: None,
            ex: None,
            sess_on: Anim::new(0.0),
            board_off: Anim::new(0.0),
            mbar_off: Anim::new(0.0),
            crumb: Anim::new(0.0),
            ql: None,
            ql_open: false,
            ql_op: Anim::new(0.0),
            ql_sc: Anim::new(0.0),
            viewport: (1440.0, 900.0),
        }
    }

    pub fn input(&self) {
        self.metrics.borrow_mut().input(Instant::now());
    }
    /// An input that starts an animation: also timed to its first visible motion.
    pub fn motion(&self) {
        let now = Instant::now();
        let mut m = self.metrics.borrow_mut();
        m.input(now);
        m.motion_input(now);
    }

    pub fn set_view(&mut self, v: ViewKind) {
        if self.view == v {
            return;
        }
        if self.view == ViewKind::Session {
            self.leave_session_quiet();
        }
        let now = Instant::now();
        self.view = v;
        let t = if v == ViewKind::Panes { 0.0 } else { 1.0 };
        self.view_op.to(t, now, T_VIEW, Ease::Linear);
        self.view_slide.to(t, now, T_VIEW, Ease::Spring);
        self.seg_t.to(t, now, T_FAST, Ease::Spring);
        self.menu = None;
        if v == ViewKind::Panes {
            self.panes.stagger(now);
        }
    }

    pub fn notify_text(&mut self, text: String, undo: Option<Undo>, dur: Duration, cx: &mut Context<Self>) {
        let start = Instant::now();
        self.notice = Some(Notice { text, undo, start, dur });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(dur).await;
            this.update(cx, |s, cx| {
                if s.notice.as_ref().is_some_and(|n| n.start == start) {
                    s.notice = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // ---- pane actions (keys, tools, palette) ----

    pub fn split(&mut self, dir: Dir, kind: Kind) {
        let f = self.panes.focus;
        self.panes.split(f, dir, kind, Instant::now());
    }
    pub fn close_focused(&mut self, cx: &mut Context<Self>) {
        let f = self.panes.focus;
        self.close(f, cx);
    }
    pub fn close(&mut self, id: PaneId, cx: &mut Context<Self>) {
        let sel = self.panes.sel;
        match self.panes.close(id, Instant::now()) {
            Ok(kind) => {
                let t = crate::panes::title(kind, sel);
                self.notify_text(format!("Closed {t}"), Some(Undo::Pane), Duration::from_millis(3200), cx);
            }
            Err(msg) => self.notify_text(msg.into(), None, Duration::from_millis(3200), cx),
        }
    }
    pub fn toggle_btop(&mut self, id: PaneId) {
        let Some(p) = self.panes.panes.get(&id) else { return };
        let to = match p.morph.map(|m| m.0).unwrap_or(p.kind) {
            Kind::Health => Kind::Btop,
            Kind::Btop => Kind::Health,
            _ => return,
        };
        self.panes.morph(id, to, Instant::now());
    }
    pub fn focus_machine(&mut self, k: usize) {
        self.panes.focus_machine(k, Instant::now());
    }
    pub fn focus_dir(&mut self, dx: f32, dy: f32) {
        let b = self.bounds.borrow().clone();
        let rect = |p: PaneId| b.get(&BKey::Slot(p)).map(|r| (f32::from(r.origin.x), f32::from(r.origin.y), f32::from(r.size.width), f32::from(r.size.height)));
        self.panes.focus_dir(dx, dy, &rect, Instant::now());
    }
    /// Pane operations act on the live trees: the Panes view's, or the open session tab's.
    pub fn panes_live(&self) -> bool {
        match self.view {
            ViewKind::Panes => true,
            ViewKind::Session => self.ex.is_none(),
            ViewKind::Agents => false,
        }
    }
    pub fn reset_panes(&mut self) {
        if self.view == ViewKind::Session {
            self.view = ViewKind::Agents;
        }
        self.session = None;
        self.ex = None;
        self.hidden.clear();
        for a in [&mut self.sess_on, &mut self.board_off, &mut self.mbar_off, &mut self.crumb, &mut self.ql_op, &mut self.ql_sc] {
            a.set(0.0);
        }
        self.ql = None;
        self.ql_open = false;
        self.panes = Panes::new();
        self.cache.borrow_mut().clear();
        self.chart.hover = None;
        self.chart.drag = None;
    }
    /// Make sure a Chart pane exists (split right from cthulhu's Runs, like its pane tool). For the benches.
    pub fn ensure_chart(&mut self) -> Option<PaneId> {
        let vis = self.panes.visible();
        if let Some(p) = vis.iter().find(|p| self.panes.panes[p].kind == Kind::Chart) {
            return Some(*p);
        }
        let runs = *vis.iter().find(|p| self.panes.panes[p].kind == Kind::Runs && self.panes.panes[p].machine == 0)?;
        self.panes.set_focus(runs, Instant::now());
        self.panes.split(runs, Dir::Row, Kind::Chart, Instant::now())
    }
    pub fn chart_bounds(&self) -> Option<Bounds<Pixels>> {
        let c = self.cache.borrow();
        self.panes.visible().into_iter().filter(|p| self.panes.panes[p].kind == Kind::Chart).find_map(|p| c.get(&p).map(|c| c.plot))
    }

    pub fn run(&mut self, a: Act, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(a, Act::Overlay | Act::ResetBoard | Act::PanBench | Act::AnimBench) {
            self.motion();
        }
        let in_panes = self.panes_live();
        match a {
            Act::Panes => self.set_view(ViewKind::Panes),
            Act::Agents => self.set_view(ViewKind::Agents),
            Act::Overlay => self.overlay = !self.overlay,
            Act::ResetBoard => {
                self.board = Board::new();
                self.notice = None;
            }
            Act::ResetPanes => self.reset_panes(),
            Act::ResetChart => self.chart.view = chart::View::default(),
            Act::FocusNext => {
                let v = self.panes.visible();
                if let Some(i) = v.iter().position(|p| *p == self.panes.focus) {
                    self.panes.set_focus(v[(i + 1) % v.len()], Instant::now());
                }
            }
            Act::SplitRight if in_panes => self.split(Dir::Row, Kind::Chart),
            Act::SplitDown if in_panes => self.split(Dir::Col, Kind::Term),
            Act::ClosePane if in_panes => self.close_focused(cx),
            Act::UndoClose if in_panes => {
                self.panes.undo_close(Instant::now());
            }
            Act::Zoom if in_panes => self.panes.toggle_zoom(Instant::now()),
            Act::Btop if in_panes => {
                let f = self.panes.focus;
                self.toggle_btop(f)
            }
            Act::Machine(k) if self.view != ViewKind::Session => self.focus_machine(k),
            Act::QuickLook => self.toggle_quick_look(),
            Act::Open(id) => {
                if self.view == ViewKind::Session {
                    // like the mockup: back to the board first, then open the other run
                    self.leave_session_quiet();
                    self.view = ViewKind::Agents;
                }
                self.open_session(id, cx);
            }
            Act::PanBench => {
                self.set_view(ViewKind::Panes);
                self.ensure_chart();
                crate::bench::start_pan_only(window, cx);
            }
            Act::AnimBench => {
                self.set_view(ViewKind::Panes);
                crate::bench::start_anim_only(window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    // ---- board actions ----
    pub fn approve(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some(card) = self.board.cards.iter_mut().find(|c| c.id == id) else { return };
        if card.approved || card.gate.is_none() {
            return;
        }
        card.approved = true;
        cx.notify();
        // Mockup: the button shows "Approved" for fast+180 ms, then the card flies.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(T_FAST + Duration::from_millis(180)).await;
            this.update(cx, |s, cx| {
                let now = Instant::now();
                s.board.flip(now, Some(id), |b| {
                    if let Some(i) = b.cards.iter().position(|c| c.id == id) {
                        let mut c = b.cards.remove(i);
                        c.gate = None;
                        c.col = Col::Working;
                        c.state = "Approved · agent is on it".into();
                        b.cards.insert(0, c);
                    }
                });
                s.notify_text("✓ Approved · loop.gate.approve".into(), None, Duration::from_secs(3), cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn deny(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.board.flip(now, Some(id), |b| {
            if let Some(i) = b.cards.iter().position(|c| c.id == id) {
                let mut c = b.cards.remove(i);
                c.gate = None;
                c.col = Col::Working;
                c.state = "Denied · agent will propose another plan".into();
                b.cards.insert(0, c);
            }
        });
        cx.notify();
    }

    pub fn delete(&mut self, id: &'static str, window: &Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let vis = self.board.visuals(now);
        let Some(idx) = self.board.cards.iter().position(|c| c.id == id) else { return };
        let Some(r) = vis.get(id).copied() else { return };
        let card = self.board.cards[idx].clone();
        let dir = if board::rand01(&mut self.rng) < 0.5 { -1.0 } else { 1.0 };
        let win_h = f32::from(window.viewport_size().height);
        let ghost = board::Ghost {
            q_lines: self.board.lines(id),
            card: card.clone(),
            from: r,
            start: now,
            dir,
            rot_deg: dir * (10.0 + board::rand01(&mut self.rng) * 12.0),
            drift: dir * (20.0 + board::rand01(&mut self.rng) * 50.0),
            fall: win_h - r.y + 60.0,
        };
        self.board.ghosts.push(ghost);
        self.board.anims.remove(id);
        self.hover_x = None;
        let text = format!("Deleted “{}” · loop.delete", trunc(card.q, 36));
        self.notify_text(text, Some(Undo::Card(card, idx)), Duration::from_secs(5), cx);
        self.board.hovered = None;
        self.hidden.push(id);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(board::Ghost::dur().mul_f32(0.24)).await;
            this.update(cx, |s, cx| {
                s.board.flip(Instant::now(), None, |b| b.cards.retain(|c| c.id != id));
                s.hidden.retain(|h| *h != id);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let Some(n) = self.notice.take() else { return };
        match n.undo {
            Some(Undo::Card(card, idx)) => {
                if self.board.cards.iter().any(|c| c.id == card.id) {
                    return;
                }
                let id = card.id;
                let now = Instant::now();
                self.board.flip(now, None, |b| {
                    let i = idx.min(b.cards.len());
                    b.cards.insert(i, card);
                });
                self.board.anims.insert(id, board::Anim { kind: board::AnimKind::DropIn, start: now, from: board::Rect::default() });
            }
            Some(Undo::Pane) => {
                self.motion();
                self.panes.undo_close(Instant::now());
            }
            None => {}
        }
        cx.notify();
    }

    // ---- input ----
    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let m = k.modifiers;
        let key = k.key.to_lowercase();
        let cmd = m.control || m.platform;
        self.input();
        let list = self.filtered();
        if let Some(p) = &mut self.palette {
            match key.as_str() {
                "escape" => self.palette = None,
                "up" => p.sel = p.sel.saturating_sub(1),
                "down" => p.sel += 1,
                "enter" => {
                    if let Some(a) = list.get(p.sel.min(list.len().saturating_sub(1))) {
                        let a = a.0;
                        self.palette = None;
                        self.run(a, window, cx);
                    }
                }
                "backspace" => {
                    p.query.pop();
                    p.sel = 0;
                }
                "k" if cmd => self.palette = None,
                _ => {
                    if !cmd && !m.alt {
                        if let Some(ch) = &k.key_char {
                            if !ch.chars().any(|c| c.is_control()) {
                                p.query.push_str(ch);
                                p.sel = 0;
                            }
                        }
                    }
                }
            }
            cx.notify();
            return;
        }
        if self.menu.is_some() && key == "escape" {
            self.menu = None;
            cx.notify();
            return;
        }
        // view switch: ⌘1/⌘2 on Mac, Alt+1/Alt+2 elsewhere (Ctrl+digit is the machine bar, as in the mockup)
        let vmod = if cfg!(target_os = "macos") { m.platform && !m.control } else { m.alt && !m.control };
        let digit = key.parse::<usize>().ok().filter(|d| (1..=9).contains(d));
        // in a session the same keys pick the workspace tab (mockup: ⌘1..3 -> goW)
        if vmod && self.view == ViewKind::Session && matches!(digit, Some(1..=3)) {
            self.motion();
            self.go_tab(digit.unwrap() - 1);
            cx.notify();
            return;
        }
        if vmod && matches!(digit, Some(1 | 2)) {
            self.motion();
            self.set_view(if digit == Some(1) { ViewKind::Panes } else { ViewKind::Agents });
            cx.notify();
            return;
        }
        if m.control && !m.alt && !m.shift && self.view != ViewKind::Session {
            if let Some(d @ 1..=4) = digit {
                self.motion();
                self.focus_machine(d - 1);
                cx.notify();
                return;
            }
        }
        let in_panes = self.panes_live();
        let in_sess = self.view == ViewKind::Session && self.ex.is_none();
        let handled = match (cmd, m.shift, key.as_str()) {
            (true, false, "y") => {
                self.motion();
                self.toggle_quick_look();
                true
            }
            (true, true, "[" | "{") if in_sess => {
                self.motion();
                self.tab_step(-1);
                true
            }
            (true, true, "]" | "}") if in_sess => {
                self.motion();
                self.tab_step(1);
                true
            }
            (false, _, "escape") if self.ql_open => {
                self.motion();
                self.toggle_quick_look();
                true
            }
            (true, false, "k") => {
                self.palette = Some(Palette { query: String::new(), sel: 0, opened: Instant::now() });
                true
            }
            (true, false, "z") => {
                self.undo(cx);
                true
            }
            (_, _, "f12") => {
                self.overlay = !self.overlay;
                true
            }
            (true, sh, "d") if in_panes => {
                self.motion();
                if sh { self.split(Dir::Col, Kind::Term) } else { self.split(Dir::Row, Kind::Chart) }
                true
            }
            (true, false, "w") if in_panes => {
                self.motion();
                self.close_focused(cx);
                true
            }
            (true, true, "t") if in_panes => {
                self.motion();
                self.panes.undo_close(Instant::now());
                true
            }
            (true, true, "enter") if in_panes => {
                self.motion();
                self.panes.toggle_zoom(Instant::now());
                true
            }
            (true, _, "left" | "right" | "up" | "down") if in_panes => {
                self.motion();
                match key.as_str() {
                    "left" => self.focus_dir(-1.0, 0.0),
                    "right" => self.focus_dir(1.0, 0.0),
                    "up" => self.focus_dir(0.0, -1.0),
                    _ => self.focus_dir(0.0, 1.0),
                }
                true
            }
            (false, _, "escape") if in_panes && self.panes.zoomed() => {
                self.motion();
                self.panes.unzoom(Instant::now());
                true
            }
            (false, _, "escape") if in_sess => {
                self.motion();
                self.close_session(cx);
                true
            }
            _ => false,
        };
        if handled {
            cx.notify();
            return;
        }
        // typing into a focused terminal
        if in_panes && !cmd && !m.alt {
            let f = self.panes.focus;
            if self.panes.panes.get(&f).is_some_and(|p| p.kind == Kind::Term && p.closing.is_none()) {
                if let Some(to) = self.panes.term_key(f, &key, k.key_char.as_deref()) {
                    self.panes.morph(f, to, Instant::now());
                }
                cx.notify();
            }
        }
    }

    pub fn filtered(&self) -> Vec<(Act, &'static str, &'static str, String)> {
        let q = self.palette.as_ref().map(|p| p.query.clone()).unwrap_or_default();
        // `~` lists the runs (the mockup's agent items); the board's cards open as sessions
        let runs = self.board.cards.iter().map(|c| (Act::Open(c.id), c.q, c.loop_name, "~".to_string()));
        if let Some(rest) = q.strip_prefix('~') {
            let rest = rest.trim();
            return runs.filter(|a| rest.is_empty() || matches(rest, a.1)).collect();
        }
        actions().into_iter().chain(runs).filter(|a| q.is_empty() || matches(&q, a.1)).collect()
    }
}

pub fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

// ======================= rendering =======================

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        // Frame timing: start here, end in a task that runs after present().
        if self.metrics.borrow_mut().frame_begin(now) {
            let m = self.metrics.clone();
            cx.spawn(async move |_, _| m.borrow_mut().frame_end(Instant::now())).detach();
        }
        let vp = window.viewport_size();
        self.viewport = (f32::from(vp.width), f32::from(vp.height));
        self.tick_session(now);
        let mut animating = self.panes.tick(now) || self.ex.is_some();

        // measure question line counts once (real font metrics)
        if self.board.q_lines.is_empty() {
            for card in &self.board.cards {
                let run = gpui::TextRun {
                    len: card.q.len(),
                    font: gpui::Font { family: "Inter".into(), weight: FontWeight::MEDIUM, ..gpui::font("Inter") },
                    color: c(FG),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let w = window.text_system().shape_line(card.q.into(), px(13.5), &[run], None).width;
                self.board.q_lines.insert(card.id, if f32::from(w) > board::Q_W - 2.0 { 2 } else { 1 });
            }
        }

        let vt = self.view_op.get(now);
        let vs = self.view_slide.get(now);
        if self.view_op.active(now) || self.view_slide.active(now) || self.seg_t.active(now) || self.panes.thumb.active(now) || self.sess_on.active(now) || self.ql_op.active(now) {
            animating = true;
        }
        let mut root = div()
            .id("root")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .bg(c(BG))
            .text_color(c(FG))
            .font_family("Inter")
            .text_size(px(13.))
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_move(cx.listener(|s, ev: &MouseMoveEvent, _w, cx| {
                if let Some((pid, x0, v0)) = s.chart.drag {
                    let w = s.cache.borrow().get(&pid).map(|c| f32::from(c.plot.size.width)).unwrap_or(1.0);
                    let mut v = v0;
                    v.pan_px((f32::from(ev.position.x) - x0) as f64, w.max(1.0) as f64);
                    s.chart.view = v;
                    s.input();
                    cx.notify();
                }
                if let Some(d) = &s.dv_drag {
                    let pos = if d.row { f32::from(ev.position.x) } else { f32::from(ev.position.y) };
                    let f = ((d.sa + pos - d.start) / d.tot.max(1.0)).clamp(0.12, 0.88);
                    let (sec, node, sum) = (d.sec, d.node, d.sum);
                    if let Some(s2) = s.panes.sections.get_mut(sec) {
                        if let Some(n) = crate::view_panes::find_node(&mut s2.root, node) {
                            if let crate::panes::NodeT::Split { kids, .. } = &mut n.t {
                                kids[0].grow.set(f * sum);
                                kids[1].grow.set((1.0 - f) * sum);
                            }
                        }
                    }
                    s.input();
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _: &MouseUpEvent, _, _| {
                    s.chart.drag = None;
                    s.dv_drag = None;
                }),
            )
            .child(self.render_topbar(now, cx))
            .child(self.render_machinebar(now, cx));
        if vt < 1.0 {
            root = root.child(
                div()
                    .absolute()
                    .left(px(88. - 14. * vs))
                    .top(px(46.))
                    .w(px(f32::from(window.viewport_size().width) - 98.))
                    .bottom(px(10.))
                    .opacity(1.0 - vt)
                    .child(self.render_panes(now, &mut animating, cx)),
            );
        }
        let bo = vt * (1.0 - self.board_off.get(now).clamp(0.0, 1.0));
        if bo > 0.0 {
            root = root.child(
                div()
                    .absolute()
                    .left(px(88. + 14. * (1.0 - vs)))
                    .top(px(44.))
                    .w(px(f32::from(window.viewport_size().width) - 98.))
                    .bottom(px(10.))
                    .opacity(bo)
                    .child(self.render_board(now, &mut animating, window, cx)),
            );
        }
        root = root
            .children(self.render_session(now, cx))
            .children(self.render_expander(now, cx))
            .children(self.render_quick_look(now, window, cx))
            .children(self.render_menu(cx))
            .children(self.render_notice(now, &mut animating, cx))
            .children(self.render_palette(now, &mut animating, cx))
            .children(self.render_overlay());

        self.metrics.borrow_mut().frame_anim(animating);
        if animating {
            window.request_animation_frame();
        }
        root
    }
}

impl Shell {
    fn render_topbar(&self, now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.seg_t.get(now);
        let hits = self.hits.borrow();
        let (a, b) = (hits.get("seg-panes").copied(), hits.get("seg-agents").copied());
        drop(hits);
        let thumb = match (a, b) {
            (Some(a), Some(b)) => {
                let x = lerp(f32::from(a.origin.x), f32::from(b.origin.x), st);
                let w = lerp(f32::from(a.size.width), f32::from(b.size.width), st);
                Some(div().absolute().left(px(x - 14.)).top(px(2.)).w(px(w)).h(px(26.)).rounded(px(7.)).bg(c(PANE)).border_1().border_color(c(LINE)))
            }
            _ => None,
        };
        let seg = |id: &'static str, label: &'static str, on: bool, badge: Option<usize>, v: ViewKind, cx: &mut Context<Self>| {
            div()
                .id(id)
                .relative()
                .h(px(26.))
                .px(px(12.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap(px(7.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { c(FG) } else { c(MUTE) })
                .cursor_pointer()
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.motion();
                    if s.view == ViewKind::Session && v == ViewKind::Agents {
                        s.close_session(cx);
                    } else {
                        s.set_view(v);
                    }
                    cx.notify();
                }))
                .child(label)
                .children(badge.filter(|n| *n > 0).map(|n| {
                    div()
                        .h(px(16.))
                        .min_w(px(16.))
                        .px(px(5.))
                        .rounded(px(8.))
                        .bg(c(WAIT))
                        .text_color(c(BG))
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(n.to_string())
                }))
                .child(rec(&self.hits, id.to_string()))
        };
        div()
            .absolute()
            .left(px(0.))
            .right(px(0.))
            .top(px(0.))
            .h(px(46.))
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(14.))
            .pr(px(12.))
            .child(
                div()
                    .relative()
                    .flex()
                    .p(px(2.))
                    .gap(px(2.))
                    .rounded(px(9.))
                    .bg(ca(FG, 0.06))
                    .children(thumb)
                    .child(seg("seg-panes", "Panes", self.view == ViewKind::Panes, None, ViewKind::Panes, cx))
                    .child(seg("seg-agents", "Agents", self.view != ViewKind::Panes, Some(self.board.needs_count()), ViewKind::Agents, cx)),
            )
            .child({
                // breadcrumb: "› mem-carry" while a run is open
                let k = self.crumb.get(now);
                let name = self.session.as_ref().map(|s| s.loop_name).unwrap_or("");
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .ml(px(-6. * (1.0 - k)))
                    .opacity(k.clamp(0.0, 1.0))
                    .text_color(c(MUTE))
                    .child(icon(Icon::ChevR, 12., c(MUTE)))
                    .child(div().text_color(c(FG)).font_weight(FontWeight::MEDIUM).child(name))
            })
            .child(div().flex_1())
            .child(
                div()
                    .id("search")
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(c(MUTE))
                    .hover(|s| s.bg(ca(FG, 0.08)).text_color(c(FG)))
                    .cursor_pointer()
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.palette = Some(Palette { query: String::new(), sel: 0, opened: Instant::now() });
                        cx.notify();
                    }))
                    .child(icon(Icon::Search, 14., c(MUTE)))
                    .child(div().font_family(MONO).text_size(px(11.)).opacity(0.65).child(if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl K" })),
            )
            .child(
                div()
                    .id("gear")
                    .size(px(30.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(ca(FG, 0.08)))
                    .child(icon(Icon::Gear, 16., c(MUTE))),
            )
    }

    /// Item tops inside the bar (padding 4): All at 0; a separator; machines 66 px apart.
    fn mbar_y(t: f32) -> f32 {
        let y = |k: usize| if k == 0 { 0.0 } else { 75.0 + (k - 1) as f32 * 66.0 };
        let lo = t.floor().max(0.0) as usize;
        let hi = (lo + 1).min(NAMES.len());
        lerp(y(lo), y(hi), t - lo as f32)
    }

    fn render_machinebar(&self, now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let sel = self.panes.mfocus;
        let item = |k: usize, ic: Icon, name: &'static str, sub: Option<String>, cx: &mut Context<Self>| {
            let on = k == sel;
            div()
                .id(SharedString::from(format!("mi-{k}")))
                .relative()
                .flex_none()
                .w(px(60.))
                .h(px(64.))
                .rounded(px(10.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.))
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { c(FG) } else { c(MUTE) })
                .hover(|s| s.text_color(c(FG)))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, _, cx| {
                        s.motion();
                        s.focus_machine(k);
                        cx.notify();
                    }),
                )
                .child(icon(ic, 18., if on { c(FG) } else { c(MUTE) }))
                .child(div().max_w(px(54.)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(name))
                .children(sub.map(|s| div().font_family(MONO).font_weight(FontWeight::NORMAL).text_color(c(MUTE)).child(s)))
                .when(k > 0, |d| d.child(div().absolute().top(px(8.)).right(px(9.)).size(px(6.)).rounded(px(3.)).bg(c(OK))))
        };
        let y = Self::mbar_y(self.panes.thumb.get(now));
        let mo = 1.0 - self.mbar_off.get(now).clamp(0.0, 1.0);
        let mut bar = div()
            .absolute()
            .opacity(mo)
            .when(mo < 0.5, |d| d.invisible())
            .left(px(10.))
            .top(px(46.))
            .bottom(px(10.))
            .w(px(68.))
            .p(px(4.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().absolute().left(px(4.)).top(px(4. + y)).w(px(60.)).h(px(64.)).rounded(px(10.)).bg(ca(FG, 0.06)))
            .child(item(0, Icon::Grid, "All", None, cx))
            .child(div().flex_none().h(px(1.)).mx(px(8.)).my(px(3.)).bg(c(LINE)));
        for (i, m) in self.machines.iter().enumerate() {
            bar = bar.child(item(i + 1, m.icon, m.name, Some(m.short()), cx));
        }
        bar.child(div().flex_1()).child(div().flex_none().h(px(40.)).flex().items_center().justify_center().child(icon(Icon::Plus, 18., c(MUTE))))
    }

    // ---------------- overlays ----------------
    fn render_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sec = self.menu?;
        let s = self.panes.sections.get(sec)?;
        let chip = self.bounds.borrow().get(&BKey::Chip(s.id)).copied()?;
        let items = self.machines.iter().enumerate().map(|(m, mach)| {
            let sub = match m {
                0 => "RTX Spark · 128 GB",
                1 => "Slurm · 8 nodes",
                _ => "MacBook · no GPU",
            };
            div()
                .id(SharedString::from(format!("menu-{m}")))
                .h(px(40.))
                .px(px(10.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap(px(10.))
                .hover(|s| s.bg(ca(FG, 0.08)))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.motion();
                        s.menu = None;
                        if s.panes.set_section_machine(sec, m, Instant::now()) {
                            s.notify_text(format!("Section now shows {} · section.set_machine", NAMES[m]), None, Duration::from_millis(3200), cx);
                        }
                        cx.notify();
                    }),
                )
                .child(icon(mach.icon, 16., c(MUTE)))
                .child(div().flex_1().flex().flex_col().child(div().child(mach.name)).child(div().text_size(px(11.5)).text_color(c(MUTE)).child(sub)))
                .child(div().size(px(7.)).rounded(px(4.)).bg(c(OK)))
        });
        Some(
            div()
                .id("menu-scrim")
                .absolute()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        s.menu = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .left(chip.origin.x)
                        .top(chip.origin.y + chip.size.height + px(6.))
                        .w(px(250.))
                        .p(px(4.))
                        .rounded(px(10.))
                        .bg(c(SIDE))
                        .border_1()
                        .border_color(c(LINE))
                        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.3), offset: point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(0.), inset: false }])
                        .flex()
                        .flex_col()
                        .children(items),
                )
                .into_any_element(),
        )
    }

    fn render_notice(&self, now: Instant, animating: &mut bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let n = self.notice.as_ref()?;
        let p = progress(n.start, now, Duration::from_millis(200));
        if p < 1.0 {
            *animating = true;
        }
        let e = ease(p);
        let undo_label = match n.undo {
            Some(Undo::Pane) => Some(format!("Undo  {MOD}Shift T")),
            Some(Undo::Card(..)) => Some("Undo".to_string()),
            None => None,
        };
        Some(
            div()
                .absolute()
                .bottom(px(22. - 8. * (1. - e)))
                .left(px(0.))
                .right(px(0.))
                .flex()
                .justify_center()
                .opacity(p)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .bg(c(SIDE))
                        .border_1()
                        .border_color(c(LINE))
                        .rounded(px(12.))
                        .py(px(7.))
                        .pl(px(12.))
                        .pr(px(8.))
                        .text_size(px(12.5))
                        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: point(px(0.), px(10.)), blur_radius: px(30.), spread_radius: px(0.), inset: false }])
                        .child(n.text.clone())
                        .children(undo_label.map(|l| {
                            div()
                                .id("undo")
                                .h(px(22.))
                                .px(px(9.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(c(LINE))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(ca(FG, 0.06)))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.input();
                                    s.undo(cx);
                                }))
                                .child(l)
                        })),
                )
                .into_any_element(),
        )
    }

    fn render_palette(&self, now: Instant, animating: &mut bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette.as_ref()?;
        let t = progress(p.opened, now, T_PAL);
        if t < 1.0 {
            *animating = true;
        }
        let e = ease(t);
        let list = self.filtered();
        let sel = p.sel.min(list.len().saturating_sub(1));
        let rows = list.into_iter().enumerate().take(9).map(|(i, (a, title, aid, key))| {
            div()
                .id(SharedString::from(format!("pal-{i}")))
                .h(px(48.))
                .mx(px(6.))
                .px(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(12.))
                .when(i == sel, |d| d.bg(ca(FG, 0.08)))
                .hover(|s| s.bg(ca(FG, 0.06)))
                .cursor_pointer()
                .on_click(cx.listener(move |s, _, window, cx| {
                    s.palette = None;
                    s.input();
                    s.run(a, window, cx);
                }))
                .child(div().w(px(16.)).flex().justify_center().text_color(c(MUTE)).child("›"))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(13.5)).child(title))
                        .child(div().font_family(MONO).text_size(px(11.)).text_color(c(MUTE)).child(aid)),
                )
                .child(div().font_family(MONO).text_size(px(11.)).text_color(c(MUTE)).child(key))
        });
        let q = p.query.clone();
        Some(
            div()
                .id("scrim")
                .absolute()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        s.palette = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("palette")
                        .absolute()
                        .top(px(126. + 4. * (1. - e)))
                        .left_1_2()
                        .ml(px(-300.))
                        .w(px(600.))
                        .opacity(t)
                        .bg(ca(SIDE, 0.96))
                        .border_1()
                        .border_color(c(LINE))
                        .rounded(px(14.))
                        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: point(px(0.), px(20.)), blur_radius: px(60.), spread_radius: px(0.), inset: false }])
                        .overflow_hidden()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .h(px(48.))
                                .px(px(14.))
                                .flex()
                                .items_center()
                                .text_size(px(15.))
                                .border_b_1()
                                .border_color(c(LINE))
                                .child(if q.is_empty() {
                                    div().text_color(c(MUTE)).child("Search actions, ~agents, @machines, settings").into_any_element()
                                } else {
                                    div().flex().items_center().child(q).child(div().w(px(1.5)).h(px(18.)).bg(c(FOCUS))).into_any_element()
                                }),
                        )
                        .child(div().py(px(6.)).flex().flex_col().children(rows))
                        .child(
                            div()
                                .h(px(32.))
                                .px(px(14.))
                                .flex()
                                .items_center()
                                .gap(px(14.))
                                .border_t_1()
                                .border_color(c(LINE))
                                .text_size(px(11.5))
                                .text_color(c(MUTE))
                                .child("↑↓ move")
                                .child("↵ run")
                                .child(div().flex_1())
                                .child("Esc close"),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_overlay(&self) -> Option<AnyElement> {
        if !self.overlay {
            return None;
        }
        let m = self.metrics.borrow();
        let mut v = m.recent(Duration::from_secs(2));
        let last = v.first().copied().unwrap_or(0.0);
        let n = v.len();
        let p50 = metrics::pct(&mut v, 50.0);
        let p99 = metrics::pct(&mut v, 99.0);
        let lat_last = m.last_input_latency.map(|d| format!("{:.1}", metrics::ms(d))).unwrap_or("–".into());
        let lat_p50 = m.input_p50().map(|d| format!("{d:.1}")).unwrap_or("–".into());
        let lines = [
            format!("frame  last {last:5.2}  p50 {p50:5.2}  p99 {p99:5.2} ms"),
            format!("fps    {:.0}  (frames in last 2 s / 2)", n as f64 / 2.0),
            format!("input→frame  last {lat_last}  p50 {lat_p50} ms"),
            format!("gpu    {}", self.adapter),
            format!("rss    {:.0} MB", self.rss),
        ];
        Some(
            div()
                .absolute()
                .top(px(48.))
                .right(px(14.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(ca(0x000000, 0.78))
                .border_1()
                .border_color(c(LINE))
                .font_family(MONO)
                .text_size(px(11.5))
                .text_color(c(FG))
                .font_features(tnum())
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(lines.map(|l| div().child(l)))
                .into_any_element(),
        )
    }
}

pub const PLOT_L: f32 = 52.;
pub const PLOT_R: f32 = 14.;
pub const PLOT_T: f32 = 30.;
pub const PLOT_B: f32 = 24.;
