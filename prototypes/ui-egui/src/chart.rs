//! 10M-point loss curve with a min/max LOD pyramid.
//!
//! Each frame we split the visible x range into one bucket per *physical*
//! pixel column and ask the pyramid for min/max of that bucket. The pyramid
//! has levels with block sizes 8, 64, 512, ... ; a range query uses whole
//! blocks of the coarsest level that fits and recurses into finer levels for
//! the two ragged ends, so a query costs O(8 * levels) no matter how many
//! points the column covers. Every point counts; no fixed subset.
//! Columns become one quad each (min..max), in a single mesh.
//! When zoomed in past ~1 point per column we draw the real polyline.

use egui::{Color32, Mesh, Pos2, Rect, Shape, Stroke, pos2};

pub const N: usize = 10_000_000;

pub struct Series {
    pub y: Vec<f32>,
    levels: Vec<Vec<(f32, f32)>>, // levels[k] block size = 8^(k+1)
    pub ymin: f32,
    pub ymax: f32,
}

impl Series {
    pub fn generate(n: usize) -> Self {
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut y = Vec::with_capacity(n);
        for i in 0..n {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let u = (s >> 11) as f64 / (1u64 << 53) as f64; // [0,1)
            let x = i as f64;
            let noise = (u * 2.0 - 1.0) * 0.05;
            let v = 2.5 * (-x / 2e6).exp() + 0.3 + noise + 0.03 * (x / 4e5).sin();
            y.push(v as f32);
        }
        let mut levels: Vec<Vec<(f32, f32)>> = Vec::new();
        // level 0 from raw
        let l0: Vec<(f32, f32)> = y
            .chunks_exact(8)
            .map(|c| c.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v))))
            .collect();
        levels.push(l0);
        loop {
            let prev = levels.last().unwrap();
            if prev.len() < 16 {
                break;
            }
            let next: Vec<(f32, f32)> = prev
                .chunks_exact(8)
                .map(|c| c.iter().fold((f32::MAX, f32::MIN), |(a, b), &(lo, hi)| (a.min(lo), b.max(hi))))
                .collect();
            levels.push(next);
        }
        let (ymin, ymax) = y.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        Self { y, levels, ymin, ymax }
    }

    fn block(k: usize) -> usize {
        8usize.pow(k as u32 + 1)
    }

    fn rec(&self, lvl: isize, a: usize, b: usize, lo: &mut f32, hi: &mut f32) {
        if a >= b {
            return;
        }
        if lvl < 0 {
            for &v in &self.y[a..b] {
                *lo = lo.min(v);
                *hi = hi.max(v);
            }
            return;
        }
        let k = lvl as usize;
        let bs = Self::block(k);
        let ba = a.div_ceil(bs);
        let bb = (b / bs).min(self.levels[k].len());
        if ba >= bb {
            return self.rec(lvl - 1, a, b, lo, hi);
        }
        for &(l, h) in &self.levels[k][ba..bb] {
            *lo = lo.min(l);
            *hi = hi.max(h);
        }
        self.rec(lvl - 1, a, ba * bs, lo, hi);
        self.rec(lvl - 1, bb * bs, b, lo, hi);
    }

    /// min/max over [a, b).
    pub fn minmax(&self, a: usize, b: usize) -> (f32, f32) {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        let span = b.saturating_sub(a);
        let mut lvl: isize = -1;
        for k in 0..self.levels.len() {
            if Self::block(k) <= span {
                lvl = k as isize;
            }
        }
        self.rec(lvl, a, b, &mut lo, &mut hi);
        (lo, hi)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub x0: f64,
    pub x1: f64,
}

impl View {
    pub fn full() -> Self {
        Self { x0: 0.0, x1: N as f64 }
    }
    pub fn pan_px(&mut self, dx_px: f32, width_px: f32) {
        let d = -(dx_px as f64) * (self.x1 - self.x0) / width_px as f64;
        self.x0 += d;
        self.x1 += d;
    }
    pub fn zoom_about(&mut self, factor: f64, frac: f64) {
        let span = self.x1 - self.x0;
        let c = self.x0 + span * frac;
        let ns = (span * factor).clamp(40.0, N as f64 * 4.0);
        self.x0 = c - ns * frac;
        self.x1 = self.x0 + ns;
    }
}

/// Scratch buffers kept between frames.
#[derive(Default)]
pub struct Scratch {
    cols: Vec<(f32, f32)>,
}

fn nice_step(range: f64, target: usize) -> f64 {
    let raw = range / target as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    let m = if n < 1.5 { 1.0 } else if n < 3.0 { 2.0 } else if n < 7.0 { 5.0 } else { 10.0 };
    m * mag
}

fn fmt_x(v: f64) -> String {
    if v.abs() >= 1e6 {
        let s = format!("{:.2}", v / 1e6);
        format!("{}M", s.trim_end_matches('0').trim_end_matches('.'))
    } else if v.abs() >= 1e3 {
        let s = format!("{:.1}", v / 1e3);
        format!("{}k", s.trim_end_matches('0').trim_end_matches('.'))
    } else {
        format!("{v:.0}")
    }
}

pub struct Style {
    pub line: Color32,
    pub grid: Color32,
    pub text: Color32,
    pub font: egui::FontId,
}

/// Draw the chart into `plot` (the data area) with axes around it.
pub fn paint(
    painter: &egui::Painter,
    s: &Series,
    view: View,
    plot: Rect,
    ppp: f32,
    style: &Style,
    scratch: &mut Scratch,
) {
    let wpx = (plot.width() * ppp).max(1.0) as usize;
    let span = view.x1 - view.x0;
    let per_col = span / wpx as f64;
    let n = s.y.len() as f64;
    scratch.cols.clear();
    let (mut vlo, mut vhi) = (f32::MAX, f32::MIN);
    let dense = per_col >= 1.0;
    if dense {
        for c in 0..wpx {
            let a = view.x0 + c as f64 * per_col;
            let b = a + per_col;
            if b <= 0.0 || a >= n {
                scratch.cols.push((f32::NAN, f32::NAN));
                continue;
            }
            // include the previous point so neighbouring columns join up
            let ia = (a.floor().max(0.0) as usize).saturating_sub(1);
            let ib = (b.ceil().min(n) as usize).max(ia + 1);
            let (lo, hi) = s.minmax(ia, ib);
            vlo = vlo.min(lo);
            vhi = vhi.max(hi);
            scratch.cols.push((lo, hi));
        }
    } else {
        let ia = view.x0.floor().max(0.0) as usize;
        let ib = (view.x1.ceil() as usize + 1).min(s.y.len());
        for &v in s.y.get(ia..ib.max(ia)).unwrap_or(&[]) {
            vlo = vlo.min(v);
            vhi = vhi.max(v);
        }
    }
    if vlo > vhi {
        vlo = s.ymin;
        vhi = s.ymax;
    }
    let pad = ((vhi - vlo) * 0.06).max(1e-3);
    let (y0, y1) = ((vlo - pad) as f64, (vhi + pad) as f64);
    let to_y = |v: f64| plot.bottom() - ((v - y0) / (y1 - y0)) as f32 * plot.height();
    let to_x = |x: f64| plot.left() + ((x - view.x0) / span) as f32 * plot.width();

    // grid + labels
    let ys = nice_step(y1 - y0, 4);
    let mut t = (y0 / ys).ceil() * ys;
    while t <= y1 {
        let y = to_y(t);
        painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, style.grid));
        painter.text(pos2(plot.left() - 8.0, y), egui::Align2::RIGHT_CENTER, format!("{t:.2}"), style.font.clone(), style.text);
        t += ys;
    }
    let xs = nice_step(span, 6);
    let mut t = (view.x0 / xs).ceil() * xs;
    while t <= view.x1 {
        let x = to_x(t);
        painter.line_segment([pos2(x, plot.bottom()), pos2(x, plot.bottom() + 4.0)], Stroke::new(1.0, style.grid));
        painter.text(pos2(x, plot.bottom() + 7.0), egui::Align2::CENTER_TOP, fmt_x(t), style.font.clone(), style.text);
        t += xs;
    }
    painter.line_segment([pos2(plot.left(), plot.bottom()), pos2(plot.right(), plot.bottom())], Stroke::new(1.0, style.grid));

    let clip = painter.with_clip_rect(plot.intersect(painter.clip_rect()));
    let half = 0.75; // half line thickness in points
    if dense {
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(wpx * 4);
        mesh.reserve_triangles(wpx * 2);
        let colw = 1.0 / ppp;
        for (c, &(lo, hi)) in scratch.cols.iter().enumerate() {
            if lo.is_nan() {
                continue;
            }
            let x = plot.left() + c as f32 * colw;
            let top = to_y(hi as f64) - half;
            let bot = to_y(lo as f64) + half;
            mesh.add_colored_rect(Rect::from_min_max(pos2(x, top), pos2(x + colw, bot)), style.line);
        }
        clip.add(Shape::mesh(mesh));
    } else {
        let ia = view.x0.floor().max(0.0) as usize;
        let ib = (view.x1.ceil() as usize + 1).min(s.y.len());
        let pts: Vec<Pos2> = (ia..ib.max(ia)).map(|i| pos2(to_x(i as f64), to_y(s.y[i] as f64))).collect();
        clip.add(Shape::line(pts, Stroke::new(half * 2.0, style.line)));
    }
}
