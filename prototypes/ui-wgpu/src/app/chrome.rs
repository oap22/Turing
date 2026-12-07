//! App chrome outside the panes: machine bar (MBR), menus (NTC-05/06), tooltips (NTC-03).

use super::theme::*;
use super::tree::dur;
use super::{svgicon, App, Hit, MenuFor};
use crate::gfx::anim::ease;
use crate::gfx::paint::{alpha, mix, Align, Painter, Rect};

/// Machine-bar `+` hit.
pub const MBAR_PLUS: Hit = Hit::Ui(3, 1, 0);

/// Where the machine bar sits (MBR-02).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mbar {
    Left,
    Right,
    Top,
    Bottom,
    Off,
}

pub struct TipState {
    pub text: String,
    pub since: f64,
    /// pointerdown hides the tooltip until the pointer moves to another target
    pub suppressed: bool,
}

impl App {
    pub fn mbar(&self) -> Mbar {
        match self.prefs.get("mbar") {
            "right" => Mbar::Right,
            "top" => Mbar::Top,
            "bottom" => Mbar::Bottom,
            "off" => Mbar::Off,
            _ => Mbar::Left,
        }
    }

    /// Content insets (left, top, right, bottom) the bar takes (MBR-03), eased (split 160).
    pub fn mbar_insets(&mut self) -> [f32; 4] {
        let pos = if self.narrow { Mbar::Off } else { self.mbar() };
        let t = match pos {
            Mbar::Left => [88.0, 0.0, 10.0, 10.0],
            Mbar::Right => [10.0, 0.0, 88.0, 10.0],
            Mbar::Top => [10.0, 52.0, 10.0, 10.0],
            Mbar::Bottom => [10.0, 0.0, 10.0, 62.0],
            Mbar::Off => [10.0, 0.0, 10.0, 10.0],
        };
        let now = self.now;
        for i in 0..4 {
            if self.mbar_in[i].to < 0.0 {
                self.mbar_in[i].snap(t[i]);
            }
            self.mbar_in[i].set(t[i], now, dur::SPLIT);
        }
        [self.mbar_in[0].get(now), self.mbar_in[1].get(now), self.mbar_in[2].get(now), self.mbar_in[3].get(now)]
    }

    pub fn draw_machine_bar(&mut self, p: &mut Painter, h: f32) {
        let pos = if self.narrow { Mbar::Off } else { self.mbar() };
        if pos == Mbar::Off {
            return;
        }
        let now = self.now;
        let w = self.size[0];
        // hidden in the session view (MBR-12): fade over view 220
        let insess = self.view == super::ViewKind::Session;
        self.mbar_op.set(if insess { 0.0 } else { 1.0 }, now, dur::VIEW);
        let op = self.mbar_op.get(now).clamp(0.0, 1.0);
        if op <= 0.001 {
            return;
        }
        p.save();
        p.opacity *= op;
        let n = self.world.machs.len();
        let vert = matches!(pos, Mbar::Left | Mbar::Right);
        // item rects: index 0 = All, i = machine i-1
        let mut items: Vec<Rect> = Vec::new();
        let plus: Rect;
        if vert {
            let x = if pos == Mbar::Left { 14.0 } else { w - 74.0 };
            items.push(Rect::new(x, 52.0, 60.0, 64.0));
            for i in 0..n {
                items.push(Rect::new(x, 128.0 + i as f32 * 68.0, 60.0, 64.0));
            }
            plus = Rect::new(x + 10.0, h - 54.0, 40.0, 40.0);
            p.hline(x + 8.0, x + 52.0, 122.0, LINE());
        } else {
            let y = if pos == Mbar::Top { 50.0 } else { h - 50.0 };
            let mut x = 14.0;
            let wall = p.measure("All", &T125)[0] + 24.0 + 22.0;
            items.push(Rect::new(x, y, wall, 34.0));
            x += wall + 10.0;
            p.rect(Rect::new(x - 5.5, y + 8.0, 1.0, 18.0), 0.0, LINE());
            for m in self.world.machs.iter() {
                let iw = 12.0 + 18.0 + 6.0 + p.measure(m.name, &T125)[0] + 8.0 + p.measure(&m.mval(), &M10)[0] + 10.0 + 12.0;
                items.push(Rect::new(x, y, iw, 34.0));
                x += iw + 4.0;
            }
            plus = Rect::new(w - 50.0, y, 34.0, 34.0);
        }
        // sliding selection fill (MBR-04: fast 160)
        let sel = items[self.mfocus.min(n)];
        let tgt = [sel.x, sel.y, sel.w, sel.h];
        for i in 0..4 {
            if self.mthumb[i].to < -0.5 {
                self.mthumb[i].snap(tgt[i]);
            }
            self.mthumb[i].set(tgt[i], now, dur::FAST);
        }
        let th = Rect::new(self.mthumb[0].get(now), self.mthumb[1].get(now), self.mthumb[2].get(now), self.mthumb[3].get(now));
        p.rect(th, 10.0, mix(PANE(), BG(), 0.2));
        let mk = if self.mac { "⌃" } else { "Alt+" };
        for (i, r) in items.iter().copied().enumerate() {
            let hov = self.hover == Some(Hit::Machine(i));
            let on = self.mfocus == i;
            let c = if on || hov { FG() } else { MUTE() };
            if i == 0 {
                if vert {
                    svgicon::icon(p, "grid", r.cx() - 9.0, r.y + 13.0, 18.0, c);
                    p.text_mid(r.cx(), r.y + 44.0, "All", &T105, c, Align::Center);
                } else {
                    svgicon::icon(p, "grid", r.x + 12.0, r.cy() - 9.0, 18.0, c);
                    p.text_mid(r.x + 36.0, r.cy(), "All", &T125, c, Align::Left);
                }
                self.tips.push((r, format!("All machines|{}1", mk)));
            } else {
                let m = &self.world.machs[i - 1];
                let icon = svgicon::MICONS[(m.icon as usize).min(7)].0;
                let mv = m.mval();
                if vert {
                    svgicon::icon(p, icon, r.cx() - 9.0, r.y + 8.0, 18.0, c);
                    p.circle(r.r() - 9.0, r.y + 10.0, 3.0, OK());
                    p.text_box(r.x + 3.0, r.y + 29.0, 54.0, 1, m.name, &T105, c);
                    p.text_mid(r.cx(), r.y + 53.0, &mv, &M105, MUTE(), Align::Center);
                } else {
                    svgicon::icon(p, icon, r.x + 12.0, r.cy() - 9.0, 18.0, c);
                    let nw = p.text_mid(r.x + 36.0, r.cy(), m.name, &T125, c, Align::Left)[0];
                    let mw = p.text_mid(r.x + 36.0 + nw + 8.0, r.cy(), &mv, &M105, MUTE(), Align::Left)[0];
                    p.circle(r.x + 36.0 + nw + 8.0 + mw + 9.0, r.cy(), 3.0, OK());
                }
                let tip = format!("{} · {} · {}|{}{}", m.name, m.sub, m.rtt, mk, i + 1);
                self.tips.push((r, tip));
            }
            self.hits.push((r, Hit::Machine(i)));
        }
        let hp = self.hover == Some(MBAR_PLUS);
        if hp {
            p.rect(plus, 10.0, H8());
        }
        svgicon::icon(p, "plus", plus.cx() - 8.0, plus.cy() - 8.0, 16.0, if hp { FG() } else { MUTE() });
        self.hits.push((plus, MBAR_PLUS));
        self.tips.push((plus, "Add a machine".into()));
        p.restore();
    }

    /// Menu rows: (icon, title, sub, dot)
    fn menu_rows(&self, for_: MenuFor) -> Vec<(&'static str, String, String, bool)> {
        let mut v: Vec<(&'static str, String, String, bool)> = self.world.machs.iter().map(|m| (svgicon::MICONS[(m.icon as usize).min(7)].0, m.name.to_string(), m.sub.to_string(), true)).collect();
        v.push(("plus", "Add machine…".into(), "SSH or Tailscale, with launch permission".into(), false));
        if let MenuFor::Section(si) = for_ {
            let m = self.sh.sections[si].machine;
            v.push(("palette", "Change icon…".into(), format!("For {}", self.world.machs[m].name), false));
        }
        v
    }

    /// Menu placement (NTC-06).
    fn menu_rect(&self, anchor: Rect, mh: f32) -> (Rect, bool) {
        let [w, h] = self.size;
        let mw = 290.0;
        let side = anchor.h > 160.0 || (anchor.w < 90.0 && (anchor.x < 120.0 || anchor.r() > w - 120.0));
        let (mut x, mut y) = if side {
            let x = if anchor.cx() < w * 0.5 { anchor.r() + 6.0 } else { anchor.x - 6.0 - mw };
            (x, anchor.cy() - mh * 0.5)
        } else {
            let mut y = anchor.b() + 6.0;
            if y + mh > h - 8.0 {
                y = anchor.y - 6.0 - mh;
            }
            (anchor.x, y)
        };
        x = x.clamp(8.0, (w - mw - 8.0).max(8.0));
        y = y.clamp(8.0, (h - mh - 8.0).max(8.0));
        (Rect::new(x, y, mw, mh), side)
    }

    /// Machine menu (section chip, add-section, machine-bar +).
    pub fn draw_menu(&mut self, p: &mut Painter) {
        let Some(menu) = &self.menu else { return };
        let (anchor, for_, t0) = (menu.anchor, menu.for_, menu.t_open);
        let t = (((self.now - t0) / dur::FAST as f64) as f32).clamp(0.0, 1.0);
        let e = ease(t);
        let rows = self.menu_rows(for_);
        let n = self.world.machs.len();
        let sep = 11.0;
        let mh = 10.0 + rows.len() as f32 * 42.0 + sep;
        let (r0, _) = self.menu_rect(anchor, mh);
        p.save();
        p.layer(6);
        p.opacity = t;
        let [w, h] = self.size;
        self.hits.push((Rect::new(0.0, 0.0, w, h), Hit::MenuScrim));
        let s = 0.98 + 0.02 * e;
        let r = Rect::new(r0.x, r0.y - 4.0 * (1.0 - e), r0.w * s, r0.h * s);
        p.shadow(r, 12.0, 10.0, 30.0, [0.0, 0.0, 0.0, 0.3]);
        p.rect_border(r, 12.0, alpha(SIDE(), 0.97), 1.0, LINE());
        self.hits.push((r, Hit::MenuScrim));
        let mut y = r.y + 5.0;
        for (i, (icon, title, sub, dot)) in rows.iter().enumerate() {
            if i == n {
                p.hline(r.x + 10.0, r.r() - 10.0, y + 5.0, LINE());
                y += sep;
            }
            let rr = Rect::new(r.x + 5.0, y, r.w - 10.0, 42.0);
            if self.hover == Some(Hit::MenuItem(i)) {
                p.rect(rr, 8.0, H8());
            }
            svgicon::icon(p, icon, rr.x + 8.0, rr.cy() - 9.0, 18.0, FG());
            p.text(rr.x + 36.0, rr.y + 5.0, title, &T13, FG(), Align::Left);
            p.text_box(rr.x + 36.0, rr.y + 22.0, rr.w - 60.0, 1, sub, &T115, MUTE());
            if *dot {
                p.circle(rr.r() - 14.0, rr.cy(), 3.5, OK());
            }
            self.hits.push((rr, Hit::MenuItem(i)));
            y += 42.0;
        }
        p.restore();
    }

    /// Menu item picked.
    pub fn menu_pick(&mut self, for_: MenuFor, i: usize) {
        self.menu = None;
        let n = self.world.machs.len();
        if i == n {
            self.add_machine_flow();
            return;
        }
        if i == n + 1 {
            if let MenuFor::Section(si) = for_ {
                let m = self.sh.sections[si].machine;
                self.pick_machine_icon(Some(m));
            }
            return;
        }
        match for_ {
            MenuFor::Section(si) => self.set_section_machine(si, i),
            MenuFor::AddSection => {
                use super::tree::{Dir, Kind, Spec};
                let si = self.sh.add_section(i, Spec::S(Dir::Col, vec![(1.0, Spec::P(Kind::Health)), (1.0, Spec::P(Kind::Term))]), 1.0, self.now, true);
                let fp = self.sh.first_pane(self.sh.sections[si].root);
                self.sh.set_focus(fp, self.now);
            }
            MenuFor::Mbar => self.focus_machine(i + 1),
        }
    }

    /// Tooltip (NTC-03): 500 ms after hovering, 6 px below the target, clamped 8 px.
    pub fn draw_tooltip(&mut self, p: &mut Painter) {
        let m = self.mouse;
        let found = self.tips.iter().rev().find(|(r, _)| r.contains(m)).cloned();
        let Some((r, text)) = found else {
            self.tip_state.text.clear();
            self.tip_state.suppressed = false;
            return;
        };
        if self.tip_state.text != text {
            self.tip_state.text = text.clone();
            self.tip_state.since = self.rnow;
            self.tip_state.suppressed = false;
        }
        if self.tip_state.suppressed || self.drag.is_some() {
            return;
        }
        let age = self.rnow - self.tip_state.since;
        if age < 0.5 {
            return;
        }
        let a = (((age - 0.5) / 0.09) as f32).clamp(0.0, 1.0);
        let (label, key) = match text.split_once('|') {
            Some((l, k)) => (l.to_string(), Some(k.to_string())),
            None => (text.clone(), None),
        };
        let lw = p.measure(&label, &T115)[0];
        let kw = key.as_ref().map(|k| p.measure(k, &M11)[0] + 8.0).unwrap_or(0.0);
        let tw = lw + kw + 16.0;
        let [w, h] = self.size;
        let x = (r.cx() - tw * 0.5).clamp(8.0, w - tw - 8.0);
        let mut y = r.b() + 6.0;
        if y + 24.0 > h - 8.0 {
            y = r.y - 6.0 - 22.0;
        }
        p.save();
        p.layer(7);
        p.opacity = a;
        let b = Rect::new(x, y, tw, 22.0);
        p.rect(b, 6.0, FG());
        p.text_mid(b.x + 8.0, b.cy(), &label, &T115, BG(), Align::Left);
        if let Some(k) = key {
            p.text_mid(b.x + 8.0 + lw + 8.0, b.cy(), &k, &M11, alpha(BG(), 0.65), Align::Left);
        }
        p.restore();
    }
}

impl App {
    /// Headless screenshot hook for chrome states (phase 0 at t=0, 1 at t=0.5; shot at 1.2).
    pub fn chrome_shot(&mut self, view: &str, phase: u8) {
        match (view, phase) {
            ("mbar-top", 0) => self.prefs.set("mbar", "top"),
            ("mbar-right", 0) => self.prefs.set("mbar", "right"),
            ("mbar-bottom", 0) => self.prefs.set("mbar", "bottom"),
            ("menu-chip", 1) => {
                if let Some(r) = self.hit_rect(Hit::SecChip(0)) {
                    self.menu = Some(super::Menu { anchor: r, for_: MenuFor::Section(0), t_open: self.now });
                }
            }
            ("menu-mbar", 1) => {
                if let Some(r) = self.hit_rect(MBAR_PLUS) {
                    self.menu = Some(super::Menu { anchor: r, for_: MenuFor::Mbar, t_open: self.now });
                }
            }
            ("tooltip", 1) => {
                if let Some(r) = self.hit_rect(Hit::Gear) {
                    self.input(super::Input::Move([r.cx(), r.cy()]), self.rnow);
                }
            }
            ("tooltip-mbar", 1) => {
                if let Some(r) = self.hit_rect(Hit::Machine(1)) {
                    self.input(super::Input::Move([r.cx(), r.cy()]), self.rnow);
                }
            }
            ("reconnect", 1) => self.reconnect_demo(),
            ("blurred", 0) => self.blurred = true,
            ("notices", 1) => {
                self.notice("Section now shows rosie · section.set_machine", false, 5.0);
                let f = self.sh.focus;
                self.pane_close(f);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod keytests {
    use super::super::{App, Input, ViewKind, K};
    use crate::gfx::paint::Painter;

    fn step(app: &mut App, p: &mut Painter, t: &mut f64, secs: f64) {
        let end = *t + secs;
        while *t < end {
            *t += 1.0 / 60.0;
            app.update(*t);
            p.begin_frame();
            app.build(p);
        }
    }
    fn key(app: &mut App, t: f64, k: K, ctrl: bool, alt: bool, shift: bool) {
        app.input(Input::Key { key: k, ctrl, alt, shift, meta: false }, t);
    }

    /// The KEY table on Windows/Linux: Mod = Ctrl, machines on Alt+N, agent on Ctrl+Alt+C.
    #[test]
    fn key_map_windows_linux() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        app.mac = false;
        let mut p = Painter::new();
        let mut t = 0.0;
        step(&mut app, &mut p, &mut t, 0.5);
        let c = |ch| K::Char(ch);
        key(&mut app, t, c('k'), true, false, false);
        assert!(app.palette.open);
        key(&mut app, t, K::Escape, false, false, false);
        assert!(!app.palette.open);
        key(&mut app, t, c('p'), true, false, false);
        assert!(app.palette.open && app.palette.query == "~");
        key(&mut app, t, K::Escape, false, false, false);
        step(&mut app, &mut p, &mut t, 0.3);
        let n0 = app.sh.panes.iter().filter(|p| p.closing.is_none()).count();
        key(&mut app, t, c('d'), true, false, false);
        step(&mut app, &mut p, &mut t, 0.5);
        assert_eq!(app.sh.panes.iter().filter(|p| p.closing.is_none()).count(), n0 + 1);
        key(&mut app, t, c('w'), true, false, false);
        step(&mut app, &mut p, &mut t, 0.5);
        assert_eq!(app.sh.panes.iter().filter(|p| p.closing.is_none()).count(), n0);
        key(&mut app, t, c('T'), true, false, true);
        step(&mut app, &mut p, &mut t, 0.5);
        assert_eq!(app.sh.panes.iter().filter(|p| p.closing.is_none()).count(), n0 + 1);
        key(&mut app, t, c('y'), true, false, false);
        assert!(app.ql_open);
        key(&mut app, t, K::Escape, false, false, false);
        assert!(!app.ql_open);
        key(&mut app, t, c(','), true, false, false);
        assert!(app.settings.open);
        key(&mut app, t, K::Escape, false, false, false);
        assert!(!app.settings.open);
        key(&mut app, t, c('3'), false, true, false);
        assert_eq!(app.mfocus, 2);
        key(&mut app, t, c('1'), false, true, false);
        assert_eq!(app.mfocus, 0);
        step(&mut app, &mut p, &mut t, 0.5);
        let n1 = app.sh.panes.iter().filter(|p| p.closing.is_none()).count();
        key(&mut app, t, c('c'), true, true, false);
        step(&mut app, &mut p, &mut t, 0.5);
        assert_eq!(app.sh.panes.iter().filter(|p| p.closing.is_none()).count(), n1 + 1);
        key(&mut app, t, c('n'), true, false, false);
        assert!(app.palette.open);
        key(&mut app, t, K::Escape, false, false, false);
        key(&mut app, t, c('2'), true, false, false);
        assert_eq!(app.view, ViewKind::Agents);
        key(&mut app, t, c('1'), true, false, false);
        assert_eq!(app.view, ViewKind::Panes);
    }

    /// macOS: Mod = Cmd (meta), machines on Ctrl+N.
    #[test]
    fn key_map_mac() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        app.mac = true;
        let mut p = Painter::new();
        let mut t = 0.0;
        step(&mut app, &mut p, &mut t, 0.5);
        app.input(Input::Key { key: K::Char('k'), ctrl: true, alt: false, shift: false, meta: false }, t);
        assert!(!app.palette.open, "Ctrl+K is not the palette on macOS");
        app.input(Input::Key { key: K::Char('k'), ctrl: false, alt: false, shift: false, meta: true }, t);
        assert!(app.palette.open);
        app.input(Input::Key { key: K::Escape, ctrl: false, alt: false, shift: false, meta: false }, t);
        app.input(Input::Key { key: K::Char('2'), ctrl: true, alt: false, shift: false, meta: false }, t);
        assert_eq!(app.mfocus, 1);
        app.input(Input::Key { key: K::Char('2'), ctrl: false, alt: false, shift: false, meta: true }, t);
        assert_eq!(app.view, ViewKind::Agents);
    }
}
