//! Pane bodies: Health, Runs, Chart, btop, Terminal, State, Batch. Each paints into a
//! `Vec<Shape>` inside the body rect; the caller clips, fades and transforms.

use crate::chart::{self, Series};
use crate::model::{Machine, RunRow};
use crate::theme::*;
use egui::epaint::RectShape;
use egui::text::{CCursor, LayoutJob};
use egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextFormat, pos2, vec2};

// ---------------- Health ----------------
pub fn health(out: &mut Vec<Shape>, p: &Painter, body: Rect, m: &Machine) {
    // .health: inset 0 0 28px, padding 6 14 4; flex column, centred, gap 14
    let inner = Rect::from_min_max(pos2(body.left() + 14.0, body.top() + 6.0), pos2(body.right() - 14.0, body.bottom() - 28.0 - 4.0));
    let narrow = inner.width() <= 330.0; // the mockup's container query
    let rows: Vec<usize> = if narrow { (0..m.m.len()).collect() } else { (1..m.m.len()).collect() };
    let row_h = 33.6;
    let hrow = row_h + 4.0 + 3.0;
    let rows_h = rows.len() as f32 * hrow + (rows.len().saturating_sub(1)) as f32 * 10.0;
    let hx_h = if narrow { rows_h } else { rows_h.max(104.0) };
    let hnow_h = 15.4 + 4.0 + m.procs.len() as f32 * 24.0;
    let total = hx_h + 14.0 + hnow_h;
    let top = inner.top() + ((inner.height() - total) / 2.0);
    let h0 = &m.m[0];
    // hero ring
    let rows_x = if narrow {
        inner.left()
    } else {
        let c = pos2(inner.left() + 52.0, top + hx_h / 2.0);
        let hf = (h0.v / h0.max).min(1.0);
        let k = 104.0 / 112.0;
        ring(out, c, 49.0 * k, hf, lvl(hf, h0.name), LINE(), 7.0 * k);
        let num = p.layout_no_wrap(format!("{}", h0.v), mono(26.0), FG());
        let unit = p.layout_no_wrap(h0.unit.to_string(), mono(12.0), MUTE());
        let tw = num.size().x + 1.0 + unit.size().x;
        let ny = c.y - 9.0 - num.size().y / 2.0;
        let x0 = c.x - tw / 2.0;
        let (nw, nh, uh) = (num.size().x, num.size().y, unit.size().y);
        out.push(Shape::galley(pos2(x0, ny), num, FG()));
        out.push(Shape::galley(pos2(x0 + nw + 1.0, ny + nh - uh - 3.0), unit, MUTE()));
        txt(out, p, pos2(c.x, c.y + 14.0), Align2::CENTER_CENTER, h0.name, f(11.5), MUTE());
        inner.left() + 104.0 + 20.0
    };
    let rw = inner.right() - rows_x;
    let spark_w = (rw - 70.0 - 24.0 - 40.0).clamp(40.0, 96.0);
    let label_w = (rw - spark_w - 70.0 - 24.0).max(0.0);
    let mut y = top + (hx_h - rows_h) / 2.0;
    for &i in &rows {
        let x = &m.m[i];
        let fr = (x.v / x.max).min(1.0);
        let cy = y + row_h / 2.0;
        let b = txt_clip(p, x.name, fm(12.5), FG(), label_w.max(1.0), 1, None);
        out.push(Shape::galley(pos2(rows_x, y), b, FG()));
        let d = txt_clip(p, &m.detail(i), f(11.5), MUTE(), label_w.max(1.0), 1, None);
        out.push(Shape::galley(pos2(rows_x, y + 17.5), d, MUTE()));
        let sp = Rect::from_min_size(pos2(rows_x + label_w + 12.0, cy - 12.0), vec2(spark_w, 24.0));
        let v: Vec<f32> = x.hist.iter().copied().collect();
        spark_shapes(out, sp, &v, C3(), 0.12);
        let unit = p.layout_no_wrap(x.unit.to_string(), mono(11.0), MUTE());
        let uw = unit.size().x;
        let right = inner.right();
        let vr = txt(out, p, pos2(right - uw - 2.0, cy + 7.0), Align2::RIGHT_BOTTOM, &format!("{}", x.v), mono(15.0), FG());
        out.push(Shape::galley(pos2(right - uw, vr.bottom() - unit.size().y - 1.0), unit, MUTE()));
        let my = y + row_h + 4.0;
        let mr = Rect::from_min_max(pos2(rows_x, my), pos2(right, my + 3.0));
        fill_rect(out, mr, 2.0, h(6.0));
        fill_rect(out, Rect::from_min_size(mr.min, vec2(mr.width() * fr, 3.0)), 2.0, lvl(fr, x.name));
        y += hrow + 10.0;
    }
    // top jobs
    let mut y = top + hx_h + 14.0;
    let title = format!("TOP JOBS · SHARE OF {}", if h0.name.contains("CPU") { "CPU" } else { "GPU" });
    let tr = txt(out, p, pos2(inner.left(), y + 7.7), Align2::LEFT_CENTER, &title, fm(11.0), MUTE());
    out.push(Shape::line_segment([pos2(tr.right() + 10.0, y + 7.7), pos2(inner.right(), y + 7.7)], Stroke::new(1.0, LINE())));
    y += 19.4;
    let w = inner.width();
    let fr = if narrow { (w - 8.0 - 40.0 - 20.0).max(0.0) } else { ((w - 8.0 - 56.0 - 40.0 - 40.0) / 2.0).max(0.0) };
    for q in &m.procs {
        let cy = y + 12.0;
        out.push(Shape::circle_filled(pos2(inner.left() + 4.0, cy), 3.5, if q.share > 5.0 { RUN() } else { OK() }));
        let nx = inner.left() + 18.0;
        let n = txt_clip(p, q.name, mono(12.0), FG(), fr.max(1.0), 1, None);
        let nh = n.size().y;
        out.push(Shape::galley(pos2(nx, cy - nh / 2.0), n, FG()));
        if !narrow {
            let wx = nx + fr + 10.0;
            let wg = txt_clip(p, q.what, f(12.0), MUTE(), fr.max(1.0), 1, None);
            let wh = wg.size().y;
            out.push(Shape::galley(pos2(wx, cy - wh / 2.0), wg, MUTE()));
            let gr = Rect::from_min_size(pos2(wx + fr + 10.0, cy - 2.0), vec2(56.0, 4.0));
            fill_rect(out, gr, 2.0, h(6.0));
            fill_rect(out, Rect::from_min_size(gr.min, vec2(56.0 * q.share / 100.0, 4.0)), 2.0, C3());
        }
        txt(out, p, pos2(inner.right(), cy), Align2::RIGHT_CENTER, &format!("{}%", q.share), mono(12.0), MUTE());
        y += 24.0;
    }
    // footer
    let fy = body.bottom() - 8.0 - 8.5;
    out.push(Shape::circle_filled(pos2(body.left() + 14.0 + 3.5, fy), 3.5, OK()));
    let rt = txt(out, p, pos2(body.right() - 10.0, fy), Align2::RIGHT_CENTER, &format!("{} · {}", h0.name, m.detail(0)), mono(11.5), MUTE());
    let lw = (rt.left() - 8.0 - (body.left() + 29.0)).max(1.0);
    let lg = txt_clip(p, &format!("Healthy · {} · up {}", m.jobs, m.up), f(12.0), MUTE(), lw, 1, None);
    let lh = lg.size().y;
    out.push(Shape::galley(pos2(body.left() + 29.0, fy - lh / 2.0), lg, MUTE()));
}

// ---------------- Runs ----------------
pub const RUN_ROW: f32 = 30.0;

pub fn run_row_rect(body: Rect, i: usize, scroll: f32) -> Rect {
    Rect::from_min_size(pos2(body.left() + 6.0, body.top() + 2.0 + i as f32 * RUN_ROW - scroll), vec2(body.width() - 12.0, RUN_ROW))
}

pub fn runs(out: &mut Vec<Shape>, p: &Painter, body: Rect, rows: &[RunRow], machine: &str, sel: (usize, usize), hover: Option<usize>, scroll: f32) {
    if rows.is_empty() {
        txt(out, p, body.center(), Align2::CENTER_CENTER, &format!("No runs on {machine}"), f(13.0), MUTE());
        return;
    }
    for (i, r) in rows.iter().enumerate() {
        let rr = run_row_rect(body, i, scroll);
        if rr.bottom() < body.top() || rr.top() > body.bottom() {
            continue;
        }
        let is_sel = r.arm == Some(sel.0) && r.seed == sel.1;
        if is_sel {
            fill_rect(out, rr, 7.0, h(11.0));
        } else if hover == Some(i) {
            fill_rect(out, rr, 7.0, h(6.0));
        }
        let cy = rr.center().y;
        let x = rr.left() + 8.0;
        out.push(Shape::circle_filled(pos2(x + 7.0, cy), 3.5, if r.running { RUN() } else { OK() }));
        let vx = rr.right() - 8.0;
        let pgx = vx - 46.0 - 10.0 - 64.0;
        let nw = (pgx - 10.0 - (x + 24.0)).max(1.0);
        let n = txt_clip(p, &r.name, f(13.0), FG(), nw, 1, None);
        let nh = n.size().y;
        out.push(Shape::galley(pos2(x + 24.0, cy - nh / 2.0), n, FG()));
        let pg = Rect::from_min_size(pos2(pgx, cy - 1.5), vec2(64.0, 3.0));
        fill_rect(out, pg, 2.0, h(8.0));
        fill_rect(out, Rect::from_min_size(pg.min, vec2(64.0 * r.p, 3.0)), 2.0, alpha(FG(), 0.55));
        txt(out, p, pos2(vx, cy), Align2::RIGHT_CENTER, &format!("{:.3}", r.v), mono(12.0), MUTE());
    }
}

// ---------------- Chart ----------------
pub const PLOT_L: f32 = 52.0;
pub const PLOT_R: f32 = 14.0;
pub const PLOT_T: f32 = 30.0;
pub const PLOT_B: f32 = 24.0;

pub fn plot_rect(body: Rect) -> Rect {
    Rect::from_min_max(pos2(body.left() + PLOT_L, body.top() + PLOT_T), pos2(body.right() - PLOT_R, body.bottom() - PLOT_B))
}

/// Where the plot sits in a chart body of size class `cls` (PANES.md §4).
pub fn plot_rect_c(body: Rect, cls: u8) -> Rect {
    match cls {
        crate::sized::S => Rect::from_min_max(pos2(body.left() + 10.0, body.top() + 10.0), pos2(body.right() - 64.0, body.bottom() - 10.0)),
        crate::sized::L => Rect::from_min_max(pos2(body.left() + PLOT_L + 6.0, body.top() + PLOT_T + 30.0), pos2(body.right() - PLOT_R - 70.0, body.bottom() - PLOT_B - 96.0)),
        _ => plot_rect(body),
    }
}

/// What a chart drew that the pane needs back (the L legend toggle).
#[derive(Default)]
pub struct ChartOut {
    pub seeds_toggle: Option<Rect>,
    /// the y range is still easing (keep repainting)
    pub easing: bool,
}

/// The v2 chart look, ported from `render_chart` in prototypes/ui-gpui/src/shell.rs, with the
/// PANES.md S and L layouts. `yr` is the eased y range (CHT-03), `cursor` the shared step (CHT-08).
#[allow(clippy::too_many_arguments)]
pub fn chart(out: &mut Vec<Shape>, p: &Painter, body: Rect, s: &Series, arms: [usize; 2], v: chart::View, cols: &mut Vec<chart::Col>, hover: Option<Pos2>, cls: u8, seeds_on: bool, yr: &mut Option<(f32, f32)>, cursor: Option<f32>) -> ChartOut {
    use crate::sized::{L, S};
    let mut res = ChartOut::default();
    let plot = plot_rect_c(body, cls);
    if plot.width() < 20.0 || plot.height() < 20.0 {
        return res;
    }
    let n = plot.width().max(1.0) as usize;
    let (lo, hi) = chart::decimate(s, arms, v, n, cols);
    let pad = (hi - lo).max(1e-3) * 0.04;
    let target = (lo - pad, hi + pad);
    // CHT-03: the y range eases 25 % of the way each frame
    let (lo, hi) = match yr {
        Some((a, b)) if a.is_finite() && b.is_finite() => {
            let na = *a + (target.0 - *a) * 0.25;
            let nb = *b + (target.1 - *b) * 0.25;
            let snap = (na - target.0).abs() < 1e-4 && (nb - target.1).abs() < 1e-4;
            let v = if snap { target } else { (na, nb) };
            res.easing = !snap;
            *yr = Some(v);
            v
        }
        _ => {
            *yr = Some(target);
            target
        }
    };
    let ph = plot.height();
    let ymap = |y: f32| plot.top() + (1.0 - (y - lo) / (hi - lo)) * ph;
    let xs = |i: usize| plot.left() + i as f32 + 0.5;
    if cls != S {
        // quiet grid lines + y labels (L: more ticks)
        let ny = if cls == L { 6 } else { 3 };
        for i in 0..=ny {
            let py = (plot.top() + ph * i as f32 / ny as f32).round();
            out.push(Shape::line_segment([pos2(plot.left(), py + 0.5), pos2(plot.right(), py + 0.5)], Stroke::new(1.0, alpha(LINE(), 0.7))));
            let y = hi - (hi - lo) * i as f32 / ny as f32;
            txt(out, p, pos2(plot.left() - 8.0, py), Align2::RIGHT_CENTER, &if cls == L { format!("{y:.3}") } else { format!("{y:.2}") }, mono(11.0), MUTE());
        }
        // x labels
        let step = chart::nice_step(v.span(), if cls == L { 9.0 } else { 5.0 });
        let mut x = (v.x0 / step).ceil() * step;
        while x <= v.x1 + 1e-6 {
            let fx = ((x - v.x0) / v.span()) as f32 * plot.width();
            txt(out, p, pos2(plot.left() + fx, plot.bottom() + PLOT_B - 4.0), Align2::CENTER_BOTTOM, &chart::fmt_count(x), mono(11.0), MUTE());
            x += step;
        }
    }
    if cls == L && seeds_on {
        crate::sized::seed_lines(out, cols, xs, ymap);
    }
    let mut end = [(f32::NAN, f32::NAN, 0usize); 2]; // (y px, value, column)
    for k in 0..2 {
        let col = ARM_COL()[k];
        // band: min..max across seeds, one mesh of quads between neighbouring columns
        let mut m = Mesh::default();
        let fc = alpha(col, if seeds_on && cls == L { 0.08 } else { 0.16 });
        let mut prev: Option<u32> = None;
        for (i, c) in cols.iter().enumerate() {
            let (mn, mx, _) = c.arm[k];
            if mn.is_nan() {
                prev = None;
                continue;
            }
            let b = m.vertices.len() as u32;
            m.colored_vertex(pos2(xs(i), ymap(mx)), fc);
            m.colored_vertex(pos2(xs(i), ymap(mn)), fc);
            if let Some(a) = prev {
                m.add_triangle(a, a + 1, b);
                m.add_triangle(a + 1, b + 1, b);
            }
            prev = Some(b);
        }
        out.push(Shape::mesh(m));
        // mean line: a soft glow under a crisp 2 px stroke
        let pts: Vec<Pos2> = cols.iter().enumerate().filter(|(_, c)| !c.arm[k].2.is_nan()).map(|(i, c)| pos2(xs(i), ymap(c.arm[k].2))).collect();
        if pts.len() >= 2 {
            out.push(Shape::line(pts.clone(), Stroke::new(7.0, alpha(col, 0.10))));
            out.push(Shape::line(pts, Stroke::new(2.0, col)));
        }
        if let Some((i, c)) = cols.iter().enumerate().rev().find(|(_, c)| !c.arm[k].2.is_nan()) {
            end[k] = (ymap(c.arm[k].2), c.arm[k].2, i);
        }
    }
    // labels at the right end of each line, nudged apart if they collide
    let mut ys = [end[0].0, end[1].0];
    if (ys[0] - ys[1]).abs() < 16.0 {
        let mid = (ys[0] + ys[1]) / 2.0;
        let up = if ys[1] < ys[0] { 1 } else { 0 };
        ys[up] = mid - 9.0;
        ys[1 - up] = mid + 9.0;
    }
    for k in 0..2 {
        if end[k].0.is_nan() {
            continue;
        }
        let ex = xs(end[k].2);
        if cls == S || cls == L {
            // S: one end value label per line; L: name and value in the right gutter
            let lab = if cls == S { format!("{:.3}", end[k].1) } else { format!("{:.3}", end[k].1) };
            let x0 = if ex > plot.right() - 4.0 { plot.right() + 6.0 } else { ex + 6.0 };
            out.push(Shape::circle_filled(pos2(ex, end[k].0), 3.0, ARM_COL()[k]));
            txt(out, p, pos2(x0, ys[k]), Align2::LEFT_CENTER, &lab, mono(11.5), ARM_COL()[k]);
            continue;
        }
        let name = chart::ARMS[arms[k]];
        let lab_y = ys[k] - 8.0;
        if ex > plot.right() - 4.0 {
            txt(out, p, pos2(plot.right() - 2.0, lab_y), Align2::RIGHT_BOTTOM, name, fm(12.0), ARM_COL()[k]);
        } else {
            txt(out, p, pos2(ex + 6.0, ys[k]), Align2::LEFT_CENTER, name, fm(12.0), ARM_COL()[k]);
        }
    }
    if cls == S {
        return res;
    }
    // hover crosshair + readout; else the shared cursor (CHT-08), else the end
    let mut readout = (v.x1, [end[0].1, end[1].1]);
    // CHT-08: the crosshair sits at this chart's eased cursor (hover sets the shared step);
    // without one, at the hover position
    let mut at: Option<usize> = None;
    if let Some(c) = cursor
        && !cols.is_empty()
    {
        let fx = ((c as f64 - v.x0) / v.span()) as f32;
        if (0.0..=1.0).contains(&fx) {
            at = Some(((fx * plot.width()) as usize).min(cols.len() - 1));
        }
    } else if let Some(hp) = hover
        && hp.x >= plot.left()
        && hp.x <= plot.right()
        && hp.y >= plot.top() - PLOT_T
        && hp.y <= plot.bottom() + PLOT_B
        && !cols.is_empty()
    {
        at = Some(((hp.x - plot.left()).max(0.0) as usize).min(cols.len() - 1));
    }
    if let Some(i) = at {
        let x = xs(i).round() + 0.5;
        out.push(Shape::line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, alpha(FG(), 0.4))));
        let mut vals = [f32::NAN; 2];
        for k in 0..2 {
            let val = cols[i].arm[k].2;
            vals[k] = val;
            if val.is_nan() {
                continue;
            }
            let y = ymap(val);
            out.push(Shape::circle_filled(pos2(x, y), 5.5, PANE()));
            out.push(Shape::circle_filled(pos2(x, y), 3.5, ARM_COL()[k]));
        }
        readout = (v.x0 + (i as f64 + 0.5) * v.span() / cols.len() as f64, vals);
    }
    if cls == L {
        let lr = Rect::from_min_max(pos2(plot.left(), body.top() + 6.0), pos2(body.right() - 16.0, body.top() + 30.0));
        res.seeds_toggle = Some(crate::sized::chart_legend(out, p, lr, arms, seeds_on, hover));
        let ci = at.unwrap_or_else(|| end[1].2.max(end[0].2));
        let vals = [0, 1].map(|k| cols.get(ci).map(|c| { let a = c.arm[k]; (a.0, a.1, a.2) }).unwrap_or((f32::NAN, f32::NAN, f32::NAN)));
        let tr = Rect::from_min_max(pos2(plot.left(), plot.bottom() + PLOT_B + 14.0), pos2(body.right() - 16.0, body.bottom() - 8.0));
        crate::sized::chart_table(out, p, tr, arms, vals, readout.0);
        return res;
    }
    let sr = txt(out, p, pos2(plot.left(), body.top() + 2.0), Align2::LEFT_TOP, &chart::fmt_count(readout.0.round()), mono(12.0), MUTE());
    let d = readout.1[1] - readout.1[0];
    let ds = if d.is_nan() { "Δ  —".to_string() } else { format!("Δ {}{:.3}", if d >= 0.0 { "+" } else { "−" }, d.abs()) };
    txt(out, p, pos2(sr.right() + 14.0, body.top() + 2.0), Align2::LEFT_TOP, &ds, mono(12.0), FG());
    res
}

// ---------------- btop ----------------
/// One run of cells: text in a colour, an optional background, or a dot-graph segment.
pub enum Seg {
    T(String, Color32),
    Hi(String),
    /// levels 0..4 per cell, drawn as braille-like dot columns (no font here has U+28xx)
    G(Vec<u8>, Color32),
}
type Line = Vec<Seg>;

fn vis(l: &Line) -> usize {
    l.iter()
        .map(|s| match s {
            Seg::T(t, _) | Seg::Hi(t) => t.chars().count(),
            Seg::G(v, _) => v.len(),
        })
        .sum()
}
fn a(i: usize, s: impl Into<String>) -> Seg {
    Seg::T(s.into(), ANSI()[i])
}
fn fg(s: impl Into<String>) -> Seg {
    Seg::T(s.into(), FG())
}
fn pad(mut l: Line, n: usize) -> Line {
    let v = vis(&l);
    if v < n {
        l.push(Seg::T(" ".repeat(n - v), FG()));
    }
    l
}
fn gc(f: f32) -> usize {
    if f < 0.5 {
        2
    } else if f < 0.8 {
        3
    } else {
        1
    }
}
fn meter(f: f32, n: usize) -> Line {
    let on = (f.clamp(0.0, 1.0) * n as f32).round() as usize;
    (0..n).map(|i| if i < on { a(gc(i as f32 / n as f32), "■") } else { a(8, "■") }).collect()
}
fn bx(num: &str, t: &str, col: usize, w: usize, lines: Vec<Line>, right: Line) -> Vec<Line> {
    let rv = vis(&right);
    let mut top = vec![a(col, "╭─"), a(1, num), fg(t), a(col, "─".repeat((w as i64 - 4 - num.chars().count() as i64 - t.len() as i64 - rv as i64).max(1) as usize))];
    top.extend(right);
    top.push(a(col, "─╮"));
    let mut out = vec![top];
    for l in lines {
        let mut x = vec![a(col, "│")];
        x.extend(pad(l, w.saturating_sub(2)));
        x.push(a(col, "│"));
        out.push(x);
    }
    out.push(vec![a(col, format!("╰{}╯", "─".repeat(w.saturating_sub(2))))]);
    out
}
fn graph(d: &[f32], w: usize, rows: usize) -> Vec<Line> {
    let (mn, mx) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = if mx - mn > 0.0 { mx - mn } else { 1.0 };
    let pts: Vec<f32> = (0..w)
        .map(|i| {
            let x = i as f32 / (w.max(2) - 1) as f32 * (d.len() - 1) as f32;
            let a0 = x.floor() as usize;
            let b0 = (a0 + 1).min(d.len() - 1);
            let v = d[a0] + (d[b0] - d[a0]) * (x - a0 as f32);
            (v - mn) / span * 0.75 + 0.15
        })
        .collect();
    (0..rows)
        .map(|r| {
            let lv = (rows - 1 - r) as f32;
            let cells: Vec<u8> = pts
                .iter()
                .map(|&v| {
                    let hgt = v * rows as f32 * 4.0 - lv * 4.0;
                    if hgt <= 0.0 { 0 } else if hgt >= 4.0 { 4 } else { hgt.ceil() as u8 }
                })
                .collect();
            vec![Seg::G(cells, ANSI()[gc(lv / (rows.max(2) - 1) as f32)])]
        })
        .collect()
}

/// The mockup's `drawBtop`, as cell runs. `w`, `hh` = columns and rows that fit.
/// btop at a size class: S = the cpu box only; L = a taller cpu history (more proc rows come
/// from the height). The font never scales.
pub fn btop_lines_c(m: &Machine, net: &[f32], w: usize, hh: usize, cls: u8) -> Vec<Line> {
    let w = w.max(40);
    let hh = if cls == crate::sized::S { hh.max(4) } else { hh.max(14) };
    let g = if cls == crate::sized::S {
        hh.saturating_sub(2).clamp(2, 8)
    } else if cls == crate::sized::L {
        ((hh as i64 - 14) / 2).clamp(2, 10) as usize
    } else {
        ((hh as i64 - 14) / 2).clamp(2, 5) as usize
    };
    let side = w >= 56;
    let gw = w - 2 - if side { 23 } else { 0 };
    let hist: Vec<f32> = m.m[0].hist.iter().copied().collect();
    let gl = graph(&hist, gw, g);
    let st: Vec<Line> = m
        .m
        .iter()
        .map(|x| {
            let mut l = vec![fg(" ")];
            l.extend(pad(vec![fg(x.name.chars().take(8).collect::<String>())], 9));
            l.extend(meter(x.v / x.max, 7));
            l.push(fg(" "));
            l.push(a(7, format!("{:>4}", format!("{}{}", x.v, if x.unit == "%" { "%" } else { "" }))));
            l
        })
        .collect();
    let cpu_lines: Vec<Line> = gl
        .into_iter()
        .enumerate()
        .map(|(i, mut l)| {
            if side {
                l.push(fg(" "));
                if let Some(s) = st.get(i) {
                    l.extend(s.iter().map(|x| match x {
                        Seg::T(t, c) => Seg::T(t.clone(), *c),
                        Seg::Hi(t) => Seg::Hi(t.clone()),
                        Seg::G(v, c) => Seg::G(v.clone(), *c),
                    }));
                }
            }
            l
        })
        .collect();
    let cpu = bx("¹", "cpu", 2, w, cpu_lines, vec![a(2, "┤"), fg("1000ms"), a(2, "├")]);
    if cls == crate::sized::S {
        let mut c = cpu;
        c.truncate(hh);
        return c;
    }
    let w1 = w / 2;
    let w2 = w - w1;
    let mm = m.m.iter().find(|x| x.name.contains("Memory")).unwrap_or(&m.m[1]);
    let mf = (mm.v / mm.max).min(1.0);
    let mw = (w1 as i64 - 17).max(4) as usize;
    let pct = |f: f32| format!("{:>4}", format!("{}%", (f * 100.0).round()));
    let row = |label: &str, f: f32| {
        let mut l = vec![fg(label)];
        l.extend(meter(f, mw));
        l.push(fg(" "));
        l.push(a(7, pct(f)));
        l
    };
    let total = format!("{} GiB", m.mem_total);
    let mem = bx(
        "²",
        "mem",
        3,
        w1,
        vec![
            vec![fg(" "), fg("Total:"), fg(" "), fg(format!("{:>width$}", total, width = (w1 as i64 - 10).max(0) as usize))],
            row(" Used: ", mf),
            row(" Free: ", 1.0 - mf),
            row(" Disk: ", m.disk / 100.0),
        ],
        vec![],
    );
    let nv = *net.last().unwrap_or(&4.0);
    let mut nl = graph(net, w2 - 2, 3);
    nl.push(vec![fg(" "), a(2, "▼"), fg(format!(" {nv:.1} MiB/s  ")), a(1, "▲"), fg(format!(" {:.1} MiB/s", nv / 5.0))]);
    let netb = bx("³", "net", 4, w2, nl, vec![]);
    // proc table
    let mut pr: Vec<(u32, String, String, f32)> = m
        .procs
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let job = q.name.rsplit_once("-s").is_some_and(|(_, s)| s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty());
            let prog = if job || q.name == "hf-eval" { "python3".to_string() } else { q.name.to_string() };
            let cmd = if job {
                let (arm, s) = q.name.rsplit_once("-s").unwrap();
                format!("train.py --arm {arm} --seed {s}")
            } else if q.name == "hf-eval" {
                "eval.py --suite hf".into()
            } else {
                q.what.to_string()
            };
            (31402 + i as u32 * 211, prog, cmd, q.share)
        })
        .collect();
    pr.push((1022, "tailscaled".into(), "tailscaled --state=/var/lib/tailscale".into(), 0.4));
    pr.push((880, "sshd".into(), "sshd: owen [priv]".into(), 0.1));
    pr.push((2210, "zsh".into(), "-zsh".into(), 0.0));
    pr.push((1, "systemd".into(), "/sbin/init splash".into(), 0.0));
    let cw = (w as i64 - 2 - 30).max(6) as usize;
    let prows = (hh as i64 - (g as i64 + 2) - 6 - 3).max(1) as usize;
    let mut plines = vec![vec![fg(format!("{:<8}{:<12}{:<cw$}{:>7}", " Pid", "Program", "Command", "Cpu%"))]];
    for (i, (pid, prog, cmd, cpu)) in pr.iter().take(prows).enumerate() {
        let prog: String = prog.chars().take(11).collect();
        let cmd: String = cmd.chars().take(cw - 1).collect();
        let t = format!(" {:<7}{:<12}{:<cw$}{:>7.1}", pid, prog, cmd, cpu);
        if i == 0 {
            plines.push(vec![Seg::Hi(format!("{:<width$}", t, width = w - 2))]);
        } else {
            plines.push(vec![a(if *cpu > 20.0 { 3 } else { 7 }, t)]);
        }
    }
    let proc_ = bx("⁴", "proc", 1, w, plines, vec![a(1, "┤"), fg("↑↓ select"), a(1, "├")]);
    let mut all = cpu;
    for (i, l) in mem.into_iter().enumerate() {
        let mut l = l;
        if let Some(n) = netb.get(i) {
            l.extend(n.iter().map(|x| match x {
                Seg::T(t, c) => Seg::T(t.clone(), *c),
                Seg::Hi(t) => Seg::Hi(t.clone()),
                Seg::G(v, c) => Seg::G(v.clone(), *c),
            }));
        }
        all.push(l);
    }
    all.extend(proc_);
    all.truncate(hh);
    all
}

pub const BTOP_FONT: f32 = 12.0;
pub const BTOP_LH: f32 = 12.0 * 1.35;

pub fn cell_w(p: &Painter, size: f32) -> f32 {
    p.layout_no_wrap("0".into(), mono(size), FG()).size().x
}

pub fn btop(out: &mut Vec<Shape>, p: &Painter, body: Rect, m: &Machine, net: &[f32], cls: u8) {
    let cw = cell_w(p, BTOP_FONT);
    let inner = body.shrink2(vec2(12.0, 6.0));
    if inner.width() < 160.0 {
        return;
    }
    let w = ((body.width() - 24.0) / cw).floor() as usize;
    let hh = ((body.height() - 10.0) / BTOP_LH).floor() as usize;
    let lines = btop_lines_c(m, net, w, hh, cls);
    let mut dots = Mesh::default();
    for (r, l) in lines.iter().enumerate() {
        let y = inner.top() + r as f32 * BTOP_LH;
        let mut col = 0usize;
        for s in l {
            let x = inner.left() + col as f32 * cw;
            match s {
                Seg::T(t, c) => {
                    let g = p.layout_no_wrap(t.clone(), mono(BTOP_FONT), *c);
                    let gy = y + (BTOP_LH - g.size().y) / 2.0;
                    out.push(Shape::galley(pos2(x, gy), g, *c));
                    col += t.chars().count();
                }
                Seg::Hi(t) => {
                    let n = t.chars().count();
                    out.push(Shape::Rect(RectShape::filled(Rect::from_min_size(pos2(x, y), vec2(n as f32 * cw, BTOP_LH)), 0.0, alpha(ANSI()[4], 0.32))));
                    let g = p.layout_no_wrap(t.clone(), mono(BTOP_FONT), FG());
                    let gy = y + (BTOP_LH - g.size().y) / 2.0;
                    out.push(Shape::galley(pos2(x, gy), g, FG()));
                    col += n;
                }
                Seg::G(cells, c) => {
                    // braille-style: 2 dot columns x 4 dot rows per cell, filled from the bottom
                    let d = (cw * 0.22).max(1.2);
                    for (i, &lv) in cells.iter().enumerate() {
                        let cx = x + i as f32 * cw;
                        for k in 0..lv as usize {
                            let dy = y + BTOP_LH * (0.86 - 0.21 * k as f32);
                            for dx in [0.28, 0.68] {
                                dots.add_colored_rect(Rect::from_center_size(pos2(cx + cw * dx, dy), vec2(d, d)), *c);
                            }
                        }
                    }
                    col += cells.len();
                }
            }
        }
    }
    out.push(Shape::mesh(dots));
}

// ---------------- Terminal ----------------
pub type Span = (String, Color32);

pub fn prompt(machine: &str) -> Vec<Span> {
    vec![(format!("owen@{machine}"), ANSI()[2]), (" ".into(), FG()), ("~/code/world-models".into(), ANSI()[4]), (" ".into(), FG()), ("❯".into(), ANSI()[5]), (" ".into(), FG())]
}

/// The prompt line: zsh for a shell, a dim "> " inside an agent CLI.
pub fn prompt_for(machine: &str, agent: Option<&str>) -> Vec<Span> {
    match agent {
        Some(_) => vec![("> ".into(), ANSI()[8])],
        None => prompt(machine),
    }
}

/// The mockup's `claudeBoot`: the command line, the CLI banner and the mockup note.
pub fn agent_boot(machine: &str, id: &str) -> Vec<Vec<Span>> {
    let (_, name, cmd, glyph, col, _) = crate::model::agent(id);
    let mut v = vec![];
    agent_lines(&mut v, machine, name, cmd, glyph, col, true);
    v
}
pub fn agent_lines(v: &mut Vec<Vec<Span>>, machine: &str, name: &str, cmd: &str, glyph: &str, col: usize, with_cmd: bool) {
    if with_cmd {
        let mut l0 = prompt(machine);
        l0.push((cmd.into(), FG()));
        v.push(l0);
    }
    v.push(vec![(glyph.into(), ANSI()[col]), (format!(" {name} "), FG()), ("· ~/code/world-models".into(), ANSI()[8])]);
    v.push(vec![("turing skill loaded · loop mem-carry · 2 items need you".into(), ANSI()[8])]);
    v.push(vec![(format!("(mockup: {name} is not really running here)"), ANSI()[8])]);
    v.push(vec![]);
}

/// The mockup's `termBoot`.
pub fn term_boot(machine: &str) -> Vec<Vec<Span>> {
    let mut l0 = prompt(machine);
    l0.push(("turing status".into(), FG()));
    vec![
        l0,
        vec![("mem-carry".into(), ANSI()[5]), ("  b03 ".into(), FG()), ("running".into(), ANSI()[3]), (" · carry2x ahead".into(), FG())],
        vec![("gh-fine-tune".into(), ANSI()[5]), ("  b04 ".into(), FG()), ("waiting on you".into(), ANSI()[4])],
        vec![],
    ]
}

pub const TERM_FONT: f32 = 12.5;
pub const TERM_LH: f32 = 12.5 * 1.45;

pub fn term(out: &mut Vec<Shape>, p: &Painter, body: Rect, lines: &[Vec<Span>], buf: &str, machine: &str, agent: Option<&str>, foc: f32, draw_cursor: bool) -> Rect {
    let inner = body.shrink2(vec2(12.0, 6.0));
    let mut job = LayoutJob::default();
    let fmt = |c: Color32| TextFormat { font_id: FontId::monospace(TERM_FONT), color: c, line_height: Some(TERM_LH), ..Default::default() };
    for l in lines {
        for (t, c) in l {
            job.append(t, 0.0, fmt(*c));
        }
        job.append("\n", 0.0, fmt(FG()));
    }
    for (t, c) in prompt_for(machine, agent) {
        job.append(&t, 0.0, fmt(c));
    }
    job.append(buf, 0.0, fmt(FG()));
    job.wrap.max_width = inner.width().max(10.0);
    job.wrap.break_anywhere = true;
    let g = p.layout_job(job);
    let n = g.job.text.chars().count();
    let cur = g.pos_from_cursor(CCursor::new(n));
    let cw = cell_w(p, TERM_FONT);
    // scrolled to the bottom (scrollTop = 1e6 in the mockup)
    let gh = g.size().y.max(cur.bottom());
    let oy = if gh > inner.height() { inner.height() - gh } else { 0.0 };
    let origin = pos2(inner.left(), inner.top() + oy);
    out.push(Shape::galley(origin, g, FG()));
    let cr = Rect::from_min_size(origin + cur.min.to_vec2(), vec2(cw, TERM_LH));
    if draw_cursor {
        cursor_shapes(out, cr, foc, 1.0);
    }
    cr
}

/// Block cursor; hollow when the pane is not focused (crossfades with focus).
pub fn cursor_shapes(out: &mut Vec<Shape>, cr: Rect, foc: f32, op: f32) {
    if foc > 0.0 {
        out.push(Shape::Rect(RectShape::filled(cr, 0.0, alpha(CURSOR(), foc * op))));
    }
    if foc < 1.0 {
        out.push(Shape::Rect(RectShape::stroke(cr, 0.0, Stroke::new(1.0, alpha(CURSOR(), (1.0 - foc) * op)), egui::StrokeKind::Inside)));
    }
}

// ---------------- State (session Overview) ----------------
/// The mockup's `drawState`: headline, sub-line, and (if the run waits on Owen) the
/// "Batch cap reached" box. Returns the Continue / Stop here button rects when shown.
pub fn state(out: &mut Vec<Shape>, p: &Painter, body: Rect, s: &Series, ask: bool, hover: Option<Pos2>, big: bool) -> Option<(Rect, Rect)> {
    let c = if big {
        Rect::from_min_max(body.min + vec2(20.0, 12.0), pos2(body.right() - 20.0, body.top() + 12.0 + 190.0))
    } else {
        Rect::from_min_max(body.min + vec2(16.0, 6.0), body.max - vec2(16.0, 14.0))
    };
    if c.width() < 40.0 || c.height() < 20.0 {
        return None;
    }
    let need_w = if ask { if big { 400f32.min(c.width() * 0.45) } else { 300f32.min(c.width() * 0.4) } } else { 0.0 };
    let text_w = (c.width() - if ask { need_w + 18.0 } else { 0.0 }).max(40.0);
    let s2 = chart::stats(s, 1);
    let mut job = LayoutJob::default();
    let hs = if big { 26.0 } else { 19.0 };
    let hl = |col| TextFormat { font_id: fm(hs), color: col, line_height: Some(hs * 1.3), ..Default::default() };
    job.append("carry2x is ahead of control by ", 0.0, hl(FG()));
    job.append(&chart::f3(s2.m), 0.0, hl(OK()));
    job.append(".", 0.0, hl(FG()));
    job.wrap.max_width = text_w.min(46.0 * hs * 0.5); // max-width 46ch
    let g = p.layout_job(job);
    let left = chart::len(2) < chart::N;
    let pct = (chart::len(2) as f32 / chart::N as f32 * 100.0).round();
    let mins = ((chart::N - chart::len(2)) as f32 / chart::N as f32 * 200.0 * 0.7).round();
    let sub_s = if left { format!("carry4x is {pct}% done, about {mins} min left.") } else { "All arms finished. The verdict is ready to review.".into() };
    let sub = txt_clip(p, &sub_s, f(if big { 15.0 } else { 13.0 }), MUTE(), text_w, 2, None);
    let th = g.size().y + 5.0 + sub.size().y;
    let ty = c.center().y - th / 2.0;
    out.push(Shape::galley(pos2(c.left(), ty), g.clone(), FG()));
    out.push(Shape::galley(pos2(c.left(), ty + g.size().y + 5.0), sub, MUTE()));
    if !ask {
        return None;
    }
    // the "need" box (L: with its full explanation)
    let expl = big.then(|| {
        txt_clip(
            p,
            "The batch used its cap of 15 runs. Continue starts 5 more seeds of carry4x, about 2 h on cthulhu. Stop here keeps the verdicts you have now.",
            f(12.5),
            MUTE(),
            need_w - 24.0,
            4,
            Some(12.5 * 1.45),
        )
    });
    let eh = expl.as_ref().map_or(0.0, |g| g.size().y + 8.0);
    let bh = 10.0 + 18.0 + 9.0 + eh + 26.0 + 10.0;
    let nb = Rect::from_min_size(pos2(c.right() - need_w, c.center().y - bh / 2.0), vec2(need_w, bh));
    out.push(Shape::Rect(RectShape::stroke(nb, 12.0, Stroke::new(1.0, mix(LINE(), WAIT(), 0.45)), StrokeKind::Inside)));
    let qy = nb.top() + 10.0 + 9.0;
    icon_msg(out, pos2(nb.left() + 12.0 + 7.0, qy), WAIT());
    let q = txt_clip(p, "Batch cap reached. Continue?", fm(13.0), FG(), (need_w - 24.0 - 22.0).max(10.0), 1, None);
    let qh = q.size().y;
    out.push(Shape::galley(pos2(nb.left() + 12.0 + 22.0, qy - qh / 2.0), q, FG()));
    if let Some(g) = expl {
        out.push(Shape::galley(pos2(nb.left() + 12.0, qy + 9.0 + 6.0), g, MUTE()));
    }
    let by = qy + 9.0 + 9.0 + eh;
    let cw = p.layout_no_wrap("Continue".into(), fm(12.0), BG()).size().x + 20.0;
    let sw = p.layout_no_wrap("Stop here".into(), fm(12.0), FG()).size().x + 20.0;
    let cb = Rect::from_min_size(pos2(nb.left() + 12.0, by), vec2(cw, 26.0));
    let sb = Rect::from_min_size(pos2(cb.right() + 6.0, by), vec2(sw, 26.0));
    let hc = hover.is_some_and(|q| cb.contains(q));
    let hs = hover.is_some_and(|q| sb.contains(q));
    out.push(Shape::Rect(RectShape::filled(cb, 7.0, if hc { mix(WAIT(), FG(), 0.25) } else { WAIT() })));
    txt(out, p, cb.center(), Align2::CENTER_CENTER, "Continue", fm(12.0), BG());
    out.push(Shape::Rect(RectShape::new(sb, 7.0, if hs { h(8.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
    txt(out, p, sb.center(), Align2::CENTER_CENTER, "Stop here", fm(12.0), FG());
    Some((cb, sb))
}

fn icon_msg(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.2, col);
    let r = Rect::from_center_size(c - vec2(0.0, 1.0), vec2(12.0, 9.0));
    out.push(Shape::Rect(RectShape::stroke(r, 2.5, s, StrokeKind::Middle)));
    out.push(Shape::line(vec![pos2(r.left() + 3.0, r.bottom()), pos2(r.left() + 2.0, r.bottom() + 3.0), pos2(r.left() + 6.0, r.bottom())], s));
}
