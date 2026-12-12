//! The window: top bar, machine bar, the Panes and Agents views, ⌘K palette,
//! notices, the section machine menu, and the F12 perf overlay.
//! Pane rendering lives in `view_panes.rs` / `kinds.rs` / `view_chart.rs`,
//! the board in `view_board.rs`.

pub use crate::theme::*;

use crate::board::{self, Board, Col};
use crate::chart::{self, Series};
use crate::data::{self, Machine, NAMES, RunRow, Rnd};
use crate::metrics::{self, SharedMetrics};
use crate::motion::{Anim, Ease, T_FAST, T_SPLIT, T_VIEW, ease, lerp, progress};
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
    /// the zoomed pane's rect (drawn above its area)
    Zoomed(PaneId),
    /// a section's machine chip
    Chip(u32),
}

pub use crate::overlays::{Anchor, Menu, MenuKind, Notice, Tip, Undo};
pub use crate::palette::{Act, Palette, Picker};

/// Per chart pane: what the canvas learned this frame, for next frame's labels and input.
#[derive(Default)]
pub struct ChartCache {
    pub plot: Bounds<Pixels>,
    pub cols: Vec<chart::Col>,
    pub y_range: (f32, f32),
    pub end_y: [Option<f32>; 2],
    pub end_v: [f32; 2],
    pub hover: Option<(f64, [Option<f32>; 2])>,
    /// CHT-08: this chart's cursor (steps), eased toward the shared step
    pub cur: Option<f64>,
    pub last: Option<web_time::Instant>,
    /// CHT-03: the eased y range
    pub yr: Option<(f32, f32)>,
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
    #[cfg(target_os = "macos")]
    pub terminal: Option<crate::terminal::Session>,
    #[cfg(target_os = "macos")]
    pub devices: crate::devices::Picker,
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
    pub menu: Option<Menu>,
    pub board: Board,
    pub rng: u64,
    pub palette: Option<Palette>,
    pub overlay: bool,
    pub notices: Vec<Notice>,
    pub notice_seq: u64,
    pub tip: Option<Tip>,
    // ---- v3 ----
    pub settings: crate::settings::Settings,
    /// reconnect demo: (start, end)
    pub ghost: Option<(Instant, Option<Instant>)>,
    /// window lost focus (BLR-01), with the dim's animation start
    pub blurred: Option<(bool, Instant)>,
    pub sheet: Option<crate::settings_view::Sheet>,
    pub onb: Option<crate::onboarding::Onb>,
    /// terminal cursor must jump (first render, theme or setting change)
    pub cursor_jump: bool,
    /// settings toggles' knob animations, and "centre the theme scrollers" after opening
    pub toggles: HashMap<String, Instant>,
    pub center_themes: bool,
    /// the shared chart step (CHT-08), in data x units
    pub step_t: Option<f64>,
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
    /// NAR-02: horizontal scroll of the sections row when narrow
    pub sec_sx: f32,
    pub ql: Option<PaneId>,
    pub ql_open: bool,
    pub ql_op: Anim,
    pub ql_sc: Anim,
    /// window size, refreshed every frame
    pub viewport: (f32, f32),
    // ---- v3 chrome ----
    pub mbar_ins: [Anim; 4],
    pub ring: crate::chrome::Ring,
    // ---- PANES.md ----
    pub szs: RefCell<HashMap<PaneId, crate::sized::SzState>>,
    pub sz_anim: std::cell::Cell<bool>,
    /// CUR-02..06: the overlay terminal cursor per pane (lead and tail points)
    pub tcur: RefCell<HashMap<PaneId, crate::kinds::TCur>>,
    /// TOK-12: the mockup's `preview` hook; when set it overrides the current theme name
    /// (unused in the UI, like the mockup)
    pub preview: Option<String>,
    /// BAT-05: seed dots glide (split 160, ease) when their values change; keyed by (0, arm, seed) (all Batch panes show the same data)
    pub bdots: RefCell<HashMap<(PaneId, usize, usize), Anim>>,
    pub batch_hover: Option<(usize, usize)>,
    /// Runs at L: (column, descending)
    pub runs_sort: (u8, bool),
    pub runs_scroll: gpui::ScrollHandle,
    pub state_pop: Option<PaneId>,
    pub chart_seeds: bool,
    /// The real app keeps the pane layout in settings (ADR 0013 decision 1); shots and benches don't.
    pub keep_layout: bool,
    /// The live connection to turingd on cthulhu (real app only; benches and shots use demo data).
    #[cfg(not(target_family = "wasm"))]
    pub live: Option<gpui::Entity<crate::live::client::Live>>,
    /// The run picked in each Runs pane, by real ID (audit must-fix: one selection per Runs pane).
    pub run_pick: HashMap<PaneId, crate::live::model::RunId>,
    /// The live Chart under the mouse: (pane, step bucket).
    pub live_hover: Option<(PaneId, usize)>,
}

impl Shell {
    /// `settings`: loaded from disk by the real app; shots and benches pass fixed ones.
    pub fn new(series: Arc<Series>, metrics: SharedMetrics, settings: crate::settings::Settings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::motion::set_reduced(crate::settings::os_reduced_motion());
        let focus = cx.focus_handle();
        // System appearance follows the OS live (TOK-10), with the theme crossfade.
        cx.observe_window_appearance(window, |s: &mut Self, window, cx| {
            if s.settings.appearance == "system" {
                s.apply_all(true, window);
                cx.notify();
            }
        })
        .detach();
        // Window blur state (BLR-01): Owen asked for a subtle dim.
        cx.observe_window_activation(window, |s: &mut Self, window, cx| {
            let active = window.is_window_active();
            s.blurred = Some((!active, Instant::now()));
            cx.notify();
        })
        .detach();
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
                        if s.is_live() {
                            #[cfg(target_os = "macos")]
                            {
                                if s.terminal.as_mut().is_some_and(|t| t.reap()) { cx.notify(); }
                                for t in s.devices.parked.values_mut() { t.reap(); }
                            }
                            s.save_layout();
                            return;
                        }
                        data::drift(&mut s.machines, &mut s.rnd);
                        for n in &mut s.net {
                            let last = *n.last().unwrap();
                            n.push((last + (s.rnd.next() - 0.5) * 3.0).max(0.5));
                            n.remove(0);
                        }
                        s.rss = metrics::rss_mb();
                        s.save_layout();
                        cx.notify();
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        })
        .detach();
        // LIVE-01: carry4x advances one mockup step every 700 ms until 200; data panes redraw.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(700)).await;
            let ok = this
                .update(cx, |s, cx| {
                    if !s.series.is_empty() && chart::advance4() {
                        s.runs[0] = data::machine_runs(0, &s.series);
                        cx.notify();
                    }
                })
                .is_ok();
            if !ok {
                break;
            }
        })
        .detach();
        // BRD-07: the working dots step every 320 ms (repaint only while the board is visible)
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(320)).await;
            let ok = this
                .update(cx, |s, cx| {
                    s.board.dot_step = s.board.dot_step.wrapping_add(1);
                    if s.view == ViewKind::Agents && !crate::motion::motion_off() {
                        cx.notify();
                    }
                })
                .is_ok();
            if !ok {
                break;
            }
        })
        .detach();
        // BRD-21: a new question arrives every 14 s while fewer than 4 need you
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(14)).await;
            let ok = this.update(cx, |s, cx| s.incoming_tick(cx)).is_ok();
            if !ok {
                break;
            }
        })
        .detach();
        let mut rnd = Rnd(7);
        let net = (0..NAMES.len())
            .map(|_| (0..240).map(|i| 4.0 + 3.0 * (i as f32 / 7.0).sin() + rnd.next() * 2.0).collect())
            .collect();
        let runs = (0..NAMES.len()).map(|m| if series.is_empty() { vec![] } else { data::machine_runs(m, &series) }).collect();
        // Start as if the app had been open for half a minute, so the sparklines have shape.
        let mut machines = data::machines();
        for _ in 0..data::HIST {
            data::drift(&mut machines, &mut rnd);
        }
        let mut s = Self {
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
            notices: vec![],
            notice_seq: 0,
            tip: None,
            settings,
            ghost: None,
            blurred: None,
            sheet: None,
            onb: None,
            cursor_jump: true,
            toggles: HashMap::new(),
            center_themes: false,
            step_t: Some(crate::chart::N as f64 * 0.75),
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
            sec_sx: 0.0,
            ql: None,
            ql_open: false,
            ql_op: Anim::new(0.0),
            ql_sc: Anim::new(0.0),
            viewport: (1440.0, 900.0),
            mbar_ins: std::array::from_fn(|_| Anim::new(-1.0)),
            ring: Default::default(),
            szs: Default::default(),
            sz_anim: Default::default(),
            tcur: Default::default(),
            preview: None,
            bdots: Default::default(),
            batch_hover: None,
            runs_sort: (0, false),
            runs_scroll: gpui::ScrollHandle::new(),
            state_pop: None,
            chart_seeds: false,
            keep_layout: false,
            #[cfg(not(target_family = "wasm"))]
            live: None,
            #[cfg(target_os = "macos")]
            terminal: None,
            #[cfg(target_os = "macos")]
            devices: Default::default(),
            run_pick: HashMap::new(),
            live_hover: None,
        };
        data::set_mnames(&s.machines);
        s.apply_all(false, window);
        if !s.settings.onboarded {
            s.start_onboarding();
        }
        s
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
        if v == ViewKind::Agents {
            // BRD-04: cards fade up as the board renders
            self.board.enter_at = now;
        }
    }

    // ---- pane actions (keys, tools, palette) ----

    /// Split the focused pane; a kind not allowed here falls back to Terminal (PANES.md §3).
    /// Returns the fallback notice.
    pub fn split(&mut self, dir: Dir, kind: Kind) -> Option<String> {
        let f = self.panes.focus;
        self.split_pane(f, dir, kind)
    }
    pub fn split_pane(&mut self, f: PaneId, dir: Dir, kind: Kind) -> Option<String> {
        if self.panes.visible().is_empty() {
            let m = self.panes.default_machine();
            self.open_first(kind, m, None, Instant::now());
            return None;
        }
        match self.kind_allowed(kind, f) {
            Ok(()) => {
                self.panes.split(f, dir, kind, Instant::now());
                None
            }
            Err(why) => {
                self.panes.split(f, dir, Kind::Term, Instant::now());
                Some(format!("{why} · opened a Terminal instead"))
            }
        }
    }
    pub fn close_focused(&mut self, cx: &mut Context<Self>) {
        let f = self.panes.focus;
        self.close(f, cx);
    }
    pub fn close(&mut self, id: PaneId, cx: &mut Context<Self>) {
        let sel = self.panes.sel;
        match self.panes.close(id, Instant::now()) {
            Ok(kind) => {
                // PAN-09: focus moves quietly after a close (the ring jumps)
                self.panes.ring_jump = true;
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
        let now = Instant::now();
        self.panes.focus_machine(k, now);
        // BRD-24: the board filters to that machine, with a FLIP
        let f = if k == 0 { None } else { self.machines.get(k - 1).map(|m| m.name) };
        if self.board.filter != f {
            self.board.flip(now, None, |b| b.filter = f);
        }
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
    /// The real app's start: no panes, then the ones open when it was last closed (ADR 0013).
    pub fn start_saved(&mut self, cx: &mut Context<Self>) {
        self.keep_layout = true;
        // Only cthulhu runs a Turing server today (Owen, 2026-12-08: "just get cthulhu rn,
        // the others are offline"). Saved sections for the others are kept, not shown.
        self.machines.retain(|m| m.name == "cthulhu");
        data::set_mnames(&self.machines);
        #[cfg(not(target_family = "wasm"))]
        {
            let live = crate::live::client::Live::start(cx);
            cx.observe(&live, |_, _, cx| cx.notify()).detach();
            self.live = Some(live);
        }
        self.panes = Panes::empty();
        if let Some(l) = self.settings.layout() {
            self.panes.restore(&l);
        }
        // Save when the Shell goes away (window closed, app quit). on_app_quit runs too late:
        // closing the window releases the Shell first.
        cx.on_release(|s, _| s.save_layout()).detach();
    }
    /// Open a pane when none is open. `agent` boots an agent CLI in a Terminal.
    pub fn open_first(&mut self, kind: Kind, machine: usize, agent: Option<usize>, now: Instant) {
        let Some(id) = self.panes.open(kind, machine, now) else { return };
        if let (Some(a), Some(p)) = (agent, self.panes.panes.get_mut(&id)) {
            p.term = crate::panes::Term::agent_boot(machine, a);
        }
    }
    /// Write the layout to settings when it changed. Called each second and at quit.
    pub fn save_layout(&mut self) {
        if !self.keep_layout {
            return;
        }
        self.panes.revive_kept();
        // A Chart pick lives as long as its Runs pane.
        let open: std::collections::HashSet<_> = self.panes.panes.keys().copied().collect();
        self.run_pick.retain(|id, _| open.contains(id));
        let l = self.panes.layout();
        if self.settings.layout().as_ref() != Some(&l) {
            self.settings.set_layout(&l);
            self.settings.save();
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
        // The real app resets to the empty start; shots and benches to the full prototype layout.
        self.panes = if self.keep_layout { Panes::empty() } else { Panes::new() };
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

    // ---- board actions ----
    /// BRD-12: both buttons disable, the clicked one reads "✓ Approved" / "✓ Denied", then after
    /// fast + 180 ms the card FLIPs to the top of Working.
    pub fn answer_gate(&mut self, id: &'static str, yes: bool, cx: &mut Context<Self>) {
        let Some(card) = self.board.cards.iter_mut().find(|c| c.id == id) else { return };
        if card.answered.is_some() || card.gate.is_none() {
            return;
        }
        card.answered = Some(yes);
        card.approved = yes;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::motion::dur(T_FAST + Duration::from_millis(180))).await;
            this.update(cx, |s, cx| {
                let now = Instant::now();
                s.board.flip(now, Some(id), |b| {
                    if let Some(i) = b.cards.iter().position(|c| c.id == id) {
                        let mut c = b.cards.remove(i);
                        c.gate = None;
                        c.answered = None;
                        c.col = Col::Working;
                        c.state = if yes { "Approved · agent is on it".into() } else { "Denied · agent will propose another plan".into() };
                        b.cards.insert(0, c);
                    }
                });
                let w = if yes { "approve" } else { "deny" };
                s.notice_api(Some(Icon::Check), if yes { "Approved".into() } else { "Denied".into() }, Some(format!("loop.gate.{w}")), None, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
    pub fn approve(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.answer_gate(id, true, cx);
    }

    pub fn incoming_tick(&mut self, cx: &mut Context<Self>) {
        if self.is_live() { return; }
        let needs = self.board.cards.iter().filter(|c| c.col == Col::Needs).count();
        if needs >= 4 || self.board.drag.is_some() || self.ex.is_some() || self.board.incoming.is_empty() {
            return;
        }
        let card = self.board.incoming.remove(0);
        let q = card.q;
        let id = card.id;
        let now = Instant::now();
        let at = self.board.cards.iter().position(|c| c.col == Col::Needs).unwrap_or(0);
        // the others FLIP down to make room
        self.board.flip(now, None, |b| b.cards.insert(at, card));
        if let Some(r) = self.board.layout().into_iter().find(|(i, _)| self.board.cards[*i].id == id).map(|(_, r)| r) {
            self.board.anims.insert(id, board::Anim { kind: board::AnimKind::Incoming, start: now, from: r });
        }
        self.notice_full(Some((Icon::Shield, crate::theme::WAIT)), format!("Needs you · {q}"), None, None, Duration::from_millis(3200), cx);
        cx.notify();
    }

    /// BRD-15/16: pointer moves with a card pressed (drag after 5 px) and the drop.
    pub fn board_pointer_move(&mut self, x: f32, y: f32) -> bool {
        if let Some(id) = self.board.drag.as_ref().map(|d| d.id) {
            self.board.drag.as_mut().unwrap().pos = (x, y);
            let target = self.board.col_at(x, y);
            let mut slot = 0;
            if let Some(col) = target {
                // the placeholder moves to the slot by card midpoints
                let lay = {
                    let b = &self.board;
                    let mut ys = vec![];
                    let k = board::COLS.iter().position(|q| *q == col).unwrap_or(0);
                    let mut yy = b.oy + board::HEAD - b.cy[k];
                    for c in b.cards.iter().filter(|c| c.col == col && c.id != id && b.shown(c)) {
                        let h = board::card_height(b.lines(c.id), c.gate.is_some(), c.col);
                        ys.push(yy + h / 2.0);
                        yy += h + board::GAP;
                    }
                    ys
                };
                slot = lay.iter().take_while(|m| **m < y).count();
            }
            let d = self.board.drag.as_mut().unwrap();
            d.target = target;
            d.slot = slot;
            return true;
        }
        if let Some((id, x0, y0)) = self.board.press {
            if (x - x0).hypot(y - y0) > 5.0 && self.ex.is_none() {
                let vis = self.board.visuals(Instant::now());
                let Some(r) = vis.get(id).copied() else { return false };
                let col = self.board.cards.iter().find(|c| c.id == id).map(|c| c.col);
                self.board.drag = Some(board::Drag { id, grab: (x0 - r.x, y0 - r.y), pos: (x, y), w: r.w, h: r.h, target: col, slot: 0 });
                self.board.press = None;
                self.board.hovered = None;
                self.board.anims.remove(id);
                return self.board_pointer_move(x, y);
            }
        }
        false
    }
    pub fn board_pointer_up(&mut self, cx: &mut Context<Self>) {
        if self.board.drag.is_some() {
            let now = Instant::now();
            // the others settle into the new order with a FLIP; the dropped card glides (fast 160)
            let before = self.board.visuals(now);
            if let Some((id, prev, to)) = self.board.drop_drag(now) {
                let after: Vec<(&'static str, board::Rect)> = self.board.layout().into_iter().map(|(i, r)| (self.board.cards[i].id, r)).collect();
                for (cid, r1) in after {
                    if cid == id {
                        continue;
                    }
                    if let Some(r0) = before.get(cid) {
                        if (r0.y - r1.y).abs() > 0.5 || (r0.x - r1.x).abs() > 0.5 {
                            self.board.anims.insert(cid, board::Anim { kind: board::AnimKind::Slide, start: now, from: *r0 });
                        }
                    }
                }
                if to == Col::Settled && prev != Col::Settled {
                    let q = self.board.cards.iter().find(|c| c.id == id).map(|c| c.q).unwrap_or("");
                    self.notify_text(format!("Settled “{}”", trunc(q, 40)), Some(Undo::Settle(id, prev)), Duration::from_secs(4), cx);
                }
            }
            cx.notify();
            return;
        }
        if let Some((id, _, _)) = self.board.press.take() {
            // BRD-18: a click without a drag opens the session
            self.motion();
            self.open_session(id, cx);
        }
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
            cx.background_executor().timer(crate::motion::dur(board::Ghost::dur().mul_f32(0.24))).await;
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

    /// `,` / `.` move the shared chart step (CHT-09).
    pub fn scrub(&mut self, d: f32) {
        let v = self.chart.view;
        let span = v.span();
        let cur = self.step_t.unwrap_or(v.x0 + span * 0.75);
        // one "step" = 1/200 of the full run, like the mockup's 200 steps
        let step = crate::chart::N as f64 / 200.0;
        self.step_t = Some((cur + d as f64 * step).clamp(0.0, crate::chart::N as f64 - 1.0));
    }
    pub fn term_typed(&mut self, _pane: PaneId) {}

    // ---- input ----
    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let m = k.modifiers;
        let key = k.key.to_lowercase();
        let mac = cfg!(target_os = "macos");
        // Mod = ⌘ on Mac, Ctrl elsewhere. The machine-bar modifier is ⌃ on Mac, Alt elsewhere.
        let md = if mac { m.platform } else { m.control };
        let mmod = if mac { m.control && !m.platform && !m.alt } else { m.alt && !m.control && !m.platform };
        if mac && md && key == "q" {
            self.save_layout();
            cx.quit();
            return;
        }
        self.input();
        self.tip = None;
        #[cfg(target_os = "macos")]
        if self.devices.open || (md && key == "d" && self.is_live() && self.onb.is_none() && self.sheet.is_none()) {
            self.device_key(k, cx);
            return;
        }
        if self.onb.is_some() {
            self.onb_key(&key, window, cx);
            return;
        }
        if self.palette.is_some() {
            self.palette_key(&key, k.key_char.as_deref(), m, window, cx);
            return;
        }
        if key == "escape" && self.menu.is_some() {
            self.menu = None;
            cx.notify();
            return;
        }
        if key == "escape" && self.sheet.is_some() {
            self.close_settings();
            cx.notify();
            return;
        }
        #[cfg(target_os = "macos")]
        if self.is_live() && self.sheet.is_none() && self.menu.is_none() &&
            self.panes.panes.get(&self.panes.focus).is_some_and(|p| p.kind == Kind::Term && p.closing.is_none()) &&
            (!md || key == "v") && !(mmod && key.parse::<usize>().is_ok()) {
            if let Some(t) = &mut self.terminal {
                if md {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) { t.send(text.as_bytes()); }
                } else { t.send(&crate::terminal::encode(k)); }
            }
            return;
        }
        let digit = key.parse::<usize>().ok().filter(|d| (1..=9).contains(d));
        // ⌃1..⌃9 (Alt elsewhere): machine-bar items, All first (MBR-08)
        if mmod && !m.shift {
            if let Some(d) = digit {
                if d <= self.machines.len() + 1 {
                    self.motion();
                    self.pick_machine(d - 1);
                    cx.notify();
                }
                return;
            }
        }
        // ⌃⌘C (Ctrl+Alt+C elsewhere): open the default agent (TRM-08)
        let agent_chord = if mac { m.control && m.platform } else { m.control && m.alt };
        if agent_chord && key == "c" {
            self.exec(Act::OpenAgent(None), window, cx);
            return;
        }
        let in_panes = self.panes_live();
        let in_sess = self.view == ViewKind::Session && self.ex.is_none();
        if md && !m.alt && !m.shift {
            if let Some(d) = digit {
                // in a session Mod+1..3 pick the workspace tab, else Mod+1/2 switch views
                if self.view == ViewKind::Session && d <= 3 {
                    self.motion();
                    self.go_tab(d - 1);
                } else if d == 1 {
                    self.exec(Act::Panes, window, cx);
                } else if d == 2 {
                    self.exec(Act::Agents, window, cx);
                }
                cx.notify();
                return;
            }
        }
        let a = if md && !m.alt {
            match (m.shift, key.as_str()) {
                (false, "k") => Some(Act::Picker(Picker::Root)),
                (false, "p") => {
                    self.open_palette(Picker::Root, if self.is_live() { "" } else { "~" });
                    None
                }
                (true, "p") => Some(Act::Picker(Picker::Root)),
                (sh, "n") => Some(Act::NewPane(if sh { Dir::Col } else { Dir::Row })),
                (false, "y") => Some(Act::QuickLook),
                (false, ",") => Some(Act::Settings),
                (false, "z") => {
                    self.undo(cx);
                    None
                }
                (true, "[" | "{") if in_sess => {
                    self.motion();
                    self.tab_step(-1);
                    None
                }
                (true, "]" | "}") if in_sess => {
                    self.motion();
                    self.tab_step(1);
                    None
                }
                (false, "d") => Some(Act::SplitRight),
                (true, "d") => Some(Act::SplitDown),
                (false, "w") => Some(Act::ClosePane),
                (true, "t") => Some(Act::UndoClose),
                (true, "enter") => Some(Act::Zoom),
                (_, "left" | "right" | "up" | "down") if in_panes => {
                    self.motion();
                    match key.as_str() {
                        "left" => self.focus_dir(-1.0, 0.0),
                        "right" => self.focus_dir(1.0, 0.0),
                        "up" => self.focus_dir(0.0, -1.0),
                        _ => self.focus_dir(0.0, 1.0),
                    }
                    None
                }
                _ => {
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        if let Some(a) = a {
            self.exec(a, window, cx);
            return;
        }
        if md && !m.alt {
            cx.notify();
            return;
        }
        if key == "f12" {
            self.overlay = !self.overlay;
            cx.notify();
            return;
        }
        if key == "escape" {
            self.motion();
            if self.ql_open {
                self.toggle_quick_look();
            } else if in_panes && self.panes.zoomed() {
                self.panes.unzoom(Instant::now());
            } else if in_sess {
                self.close_session(cx);
            }
            cx.notify();
            return;
        }
        if self.sheet.is_some() {
            return;
        }
        let f = self.panes.focus;
        let term_focused = in_panes && self.panes.panes.get(&f).is_some_and(|p| p.kind == Kind::Term && p.closing.is_none()) && self.panes.visible().contains(&f);
        // , / . scrub the shared chart step (CHT-09), when the focused pane is not a terminal
        if !term_focused && !m.control && !m.platform && !m.alt && matches!(key.as_str(), "," | "." | "<" | ">") {
            let d = if matches!(key.as_str(), "," | "<") { -1.0 } else { 1.0 };
            self.scrub(if m.shift { d * 10.0 } else { d });
            cx.notify();
            return;
        }
        // typing into a focused terminal
        if term_focused && !self.is_live() && !m.control && !m.platform && !m.alt {
            if let Some(to) = self.panes.term_key(f, &key, k.key_char.as_deref()) {
                self.panes.morph(f, to, Instant::now());
            }
            self.term_typed(f);
            cx.notify();
        }
    }
}

pub fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

// ======================= rendering =======================

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        #[cfg(target_os = "macos")]
        if self.is_live() && self.terminal.is_none() && self.panes.panes.values().any(|p| p.kind == Kind::Term) {
            self.terminal = Some(crate::terminal::Session::start(cx));
        }
        // Frame timing: start here, end in a task that runs after present().
        if self.metrics.borrow_mut().frame_begin(now) {
            let m = self.metrics.clone();
            cx.spawn(async move |_, _| m.borrow_mut().frame_end(Instant::now())).detach();
        }
        let vp = window.viewport_size();
        self.viewport = (f32::from(vp.width), f32::from(vp.height));
        self.tick_session(now);
        let mut animating = self.panes.tick(now) || self.ex.is_some();

        // board geometry (BRD-01) follows the views area; question line counts are measured with
        // the real font at the current column width
        {
            let ins = self.view_insets(now, &mut animating);
            let (vw, vh) = self.viewport;
            self.board.ox = ins[0];
            self.board.oy = 46. + ins[1];
            self.board.w = vw - ins[0] - ins[2];
            self.board.h = vh - 46. - ins[1] - ins[3];
            self.board.vw = vw;
            let narrow = vw <= 760.;
            if narrow != self.board.narrow {
                self.board.narrow = narrow;
                self.board.sx_anim.set(0.0);
                self.sec_sx = 0.0;
            }
            self.board.sx = if narrow { self.board.sx_anim.get(now) } else { 0.0 };
            if narrow && self.board.sx_anim.active(now) {
                animating = true;
            }
        }
        let qw = self.board.col_w(0) - 2.0 * board::PAD_X;
        if (qw - self.board.q_w).abs() > 1.0 || self.board.cards.iter().chain(self.board.incoming.iter()).any(|c| !self.board.q_lines.contains_key(c.id)) {
            self.board.q_w = qw;
            let all: Vec<(&'static str, &'static str)> = self.board.cards.iter().chain(self.board.incoming.iter()).map(|c| (c.id, c.q)).collect();
            for (id, q) in all {
                let run = gpui::TextRun {
                    len: q.len(),
                    font: gpui::Font { family: "Inter".into(), weight: FontWeight::MEDIUM, ..gpui::font("Inter") },
                    color: c(FG),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let w = window.text_system().shape_line(q.into(), px(13.5), &[run], None).width;
                self.board.q_lines.insert(id, if f32::from(w) > qw - 2.0 { 2 } else { 1 });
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
            // NTC-03: pointer down hides the tooltip
            .capture_any_mouse_down(cx.listener(|s, _: &gpui::MouseDownEvent, _, cx| {
                if s.tip.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|s, ev: &MouseMoveEvent, _w, cx| {
                if s.view == ViewKind::Agents && (s.board.press.is_some() || s.board.drag.is_some()) {
                    if s.board_pointer_move(f32::from(ev.position.x), f32::from(ev.position.y)) {
                        cx.notify();
                    }
                }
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
                cx.listener(|s, _: &MouseUpEvent, _, cx| {
                    s.chart.drag = None;
                    s.dv_drag = None;
                    if s.board.press.is_some() || s.board.drag.is_some() {
                        s.board_pointer_up(cx);
                    }
                }),
            )
            ;
        // ---- the app (hidden under onboarding: opacity, scale .985 faked by insets; blur is not possible) ----
        let hid = self.app_hidden(now);
        let (vw, vh) = self.viewport;
        let mut app = div().absolute().size_full().opacity(1.0 - hid);
        if hid > 0.0 {
            let d = 0.0075 * ease(hid);
            app = app.left(px(vw * d)).top(px(vh * d)).w(px(vw * (1. - 2. * d))).h(px(vh * (1. - 2. * d)));
        }
        app = app.child(self.render_topbar(now, cx));
        // views area: the machine bar's position sets the insets (MBR-03), animated over split 160
        let ins = self.view_insets(now, &mut animating);
        let ghost = self.ghost_k(now);
        if ghost > 0.0 {
            animating |= ghost < 1.0;
            set_desat(0.6 * ghost);
        }
        let mut views = div().absolute().left_0().top(px(46.)).w(px(vw)).bottom_0().opacity(1.0 - 0.55 * ghost);
        let area = |k: f32| {
            // the incoming view grows from scale .985 (SES-11), faked with insets
            let d = 0.0075 * (1.0 - k);
            let w = vw - ins[0] - ins[2];
            let h = vh - 46. - ins[1] - ins[3];
            div().absolute().left(px(ins[0] + w * d)).top(px(ins[1] + h * d)).w(px(w * (1. - 2. * d))).h(px(h * (1. - 2. * d))).opacity(k)
        };
        if vt < 1.0 {
            views = views.child(area(1.0 - vt).child(self.render_panes(now, &mut animating, cx)));
        }
        let bo = vt * (1.0 - self.board_off.get(now).clamp(0.0, 1.0));
        if bo > 0.0 {
            views = views.child(area(bo).child(self.render_board(now, &mut animating, window, cx)));
        }
        app = app.child(views).children(self.render_machinebar(now, cx));
        let _ = vs;
        app = app
            .children(self.render_session(now, cx))
            .children(self.render_expander(now, cx))
            .children(self.render_ring(now, &mut animating))
            .children(self.render_quick_look(now, window, cx));
        set_desat(0.0);
        // window blur (BLR-01): Owen asked for a subtle dim
        if let Some((b, t)) = self.blurred {
            let p = progress(t, now, T_FAST);
            if p < 1.0 {
                animating = true;
            }
            let k = if b { p } else { 1.0 - p };
            if k > 0.0 {
                app = app.child(div().absolute().size_full().bg(gpui::hsla(0., 0., 0., 0.10 * k)));
            }
        }
        root = root
            .child(app)
            .children(self.render_notices(now, &mut animating, cx))
            .children(self.render_onboarding(now, &mut animating, window, cx))
            .children(self.render_settings(now, &mut animating, cx))
            .children(self.render_palette(now, &mut animating, cx))
            .children(self.render_menu(now, &mut animating, cx))
            .children(self.render_tip(now, &mut animating))
            .children(self.render_overlay());

        #[cfg(target_os = "macos")]
        if self.devices.open {
            root = root.child(self.device_picker(cx));
        }
        animating |= self.sz_anim.take();
        self.metrics.borrow_mut().frame_anim(animating);
        if animating {
            window.request_animation_frame();
        }
        // Paint done: deferred at the top priority, so it paints after everything else (metrics.rs).
        let m = self.metrics.clone();
        root.child(gpui::deferred(gpui::canvas(|_, _, _| {}, move |_, _, _, _| m.borrow_mut().paint_done(Instant::now()))).with_priority(usize::MAX))
    }
}

impl Shell {
    pub(crate) fn connection_label(&self, cx: &gpui::App) -> (String, u32) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(live) = &self.live {
            use crate::live::client::Status;
            let server = live.read(cx);
            return match &server.status {
                Status::Connecting => ("Connecting to turingd…".into(), WAIT),
                Status::Live => (format!("Live · {} runs", server.model.runs.len()), OK),
                Status::Offline(_) => ("Offline · retrying turingd".into(), BAD),
            };
        }
        ("Demo data".into(), MUTE)
    }

    fn render_topbar(&self, now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let (status, color) = self.connection_label(cx);
        #[cfg(target_os = "macos")]
        let status = if self.viewport.0 > 760. { format!("{}   ·   {status}", self.dashboard_name(cx)) } else { self.dashboard_name(cx) };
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
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, _, cx| {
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
            .when(self.is_live(), |bar| bar.bg(c(SIDE)).border_b_1().border_color(c(LINE))
                .child(gpui::img(crate::appicon::app_icon("dark", 48)).size(px(23.)))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Turing"))
                .when(!self.panes.visible().is_empty(), |bar| bar
                    .child(div().h(px(14.)).w(px(1.)).bg(c(LINE)))
                    .child(div().size(px(7.)).rounded(px(4.)).bg(c(color)))
                    .child(div().max_w(px(self.viewport.0 * 0.28)).whitespace_nowrap().overflow_hidden().text_ellipsis().text_size(px(12.)).text_color(c(MUTE)).child(status))))
            .map(|bar| {
                #[cfg(target_os = "macos")]
                if self.is_live() {
                    return bar.child(div().id("devices").rounded(px(5.)).px(px(9.)).py(px(5.))
                        .bg(ca(FG, 0.06)).hover(|s| s.bg(ca(FG, 0.12))).cursor_pointer()
                        .flex().items_center().gap(px(7.)).child(icon(Icon::Server,14., c(FG))).child("Devices").when(self.viewport.0 > 640., |b| b.child(div().text_size(px(11.)).text_color(c(MUTE)).child("⌘D"))).on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| s.show_devices(cx))));
                }
                bar
            })
            .when(!self.is_live(), |bar| bar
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
            ))
            .child({
                // breadcrumb: "› mem-carry" while a run is open (NAR-04: hidden when narrow)
                let k = if self.viewport.0 <= 760. { 0.0 } else { self.crumb.get(now) };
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
            .when(self.is_live(), |bar| bar.child(div().id("add-pane-bar").flex().items_center().gap(px(6.)).rounded(px(5.))
                .h(px(28.)).px(px(8.)).cursor_pointer().hover(|s|s.bg(ca(FG,0.07)))
                .child(icon(Icon::Plus,15.,c(FG))).when(self.viewport.0 > 850.,|d|d.child("New pane"))
                .on_mouse_down(MouseButton::Left,cx.listener(|s,_,_,cx|{s.open_palette(Picker::NewPane(Dir::Row),"");cx.notify();}))))
            .children({
                // RCN-01: the "Reconnecting…" pill fades in with the ghost state
                let g = self.ghost_k(now);
                (g > 0.0).then(|| {
                    div()
                        .h(px(24.))
                        .px(px(10.))
                        .rounded(px(12.))
                        .flex()
                        .items_center()
                        .bg(ca(FG, 0.06))
                        .text_size(px(12.))
                        .text_color(c(MUTE))
                        .opacity(g)
                        .child("Reconnecting…")
                })
            })
            .child(
                div()
                    .id("search")
                    .group("ib")
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .bg(ca(FG, 0.06))
                    .text_color(c(MUTE))
                    .hover(|s| s.bg(ca(FG, 0.08)).text_color(c(FG)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                        s.open_palette(Picker::Root, "");
                        cx.notify();
                    }))
                    .when(self.viewport.0 > 600., |d| d.child("Commands"))
                    .child(icon(Icon::Search, 14., c(MUTE)).group_hover("ib", |s| s.text_color(c(FG))))
                    .child(div().font_family(MONO).text_size(px(11.)).opacity(0.65).child(if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl K" })),
            )
            .child(self.tipped(
                div()
                    .id("gear")
                    .group("ib")
                    .size(px(30.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c(MUTE))
                    .hover(|s| s.bg(ca(FG, 0.08)).text_color(c(FG)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            s.input();
                            s.open_settings(None);
                            cx.notify();
                        }),
                    )
                    .child(icon(Icon::Gear, 16., c(MUTE)).group_hover("ib", |s| s.text_color(c(FG)))),
                "gear",
                "Settings",
                Some(crate::palette::keys("⌘,")),
                cx,
            ))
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
