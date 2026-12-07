//! The app: state, input routing, frame building.

pub mod actions;
pub mod bench;
pub mod board;
pub mod btop;
pub mod chart;
pub mod chrome;
pub mod icons;
pub mod model;
pub mod palette;
pub mod panes;
pub mod perf;
pub mod prefs;
pub mod onboarding;
pub mod session;
pub mod settings;
pub mod term;
pub mod theme;
pub mod themes_data;
pub mod icon_data;
pub mod svgicon;
pub mod tree;
pub mod widgets;

use crate::gfx::anim::{ease, Tween};
use crate::gfx::paint::{Painter, Rect};
use board::Board;
use model::World;
use palette::Palette;
use perf::Perf;
use theme::*;
use tree::{dur, Dir, Kind, Pid, Shell, Spec};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Btop,
    Health,
    SplitRight,
    SplitDown,
    Zoom,
    Close,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    SegPanes,
    SegAgents,
    Search,
    Gear,
    Pane(Pid),
    Tool(Pid, Tool),
    Divider(usize, usize),
    ChartPlot(Pid),
    RunRow(Pid, usize),
    SecChip(usize),
    AddSec,
    MenuItem(usize),
    MenuScrim,
    Approve(u32),
    Deny(u32),
    Delete(u32),
    Card(u32),
    PalRow(usize),
    PalBox,
    Scrim,
    Undo(UndoKind),
    Machine(usize),
    BoardBg,
    WBack,
    WTab(usize),
    StateAnswer(bool),
    QlBox,
    /// generic hit for modules (owner, a, b): 1 settings, 2 onboarding, 3 tooltip-only
    Ui(u8, u16, u16),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum UndoKind {
    Board,
    Close,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum K {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Backspace,
    F12,
    Tab,
    Other,
}

#[derive(Clone, Debug)]
pub enum Input {
    Move([f32; 2]),
    Down([f32; 2]),
    Up([f32; 2]),
    /// lines; positive = scroll up / zoom in
    Wheel([f32; 2], f32),
    Key { key: K, ctrl: bool, alt: bool, shift: bool, meta: bool },
    Touch { id: u64, phase: u8, pos: [f32; 2] }, // phase 0 start, 1 move, 2 end
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ViewKind {
    Panes,
    Agents,
    /// a run opened from the Agents board
    Session,
}

pub struct Notice {
    pub text: String,
    pub undo: Option<UndoKind>,
    pub start: f64,
    pub dur: f64,
}

pub enum Drag {
    Chart { pane: Pid, last: [f32; 2] },
    Board { last: [f32; 2] },
    Divider { node: usize, k: usize, start: f32, sa: f32, tot: f32, sum: f32, row: bool },
}

#[derive(Clone, Copy)]
pub enum MenuFor {
    Section(usize),
    AddSection,
    Mbar,
}

pub struct Menu {
    pub anchor: Rect,
    pub for_: MenuFor,
    pub t_open: f64,
}

pub struct App {
    pub now: f64,
    pub size: [f32; 2],
    pub scale: f32,
    pub view: ViewKind,
    pub prev_view: ViewKind,
    pub seg_x: Tween,
    pub seg_w: Tween,
    pub view_fade: Tween,
    pub world: World,
    pub sh: Shell,
    pub mfocus: usize,
    /// machine-bar selection fill x, y, w, h (MBR-04)
    pub mthumb: [Tween; 4],
    /// machine-bar content insets l, t, r, b (MBR-03) and opacity (MBR-12)
    pub mbar_in: [Tween; 4],
    pub mbar_op: Tween,
    pub tip_state: chrome::TipState,
    /// reconnect demo (RCN-01): 0..1 ghost amount and when it clears (real time)
    pub ghost: Tween,
    pub ghost_until: f64,
    /// window-blurred dim (BLR-01), eased
    pub blur_f: Tween,
    pub menu: Option<Menu>,
    pub col_buf: Vec<[chart::ColVal; 2]>,
    /// the chart pane the pointer/touch last used (pinch zoom, bench pan)
    pub active_chart: Option<Pid>,
    /// a chart's y range is still easing toward its target
    pub chart_settling: bool,
    pub board: Board,
    pub palette: Palette,
    pub notices: Vec<Notice>,
    pub perf: Perf,
    pub show_perf: bool,
    pub perf_f: Tween,
    pub mouse: [f32; 2],
    pub hover: Option<Hit>,
    pub drag: Option<Drag>,
    pub down_at: [f32; 2],
    last_click: (f64, [f32; 2]),
    pub hits: Vec<(Rect, Hit)>,
    pub needs_redraw: bool,
    pub bench: Option<bench::Script>,
    pub adapter: String,
    pub backend: String,
    pub quit: bool,
    pub content_seq: u64,
    touches: Vec<(u64, [f32; 2])>,
    pinch: Option<(f32, f64, f64)>,
    pub dot_step: usize,
    next_dot: f64,
    pub frames: u64,
    pub narrow: bool,
    pub term_jump: bool,
    // session view (SPEC-v2 §6)
    pub view_area: Rect,
    pub exp: Option<session::Expander>,
    pub sess_card: Option<u32>,
    pub pending_open: Option<u32>,
    pub press_card: Option<u32>,
    /// tooltips registered this frame (NTC-03): rect, text ("label|shortcut")
    pub tips: Vec<(Rect, String)>,
    pub wcur: usize,
    pub wprev: usize,
    pub wtab: Tween,
    pub ql: Tween,
    pub ql_open: bool,
    // v3
    pub prefs: prefs::Prefs,
    /// real time (timers, notices); `now` is the animation clock (runs at 1/mult)
    pub rnow: f64,
    pub sys_dark: bool,
    pub blurred: bool,
    theming: Option<(theme::Theme, theme::Theme, f64)>,
    /// macOS key map (Mod = Cmd, machines on Ctrl+1..4); else Mod = Ctrl, machines on Alt+1..4
    pub mac: bool,
    pub settings: settings::Settings,
    pub onb: onboarding::Onb,
}

impl App {
    pub fn new(size: [f32; 2], scale: f32) -> Self {
        let t = web_time::Instant::now();
        let world = World::new();
        log::info!("generated 15M points (3 arms x 5 seeds x 1M) in {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
        App {
            now: 0.0,
            size,
            scale,
            view: ViewKind::Panes,
            prev_view: ViewKind::Panes,
            seg_x: Tween::new(-1.0),
            seg_w: Tween::new(-1.0),
            view_fade: Tween::new(1.0),
            world,
            sh: Shell::new(),
            mfocus: 0,
            mthumb: [Tween::new(-1.0), Tween::new(-1.0), Tween::new(-1.0), Tween::new(-1.0)],
            mbar_in: [Tween::new(-1.0), Tween::new(-1.0), Tween::new(-1.0), Tween::new(-1.0)],
            mbar_op: Tween::linear(1.0),
            ghost: Tween::linear(0.0),
            ghost_until: -1.0,
            blur_f: Tween::linear(0.0),
            tip_state: chrome::TipState { text: String::new(), since: 0.0, suppressed: false },
            menu: None,
            col_buf: Vec::new(),
            active_chart: None,
            chart_settling: false,
            board: Board::new(),
            palette: Palette::new(),
            notices: Vec::new(),
            perf: Perf::new(),
            show_perf: false,
            perf_f: Tween::linear(0.0),
            mouse: [-100.0, -100.0],
            hover: None,
            drag: None,
            down_at: [0.0; 2],
            last_click: (-10.0, [0.0; 2]),
            hits: Vec::new(),
            needs_redraw: true,
            bench: None,
            adapter: String::new(),
            backend: String::new(),
            quit: false,
            content_seq: 0,
            touches: Vec::new(),
            pinch: None,
            dot_step: 0,
            next_dot: 0.32,
            frames: 0,
            narrow: false,
            term_jump: true,
            view_area: Rect::default(),
            exp: None,
            sess_card: None,
            pending_open: None,
            press_card: None,
            tips: Vec::new(),
            wcur: 0,
            wprev: 0,
            wtab: Tween::linear(1.0),
            ql: Tween::linear(0.0),
            ql_open: false,
            prefs: prefs::Prefs::new(true),
            rnow: 0.0,
            sys_dark: true,
            blurred: false,
            theming: None,
            mac: detect_mac(),
            settings: settings::Settings::new(),
            onb: onboarding::Onb::new(),
        }
    }

    /// Advance the clocks. The animation clock runs at 1/mult of real time (slow motion x5,
    /// Snappy x0.7); with motion Off it jumps ahead so every animation ends at once (MOT-02/06).
    pub fn tick_clock(&mut self, real: f64) {
        let dt = (real - self.rnow).max(0.0);
        self.rnow = real;
        let m = self.prefs.mult();
        self.now += if m <= 0.0 { if dt > 0.0 { 1000.0 } else { 0.0 } } else { dt / m };
    }

    pub fn load_prefs(&mut self) {
        self.prefs = prefs::Prefs::new(false);
        self.apply_all(false);
        if !self.prefs.flag("onboarded") {
            self.start_onb();
            self.onb.t.snap(1.0);
        }
        if self.prefs.is("startView", "agents") {
            self.view = ViewKind::Agents;
            self.prev_view = ViewKind::Agents;
        }
    }

    pub fn is_dark(&self) -> bool {
        match self.prefs.get("appearance") {
            "dark" => true,
            "light" => false,
            _ => self.sys_dark,
        }
    }
    pub fn cur_theme_name(&self) -> String {
        self.prefs.get(if self.is_dark() { "darkTheme" } else { "lightTheme" }).to_string()
    }

    /// The mockup's applyAll: derive the theme, set the ease mode, optionally crossfade (TOK-11).
    pub fn apply_all(&mut self, animate: bool) {
        let target = theme::derive(theme::theme_by_name(&self.cur_theme_name()));
        crate::gfx::anim::set_ease_mode(match self.prefs.get("motion") {
            "snappy" => 1,
            "off" => 2,
            _ => 0,
        });
        if animate && self.prefs.mult() > 0.0 {
            self.theming = Some((*theme::th(), target, self.now));
        } else {
            self.theming = None;
            theme::set_theme(target);
        }
        self.term_jump = true;
        self.needs_redraw = true;
        self.content_seq += 1;
    }

    pub fn set_pref(&mut self, k: &str, v: &str) {
        self.prefs.set(k, v);
        self.apply_all(true);
    }

    /// Register a tooltip for this frame. Text "Label|⌘D" shows the part after | as a key hint.
    pub fn tip(&mut self, r: Rect, s: impl Into<String>) {
        self.tips.push((r, s.into()));
    }
    /// Mod key label: "⌘" on macOS, "Ctrl+" elsewhere (for shortcut hints).
    pub fn mod_label(&self) -> &'static str {
        if self.mac { "⌘" } else { "Ctrl+" }
    }

    /// Open an agent CLI in a terminal beside the focused pane (TRM-08). None = default agent.
    pub fn open_agent(&mut self, cli: Option<&str>) {
        self.open_agent_impl(cli);
    }
    /// Palette "Simulate Lost Connection" (RCN-01): ghost state for 2.6 s.
    pub fn reconnect_demo(&mut self) {
        self.ghost_until = self.rnow + 2.6;
        self.ghost.set(1.0, self.now, dur::FAST);
    }
    /// Leave the session view without the expander (SES-05).
    pub fn close_session_quiet(&mut self) {
        if self.view == ViewKind::Session {
            self.sh.unzoom_now();
            self.exp = None;
            self.board.hidden = None;
        }
    }
    /// Create a pane of `kind` beside the focused one (right, or below), optionally on a
    /// given machine's section (PAL-12/13).
    pub fn new_pane(&mut self, kind: Kind, machine: Option<usize>, below: bool) {
        let dir = if below { Dir::Col } else { Dir::Row };
        let visible = self.sh.try_pane(self.sh.focus).map(|p| p.closing.is_none() && self.sh.section_visible(p.sec)).unwrap_or(false);
        if !visible && self.view != ViewKind::Panes {
            self.close_session_quiet();
            self.set_view(ViewKind::Panes);
        }
        let mut target = self.sh.focus;
        if let Some(m) = machine {
            let here = self.sh.try_pane(target).map(|p| self.sh.sections[p.sec].machine == m && self.sh.section_visible(p.sec)).unwrap_or(false);
            if !here {
                if self.mfocus != 0 && self.mfocus != m + 1 {
                    self.focus_machine(0);
                }
                let si = match self.sh.sections.iter().position(|s| s.ws == tree::WS_PANES && s.machine == m) {
                    Some(si) => si,
                    None => self.sh.add_section(m, Spec::P(Kind::Health), 1.0, self.now, true),
                };
                target = self.sh.first_pane(self.sh.sections[si].root);
            }
        }
        let id = self.split_checked(target, dir, kind);
        if self.sh.pane(id).kind == Kind::Chart {
            self.active_chart = Some(id);
        }
    }

    pub fn hit_at(&self, p: [f32; 2]) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(p)).map(|(_, h)| *h)
    }
    pub fn hit_rect(&self, h: Hit) -> Option<Rect> {
        self.hits.iter().rev().find(|(_, x)| *x == h).map(|(r, _)| *r)
    }

    pub fn notice(&mut self, text: impl Into<String>, undo: bool, dur: f64) {
        self.notice_k(text, if undo { Some(UndoKind::Board) } else { None }, dur);
    }
    pub fn notice_k(&mut self, text: impl Into<String>, undo: Option<UndoKind>, dur: f64) {
        if undo.is_some() {
            self.notices.retain(|n| n.undo != undo);
        }
        self.notices.push(Notice { text: text.into(), undo, start: self.rnow, dur });
        if self.notices.len() > 3 {
            self.notices.remove(0);
        }
    }

    /// Is a UI animation (not data ticks) running? Used by the bench's anim block.
    pub fn ui_animating(&self) -> bool {
        let n = self.now;
        self.seg_x.active(n) || self.view_fade.active(n) || self.mthumb.iter().any(|t| t.active(n)) || self.mbar_in.iter().any(|t| t.active(n)) || self.mbar_op.active(n) || self.sh.animating(n) || self.board.animating(n) || self.exp.is_some() || self.wtab.active(n) || self.ql.active(n)
    }

    /// Anything still moving? (drives continuous redraw vs. idle ticks)
    pub fn animating(&self) -> bool {
        let n = self.now;
        self.ui_animating()
            || self.perf_f.active(n)
            || self.palette.animating(n)
            || self.menu.as_ref().map(|m| n - m.t_open < 0.12).unwrap_or(false)
            || self.chart_settling
            || self.notices.iter().any(|x| self.rnow - x.start < 0.25 || x.start + x.dur - self.rnow < 0.25)
            || self.theming.is_some()
            || self.settings_animating()
            || self.onb_animating()
            || self.onb.shown
            || self.ghost.active(n)
            || self.blur_f.active(n)
            || self.show_perf
    }

    /// Next time something changes without input (data tick, notice expiry...).
    pub fn next_wake(&self) -> f64 {
        let mut t = self.world.next_tick.min(self.world.next_len_tick).min(self.next_dot);
        for x in &self.notices {
            t = t.min(x.start + x.dur);
        }
        t = t.min(self.board.next_wake());
        if self.ghost_until > 0.0 {
            t = t.min(self.ghost_until);
        }
        if !self.tip_state.text.is_empty() && !self.tip_state.suppressed {
            t = t.min(self.tip_state.since + 0.5);
        }
        if self.palette.open {
            t = t.min(self.rnow + 0.5); // caret blink
        }
        t
    }

    pub fn set_view(&mut self, v: ViewKind) {
        if self.view != v {
            self.prev_view = self.view;
            self.view = v;
            self.view_fade = Tween { from: 0.0, to: 1.0, start: self.now, dur: dur::VIEW, linear: false };
            self.drag = None;
            self.menu = None;
            match v {
                ViewKind::Panes => self.sh.switch_ctx(tree::WS_PANES),
                ViewKind::Session => self.sh.switch_ctx(self.wcur as u8 + 1),
                ViewKind::Agents => {}
            }
            if v == ViewKind::Panes {
                // stagger in: each pane 55 ms after the previous
                for (i, id) in self.sh.visible_panes().into_iter().enumerate() {
                    self.sh.pane_mut(id).stag = Some(self.now + i as f64 * dur::STAG);
                }
            }
        }
    }

    pub fn focus_machine(&mut self, k: usize) {
        let now = self.now;
        self.mfocus = k;
        self.menu = None;
        self.board.filter = if k == 0 { None } else { Some(k - 1) };
        if k > 0 && !self.sh.sections.iter().any(|s| s.ws == tree::WS_PANES && s.machine == k - 1) {
            self.sh.add_section(k - 1, Spec::S(Dir::Col, vec![(1.0, Spec::P(Kind::Health)), (1.0, Spec::P(Kind::Btop))]), 1.0, now, true);
        }
        let mut first = None;
        for s in self.sh.sections.iter_mut().filter(|s| s.ws == tree::WS_PANES) {
            let show = k == 0 || s.machine == k - 1;
            s.grow.set(if show { s.base } else { 0.0001 }, now, dur::SPLIT);
            s.op.set(if show { 1.0 } else { 0.0 }, now, dur::SPLIT);
            if show && first.is_none() {
                first = Some(s.root);
            }
        }
        if let Some(r) = first {
            let focus_visible = self.sh.try_pane(self.sh.focus).map(|p| self.sh.section_visible(p.sec)).unwrap_or(false);
            if !focus_visible {
                let fp = self.sh.first_pane(r);
                self.sh.set_focus(fp, now);
            }
        }
        if self.view != ViewKind::Panes {
            self.set_view(ViewKind::Panes);
        }
    }

    /// Set a machine's icon (index into `svgicon::MICONS`) and show the notice (SET-08).
    pub fn set_machine_icon(&mut self, m: usize, icon: u8) {
        if self.world.machs[m].icon == icon {
            return;
        }
        self.world.machs[m].icon = icon;
        let name = self.world.machs[m].name;
        self.notice(format!("{} icon changed · machine.set_icon", name), false, 2.6);
        self.content_seq += 1;
    }

    pub fn set_section_machine(&mut self, si: usize, m: usize) {
        let s = &mut self.sh.sections[si];
        if s.machine == m {
            return;
        }
        s.area_op.set(0.25, self.now, dur::FAST);
        s.swap = Some((m, self.now + dur::FAST as f64));
        let name = self.world.machs[m].name;
        self.notice(format!("Section now shows {} · section.set_machine", name), false, 2.6);
    }

    pub fn pane_split(&mut self, dir: Dir) {
        let f = self.sh.focus;
        let Some(fp) = self.sh.try_pane(f) else { return };
        let kind = match dir {
            Dir::Row => Kind::Chart,
            Dir::Col => Kind::Term,
        };
        let _ = fp;
        let id = self.split_checked(f, dir, kind);
        if self.sh.pane(id).kind == Kind::Chart {
            self.active_chart = Some(id);
        }
    }
    fn pane_tool_split(&mut self, id: Pid, dir: Dir) {
        let kind = match (dir, self.sh.pane(id).kind) {
            (Dir::Row, Kind::Health) => Kind::Runs,
            (Dir::Row, _) => Kind::Chart,
            (Dir::Col, _) => Kind::Term,
        };
        let nid = self.split_checked(id, dir, kind);
        if kind == Kind::Chart {
            self.active_chart = Some(nid);
        }
    }

    pub fn pane_close(&mut self, id: Pid) {
        match self.sh.close(id, self.now) {
            Ok(title) => self.notice_k(format!("Closed {}", title), Some(UndoKind::Close), 5.0),
            Err(m) if !m.is_empty() => self.notice(m, false, 2.2),
            _ => {}
        }
    }

    pub fn undo_close(&mut self) {
        if self.sh.undo_close(self.now) {
            self.notices.retain(|n| n.undo != Some(UndoKind::Close));
        }
    }

    /// Make sure a chart pane exists (the v1 pan bench needs one): split cthulhu's Health.
    pub fn ensure_chart(&mut self) -> Pid {
        let sh = &self.sh;
        if let Some(p) = sh.panes.iter().find(|p| p.kind == Kind::Chart && p.closing.is_none() && sh.sections[p.sec].ws == tree::WS_PANES) {
            let id = p.id;
            self.active_chart = Some(id);
            return id;
        }
        let root = self.sh.sections[0].root;
        let h = self.sh.first_pane(root);
        let id = self.sh.split(h, Dir::Row, Kind::Chart, self.now);
        self.active_chart = Some(id);
        id
    }

    /// Open the palette with the agent sessions as `~` items.
    pub fn open_palette(&mut self) {
        self.palette.extra = self
            .board
            .cards
            .iter()
            .filter(|c| c.col != board::Col::Settled && c.deleting.is_none())
            .map(|c| (c.q.clone(), format!("agent · {}", c.loop_name), c.id))
            .collect();
        self.palette.open(self.now);
    }

    pub fn toggle_perf(&mut self) {
        self.show_perf = !self.show_perf;
        self.perf_f.set(if self.show_perf { 1.0 } else { 0.0 }, self.now, 0.12);
    }

    /// Route one input event. `t` is when it was generated (OS receipt or synthetic injection).
    pub fn input(&mut self, ev: Input, t: f64) {
        self.perf.input_at(t);
        self.needs_redraw = true;
        self.content_seq += 1;
        match ev {
            Input::Move(p) => self.on_move(p),
            Input::Down(p) => self.on_down(p),
            Input::Up(p) => self.on_up(p),
            Input::Wheel(p, dy) => self.on_wheel(p, dy),
            Input::Key { key, ctrl, alt, shift, meta } => self.on_key(key, ctrl, alt, shift, meta),
            Input::Touch { id, phase, pos } => self.on_touch(id, phase, pos),
        }
    }

    fn chart_at(&self, p: [f32; 2]) -> Option<Pid> {
        match self.hit_at(p) {
            Some(Hit::ChartPlot(id)) => Some(id),
            _ => None,
        }
    }

    fn on_move(&mut self, p: [f32; 2]) {
        self.mouse = p;
        match &mut self.drag {
            Some(Drag::Chart { pane, last }) => {
                let dx = p[0] - last[0];
                *last = p;
                let id = *pane;
                if let Some(pn) = self.sh.panes.iter_mut().find(|x| x.id == id) {
                    let w = pn.chart.plot.w.max(1.0);
                    pn.chart.view.pan_px(dx as f64, w as f64);
                }
            }
            Some(Drag::Board { .. }) => {
                self.board_move(p);
            }
            Some(Drag::Divider { node, k, start, sa, tot, sum, row }) => {
                let pos = if *row { p[0] } else { p[1] };
                let f = ((*sa + pos - *start) / tot.max(1.0)).clamp(0.12, 0.88);
                let (node, k, sum) = (*node, *k, *sum);
                if let tree::NodeK::Split(_, kids) = &self.sh.node(node).k {
                    let (a, b) = (kids[k - 1], kids[k]);
                    self.sh.node_mut(a).grow.snap(f * sum);
                    self.sh.node_mut(b).grow.snap((1.0 - f) * sum);
                }
            }
            None => {}
        }
        self.hover = self.hit_at(p);
        self.update_chart_hover();
    }

    fn update_chart_hover(&mut self) {
        let h = self.chart_at(self.mouse);
        let mx = self.mouse[0];
        for pn in self.sh.panes.iter_mut().filter(|x| x.kind == Kind::Chart) {
            pn.chart.hover_x = if h == Some(pn.id) && self.drag.is_none() {
                let x = mx - pn.chart.plot.x;
                if x >= 0.0 && x <= pn.chart.plot.w { Some(x) } else { None }
            } else {
                None
            };
        }
    }

    fn on_down(&mut self, p: [f32; 2]) {
        self.mouse = p;
        self.down_at = p;
        let h = self.hit_at(p);
        self.tip_state.suppressed = true;
        if self.onb_down(h, p) || (!self.palette.open && self.settings_down(h, p)) {
            return;
        }
        if self.palette.open {
            match h {
                Some(Hit::PalRow(i)) => {
                    self.palette.sel = i;
                    if let Some(a) = self.palette.selected_action() {
                        self.palette.close(self.now);
                        self.run_action(a);
                    }
                }
                Some(Hit::PalBox) => {}
                _ => self.palette.close(self.now),
            }
            return;
        }
        if let Some(m) = &self.menu {
            let for_ = m.for_;
            match h {
                Some(Hit::MenuItem(i)) => self.menu_pick(for_, i),
                Some(Hit::MenuScrim) if self.menu_box().map(|r| r.contains(p)).unwrap_or(false) => {}
                _ => self.menu = None,
            }
            return;
        }
        if self.board_down(h, p) || self.panes_down(h) {
            self.update_chart_hover();
            return;
        }
        let now = self.now;
        match h {
            Some(Hit::SegPanes) => self.set_view(ViewKind::Panes),
            Some(Hit::Machine(i)) => self.focus_machine(i),
            Some(chrome::MBAR_PLUS) => {
                let r = self.hit_rect(chrome::MBAR_PLUS).unwrap_or_default();
                self.menu = Some(Menu { anchor: r, for_: MenuFor::Mbar, t_open: now });
            }
            Some(Hit::SegAgents) if self.view == ViewKind::Session => self.close_session(),
            Some(Hit::SegAgents) => self.set_view(ViewKind::Agents),
            Some(Hit::WBack) => self.close_session(),
            Some(Hit::WTab(i)) => self.go_tab(i),
            Some(Hit::StateAnswer(yes)) => self.answer_ask(yes),
            Some(Hit::QlBox) => {}
            Some(Hit::Search) => self.open_palette(),
            Some(Hit::Gear) => self.open_settings(),
            Some(Hit::ChartPlot(id)) => {
                self.sh.set_focus(id, now);
                self.active_chart = Some(id);
                let dbl = self.now - self.last_click.0 < 0.35 && (p[0] - self.last_click.1[0]).abs() < 6.0 && (p[1] - self.last_click.1[1]).abs() < 6.0;
                self.last_click = (self.now, p);
                if dbl {
                    self.sh.pane_mut(id).chart.view = chart::View::default();
                    self.last_click.0 = -10.0;
                } else {
                    self.drag = Some(Drag::Chart { pane: id, last: p });
                }
            }
            Some(Hit::Pane(id)) => self.sh.set_focus(id, now),
            Some(Hit::Tool(id, t)) => {
                self.sh.set_focus(id, now);
                match t {
                    Tool::SplitRight => self.pane_tool_split(id, Dir::Row),
                    Tool::SplitDown => self.pane_tool_split(id, Dir::Col),
                    Tool::Zoom => self.sh.toggle_zoom(now),
                    Tool::Close => self.pane_close(id),
                    Tool::Btop => self.sh.morph(id, Kind::Btop, now),
                    Tool::Health => self.sh.morph(id, Kind::Health, now),
                }
            }
            Some(Hit::RunRow(id, i)) => {
                self.sh.set_focus(id, now);
                let mi = self.sh.sections[self.sh.pane(id).sec].machine;
                if let Some(r) = self.world.runs(mi).get(i) {
                    if let Some(a) = r.arm {
                        if a != 0 {
                            self.world.arm = a;
                        }
                        self.world.seed = r.seed;
                    }
                }
            }
            Some(Hit::Divider(node, k)) => {
                if let tree::NodeK::Split(d, kids) = &self.sh.node(node).k {
                    let row = *d == Dir::Row;
                    let (a, b) = (kids[k - 1], kids[k]);
                    let ra = self.node_rect(a);
                    let rb = self.node_rect(b);
                    let (sa, tot) = if row { (ra.w, ra.w + rb.w) } else { (ra.h, ra.h + rb.h) };
                    let sum = self.sh.node(a).grow.get(now) + self.sh.node(b).grow.get(now);
                    self.drag = Some(Drag::Divider { node, k, start: if row { p[0] } else { p[1] }, sa, tot, sum, row });
                }
            }
            Some(Hit::SecChip(si)) => {
                let r = self.hit_rect(Hit::SecChip(si)).unwrap_or_default();
                self.menu = Some(Menu { anchor: r, for_: MenuFor::Section(si), t_open: now });
            }
            Some(Hit::AddSec) => {
                let r = self.hit_rect(Hit::AddSec).unwrap_or_default();
                let a = Rect::new(r.x, r.cy() - 14.0, r.w, 28.0);
                self.menu = Some(Menu { anchor: a, for_: MenuFor::AddSection, t_open: now });
            }
            Some(Hit::Undo(UndoKind::Close)) => self.undo_close(),
            _ => {}
        }
        self.update_chart_hover();
    }

    fn menu_box(&self) -> Option<Rect> {
        self.hits.iter().rev().filter(|(_, h)| *h == Hit::MenuScrim).nth(0).map(|(r, _)| *r)
    }

    /// Bounding rect of a tree node (union of its panes' rects).
    fn node_rect(&self, n: usize) -> Rect {
        let mut ids = Vec::new();
        self.sh.panes_in(n, &mut ids);
        let mut r: Option<Rect> = None;
        for id in ids {
            let q = self.sh.pane(id).rect;
            r = Some(match r {
                None => q,
                Some(a) => {
                    let x = a.x.min(q.x);
                    let y = a.y.min(q.y);
                    Rect::new(x, y, a.r().max(q.r()) - x, a.b().max(q.b()) - y)
                }
            });
        }
        r.unwrap_or_default()
    }

    fn on_up(&mut self, p: [f32; 2]) {
        self.mouse = p;
        self.board_up(p);
        self.drag = None;
    }

    fn on_wheel(&mut self, p: [f32; 2], dy: f32) {
        self.mouse = p;
        if self.palette_wheel(dy) {
            return;
        }
        if self.onb_wheel(p, dy) || self.palette.open || self.menu.is_some() || self.settings_wheel(p, dy) {
            return;
        }
        if self.view == ViewKind::Agents {
            self.board.scroll_by(-dy * 40.0);
            return;
        }
        if let Some(id) = self.chart_at(p) {
            let pn = self.sh.pane_mut(id);
            let plot = pn.chart.plot;
            let f = ((p[0] - plot.x) / plot.w.max(1.0)).clamp(0.0, 1.0) as f64;
            pn.chart.view.zoom_about(0.8f64.powf(dy as f64), f);
            self.active_chart = Some(id);
            return;
        }
        // scroll a Runs pane
        let target = self.sh.panes.iter().find(|x| x.kind == Kind::Runs && x.rect.contains(p) && x.closing.is_none() && self.sh.section_visible(x.sec)).map(|x| x.id);
        if let Some(id) = target {
            self.sh.pane_mut(id).scroll -= dy * 30.0;
        }
    }

    /// The KEY table. Mod = Cmd on macOS, Ctrl elsewhere. Machines: Ctrl+1..9 on macOS,
    /// Alt+1..9 elsewhere. Open default agent: Ctrl+Cmd+C on macOS, Ctrl+Alt+C elsewhere.
    fn on_key(&mut self, key: K, raw_ctrl: bool, alt: bool, shift: bool, meta: bool) {
        let cmd = if self.mac { meta } else { raw_ctrl };
        let lower = match key {
            K::Char(c) => K::Char(c.to_ascii_lowercase()),
            k => k,
        };
        if key == K::F12 {
            self.toggle_perf();
            return;
        }
        if self.onb_key(key) {
            return;
        }
        if cmd && !shift && lower == K::Char('k') {
            if self.palette.open { self.palette.close(self.now) } else { self.open_palette_prefix("") }
            return;
        }
        if self.palette.open {
            self.palette_key(key, raw_ctrl, cmd);
            return;
        }
        if self.settings_key(key, cmd, shift) {
            return;
        }
        if self.menu.is_some() {
            if key == K::Escape {
                self.menu = None;
            }
            return;
        }
        // open the default agent (TRM-08)
        let agent_combo = if self.mac { raw_ctrl && meta } else { raw_ctrl && alt };
        if agent_combo && lower == K::Char('c') {
            self.open_agent(None);
            return;
        }
        // machine bar items (MBR-08)
        let mach_mod = if self.mac { raw_ctrl && !meta && !alt } else { alt && !raw_ctrl };
        if mach_mod && !shift {
            if let K::Char(c @ '1'..='9') = lower {
                let k = c as usize - '1' as usize;
                if k <= self.world.machs.len() {
                    self.focus_machine(k);
                }
                return;
            }
        }
        let now = self.now;
        if cmd {
            let panes = self.view == ViewKind::Panes || self.view == ViewKind::Session;
            let sess = self.view == ViewKind::Session;
            match lower {
                K::Char('y') => self.toggle_ql(),
                K::Char('p') => self.open_palette_prefix(if shift { "" } else { "~" }),
                K::Char('n') => self.new_pane_picker(shift),
                K::Char(',') | K::Char('<') => self.open_settings(),
                K::Char('[') | K::Char('{') if sess && shift => self.go_tab(self.wcur.saturating_sub(1)),
                K::Char(']') | K::Char('}') if sess && shift => self.go_tab(self.wcur + 1),
                K::Char('1') if sess => self.go_tab(0),
                K::Char('2') if sess => self.go_tab(1),
                K::Char('3') if sess => self.go_tab(2),
                K::Char('1') => self.set_view(ViewKind::Panes),
                K::Char('2') => self.set_view(ViewKind::Agents),
                K::Char('z') => {
                    self.board_undo_key();
                }
                K::Char('d') if panes => self.pane_split(if shift { Dir::Col } else { Dir::Row }),
                K::Char('w') if panes => self.pane_close(self.sh.focus),
                K::Char('t') if panes && shift => self.undo_close(),
                K::Enter if panes && shift => self.sh.toggle_zoom(now),
                K::Left if panes => self.sh.focus_dir(-1.0, 0.0, now),
                K::Right if panes => self.sh.focus_dir(1.0, 0.0, now),
                K::Up if panes => self.sh.focus_dir(0.0, -1.0, now),
                K::Down if panes => self.sh.focus_dir(0.0, 1.0, now),
                _ => {}
            }
            return;
        }
        if raw_ctrl || meta {
            return;
        }
        if self.view == ViewKind::Panes || self.view == ViewKind::Session {
            // typing goes to a focused, visible terminal (TRM-04)
            let f = self.sh.focus;
            let is_term = self.sh.try_pane(f).map(|p| p.kind == Kind::Term && p.closing.is_none() && self.sh.section_visible(p.sec)).unwrap_or(false);
            if is_term && !alt {
                let t = &mut self.sh.pane_mut(f).term;
                match key {
                    K::Char(c) => {
                        t.key_char(c);
                        return;
                    }
                    K::Backspace => {
                        t.backspace();
                        return;
                    }
                    K::Enter => {
                        if let term::TermOut::Btop = t.enter() {
                            self.sh.morph(f, Kind::Btop, now);
                        }
                        return;
                    }
                    _ => {}
                }
            } else {
                // chart scrub (CHT-09)
                match key {
                    K::Char(',') => return self.chart_scrub(-1),
                    K::Char('<') => return self.chart_scrub(-10),
                    K::Char('.') => return self.chart_scrub(1),
                    K::Char('>') => return self.chart_scrub(10),
                    _ => {}
                }
            }
        }
        if key == K::Escape {
            self.drag = None;
            if self.ql_open {
                self.toggle_ql();
            } else if !self.sh.unzoom(now) && self.view == ViewKind::Session {
                self.close_session();
            }
        }
    }

    fn on_touch(&mut self, id: u64, phase: u8, pos: [f32; 2]) {
        match phase {
            0 => {
                self.touches.retain(|t| t.0 != id);
                self.touches.push((id, pos));
                if self.touches.len() == 1 {
                    self.on_move(pos);
                    self.on_down(pos);
                } else if self.touches.len() == 2 {
                    // second finger: switch from drag to pinch (chart only)
                    self.drag = None;
                    let c0 = self.chart_at(self.touches[0].1);
                    let c1 = self.chart_at(self.touches[1].1);
                    if let (Some(a), Some(b)) = (c0, c1) {
                        if a == b {
                            self.active_chart = Some(a);
                            let v = self.sh.pane(a).chart.view;
                            let d = dist(self.touches[0].1, self.touches[1].1).max(1.0);
                            self.pinch = Some((d, v.x0, v.x1));
                        }
                    }
                }
            }
            1 => {
                if let Some(t) = self.touches.iter_mut().find(|t| t.0 == id) {
                    t.1 = pos;
                }
                if let (Some((d0, x0, x1)), 2, Some(cid)) = (self.pinch, self.touches.len(), self.active_chart) {
                    let a = self.touches[0].1;
                    let b = self.touches[1].1;
                    let d = dist(a, b).max(1.0);
                    let c = &mut self.sh.pane_mut(cid).chart;
                    let mid = ((a[0] + b[0]) * 0.5 - c.plot.x) / c.plot.w.max(1.0);
                    let span0 = x1 - x0;
                    let span = (span0 * (d0 / d) as f64).clamp(50.0, chart::N as f64);
                    let anchor = x0 + span0 * mid as f64;
                    c.view.x0 = anchor - span * mid as f64;
                    c.view.x1 = c.view.x0 + span;
                    c.view.clamp();
                } else if self.touches.first().map(|t| t.0) == Some(id) {
                    self.on_move(pos);
                }
            }
            _ => {
                let was_first = self.touches.first().map(|t| t.0) == Some(id);
                self.touches.retain(|t| t.0 != id);
                if self.touches.len() < 2 {
                    self.pinch = None;
                }
                if was_first && self.touches.is_empty() {
                    self.on_up(pos);
                    self.hover = None;
                    self.mouse = [-100.0, -100.0];
                    self.update_chart_hover();
                }
            }
        }
    }

    /// Per-frame state advance (timers, data ticks, view anims).
    pub fn update(&mut self, real: f64) {
        self.tick_clock(real);
        if let Some((a, b, t0)) = self.theming {
            let k = ((self.now - t0) / 0.2).clamp(0.0, 1.0) as f32;
            theme::set_theme(a.blend(&b, k));
            if k >= 1.0 {
                self.theming = None;
            }
        }
        let anim_now = self.now;
        let now = real;
        while now >= self.world.next_tick {
            self.world.tick();
            self.world.next_tick += 1.0;
            if now - self.world.next_tick > 2.0 {
                self.world.next_tick = now + 1.0;
            }
            self.content_seq += 1;
        }
        while now >= self.world.next_len_tick {
            self.world.tick_len();
            self.world.next_len_tick += 0.7;
            if now - self.world.next_len_tick > 2.0 {
                self.world.next_len_tick = now + 0.7;
            }
        }
        while now >= self.next_dot {
            self.dot_step += 1;
            self.next_dot += 0.32;
            if now - self.next_dot > 2.0 {
                self.next_dot = now + 0.32;
            }
        }
        let now = anim_now;
        self.sh.update(now);
        self.update_session(now);
        let evs = self.board.update(now);
        self.board_events(evs);
        self.board_tick();
        if self.ghost_until > 0.0 && self.rnow >= self.ghost_until {
            self.ghost_until = -1.0;
            self.ghost.set(0.0, self.now, dur::FAST);
            self.notice("Reconnected · replayed 42 events", false, 3.2);
        }
        self.blur_f.set(if self.blurred { 1.0 } else { 0.0 }, self.now, dur::FAST);
        let r = self.rnow;
        self.notices.retain(|x| r < x.start + x.dur);
    }

    /// Build the whole frame into the painter.
    pub fn build(&mut self, p: &mut Painter) {
        self.hits.clear();
        self.tips.clear();
        self.sh.dividers.clear();
        self.chart_settling = false;
        self.frames += 1;
        let now = self.now;
        let [w, h] = self.size;
        self.narrow = w < 900.0;
        p.rect(Rect::new(0.0, 0.0, w, h), 0.0, BG());
        // onboarding hides the app (ONB-01): opacity 1-k (scale and blur not done)
        let hid = self.app_hidden();
        p.save();
        p.opacity = 1.0 - hid;
        self.draw_machine_bar(p, h);
        self.draw_top_bar(p, w);
        let [il, it, ir, ib] = self.mbar_insets();
        let area = Rect::new(il, 46.0 + it, w - il - ir, h - 46.0 - it - ib);
        self.view_area = area;
        // pane hover (tools fade in, 90 ms)
        let hover_pane = {
            let sh = &self.sh;
            let m = self.mouse;
            let zoom_on = sh.zoom.filter(|_| sh.zoom_t.to > 0.5);
            match zoom_on {
                Some(z) if sh.sections[sh.pane(z).sec].area.contains(m) => Some(z),
                _ => sh.panes.iter().filter(|p| p.rect.contains(m) && p.closing.is_none() && sh.section_visible(p.sec)).map(|p| p.id).last(),
            }
        };
        let in_panes = self.view == ViewKind::Panes || self.view == ViewKind::Session;
        for pn in self.sh.panes.iter_mut() {
            let on = in_panes && hover_pane == Some(pn.id);
            pn.hover_f.set(if on { 1.0 } else { 0.0 }, now, 0.09);
        }
        // Panes <-> Agents: crossfade with a small slide (view 220)
        let t = self.view_fade.get(now).clamp(0.0, 1.0);
        let crossing = self.view_fade.active(now) && self.prev_view != self.view;
        if crossing {
            let hits = self.hits.len();
            p.save();
            p.opacity = (1.0 - t) * (1.0 - 0.55 * self.ghost.get(now).clamp(0.0, 1.0));
            p.origin[0] += -12.0 * t * if self.view == ViewKind::Agents { 1.0 } else { -1.0 };
            let pv = self.prev_view;
            self.draw_view(p, pv, area);
            p.restore();
            self.hits.truncate(hits);
        }
        let g = self.ghost.get(now).clamp(0.0, 1.0);
        p.save();
        p.opacity = (if crossing { t } else { 1.0 }) * (1.0 - 0.55 * g);
        if crossing {
            p.origin[0] += 12.0 * (1.0 - ease(t)) * if self.view == ViewKind::Agents { 1.0 } else { -1.0 };
        }
        let v = self.view;
        self.draw_view(p, v, area);
        p.restore();
        self.draw_expander(p);
        self.draw_ql(p);
        p.restore();
        if hid > 0.999 {
            self.hits.clear();
        }
        self.draw_notices(p);
        self.draw_onb(p);
        self.draw_settings(p);
        self.draw_menu(p);
        self.draw_palette(p);
        self.draw_perf(p);
        self.draw_tooltip(p);
        // window blurred (BLR-01, coordinator: a subtle dim)
        let bf = self.blur_f.get(now).clamp(0.0, 1.0);
        if bf > 0.001 {
            p.save();
            p.layer(7);
            p.rect(Rect::new(0.0, 0.0, w, h), 0.0, alpha(BG(), 0.18 * bf));
            p.restore();
        }
        // hover must reflect this frame's hit map (things move under a still mouse)
        self.hover = if self.mouse[0] >= 0.0 { self.hit_at(self.mouse) } else { None };
    }

    fn draw_view(&mut self, p: &mut Painter, v: ViewKind, area: Rect) {
        match v {
            ViewKind::Panes => self.draw_panes(p, area),
            ViewKind::Agents => self.draw_board(p, Rect::new(area.x, area.y - 2.0, area.w + 10.0, area.h + 12.0)),
            ViewKind::Session => self.draw_session(p, area),
        }
    }

    /// Top bar (TOP-01..09): view segment with sliding thumb and Needs-you badge, breadcrumb,
    /// reconnect pill, palette button, gear.
    fn draw_top_bar(&mut self, p: &mut Painter, w: f32) {
        use crate::gfx::paint::Align;
        let now = self.now;
        let seg = Rect::new(14.0, 9.0, 0.0, 30.0);
        let pw = p.measure("Panes", &T13M)[0] + 24.0;
        let need = self.board.needs_count();
        let ns = need.to_string();
        let bw = if need > 0 { p.measure(&ns, &T105B)[0] + 12.0 } else { 0.0 };
        let aw = p.measure("Agents", &T13M)[0] + 24.0 + if need > 0 { bw + 6.0 } else { 0.0 };
        let seg = Rect::new(seg.x, seg.y, pw + aw + 4.0, seg.h);
        p.rect(seg, 9.0, H6());
        let (tx, tw) = match self.view {
            ViewKind::Panes => (seg.x + 2.0, pw),
            ViewKind::Agents | ViewKind::Session => (seg.x + 2.0 + pw, aw),
        };
        if self.seg_x.to < 0.0 {
            self.seg_x.snap(tx);
            self.seg_w.snap(tw);
        }
        self.seg_x.set(tx, now, dur::FAST);
        self.seg_w.set(tw, now, dur::FAST);
        let thumb = Rect::new(self.seg_x.get(now), seg.y + 2.0, self.seg_w.get(now), seg.h - 4.0);
        p.shadow(thumb, 7.0, 1.0, 2.0, [0.0, 0.0, 0.0, 0.18]);
        p.rect_border(thumb, 7.0, PANE(), 1.0, LINE());
        let pr = Rect::new(seg.x + 2.0, seg.y + 2.0, pw, seg.h - 4.0);
        let ar = Rect::new(seg.x + 2.0 + pw, seg.y + 2.0, aw, seg.h - 4.0);
        let pc = if self.view == ViewKind::Panes { FG() } else { MUTE() };
        let ac = if self.view != ViewKind::Panes { FG() } else { MUTE() };
        p.text_mid(pr.x + 12.0, pr.cy(), "Panes", &T13M, pc, Align::Left);
        let aw0 = p.text_mid(ar.x + 12.0, ar.cy(), "Agents", &T13M, ac, Align::Left)[0];
        if need > 0 {
            let b = Rect::new(ar.x + 12.0 + aw0 + 6.0, ar.cy() - 8.0, bw, 16.0);
            p.rect(b, 8.0, WAIT());
            p.text_mid(b.cx(), b.cy(), &ns, &T105B, BG(), Align::Center);
        }
        self.hits.push((pr, Hit::SegPanes));
        self.hits.push((ar, Hit::SegAgents));
        let m = self.mod_label();
        self.tip(pr, format!("Panes|{}1", m));
        self.tip(ar, format!("Agents|{}2", m));
        if !self.narrow {
            self.draw_crumb(p, seg.r() + 10.0, seg.cy());
        }
        // right: palette button + gear
        let label = if self.mac { "⌘K" } else { "Ctrl K" };
        let lw = p.measure(label, &M11)[0];
        let pill = Rect::new(w - 12.0 - 30.0 - 10.0 - (lw + 38.0), 9.0, lw + 38.0, 28.0);
        let hov = self.hover == Some(Hit::Search);
        p.rect(pill, 8.0, if hov { H8() } else { H6() });
        let ic = if hov { FG() } else { MUTE() };
        svgicon::icon(p, "search", pill.x + 10.0, pill.cy() - 7.0, 14.0, ic);
        p.text_mid(pill.x + 30.0, pill.cy(), label, &M11, alpha(ic, 0.65), Align::Left);
        self.hits.push((pill, Hit::Search));
        let g = Rect::new(w - 12.0 - 30.0, 8.0, 30.0, 30.0);
        let gh = self.hover == Some(Hit::Gear);
        if gh {
            p.rect(g, 8.0, H8());
        }
        svgicon::icon(p, "gear", g.cx() - 8.0, g.cy() - 8.0, 16.0, if gh { FG() } else { MUTE() });
        self.hits.push((g, Hit::Gear));
        self.tip(g, format!("Settings|{},", m));
        // reconnect pill (RCN-01)
        let ga = self.ghost.get(now).clamp(0.0, 1.0);
        if ga > 0.001 {
            let t = "Reconnecting…";
            let tw = p.measure(t, &T12)[0] + 24.0;
            let r = Rect::new(pill.x - 10.0 - tw, 11.0, tw, 24.0);
            p.save();
            p.opacity *= ga;
            p.rect(r, 12.0, H6());
            p.text_mid(r.cx(), r.cy(), t, &T12, MUTE(), Align::Center);
            p.restore();
        }
    }

    fn draw_notices(&mut self, p: &mut Painter) {
        use crate::gfx::paint::Align;
        p.save();
        p.layer(3);
        let [w, h] = self.size;
        let mut y = h - 16.0;
        let now = self.rnow;
        let notices: Vec<(String, Option<UndoKind>, f64, f64)> = self.notices.iter().rev().map(|n| (n.text.clone(), n.undo, n.start, n.dur)).collect();
        for (text, undo, start, dur) in notices {
            let t_in = ((now - start) / 0.2).clamp(0.0, 1.0) as f32;
            let e = ease(t_in);
            let t_out = ((start + dur - now) / 0.2).clamp(0.0, 1.0) as f32;
            let a = t_in.min(1.0) * t_out;
            let blabel = match undo {
                Some(UndoKind::Close) => if self.mac { "Undo  ⇧⌘T" } else { "Undo  Ctrl+Shift+T" },
                _ => self.board.undo_label(self.mac),
            };
            // API names ("· loop.delete") in mono at 70 % (NTC-02)
            let (main, api) = match text.rsplit_once(" · ") {
                Some((m, a)) if !a.is_empty() && a.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_' || c == '-' || c == ' ') && a.contains('.') => (format!("{} · ", m), Some(a.to_string())),
                _ => (text.clone(), None),
            };
            let mw = p.measure(&main, &T125)[0];
            let tw = mw + api.as_ref().map(|a| p.measure(a, &M11)[0]).unwrap_or(0.0);
            let bw = if undo.is_some() { p.measure(blabel, &T12M)[0] + 18.0 } else { 0.0 };
            let nw = 12.0 + tw + if undo.is_some() { 10.0 + bw + 8.0 } else { 12.0 };
            let nh = 40.0;
            let _ = w;
            let r = Rect::new(16.0, y - nh + (1.0 - e) * 6.0 + (1.0 - t_out) * 4.0, nw, nh);
            p.opacity = a;
            p.shadow(r, 12.0, 10.0, 30.0, [0.0, 0.0, 0.0, 0.25]);
            p.rect_border(r, 12.0, SIDE(), 1.0, LINE());
            p.text_mid(r.x + 12.0, r.cy(), &main, &T125, FG(), Align::Left);
            if let Some(a) = &api {
                p.text_mid(r.x + 12.0 + mw, r.cy(), a, &M11, alpha(FG(), 0.7), Align::Left);
            }
            if let Some(k) = undo {
                let b = Rect::new(r.r() - 8.0 - bw, r.cy() - 13.0, bw, 26.0);
                let f = if self.hover == Some(Hit::Undo(k)) { H11() } else { H6() };
                p.rect_border(b, 7.0, f, 1.0, LINE());
                p.text_mid(b.cx(), b.cy(), blabel, &T12M, FG(), Align::Center);
                self.hits.push((b, Hit::Undo(k)));
            }
            y -= nh + 8.0;
        }
        p.restore();
    }
}

fn detect_mac() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().and_then(|w| w.navigator().platform().ok()).map(|p| p.contains("Mac")).unwrap_or(false)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        cfg!(target_os = "macos")
    }
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}
pub use crate::gfx::paint::alpha;
