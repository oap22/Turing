//! Panes view: machine section, Health pane (live 10 Hz fake data), Runs pane, 10M-point chart.

use super::chart::{fmt_steps, nice_step, N};
use super::theme::*;
use super::{icons, App, Hit};
use crate::gfx::paint::{alpha, mix, Align, Painter, Rect};
use std::collections::VecDeque;
use std::f32::consts::PI;

pub struct Health {
    pub gpu: f32,
    pub mem: f32,
    pub temp: f32,
    pub power: f32,
    pub hist: [VecDeque<f32>; 4],
    rng: u64,
    pub next_tick: f64,
}

impl Health {
    pub fn new() -> Self {
        let mut h = Health {
            gpu: 77.0,
            mem: 60.0,
            temp: 68.0,
            power: 86.0,
            hist: Default::default(),
            rng: 0xC0FFEE_1234_5678,
            next_tick: 0.1,
        };
        for _ in 0..120 {
            h.tick();
        }
        h
    }
    fn r(&mut self) -> f32 {
        let v = super::chart::xorshift(&mut self.rng);
        ((v >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
    pub fn tick(&mut self) {
        let walk = |v: f32, mean: f32, step: f32, lo: f32, hi: f32, r: f32| (v + r * step + (mean - v) * 0.05).clamp(lo, hi);
        let r = [self.r(), self.r(), self.r(), self.r()];
        self.gpu = walk(self.gpu, 77.0, 3.0, 5.0, 100.0, r[0]);
        self.mem = walk(self.mem, 60.0, 0.8, 10.0, 128.0, r[1]);
        self.temp = walk(self.temp, 68.0, 0.6, 30.0, 95.0, r[2]);
        self.power = walk(self.power, 86.0, 2.0, 10.0, 100.0, r[3]);
        let v = [self.gpu, self.mem, self.temp, self.power];
        for (h, x) in self.hist.iter_mut().zip(v) {
            h.push_back(x);
            if h.len() > 120 {
                h.pop_front();
            }
        }
    }
}

fn pane_header(p: &mut Painter, r: Rect, title: &str, icon: u8, right: Option<&str>) {
    let cy = r.y + 15.0;
    let c = alpha(FG, 0.7);
    match icon {
        0 => icons::gauge(p, r.x + 12.0, cy - 6.0, 12.0, c),
        1 => icons::chart_icon(p, r.x + 12.0, cy - 6.0, 12.0, c),
        _ => icons::list(p, r.x + 12.0, cy - 6.0, 12.0, c),
    }
    p.text_mid(r.x + 32.0, cy, title, &T13, FG, Align::Left);
    if let Some(s) = right {
        p.text_mid(r.r() - 12.0, cy, s, &M11, MUTE, Align::Right);
    }
}

fn sparkline(p: &mut Painter, r: Rect, data: &VecDeque<f32>, lo: f32, hi: f32) {
    if data.len() < 2 {
        return;
    }
    let n = data.len();
    let rng = (hi - lo).max(1e-6);
    let pts: Vec<[f32; 2]> = data
        .iter()
        .enumerate()
        .map(|(i, v)| [r.x + r.w * i as f32 / (n - 1) as f32, r.b() - ((v - lo) / rng).clamp(0.0, 1.0) * r.h])
        .collect();
    p.area(&pts, r.b(), alpha(FG, 0.09), alpha(FG, 0.05));
    p.polyline(&pts, 1.2, alpha(FG, 0.5));
}

impl App {
    fn pane_frame(&mut self, p: &mut Painter, r: Rect, i: usize) -> f32 {
        let f = self.focus_f[i].get(self.now);
        // focus edge (1.5 px on the outer edge), fades with focus
        if f > 0.0 {
            p.rect_border(Rect::new(r.x - 1.5, r.y - 1.5, r.w + 3.0, r.h + 3.0), 13.5, [0.0; 4], 1.5, alpha(FOCUS, f));
        }
        let bg = mix(mix(PANE, BG, 0.3), PANE, f);
        p.rect_border(r, 12.0, bg, 1.0, LINE);
        self.hits.push((r, Hit::Pane(i)));
        0.5 + 0.5 * f
    }

    pub fn draw_panes(&mut self, p: &mut Painter, area: Rect) {
        let now = self.now;
        let x0 = area.x + 10.0;
        let w = area.w - 20.0;
        // machine section header
        let hy = area.y + 18.0;
        icons::server(p, x0 + 12.0, hy - 7.0, 14.0, alpha(FG, 0.8));
        let nw = p.text_mid(x0 + 34.0, hy, "cthulhu", &T13M, FG, Align::Left)[0];
        p.circle(x0 + 34.0 + nw + 10.0, hy, 3.0, OK);
        icons::chevron(p, x0 + 34.0 + nw + 26.0, hy, 12.0, MUTE);
        p.text_mid(x0 + 34.0 + nw + 44.0, hy, &format!("GPU {:.0}%", self.health.gpu), &M12, MUTE, Align::Left);
        let top = area.y + 37.0;
        let bottom = area.b() - 10.0;
        let (hr, rr, cr) = if self.narrow {
            let hr = Rect::new(x0, top, w, 355.0);
            let cr = Rect::new(x0, hr.b() + 10.0, w, (bottom - hr.b() - 10.0).max(260.0));
            (hr, None, cr)
        } else {
            let lw = 480.0f32.min(w * 0.42);
            let hr = Rect::new(x0, top, lw, 355.0);
            let rr = Rect::new(x0, hr.b() + 10.0, lw, bottom - hr.b() - 10.0);
            let cr = Rect::new(x0 + lw + 10.0, top, w - lw - 10.0, bottom - top);
            (hr, if rr.h > 60.0 { Some(rr) } else { None }, cr)
        };
        // Health
        let op = self.pane_frame(p, hr, 0);
        p.save();
        p.opacity *= op;
        p.clip_to(hr);
        self.draw_health(p, hr);
        p.restore();
        if let Some(rr) = rr {
            let op = self.pane_frame(p, rr, 2);
            p.save();
            p.opacity *= op;
            p.clip_to(rr);
            self.draw_runs(p, rr);
            p.restore();
        }
        let op = self.pane_frame(p, cr, 1);
        p.save();
        p.opacity *= op;
        p.clip_to(cr);
        self.draw_chart(p, cr);
        p.restore();
        let _ = now;
    }

    fn draw_health(&mut self, p: &mut Painter, r: Rect) {
        pane_header(p, r, "Health", 0, None);
        let h = &self.health;
        // ring
        let cx = r.x + 64.0;
        let cy = r.y + 127.0;
        p.arc(cx, cy, 45.0, 4.5, 0.0, PI * 2.0, LINE);
        p.arc(cx, cy, 45.0, 4.5, 0.0, PI * 2.0 * h.gpu / 100.0, FOCUS);
        let num = format!("{:.0}", h.gpu);
        let nw = p.measure(&num, &BIG)[0];
        let pw = p.measure("%", &T12)[0];
        let tx = cx - (nw + pw + 1.0) * 0.5;
        p.text(tx, cy - 28.0, &num, &BIG, FG, Align::Left);
        p.text(tx + nw + 1.0, cy - 12.0, "%", &T12, MUTE, Align::Left);
        p.text_mid(cx, cy + 14.0, "GPU", &T12, MUTE, Align::Center);
        // rows
        let rows: [(&str, String, String, &str, f32, usize, f32, f32); 3] = [
            ("Memory", format!("{:.0}% of 128 GB unified", h.mem / 128.0 * 100.0), format!("{:.0}", h.mem), "GB", h.mem / 128.0, 1, 30.0, 90.0),
            ("Temp", "Peak 74 °C today".into(), format!("{:.0}", h.temp), "°C", h.temp / 95.0, 2, 55.0, 80.0),
            ("Power", format!("{:.0} W under the 100 W cap", (100.0 - h.power).max(0.0)), format!("{:.0}", h.power), "W", h.power / 100.0, 3, 50.0, 100.0),
        ];
        let lx = r.x + 137.0;
        let rx = r.r() - 13.0;
        for (i, (label, detail, val, unit, frac, hi, lo, hv)) in rows.iter().enumerate() {
            let y = r.y + 58.0 + i as f32 * 50.5;
            p.text(lx, y, label, &T13, FG, Align::Left);
            p.text_box(lx, y + 17.0, if r.w >= 440.0 { 140.0 } else { rx - lx - 70.0 }, 1, detail, &T12, MUTE);
            if r.w >= 440.0 {
                let sr = Rect::new(rx - 178.0, y + 4.0, 95.0, 24.0);
                sparkline(p, sr, &self.health.hist[*hi], *lo, *hv);
            }
            let uw = p.text(rx, y + 9.0, unit, &T11, MUTE, Align::Right)[0];
            p.text(rx - uw - 3.0, y + 4.0, val, &M16, FG, Align::Right);
            let my = y + 35.0;
            p.rect(Rect::new(lx, my, rx - lx, 3.0), 1.5, LINE);
            p.rect(Rect::new(lx, my, (rx - lx) * frac.clamp(0.0, 1.0), 3.0), 1.5, alpha(FOCUS, 0.8));
        }
        // top jobs
        let ty = r.y + 219.0;
        let tw = p.text_mid(r.x + 13.0, ty, "TOP JOBS · SHARE OF GPU", &T11M, MUTE, Align::Left)[0];
        p.hline(r.x + 13.0 + tw + 10.0, rx, ty, LINE);
        let jobs = [("carry4x-s3", "train.py", 0.41), ("carry4x-s5", "train.py", 0.37), ("turingd", "Turing daemon", 0.01)];
        for (i, (n, cmd, share)) in jobs.iter().enumerate() {
            let y = ty + 24.0 + i as f32 * 24.0;
            p.circle(r.x + 17.0, y, 3.0, alpha(RUN, 0.85));
            p.text_mid(r.x + 31.0, y, n, &M12, FG, Align::Left);
            p.text_mid(r.x + 196.0, y, cmd, &T12, MUTE, Align::Left);
            let bx = rx - 105.0;
            p.rect(Rect::new(bx, y - 1.0, 55.0, 2.0), 1.0, LINE);
            p.rect(Rect::new(bx, y - 1.0, 55.0 * share, 2.0), 1.0, alpha(FG, 0.5));
            p.text_mid(rx, y, &format!("{:.0}%", share * 100.0), &M11, MUTE, Align::Right);
        }
        // footer
        let fy = r.b() - 16.0;
        p.circle(r.x + 17.0, fy, 3.0, OK);
        p.text_mid(r.x + 28.0, fy, "Healthy · 15 runs · up 12 days", &T12, MUTE, Align::Left);
        p.text_mid(rx, fy, "GPU · RTX Spark", &M11, MUTE, Align::Right);
    }

    fn draw_runs(&mut self, p: &mut Painter, r: Rect) {
        pane_header(p, r, "Runs", 2, None);
        let names = ["control-s1", "control-s2", "control-s3", "control-s4", "control-s5", "carry2x-s1", "carry2x-s2", "carry2x-s3", "carry2x-s4", "carry2x-s5", "carry4x-s1", "carry4x-s2", "carry4x-s3", "carry4x-s4"];
        let vals = [0.685, 0.733, 0.683, 0.691, 0.716, 0.730, 0.758, 0.726, 0.718, 0.751, 0.665, 0.723, 0.693, 0.683];
        for (i, (n, v)) in names.iter().zip(vals).enumerate() {
            let y = r.y + 34.0 + i as f32 * 30.0;
            if y + 30.0 > r.b() {
                break;
            }
            let row = Rect::new(r.x + 5.0, y, r.w - 10.0, 30.0);
            if self.hover == Some(Hit::RunRow(i)) {
                p.rect(row, 8.0, H4);
            }
            self.hits.push((row, Hit::RunRow(i)));
            p.circle(r.x + 19.0, row.cy(), 3.0, alpha(MUTE, 0.6));
            p.text_mid(r.x + 37.0, row.cy(), n, &T13, alpha(FG, 0.85), Align::Left);
            let bx = r.r() - 133.0;
            let frac = if i >= 10 { 0.75 } else { 1.0 };
            p.rect(Rect::new(bx, row.cy() - 1.0, 64.0, 2.0), 1.0, LINE);
            p.rect(Rect::new(bx, row.cy() - 1.0, 64.0 * frac, 2.0), 1.0, alpha(FG, 0.45));
            p.text_mid(r.r() - 13.0, row.cy(), &format!("{:.3}", v), &M12, MUTE, Align::Right);
        }
    }

    fn draw_chart(&mut self, p: &mut Painter, r: Rect) {
        let v = &self.cview;
        let span = v.span();
        let right = format!("{} pts", group(N as u64));
        pane_header(p, r, "Loss · train", 1, Some(&right));
        let plot = r.pad(54.0, 40.0, 16.0, 46.0);
        self.chart_plot = plot;
        self.hits.push((plot, Hit::ChartPlot));
        let cols = plot.w.max(1.0) as usize;
        // per-column min/max from the LOD pyramid
        let mut ext: Vec<Option<[f32; 2]>> = Vec::with_capacity(cols);
        let ppc = span / cols as f64;
        let mut vis_lo = f32::INFINITY;
        let mut vis_hi = f32::NEG_INFINITY;
        if ppc >= 1.0 {
            for c in 0..cols {
                let a = v.x0 + c as f64 * ppc;
                let b = a + ppc;
                let ai = a.floor().max(0.0) as usize;
                let bi = b.ceil().max(0.0) as usize;
                let m = if a < 0.0 && b <= 0.0 { None } else { self.series.range_minmax(ai, bi) };
                if let Some(m) = m {
                    vis_lo = vis_lo.min(m[0]);
                    vis_hi = vis_hi.max(m[1]);
                }
                ext.push(m);
            }
        } else {
            let a = v.x0.floor().max(0.0) as usize;
            let b = (v.x1.ceil() as usize + 1).min(N);
            for &y in &self.series.y[a.min(N)..b.max(a.min(N))] {
                vis_lo = vis_lo.min(y);
                vis_hi = vis_hi.max(y);
            }
        }
        // smoothed y-range: follows the visible data, eased (no jumps while panning)
        if vis_lo.is_finite() {
            let pad = (vis_hi - vis_lo).max(0.02) * 0.08;
            let cv = &mut self.cview;
            cv.ylo_t = vis_lo - pad;
            cv.yhi_t = vis_hi + pad;
            let k = 0.25;
            cv.ylo += (cv.ylo_t - cv.ylo) * k;
            cv.yhi += (cv.yhi_t - cv.yhi) * k;
            if (cv.ylo - cv.ylo_t).abs() < 1e-4 * (cv.yhi_t - cv.ylo_t) {
                cv.ylo = cv.ylo_t;
            }
            if (cv.yhi - cv.yhi_t).abs() < 1e-4 * (cv.yhi_t - cv.ylo_t) {
                cv.yhi = cv.yhi_t;
            }
        }
        let v = &self.cview;
        let (ylo, yhi) = (v.ylo, v.yhi.max(v.ylo + 1e-4));
        let ymap = |y: f32| plot.b() - (y - ylo) / (yhi - ylo) * plot.h;
        let xmap = |x: f64| plot.x + ((x - v.x0) / span) as f32 * plot.w;
        // grid + y labels
        let ys = nice_step((yhi - ylo) as f64, 5);
        let mut yt = ((ylo as f64) / ys).ceil() * ys;
        while yt <= yhi as f64 {
            let py = ymap(yt as f32);
            p.hline(plot.x, plot.r(), py, alpha(LINE, 0.8));
            let dec = if ys < 0.01 { 3 } else if ys < 0.1 { 2 } else { 1 };
            p.text_mid(plot.x - 8.0, py, &format!("{:.*}", dec, yt), &M11, MUTE, Align::Right);
            yt += ys;
        }
        let xs = nice_step(span, ((plot.w / 110.0) as usize).max(2));
        let mut xt = (v.x0 / xs).ceil() * xs;
        while xt <= v.x1 {
            let px = xmap(xt);
            p.vline(px, plot.y, plot.b(), alpha(LINE, 0.5));
            p.text(px, plot.b() + 8.0, &fmt_steps(xt, xs), &M11, MUTE, Align::Center);
            xt += xs;
        }
        p.hline(plot.x, plot.r(), plot.b(), LINE);
        // series
        p.save();
        p.clip_to(plot);
        let col = SERIES[0];
        let lw = 1.3;
        if ppc >= 1.0 {
            let mut prev: Option<(f32, f32, f32)> = None;
            for (c, m) in ext.iter().enumerate() {
                let Some(m) = m else {
                    prev = None;
                    continue;
                };
                let x = plot.x + c as f32 + 0.5;
                let (ya, yb) = (ymap(m[1]), ymap(m[0]));
                p.line([x, ya], [x, yb.max(ya + 0.01)], lw, col);
                if let Some((px, pa, pb)) = prev {
                    // join to the previous column where the ranges don't overlap
                    if yb < pa {
                        p.line([px, pa], [x, yb], lw, col);
                    } else if ya > pb {
                        p.line([px, pb], [x, ya], lw, col);
                    }
                }
                prev = Some((x, ya, yb));
            }
        } else {
            let a = v.x0.floor().max(0.0) as usize;
            let b = (v.x1.ceil() as usize + 1).min(N);
            let pts: Vec<[f32; 2]> = (a..b).map(|i| [xmap(i as f64), ymap(self.series.y[i])]).collect();
            p.polyline(&pts, 1.5, col);
            if ppc < 0.08 {
                for q in &pts {
                    p.circle(q[0], q[1], 2.2, col);
                }
            }
        }
        p.restore();
        // readout
        let info = format!("{} – {} · {:.0} pts/px", fmt_steps(v.x0.max(0.0), span / 10.0), fmt_steps(v.x1.min(N as f64), span / 10.0), ppc.max(0.0));
        p.text_mid(r.r() - 12.0, r.b() - 12.0, &info, &M10, alpha(MUTE, 0.8), Align::Right);
        if r.w > 640.0 {
            p.text_mid(plot.x, r.b() - 12.0, "drag to pan · wheel to zoom · double-click resets", &T11, alpha(MUTE, 0.7), Align::Left);
        }
    }
}

pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
