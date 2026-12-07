//! App chrome outside the panes: machine bar, menus, tooltips, notices.

use super::theme::*;
use super::tree::dur;
use super::{icons, App, Hit};
use crate::gfx::anim::ease;
use crate::gfx::paint::{alpha, Align, Painter, Rect};

impl App {
    pub fn draw_machine_bar(&mut self, p: &mut Painter, h: f32) {
        let now = self.now;
        p.rect(Rect::new(0.0, 44.0, 88.0, h - 44.0), 0.0, SIDE());
        let item = |i: usize| -> Rect { if i == 0 { Rect::new(14.0, 50.0, 60.0, 63.0) } else { Rect::new(14.0, 126.0 + (i - 1) as f32 * 66.0, 60.0, 60.0) } };
        // sliding selection fill
        let sel = item(self.mfocus);
        if self.mthumb_y.to < 0.0 {
            self.mthumb_y.snap(sel.y);
            self.mthumb_h.snap(sel.h);
        }
        self.mthumb_y.set(sel.y, now, dur::FOCUS);
        self.mthumb_h.set(sel.h, now, dur::FOCUS);
        let th = Rect::new(14.0, self.mthumb_y.get(now), 60.0, self.mthumb_h.get(now));
        p.rect(th, 10.0, H6());
        p.hline(22.0, 66.0, 119.0, LINE());
        for i in 0..4 {
            let r = item(i);
            let hov = self.hover == Some(Hit::Machine(i));
            if hov && self.mfocus != i {
                p.rect(r, 10.0, H4());
            }
            let on = self.mfocus == i;
            let c = if on || hov { FG() } else { alpha(FG(), 0.75) };
            if i == 0 {
                icons::grid(p, r.cx() - 7.0, r.y + 16.0, 14.0, c);
                p.text_mid(r.cx(), r.y + 41.0, "All", &T11M, c, Align::Center);
            } else {
                let m = &self.world.machs[i - 1];
                icons::machine(p, m.icon, r.cx() - 7.0, r.y + 8.0, 14.0, c);
                p.circle(r.cx() + 18.0, r.y + 10.0, 2.5, OK());
                p.text_box(r.x + 2.0, r.y + 25.0, 56.0, 1, m.name, &T11, c);
                p.text_mid(r.cx(), r.y + 49.0, &m.mval(), &M10, MUTE(), Align::Center);
            }
            self.hits.push((r, Hit::Machine(i)));
        }
        icons::plus(p, 44.0, h - 34.0, 14.0, MUTE());
    }

    /// The machine picker dropdown (section chevron, add-section +).
    pub fn draw_menu(&mut self, p: &mut Painter) {
        let Some(menu) = &self.menu else { return };
        let t = (((self.now - menu.t_open) / 0.1) as f32).clamp(0.0, 1.0);
        let anchor = menu.anchor;
        p.save();
        p.layer(6);
        p.opacity = t;
        let [w, h] = self.size;
        self.hits.push((Rect::new(0.0, 0.0, w, h), Hit::MenuScrim));
        let mw = 260.0;
        let mh = 8.0 + 3.0 * 42.0;
        let mut x = anchor.x;
        if x + mw > w - 8.0 {
            x = anchor.r() - mw;
        }
        let r = Rect::new(x, anchor.b() + 4.0 - (1.0 - ease(t)) * 4.0, mw, mh);
        p.shadow(r, 12.0, 10.0, 30.0, [0.0, 0.0, 0.0, 0.3]);
        p.rect_border(r, 12.0, SIDE(), 1.0, LINE());
        self.hits.push((r, Hit::MenuScrim));
        for (i, m) in self.world.machs.iter().enumerate() {
            let rr = Rect::new(r.x + 4.0, r.y + 4.0 + i as f32 * 42.0, r.w - 8.0, 42.0);
            if self.hover == Some(Hit::MenuItem(i)) {
                p.rect(rr, 8.0, H8());
            }
            icons::machine(p, m.icon, rr.x + 10.0, rr.cy() - 7.0, 14.0, FG());
            p.text(rr.x + 34.0, rr.y + 5.0, m.name, &T13, FG(), Align::Left);
            p.text(rr.x + 34.0, rr.y + 22.0, m.sub, &T11, MUTE(), Align::Left);
            p.circle(rr.r() - 14.0, rr.cy(), 3.0, OK());
            self.hits.push((rr, Hit::MenuItem(i)));
        }
        p.restore();
    }
}
