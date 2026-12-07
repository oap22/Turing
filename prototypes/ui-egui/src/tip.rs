//! Tooltips (`#tip`, NTC-03): shown 500 ms after hovering anything with a tip,
//! 6 px below it, centred and clamped 8 px inside the window. fg fill, bg text,
//! 11.5 px, radius 6, padding 3 8; the part after "|" is a mono key hint at 65 %.
//! A press hides it until the pointer moves to another tip. Fades in over 90 ms.

use crate::theme::*;
use egui::{Align2, Context, Id, LayerId, Order, Pos2, Rect, pos2, vec2};
use std::cell::RefCell;

#[derive(Default)]
struct St {
    req: Option<(String, Rect)>,
    key: String,
    since: f64,
    pressed: bool,
}
thread_local! {
    static ST: RefCell<St> = RefCell::new(St::default());
}

/// Register a tip for `r` if the pointer is over it this frame. `text` may hold "label|keys".
pub fn tip(hover: Option<Pos2>, r: Rect, text: &str) {
    if hover.is_some_and(|q| r.contains(q)) {
        ST.with(|s| s.borrow_mut().req = Some((text.to_string(), r)));
    }
}

/// Paint the tip for this frame (call last). Returns seconds until a repaint is needed.
pub fn paint(ctx: &Context, now: f64) -> Option<f64> {
    let pressed = ctx.input(|i| i.pointer.any_pressed());
    ST.with(|s| {
        let mut s = s.borrow_mut();
        let req = s.req.take();
        let Some((text, r)) = req else {
            s.key.clear();
            s.pressed = false;
            return None;
        };
        if s.key != text {
            s.key = text.clone();
            s.since = now;
            s.pressed = false;
        }
        if pressed {
            s.pressed = true;
        }
        if s.pressed {
            return None;
        }
        let age = now - s.since;
        if age < 0.5 {
            return Some(0.5 - age);
        }
        let k = (((age - 0.5) / 0.09) as f32).clamp(0.0, 1.0);
        let (label, keys) = match text.split_once('|') {
            Some((a, b)) => (a.trim().to_string(), Some(b.trim().to_string())),
            None => (text.clone(), None),
        };
        let mut p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("tip")));
        p.multiply_opacity(k);
        let g = p.layout_no_wrap(label, f(11.5), BG());
        let kg = keys.map(|kk| p.layout_no_wrap(crate::keys::show(&kk), mono(11.0), alpha(BG(), 0.65)));
        let w = g.size().x + kg.as_ref().map_or(0.0, |x| x.size().x + 6.0) + 16.0;
        let hgt = g.size().y + 6.0;
        let scr = ctx.content_rect();
        let x = (r.center().x - w / 2.0).clamp(scr.left() + 8.0, scr.right() - 8.0 - w);
        let mut y = r.bottom() + 6.0;
        if y + hgt > scr.bottom() - 8.0 {
            y = r.top() - 6.0 - hgt;
        }
        let tr = egui::Rect::from_min_size(pos2(x, y), vec2(w, hgt));
        p.rect_filled(tr, 6.0, FG());
        p.galley(pos2(tr.left() + 8.0, tr.top() + 3.0), g.clone(), BG());
        if let Some(kg) = kg {
            p.galley(pos2(tr.left() + 8.0 + g.size().x + 6.0, tr.center().y - kg.size().y / 2.0), kg, BG());
        }
        let _ = Align2::LEFT_TOP;
        if k < 1.0 { Some(0.0) } else { None }
    })
}
