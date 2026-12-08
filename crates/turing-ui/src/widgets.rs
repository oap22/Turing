//! Small drawn pieces: sparkline, ring, bounds recorders, styled text lines.

use crate::panes::Line;
use crate::theme::{MONO, c, ca};
use gpui::{
    Bounds, FontWeight, IntoElement, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, StrokeOptions, StyledText, TextRun, canvas,
    point, prelude::*, px,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

pub type BoundsMap<K> = Rc<RefCell<HashMap<K, Bounds<Pixels>>>>;

/// An invisible canvas filling its parent that records the parent's bounds under `key`
/// during prepaint (so the next frame, and input handlers, can read them).
pub fn rec<K: Hash + Eq + 'static>(map: &BoundsMap<K>, key: K) -> impl IntoElement {
    let map = map.clone();
    canvas(
        move |b, _, _| {
            map.borrow_mut().insert(key, b);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A stroke for dense data lines (charts, sparklines): round ends, bevel joins. A round
/// join builds an arc at every point; at about a pixel apart it cannot be seen, and it
/// made a 1000-point line about 2.5x as costly to build (and more to rasterize).
pub fn stroke_line(w: f32) -> PathBuilder {
    let mut pb = PathBuilder::stroke(px(w));
    pb.style = PathStyle::Stroke(StrokeOptions { line_width: w, line_cap: LineCap::Round, line_join: LineJoin::Bevel, ..Default::default() });
    pb
}

pub fn stroke_round(w: f32) -> PathBuilder {
    let mut pb = PathBuilder::stroke(px(w));
    pb.style = PathStyle::Stroke(StrokeOptions { line_width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() });
    pb
}

/// The mockup's `spark()`: min..max normalised polyline with a 12 % fill under it.
pub fn sparkline(data: Vec<f32>, color: u32, stroke: f32) -> gpui::Canvas<()> {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            if data.len() < 2 {
                return;
            }
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let mn = data.iter().copied().fold(f32::MAX, f32::min);
            let mx = data.iter().copied().fold(f32::MIN, f32::max);
            let r = if mx - mn > 0.0 { mx - mn } else { 1.0 };
            let pts: Vec<_> = data
                .iter()
                .enumerate()
                .map(|(i, &v)| point(px(x0 + i as f32 / (data.len() - 1) as f32 * w), px(y0 + h - 2.0 - (v - mn) / r * (h - 4.0))))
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
            let mut line = stroke_line(stroke);
            line.move_to(pts[0]);
            for p in &pts[1..] {
                line.line_to(*p);
            }
            if let Ok(p) = line.build() {
                window.paint_path(p, c(color));
            }
        },
    )
}

/// The Health hero ring: 104 px, track in `line`, value arc with round caps.
pub fn ring(frac: f32, col: u32, track: u32, d: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let s = d / 112.0;
            let cx0 = f32::from(b.origin.x) + d / 2.0;
            let cy0 = f32::from(b.origin.y) + d / 2.0;
            let r = 49.0 * s;
            let sw = 7.0 * s;
            let at = |a: f32| point(px(cx0 + r * a.sin()), px(cy0 - r * a.cos()));
            let mut t = PathBuilder::stroke(px(sw));
            t.move_to(at(0.0));
            t.arc_to(point(px(r), px(r)), px(0.), false, true, at(std::f32::consts::PI));
            t.arc_to(point(px(r), px(r)), px(0.), false, true, at(0.0));
            if let Ok(p) = t.build() {
                window.paint_path(p, c(track));
            }
            let frac = frac.clamp(0.001, 0.999);
            let end = frac * std::f32::consts::TAU;
            let mut a = stroke_round(sw);
            a.move_to(at(0.0));
            a.arc_to(point(px(r), px(r)), px(0.), end > std::f32::consts::PI, true, at(end));
            if let Ok(p) = a.build() {
                window.paint_path(p, c(col));
            }
        },
    )
    .size(px(d))
}

/// One line of coloured monospace text as a single shaped run list.
pub fn styled_line(line: &Line, size: f32) -> StyledText {
    let mut s = String::new();
    let mut runs = vec![];
    let font = gpui::Font { family: MONO.into(), weight: FontWeight::NORMAL, ..gpui::font(MONO) };
    for sg in line {
        if sg.text.is_empty() {
            continue;
        }
        s.push_str(&sg.text);
        runs.push(TextRun {
            len: sg.text.len(),
            font: font.clone(),
            color: c(sg.col),
            background_color: sg.bg.map(c),
            underline: None,
            strikethrough: None,
        });
    }
    if s.is_empty() {
        s.push(' ');
        runs.push(TextRun { len: 1, font, color: c(0), background_color: None, underline: None, strikethrough: None });
    }
    let _ = size;
    StyledText::new(s).with_runs(runs)
}

/// The mockup's `.sp` spinner: a 10 px ring with a gap, one turn every 0.8 s (drawn as an arc;
/// GPUI has no rotate on divs, so the arc itself is rotated).
pub fn spinner(t: f32, color: u32, d: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (cx0, cy0) = (f32::from(b.origin.x) + d / 2., f32::from(b.origin.y) + d / 2.);
            let r = d / 2. - 0.75;
            let a0 = if crate::motion::reduced() { 0.0 } else { t / 0.8 * std::f32::consts::TAU };
            let mut pb = stroke_round(1.5);
            for i in 0..=24 {
                let a = a0 + i as f32 / 24. * std::f32::consts::TAU * 0.75;
                let p = point(px(cx0 + a.cos() * r), px(cy0 + a.sin() * r));
                if i == 0 { pb.move_to(p) } else { pb.line_to(p) }
            }
            if let Ok(p) = pb.build() {
                window.paint_path(p, c(color));
            }
        },
    )
    .size(px(d))
    .flex_none()
}

/// The mockup's drawn check (`M20 6 9 17l-5-5`, dashoffset 24 -> 0): `frac` of the stroke shown.
pub fn check_draw(frac: f32, color: u32, d: f32) -> impl IntoElement {
    let frac = if crate::motion::reduced() { 1.0 } else { frac };
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let s = d / 24.;
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            // path in drawing order: (4,12) -> (9,17) -> (20,6), length ≈ 7.07 + 15.56
            let pts = [(4f32, 12f32), (9., 17.), (20., 6.)];
            let segs = [7.07f32, 15.56];
            let mut left = frac.clamp(0., 1.) * (segs[0] + segs[1]);
            let mut pb = stroke_round(1.5 * s.max(0.6));
            pb.move_to(point(px(x0 + pts[0].0 * s), px(y0 + pts[0].1 * s)));
            for i in 0..2 {
                if left <= 0. {
                    break;
                }
                let f = (left / segs[i]).min(1.);
                let (a, b2) = (pts[i], pts[i + 1]);
                pb.line_to(point(px(x0 + (a.0 + (b2.0 - a.0) * f) * s), px(y0 + (a.1 + (b2.1 - a.1) * f) * s)));
                left -= segs[i];
            }
            if frac > 0.01 {
                if let Ok(p) = pb.build() {
                    window.paint_path(p, c(color));
                }
            }
        },
    )
    .size(px(d))
    .flex_none()
}
