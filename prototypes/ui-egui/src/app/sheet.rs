//! The settings window (SET-01..19): a scrim and a 920×640 window with a left nav of
//! nine pages. Everything is hand-laid-out here like the rest of the app: rows,
//! segments, toggles, theme cards, app-icon sets, the machine icon grid, the
//! shortcuts table and the live init.lua.

use super::*;
use std::collections::HashMap;
use egui::FontId;

pub(super) const PAGES: &[(&str, &str, &str, [&str; 2])] = &[
    ("general", "General", "gear", ["#8e8e93", "#636366"]),
    ("machines", "Machines", "globe", ["#a35cf0", "#6a5cf0"]),
    ("-", "", "", ["", ""]),
    ("interface", "Interface", "app", ["#3a3a3c", "#1c1c1e"]),
    ("themes", "Themes", "palette", ["#ff8a5c", "#ff4fa1"]),
    ("-", "", "", ["", ""]),
    ("terminal", "Terminal", "term", ["#2c8a4b", "#1d5e33"]),
    ("shortcuts", "Shortcuts", "command", ["#8e8e93", "#48484a"]),
    ("agents", "Agents", "bot", ["#5b74f5", "#3a4fd0"]),
    ("notifications", "Notifications", "bell", ["#ff6b5c", "#e0453a"]),
    ("-", "", "", ["", ""]),
    ("config", "init.lua", "list", ["#3b6fd8", "#22449a"]),
];

#[derive(Default)]
pub(super) struct Sheet {
    pub open: bool,
    pub t0: f64,
    pub out: Option<f64>,
    pub page: &'static str,
    pub scroll: f32,
    pub content_h: f32,
    /// theme scroller offsets per slot; None = centre on the selection
    pub tscroll: HashMap<&'static str, f32>,
    /// visual-only toggles (`.tog`): id -> (on, changed at)
    pub togs: HashMap<String, (bool, f64)>,
}

#[derive(Clone)]
enum SAct {
    Page(&'static str),
    Set(String, String),
    Tog(String),
    Theme(&'static str, &'static str),
    IconStyle(&'static str),
    SetIc(usize, &'static str),
    AddM,
    Note(String, Option<String>, Option<&'static str>),
}

/// Layout state for one frame of the body.
struct L<'a> {
    out: Vec<Shape>,
    p: &'a Painter,
    x: f32,
    w: f32,
    y: f32,
    hover: Option<Pos2>,
    press: Option<Pos2>,
    clip: Rect,
    acts: Vec<SAct>,
    /// clipped shapes painted after the boxes
    late: Vec<(Rect, Vec<Shape>)>,
    now: f64,
    togs: &'a HashMap<String, (bool, f64)>,
}

impl L<'_> {
    fn hov(&self, r: Rect) -> bool {
        self.hover.is_some_and(|q| r.contains(q) && self.clip.contains(q))
    }
    fn hit(&self, r: Rect) -> bool {
        self.press.is_some_and(|q| r.contains(q) && self.clip.contains(q))
    }
    fn text(&mut self, pos: Pos2, a: Align2, s: &str, font: FontId, c: Color32) -> Rect {
        txt(&mut self.out, self.p, pos, a, s, font, c)
    }
    fn wrapped(&mut self, pos: Pos2, s: &str, font: FontId, c: Color32, w: f32) -> f32 {
        let g = self.p.layout(s.to_string(), font, c, w);
        let hh = g.size().y;
        self.out.push(Shape::galley(pos, g, c));
        hh
    }
    fn tw(&self, s: &str, font: FontId) -> f32 {
        self.p.layout_no_wrap(s.to_string(), font, FG()).size().x
    }
    /// `.seg`: returns its size. Drawn right-aligned at `right`, vertically centred on `cy`.
    fn seg_size(&self, opts: &[(&str, &str)], maxw: f32) -> Vec2 {
        let (mut x, mut rows, mut wmax) = (2.0f32, 1, 0.0f32);
        for (_, l) in opts {
            let bw = self.tw(l, fm(12.0)) + 20.0;
            if x + bw + 2.0 > maxw && x > 2.0 {
                rows += 1;
                wmax = wmax.max(x);
                x = 2.0;
            }
            x += bw + 2.0;
        }
        wmax = wmax.max(x);
        vec2(wmax, 4.0 + rows as f32 * 24.0 + (rows - 1) as f32 * 2.0)
    }
    fn seg(&mut self, key: &str, opts: &[(&str, &str)], r: Rect) {
        self.out.push(Shape::Rect(RectShape::filled(r, 8, h(8.0))));
        let cur = crate::settings::get(key);
        let (mut x, mut y) = (r.left() + 2.0, r.top() + 2.0);
        for (v, l) in opts {
            let bw = self.tw(l, fm(12.0)) + 20.0;
            if x + bw + 2.0 > r.right() + 0.5 && x > r.left() + 2.0 {
                x = r.left() + 2.0;
                y += 26.0;
            }
            let b = Rect::from_min_size(pos2(x, y), vec2(bw, 24.0));
            let on = cur == *v;
            if on {
                self.out.push(Shape::Rect(Shadow { offset: [0, 1], blur: 2, spread: 0, color: Color32::from_black_alpha(38) }.as_shape(b, 6)));
                self.out.push(Shape::Rect(RectShape::new(b, 6, PANE(), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
            }
            let hv = self.hov(b);
            self.text(b.center(), Align2::CENTER_CENTER, l, fm(12.0), if on || hv { FG() } else { MUTE() });
            if self.hit(b) {
                self.acts.push(SAct::Set(key.to_string(), v.to_string()));
            }
            x += bw + 2.0;
        }
    }
    /// `.tog` 38×22 (visual only, like the mockup).
    fn tog(&mut self, id: &str, def: bool, r: Rect) {
        let (on, t) = self.togs.get(id).copied().unwrap_or((def, -10.0));
        let k = ((self.now - t) / T_FAST().max(1e-6)).clamp(0.0, 1.0) as f32;
        let pos = if on { ease(k) } else { 1.0 - ease(k) };
        let bgk = if on { k } else { 1.0 - k };
        self.out.push(Shape::Rect(RectShape::filled(r, 11, mix(h(11.0), OK(), bgk))));
        let kc = pos2(r.left() + 2.0 + 9.0 + 16.0 * pos, r.center().y);
        self.out.push(Shape::Rect(Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(77) }.as_shape(Rect::from_center_size(kc, vec2(18.0, 18.0)), 9)));
        self.out.push(Shape::circle_filled(kc, 9.0, Color32::WHITE));
        if self.hit(r) {
            self.acts.push(SAct::Tog(id.to_string()));
        }
    }
    /// `.btn`: 26 tall, 1 px line border; returns (rect, pressed).
    fn btn_size(&self, label: &str, icon: Option<&str>) -> Vec2 {
        vec2(self.tw(label, fm(12.0)) + 20.0 + if icon.is_some() { 20.0 } else { 0.0 }, 26.0)
    }
    fn btn(&mut self, label: &str, icon: Option<&'static str>, r: Rect) -> bool {
        if self.hov(r) {
            self.out.push(Shape::Rect(RectShape::filled(r, 7, h(8.0))));
        }
        self.out.push(Shape::Rect(RectShape::stroke(r, 7, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
        let mut x = r.left() + 10.0;
        if let Some(i) = icon {
            crate::icons::icon(&mut self.out, i, pos2(x + 7.0, r.center().y), 14.0, FG());
            x += 20.0;
        }
        self.text(pos2(x, r.center().y), Align2::LEFT_CENTER, label, fm(12.0), FG());
        self.hit(r)
    }
}

/// What goes on the right of a row.
enum Ctl<'a> {
    Seg(&'a str, Vec<(&'a str, &'a str)>),
    Tog(String, bool),
    Btn(&'a str),
    Mute(&'a str),
}

impl App {
    pub(super) fn settings_open(&self) -> bool {
        self.sheet.open
    }
    pub(super) fn open_settings(&mut self, page: Option<&'static str>, now: f64) {
        if let Some(p) = page {
            self.sheet.page = p;
        }
        if self.sheet.page.is_empty() {
            self.sheet.page = "general";
        }
        self.sheet.scroll = 0.0;
        self.sheet.tscroll.clear();
        self.sheet.open = true;
        self.sheet.t0 = now;
        self.sheet.out = None;
        self.close_menu();
    }
    pub(super) fn close_settings(&mut self, now: f64) {
        if self.sheet.open {
            self.sheet.open = false;
            self.sheet.out = Some(now);
        }
    }
    /// `applyAll`: re-derive the theme, motion and everything else from the settings.
    pub(super) fn apply_all(&mut self, animate: bool, now: f64) {
        crate::anim::set_mode(&crate::settings::get("motion"));
        crate::theme::apply(animate && !motion_off(), now);
        self.panes.settings_changed(now);
    }

    /// 0..1: how open the sheet is (opens and closes over `float`).
    fn sheet_k(&self, now: f64) -> f32 {
        let d = T_FLOAT().max(1e-6);
        if self.sheet.open {
            ((now - self.sheet.t0) / d).clamp(0.0, 1.0) as f32
        } else if let Some(o) = self.sheet.out {
            (1.0 - (now - o) / d).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
    pub(super) fn sheet_animating(&self, now: f64) -> bool {
        let d = T_FLOAT() + 0.02;
        (self.sheet.open && now - self.sheet.t0 < d)
            || self.sheet.out.is_some_and(|o| now - o < d)
            || self.sheet.togs.values().any(|t| now - t.1 < T_FAST() + 0.02)
    }

    pub(super) fn sheet_ui(&mut self, ui: &egui::Ui, now: f64) {
        let k = self.sheet_k(now);
        if k <= 0.0 {
            return;
        }
        let ctx = ui.ctx().clone();
        let scr = ctx.content_rect();
        let layer = LayerId::new(Order::Foreground, Id::new("settings-sheet"));
        ctx.move_to_top(layer);
        let mut p = ctx.layer_painter(layer);
        // scrim: black at 22 %, linear
        p.rect_filled(scr, 0, Color32::from_black_alpha((0.22 * 255.0 * k) as u8));
        let e = ease(k);
        let narrow = scr.width() < 760.0;
        let ww = (scr.width() - 32.0).min(920.0);
        let wh = (scr.height() - 32.0).min(640.0).min(scr.height() * 0.92);
        let win0 = Rect::from_center_size(scr.center(), vec2(ww, wh));
        let s = lerp(0.97, 1.0, e);
        let win = Rect::from_center_size(win0.center() + vec2(0.0, 6.0 * (1.0 - e)), win0.size() * s);
        p.multiply_opacity(k);
        let live = self.sheet.open && k > 0.5;
        let hover = ctx.pointer_hover_pos().filter(|_| live);
        let press = if live && ctx.input(|i| i.pointer.primary_pressed()) { ctx.input(|i| i.pointer.press_origin()) } else { None };
        // click outside closes it
        if let Some(q) = press
            && !win.contains(q)
        {
            self.close_settings(now);
            return;
        }
        let mut out = vec![];
        out.push(Shape::Rect(Shadow { offset: [0, 30], blur: 90, spread: 0, color: Color32::from_black_alpha(115) }.as_shape(win, 16)));
        out.push(Shape::Rect(RectShape::new(win, 16, SIDE(), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
        let nav_w = if narrow { 0.0 } else { 220.0 };
        let nav = Rect::from_min_size(win.min, vec2(nav_w, win.height()));
        let mut acts: Vec<SAct> = vec![];
        if !narrow {
            out.push(Shape::Rect(RectShape::filled(nav.shrink(0.5), CornerRadius { nw: 16, sw: 16, ne: 0, se: 0 }, alpha(FG(), 0.02))));
            out.push(Shape::line_segment([nav.right_top(), nav.right_bottom()], Stroke::new(1.0, LINE())));
            // search (looks only)
            let sr = Rect::from_min_size(nav.min + vec2(10.0, 14.0), vec2(nav_w - 20.0, 32.0));
            out.push(Shape::Rect(RectShape::filled(sr, 9, h(6.0))));
            crate::icons::icon(&mut out, "search", pos2(sr.left() + 17.0, sr.center().y), 14.0, MUTE());
            txt(&mut out, &p, pos2(sr.left() + 32.0, sr.center().y), Align2::LEFT_CENTER, "Search Settings", f(13.0), MUTE());
            let mut y = sr.bottom() + 10.0;
            for (id, name, ic, g) in PAGES {
                if *id == "-" {
                    y += 10.0;
                    continue;
                }
                let r = Rect::from_min_size(pos2(nav.left() + 10.0, y), vec2(nav_w - 20.0, 36.0));
                let on = self.sheet.page == *id;
                let hv = hover.is_some_and(|q| r.contains(q));
                if on || hv {
                    out.push(Shape::Rect(RectShape::filled(r, 9, h(if on { 11.0 } else { 6.0 }))));
                }
                let tr = Rect::from_min_size(pos2(r.left() + 8.0, r.center().y - 12.0), vec2(24.0, 24.0));
                tile_shapes(&mut out, tr, ic, hex(g[0]), hex(g[1]));
                txt(&mut out, &p, pos2(tr.right() + 10.0, r.center().y), Align2::LEFT_CENTER, name, fm(13.0), FG());
                if press.is_some_and(|q| r.contains(q)) {
                    acts.push(SAct::Page(id));
                }
                y += 38.0;
            }
        }
        p.extend(std::mem::take(&mut out));
        // body
        let body = Rect::from_min_max(pos2(nav.right() + 1.0, win.top() + 1.0), win.max - vec2(1.0, 1.0));
        let bp = p.with_clip_rect(body);
        if hover.is_some_and(|q| body.contains(q)) {
            let d = ctx.input(|i| i.smooth_scroll_delta);
            // vertical wheel scrolls the page unless a theme scroller takes it (below)
            self.sheet.scroll -= d.y;
        }
        let maxs = (self.sheet.content_h - body.height()).max(0.0);
        self.sheet.scroll = self.sheet.scroll.clamp(0.0, maxs);
        let x0 = body.left() + 26.0;
        let w = body.width() - 52.0;
        let togs = std::mem::take(&mut self.sheet.togs);
        let mut l = L { out: vec![], p: &bp, x: x0, w, y: body.top() + 56.0 - self.sheet.scroll, hover, press, clip: Rect::from_min_max(pos2(body.left(), body.top() + 56.0), body.max), acts: vec![], late: vec![], now, togs: &togs };
        let page = self.sheet.page;
        self.page_body(&mut l, page, &ctx);
        l.y += 26.0;
        self.sheet.content_h = l.y + self.sheet.scroll - body.top();
        let mut acts2 = std::mem::take(&mut l.acts);
        let bout = std::mem::take(&mut l.out);
        let late = std::mem::take(&mut l.late);
        drop(l);
        self.sheet.togs = togs;
        bp.extend(bout);
        for (r, sh) in late {
            bp.with_clip_rect(r).extend(sh);
        }
        // sticky header
        let hd = Rect::from_min_size(body.min, vec2(body.width(), 56.0));
        let mut ho = vec![Shape::Rect(RectShape::filled(hd, CornerRadius { ne: 15, nw: if narrow { 15 } else { 0 }, sw: 0, se: 0 }, SIDE()))];
        let title = PAGES.iter().find(|q| q.0 == page).map(|q| q.1).unwrap_or("");
        txt(&mut ho, &p, pos2(x0, hd.center().y), Align2::LEFT_CENTER, title, fm(17.0), FG());
        p.extend(ho);
        acts.append(&mut acts2);
        for a in acts {
            self.sheet_act(a, now);
        }
    }

    fn sheet_act(&mut self, a: SAct, now: f64) {
        match a {
            SAct::Page(p) => {
                self.sheet.page = p;
                self.sheet.scroll = 0.0;
                self.sheet.tscroll.clear();
            }
            SAct::Set(k, v) => {
                crate::settings::set(&k, &v);
                self.apply_all(true, now);
            }
            SAct::Tog(id) => {
                let cur = self.sheet.togs.get(&id).map(|t| t.0).unwrap_or(id != "cli-antigravity");
                self.sheet.togs.insert(id, (!cur, now));
            }
            SAct::Theme(slot, name) => {
                crate::settings::set(slot, name);
                crate::settings::set("appearance", if slot == "darkTheme" { "dark" } else { "light" });
                self.apply_all(true, now);
            }
            SAct::IconStyle(s) => {
                crate::settings::set("iconStyle", s);
                self.apply_all(false, now);
            }
            SAct::SetIc(m, ic) => self.set_machine_icon(m, ic, now),
            SAct::AddM => {
                self.close_settings(now);
                self.open_picker(palette::Mode::AddMachine, now);
            }
            SAct::Note(t, api, ic) => self.note(t, api, ic, now),
        }
    }

    /// A group: h3 title (+ small, + right-side text or buttons), then a box of rows.
    fn group_head(&self, l: &mut L, title: &str, small: &str, act: &str) {
        l.y += 18.0;
        let r = l.text(pos2(l.x, l.y), Align2::LEFT_TOP, title, fm(15.0), FG());
        if !small.is_empty() {
            l.text(pos2(r.right() + 8.0, r.center().y), Align2::LEFT_CENTER, small, f(15.0), MUTE());
        }
        if !act.is_empty() {
            l.text(pos2(l.x + l.w, r.center().y), Align2::RIGHT_CENTER, act, fm(13.0), MUTE());
        }
        l.y += r.height() + 10.0;
    }
    fn box_begin(&self, l: &mut L) -> (usize, f32) {
        let i = l.out.len();
        let y = l.y;
        l.y += 4.0;
        (i, y)
    }
    fn box_end(&self, l: &mut L, b: (usize, f32)) {
        l.y += 4.0;
        let r = Rect::from_min_max(pos2(l.x, b.1), pos2(l.x + l.w, l.y));
        l.out.insert(b.0, Shape::Rect(RectShape::new(r, 14, h(4.0), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
    }
    /// `.srow`: title, optional description, control on the right; 1 px separator above unless first.
    fn row(&self, l: &mut L, first: bool, title: &str, title_icon: Option<&str>, desc: &str, ctl: Ctl) {
        let ix = l.x + 16.0;
        let iw = l.w - 32.0;
        if !first {
            l.out.push(Shape::line_segment([pos2(ix, l.y), pos2(ix + iw, l.y)], Stroke::new(1.0, LINE())));
        }
        // control size
        let cs = match &ctl {
            Ctl::Seg(_, o) => l.seg_size(o, iw * 0.62),
            Ctl::Tog(..) => vec2(38.0, 22.0),
            Ctl::Btn(b) => l.btn_size(b, None),
            Ctl::Mute(t) => vec2(l.tw(t, f(12.0)), 16.0),
        };
        let tw = (iw - cs.x - 16.0).max(60.0);
        let top = l.y + 12.0;
        let mut ty = top;
        let mut tx = ix;
        if let Some(ic) = title_icon {
            crate::icons::icon(&mut l.out, ic, pos2(ix + 9.0, ty + 9.0), 18.0, FG());
            tx += 26.0;
        }
        let tr = l.text(pos2(tx, ty), Align2::LEFT_TOP, title, fm(13.0), FG());
        ty += tr.height().max(if title_icon.is_some() { 18.0 } else { 0.0 });
        if !desc.is_empty() {
            ty += l.wrapped(pos2(ix, ty), desc, f(12.0), MUTE(), tw);
        }
        let hh = (ty - top).max(cs.y);
        let cr = Rect::from_min_size(pos2(ix + iw - cs.x, top + (hh - cs.y) / 2.0), cs);
        match ctl {
            Ctl::Seg(k, o) => l.seg(k, &o, cr),
            Ctl::Tog(id, d) => l.tog(&id, d, cr),
            Ctl::Btn(b) => {
                if l.btn(b, None, cr) && b == "Send test" {
                    l.acts.push(SAct::Note("Test notification sent".into(), Some("notify.test".into()), Some("bell")));
                }
            }
            Ctl::Mute(t) => {
                l.text(cr.left_center(), Align2::LEFT_CENTER, t, f(12.0), MUTE());
            }
        }
        l.y = top + hh + 12.0;
    }

    fn page_body(&mut self, l: &mut L, page: &str, ctx: &egui::Context) {
        let seg = |k: &'static str, o: &[(&'static str, &'static str)]| Ctl::Seg(k, o.to_vec());
        match page {
            "general" => {
                self.group_head(l, "App Icon", "", "");
                let b = self.box_begin(l);
                // .icons: Dynamic and Alternates groups
                let mut x = l.x + 16.0;
                let y0 = l.y + 8.0;
                let style = crate::settings::get("iconStyle");
                let mut set = |l: &mut L, x: f32, label: Option<&str>, kinds: &[&str], id: &'static str, bold: &str, rest: &str| -> f32 {
                    let mut y = y0;
                    if let Some(lb) = label {
                        l.text(pos2(x, y), Align2::LEFT_TOP, lb, fm(12.5), MUTE());
                        y += 15.0 + 8.0;
                    }
                    let w = 24.0 + kinds.len() as f32 * 64.0 + (kinds.len() - 1) as f32 * 10.0;
                    let r = Rect::from_min_size(pos2(x, y), vec2(w, 84.0));
                    let on = style == id;
                    if on {
                        l.out.push(Shape::Rect(RectShape::stroke(r.expand(3.0), 19, Stroke::new(2.0, FG()), StrokeKind::Middle)));
                    }
                    grad_rect(&mut l.out, r, 16.0, mix(SIDE(), ANSI()[4], 0.35), mix(SIDE(), ANSI()[5], 0.30));
                    l.out.push(Shape::Rect(RectShape::stroke(r, 16, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                    for (i, kd) in kinds.iter().enumerate() {
                        let ir = Rect::from_min_size(pos2(r.left() + 12.0 + i as f32 * 74.0, r.top() + 10.0), vec2(64.0, 64.0));
                        crate::appicon::draw(&mut l.out, kd, ir, 1.0, true);
                    }
                    let ly = r.bottom() + 8.0;
                    let bw = l.tw(bold, fm(12.5));
                    let rw = l.tw(rest, f(12.5));
                    let lx = r.center().x - (bw + rw) / 2.0;
                    l.text(pos2(lx, ly), Align2::LEFT_TOP, bold, fm(12.5), FG());
                    l.text(pos2(lx + bw, ly), Align2::LEFT_TOP, rest, f(12.5), MUTE());
                    if l.hit(r) {
                        l.acts.push(SAct::IconStyle(id));
                    }
                    r.width()
                };
                let w = set(l, x, Some("Dynamic"), &["light", "dark", "tinted"], "dynamic", "Converge", " · Default");
                x += w + 18.0;
                if x + 3.0 * 88.0 + 20.0 > l.x + l.w {
                    // wraps (flex-wrap)
                    x = l.x + 16.0;
                }
                l.text(pos2(x, y0), Align2::LEFT_TOP, "Alternates", fm(12.5), MUTE());
                let mut ax = x;
                for (k, name) in [("aurora", "Aurora"), ("ember", "Ember"), ("paper", "Paper")] {
                    let w = set(l, ax, Some(""), &[k], k, "", name);
                    // the alternates sit below their group label
                    ax += w + 10.0;
                }
                l.y = y0 + 15.0 + 8.0 + 84.0 + 8.0 + 16.0 + 12.0;
                // shift alternates down under their label: drawn at y0 above; acceptable offset handled by label height
                self.row(l, false, "Show app icon", None, "", seg("dock", &[("both", "Dock and menu bar"), ("dock", "Dock only")]));
                self.box_end(l, b);
                self.group_head(l, "Launch", "", "");
                let b = self.box_begin(l);
                self.row(l, true, "Show window on launch", None, "", Ctl::Tog("launch".into(), true));
                self.row(l, false, "Open to", None, "The view the app starts on", seg("startView", &[("panes", "Panes"), ("board", "Agents")]));
                self.box_end(l, b);
            }
            "machines" => {
                // header with the Add machine button
                l.y += 18.0;
                let r = l.text(pos2(l.x, l.y), Align2::LEFT_TOP, "Machines", fm(15.0), FG());
                let bs = l.btn_size("Add machine…", Some("plus"));
                let br = Rect::from_min_size(pos2(l.x + l.w - bs.x, r.center().y - 13.0), bs);
                if l.btn("Add machine…", Some("plus"), br) {
                    l.acts.push(SAct::AddM);
                }
                l.y += r.height() + 10.0;
                let n = self.panes.ms.len();
                for mi in 0..n {
                    let m = &self.panes.ms[mi];
                    let (key, icon, sub) = (m.key, m.icon, m.sub);
                    let b = self.box_begin(l);
                    let pk: &'static str = Box::leak(format!("perm_{key}").into_boxed_str());
                    self.row(l, true, key, Some(icon), &format!("{sub} · {}", model::rtt(key)), seg(pk, &[("off", "No access"), ("approve", "Approve each"), ("allowed", "Allowed")]));
                    // Icon row with the 8-icon grid
                    let ix = l.x + 16.0;
                    let iw = l.w - 32.0;
                    l.out.push(Shape::line_segment([pos2(ix, l.y), pos2(ix + iw, l.y)], Stroke::new(1.0, LINE())));
                    let top = l.y + 12.0;
                    let gw = 8.0 * 32.0 + 7.0 * 5.0;
                    let cols = if iw - gw - 16.0 < 140.0 { 4 } else { 8 };
                    let gw = cols as f32 * 32.0 + (cols - 1) as f32 * 5.0;
                    let tr = l.text(pos2(ix, top), Align2::LEFT_TOP, "Icon", fm(13.0), FG());
                    let dh = l.wrapped(pos2(ix, tr.bottom()), "Shown in the machine bar, section headers and cards", f(12.0), MUTE(), iw - gw - 16.0);
                    let rows = 8 / cols;
                    let gh = rows as f32 * 32.0 + (rows - 1) as f32 * 5.0;
                    let hh = (tr.height() + dh).max(gh);
                    let gx = ix + iw - gw;
                    let gy = top + (hh - gh) / 2.0;
                    for (j, (id, label)) in model::MICONS.iter().enumerate() {
                        let r = Rect::from_min_size(pos2(gx + (j % cols) as f32 * 37.0, gy + (j / cols) as f32 * 37.0), vec2(32.0, 32.0));
                        let on = icon == *id;
                        let hv = l.hov(r);
                        if on {
                            l.out.push(Shape::Rect(RectShape::new(r, 9, h(11.0), Stroke::new(1.5, FG()), StrokeKind::Inside)));
                        } else {
                            l.out.push(Shape::Rect(RectShape::new(r, 9, if hv { h(6.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                        }
                        crate::icons::icon(&mut l.out, id, r.center(), 16.0, if on || hv { FG() } else { MUTE() });
                        crate::tip::tip(l.hover, r, label);
                        if l.hit(r) {
                            l.acts.push(SAct::SetIc(mi, id));
                        }
                    }
                    l.y = top + hh + 12.0;
                    self.box_end(l, b);
                    l.y += 10.0;
                }
            }
            "interface" => {
                self.group_head(l, "Appearance", "", "");
                let b = self.box_begin(l);
                self.row(l, true, "Appearance", None, "System follows your Mac", seg("appearance", &[("system", "System"), ("light", "Light"), ("dark", "Dark")]));
                self.row(l, false, "Pane material", None, "Classic is solid. Glass lets the theme background show through", seg("material", &[("glass", "Glass"), ("classic", "Classic")]));
                self.row(l, false, "Inactive panes", None, "How much other panes fade", seg("inactive", &[(".5", "Strong"), (".7", "Light"), ("1", "None")]));
                self.row(l, false, "Machine bar", None, &format!("Switch machines from it. {} to {} also work", crate::keys::show("⌃1"), crate::keys::show("⌃9")), seg("mbar", &[("left", "Left"), ("top", "Top"), ("bottom", "Bottom"), ("right", "Right"), ("off", "Off")]));
                self.box_end(l, b);
                self.group_head(l, "Motion", "", "");
                let b = self.box_begin(l);
                self.row(l, true, "Animation style", None, "Off when Reduce Motion is on", seg("motion", &[("natural", "Natural"), ("snappy", "Snappy"), ("off", "Off")]));
                self.row(l, false, "Focus highlight", None, "How the active edge moves", seg("focus", &[("glide", "Glide"), ("draw", "Draw"), ("fade", "Fade"), ("instant", "Instant")]));
                self.row(l, false, "Slow motion", None, "5× slower, for inspecting", seg("slow", &[("false", "Off"), ("true", "On")]));
                self.box_end(l, b);
            }
            "themes" => {
                let dark_active = crate::theme::active_dark();
                for (m, slot) in [("Light", "lightTheme"), ("Dark", "darkTheme")] {
                    let list: Vec<&'static crate::theme::Theme> = crate::theme::themes().iter().filter(|t| t.dark == (m == "Dark")).collect();
                    let active = (m == "Dark") == dark_active;
                    self.group_head(l, &format!("{m} Mode"), if active { "— Active" } else { "" }, &format!("{} themes", list.len()));
                    let b = self.box_begin(l);
                    self.theme_scroller(l, slot, &list, ctx);
                    self.row(l, false, "Use extended theme palette", None, "Off uses a standard set of extended colours", Ctl::Tog(format!("ext-{slot}"), true));
                    self.box_end(l, b);
                }
                self.group_head(l, "Import Theme", "", "");
                let b = self.box_begin(l);
                self.row(l, true, "Import a Ghostty or iTerm theme file", None, "Saved to ~/.config/turing/themes", Ctl::Btn("Import"));
                self.box_end(l, b);
            }
            "terminal" => {
                self.group_head(l, "Terminal", "", "");
                let b = self.box_begin(l);
                self.row(l, true, "Font", None, "JetBrains Mono 12.5", Ctl::Btn("Change…"));
                self.row(l, false, "Cursor", None, "Block, no blink (from your Ghostty config)", seg("cursorStyle", &[("block", "Block"), ("bar", "Bar")]));
                self.row(l, false, "Cursor animation", None, "The cursor glides to where you type, like Rex and Zed. Trail stretches it as it moves", seg("tcursor", &[("off", "Off"), ("smooth", "Smooth"), ("trail", "Smooth + trail")]));
                self.row(l, false, "Renderer", None, "libghostty-vt with our GPU renderer", Ctl::Mute("vt 1.0.2"));
                self.box_end(l, b);
            }
            "shortcuts" => {
                self.group_head(l, "Shortcuts", "", "");
                let b = self.box_begin(l);
                let ix = l.x + 16.0;
                let iw = l.w - 32.0;
                let rows: Vec<(String, String, String)> = palette::ACTS
                    .iter()
                    .filter(|a| !a.3.is_empty() && !a.0.starts_with('@') && !a.0.starts_with('~'))
                    .map(|a| (a.1.to_string(), a.0.to_string(), crate::keys::show(a.3)))
                    .chain(std::iter::once(("Command palette".to_string(), "client.palette.toggle".to_string(), crate::keys::show("⌘K"))))
                    .collect();
                let name_w = rows.iter().map(|r| l.tw(&r.0, f(12.5))).fold(0.0, f32::max) + 16.0;
                for (i, (n, a, k)) in rows.iter().enumerate() {
                    if i > 0 {
                        l.out.push(Shape::line_segment([pos2(ix, l.y), pos2(ix + iw, l.y)], Stroke::new(1.0, LINE())));
                    }
                    let cy = l.y + 9.0 + 8.0;
                    l.text(pos2(ix, cy), Align2::LEFT_CENTER, n, f(12.5), FG());
                    l.text(pos2(ix + name_w, cy), Align2::LEFT_CENTER, a, mono(11.5), MUTE());
                    l.text(pos2(ix + iw, cy), Align2::RIGHT_CENTER, k, mono(12.0), MUTE());
                    l.y += 34.0;
                }
                self.box_end(l, b);
            }
            "agents" => {
                self.group_head(l, "Agents", "", "");
                let b = self.box_begin(l);
                let opts: Vec<(&str, &str)> = model::AGENTS.iter().map(|a| (a.0, a.1)).collect();
                self.row(l, true, "Default agent", None, &format!("{} opens it beside the focused pane, pointed at the loop", crate::keys::show("⌃⌘C")), Ctl::Seg("agent", opts));
                self.box_end(l, b);
                self.group_head(l, "Agent CLIs", "— each gets the Turing skill and tools", "");
                let b = self.box_begin(l);
                for (i, a) in model::AGENTS.iter().enumerate() {
                    self.row(l, i == 0, a.1, None, &format!("{} · {}", a.2, a.5), Ctl::Tog(format!("cli-{}", a.0), a.0 != "antigravity"));
                }
                self.row(l, false, "Agents may arrange panes", None, "They call the same actions you do", seg("agentsView", &[("on", "Allowed"), ("ask", "Ask"), ("off", "Off")]));
                self.box_end(l, b);
            }
            "notifications" => {
                self.group_head(l, "Notifications", "", "");
                let b = self.box_begin(l);
                self.row(l, true, "Phone", None, "Paired over your ntfy server", Ctl::Btn("Send test"));
                self.row(l, false, "Notify me for", None, "", seg("notify", &[("needs", "Needs you"), ("all", "Everything")]));
                self.box_end(l, b);
            }
            "config" => {
                l.y += 18.0;
                let r = l.text(pos2(l.x, l.y), Align2::LEFT_TOP, "Config file", fm(15.0), FG());
                l.text(pos2(r.right() + 8.0, r.center().y), Align2::LEFT_CENTER, "— ~/.config/turing/init.lua", f(15.0), MUTE());
                let s2 = l.btn_size("Copy", None);
                let s1 = l.btn_size("Open in editor", None);
                let b2 = Rect::from_min_size(pos2(l.x + l.w - s2.x, r.center().y - 13.0), s2);
                let b1 = Rect::from_min_size(pos2(b2.left() - 5.0 - s1.x, b2.top()), s1);
                if l.btn("Open in editor", None, b1) {
                    l.acts.push(SAct::Note("Would open init.lua in $EDITOR".into(), Some("client.config.open".into()), Some("list")));
                }
                if l.btn("Copy", None, b2) {
                    l.acts.push(SAct::Note("Copied init.lua".into(), None, None));
                    ctx.copy_text(self.lua_text());
                }
                l.y += r.height() + 10.0;
                let note = "Settings here, turing config set and agents all edit this one file. Turing reloads it on save, and a bad edit is refused with the line number, so the last good config stays live.";
                l.y += l.wrapped(pos2(l.x, l.y), note, f(12.5), MUTE(), l.w) + 12.0;
                // syntax-coloured pre
                let job = self.lua_job();
                let g = l.p.layout_job(job);
                let pr = Rect::from_min_size(pos2(l.x, l.y), vec2(l.w, g.size().y + 28.0));
                l.out.push(Shape::Rect(RectShape::new(pr, 12, PANE(), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                let gp = pr.min + vec2(16.0, 14.0);
                let clip = pr.shrink(1.0);
                // (the pre scrolls horizontally in the mockup; here it clips at the box)
                l.late.push((clip.intersect(l.clip), vec![Shape::galley(gp, g, FG())]));
                l.y = pr.bottom();
            }
            _ => {}
        }
    }

    /// `.tscroll`: horizontal theme cards with snap-ish wheel scrolling and edge fades.
    fn theme_scroller(&mut self, l: &mut L, slot: &'static str, list: &[&'static crate::theme::Theme], ctx: &egui::Context) {
        let ix = l.x;
        let iw = l.w;
        let top = l.y + 12.0 - 4.0;
        let hh = 100.0 + 8.0 + 16.0 + 4.0;
        let area = Rect::from_min_size(pos2(ix, top), vec2(iw, hh));
        let cur = crate::settings::get(slot);
        let total = 16.0 * 2.0 + list.len() as f32 * 176.0 + (list.len().saturating_sub(1)) as f32 * 14.0;
        let maxs = (total - iw).max(0.0);
        let sel = list.iter().position(|t| t.name == cur).unwrap_or(0);
        let off = *self.sheet.tscroll.entry(slot).or_insert_with(|| (16.0 + sel as f32 * 190.0 + 88.0 - iw / 2.0).clamp(0.0, maxs));
        let mut off = off;
        if l.hov(area) {
            let d = ctx.input(|i| i.smooth_scroll_delta);
            let dx = if d.x.abs() > 0.0 { d.x } else { 0.0 };
            off = (off - dx).clamp(0.0, maxs);
            // a vertical wheel over the scroller still scrolls the page (like the browser)
        }
        self.sheet.tscroll.insert(slot, off);
        let clip = area.intersect(l.clip);
        let cp = l.p.with_clip_rect(clip);
        let mut out = vec![];
        for (i, t) in list.iter().enumerate() {
            let x = ix + 16.0 + i as f32 * 190.0 - off;
            if x + 176.0 < ix - 20.0 || x > ix + iw + 20.0 {
                continue;
            }
            let r0 = Rect::from_min_size(pos2(x, top + 4.0), vec2(176.0, 100.0));
            let hv = l.hov(r0);
            let r = r0.translate(vec2(0.0, if hv { -2.0 } else { 0.0 }));
            let on = t.name == cur;
            theme_card(&mut out, &cp, r, t, on);
            let c = if on { FG() } else { MUTE() };
            txt(&mut out, &cp, pos2(r0.center().x, r0.bottom() + 8.0), Align2::CENTER_TOP, t.name, if on { fm(12.5) } else { f(12.5) }, c);
            if l.hit(Rect::from_min_size(r0.min, vec2(176.0, 124.0))) {
                l.acts.push(SAct::Theme(slot, t.name));
            }
        }
        // edge fade mask (16 px): paint the box colour over the edges
        let bc = mix(SIDE(), FG(), 0.04);
        fade_edge(&mut out, Rect::from_min_size(area.min, vec2(16.0, hh)), bc, true);
        fade_edge(&mut out, Rect::from_min_size(pos2(area.right() - 16.0, area.top()), vec2(16.0, hh)), bc, false);
        l.late.push((clip, out));
        l.y = top + hh + 4.0;
    }

    /// `luaText()`: generated live from the settings and machines.
    pub(super) fn lua_text(&self) -> String {
        let q = |v: &str| format!("{v:?}");
        let s = crate::settings::get;
        let mut m = String::new();
        for mm in &self.panes.ms {
            let extra = match mm.key {
                "cthulhu" => "host = \"cthulhu\", gpu = true, launch = \"ask\"".to_string(),
                "rosie" => "host = \"rosie\", scheduler = \"slurm\", launch = \"off\"".to_string(),
                "nyarlathotep" => "host = \"localhost\", launch = \"off\"".to_string(),
                k => format!("host = {}, launch = \"ask\"", q(k)),
            };
            m.push_str(&format!("turing.machine({}, {{ icon = {}, {extra} }})\n", q(mm.key), q(mm.icon)));
        }
        format!(
            r#"-- ~/.config/turing/init.lua
-- Turing reloads this file on save. The app, `turing config set` and agents all edit it.
local turing = require("turing")

turing.setup({{
  appearance = {},
  theme = {{ dark = {}, light = {} }},
  material = {},
  motion = {{ style = {}, focus = {} }},
  inactive_panes = {},
  machine_bar = {},
  terminal = {{ cursor_animation = {}, font = "JetBrains Mono", size = 12.5 }},
  agents = {{ default = {} }},
}})

-- Machines Turing may launch jobs on.
{}

-- Any palette action can be bound to a key.
turing.keymap({{
  ["ctrl+cmd+c"] = "agent.open",
  ["cmd+n"] = "pane.new",
  ["ctrl+1"] = {{ "machine.focus", "all" }},
}})

-- The panes a machine section starts with.
turing.layout("default", turing.col({{ "health", "btop" }}))

-- Hooks run on events, like a needs-you gate.
turing.on("gate.opened", function(ev)
  turing.notify("Needs you: " .. ev.question)
end)"#,
            q(&s("appearance")),
            q(&s("darkTheme")),
            q(&s("lightTheme")),
            q(&s("material")),
            q(&s("motion")),
            q(&s("focus")),
            s("inactive"),
            q(&s("mbar")),
            q(&s("tcursor")),
            q(&s("agent")),
            m.trim_end()
        )
    }
    /// `luaHTML()`: comments mute, strings a2, keywords a5, `turing` a4, numbers a3.
    fn lua_job(&self) -> egui::text::LayoutJob {
        let src = self.lua_text();
        let mut job = egui::text::LayoutJob::default();
        let fmt = |c: Color32| egui::TextFormat { font_id: mono(12.0), color: c, line_height: Some(12.0 * 1.6), ..Default::default() };
        let b = src.as_bytes();
        let mut i = 0;
        let mut plain = String::new();
        let flush = |job: &mut egui::text::LayoutJob, plain: &mut String| {
            if !plain.is_empty() {
                job.append(plain, 0.0, fmt(FG()));
                plain.clear();
            }
        };
        let is_w = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        while i < b.len() {
            let c = b[i];
            if c == b'-' && b.get(i + 1) == Some(&b'-') {
                flush(&mut job, &mut plain);
                let e = src[i..].find('\n').map(|n| i + n).unwrap_or(b.len());
                job.append(&src[i..e], 0.0, fmt(MUTE()));
                i = e;
            } else if c == b'"' {
                flush(&mut job, &mut plain);
                let mut e = i + 1;
                while e < b.len() && b[e] != b'"' {
                    if b[e] == b'\\' {
                        e += 1;
                    }
                    e += 1;
                }
                e = (e + 1).min(b.len());
                job.append(&src[i..e], 0.0, fmt(ANSI()[2]));
                i = e;
            } else if is_w(c) && (i == 0 || !is_w(b[i - 1])) {
                let mut e = i;
                while e < b.len() && is_w(b[e]) {
                    e += 1;
                }
                let w = &src[i..e];
                let col = if ["local", "function", "end", "return", "true", "false", "nil"].contains(&w) {
                    Some(ANSI()[5])
                } else if w == "turing" {
                    Some(ANSI()[4])
                } else if w.parse::<f64>().is_ok() && c.is_ascii_digit() {
                    Some(ANSI()[3])
                } else {
                    None
                };
                match col {
                    Some(cc) => {
                        flush(&mut job, &mut plain);
                        // numbers like 12.5: take the fraction too
                        let mut e2 = e;
                        if cc == ANSI()[3] && b.get(e) == Some(&b'.') && b.get(e + 1).is_some_and(|d| d.is_ascii_digit()) {
                            e2 = e + 1;
                            while e2 < b.len() && b[e2].is_ascii_digit() {
                                e2 += 1;
                            }
                        }
                        job.append(&src[i..e2], 0.0, fmt(cc));
                        i = e2;
                    }
                    None => {
                        plain.push_str(w);
                        i = e;
                    }
                }
            } else {
                let ch = src[i..].chars().next().unwrap();
                plain.push(ch);
                i += ch.len_utf8();
            }
        }
        flush(&mut job, &mut plain);
        job
    }
}

/// `.tile`: 24 px gradient tile, white glyph, inner highlight and a small shadow.
pub(super) fn tile_shapes(out: &mut Vec<Shape>, r: Rect, ic: &str, top: Color32, bot: Color32) {
    out.push(Shape::Rect(Shadow { offset: [0, 1], blur: 2, spread: 0, color: Color32::from_black_alpha(64) }.as_shape(r, 7)));
    vgrad_rect(out, r, 7.0, top, bot);
    out.push(Shape::line_segment([r.left_top() + vec2(4.0, 0.5), r.right_top() + vec2(-4.0, 0.5)], Stroke::new(1.0, Color32::from_white_alpha(64))));
    crate::icons::icon_w(out, ic, r.center(), 14.0, Color32::WHITE, 2.0);
}

/// A rounded rect with a vertical gradient (mesh with per-vertex colours).
pub(super) fn vgrad_rect(out: &mut Vec<Shape>, r: Rect, rad: f32, top: Color32, bot: Color32) {
    grad_mesh(out, r, rad, |p| mix(top, bot, ((p.y - r.top()) / r.height()).clamp(0.0, 1.0)));
}
/// 135° gradient (`linear-gradient(135deg, a, b)`).
pub(super) fn grad_rect(out: &mut Vec<Shape>, r: Rect, rad: f32, a: Color32, b: Color32) {
    grad_mesh(out, r, rad, |p| {
        let t = ((p.x - r.left()) + (p.y - r.top())) / (r.width() + r.height());
        mix(a, b, t.clamp(0.0, 1.0))
    });
}
fn grad_mesh(out: &mut Vec<Shape>, r: Rect, rad: f32, col: impl Fn(Pos2) -> Color32) {
    // a rounded-rect outline polygon, fanned from the centre
    let mut pts = vec![];
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0);
    let corners = [(r.right() - rad, r.bottom() - rad, 0.0f32), (r.left() + rad, r.bottom() - rad, 90.0), (r.left() + rad, r.top() + rad, 180.0), (r.right() - rad, r.top() + rad, 270.0)];
    for (cx, cy, a0) in corners {
        for k in 0..=6 {
            let a = (a0 + k as f32 * 15.0).to_radians();
            pts.push(pos2(cx + a.cos() * rad, cy + a.sin() * rad));
        }
    }
    let mut m = egui::Mesh::default();
    let c = r.center();
    m.colored_vertex(c, col(c));
    for p in &pts {
        m.colored_vertex(*p, col(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    out.push(Shape::mesh(m));
}
fn fade_edge(out: &mut Vec<Shape>, r: Rect, c: Color32, left: bool) {
    let mut m = egui::Mesh::default();
    let (a, b) = if left { (c, Color32::TRANSPARENT) } else { (Color32::TRANSPARENT, c) };
    m.colored_vertex(r.left_top(), a);
    m.colored_vertex(r.right_top(), b);
    m.colored_vertex(r.right_bottom(), b);
    m.colored_vertex(r.left_bottom(), a);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    out.push(Shape::mesh(m));
}

/// `themeCard`: 176×100 in the theme's own colours.
pub(super) fn theme_card(out: &mut Vec<Shape>, p: &Painter, r: Rect, t: &crate::theme::Theme, on: bool) {
    if on {
        out.push(Shape::Rect(RectShape::stroke(r.expand(3.0), 17, Stroke::new(2.0, FG()), StrokeKind::Middle)));
    }
    out.push(Shape::Rect(RectShape::new(r, 14, t.bg, Stroke::new(1.0, Color32::from_rgba_unmultiplied(127, 127, 127, 64)), StrokeKind::Inside)));
    let inner = r.shrink2(vec2(14.0, 12.0));
    let aa = txt(out, p, inner.left_top(), Align2::LEFT_TOP, "Aa", fm(26.0), t.fg);
    let cy = aa.center().y;
    let cb = Rect::from_min_size(pos2(inner.right() - 11.0, cy - 12.0), vec2(11.0, 24.0));
    out.push(Shape::Rect(RectShape::filled(cb, 3, t.cursor)));
    let g = p.layout_no_wrap("~/".into(), mono(15.0), t.ansi[4]);
    let tl = Rect::from_min_size(pos2(cb.left() - 9.0 - g.size().x - 14.0, cy - g.size().y / 2.0 - 6.0), g.size() + vec2(14.0, 12.0));
    out.push(Shape::Rect(RectShape::filled(tl, 7, mix(t.bg, t.ansi[4], 0.22))));
    out.push(Shape::galley(tl.min + vec2(7.0, 6.0), g, t.ansi[4]));
    for i in 0..8 {
        let c = pos2(inner.left() + 8.5 + i as f32 * 13.0, inner.bottom() - 8.5);
        let col = if i == 0 { mix(t.bg, t.fg, 0.18) } else { t.ansi[i] };
        out.push(Shape::circle_filled(c, 8.5 + 1.5, t.bg));
        out.push(Shape::circle_filled(c, 8.5, col));
    }
}
