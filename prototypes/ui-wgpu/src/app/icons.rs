//! Tiny vector icons built from the SDF primitives (no icon font, no SVG parser).
use crate::gfx::paint::{Painter, Rect, Rgba};
use std::f32::consts::PI;

const W: f32 = 1.2;

pub fn server(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let h = s * 0.42;
    for i in 0..2 {
        let r = Rect::new(x + 0.5, y + 1.0 + i as f32 * (h + 1.5), s - 1.0, h);
        p.rect_border(r, 2.0, [0.0; 4], W, c);
        p.circle(r.x + 2.8, r.cy(), 0.9, c);
    }
}
pub fn cloud(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let k = s / 14.0;
    p.arc(x + 5.0 * k, y + 8.5 * k, 3.0 * k, W, PI * 1.0, PI * 1.0, c);
    p.arc(x + 8.5 * k, y + 7.0 * k, 4.0 * k, W, PI * 1.55, PI * 0.95, c);
    p.line([x + 2.0 * k, y + 11.0 * k], [x + 12.5 * k, y + 11.0 * k], W, c);
    p.arc(x + 11.0 * k, y + 9.5 * k, 1.6 * k, W, 0.0, PI, c);
}
pub fn laptop(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    p.rect_border(Rect::new(x + 2.0, y + 2.0, s - 4.0, s * 0.55), 1.5, [0.0; 4], W, c);
    p.line([x + 0.5, y + s * 0.82], [x + s - 0.5, y + s * 0.82], W, c);
}
pub fn grid(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let q = (s - 3.0) / 2.0;
    for i in 0..2 {
        for j in 0..2 {
            p.rect_border(Rect::new(x + 0.5 + i as f32 * (q + 2.0), y + 0.5 + j as f32 * (q + 2.0), q, q), 1.5, [0.0; 4], W, c);
        }
    }
}
pub fn search(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let r = s * 0.3;
    p.arc(x + r + 1.5, y + r + 1.5, r, W, 0.0, PI * 2.0, c);
    p.line([x + 2.0 * r + 1.0, y + 2.0 * r + 1.0], [x + s - 1.0, y + s - 1.0], W, c);
}
pub fn gear(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    let r = s * 0.28;
    p.arc(cx, cy, r, W, 0.0, PI * 2.0, c);
    p.arc(cx, cy, r * 0.4, W, 0.0, PI * 2.0, c);
    for i in 0..8 {
        let a = i as f32 * PI / 4.0;
        let (sn, cs) = a.sin_cos();
        p.line([cx + sn * r * 1.15, cy - cs * r * 1.15], [cx + sn * r * 1.6, cy - cs * r * 1.6], 1.6, c);
    }
}
pub fn check(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    p.polyline(&[[x + s * 0.15, y + s * 0.52], [x + s * 0.4, y + s * 0.76], [x + s * 0.86, y + s * 0.26]], 1.4, c);
}
pub fn cross(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    let h = s * 0.32;
    p.line([cx - h, cy - h], [cx + h, cy + h], 1.3, c);
    p.line([cx - h, cy + h], [cx + h, cy - h], 1.3, c);
}
pub fn plus(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    let h = s * 0.4;
    p.line([cx - h, cy], [cx + h, cy], 1.3, c);
    p.line([cx, cy - h], [cx, cy + h], 1.3, c);
}
pub fn chevron(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    let h = s * 0.25;
    p.polyline(&[[cx - h, cy - h * 0.5], [cx, cy + h * 0.5], [cx + h, cy - h * 0.5]], 1.2, c);
}
/// The "gate" shield icon used on Needs-you cards.
pub fn shield(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let k = s / 12.0;
    let pts = [
        [x + 6.0 * k, y + 0.8 * k],
        [x + 10.6 * k, y + 2.6 * k],
        [x + 10.2 * k, y + 7.0 * k],
        [x + 6.0 * k, y + 11.2 * k],
        [x + 1.8 * k, y + 7.0 * k],
        [x + 1.4 * k, y + 2.6 * k],
        [x + 6.0 * k, y + 0.8 * k],
    ];
    p.polyline(&pts, W, c);
}
pub fn circle_check(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    p.arc(x + s / 2.0, y + s / 2.0, s / 2.0 - 1.0, W, 0.0, PI * 2.0, c);
    check(p, x + s * 0.2, y + s * 0.2, s * 0.6, c);
}
/// Three dots, the middle one lit (Working cards).
pub fn dots(p: &mut Painter, x: f32, cy: f32, step: usize, c: Rgba) {
    for i in 0..3 {
        let a = if i == step % 3 { 1.0 } else { 0.3 };
        p.circle(x + 2.5 + i as f32 * 4.5, cy, 1.5, [c[0], c[1], c[2], c[3] * a]);
    }
}
/// Health gauge icon for the pane header.
pub fn gauge(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    p.arc(x + s / 2.0, y + s / 2.0 + 1.0, s / 2.0 - 1.0, W, PI * 1.25, PI * 1.5, c);
    p.line([x + s / 2.0, y + s / 2.0 + 1.0], [x + s * 0.75, y + s * 0.3], W, c);
}
pub fn chart_icon(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    p.polyline(&[[x + 1.0, y + s * 0.3], [x + s * 0.35, y + s * 0.65], [x + s * 0.6, y + s * 0.5], [x + s - 1.0, y + s * 0.85]], W, c);
    p.line([x + 1.0, y + s - 0.5], [x + s - 1.0, y + s - 0.5], W, c);
}
pub fn list(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    for i in 0..3 {
        let yy = y + 2.5 + i as f32 * (s - 5.0) / 2.0;
        p.line([x + 1.0, yy], [x + 2.0, yy], W, c);
        p.line([x + 4.0, yy], [x + s - 1.0, yy], W, c);
    }
}
/// `>_` terminal glyph (lucide "terminal").
pub fn term(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let k = s / 24.0;
    p.polyline(&[[x + 4.0 * k, y + 17.0 * k], [x + 10.0 * k, y + 11.0 * k], [x + 4.0 * k, y + 5.0 * k]], W, c);
    p.line([x + 12.0 * k, y + 19.0 * k], [x + 20.0 * k, y + 19.0 * k], W, c);
}
/// Split right (lucide "columns-2").
pub fn cols(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let k = s / 24.0;
    p.rect_border(Rect::new(x + 3.0 * k, y + 3.0 * k, 18.0 * k, 18.0 * k), 2.0 * k, [0.0; 4], W, c);
    p.line([x + 12.0 * k, y + 3.0 * k], [x + 12.0 * k, y + 21.0 * k], W, c);
}
/// Split down (lucide "rows-2").
pub fn rows(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let k = s / 24.0;
    p.rect_border(Rect::new(x + 3.0 * k, y + 3.0 * k, 18.0 * k, 18.0 * k), 2.0 * k, [0.0; 4], W, c);
    p.line([x + 3.0 * k, y + 12.0 * k], [x + 21.0 * k, y + 12.0 * k], W, c);
}
/// Zoom (lucide "maximize-2").
pub fn maxi(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let k = s / 24.0;
    let q = |a: f32, b: f32| [x + a * k, y + b * k];
    p.polyline(&[q(15.0, 3.0), q(21.0, 3.0), q(21.0, 9.0)], W, c);
    p.polyline(&[q(9.0, 21.0), q(3.0, 21.0), q(3.0, 15.0)], W, c);
    p.line(q(21.0, 3.0), q(14.0, 10.0), W, c);
    p.line(q(3.0, 21.0), q(10.0, 14.0), W, c);
}
/// Machine icon by index (0 server, 1 cloud, 2 laptop).
pub fn machine(p: &mut Painter, icon: u8, x: f32, y: f32, s: f32, c: Rgba) {
    let name = super::svgicon::MICONS.get(icon as usize).map(|m| m.0).unwrap_or("server");
    super::svgicon::icon(p, name, x, y, s, c);
}
/// Activity line (lucide "activity"), the Overview tab and State pane.
pub fn pulse(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let k = s / 24.0;
    let q = |a: f32, b: f32| [x + a * k, y + b * k];
    p.polyline(&[q(2.0, 12.0), q(6.0, 12.0), q(9.0, 3.0), q(15.0, 21.0), q(18.0, 12.0), q(22.0, 12.0)], W, c);
}
/// Chevron pointing left (back) or right (breadcrumb).
pub fn chev_side(p: &mut Painter, cx: f32, cy: f32, s: f32, left: bool, c: Rgba) {
    let h = s * 0.25;
    let d = if left { h * 0.5 } else { -h * 0.5 };
    p.polyline(&[[cx + d, cy - h], [cx - d, cy], [cx + d, cy + h]], 1.3, c);
}
/// Speech bubble with a question mark (lucide "message-circle-question"), roughly.
pub fn msg(p: &mut Painter, x: f32, y: f32, s: f32, c: Rgba) {
    let r = s * 0.42;
    let (cx, cy) = (x + s * 0.5, y + s * 0.5);
    p.arc(cx, cy, r, W, PI * 0.85, PI * 1.8, c);
    p.line([cx - r * 0.75, cy + r * 0.66], [x + 0.5, y + s - 0.5], W, c);
    p.line([x + 0.5, y + s - 0.5], [cx - r * 0.2, cy + r * 0.98], W, c);
    p.arc(cx, cy - r * 0.15, r * 0.32, W, PI * 1.2, PI * 1.1, c);
    p.line([cx + r * 0.05, cy + r * 0.2], [cx, cy + r * 0.3], W, c);
    p.circle(cx, cy + r * 0.58, 0.9, c);
}
