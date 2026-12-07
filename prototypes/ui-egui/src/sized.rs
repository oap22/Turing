//! PANES.md: size classes and the per-pane layouts at S and L (M is the mockup,
//! in `kinds.rs`, except Batch, which PANES.md redesigns at every size).
//!
//! Classes come from the body size with a 24 px dead band (§1.2):
//! S: w < 360 or h < 220; L: w ≥ 900 and h ≥ 520; M otherwise.
//! Tiny (under 200 × 120) shows only the icon, the title and one key number (§1.4).

use crate::chart::{self, Series};
use crate::kinds::{self};
use crate::model::{Machine, RunRow};
use crate::theme::*;
use egui::epaint::RectShape;
use egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

pub const S: u8 = 0;
pub const M: u8 = 1;
pub const L: u8 = 2;
/// shown class for a pane under 200 × 120
pub const TINY: u8 = 3;

/// The size class for a body of `w` × `h`, given the previous class (dead band 24 px).
pub fn class_of(prev: Option<u8>, w: f32, h: f32) -> u8 {
    let raw = |w: f32, h: f32| {
        if w < 360.0 || h < 220.0 {
            S
        } else if w >= 900.0 && h >= 520.0 {
            L
        } else {
            M
        }
    };
    let Some(p) = prev else { return raw(w, h) };
    const D: f32 = 24.0;
    match p {
        // leave S only when clearly past the line
        S => {
            if w >= 360.0 + D && h >= 220.0 + D {
                raw(w, h).max(M)
            } else {
                S
            }
        }
        L => {
            if w < 900.0 - D || h < 520.0 - D {
                if w < 360.0 || h < 220.0 { S } else { M }
            } else {
                L
            }
        }
        _ => {
            if w < 360.0 - D || h < 220.0 - D {
                S
            } else if w >= 900.0 + D && h >= 520.0 + D {
                L
            } else {
                M
            }
        }
    }
}
pub fn tiny(w: f32, h: f32) -> bool {
    w < 200.0 || h < 120.0
}
pub fn name(c: u8) -> &'static str {
    ["S", "M", "L"][c as usize]
}

/// Tiny: one key number, centred (the title bar already shows the icon and title).
pub fn tiny_body(out: &mut Vec<Shape>, p: &Painter, body: Rect, key: &str, sub: &str) {
    if body.height() < 18.0 {
        return;
    }
    let c = body.center();
    let g = p.layout_no_wrap(key.to_string(), mono(if body.height() > 50.0 { 20.0 } else { 13.0 }), FG());
    let gs = g.size();
    let show_sub = body.height() > 56.0 && !sub.is_empty();
    let y = if show_sub { c.y - 8.0 } else { c.y };
    out.push(Shape::galley(pos2(c.x - gs.x / 2.0, y - gs.y / 2.0), g, FG()));
    if show_sub {
        let sg = txt_clip(p, sub, f(11.0), MUTE(), body.width() - 12.0, 1, None);
        let sw = sg.size().x;
        out.push(Shape::galley(pos2(c.x - sw / 2.0, y + gs.y / 2.0 + 2.0), sg, MUTE()));
    }
}

/// The centred mute empty state (PAN-21) with an optional action label; returns the action rect.
pub fn empty(out: &mut Vec<Shape>, p: &Painter, body: Rect, text: &str, action: Option<&str>, hover: Option<Pos2>) -> Option<Rect> {
    let c = body.center();
    match action {
        None => {
            txt(out, p, c, Align2::CENTER_CENTER, text, f(13.0), MUTE());
            None
        }
        Some(a) => {
            txt(out, p, c - vec2(0.0, 16.0), Align2::CENTER_CENTER, text, f(13.0), MUTE());
            // a trailing " ▾" is drawn as a chevron (the UI font has no U+25BE)
            let (label, chev) = match a.strip_suffix(" ▾") {
                Some(l) => (l, true),
                None => (a, false),
            };
            let g = p.layout_no_wrap(label.to_string(), fm(12.0), FG());
            let extra = if chev { 14.0 } else { 0.0 };
            let r = Rect::from_center_size(c + vec2(0.0, 14.0), g.size() + vec2(20.0 + extra, 10.0));
            let hv = hover.is_some_and(|q| r.contains(q));
            out.push(Shape::Rect(RectShape::new(r, 7.0, if hv { h(8.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
            let gx = r.left() + 10.0;
            let gs = g.size();
            out.push(Shape::galley(pos2(gx, r.center().y - gs.y / 2.0), g, FG()));
            if chev {
                icon_chev(out, pos2(gx + gs.x + 9.0, r.center().y), MUTE());
            }
            Some(r)
        }
    }
}

// ---------------- Health ----------------
/// S: the ring plus one line per other metric (name and value). No sparklines or jobs.
pub fn health_s(out: &mut Vec<Shape>, p: &Painter, body: Rect, m: &Machine) {
    let inner = body.shrink2(vec2(12.0, 8.0));
    let h0 = &m.m[0];
    let d = (inner.height() - 8.0).min(inner.width() * 0.42).clamp(40.0, 96.0);
    let c = pos2(inner.left() + d / 2.0, inner.center().y);
    let hf = (h0.v / h0.max).min(1.0);
    ring(out, c, d / 2.0 - 4.0, hf, lvl(hf, h0.name), LINE(), (d / 15.0).clamp(4.0, 7.0));
    let num = format!("{}{}", h0.v, if h0.unit == "%" { "%" } else { "" });
    txt(out, p, c - vec2(0.0, 5.0), Align2::CENTER_CENTER, &num, mono((d / 4.2).clamp(12.0, 20.0)), FG());
    txt(out, p, c + vec2(0.0, d / 5.0), Align2::CENTER_CENTER, h0.name, f(10.5), MUTE());
    let x0 = inner.left() + d + 12.0;
    let n = m.m.len() - 1;
    let lh = 20.0;
    let mut y = inner.center().y - n as f32 * lh / 2.0;
    for x in &m.m[1..] {
        let cy = y + lh / 2.0;
        let fr = (x.v / x.max).min(1.0);
        let lw = (inner.right() - x0 - 60.0).max(10.0);
        let g = txt_clip(p, x.name, f(12.0), FG(), lw, 1, None);
        let gh = g.size().y;
        out.push(Shape::galley(pos2(x0, cy - gh / 2.0), g, FG()));
        txt(out, p, pos2(inner.right(), cy), Align2::RIGHT_CENTER, &format!("{}{}", x.v, x.unit.chars().next().filter(|_| x.unit == "%").map(|_| "%").unwrap_or(" ")), mono(12.0), lvl(fr, x.name));
        y += lh;
    }
}

/// L: a bigger ring, wide sparklines with their 30-point min/max labelled, top jobs with a
/// memory column, and a footer with disk and uptime.
pub fn health_l(out: &mut Vec<Shape>, p: &Painter, body: Rect, m: &Machine) {
    let inner = Rect::from_min_max(pos2(body.left() + 20.0, body.top() + 10.0), pos2(body.right() - 20.0, body.bottom() - 34.0));
    let h0 = &m.m[0];
    let jobs_h = 44.0 + m.procs.len().min(8) as f32 * 28.0;
    let top_h = (inner.height() - jobs_h - 20.0).max(160.0);
    let d = (top_h - 40.0).clamp(150.0, 280.0).min(inner.width() * 0.3);
    let c = pos2(inner.left() + d / 2.0, inner.top() + top_h / 2.0);
    let hf = (h0.v / h0.max).min(1.0);
    ring(out, c, d / 2.0 - 6.0, hf, lvl(hf, h0.name), LINE(), 10.0);
    let num = p.layout_no_wrap(format!("{}", h0.v), mono(38.0), FG());
    let unit = p.layout_no_wrap(h0.unit.to_string(), mono(15.0), MUTE());
    let tw = num.size().x + 2.0 + unit.size().x;
    let (nw, nh, uh) = (num.size().x, num.size().y, unit.size().y);
    let ny = c.y - 12.0 - nh / 2.0;
    out.push(Shape::galley(pos2(c.x - tw / 2.0, ny), num, FG()));
    out.push(Shape::galley(pos2(c.x - tw / 2.0 + nw + 2.0, ny + nh - uh - 5.0), unit, MUTE()));
    txt(out, p, c + vec2(0.0, 20.0), Align2::CENTER_CENTER, h0.name, f(13.0), MUTE());
    txt(out, p, c + vec2(0.0, 38.0), Align2::CENTER_CENTER, &m.detail(0), f(11.5), MUTE());
    // metric rows with wide sparklines
    let rx = inner.left() + d + 32.0;
    let rw = inner.right() - rx;
    let n = m.m.len();
    let rh = ((top_h - (n - 1) as f32 * 10.0) / n as f32).clamp(40.0, 120.0);
    let mut y = inner.top() + (top_h - (rh * n as f32 + (n - 1) as f32 * 10.0)) / 2.0;
    for (i, x) in m.m.iter().enumerate() {
        let fr = (x.v / x.max).min(1.0);
        let lw = 190.0f32.min(rw * 0.3);
        out.push(Shape::galley(pos2(rx, y + 2.0), txt_clip(p, x.name, fm(13.0), FG(), lw, 1, None), FG()));
        out.push(Shape::galley(pos2(rx, y + 20.0), txt_clip(p, &m.detail(i), f(11.5), MUTE(), lw, 1, None), MUTE()));
        let vx = inner.right();
        let vr = txt(out, p, pos2(vx - 24.0, y + 12.0), Align2::RIGHT_CENTER, &format!("{}", x.v), mono(17.0), FG());
        txt(out, p, pos2(vr.right() + 2.0, vr.bottom() - 2.0), Align2::LEFT_BOTTOM, x.unit, mono(11.0), MUTE());
        let sx0 = rx + lw + 16.0;
        let sx1 = vx - 110.0;
        if sx1 - sx0 > 60.0 {
            let v: Vec<f32> = x.hist.iter().copied().collect();
            let sr = Rect::from_min_max(pos2(sx0, y + 2.0), pos2(sx1, y + rh - 14.0));
            spark_shapes(out, sr, &v, C3(), 0.12);
            let (mn, mx) = v.iter().fold((f32::MAX, f32::MIN), |a, &b| (a.0.min(b), a.1.max(b)));
            txt(out, p, pos2(sx1 + 6.0, sr.top()), Align2::LEFT_TOP, &format!("max {mx}"), mono(10.0), MUTE());
            txt(out, p, pos2(sx1 + 6.0, sr.bottom()), Align2::LEFT_BOTTOM, &format!("min {mn}"), mono(10.0), MUTE());
        }
        let my = y + rh - 6.0;
        let mr = Rect::from_min_max(pos2(rx, my), pos2(vx, my + 3.0));
        fill_rect(out, mr, 2.0, h(6.0));
        fill_rect(out, Rect::from_min_size(mr.min, vec2(mr.width() * fr, 3.0)), 2.0, lvl(fr, x.name));
        y += rh + 10.0;
    }
    // top jobs, up to 8 rows, with a memory column
    let mut y = inner.top() + top_h + 20.0;
    let title = format!("TOP JOBS · SHARE OF {}", if h0.name.contains("CPU") { "CPU" } else { "GPU" });
    let tr = txt(out, p, pos2(inner.left(), y + 8.0), Align2::LEFT_CENTER, &title, fm(11.0), MUTE());
    out.push(Shape::line_segment([pos2(tr.right() + 10.0, y + 8.0), pos2(inner.right(), y + 8.0)], Stroke::new(1.0, LINE())));
    y += 22.0;
    let w = inner.width();
    let cols = [0.0, 0.30, 0.58, 0.80, 0.92];
    for (j, hd) in ["Job", "Where", "Share", "Memory", ""].iter().enumerate() {
        if !hd.is_empty() {
            txt(out, p, pos2(inner.left() + 18.0 * (j == 0) as i32 as f32 + w * cols[j], y + 8.0), Align2::LEFT_CENTER, hd, f(11.0), MUTE());
        }
    }
    y += 18.0;
    for q in m.procs.iter().take(8) {
        let cy = y + 14.0;
        out.push(Shape::circle_filled(pos2(inner.left() + 4.0, cy), 3.5, if q.share > 5.0 { RUN() } else { OK() }));
        let g = txt_clip(p, q.name, mono(12.5), FG(), w * 0.28 - 20.0, 1, None);
        let gh = g.size().y;
        out.push(Shape::galley(pos2(inner.left() + 18.0, cy - gh / 2.0), g, FG()));
        let g = txt_clip(p, q.what, f(12.5), MUTE(), w * 0.27, 1, None);
        let gh = g.size().y;
        out.push(Shape::galley(pos2(inner.left() + w * cols[1], cy - gh / 2.0), g, MUTE()));
        let gr = Rect::from_min_size(pos2(inner.left() + w * cols[2], cy - 2.5), vec2(w * 0.15, 5.0));
        fill_rect(out, gr, 2.5, h(6.0));
        fill_rect(out, Rect::from_min_size(gr.min, vec2(gr.width() * q.share / 100.0, 5.0)), 2.5, C3());
        txt(out, p, pos2(gr.right() + 8.0, cy), Align2::LEFT_CENTER, &format!("{}%", q.share), mono(12.0), MUTE());
        txt(out, p, pos2(inner.left() + w * cols[3], cy), Align2::LEFT_CENTER, q.mem, mono(12.0), MUTE());
        y += 28.0;
    }
    // footer: adds disk and uptime
    let fy = body.bottom() - 10.0 - 8.5;
    out.push(Shape::circle_filled(pos2(body.left() + 20.0 + 3.5, fy), 3.5, OK()));
    txt(out, p, pos2(body.left() + 33.0, fy), Align2::LEFT_CENTER, &format!("Healthy · {} · up {} · disk {}% used", m.jobs, m.up, m.disk.round()), f(12.0), MUTE());
    txt(out, p, pos2(body.right() - 16.0, fy), Align2::RIGHT_CENTER, &format!("{} · {}", h0.name, m.detail(0)), mono(11.5), MUTE());
}

// ---------------- Runs ----------------
/// S: dot, name, value.
pub fn runs_s(out: &mut Vec<Shape>, p: &Painter, body: Rect, rows: &[RunRow], sel: (usize, usize), hover: Option<usize>, scroll: f32) {
    for (i, r) in rows.iter().enumerate() {
        let rr = kinds::run_row_rect(body, i, scroll);
        if rr.bottom() < body.top() || rr.top() > body.bottom() {
            continue;
        }
        if r.arm == Some(sel.0) && r.seed == sel.1 {
            fill_rect(out, rr, 7.0, h(11.0));
        } else if hover == Some(i) {
            fill_rect(out, rr, 7.0, h(6.0));
        }
        let cy = rr.center().y;
        out.push(Shape::circle_filled(pos2(rr.left() + 12.0, cy), 3.5, if r.running { RUN() } else { OK() }));
        let vr = txt(out, p, pos2(rr.right() - 8.0, cy), Align2::RIGHT_CENTER, &format!("{:.3}", r.v), mono(12.0), MUTE());
        let g = txt_clip(p, &r.name, f(13.0), FG(), (vr.left() - 8.0 - (rr.left() + 24.0)).max(1.0), 1, None);
        let gh = g.size().y;
        out.push(Shape::galley(pos2(rr.left() + 24.0, cy - gh / 2.0), g, FG()));
    }
}

/// The rows the L table shows, in order: Some(row index) or None for an arm header.
pub struct RunsL {
    pub items: Vec<Option<usize>>,
}
pub const L_ROW: f32 = 30.0;
pub const L_HEAD: f32 = 30.0;
/// Sort key: 0 = default (arm, seed), 1 name, 2 step, 3 value, 4 Δ, 5 ETA; bool = descending.
pub fn runs_l_items(rows: &[RunRow], s: &Series, sort: (u8, bool)) -> RunsL {
    let mut groups: Vec<(Option<usize>, Vec<usize>)> = vec![];
    for (i, r) in rows.iter().enumerate() {
        match groups.iter_mut().find(|g| g.0 == r.arm) {
            Some(g) => g.1.push(i),
            None => groups.push((r.arm, vec![i])),
        }
    }
    let delta = |r: &RunRow| r.arm.map(|a| s.score(a, r.seed) - s.score(0, r.seed)).unwrap_or(0.0);
    let mut items = vec![];
    for (arm, mut idx) in groups {
        if sort.0 != 0 {
            idx.sort_by(|&a, &b| {
                let (ra, rb) = (&rows[a], &rows[b]);
                let o = match sort.0 {
                    1 => ra.name.cmp(&rb.name),
                    2 => ra.p.partial_cmp(&rb.p).unwrap(),
                    3 => ra.v.partial_cmp(&rb.v).unwrap(),
                    4 => delta(ra).partial_cmp(&delta(rb)).unwrap(),
                    _ => ra.p.partial_cmp(&rb.p).unwrap().reverse(),
                };
                if sort.1 { o.reverse() } else { o }
            });
        }
        if arm.is_some() {
            items.push(None);
        }
        items.extend(idx.into_iter().map(Some));
    }
    RunsL { items }
}
pub fn runs_l_y(items: &RunsL, k: usize) -> f32 {
    items.items[..k].iter().map(|x| if x.is_some() { L_ROW } else { L_HEAD }).sum()
}

const LCOLS: [(&str, f32); 9] = [("", 0.0), ("Run", 0.03), ("Arm", 0.20), ("Seed", 0.31), ("Step", 0.38), ("Progress", 0.50), ("Value", 0.64), ("Δ vs control", 0.74), ("ETA", 0.90)];
/// Header cells that sort (column index → sort key).
pub fn runs_l_header_hits(body: Rect) -> Vec<(Rect, u8)> {
    let w = body.width() - 24.0;
    let x0 = body.left() + 12.0;
    let keys = [0u8, 1, 0, 0, 2, 2, 3, 4, 5];
    (1..9).filter(|&j| keys[j] != 0).map(|j| {
        let a = x0 + w * LCOLS[j].1;
        let b = if j + 1 < 9 { x0 + w * LCOLS[j + 1].1 } else { x0 + w };
        (Rect::from_min_max(pos2(a - 4.0, body.top() + 2.0), pos2(b - 4.0, body.top() + 26.0)), keys[j])
    }).collect()
}

/// L: a table grouped by arm, with a header row per arm showing its mean.
#[allow(clippy::too_many_arguments)]
pub fn runs_l(out: &mut Vec<Shape>, p: &Painter, body: Rect, rows: &[RunRow], s: &Series, items: &RunsL, sel: (usize, usize), hover: Option<usize>, scroll: f32, sort: (u8, bool), hover_pos: Option<Pos2>) {
    let w = body.width() - 24.0;
    let x0 = body.left() + 12.0;
    let col = |j: usize| x0 + w * LCOLS[j].1;
    // header
    let hy = body.top() + 14.0;
    for (r, k) in runs_l_header_hits(body) {
        if hover_pos.is_some_and(|q| r.contains(q)) {
            fill_rect(out, r, 6.0, h(6.0));
        }
        let _ = k;
    }
    let keys = [0u8, 1, 0, 0, 2, 2, 3, 4, 5];
    for j in 1..9 {
        let on = sort.0 != 0 && keys[j] == sort.0 && (j != 5 || sort.0 != 2);
        let lab = if on { format!("{} {}", LCOLS[j].0, if sort.1 { "↓" } else { "↑" }) } else { LCOLS[j].0.to_string() };
        txt(out, p, pos2(col(j), hy), Align2::LEFT_CENTER, &lab, fm(11.0), if on { FG() } else { MUTE() });
    }
    out.push(Shape::line_segment([pos2(x0, body.top() + 28.0), pos2(x0 + w, body.top() + 28.0)], Stroke::new(1.0, LINE())));
    let list = Rect::from_min_max(pos2(body.left(), body.top() + 30.0), body.max);
    let mut y = list.top() + 2.0 - scroll;
    let n = chart::N as f32;
    for it in &items.items {
        let hh = if it.is_some() { L_ROW } else { L_HEAD };
        let rr = Rect::from_min_size(pos2(x0 - 6.0, y), vec2(w + 12.0, hh));
        y += hh;
        if rr.bottom() < list.top() || rr.top() > list.bottom() {
            continue;
        }
        let cy = rr.center().y;
        match it {
            None => {
                // arm header: the next row's arm, with its mean
                continue;
            }
            Some(i) => {
                let r = &rows[*i];
                if r.arm == Some(sel.0) && r.seed == sel.1 {
                    fill_rect(out, rr, 7.0, h(11.0));
                } else if hover == Some(*i) {
                    fill_rect(out, rr, 7.0, h(6.0));
                }
                out.push(Shape::circle_filled(pos2(col(0) + 4.0, cy), 3.5, if r.running { RUN() } else { OK() }));
                txt(out, p, pos2(col(1), cy), Align2::LEFT_CENTER, &r.name, f(13.0), FG());
                let (arm_s, seed_s) = match r.arm {
                    Some(a) => (chart::ARMS[a].to_string(), format!("{}", r.seed + 1)),
                    None => ("—".into(), "—".into()),
                };
                txt(out, p, pos2(col(2), cy), Align2::LEFT_CENTER, &arm_s, f(12.5), MUTE());
                txt(out, p, pos2(col(3), cy), Align2::LEFT_CENTER, &seed_s, mono(12.0), MUTE());
                let step = (r.p * 200.0).round();
                txt(out, p, pos2(col(4), cy), Align2::LEFT_CENTER, &format!("{step}k/200k"), mono(12.0), MUTE());
                let pg = Rect::from_min_size(pos2(col(5), cy - 1.5), vec2(w * 0.11, 3.0));
                fill_rect(out, pg, 2.0, h(8.0));
                fill_rect(out, Rect::from_min_size(pg.min, vec2(pg.width() * r.p, 3.0)), 2.0, alpha(FG(), 0.55));
                txt(out, p, pos2(col(6), cy), Align2::LEFT_CENTER, &format!("{:.3}", r.v), mono(12.0), FG());
                if let Some(a) = r.arm {
                    if a == 0 {
                        txt(out, p, pos2(col(7), cy), Align2::LEFT_CENTER, "—", mono(12.0), MUTE());
                    } else {
                        let d = s.score(a, r.seed) - s.score(0, r.seed);
                        txt(out, p, pos2(col(7), cy), Align2::LEFT_CENTER, &chart::f3(d), mono(12.0), if d > 0.0 { OK() } else { MUTE() });
                    }
                }
                let eta = if r.running { format!("{} min", ((1.0 - r.p) * 200.0 * 0.7).round()) } else { "done".into() };
                txt(out, p, pos2(col(8), cy), Align2::LEFT_CENTER, &eta, mono(12.0), MUTE());
            }
        }
    }
    // arm headers (second pass so they know their group)
    let mut y = list.top() + 2.0 - scroll;
    for (k, it) in items.items.iter().enumerate() {
        let hh = if it.is_some() { L_ROW } else { L_HEAD };
        if it.is_none() {
            let rr = Rect::from_min_size(pos2(x0 - 6.0, y), vec2(w + 12.0, hh));
            if rr.bottom() >= list.top() && rr.top() <= list.bottom()
                && let Some(Some(nx)) = items.items.get(k + 1)
                && let Some(a) = rows[*nx].arm
            {
                let mean = (0..chart::SEEDS).map(|i| s.score(a, i)).sum::<f32>() / chart::SEEDS as f32;
                let cy = rr.center().y + 3.0;
                let lr = txt(out, p, pos2(col(1), cy), Align2::LEFT_CENTER, chart::ARMS[a], fm(12.5), FG());
                txt(out, p, pos2(lr.right() + 10.0, cy), Align2::LEFT_CENTER, &format!("mean {mean:.3} · {}k of 200k", (chart::len(a) as f32 / n * 200.0).round()), mono(11.5), MUTE());
                out.push(Shape::line_segment([pos2(x0, rr.bottom() - 1.0), pos2(x0 + w, rr.bottom() - 1.0)], Stroke::new(1.0, alpha(LINE(), 0.6))));
            }
        }
        y += hh;
    }
}

// ---------------- Batch (all sizes, PANES.md §4) ----------------
pub struct BatchOut {
    pub hover_tip: Option<(Pos2, String)>,
    pub first_dot: Option<Pos2>,
}

fn verdict(st: &chart::Stats) -> (&'static str, Color32) {
    match st.out {
        chart::Verdict::Running => ("Running", RUN()),
        chart::Verdict::Better => ("Better", OK()),
        chart::Verdict::NoGain => ("No real gain", MUTE()),
        chart::Verdict::NotSure => ("Not sure yet", MUTE()),
    }
}
fn chip(out: &mut Vec<Shape>, p: &Painter, right_center: Pos2, label: &str, c: Color32) -> Rect {
    let g = p.layout_no_wrap(label.to_string(), fm(12.0), c);
    let r = Rect::from_min_size(pos2(right_center.x - g.size().x - 16.0, right_center.y - 11.0), vec2(g.size().x + 16.0, 22.0));
    out.push(Shape::Rect(RectShape::filled(r, 11.0, alpha(c, 0.14))));
    out.push(Shape::galley(r.center() - g.size() / 2.0, g, c));
    r
}

pub fn batch(out: &mut Vec<Shape>, p: &Painter, body: Rect, s: &Series, cls: u8, hover: Option<Pos2>) -> BatchOut {
    let mut res = BatchOut { hover_tip: None, first_dot: None };
    let stats = [chart::stats(s, 1), chart::stats(s, 2)];
    if cls == S {
        // one line per arm: name, mean Δ, verdict chip
        let c = body.shrink2(vec2(14.0, 8.0));
        let lh = 30.0f32.min(c.height() / 2.0);
        let y0 = c.center().y - lh;
        for (k, st) in stats.iter().enumerate() {
            let cy = y0 + lh * (k as f32 + 0.5);
            txt(out, p, pos2(c.left(), cy), Align2::LEFT_CENTER, chart::ARMS[k + 1], fm(13.0), FG());
            let (vt, vc) = verdict(st);
            let cr = chip(out, p, pos2(c.right(), cy), vt, vc);
            txt(out, p, pos2(cr.left() - 10.0, cy), Align2::RIGHT_CENTER, &chart::f3(st.m), mono(12.0), FG());
        }
        return res;
    }
    let big = cls == L;
    let c = Rect::from_min_max(body.min + vec2(16.0, 10.0), body.max - vec2(16.0, 12.0));
    let label_w = 72.0;
    let right_w = if big { 200.0 } else { 150.0 };
    let x0 = c.left() + label_w + 14.0;
    let x1 = c.right() - right_w - 14.0;
    if x1 - x0 < 40.0 {
        return res;
    }
    // axis from the data, rounded to 0.02 steps, always including 0 and the MDE
    let mut lo = 0.0f32.min(chart::MDE);
    let mut hi = 0.0f32.max(chart::MDE);
    for st in &stats {
        for d in st.d.iter().chain([st.lo, st.hi].iter()) {
            lo = lo.min(*d);
            hi = hi.max(*d);
        }
    }
    let lo = ((lo - 0.005) / 0.02).floor() * 0.02;
    let hi = ((hi + 0.005) / 0.02).ceil() * 0.02;
    let x = |v: f32| x0 + (v - lo) / (hi - lo) * (x1 - x0);
    let cap_s = "Difference from control, each dot one seed. Dashed line: smallest gain worth having.";
    let cap = txt_clip(p, cap_s, f(11.0), MUTE(), c.width(), 2, Some(11.0 * 1.45));
    let cap_h = cap.size().y;
    // L: the seed table under the tracks
    let trh = ((c.height() * 0.3 - 36.0) / 5.0).clamp(22.0, 34.0);
    let table_h = if big { 26.0 + 5.0 * trh + 10.0 } else { 0.0 };
    let axis_h = 22.0;
    let avail = c.height() - axis_h - cap_h - 12.0 - table_h;
    let gap = if big { 24.0 } else { 14.0 };
    // rows share the body height (grid lines run through them), so the pane is filled
    let row_h = ((avail - gap) / 2.0).max(30.0 + 22.0);
    let track_h = (row_h - 22.0).clamp(30.0, 56.0);
    let kk = (track_h - 30.0) / 26.0; // 0 at the mockup's size, 1 at the biggest
    let dot = 7.0 + 5.0 * kk;
    let used = axis_h + 2.0 * row_h + gap + table_h + 12.0 + cap_h;
    let mut y = c.top() + ((c.height() - used) / 2.0).max(0.0);
    // axis labels at the top, with a faint grid line through every row at each tick
    let grid_top = y + axis_h;
    let grid_bot = grid_top + 2.0 * row_h + gap;
    let ticks: Vec<f32> = {
        let span = hi - lo;
        let st = if span > 0.16 { 0.04 } else { 0.02 };
        let mut v = vec![];
        let mut t = (lo / st).ceil() * st;
        while t <= hi + 1e-4 {
            v.push(t);
            t += st;
        }
        v
    };
    for (i, t) in ticks.iter().enumerate() {
        let l = if *t > 0.0005 { format!("+{t:.2}") } else if *t < -0.0005 { format!("{t:.2}") } else { "0.00".into() };
        let a = if i == 0 && (x(*t) - x0) < 12.0 {
            Align2::LEFT_CENTER
        } else if i == ticks.len() - 1 && (x1 - x(*t)) < 12.0 {
            Align2::RIGHT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        txt(out, p, pos2(x(*t), y + 8.0), a, &l, mono(11.0), MUTE());
        out.push(Shape::line_segment([pos2(x(*t), grid_top), pos2(x(*t), grid_bot)], Stroke::new(1.0, alpha(LINE(), 0.45))));
    }
    y = grid_top;
    let c2 = ARM_COL()[1];
    for (k, st) in stats.iter().enumerate() {
        let arm = k + 1;
        let ty = y + (row_h - track_h) / 2.0;
        let cy = ty + track_h / 2.0;
        txt(out, p, pos2(c.left(), cy), Align2::LEFT_CENTER, chart::ARMS[arm], fm(13.0), FG());
        out.push(Shape::Rect(RectShape::filled(Rect::from_min_max(pos2(x0, ty), pos2(x1, ty + track_h)), 6.0, h(3.0))));
        out.push(Shape::line_segment([pos2(x(0.0), ty), pos2(x(0.0), ty + track_h)], Stroke::new(1.0, LINE())));
        out.extend(Shape::dashed_line(&[pos2(x(chart::MDE), ty), pos2(x(chart::MDE), ty + track_h)], Stroke::new(1.0, c2), 3.0, 3.0));
        let ci_h = 6.0 + 4.0 * kk;
        out.push(Shape::Rect(RectShape::filled(Rect::from_min_max(pos2(x(st.lo), cy - ci_h / 2.0), pos2(x(st.hi), cy + ci_h / 2.0)), 3.0, alpha(FG(), 0.16))));
        for (si, d) in st.d.iter().enumerate() {
            let dp = pos2(x(*d), cy);
            if big && res.first_dot.is_none() {
                res.first_dot = Some(dp);
            }
            out.push(Shape::circle_filled(dp, dot / 2.0, alpha(c2, 0.85)));
            if big && hover.is_some_and(|q| q.distance(dp) < dot / 2.0 + 3.0) {
                out.push(Shape::circle_stroke(dp, dot / 2.0 + 2.0, Stroke::new(1.5, FG())));
                res.hover_tip = Some((dp, format!("seed {} · {}", si + 1, chart::f3(*d))));
            }
        }
        out.push(Shape::Rect(RectShape::filled(Rect::from_center_size(pos2(x(st.m), cy), vec2(3.0, 16.0 + 10.0 * kk)), 2.0, FG())));
        // verdict chip with its numbers under it
        let (vt, vc) = verdict(st);
        let chip_r = chip(out, p, pos2(c.right(), cy - 9.0), vt, vc);
        txt(out, p, pos2(c.right(), chip_r.bottom() + 9.0), Align2::RIGHT_CENTER, &format!("{}  [{}, {}]", chart::f3(st.m), chart::f3(st.lo), chart::f3(st.hi)), mono(11.0), MUTE());
        if big && st.out == chart::Verdict::Running {
            // progress and ETA next to the verdict
            let pf = chart::len(arm) as f32 / chart::N as f32;
            let pr = Rect::from_min_size(pos2(chip_r.left() - 86.0, chip_r.center().y - 1.5), vec2(70.0, 3.0));
            fill_rect(out, pr, 2.0, h(8.0));
            fill_rect(out, Rect::from_min_size(pr.min, vec2(70.0 * pf, 3.0)), 2.0, RUN());
            txt(out, p, pos2(pr.center().x, pr.top() - 3.0), Align2::CENTER_BOTTOM, &format!("{} min left", ((1.0 - pf) * 200.0 * 0.7).round()), mono(10.0), MUTE());
        }
        y += row_h + gap;
    }
    y = grid_bot + 10.0;
    if big {
        // seed table: seed, control score, then each arm's score and Δ (best and worst Δ tinted)
        let tx = x0;
        let cw = ((c.right() - tx) / 6.0).min(130.0);
        let heads = ["Seed", "control", "carry2x", "Δ", "carry4x", "Δ"];
        let fs = if trh > 28.0 { 13.0 } else { 12.0 };
        for (j, hd) in heads.iter().enumerate() {
            txt(out, p, pos2(tx + j as f32 * cw, y + 8.0), Align2::LEFT_CENTER, hd, fm(fs - 1.0), MUTE());
        }
        out.push(Shape::line_segment([pos2(tx, y + 20.0), pos2(tx + 6.0 * cw, y + 20.0)], Stroke::new(1.0, LINE())));
        let all_d: Vec<f32> = stats.iter().flat_map(|s| s.d.iter().copied()).collect();
        let best = all_d.iter().cloned().fold(f32::MIN, f32::max);
        let worst = all_d.iter().cloned().fold(f32::MAX, f32::min);
        for seed in 0..chart::SEEDS {
            let cy = y + 26.0 + seed as f32 * trh + trh / 2.0;
            txt(out, p, pos2(tx, cy), Align2::LEFT_CENTER, &format!("{}", seed + 1), mono(fs), MUTE());
            txt(out, p, pos2(tx + cw, cy), Align2::LEFT_CENTER, &format!("{:.3}", s.score(0, seed)), mono(fs), FG());
            for (k, st) in stats.iter().enumerate() {
                let d = st.d[seed];
                txt(out, p, pos2(tx + (2 + 2 * k) as f32 * cw, cy), Align2::LEFT_CENTER, &format!("{:.3}", s.score(k + 1, seed)), mono(fs), FG());
                let tint = if d == best { Some(OK()) } else if d == worst { Some(BAD()) } else { None };
                let r = txt(out, p, pos2(tx + (3 + 2 * k) as f32 * cw, cy), Align2::LEFT_CENTER, &chart::f3(d), mono(fs), tint.unwrap_or(MUTE()));
                if let Some(t) = tint {
                    out.push(Shape::Rect(RectShape::filled(r.expand2(vec2(4.0, 1.0)), 4.0, alpha(t, 0.12))));
                }
            }
        }
        y += table_h;
    }
    let _ = y;
    out.push(Shape::galley(pos2(c.left(), c.bottom() - cap_h), cap, MUTE()));
    res
}

// ---------------- State ----------------
/// S: the headline at 15 px; if the run needs Owen, a "Needs you" chip (returns its rect).
pub fn state_s(out: &mut Vec<Shape>, p: &Painter, body: Rect, s: &Series, ask: bool, hover: Option<Pos2>) -> Option<Rect> {
    let c = body.shrink2(vec2(12.0, 8.0));
    let s2 = chart::stats(s, 1);
    let mut job = egui::text::LayoutJob::default();
    let hl = |col| egui::TextFormat { font_id: fm(15.0), color: col, line_height: Some(15.0 * 1.3), ..Default::default() };
    job.append("carry2x is ahead of control by ", 0.0, hl(FG()));
    job.append(&chart::f3(s2.m), 0.0, hl(OK()));
    job.append(".", 0.0, hl(FG()));
    let chip_w = if ask { 86.0 } else { 0.0 };
    // narrow: the chip goes under the headline instead of beside it
    let stack = ask && c.width() < 320.0;
    job.wrap.max_width = (c.width() - if stack { 0.0 } else { chip_w + 8.0 }).max(40.0);
    job.wrap.max_rows = 4;
    let g = p.layout_job(job);
    let gh = g.size().y;
    let total = if stack { gh + 10.0 + 24.0 } else { gh };
    let ty = c.center().y - total / 2.0;
    out.push(Shape::galley(pos2(c.left(), ty), g, FG()));
    if !ask {
        return None;
    }
    let r = if stack {
        Rect::from_min_size(pos2(c.left(), ty + gh + 10.0), vec2(chip_w, 24.0))
    } else {
        Rect::from_min_size(pos2(c.right() - chip_w, c.center().y - 12.0), vec2(chip_w, 24.0))
    };
    let hv = hover.is_some_and(|q| r.contains(q));
    out.push(Shape::Rect(RectShape::filled(r, 12.0, alpha(WAIT(), if hv { 0.28 } else { 0.18 }))));
    txt(out, p, r.center(), Align2::CENTER_CENTER, "Needs you", fm(12.0), WAIT());
    Some(r)
}

/// L: the timeline of the loop's events, under the M layout. Rows share the height.
pub fn state_timeline(out: &mut Vec<Shape>, p: &Painter, r: Rect, ask: bool, answered: Option<bool>) {
    let pct = (chart::len(2) as f32 / chart::N as f32 * 100.0).round();
    let mut ev: Vec<(&str, String, Color32)> = vec![
        ("5h ago", "Batch b02 settled: carry1x, no real gain".into(), MUTE()),
        ("4h ago", "Agent proposed b03: carry2x and carry4x against control".into(), MUTE()),
        ("3h ago", "Gate passed: plan approved by Owen".into(), OK()),
        ("2h ago", "Batch b03 started · 3 arms × 5 seeds on cthulhu".into(), MUTE()),
        ("1h ago", "control and carry2x finished".into(), MUTE()),
        ("1h ago", "carry2x passed control on every seed".into(), OK()),
        ("14m ago", format!("carry4x at {pct}%"), RUN()),
    ];
    if ask {
        ev.push(("2m ago", "Gate reached: batch cap. Waiting on you".into(), WAIT()));
    } else if let Some(y) = answered {
        ev.push(("2m ago", "Gate reached: batch cap".into(), WAIT()));
        ev.push(("now", format!("Owen answered: {}", if y { "Continue" } else { "Stop here" }), OK()));
    }
    let x = r.left();
    let mut y = r.top();
    txt(out, p, pos2(x, y), Align2::LEFT_TOP, "LOOP EVENTS", fm(11.0), MUTE());
    let tr = r.width();
    out.push(Shape::line_segment([pos2(x + 90.0, y + 7.0), pos2(x + tr, y + 7.0)], Stroke::new(1.0, LINE())));
    y += 26.0;
    let n = ev.len();
    let rh = ((r.bottom() - y) / n as f32).clamp(26.0, 52.0);
    for (i, (t, s, c)) in ev.iter().enumerate() {
        let cy = y + rh / 2.0;
        if i + 1 < n {
            out.push(Shape::line_segment([pos2(x + 4.0, cy), pos2(x + 4.0, cy + rh)], Stroke::new(1.0, LINE())));
        }
        out.push(Shape::circle_filled(pos2(x + 4.0, cy), 4.5, *c));
        txt(out, p, pos2(x + 20.0, cy), Align2::LEFT_CENTER, t, mono(12.0), MUTE());
        txt(out, p, pos2(x + 100.0, cy), Align2::LEFT_CENTER, s, f(14.0), FG());
        y += rh;
    }
}

// ---------------- Chart helpers for S and L ----------------
/// The legend row (L): arm dots and names, and the "seeds" toggle. Returns the toggle rect.
pub fn chart_legend(out: &mut Vec<Shape>, p: &Painter, r: Rect, arms: [usize; 2], seeds_on: bool, hover: Option<Pos2>) -> Rect {
    let mut x = r.left();
    for k in 0..2 {
        out.push(Shape::circle_filled(pos2(x + 5.0, r.center().y), 4.0, ARM_COL()[k]));
        let lr = txt(out, p, pos2(x + 14.0, r.center().y), Align2::LEFT_CENTER, chart::ARMS[arms[k]], fm(12.0), FG());
        x = lr.right() + 18.0;
    }
    let g = p.layout_no_wrap("seeds".into(), fm(12.0), FG());
    let tr = Rect::from_min_size(pos2(r.right() - g.size().x - 40.0, r.center().y - 11.0), vec2(g.size().x + 40.0, 22.0));
    let hv = hover.is_some_and(|q| tr.contains(q));
    out.push(Shape::Rect(RectShape::new(tr, 7.0, if seeds_on { h(11.0) } else if hv { h(6.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
    // a tiny check box
    let cb = Rect::from_center_size(pos2(tr.left() + 14.0, tr.center().y), vec2(10.0, 10.0));
    out.push(Shape::Rect(RectShape::new(cb, 2.5, if seeds_on { FG() } else { Color32::TRANSPARENT }, Stroke::new(1.0, MUTE()), StrokeKind::Inside)));
    out.push(Shape::galley(pos2(tr.left() + 26.0, tr.center().y - g.size().y / 2.0), g, if seeds_on { FG() } else { MUTE() }));
    tr
}

/// The readout table under an L chart: at the cursor step (or the end), each arm's mean, min,
/// max across seeds, and Δ.
pub fn chart_table(out: &mut Vec<Shape>, p: &Painter, r: Rect, arms: [usize; 2], vals: [(f32, f32, f32); 2], step: f64) {
    let cw = (r.width() / 6.0).min(120.0);
    let heads = [format!("at {}", chart::fmt_count(step.round())), "mean".into(), "min".into(), "max".into(), "Δ".into()];
    for (j, hd) in heads.iter().enumerate() {
        txt(out, p, pos2(r.left() + j as f32 * cw, r.top() + 8.0), Align2::LEFT_CENTER, hd, if j == 0 { mono(11.0) } else { fm(11.0) }, MUTE());
    }
    out.push(Shape::line_segment([pos2(r.left(), r.top() + 18.0), pos2(r.left() + 5.0 * cw, r.top() + 18.0)], Stroke::new(1.0, LINE())));
    for k in 0..2 {
        let cy = r.top() + 30.0 + k as f32 * 22.0;
        out.push(Shape::circle_filled(pos2(r.left() + 4.0, cy), 3.5, ARM_COL()[k]));
        txt(out, p, pos2(r.left() + 14.0, cy), Align2::LEFT_CENTER, chart::ARMS[arms[k]], fm(12.0), FG());
        let (mn, mx, m) = vals[k];
        if m.is_nan() {
            txt(out, p, pos2(r.left() + cw, cy), Align2::LEFT_CENTER, "not there yet", f(12.0), MUTE());
            continue;
        }
        for (j, v) in [m, mn, mx].iter().enumerate() {
            txt(out, p, pos2(r.left() + (j + 1) as f32 * cw, cy), Align2::LEFT_CENTER, &format!("{v:.3}"), mono(12.0), FG());
        }
        if k == 1 && !vals[0].2.is_nan() {
            let d = m - vals[0].2;
            txt(out, p, pos2(r.left() + 4.0 * cw, cy), Align2::LEFT_CENTER, &chart::f3(d), mono(12.0), if d > 0.0 { OK() } else { MUTE() });
        }
    }
}

/// Thin per-seed lines (L "seeds" toggle).
pub fn seed_lines(out: &mut Vec<Shape>, cols: &[chart::Col], xs: impl Fn(usize) -> f32, ymap: impl Fn(f32) -> f32) {
    for k in 0..2 {
        for seed in 0..chart::SEEDS {
            let pts: Vec<Pos2> = cols.iter().enumerate().filter(|(_, c)| !c.arm[k].2.is_nan()).map(|(i, c)| pos2(xs(i), ymap(c.seeds[k][seed]))).collect();
            if pts.len() >= 2 {
                out.push(Shape::line(pts, Stroke::new(1.0, alpha(ARM_COL()[k], 0.45))));
            }
        }
    }
}

/// The "Pick a run ▾" menu under `anchor`: returns the menu rect and one rect per run.
pub fn pick_menu(out: &mut Vec<Shape>, p: &Painter, anchor: Rect, names: &[String], hover: Option<Pos2>, screen: Rect) -> (Rect, Vec<Rect>) {
    let w = 220.0;
    let rh = 28.0;
    let h = names.len() as f32 * rh + 12.0;
    let mut r = Rect::from_min_size(pos2(anchor.center().x - w / 2.0, anchor.bottom() + 6.0), vec2(w, h));
    if r.bottom() > screen.bottom() - 8.0 {
        r = r.translate(vec2(0.0, anchor.top() - 6.0 - h - r.top()));
    }
    let r = r.translate(vec2(0.0, (screen.top() + 8.0 - r.top()).max(0.0)));
    let mut rows = vec![];
    for (i, n) in names.iter().enumerate() {
        let rr = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 6.0 + i as f32 * rh), vec2(w - 12.0, rh));
        if hover.is_some_and(|q| rr.contains(q)) {
            out.push(Shape::Rect(RectShape::filled(rr, 6.0, self::h(8.0))));
        }
        txt(out, p, pos2(rr.left() + 10.0, rr.center().y), Align2::LEFT_CENTER, n, f(13.0), FG());
        rows.push(rr);
    }
    (r, rows)
}

/// The State S popover: the ask with its explanation and the two buttons.
pub fn ask_pop(out: &mut Vec<Shape>, p: &Painter, chip: Rect, hover: Option<Pos2>, screen: Rect) -> (Rect, Rect, Rect) {
    let w = 320.0;
    let ex = txt_clip(p, "The batch used its cap of 15 runs. Continue starts 5 more seeds of carry4x, about 2 h on cthulhu.", f(12.5), MUTE(), w - 24.0, 3, Some(12.5 * 1.45));
    let hgt = 12.0 + 18.0 + 6.0 + ex.size().y + 10.0 + 26.0 + 12.0;
    let mut r = Rect::from_min_size(pos2(chip.right() - w, chip.bottom() + 6.0), vec2(w, hgt));
    if r.bottom() > screen.bottom() - 8.0 {
        r = r.translate(vec2(0.0, chip.top() - 6.0 - hgt - r.top()));
    }
    let r = r.translate(vec2((screen.left() + 8.0 - r.left()).max(0.0), 0.0));
    let qy = r.top() + 12.0 + 9.0;
    txt(out, p, pos2(r.left() + 12.0, qy), Align2::LEFT_CENTER, "Batch cap reached. Continue?", fm(13.0), FG());
    let ey = qy + 9.0 + 6.0;
    let eh = ex.size().y;
    out.push(Shape::galley(pos2(r.left() + 12.0, ey), ex, MUTE()));
    let by = ey + eh + 10.0;
    let cw = p.layout_no_wrap("Continue".into(), fm(12.0), BG()).size().x + 20.0;
    let sw = p.layout_no_wrap("Stop here".into(), fm(12.0), FG()).size().x + 20.0;
    let cb = Rect::from_min_size(pos2(r.left() + 12.0, by), vec2(cw, 26.0));
    let sb = Rect::from_min_size(pos2(cb.right() + 6.0, by), vec2(sw, 26.0));
    let hc = hover.is_some_and(|q| cb.contains(q));
    let hs = hover.is_some_and(|q| sb.contains(q));
    out.push(Shape::Rect(RectShape::filled(cb, 7.0, if hc { mix(WAIT(), FG(), 0.25) } else { WAIT() })));
    txt(out, p, cb.center(), Align2::CENTER_CENTER, "Continue", fm(12.0), BG());
    out.push(Shape::Rect(RectShape::new(sb, 7.0, if hs { self::h(8.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
    txt(out, p, sb.center(), Align2::CENTER_CENTER, "Stop here", fm(12.0), FG());
    (r, cb, sb)
}
