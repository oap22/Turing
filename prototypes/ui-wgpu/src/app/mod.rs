//! The slice itself: app state, input routing, frame building.

pub mod bench;
pub mod board;
pub mod chart;
pub mod icons;
pub mod palette;
pub mod panes;
pub mod perf;
pub mod theme;

use crate::gfx::anim::Tween;
use crate::gfx::paint::{Painter, Rect};
use board::Board;
use palette::{ActionId, Palette};
use panes::Health;
use perf::Perf;
use theme::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    SegPanes,
    SegAgents,
    Search,
    Gear,
    Pane(usize),
    ChartPlot,
    Approve(u32),
    Deny(u32),
    Delete(u32),
    Card(u32),
    PalRow(usize),
    PalBox,
    Scrim,
    Undo,
    Machine(usize),
    BoardBg,
    RunRow(usize),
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
    Key { key: K, ctrl: bool, alt: bool, shift: bool },
    Touch { id: u64, phase: u8, pos: [f32; 2] }, // phase 0 start, 1 move, 2 end
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ViewKind {
    Panes,
    Agents,
}

pub struct Notice {
    pub text: String,
    pub undo: bool,
    pub start: f64,
    pub dur: f64,
}

enum Drag {
    Chart { last: [f32; 2] },
    Board { last: [f32; 2] },
}

pub struct ChartAnim {
    pub from: (f64, f64),
    pub start: f64,
}

pub struct App {
    pub now: f64,
    pub size: [f32; 2],
    pub scale: f32,
    pub view: ViewKind,
    pub seg_x: Tween,
    pub seg_w: Tween,
    pub view_fade: Tween,
    pub focus: usize,
    pub focus_f: [Tween; 3],
    pub health: Health,
    pub series: chart::Series,
    pub cview: chart::View,
    pub chart_anim: Option<ChartAnim>,
    pub chart_plot: Rect,
    pub board: Board,
    pub palette: Palette,
    pub notices: Vec<Notice>,
    pub perf: Perf,
    pub show_perf: bool,
    pub perf_f: Tween,
    pub mouse: [f32; 2],
    pub hover: Option<Hit>,
    drag: Option<Drag>,
    down_at: [f32; 2],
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
    pub frames: u64,
    pub narrow: bool,
    pub runs_hover: Option<usize>,
}

impl App {
    pub fn new(size: [f32; 2], scale: f32) -> Self {
        let t = web_time::Instant::now();
        let series = chart::Series::generate();
        log::info!("generated {} points + LOD pyramid in {:.0} ms", chart::N, t.elapsed().as_secs_f64() * 1000.0);
        let mut cview = chart::View::full();
        cview.ylo = series.ymin;
        cview.yhi = series.ymax;
        App {
            now: 0.0,
            size,
            scale,
            view: ViewKind::Panes,
            seg_x: Tween::new(-1.0),
            seg_w: Tween::new(-1.0),
            view_fade: Tween::linear(1.0),
            focus: 0,
            focus_f: [Tween::linear(1.0), Tween::linear(0.0), Tween::linear(0.0)],
            health: Health::new(),
            series,
            cview,
            chart_anim: None,
            chart_plot: Rect::default(),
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
            frames: 0,
            narrow: false,
            runs_hover: None,
        }
    }

    pub fn hit_at(&self, p: [f32; 2]) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(p)).map(|(_, h)| *h)
    }
    pub fn hit_rect(&self, h: Hit) -> Option<Rect> {
        self.hits.iter().rev().find(|(_, x)| *x == h).map(|(r, _)| *r)
    }

    pub fn notice(&mut self, text: impl Into<String>, undo: bool, dur: f64) {
        self.notices.retain(|n| n.undo != undo || !undo);
        self.notices.push(Notice { text: text.into(), undo, start: self.now, dur });
        if self.notices.len() > 3 {
            self.notices.remove(0);
        }
    }

    /// Anything still moving? (drives continuous redraw vs. 10 Hz idle ticks)
    pub fn animating(&self) -> bool {
        let n = self.now;
        self.seg_x.active(n)
            || self.view_fade.active(n)
            || self.focus_f.iter().any(|t| t.active(n))
            || self.perf_f.active(n)
            || self.board.animating(n)
            || self.palette.animating(n)
            || self.chart_anim.is_some()
            || (self.cview.ylo - self.cview.ylo_t).abs() > 1e-4
            || (self.cview.yhi - self.cview.yhi_t).abs() > 1e-4
            || self.notices.iter().any(|x| n - x.start < 0.25 || x.start + x.dur - n < 0.25)
            || self.show_perf
    }

    /// Next time something changes without input (health tick, notice expiry...).
    pub fn next_wake(&self) -> f64 {
        let mut t = self.health.next_tick;
        for x in &self.notices {
            t = t.min(x.start + x.dur);
        }
        if self.palette.open {
            t = t.min(self.now + 0.5); // caret blink
        }
        t
    }

    pub fn set_view(&mut self, v: ViewKind) {
        if self.view != v {
            self.view = v;
            self.view_fade.from = 0.0;
            self.view_fade.to = 0.0;
            self.view_fade.set(1.0, self.now, 0.22);
            self.drag = None;
        }
    }

    pub fn set_focus(&mut self, i: usize) {
        let n = if self.narrow { 2 } else { 3 };
        let i = i % n;
        if i != self.focus {
            self.focus_f[self.focus].set(0.0, self.now, 0.12);
            self.focus = i;
            self.focus_f[i].set(1.0, self.now, 0.12);
        }
    }

    pub fn reset_chart(&mut self) {
        self.chart_anim = Some(ChartAnim { from: (self.cview.x0, self.cview.x1), start: self.now });
    }

    pub fn run_action(&mut self, a: ActionId) {
        match a {
            ActionId::Panes => self.set_view(ViewKind::Panes),
            ActionId::Agents => self.set_view(ViewKind::Agents),
            ActionId::Perf => self.toggle_perf(),
            ActionId::ResetBoard => {
                self.board = Board::new();
                self.notices.retain(|n| !n.undo);
                self.notice("Board reset", false, 2.0);
            }
            ActionId::ResetChart => {
                self.set_view(ViewKind::Panes);
                self.reset_chart();
            }
            ActionId::FocusNext => {
                self.set_view(ViewKind::Panes);
                self.set_focus(self.focus + 1);
            }
            ActionId::PanBench => {
                self.set_view(ViewKind::Panes);
                self.bench = Some(bench::Script::pan_only(self.now));
                if !self.show_perf {
                    self.toggle_perf();
                }
            }
        }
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
            Input::Key { key, ctrl, alt, shift } => self.on_key(key, ctrl, alt, shift),
            Input::Touch { id, phase, pos } => self.on_touch(id, phase, pos),
        }
    }

    fn on_move(&mut self, p: [f32; 2]) {
        let prev = self.mouse;
        self.mouse = p;
        match &mut self.drag {
            Some(Drag::Chart { last }) => {
                let dx = p[0] - last[0];
                *last = p;
                self.chart_anim = None;
                let w = self.chart_plot.w.max(1.0);
                self.cview.pan_px(dx, w);
            }
            Some(Drag::Board { last }) => {
                let dy = p[1] - last[1];
                *last = p;
                self.board.scroll_by(-dy);
            }
            None => {}
        }
        let _ = prev;
        self.hover = self.hit_at(p);
    }

    fn on_down(&mut self, p: [f32; 2]) {
        self.mouse = p;
        self.down_at = p;
        let h = self.hit_at(p);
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
        match h {
            Some(Hit::SegPanes) | Some(Hit::Machine(_)) => self.set_view(ViewKind::Panes),
            Some(Hit::SegAgents) => self.set_view(ViewKind::Agents),
            Some(Hit::Search) => self.palette.open(self.now),
            Some(Hit::Gear) => self.toggle_perf(),
            Some(Hit::ChartPlot) => {
                self.set_focus(1);
                let dbl = self.now - self.last_click.0 < 0.35
                    && (p[0] - self.last_click.1[0]).abs() < 6.0
                    && (p[1] - self.last_click.1[1]).abs() < 6.0;
                self.last_click = (self.now, p);
                if dbl {
                    self.reset_chart();
                    self.last_click.0 = -10.0;
                } else {
                    self.drag = Some(Drag::Chart { last: p });
                }
            }
            Some(Hit::Pane(i)) => self.set_focus(i),
            Some(Hit::RunRow(i)) => {
                self.set_focus(2);
                self.runs_hover = Some(i);
            }
            Some(Hit::Approve(id)) => self.board.approve(id, self.now),
            Some(Hit::Deny(id)) => self.board.deny(id, self.now),
            Some(Hit::Delete(id)) => {
                if let Some(name) = self.board.delete(id, self.now, self.size[1]) {
                    self.notice(format!("Deleted “{}” · loop.delete", name), true, 5.0);
                }
            }
            Some(Hit::Undo) => {
                if self.board.undo(self.now) {
                    self.notices.retain(|n| !n.undo);
                }
            }
            Some(Hit::Card(_)) | Some(Hit::BoardBg) => {
                self.drag = Some(Drag::Board { last: p });
            }
            _ => {}
        }
    }

    fn on_up(&mut self, p: [f32; 2]) {
        self.mouse = p;
        self.drag = None;
    }

    fn on_wheel(&mut self, p: [f32; 2], dy: f32) {
        self.mouse = p;
        if self.palette.open {
            return;
        }
        match self.hit_at(p) {
            Some(Hit::ChartPlot) => {
                self.chart_anim = None;
                let f = ((p[0] - self.chart_plot.x) / self.chart_plot.w.max(1.0)).clamp(0.0, 1.0) as f64;
                self.cview.zoom(1.2f64.powf(-dy as f64), f);
            }
            _ => {
                if self.view == ViewKind::Agents {
                    self.board.scroll_by(-dy * 40.0);
                }
            }
        }
    }

    fn on_key(&mut self, key: K, ctrl: bool, alt: bool, _shift: bool) {
        if key == K::F12 {
            self.toggle_perf();
            return;
        }
        if ctrl && key == K::Char('k') {
            if self.palette.open { self.palette.close(self.now) } else { self.palette.open(self.now) }
            return;
        }
        if self.palette.open {
            match key {
                K::Escape => self.palette.close(self.now),
                K::Up => self.palette.move_sel(-1),
                K::Down | K::Tab => self.palette.move_sel(1),
                K::Enter => {
                    if let Some(a) = self.palette.selected_action() {
                        self.palette.close(self.now);
                        self.run_action(a);
                    }
                }
                K::Backspace => {
                    self.palette.query.pop();
                    self.palette.sel = 0;
                }
                K::Char(c) if !ctrl => {
                    self.palette.query.push(c);
                    self.palette.sel = 0;
                }
                _ => {}
            }
            return;
        }
        if ctrl && alt {
            match key {
                K::Right | K::Down => self.set_focus(self.focus + 1),
                K::Left | K::Up => self.set_focus(self.focus + if self.narrow { 1 } else { 2 }),
                _ => {}
            }
            return;
        }
        if ctrl {
            match key {
                K::Char('1') => self.set_view(ViewKind::Panes),
                K::Char('2') => self.set_view(ViewKind::Agents),
                K::Char('z') => {
                    if self.board.undo(self.now) {
                        self.notices.retain(|n| !n.undo);
                    }
                }
                _ => {}
            }
        }
        if key == K::Escape {
            self.drag = None;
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
                    let in_chart = self.view == ViewKind::Panes
                        && self.touches.iter().all(|t| self.chart_plot.contains(t.1));
                    self.drag = None;
                    if in_chart {
                        let d = dist(self.touches[0].1, self.touches[1].1).max(1.0);
                        self.pinch = Some((d, self.cview.x0, self.cview.x1));
                    }
                }
            }
            1 => {
                if let Some(t) = self.touches.iter_mut().find(|t| t.0 == id) {
                    t.1 = pos;
                }
                if let (Some((d0, x0, x1)), 2) = (self.pinch, self.touches.len()) {
                    let a = self.touches[0].1;
                    let b = self.touches[1].1;
                    let d = dist(a, b).max(1.0);
                    let mid = ((a[0] + b[0]) * 0.5 - self.chart_plot.x) / self.chart_plot.w.max(1.0);
                    let span0 = x1 - x0;
                    let span = (span0 * (d0 / d) as f64).clamp(50.0, chart::N as f64 * 1.5);
                    let anchor = x0 + span0 * mid as f64;
                    self.cview.x0 = anchor - span * mid as f64;
                    self.cview.x1 = self.cview.x0 + span;
                    self.chart_anim = None;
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
                }
            }
        }
    }

    /// Per-frame state advance (timers, data ticks, view anims).
    pub fn update(&mut self, now: f64) {
        self.now = now;
        let n = &mut self.health;
        while now >= n.next_tick {
            n.tick();
            n.next_tick += 0.1;
            if now - n.next_tick > 1.0 {
                n.next_tick = now + 0.1;
            }
            self.dot_step += 1;
            self.content_seq += 1;
        }
        if let Some(a) = &self.chart_anim {
            let t = ((now - a.start) / 0.42).min(1.0) as f32;
            let e = crate::gfx::anim::ease(t) as f64;
            self.cview.x0 = a.from.0 + (0.0 - a.from.0) * e;
            self.cview.x1 = a.from.1 + (chart::N as f64 - a.from.1) * e;
            if t >= 1.0 {
                self.chart_anim = None;
            }
        }
        for ev in self.board.update(now) {
            match ev {
                board::Event::Approved(yes) => {
                    let s = if yes { "Approved · loop.gate.approve" } else { "Denied · loop.gate.deny" };
                    self.notice(s, false, 2.6);
                }
            }
        }
        self.notices.retain(|x| now < x.start + x.dur);
    }

    /// Build the whole frame into the painter.
    pub fn build(&mut self, p: &mut Painter) {
        self.hits.clear();
        self.frames += 1;
        let [w, h] = self.size;
        self.narrow = w < 900.0;
        p.rect(Rect::new(0.0, 0.0, w, h), 0.0, BG);
        let mbar_w = if self.narrow { 0.0 } else { 78.0 };
        if !self.narrow {
            self.draw_machine_bar(p, h);
        }
        self.draw_top_bar(p, w);
        let area = Rect::new(mbar_w, 44.0, w - mbar_w, h - 44.0);
        let fade = self.view_fade.get(self.now);
        p.save();
        p.opacity = fade;
        match self.view {
            ViewKind::Panes => self.draw_panes(p, area),
            ViewKind::Agents => self.draw_board(p, area),
        }
        p.restore();
        self.draw_notices(p);
        self.draw_palette(p);
        self.draw_perf(p);
        // hover must reflect this frame's hit map (cards move under a still mouse)
        self.hover = if self.mouse[0] >= 0.0 { self.hit_at(self.mouse) } else { None };
    }

    fn draw_top_bar(&mut self, p: &mut Painter, w: f32) {
        use crate::gfx::paint::Align;
        let x0 = 14.0;
        let seg = Rect::new(x0, 8.0, 0.0, 30.0);
        let pw = p.measure("Panes", &T13M)[0] + 24.0;
        let need = self.board.needs_count();
        let aw = p.measure("Agents", &T13M)[0] + 24.0 + if need > 0 { 23.0 } else { 0.0 };
        let seg = Rect::new(seg.x, seg.y, pw + aw + 4.0, seg.h);
        p.rect(seg, 9.0, H4);
        let (tx, tw) = match self.view {
            ViewKind::Panes => (seg.x + 2.0, pw),
            ViewKind::Agents => (seg.x + 2.0 + pw, aw),
        };
        if self.seg_x.to < 0.0 {
            self.seg_x.snap(tx);
            self.seg_w.snap(tw);
        }
        self.seg_x.set(tx, self.now, 0.16);
        self.seg_w.set(tw, self.now, 0.16);
        let thumb = Rect::new(self.seg_x.get(self.now), seg.y + 2.0, self.seg_w.get(self.now), seg.h - 4.0);
        p.shadow(thumb, 7.0, 1.0, 2.0, [0.0, 0.0, 0.0, 0.18]);
        p.rect_border(thumb, 7.0, PANE, 1.0, LINE);
        let pr = Rect::new(seg.x + 2.0, seg.y + 2.0, pw, seg.h - 4.0);
        let ar = Rect::new(seg.x + 2.0 + pw, seg.y + 2.0, aw, seg.h - 4.0);
        let hov = |h: Hit, s: &Self| s.hover == Some(h);
        let pc = if self.view == ViewKind::Panes || hov(Hit::SegPanes, self) { FG } else { MUTE };
        let ac = if self.view == ViewKind::Agents || hov(Hit::SegAgents, self) { FG } else { MUTE };
        p.text_mid(pr.x + 12.0, pr.cy(), "Panes", &T13M, pc, Align::Left);
        let aw0 = p.text_mid(ar.x + 12.0, ar.cy(), "Agents", &T13M, ac, Align::Left)[0];
        if need > 0 {
            let bx = ar.x + 12.0 + aw0 + 7.0 + 8.0;
            p.circle(bx, ar.cy(), 8.0, alpha(FG, 0.82));
            p.text_mid(bx, ar.cy(), &need.to_string(), &T11M, BG, Align::Center);
        }
        self.hits.push((pr, Hit::SegPanes));
        self.hits.push((ar, Hit::SegAgents));
        // right: search pill + gear
        let label = if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl K" };
        let lw = p.measure(label, &M10)[0];
        let pill = Rect::new(w - 52.0 - (lw + 36.0), 9.0, lw + 36.0, 28.0);
        let pf = if self.hover == Some(Hit::Search) { H8 } else { H6 };
        p.rect(pill, 8.0, pf);
        icons::search(p, pill.x + 10.0, pill.cy() - 6.0, 12.0, MUTE);
        p.text_mid(pill.x + 28.0, pill.cy(), label, &M10, MUTE, Align::Left);
        self.hits.push((pill, Hit::Search));
        let g = Rect::new(w - 42.0, 9.0, 28.0, 28.0);
        if self.hover == Some(Hit::Gear) {
            p.rect(g, 8.0, H6);
        }
        icons::gear(p, g.cx(), g.cy(), 14.0, MUTE);
        self.hits.push((g, Hit::Gear));
    }

    fn draw_machine_bar(&mut self, p: &mut Painter, h: f32) {
        use crate::gfx::paint::Align;
        p.rect(Rect::new(0.0, 44.0, 78.0, h - 44.0), 0.0, SIDE);
        let all = Rect::new(14.0, 50.0, 60.0, 63.0);
        p.rect(all, 10.0, H6);
        icons::grid(p, all.cx() - 7.0, all.y + 16.0, 14.0, FG);
        p.text_mid(all.cx(), all.y + 41.0, "All", &T11M, FG, Align::Center);
        self.hits.push((all, Hit::Machine(0)));
        p.hline(22.0, 66.0, 119.0, LINE);
        let gpu = format!("{:.0}%", self.health.gpu);
        let items: [(&str, String, u8); 3] = [("cthulhu", gpu, 0), ("rosie", "29/32".into(), 1), ("nyarlath…", "23%".into(), 2)];
        for (i, (name, val, ic)) in items.iter().enumerate() {
            let y = 126.0 + i as f32 * 66.0;
            let r = Rect::new(14.0, y, 60.0, 60.0);
            if self.hover == Some(Hit::Machine(i + 1)) {
                p.rect(r, 10.0, H4);
            }
            let c = alpha(FG, 0.75);
            match ic {
                0 => icons::server(p, r.cx() - 7.0, y + 8.0, 14.0, c),
                1 => icons::cloud(p, r.cx() - 7.0, y + 7.0, 14.0, c),
                _ => icons::laptop(p, r.cx() - 7.0, y + 8.0, 14.0, c),
            }
            p.circle(r.cx() + 18.0, y + 10.0, 2.5, OK);
            p.text_mid(r.cx(), y + 32.0, name, &T11, c, Align::Center);
            p.text_mid(r.cx(), y + 49.0, val, &M10, MUTE, Align::Center);
            self.hits.push((r, Hit::Machine(i + 1)));
        }
        icons::plus(p, 44.0, h - 34.0, 14.0, MUTE);
    }

    fn draw_notices(&mut self, p: &mut Painter) {
        use crate::gfx::paint::Align;
        p.save();
        p.layer(2);
        let [w, h] = self.size;
        let mut y = h - 18.0;
        let now = self.now;
        let notices: Vec<(String, bool, f64, f64)> = self.notices.iter().rev().map(|n| (n.text.clone(), n.undo, n.start, n.dur)).collect();
        for (text, undo, start, dur) in notices {
            let t_in = ((now - start) / 0.2).clamp(0.0, 1.0) as f32;
            let e = crate::gfx::anim::ease(t_in);
            let t_out = ((start + dur - now) / 0.2).clamp(0.0, 1.0) as f32;
            let a = t_in.min(1.0) * t_out;
            let tw = p.measure(&text, &T125)[0];
            let bw = if undo { p.measure("Undo", &T12M)[0] + 18.0 } else { 0.0 };
            let nw = 12.0 + tw + if undo { 10.0 + bw + 8.0 } else { 12.0 };
            let nh = 40.0;
            let r = Rect::new((w - nw) * 0.5, y - nh + (1.0 - e) * 6.0, nw, nh);
            p.opacity = a;
            p.shadow(r, 12.0, 10.0, 30.0, [0.0, 0.0, 0.0, 0.25]);
            p.rect_border(r, 12.0, SIDE, 1.0, LINE);
            p.text_mid(r.x + 12.0, r.cy(), &text, &T125, FG, Align::Left);
            if undo {
                let b = Rect::new(r.r() - 8.0 - bw, r.cy() - 13.0, bw, 26.0);
                let f = if self.hover == Some(Hit::Undo) { H11 } else { H6 };
                p.rect_border(b, 7.0, f, 1.0, LINE);
                p.text_mid(b.cx(), b.cy(), "Undo", &T12M, FG, Align::Center);
                self.hits.push((b, Hit::Undo));
            }
            y -= nh + 8.0;
        }
        p.restore();
    }
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

pub use crate::gfx::paint::alpha;
