//! Theme tokens, durations and small painting helpers shared by all views.

use egui::epaint::{RectShape};
use egui::text::LayoutJob;
use egui::{Align2, Color32, FontFamily, FontId, Galley, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextFormat, pos2, vec2};
use std::sync::Arc;

// ---------- theme (Kanagawa Dragon, from the mockup's computed CSS) ----------
pub const BG: Color32 = Color32::from_rgb(0x0e, 0x0d, 0x0d);
pub const SIDE: Color32 = Color32::from_rgb(0x11, 0x0f, 0x0f);
pub const PANE: Color32 = Color32::from_rgb(0x1e, 0x1c, 0x1c);
pub const LINE: Color32 = Color32::from_rgb(0x2f, 0x2d, 0x2d);
pub const FG: Color32 = Color32::from_rgb(0xc5, 0xc9, 0xc5);
pub const MUTE: Color32 = Color32::from_rgb(0x83, 0x86, 0x83);
pub const FOCUS: Color32 = Color32::from_rgb(0xc8, 0xc0, 0x93);
pub const OK: Color32 = Color32::from_rgb(0x8a, 0x9a, 0x7b);
pub const RUN: Color32 = Color32::from_rgb(0xc4, 0xb2, 0x8a);
pub const BAD: Color32 = Color32::from_rgb(0xc4, 0x74, 0x6e);
pub const WAIT: Color32 = Color32::from_rgb(0x8b, 0xa4, 0xb0);
pub const SERIES: [Color32; 6] = [
    Color32::from_rgb(0x8b, 0xa4, 0xb0),
    Color32::from_rgb(0xc4, 0xb2, 0x8a),
    Color32::from_rgb(0xa2, 0x92, 0xa3),
    Color32::from_rgb(0x8e, 0xa4, 0xa2),
    Color32::from_rgb(0x8a, 0x9a, 0x7b),
    Color32::from_rgb(0xc4, 0x74, 0x6e),
];

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0).round() as u8)
}
pub fn h(p: f32) -> Color32 {
    alpha(FG, p / 100.0)
}

pub fn f(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn fm(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("med".into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}


// mockup durations (`BASE`, ms -> s)
pub const T_SPLIT: f64 = 0.160;
pub const T_CLOSE: f64 = 0.130;
pub const T_ZOOM: f64 = 0.180;
pub const T_FOCUS: f64 = 0.120;
pub const T_FAST: f64 = 0.160;
pub const T_PAL: f64 = 0.100;
pub const T_VIEW: f64 = 0.220;
pub const T_EXPAND: f64 = 0.480;
pub const T_IN: f64 = 0.520;
pub const T_STAG: f64 = 0.055;
pub const T_TAB: f64 = 0.140;
pub const T_FLOAT: f64 = 0.130;

/// Kanagawa Dragon ANSI 0..15 (from the mockup's theme table).
pub const ANSI: [Color32; 16] = [
    Color32::from_rgb(0x0d, 0x0c, 0x0c),
    Color32::from_rgb(0xc4, 0x74, 0x6e),
    Color32::from_rgb(0x8a, 0x9a, 0x7b),
    Color32::from_rgb(0xc4, 0xb2, 0x8a),
    Color32::from_rgb(0x8b, 0xa4, 0xb0),
    Color32::from_rgb(0xa2, 0x92, 0xa3),
    Color32::from_rgb(0x8e, 0xa4, 0xa2),
    Color32::from_rgb(0xc8, 0xc0, 0x93),
    Color32::from_rgb(0xa6, 0xa6, 0x9c),
    Color32::from_rgb(0xe4, 0x68, 0x76),
    Color32::from_rgb(0x87, 0xa9, 0x87),
    Color32::from_rgb(0xe6, 0xc3, 0x84),
    Color32::from_rgb(0x7f, 0xb4, 0xca),
    Color32::from_rgb(0x93, 0x8a, 0xa9),
    Color32::from_rgb(0x7a, 0xa8, 0x9f),
    Color32::from_rgb(0xc5, 0xc9, 0xc5),
];
/// The mockup's derived `c3` (ANSI 6): sparklines, rings for non-warning metrics.
pub const C3: Color32 = ANSI[6];
/// v2 chart colours (brighter than the mockup, per SPEC-v2): control, the compared arm.
pub const ARM_COL: [Color32; 2] = [Color32::from_rgb(0x7f, 0xb4, 0xca), Color32::from_rgb(0xe6, 0xc3, 0x84)];

/// Mix two colours like CSS color-mix: t = share of `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// The mockup's `lvl()`: warning metrics go ok/run/bad by fraction, the rest use c3.
pub fn lvl(f: f32, name: &str) -> Color32 {
    let warn = ["Memory", "Temp", "Power", "Disk"].iter().any(|w| name.contains(w));
    if !warn {
        C3
    } else if f < 0.7 {
        OK
    } else if f < 0.9 {
        RUN
    } else {
        BAD
    }
}

pub fn fill_rect(out: &mut Vec<Shape>, r: Rect, rad: f32, c: Color32) {
    out.push(Shape::Rect(RectShape::filled(r, rad, c)));
}

// ---------- small icons (hand-drawn; the mockup's icon set is not ported) ----------
pub fn icon_laptop(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c - vec2(0.0, 1.0), vec2(10.0, 7.0)), 1.2, s, StrokeKind::Middle)));
    out.push(Shape::line_segment([c + vec2(-6.5, 4.2), c + vec2(6.5, 4.2)], s));
}
pub fn icon_machine(out: &mut Vec<Shape>, icon: crate::model::Icon, c: Pos2, col: Color32) {
    match icon {
        crate::model::Icon::Server => icon_server(out, c, col),
        crate::model::Icon::Cloud => icon_cloud(out, c, col),
        crate::model::Icon::Laptop => icon_laptop(out, c, col),
    }
}
pub fn icon_grid(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
        out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c + vec2(dx, dy), vec2(5.0, 5.0)), 1.2, Stroke::new(1.1, col), StrokeKind::Middle)));
    }
}
pub fn icon_gauge(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let pts: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
            c + vec2(0.0, 2.0) + vec2(a.cos(), a.sin()) * 5.5
        })
        .collect();
    out.push(Shape::line(pts, Stroke::new(1.1, col)));
    out.push(Shape::line_segment([c + vec2(0.0, 2.0), c + vec2(2.8, -1.2)], Stroke::new(1.1, col)));
}
pub fn icon_list(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    for dy in [-3.5, 0.0, 3.5] {
        out.push(Shape::line_segment([c + vec2(-5.5, dy), c + vec2(-4.5, dy)], Stroke::new(1.1, col)));
        out.push(Shape::line_segment([c + vec2(-2.5, dy), c + vec2(5.5, dy)], Stroke::new(1.1, col)));
    }
}
pub fn icon_chart(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    out.push(Shape::line(vec![c + vec2(-6.0, 4.0), c + vec2(-2.0, -1.0), c + vec2(1.0, 2.0), c + vec2(6.0, -4.0)], Stroke::new(1.1, col)));
}
pub fn icon_term(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::line(vec![c + vec2(-5.5, -3.5), c + vec2(-2.0, 0.0), c + vec2(-5.5, 3.5)], s));
    out.push(Shape::line_segment([c + vec2(0.0, 4.0), c + vec2(5.5, 4.0)], s));
}
pub fn icon_cols(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c, vec2(11.0, 10.0)), 1.5, s, StrokeKind::Middle)));
    out.push(Shape::line_segment([c + vec2(0.0, -5.0), c + vec2(0.0, 5.0)], s));
}
pub fn icon_rows(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c, vec2(11.0, 10.0)), 1.5, s, StrokeKind::Middle)));
    out.push(Shape::line_segment([c + vec2(-5.5, 0.0), c + vec2(5.5, 0.0)], s));
}
pub fn icon_max(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::line(vec![c + vec2(1.0, -5.0), c + vec2(5.0, -5.0), c + vec2(5.0, -1.0)], s));
    out.push(Shape::line(vec![c + vec2(-1.0, 5.0), c + vec2(-5.0, 5.0), c + vec2(-5.0, 1.0)], s));
}
pub fn icon_x(out: &mut Vec<Shape>, c: Pos2, col: Color32, r: f32) {
    let s = Stroke::new(1.2, col);
    out.push(Shape::line_segment([c + vec2(-r, -r), c + vec2(r, r)], s));
    out.push(Shape::line_segment([c + vec2(r, -r), c + vec2(-r, r)], s));
}
pub fn icon_plus(out: &mut Vec<Shape>, c: Pos2, col: Color32, r: f32) {
    let s = Stroke::new(1.2, col);
    out.push(Shape::line_segment([c - vec2(r, 0.0), c + vec2(r, 0.0)], s));
    out.push(Shape::line_segment([c - vec2(0.0, r), c + vec2(0.0, r)], s));
}
pub fn icon_chev(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    out.push(Shape::line(vec![c + vec2(-3.0, -1.5), c + vec2(0.0, 1.5), c + vec2(3.0, -1.5)], Stroke::new(1.1, col)));
}

// ---------- painting helpers ----------
pub fn txt(out: &mut Vec<Shape>, p: &Painter, pos: Pos2, anchor: Align2, s: &str, font: FontId, col: Color32) -> Rect {
    let g = p.layout_no_wrap(s.to_string(), font, col);
    let r = anchor.anchor_size(pos, g.size());
    out.push(Shape::galley(r.min, g, col));
    r
}

pub fn txt_clip(p: &Painter, s: &str, font: FontId, col: Color32, width: f32, rows: usize, line_h: Option<f32>) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(s.to_string(), TextFormat { font_id: font, color: col, line_height: line_h, ..Default::default() });
    job.wrap.max_width = width;
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('…');
    if rows == 1 {
        job.wrap.break_anywhere = true;
    }
    p.layout_job(job)
}

pub fn spark_shapes(out: &mut Vec<Shape>, r: Rect, vals: &[f32], col: Color32, fill_a: f32) {
    if vals.len() < 2 {
        return;
    }
    let (lo, hi) = vals.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = (hi - lo).max(1e-6);
    let n = vals.len();
    let pts: Vec<Pos2> = vals
        .iter()
        .enumerate()
        .map(|(i, &v)| pos2(r.left() + r.width() * i as f32 / (n - 1) as f32, r.bottom() - 2.0 - (v - lo) / span * (r.height() - 4.0)))
        .collect();
    let mut m = Mesh::default();
    let fc = alpha(col, fill_a);
    for (i, p) in pts.iter().enumerate() {
        m.colored_vertex(*p, fc);
        m.colored_vertex(pos2(p.x, r.bottom()), fc);
        if i > 0 {
            let b = (i as u32) * 2;
            m.add_triangle(b - 2, b - 1, b);
            m.add_triangle(b - 1, b + 1, b);
        }
    }
    out.push(Shape::mesh(m));
    out.push(Shape::line(pts, Stroke::new(1.25, alpha(col, 0.85))));
}

pub fn icon_server(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c - vec2(0.0, 2.6), vec2(11.0, 4.6)), 1.2, s, StrokeKind::Middle)));
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c + vec2(0.0, 2.6), vec2(11.0, 4.6)), 1.2, s, StrokeKind::Middle)));
}
pub fn icon_cloud(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    let pts: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 24.0);
            c + vec2(-5.5 * a.cos(), 2.5 - 5.0 * a.sin())
        })
        .collect();
    out.push(Shape::line(pts, s));
    out.push(Shape::line_segment([c + vec2(-5.5, 2.5), c + vec2(5.5, 2.5)], s));
}
pub fn icon_shield(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let p = |x: f32, y: f32| c + vec2(x, y);
    out.push(Shape::closed_line(vec![p(0.0, -6.0), p(5.0, -4.0), p(5.0, 0.5), p(0.0, 6.0), p(-5.0, 0.5), p(-5.0, -4.0)], Stroke::new(1.1, col)));
}
pub fn icon_check(out: &mut Vec<Shape>, c: Pos2, col: Color32, w: f32) {
    out.push(Shape::line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.2, 2.8), c + vec2(4.0, -3.0)], Stroke::new(w, col)));
}
pub fn ring(out: &mut Vec<Shape>, c: Pos2, r: f32, frac: f32, col: Color32, track: Color32, w: f32) {
    out.push(Shape::circle_stroke(c, r, Stroke::new(w, track)));
    let n = 96;
    let pts: Vec<Pos2> = (0..=((n as f32 * frac) as usize).max(1))
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (i as f32 / n as f32).min(frac);
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    out.push(Shape::line(pts, Stroke::new(w, col)));
}

pub fn icon_pulse(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let p = |x: f32, y: f32| c + vec2(x, y);
    out.push(Shape::line(vec![p(-6.0, 0.0), p(-3.0, 0.0), p(-1.5, -4.5), p(1.5, 4.5), p(3.0, 0.0), p(6.0, 0.0)], Stroke::new(1.2, col)));
}
pub fn icon_chev_left(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    out.push(Shape::line(vec![c + vec2(2.0, -4.5), c + vec2(-2.5, 0.0), c + vec2(2.0, 4.5)], Stroke::new(1.3, col)));
}
pub fn icon_chev_right(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    out.push(Shape::line(vec![c + vec2(-1.5, -3.5), c + vec2(2.0, 0.0), c + vec2(-1.5, 3.5)], Stroke::new(1.2, col)));
}
/// A 14 px grid icon (the session's Batch tab and the Batch pane title).
pub fn icon_grid_s(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    for (dx, dy) in [(-2.8, -2.8), (2.8, -2.8), (-2.8, 2.8), (2.8, 2.8)] {
        out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c + vec2(dx, dy), vec2(4.0, 4.0)), 1.0, Stroke::new(1.1, col), StrokeKind::Middle)));
    }
}
