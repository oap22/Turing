//! Window chrome added in v3: the machine bar in all five positions with its sliding
//! thumb, the view insets that follow it, and the focus ring overlay (`#ring`) with
//! its Glide / Draw / Fade / Instant modes.

use crate::motion::{Anim, Ease, T_DRAW, T_FAST, T_FOCUS, T_SPLIT, ease, lerp, mult, progress};
use crate::shell::{BKey, Shell, ViewKind};
use crate::theme::*;
use crate::widgets::{rec, stroke_round};
use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, canvas, div, point, prelude::*, px};
use web_time::Instant;

/// Focus ring state (the mockup's `tickRing`).
pub struct Ring {
    pub rect: Option<[f32; 4]>,
    pub last: Instant,
    pub pane: u32,
    pub changed: Instant,
    pub op: Anim,
}
impl Default for Ring {
    fn default() -> Self {
        Self { rect: None, last: Instant::now(), pane: 0, changed: Instant::now(), op: Anim::new(0.0) }
    }
}

impl Shell {
    /// [left, top, right, bottom] insets of the views area below the top bar (MBR-03).
    pub fn view_insets(&mut self, now: Instant, animating: &mut bool) -> [f32; 4] {
        if self.is_live() && self.settings.mbar == "off" { return [6., 6., 6., 6.]; }
        let t = match self.settings.mbar.as_str() {
            "right" => [10., 0., 88., 10.],
            "top" => [10., 52., 10., 10.],
            "bottom" => [10., 0., 10., 62.],
            "off" => [10., 0., 10., 10.],
            _ => [88., 0., 10., 10.],
        };
        let mut out = [0.; 4];
        for i in 0..4 {
            let a = &mut self.mbar_ins[i];
            if a.target() < 0.0 {
                a.set(t[i]);
            } else if a.target() != t[i] {
                a.to(t[i], now, T_SPLIT, Ease::Spring);
            }
            if a.active(now) {
                *animating = true;
            }
            out[i] = a.get(now);
        }
        out
    }

    pub fn render_machinebar(&self, now: Instant, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pos = self.settings.mbar.as_str();
        if pos == "off" {
            return None;
        }
        let vert = pos == "left" || pos == "right";
        let (state, color) = self.connection_label(cx);
        let sel = self.panes.mfocus;
        let mac = cfg!(target_os = "macos");
        let kname = |n: usize| if mac { format!("⌃{n}") } else { format!("Alt+{n}") };
        let item = |k: usize, ic: Icon, name: &'static str, sub: Option<String>, tip: String, cx: &mut Context<Self>| {
            let on = k == sel;
            let id = format!("mi-{k}");
            let el = div()
                .id(SharedString::from(id.clone()))
                .relative()
                .flex_none()
                .rounded(px(10.))
                .flex()
                .items_center()
                .font_weight(FontWeight::MEDIUM)
                .group("ib")
                .text_color(if on { c(FG) } else { c(MUTE) })
                .hover(|s| s.text_color(c(FG)))
                .cursor_pointer()
                .when(vert, |d| d.w(px(60.)).h(px(64.)).flex_col().justify_center().gap(px(2.)).text_size(px(10.5)))
                .when(!vert, |d| d.h(px(34.)).px(px(12.)).gap(px(7.)).text_size(px(12.5)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, _, cx| {
                        s.motion();
                        s.pick_machine(k);
                        cx.notify();
                    }),
                )
                .child(icon(ic, 18., if on { c(FG) } else { c(MUTE) }).group_hover("ib", |s| s.text_color(c(FG))))
                .child(div().when(vert, |d| d.max_w(px(54.))).whitespace_nowrap().overflow_hidden().text_ellipsis().child(name))
                .children(sub.map(|s| div().font_family(MONO).font_weight(FontWeight::NORMAL).text_size(px(10.5)).text_color(c(MUTE)).font_features(tnum()).child(s)))
                .when(k > 0, |d| {
                    if vert {
                        d.child(div().absolute().top(px(8.)).right(px(9.)).size(px(6.)).rounded(px(3.)).bg(c(color)))
                    } else {
                        d.child(div().size(px(6.)).rounded(px(3.)).bg(c(color)))
                    }
                })
                .child(rec(&self.hits, id.clone()));
            self.tipped(el, &id, tip, None, cx)
        };
        // the sliding soft fill (MBR-04: fast 160), between the recorded item rects
        let t = self.panes.thumb.get(now);
        let hits = self.hits.borrow();
        let bar_b = hits.get("mbar").copied();
        let r = |k: usize| hits.get(&format!("mi-{k}")).copied();
        let lo = t.floor().max(0.0) as usize;
        let thumb = match (bar_b, r(lo), r(lo + 1).or(r(lo))) {
            (Some(bb), Some(a), Some(b)) => {
                let f = t - lo as f32;
                let x = lerp(f32::from(a.origin.x), f32::from(b.origin.x), f) - f32::from(bb.origin.x);
                let y = lerp(f32::from(a.origin.y), f32::from(b.origin.y), f) - f32::from(bb.origin.y);
                let w = lerp(f32::from(a.size.width), f32::from(b.size.width), f);
                let h = lerp(f32::from(a.size.height), f32::from(b.size.height), f);
                Some(div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).rounded(px(10.)).bg(mix(BG, PANE, 0.8)))
            }
            _ => None,
        };
        drop(hits);
        let mo = 1.0 - self.mbar_off.get(now).clamp(0.0, 1.0);
        let (vw, vh) = self.viewport;
        let mut bar = div().id("mbar").absolute().opacity(mo).when(mo < 0.5, |d| d.invisible()).flex().p(px(4.)).gap(px(2.)).child(rec(&self.hits, "mbar".to_string()));
        bar = match pos {
            "right" => bar.left(px(vw - 78.)).top(px(46.)).w(px(68.)).h(px(vh - 56.)).flex_col(),
            "top" => bar.left(px(10.)).top(px(46.)).w(px(vw - 20.)).h(px(42.)).flex_row().items_center(),
            "bottom" => bar.left(px(10.)).top(px(vh - 52.)).w(px(vw - 20.)).h(px(42.)).flex_row().items_center(),
            _ => bar.left(px(10.)).top(px(46.)).w(px(68.)).h(px(vh - 56.)).flex_col(),
        };
        bar = bar.children(thumb).child(item(0, Icon::Grid, "All", None, format!("All machines  {}", kname(1)), cx));
        bar = bar.child(if vert { div().flex_none().h(px(1.)).mx(px(8.)).my(px(3.)).bg(c(LINE)) } else { div().flex_none().w(px(1.)).h(px(18.)).mx(px(4.)).bg(c(LINE)) });
        for (i, m) in self.machines.iter().enumerate() {
            let tip = format!("{} · {} · {}  {}", m.name, m.sub, m.rtt, kname(i + 2));
            bar = bar.child(item(i + 1, m.icon, m.name, Some(if self.is_live() { state.clone() } else { m.short() }), if self.is_live() { state.clone() } else { tip }, cx));
        }
        let plus = div()
            .id("madd")
            .relative()
            .flex_none()
            .rounded(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(c(MUTE))
            .group("ib")
            .hover(|s| s.text_color(c(FG)).bg(ca(FG, 0.06)))
            .cursor_pointer()
            .when(vert, |d| d.w(px(60.)).h(px(40.)))
            .when(!vert, |d| d.w(px(34.)).h(px(34.)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.input();
                    s.open_menu(crate::shell::MenuKind::MbarAdd, crate::shell::Anchor::Hit("madd".into()));
                    cx.notify();
                }),
            )
            .child(icon(Icon::Plus, 18., c(MUTE)).group_hover("ib", |s| s.text_color(c(FG))))
            .child(rec(&self.hits, "madd".to_string()));
        let plus = self.tipped(plus, "madd", "Add a machine", None, cx);
        Some(bar.child(div().flex_1()).when(!self.is_live(), |d| d.child(plus)).into_any_element())
    }

    /// The focus ring overlay (PAN-07..09): a 1.5 px `focus` stroke, radius 7, following the pane.
    pub fn render_ring(&mut self, now: Instant, animating: &mut bool) -> Option<AnyElement> {
        let f = self.panes.focus;
        let zoomed = self.panes.zoom.as_ref().is_some_and(|z| z.pane == f);
        let target = self.bounds.borrow().get(&if zoomed { BKey::Zoomed(f) } else { BKey::Slot(f) }).copied();
        let visible = self.onb.is_none()
            && self.ex.is_none()
            && match self.view {
                ViewKind::Panes => self.view_op.get(now) < 0.5,
                ViewKind::Session => true,
                ViewKind::Agents => false,
            }
            && self.panes.visible().contains(&f)
            && target.is_some()
            // NAR-02: a pane scrolled out of the narrow sections row has no ring
            && !(self.viewport.0 <= 760.
                && target.is_some_and(|t| f32::from(t.origin.x) < self.board.ox - 2. || f32::from(t.origin.x + t.size.width) > self.board.ox + self.board.w + 2.));
        let mode = self.settings.focus.clone();
        let r = &mut self.ring;
        let want = if visible { 1.0 } else { 0.0 };
        if r.rect.is_none() {
            r.op.set(want);
        } else if r.op.target() != want {
            r.op.to(want, now, T_FAST, Ease::Linear);
            if !visible {
                self.panes.ring_jump = true;
            }
        }
        if r.op.active(now) {
            *animating = true;
        }
        let Some(tb) = target else {
            r.last = now;
            return None;
        };
        let t = [f32::from(tb.origin.x), f32::from(tb.origin.y), f32::from(tb.size.width), f32::from(tb.size.height)];
        let dt = now.saturating_duration_since(r.last).as_secs_f32().min(0.064);
        r.last = now;
        if r.pane != f {
            r.pane = f;
            r.changed = now;
            if mode != "glide" {
                self.panes.ring_jump = true;
            }
        }
        let jump = self.panes.ring_jump || mode != "glide" || mult() == 0.0 || r.rect.is_none() || !visible;
        self.panes.ring_jump = false;
        let cur = if jump {
            t
        } else {
            // exponential follow, tau = focus / 2.4 (×mult)
            let tau = T_FOCUS.as_secs_f32() / 2.4 * mult();
            let k = 1.0 - (-dt / tau.max(1e-4)).exp();
            let c0 = r.rect.unwrap();
            let n = std::array::from_fn(|i| c0[i] + (t[i] - c0[i]) * k);
            if (0..4).any(|i| (n[i] - t[i]).abs() > 0.3) {
                *animating = true;
                n
            } else {
                t
            }
        };
        r.rect = Some(cur);
        let op = r.op.get(now);
        if op <= 0.0 {
            return None;
        }
        let (fade, draw) = match mode.as_str() {
            "fade" => (progress(r.changed, now, T_FOCUS), 1.0),
            "draw" => (1.0, if crate::motion::reduced() { 1.0 } else { ease(progress(r.changed, now, T_DRAW)) }),
            _ => (1.0, 1.0),
        };
        if fade < 1.0 || draw < 1.0 {
            *animating = true;
        }
        let [x, y, w, h] = cur;
        if draw >= 1.0 {
            return Some(
                div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).rounded(px(7.)).border(px(1.5)).border_color(c(FOCUS)).opacity(op * fade).into_any_element(),
            );
        }
        // Draw: the stroke draws on (dashoffset 100 -> 0) around the rounded rect
        Some(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let pts = rrect_path(x + 0.75, y + 0.75, w - 1.5, h - 1.5, 6.25);
                    let total: f32 = pts.windows(2).map(|p| ((p[1].0 - p[0].0).powi(2) + (p[1].1 - p[0].1).powi(2)).sqrt()).sum();
                    let mut left = total * draw;
                    let mut pb = stroke_round(1.5);
                    pb.move_to(point(px(pts[0].0), px(pts[0].1)));
                    for s in pts.windows(2) {
                        let l = ((s[1].0 - s[0].0).powi(2) + (s[1].1 - s[0].1).powi(2)).sqrt();
                        if left <= 0. {
                            break;
                        }
                        let f = (left / l.max(1e-4)).min(1.);
                        pb.line_to(point(px(s[0].0 + (s[1].0 - s[0].0) * f), px(s[0].1 + (s[1].1 - s[0].1) * f)));
                        left -= l;
                    }
                    if let Ok(p) = pb.build() {
                        window.paint_path(p, ca(FOCUS, op));
                    }
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
        )
    }
}

/// A rounded rect's outline as points, clockwise from the top-left corner's end.
fn rrect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<(f32, f32)> {
    let r = r.min(w / 2.).min(h / 2.);
    let mut v = vec![];
    let corner = |v: &mut Vec<(f32, f32)>, cx: f32, cy: f32, a0: f32| {
        for i in 0..=8 {
            let a = a0 + i as f32 / 8. * std::f32::consts::FRAC_PI_2;
            v.push((cx + a.cos() * r, cy + a.sin() * r));
        }
    };
    v.push((x + r, y));
    corner(&mut v, x + w - r, y + r, -std::f32::consts::FRAC_PI_2);
    corner(&mut v, x + w - r, y + h - r, 0.);
    corner(&mut v, x + r, y + h - r, std::f32::consts::FRAC_PI_2);
    corner(&mut v, x + r, y + r, std::f32::consts::PI);
    v.push((x + r, y));
    v
}
