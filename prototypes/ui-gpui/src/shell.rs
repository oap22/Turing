//! The window: top bar, machine bar, Panes view (Health + Chart), Agents board,
//! ⌘K palette, notices and the F12 perf overlay.

use crate::board::{self, Board, Col, Ghost, Rect};
use crate::chart::{self, Series};
use crate::metrics::{self, SharedMetrics};
use crate::motion::{T_FAST, T_FOCUS, T_PAL, ease, lerp, progress};
use gpui::{
    AnyElement, App, Bounds, BoxShadow, Context, FocusHandle, FontFeatures, FontWeight, Hsla, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, ScrollEvent, SharedString, Window, canvas, div,
    fill, point, prelude::*, px, rgb, size,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

// ---- Kanagawa Dragon tokens (SPEC.md) ----
pub const BG: u32 = 0x0e0d0d;
pub const SIDE: u32 = 0x110f0f;
pub const PANE: u32 = 0x1e1c1c;
pub const LINE: u32 = 0x2f2d2d;
pub const FG: u32 = 0xc5c9c5;
pub const MUTE: u32 = 0x838683;
pub const FOCUS: u32 = 0xc8c093;
pub const OK: u32 = 0x8a9a7b;
pub const RUN: u32 = 0xc4b28a;
pub const BAD: u32 = 0xc4746e;
pub const WAIT: u32 = 0x8ba4b0;
pub const SERIES: [u32; 6] = [0x8ba4b0, 0xc4b28a, 0xa292a3, 0x8ea4a2, 0x8a9a7b, 0xc4746e];

/// Chart arm colours: control, carry2x. Brighter than the mockup's greys so the lines pop.
pub const ARM_COL: [u32; 2] = [0x7fb4ca, 0xe6c384];

/// What the chart canvas learned this frame, for next frame's text labels.
#[derive(Clone, Copy, Default)]
pub struct ChartMarks {
    pub end_y: [f32; 2],
    pub end_v: [f32; 2],
    pub hover: Option<(f64, [f32; 2])>,
}

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}
pub fn ca(hex: u32, a: f32) -> Hsla {
    let mut h: Hsla = rgb(hex).into();
    h.a = a;
    h
}
fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}
const MONO: &str = "JetBrains Mono";

#[cfg(target_os = "macos")]
const MOD: &str = "⌘";
#[cfg(not(target_os = "macos"))]
const MOD: &str = "Ctrl ";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewKind {
    Panes,
    Agents,
}

// ---- live fake health data ----
pub struct Health {
    pub gpu: f32,
    pub mem: f32,
    pub temp: f32,
    pub power: f32,
    pub hist: [VecDeque<f32>; 4],
    seed: u64,
}

impl Health {
    fn new() -> Self {
        let mut h = Self { gpu: 77.0, mem: 60.0, temp: 68.0, power: 86.0, hist: Default::default(), seed: 0x1234_5678_9abc_def1 };
        for _ in 0..120 {
            h.step();
        }
        h
    }
    pub fn step(&mut self) {
        let mut r = || board::rand01(&mut self.seed) * 2.0 - 1.0;
        self.gpu = (self.gpu + r() * 3.0 + (77.0 - self.gpu) * 0.05).clamp(5.0, 100.0);
        self.mem = (self.mem + r() * 0.6 + (60.0 - self.mem) * 0.05).clamp(10.0, 120.0);
        self.temp = (self.temp + r() * 0.5 + (68.0 - self.temp) * 0.05).clamp(30.0, 95.0);
        self.power = (self.power + r() * 2.0 + (86.0 - self.power) * 0.05).clamp(20.0, 100.0);
        for (i, v) in [self.gpu, self.mem, self.temp, self.power].into_iter().enumerate() {
            let q = &mut self.hist[i];
            q.push_back(v);
            if q.len() > 120 {
                q.pop_front();
            }
        }
    }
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
}
pub fn actions() -> Vec<(Act, &'static str, &'static str, String)> {
    vec![
        (Act::Panes, "Switch to Panes", "view.panes", format!("{MOD}1")),
        (Act::Agents, "Switch to Agents", "view.agents", format!("{MOD}2")),
        (Act::Overlay, "Toggle perf overlay", "debug.perf_overlay", "F12".into()),
        (Act::ResetBoard, "Reset board", "board.reset", String::new()),
        (Act::ResetChart, "Reset chart view", "chart.reset", "dbl-click".into()),
        (Act::FocusNext, "Focus next pane", "pane.focus_next", format!("{MOD}Alt →")),
        (Act::PanBench, "Run chart pan benchmark", "bench.pan", String::new()),
    ]
}
fn matches(q: &str, s: &str) -> bool {
    // substring, else fuzzy subsequence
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

pub struct Notice {
    pub text: String,
    pub undo: Option<(board::Card, usize)>,
    pub start: Instant,
    pub dur: Duration,
}

pub struct Shell {
    pub focus: FocusHandle,
    pub view: ViewKind,
    pub view_changed: Instant,
    pub pane_focus: usize,
    pub focus_changed: Instant,
    pub health: Health,
    pub series: Arc<Series>,
    pub chart_view: chart::View,
    pub chart_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub drag: Option<(f32, chart::View)>,
    cols: Rc<RefCell<Vec<chart::Col>>>,
    chart_marks: Rc<Cell<ChartMarks>>,
    pub chart_hover: Option<f32>,
    pub board: Board,
    rng: u64,
    pub palette: Option<Palette>,
    pub overlay: bool,
    pub notice: Option<Notice>,
    pub metrics: SharedMetrics,
    pub adapter: String,
    pub rss: f64,
    pub hover_x: Option<&'static str>,
    pub bench_running: bool,
    /// cards removed from view while their ghost falls (slot kept until 24 %)
    pub hidden: Vec<&'static str>,
    pub y_range: Rc<Cell<(f32, f32)>>,
    /// on-screen bounds of some buttons, for the bench to click through the real input path
    pub hits: Rc<RefCell<std::collections::HashMap<String, Bounds<Pixels>>>>,
    pub backend: String,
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
        // 10 Hz live data.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                let ok = this
                    .update(cx, |s, cx| {
                        s.health.step();
                        s.rss = metrics::rss_mb();
                        if let Some(n) = &s.notice {
                            if n.start.elapsed() > n.dur {
                                s.notice = None;
                            }
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        })
        .detach();
        Self {
            focus,
            view: ViewKind::Panes,
            view_changed: Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now),
            pane_focus: 0,
            focus_changed: Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now),
            health: Health::new(),
            series,
            chart_view: chart::View::default(),
            chart_bounds: Rc::new(Cell::new(Bounds::default())),
            drag: None,
            cols: Rc::new(RefCell::new(Vec::new())),
            chart_marks: Rc::new(Cell::new(ChartMarks::default())),
            chart_hover: None,
            board: Board::new(),
            rng: 0xA5A5_1234_5555_7777,
            palette: None,
            overlay: false,
            notice: None,
            metrics,
            adapter,
            rss: metrics::rss_mb(),
            hover_x: None,
            bench_running: false,
            hidden: vec![],
            y_range: Rc::new(Cell::new((0.0, 1.0))),
            hits: Rc::new(RefCell::new(Default::default())),
            backend: crate::backend_name(),
        }
    }

    fn input(&self) {
        self.metrics.borrow_mut().input(Instant::now());
    }

    pub fn set_view(&mut self, v: ViewKind) {
        if self.view != v {
            self.view = v;
            self.view_changed = Instant::now();
        }
    }

    pub fn set_pane_focus(&mut self, i: usize) {
        if self.pane_focus != i {
            self.pane_focus = i;
            self.focus_changed = Instant::now();
        }
    }

    pub fn run(&mut self, a: Act, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            Act::Panes => self.set_view(ViewKind::Panes),
            Act::Agents => self.set_view(ViewKind::Agents),
            Act::Overlay => self.overlay = !self.overlay,
            Act::ResetBoard => {
                self.board = Board::new();
                self.notice = None;
            }
            Act::ResetChart => self.chart_view = chart::View::default(),
            Act::FocusNext => self.set_pane_focus((self.pane_focus + 1) % 2),
            Act::PanBench => {
                self.set_view(ViewKind::Panes);
                crate::bench::start_pan_only(window, cx);
            }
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
                s.notice = Some(Notice { text: "✓ Approved · loop.gate.approve".into(), undo: None, start: now, dur: Duration::from_secs(3) });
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
        let ghost = Ghost {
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
        // Keep the slot (card hidden) until 24 % of the fall, then close the gap.
        self.board.cards[idx].approved = card.approved; // no-op, card stays until removal
        self.hover_x = None;
        let hide_id = id;
        self.notice = Some(Notice { text: format!("Deleted “{}” · loop.delete", trunc(card.q, 36)), undo: Some((card, idx)), start: now, dur: Duration::from_secs(5) });
        self.board.hovered = None;
        self.hidden.push(hide_id);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Ghost::dur().mul_f32(0.24)).await;
            this.update(cx, |s, cx| {
                s.board.flip(Instant::now(), None, |b| b.cards.retain(|c| c.id != hide_id));
                s.hidden.retain(|h| *h != hide_id);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let Some(n) = self.notice.take() else { return };
        let Some((card, idx)) = n.undo else { return };
        if self.board.cards.iter().any(|c| c.id == card.id) {
            return;
        }
        let id = card.id;
        let now = Instant::now();
        self.board.flip(now, None, |b| {
            let i = idx.min(b.cards.len());
            b.cards.insert(i, card);
        });
        self.board.anims.insert(id, board::Anim { kind: board::AnimKind::DropIn, start: now, from: Rect::default() });
        cx.notify();
    }

    // ---- input ----
    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let m = k.modifiers;
        let cmd = m.control || m.platform;
        self.input();
        let list = self.filtered();
        if let Some(p) = &mut self.palette {
            match k.key.as_str() {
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
        match (cmd, m.alt, k.key.as_str()) {
            (true, false, "k") => self.palette = Some(Palette { query: String::new(), sel: 0, opened: Instant::now() }),
            (true, false, "1") => self.set_view(ViewKind::Panes),
            (true, false, "2") => self.set_view(ViewKind::Agents),
            (true, false, "z") => self.undo(cx),
            (_, _, "f12") => self.overlay = !self.overlay,
            (true, true, "right" | "down") => self.set_pane_focus((self.pane_focus + 1) % 2),
            (true, true, "left" | "up") => self.set_pane_focus((self.pane_focus + 1) % 2),
            _ => return,
        }
        cx.notify();
    }

    pub fn filtered(&self) -> Vec<(Act, &'static str, &'static str, String)> {
        let q = self.palette.as_ref().map(|p| p.query.clone()).unwrap_or_default();
        actions().into_iter().filter(|a| q.is_empty() || matches(&q, a.1)).collect()
    }
}

fn trunc(s: &str, n: usize) -> String {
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
        let mut animating = false;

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

        let vp = progress(self.view_changed, now, Duration::from_millis(220));
        if vp < 1.0 {
            animating = true;
        }
        let body: AnyElement = match self.view {
            ViewKind::Panes => self.render_panes(now, &mut animating, cx).into_any_element(),
            ViewKind::Agents => self.render_board(now, &mut animating, window, cx).into_any_element(),
        };

        let root = div()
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
                if let Some((x0, v0)) = s.drag {
                    let b = s.chart_bounds.get();
                    let mut v = v0;
                    v.pan_px((f32::from(ev.position.x) - x0) as f64, f32::from(b.size.width).max(1.0) as f64);
                    s.chart_view = v;
                    s.input();
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _: &MouseUpEvent, _, _| {
                    s.drag = None;
                }),
            )
            .child(self.render_topbar(cx))
            .child(self.render_machinebar())
            .child(
                div()
                    .absolute()
                    .left(px(88.))
                    .top(px(44.))
                    .right(px(10.))
                    .bottom(px(10.))
                    .opacity(lerp(0.0, 1.0, vp))
                    .child(body),
            )
            .children(self.render_notice(now, &mut animating, cx))
            .children(self.render_palette(now, &mut animating, cx))
            .children(self.render_overlay());

        if animating {
            window.request_animation_frame();
        }
        root
    }
}

impl Shell {
    fn render_topbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let seg = |id: &'static str, label: &'static str, on: bool, badge: Option<usize>, v: ViewKind, cx: &mut Context<Self>| {
            div()
                .id(id)
                .h(px(26.))
                .px(px(12.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap(px(7.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { c(FG) } else { c(MUTE) })
                .when(on, |d| d.bg(c(PANE)).border_1().border_color(c(LINE)))
                .cursor_pointer()
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.input();
                    s.set_view(v);
                    cx.notify();
                }))
                .child(label)
                .children(badge.filter(|n| *n > 0).map(|n| {
                    div()
                        .h(px(16.))
                        .min_w(px(16.))
                        .px(px(4.))
                        .rounded(px(8.))
                        .bg(ca(FG, 0.6))
                        .text_color(c(BG))
                        .text_size(px(11.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(n.to_string())
                }))
        };
        div()
            .absolute()
            .left(px(0.))
            .right(px(0.))
            .top(px(0.))
            .h(px(44.))
            .flex()
            .items_center()
            .px(px(14.))
            .child(
                div()
                    .flex()
                    .p(px(2.))
                    .gap(px(2.))
                    .rounded(px(9.))
                    .bg(ca(FG, 0.06))
                    .child(seg("seg-panes", "Panes", self.view == ViewKind::Panes, None, ViewKind::Panes, cx))
                    .child(seg("seg-agents", "Agents", self.view == ViewKind::Agents, Some(self.board.needs_count()), ViewKind::Agents, cx)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("search")
                    .h(px(26.))
                    .px(px(10.))
                    .rounded(px(13.))
                    .bg(ca(FG, 0.06))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(c(MUTE))
                    .text_size(px(12.))
                    .cursor_pointer()
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.palette = Some(Palette { query: String::new(), sel: 0, opened: Instant::now() });
                        cx.notify();
                    }))
                    .child(icon_search())
                    .child(format!("{MOD}K")),
            )
    }

    fn render_machinebar(&self) -> impl IntoElement {
        let item = |sel: bool, icon: AnyElement, label: &'static str, sub: Option<String>, dot: bool| {
            div()
                .w(px(60.))
                .py(px(9.))
                .rounded(px(10.))
                .when(sel, |d| d.bg(ca(FG, 0.06)))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .relative()
                .child(icon)
                .when(dot, |d| d.child(div().absolute().top(px(10.)).right(px(10.)).size(px(5.)).rounded(px(3.)).bg(c(OK))))
                .child(div().text_size(px(11.)).text_color(if sel { c(FG) } else { c(MUTE) }).child(label))
                .children(sub.map(|s| div().text_size(px(10.5)).text_color(c(MUTE)).font_family(MONO).child(s)))
        };
        div()
            .absolute()
            .left(px(14.))
            .top(px(50.))
            .bottom(px(10.))
            .w(px(60.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .child(item(true, icon_grid(), "All", None, false))
            .child(div().w(px(48.)).h(px(1.)).bg(c(LINE)))
            .child(item(false, icon_server(MUTE), "cthulhu", Some(format!("{:.0}%", self.health.gpu)), true))
            .child(div().flex_1())
            .child(div().text_color(c(MUTE)).text_size(px(18.)).child("+"))
    }

    // ---------------- Panes ----------------
    fn render_panes(&self, now: Instant, animating: &mut bool, cx: &mut Context<Self>) -> impl IntoElement {
        let fp = progress(self.focus_changed, now, T_FOCUS);
        if fp < 1.0 {
            *animating = true;
        }
        // linear 120 ms opacity fade, as in the mockup (`transition: opacity var(--t-focus) linear`)
        let op = |i: usize| if i == self.pane_focus { lerp(0.5, 1.0, fp) } else { lerp(1.0, 0.5, fp) };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(36.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .child(icon_server(FG))
                    .child(div().font_weight(FontWeight::MEDIUM).text_size(px(13.5)).child("cthulhu"))
                    .child(div().size(px(7.)).rounded(px(4.)).bg(c(OK)))
                    .child(div().text_color(c(MUTE)).text_size(px(11.)).child("⌄"))
                    .child(div().ml(px(12.)).font_family(MONO).text_size(px(12.)).text_color(c(MUTE)).font_features(tnum()).child(format!("GPU {:.0}%", self.health.gpu))),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .gap(px(10.))
                    .child(self.pane_shell("health", 0, "Health", op(0), cx).w(px(481.)).h(px(356.)).child(self.render_health(op(0))))
                    .child(self.pane_shell("chart", 1, "carry2x vs control · 5 seeds each · 10,000,000 points", op(1), cx).flex_1().h_full().child(self.render_chart(op(1), cx))),
            )
    }

    fn pane_shell(&self, id: &'static str, i: usize, title: &'static str, op: f32, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let focused = self.pane_focus == i;
        div()
            .id(id)
            .relative()
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(c(PANE))
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _: &MouseDownEvent, _, cx| {
                    if s.pane_focus != i {
                        s.input();
                        s.set_pane_focus(i);
                        cx.notify();
                    }
                }),
            )
            // focus edge: 1.5 px on the outer edge, hairline otherwise
            .when(focused, |d| d.border(px(1.5)).border_color(c(FOCUS)))
            .when(!focused, |d| d.border_1().border_color(c(LINE)))
            .child(
                div()
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .opacity(op)
                    .text_size(px(12.5))
                    .text_color(if focused { c(FG) } else { c(MUTE) })
                    .child(icon_gauge())
                    .child(title),
            )
    }

    fn render_health(&self, op: f32) -> impl IntoElement {
        let h = &self.health;
        let row = |label: &'static str, detail: String, hist: Vec<f32>, lo: f32, hi: f32, val: String, unit: &'static str, frac: f32| {
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(36.))
                        .child(
                            div()
                                .w(px(150.))
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(label))
                                .child(div().text_size(px(12.)).text_color(c(MUTE)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(detail)),
                        )
                        .child(sparkline(hist, lo, hi, MUTE).w(px(96.)).h(px(24.)))
                        .child(div().flex_1())
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(2.))
                                .child(div().font_family(MONO).text_size(px(15.)).font_features(tnum()).child(val))
                                .child(div().text_size(px(10.)).text_color(c(MUTE)).child(unit)),
                        ),
                )
                .child(meter(frac))
        };
        let hist = |i: usize| h.hist[i].iter().copied().collect::<Vec<_>>();
        div()
            .flex_1()
            .flex()
            .flex_col()
            .px(px(12.))
            .pb(px(10.))
            .opacity(op)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .pt(px(8.))
                    .child(ring(h.gpu))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(row("Memory", format!("{:.0} % of 128 GB unified", h.mem / 128.0 * 100.0), hist(1), 0.0, 128.0, format!("{:.0}", h.mem), "GB", h.mem / 128.0))
                            .child(row("Temp", "Peak 74 °C today".into(), hist(2), 30.0, 95.0, format!("{:.0}", h.temp), "°C", h.temp / 100.0))
                            .child(row("Power", format!("{:.0} W under the 100 W cap", 100.0 - h.power), hist(3), 0.0, 100.0, format!("{:.0}", h.power), "W", h.power / 100.0)),
                    ),
            )
            .child(
                div()
                    .mt(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(11.))
                    .text_color(c(MUTE))
                    .font_weight(FontWeight::MEDIUM)
                    .child("TOP JOBS · SHARE OF GPU")
                    .child(div().flex_1().h(px(1.)).bg(c(LINE))),
            )
            .children([("carry4x-s3", "train.py", 0.41), ("carry4x-s5", "train.py", 0.37), ("turingd", "Turing daemon", 0.01)].map(|(n, s, f)| {
                div()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().size(px(6.)).rounded(px(3.)).bg(c(RUN)))
                    .child(div().w(px(155.)).font_family(MONO).text_size(px(12.)).child(n))
                    .child(div().flex_1().text_color(c(MUTE)).text_size(px(12.)).child(s))
                    .child(div().w(px(56.)).h(px(2.)).bg(c(LINE)).child(div().h_full().w(px(56. * f)).bg(c(MUTE))))
                    .child(div().w(px(40.)).flex().justify_end().font_family(MONO).text_size(px(12.)).text_color(c(MUTE)).child(format!("{:.0}%", f * 100.0)))
            }))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(12.))
                    .text_color(c(MUTE))
                    .child(div().size(px(6.)).rounded(px(3.)).bg(c(OK)))
                    .child("Healthy · 15 runs · up 12 days")
                    .child(div().flex_1())
                    .child(div().font_family(MONO).child("GPU · RTX Spark")),
            )
    }

    fn render_chart(&self, op: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let series = self.series.clone();
        let v = self.chart_view;
        let bounds_cell = self.chart_bounds.clone();
        let cols = self.cols.clone();
        let marks_cell = self.chart_marks.clone();
        let hover = self.chart_hover;
        let b = self.chart_bounds.get();
        let marks = self.chart_marks.get();
        // labels are positioned from last frame's layout; the plot itself is exact
        let (w, hgt) = (f32::from(b.size.width), f32::from(b.size.height));
        let mono = |s: String, col: u32| div().font_family(MONO).text_size(px(11.)).text_color(c(col)).child(s);
        let mut labels: Vec<AnyElement> = vec![];
        if w > 10.0 {
            let step = chart::nice_step(v.span(), 5.0);
            let mut x = (v.x0 / step).ceil() * step;
            while x <= v.x1 {
                let fx = ((x - v.x0) / v.span()) as f32 * w;
                labels.push(div().absolute().left(px(PLOT_L + fx - 30.)).bottom(px(4.)).w(px(60.)).flex().justify_center()
                    .child(mono(chart::fmt_count(x), MUTE)).into_any_element());
                x += step;
            }
            let (lo, hi) = self.y_range.get();
            if hi > lo {
                for i in 0..=3 {
                    let y = lo + (hi - lo) * i as f32 / 3.0;
                    let fy = (1.0 - i as f32 / 3.0) * hgt;
                    labels.push(div().absolute().left(px(0.)).top(px(PLOT_T + fy - 7.)).w(px(PLOT_L - 8.)).flex().justify_end()
                        .child(mono(format!("{:.2}", y), MUTE)).into_any_element());
                }
            }
            // arm names at the right end of each line, nudged apart if they collide
            let mut ys = marks.end_y;
            if (ys[0] - ys[1]).abs() < 16.0 {
                let mid = (ys[0] + ys[1]) / 2.0;
                let up = if ys[1] < ys[0] { 1 } else { 0 };
                ys[up] = mid - 9.0;
                ys[1 - up] = mid + 9.0;
            }
            for (k, name) in chart::ARMS.iter().enumerate() {
                labels.push(div().absolute().right(px(PLOT_R + 2.)).top(px(PLOT_T + ys[k] - 22.)).text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM).text_color(c(ARM_COL[k])).child(*name).into_any_element());
            }
            // step and delta readout, top-left (the cursor's, else the run's end)
            let (step_at, vals) = match marks.hover { Some((s, v)) => (s, v), None => (v.x1, marks.end_v) };
            labels.push(div().absolute().left(px(PLOT_L)).top(px(2.)).flex().gap(px(14.)).font_family(MONO).text_size(px(12.))
                .child(div().text_color(c(MUTE)).child(chart::fmt_count(step_at.round())))
                .child(div().text_color(c(FG)).child(format!("Δ {}{:.3}", if vals[1] >= vals[0] { "+" } else { "−" }, (vals[1] - vals[0]).abs())))
                .into_any_element());
        }
        let y_range = self.y_range.clone();
        div()
            .id("chart-body")
            .flex_1()
            .relative()
            .opacity(op)
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, ev: &MouseDownEvent, _, cx| {
                    s.input();
                    if ev.click_count >= 2 {
                        s.chart_view = chart::View::default();
                        s.drag = None;
                    } else {
                        s.drag = Some((f32::from(ev.position.x), s.chart_view));
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|s, ev: &MouseMoveEvent, _, cx| {
                let b = s.chart_bounds.get();
                let x = f32::from(ev.position.x) - f32::from(b.origin.x);
                let inside = x >= 0.0 && x <= f32::from(b.size.width) && ev.position.y >= b.origin.y - px(PLOT_T) && ev.position.y <= b.origin.y + b.size.height + px(PLOT_B);
                let h = if inside { Some(x) } else { None };
                if h != s.chart_hover {
                    s.chart_hover = h;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|s, hovered: &bool, _, cx| {
                if !*hovered {
                    s.chart_hover = None;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|s, ev: &ScrollEvent, _, cx| {
                let b = s.chart_bounds.get();
                let dy = match ev.delta {
                    gpui::ScrollDelta::Pixels(p) => f32::from(p.y) / 40.0,
                    gpui::ScrollDelta::Lines(l) => l.y,
                };
                if dy == 0.0 {
                    return;
                }
                let frac = ((f32::from(ev.position.x) - f32::from(b.origin.x)) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0);
                s.chart_view.zoom_about(0.8f64.powf(dy as f64), frac as f64);
                s.input();
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, _, _| bounds,
                    move |bounds, _, window, _| {
                        let plot = Bounds {
                            origin: point(bounds.origin.x + px(PLOT_L), bounds.origin.y + px(PLOT_T)),
                            size: size(bounds.size.width - px(PLOT_L + PLOT_R), bounds.size.height - px(PLOT_T + PLOT_B)),
                        };
                        bounds_cell.set(plot);
                        let pw = f32::from(plot.size.width).max(1.0) as usize;
                        let ph = f32::from(plot.size.height);
                        let ox = f32::from(plot.origin.x);
                        let oy = f32::from(plot.origin.y);
                        let mut cols = cols.borrow_mut();
                        let (lo, hi) = chart::decimate(&series, v, pw, &mut cols);
                        let pad = (hi - lo).max(1e-3) * 0.04;
                        let (lo, hi) = (lo - pad, hi + pad);
                        y_range.set((lo, hi));
                        let ymap = |y: f32| oy + (1.0 - (y - lo) / (hi - lo)) * ph;
                        // four quiet grid lines, like the mockup
                        for i in 0..=3 {
                            let py = (oy + ph * i as f32 / 3.0).round();
                            window.paint_quad(fill(Bounds { origin: point(px(ox), px(py)), size: size(plot.size.width, px(1.)) }, ca(LINE, 0.7)));
                        }
                        let n = cols.len();
                        let xs = |i: usize| ox + i as f32 + 0.5;
                        window.with_content_mask(Some(gpui::ContentMask { bounds: plot }), |window| {
                            for k in 0..chart::ARMS.len() {
                                let col = ARM_COL[k];
                                // band: min..max across seeds
                                let mut pb = PathBuilder::fill();
                                for i in 0..n { let p = point(px(xs(i)), px(ymap(cols[i].arm[k].1))); if i == 0 { pb.move_to(p) } else { pb.line_to(p) } }
                                for i in (0..n).rev() { pb.line_to(point(px(xs(i)), px(ymap(cols[i].arm[k].0)))); }
                                pb.close();
                                if let Ok(path) = pb.build() { window.paint_path(path, ca(col, 0.16)); }
                                // mean line: a soft glow under a crisp 2 px stroke
                                for (wid, alpha) in [(7.0, 0.10), (2.0, 1.0)] {
                                    let mut pb = PathBuilder::stroke(px(wid));
                                    for i in 0..n { let p = point(px(xs(i)), px(ymap(cols[i].arm[k].2))); if i == 0 { pb.move_to(p) } else { pb.line_to(p) } }
                                    if let Ok(path) = pb.build() { window.paint_path(path, ca(col, alpha)); }
                                }
                            }
                        });
                        let mut m = ChartMarks::default();
                        if n > 0 {
                            for k in 0..2 {
                                m.end_y[k] = ymap(cols[n - 1].arm[k].2) - oy;
                                m.end_v[k] = cols[n - 1].arm[k].2;
                            }
                            if let Some(hx) = hover {
                                let i = (hx.max(0.0) as usize).min(n - 1);
                                let x = xs(i).round() + 0.5;
                                window.paint_quad(fill(Bounds { origin: point(px(x - 0.5), px(oy)), size: size(px(1.), px(ph)) }, ca(FG, 0.4)));
                                let mut vals = [0.0; 2];
                                for k in 0..2 {
                                    let val = cols[i].arm[k].2;
                                    vals[k] = val;
                                    let y = ymap(val);
                                    window.paint_quad(fill(Bounds { origin: point(px(x - 5.5), px(y - 5.5)), size: size(px(11.), px(11.)) }, c(PANE)).corner_radii(px(5.5)));
                                    window.paint_quad(fill(Bounds { origin: point(px(x - 3.5), px(y - 3.5)), size: size(px(7.), px(7.)) }, c(ARM_COL[k])).corner_radii(px(3.5)));
                                }
                                m.hover = Some((v.x0 + (i as f64 + 0.5) * v.span() / n as f64, vals));
                            }
                        }
                        marks_cell.set(m);
                    },
                )
                .size_full(),
            )
            .children(labels)
    }

    // ---------------- Agents ----------------
    fn render_board(&mut self, now: Instant, animating: &mut bool, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.board.gc(now) {
            *animating = true;
        }
        let layout = self.board.layout();
        let counts = [
            self.board.cards.iter().filter(|c| c.col == Col::Working).count(),
            self.board.cards.iter().filter(|c| c.col == Col::Needs).count(),
        ];
        let mut root = div().size_full().relative();
        // column headers (window coords are offset by the body: left 88, top 44)
        for (k, name) in ["Working", "Needs you"].iter().enumerate() {
            root = root.child(
                div()
                    .absolute()
                    .left(px(board::COL_X[k] - 88. + 6.))
                    .top(px(10.))
                    .w(px(board::COL_W - 12.))
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(MUTE))
                    .child(*name)
                    .child(div().flex_1().h(px(1.)).bg(c(LINE)))
                    .child(div().font_family(MONO).text_size(px(12.)).child(counts[k].to_string())),
            );
            if counts[k] == 0 {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(board::COL_X[k] - 88.))
                        .top(px(board::TOP - 44.))
                        .w(px(board::COL_W))
                        .h(px(60.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(c(MUTE))
                        .text_size(px(12.))
                        .child(if k == 1 { "All clear. Agents ask here when they need you." } else { "Nothing here" }),
                );
            }
        }
        // draw order: static cards, then sliding, then lifted on top
        let mut items: Vec<(u8, AnyElement)> = vec![];
        for (i, target) in layout {
            let card = self.board.cards[i].clone();
            if self.hidden.contains(&card.id) {
                continue;
            }
            let anim = self.board.anims.get(card.id).copied();
            let (vis, _) = board::visual(target, anim.as_ref(), now);
            let z = match anim.map(|a| a.kind) {
                Some(board::AnimKind::Lift) => 2,
                Some(_) => 1,
                None => 0,
            };
            let lines = self.board.lines(card.id);
            items.push((z, self.card_el(&card, lines, vis.r, vis.opacity, vis.lift, true, cx)));
        }
        items.sort_by_key(|(z, _)| *z);
        root = root.children(items.into_iter().map(|(_, e)| e));
        for g in self.board.ghosts.clone() {
            let (r, op, _) = g.at(now);
            root = root.child(self.card_el(&g.card, g.q_lines, r, op, 0.6, false, cx));
        }
        root
    }

    #[allow(clippy::too_many_arguments)]
    fn card_el(&self, card: &board::Card, lines: u32, r: Rect, opacity: f32, lift: f32, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = card.id;
        let hovered = live && self.board.hovered == Some(id);
        let spark_color = if card.col == Col::Needs { WAIT } else { SERIES[2] };
        let status_icon = if card.col == Col::Needs { icon_shield() } else { icon_dots() };
        let mut el = div()
            .id(SharedString::from(format!("card-{id}{}", if live { "" } else { "-ghost" })))
            .absolute()
            .left(px(r.x - 88.))
            .top(px(r.y - 44.))
            .w(px(r.w))
            .h(px(r.h))
            .opacity(opacity)
            .rounded(px(12.))
            .bg(c(PANE))
            .border_1()
            .border_color(c(LINE))
            .overflow_hidden()
            .pt(px(12.))
            .px(px(12.))
            .flex()
            .flex_col();
        if lift > 0.01 {
            el = el.shadow(vec![BoxShadow {
                color: gpui::hsla(0., 0., 0., 0.35 * lift),
                offset: point(px(0.), px(22. * lift)),
                blur_radius: px(50. * lift),
                spread_radius: px(0.),
                inset: false,
            }]);
        }
        if live {
            el = el.on_hover(cx.listener(move |s, h: &bool, _, cx| {
                if *h {
                    s.board.hovered = Some(id);
                } else if s.board.hovered == Some(id) {
                    s.board.hovered = None;
                }
                cx.notify();
            }));
        }
        let top = div()
            .h(px(20.))
            .flex()
            .items_center()
            .gap(px(7.))
            .text_size(px(12.5))
            .text_color(c(MUTE))
            .child(status_icon)
            .child(card.loop_name)
            .child(div().px(px(5.)).h(px(15.)).rounded(px(4.)).bg(ca(FG, 0.08)).flex().items_center().text_size(px(10.5)).child(card.agent))
            .child(div().flex_1())
            .child(if hovered {
                div()
                    .id(SharedString::from(format!("del-{id}")))
                    .size(px(18.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c(FG))
                    .hover(|s| s.bg(ca(FG, 0.11)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |s, _, window, cx| {
                        s.input();
                        s.delete(id, window, cx);
                    }))
                    .relative()
                    .child("×")
                    .child(hit(&self.hits, format!("del-{id}")))
                    .into_any_element()
            } else {
                div().font_family(MONO).text_size(px(12.)).child(card.age).into_any_element()
            });
        el = el
            .child(top)
            .child(
                div()
                    .mt(px(4.))
                    .h(px(18. * lines as f32))
                    .line_height(px(18.))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(FG))
                    .child(card.q),
            )
            .child(sparkline(card.spark.clone(), 0.0, 1.0, spark_color).mt(px(6.)).h(px(30.)).w_full())
            .child(
                div()
                    .mt(px(6.))
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(12.5))
                    .text_color(c(MUTE))
                    .child(if card.cloud { icon_cloud() } else { icon_server(MUTE) })
                    .child(div().text_color(c(FG)).child(card.machine))
                    .child("·")
                    .child(div().flex_1().whitespace_nowrap().overflow_hidden().text_ellipsis().child(card.state.clone())),
            );
        if let Some(g) = card.gate {
            let approved = card.approved;
            el = el.child(
                div()
                    .mt(px(9.))
                    .pt(px(9.))
                    .border_t_1()
                    .border_color(c(LINE))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().h(px(18.)).text_size(px(13.)).child(g))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                div()
                                    .id(SharedString::from(format!("ok-{id}{}", if live { "" } else { "-g" })))
                                    .h(px(24.))
                                    .px(px(11.))
                                    .rounded(px(6.))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(12.5))
                                    .text_color(c(BG))
                                    .bg(if approved { c(OK) } else { c(WAIT) })
                                    .when(!approved, |d| d.hover(|s| s.opacity(0.9)).cursor_pointer())
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.input();
                                        s.approve(id, cx);
                                    }))
                                    .relative()
                                    .child(if approved { "✓ Approved" } else { "Approve" })
                                    .when(live, |d| d.child(hit(&self.hits, format!("ok-{id}")))),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("no-{id}{}", if live { "" } else { "-g" })))
                                    .h(px(24.))
                                    .px(px(11.))
                                    .rounded(px(6.))
                                    .flex()
                                    .items_center()
                                    .border_1()
                                    .border_color(c(LINE))
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .hover(|s| s.bg(ca(FG, 0.06)))
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.input();
                                        if !approved {
                                            s.deny(id, cx);
                                        }
                                    }))
                                    .child("Deny"),
                            ),
                    ),
            );
        }
        el.into_any_element()
    }

    // ---------------- overlays ----------------
    fn render_notice(&self, now: Instant, animating: &mut bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let n = self.notice.as_ref()?;
        let p = progress(n.start, now, Duration::from_millis(200));
        if p < 1.0 {
            *animating = true;
        }
        let e = ease(p);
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
                        .children(n.undo.as_ref().map(|_| {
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
                                .child("Undo")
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
        let rows = list.into_iter().enumerate().map(|(i, (a, title, aid, key))| {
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
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                    s.palette = None;
                    cx.notify();
                }))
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

// ---------------- small drawn pieces ----------------

fn sparkline(data: Vec<f32>, lo: f32, hi: f32, color: u32) -> gpui::Canvas<()> {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            if data.len() < 2 {
                return;
            }
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let (mn, mx) = if hi > lo { (lo, hi) } else { (0.0, 1.0) };
            let pts: Vec<_> = data
                .iter()
                .enumerate()
                .map(|(i, &v)| point(px(x0 + i as f32 / (data.len() - 1) as f32 * w), px(y0 + 1.0 + (1.0 - ((v - mn) / (mx - mn)).clamp(0.0, 1.0)) * (h - 2.0))))
                .collect();
            let mut area = PathBuilder::fill();
            area.move_to(point(px(x0), px(y0 + h)));
            for p in &pts {
                area.line_to(*p);
            }
            area.line_to(point(px(x0 + w), px(y0 + h)));
            area.close();
            if let Ok(p) = area.build() {
                window.paint_path(p, ca(color, 0.12));
            }
            let mut line = PathBuilder::stroke(px(1.25));
            line.move_to(pts[0]);
            for p in &pts[1..] {
                line.line_to(*p);
            }
            if let Ok(p) = line.build() {
                window.paint_path(p, ca(color, 0.9));
            }
        },
    )
}

fn meter(frac: f32) -> impl IntoElement {
    div().h(px(2.)).w_full().rounded(px(1.)).bg(c(LINE)).child(div().h_full().w(gpui::relative(frac.clamp(0.0, 1.0))).rounded(px(1.)).bg(ca(FOCUS, 0.85)))
}

fn ring(gpu: f32) -> impl IntoElement {
    let d = 98.0f32;
    div()
        .relative()
        .size(px(d))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let cx0 = f32::from(b.origin.x) + d / 2.0;
                    let cy0 = f32::from(b.origin.y) + d / 2.0;
                    let r = d / 2.0 - 4.0;
                    let at = |a: f32| point(px(cx0 + r * a.sin()), px(cy0 - r * a.cos()));
                    // track
                    let mut t = PathBuilder::stroke(px(4.));
                    t.move_to(at(0.0));
                    t.arc_to(point(px(r), px(r)), px(0.), false, true, at(std::f32::consts::PI));
                    t.arc_to(point(px(r), px(r)), px(0.), false, true, at(0.0));
                    if let Ok(p) = t.build() {
                        window.paint_path(p, c(LINE));
                    }
                    let frac = (gpu / 100.0).clamp(0.001, 0.999);
                    let end = frac * std::f32::consts::TAU;
                    let mut a = PathBuilder::stroke(px(4.));
                    a.move_to(at(0.0));
                    a.arc_to(point(px(r), px(r)), px(0.), end > std::f32::consts::PI, true, at(end));
                    if let Ok(p) = a.build() {
                        window.paint_path(p, c(FOCUS));
                    }
                },
            )
            .absolute()
            .size(px(d)),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .child(div().font_family(MONO).text_size(px(26.)).font_weight(FontWeight::MEDIUM).font_features(tnum()).child(format!("{:.0}", gpu)))
                .child(div().text_size(px(12.)).text_color(c(MUTE)).child("%")),
        )
        .child(div().text_size(px(11.)).text_color(c(MUTE)).child("GPU"))
}

/// An invisible canvas filling its parent that records the parent's bounds under `key`.
fn hit(hits: &Rc<RefCell<std::collections::HashMap<String, Bounds<Pixels>>>>, key: String) -> impl IntoElement {
    let hits = hits.clone();
    canvas(move |b, _, _| { hits.borrow_mut().insert(key, b); }, |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

fn icon_box(children: Vec<AnyElement>) -> AnyElement {
    div().relative().size(px(14.)).children(children).into_any_element()
}
fn icon_grid() -> AnyElement {
    let sq = |l: f32, t: f32| div().absolute().left(px(l)).top(px(t)).size(px(6.)).rounded(px(1.5)).border_1().border_color(c(FG)).into_any_element();
    icon_box(vec![sq(0., 0.), sq(8., 0.), sq(0., 8.), sq(8., 8.)])
}
fn icon_server(col: u32) -> AnyElement {
    let bar = |t: f32| div().absolute().left(px(1.)).top(px(t)).w(px(12.)).h(px(5.)).rounded(px(1.5)).border_1().border_color(c(col)).into_any_element();
    icon_box(vec![bar(1.), bar(8.)])
}
fn icon_cloud() -> AnyElement {
    icon_box(vec![
        div().absolute().left(px(1.)).top(px(5.)).w(px(12.)).h(px(7.)).rounded(px(4.)).border_1().border_color(c(MUTE)).into_any_element(),
        div().absolute().left(px(4.)).top(px(2.)).size(px(6.)).rounded(px(3.)).border_1().border_color(c(MUTE)).into_any_element(),
    ])
}
fn icon_shield() -> AnyElement {
    icon_box(vec![div().absolute().left(px(2.)).top(px(1.)).w(px(10.)).h(px(12.)).rounded_b(px(5.)).rounded_t(px(2.)).border_1().border_color(c(MUTE)).into_any_element()])
}
fn icon_dots() -> AnyElement {
    let dot = |l: f32| div().absolute().left(px(l)).top(px(6.)).size(px(2.5)).rounded(px(1.5)).bg(c(MUTE)).into_any_element();
    icon_box(vec![dot(1.), dot(5.5), dot(10.)])
}
fn icon_gauge() -> AnyElement {
    icon_box(vec![div().absolute().left(px(1.)).top(px(1.)).size(px(12.)).rounded(px(6.)).border_1().border_color(c(MUTE)).into_any_element()])
}
fn icon_search() -> AnyElement {
    icon_box(vec![
        div().absolute().left(px(1.)).top(px(1.)).size(px(9.)).rounded(px(5.)).border_1().border_color(c(MUTE)).into_any_element(),
        div().absolute().left(px(9.)).top(px(10.)).w(px(4.)).h(px(1.5)).bg(c(MUTE)).into_any_element(),
    ])
}

#[allow(unused)]
fn unused(_: &App) {}
