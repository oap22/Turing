//! The Panes view: machine sections side by side, each with a split tree of panes
//! (Health, Runs, Chart, btop, Terminal), the pane chrome (title bar, hover tools, focus edge,
//! dimming) and the per-pane animations (split-in, close, zoom, morph, stagger).

use super::chart::{self, fmt_count, nice_step, ColVal};
use super::model::Mach;
use super::theme::*;
use super::tree::{dur, Kind, Pid, WS_PANES};
use super::{btop, icons, term, App, Hit, Tool};
use crate::gfx::anim::{ease, lerp};
use crate::gfx::paint::{alpha, mix, Align, Painter, Rect, Rgba};
use std::collections::VecDeque;
use std::f32::consts::PI;

pub const PLOT_L: f32 = 52.0;
pub const PLOT_R: f32 = 14.0;
pub const PLOT_T: f32 = 30.0;
pub const PLOT_B: f32 = 24.0;
const HEAD: f32 = 34.0;
const ADD_W: f32 = 36.0;
const GAP: f32 = 10.0;

/// The mockup's lvl(): warning-type metrics go green/yellow/red by fill, others use c3.
fn lvl(f: f32, name: &str) -> Rgba {
    let warn = matches!(name, "Memory" | "Temp" | "Power" | "Disk");
    if !warn {
        C3()
    } else if f < 0.7 {
        OK()
    } else if f < 0.9 {
        RUN()
    } else {
        BAD()
    }
}

fn sparkline(p: &mut Painter, r: Rect, data: &VecDeque<f32>) {
    if data.len() < 2 {
        return;
    }
    let mn = data.iter().cloned().fold(f32::MAX, f32::min);
    let mx = data.iter().cloned().fold(f32::MIN, f32::max);
    let rg = if mx > mn { mx - mn } else { 1.0 };
    let n = data.len();
    let pts: Vec<[f32; 2]> = data.iter().enumerate().map(|(i, v)| [r.x + r.w * i as f32 / (n - 1) as f32, r.y + r.h - 2.0 - (v - mn) / rg * (r.h - 4.0)]).collect();
    let c = alpha(C3(), 0.12);
    p.area(&pts, r.b(), c, c);
    p.polyline(&pts, 1.5, C3());
}

/// A soft glow under a polyline: a triangle strip, opaque-ish at the centre, 0 at the edges.
fn glow(p: &mut Painter, pts: &[[f32; 2]], half: f32, c: Rgba) {
    if pts.len() < 2 {
        return;
    }
    let edge = alpha(c, 0.0);
    let normal = |i: usize| -> [f32; 2] {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(pts.len() - 1)];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt().max(1e-4);
        [-dy / l * half, dx / l * half]
    };
    let mut prev = (pts[0], normal(0));
    for i in 1..pts.len() {
        let cur = (pts[i], normal(i));
        let (a, na) = prev;
        let (b, nb) = cur;
        for s in [1.0f32, -1.0] {
            let ao = [a[0] + na[0] * s, a[1] + na[1] * s];
            let bo = [b[0] + nb[0] * s, b[1] + nb[1] * s];
            p.tri(a, b, bo, c, c, edge);
            p.tri(a, bo, ao, c, edge, edge);
        }
        prev = cur;
    }
}

/// Dashed rounded outline (the "add section" column). The SDF shader has no dashes, so: rects.
fn dashed(p: &mut Painter, r: Rect, rad: f32, c: Rgba) {
    let (d, g) = (4.0f32, 3.0f32);
    let mut x = r.x + rad;
    while x < r.r() - rad {
        let w = d.min(r.r() - rad - x);
        p.rect(Rect::new(x, r.y, w, 1.0), 0.0, c);
        p.rect(Rect::new(x, r.b() - 1.0, w, 1.0), 0.0, c);
        x += d + g;
    }
    let mut y = r.y + rad;
    while y < r.b() - rad {
        let h = d.min(r.b() - rad - y);
        p.rect(Rect::new(r.x, y, 1.0, h), 0.0, c);
        p.rect(Rect::new(r.r() - 1.0, y, 1.0, h), 0.0, c);
        y += d + g;
    }
    for (cx, cy, st) in [(r.x + rad, r.y + rad, 1.5 * PI), (r.r() - rad, r.y + rad, 0.0), (r.r() - rad, r.b() - rad, 0.5 * PI), (r.x + rad, r.b() - rad, PI)] {
        p.arc(cx, cy, rad - 0.5, 1.0, st + 0.3, 0.9, c);
    }
}

impl App {
    pub fn draw_panes(&mut self, p: &mut Painter, area: Rect) {
        let now = self.now;
        let div0 = self.sh.dividers.len();
        // ---- sections, side by side (flex with animated grows; hidden ones also lose their gap)
        let n = self.sh.sections.len();
        // phone width: only the focused pane's section is shown (no animation)
        let narrow_sec = if self.narrow { self.sh.try_pane(self.sh.focus).map(|p| p.sec) } else { None };
        let grows: Vec<f32> = self
            .sh
            .sections
            .iter()
            .enumerate()
            .map(|(i, s)| match narrow_sec {
                _ if s.ws != WS_PANES => 0.0,
                Some(ns) => if i == ns { s.base } else { 0.0 },
                None => s.grow.get(now).max(0.0),
            })
            .collect();
        let gapf: Vec<f32> = self.sh.sections.iter().zip(&grows).map(|(s, g)| (g / s.base).clamp(0.0, 1.0)).collect();
        let gaps: f32 = gapf.iter().map(|g| g * GAP).sum();
        let add_w = if self.narrow { -GAP } else { ADD_W };
        let free = (area.w - add_w - gaps).max(0.0);
        let sum: f32 = grows.iter().sum::<f32>().max(1e-6);
        let mut x = area.x;
        for i in 0..n {
            let w = free * grows[i] / sum;
            let r = Rect::new(x, area.y, w, area.h);
            self.sh.sections[i].head = Rect::new(r.x, r.y, r.w, HEAD);
            self.sh.sections[i].area = Rect::new(r.x, r.y + HEAD, r.w, r.h - HEAD);
            x += w + gapf[i] * GAP;
        }
        // add-section column
        let add = Rect::new(area.r() - ADD_W, area.y + HEAD, ADD_W, area.h - HEAD);
        if !self.narrow {
            self.draw_add_column(p, add);
        }

        let zoomed = self.sh.zoom;
        let zt = self.sh.zoom_t.get(now);
        let zf = self.sh.zoom_fade.get(now);
        for si in 0..n {
            let sec_op = self.sh.sections[si].op.get(now);
            let hr = self.sh.sections[si].head;
            if self.sh.sections[si].ws != WS_PANES || hr.w < 2.0 || sec_op <= 0.001 {
                continue;
            }
            p.save();
            p.opacity *= sec_op;
            p.clip_to(Rect::new(hr.x - 2.0, hr.y, hr.w + 4.0, area.h));
            self.draw_section_head(p, si, hr);
            p.opacity *= self.sh.sections[si].area_op.get(now);
            self.draw_section_body(p, si, zoomed, zf, sec_op > 0.5);
            p.restore();
        }
        self.draw_divider_handles(p, div0);
        // zoomed pane on top (layer 1, so it covers the other panes' text too)
        if let Some(z) = zoomed {
            if self.sh.sections[self.sh.pane(z).sec].ws == WS_PANES {
                self.draw_zoomed(p, z, zt);
            }
        }
    }

    /// Lay out one section's tree in its area and draw its panes (not the zoomed one).
    pub fn draw_section_body(&mut self, p: &mut Painter, si: usize, zoomed: Option<Pid>, zf: f32, live: bool) {
        let now = self.now;
        let ar = self.sh.sections[si].area;
        let root = self.sh.sections[si].root;
        self.sh.layout(root, ar, now);
        let mut ids = Vec::new();
        self.sh.panes_in(root, &mut ids);
        let has_zoom = zoomed.map(|z| self.sh.pane(z).sec == si).unwrap_or(false);
        for id in ids {
            if Some(id) == zoomed {
                continue;
            }
            let r = self.sh.pane(id).rect;
            let a = if has_zoom { 1.0 - zf } else { 1.0 };
            self.draw_pane_animated(p, id, r, a, a > 0.5 && live);
        }
    }

    /// Divider hit rects (and the hover handle) for dividers laid out since index `from`.
    pub fn draw_divider_handles(&mut self, p: &mut Painter, from: usize) {
        let divs: Vec<_> = self.sh.dividers[from.min(self.sh.dividers.len())..].to_vec();
        for (r, nid, k, dir) in divs {
            let h = Hit::Divider(nid, k);
            if self.hover == Some(h) || matches!(self.drag_divider(), Some((a, b)) if a == nid && b == k) {
                let hr = if dir == super::tree::Dir::Row { Rect::new(r.cx() - 1.0, r.cy() - 14.0, 2.0, 28.0) } else { Rect::new(r.cx() - 14.0, r.cy() - 1.0, 28.0, 2.0) };
                p.rect(hr, 1.0, LINE());
            }
            self.hits.push((r, h));
        }
    }

    /// The zoomed pane grows from its rect to its section's area, in layer 1 (above the
    /// other panes' text).
    pub fn draw_zoomed(&mut self, p: &mut Painter, z: Pid, zt: f32) {
        let now = self.now;
        let pane = self.sh.pane(z);
        let si = pane.sec;
        let from = pane.rect;
        let to = self.sh.sections[si].area;
        let r = Rect::new(lerp(from.x, to.x, zt), lerp(from.y, to.y, zt), lerp(from.w, to.w, zt), lerp(from.h, to.h, zt));
        p.save();
        p.layer(1);
        p.opacity *= self.sh.sections[si].op.get(now) * self.sh.sections[si].area_op.get(now);
        self.draw_pane_animated(p, z, r, 1.0, true);
        p.restore();
    }

    fn draw_add_column(&mut self, p: &mut Painter, add: Rect) {
        let hov = self.hover == Some(Hit::AddSec);
        if hov {
            p.rect(add, 12.0, H6());
        }
        dashed(p, add, 12.0, LINE());
        icons::plus(p, add.cx(), add.cy(), 16.0, if hov { FG() } else { MUTE() });
        self.hits.push((add, Hit::AddSec));
    }

    fn drag_divider(&self) -> Option<(usize, usize)> {
        match &self.drag {
            Some(super::Drag::Divider { node, k, .. }) => Some((*node, *k)),
            _ => None,
        }
    }

    fn draw_section_head(&mut self, p: &mut Painter, si: usize, hr: Rect) {
        let m = &self.world.machs[self.sh.sections[si].machine];
        let cy = hr.cy();
        let nw = p.measure(m.name, &T13M)[0];
        let chip = Rect::new(hr.x + 4.0, cy - 14.0, 8.0 + 16.0 + 8.0 + nw + 8.0 + 7.0 + 8.0 + 12.0 + 10.0, 28.0);
        if self.hover == Some(Hit::SecChip(si)) {
            p.rect(chip, 8.0, H8());
        }
        icons::machine(p, m.icon, chip.x + 8.0, cy - 8.0, 16.0, FG());
        let tx = chip.x + 32.0;
        p.text_mid(tx, cy, m.name, &T13M, FG(), Align::Left);
        let dx = tx + nw + 8.0 + 3.5;
        p.circle(dx, cy, 6.5, alpha(OK(), 0.18));
        p.circle(dx, cy, 3.5, OK());
        icons::chevron(p, dx + 3.5 + 8.0 + 6.0, cy, 12.0, MUTE());
        p.text_mid(chip.r() + 8.0, cy, &m.head(), &M12, MUTE(), Align::Left);
        self.hits.push((chip, Hit::SecChip(si)));
    }

    /// Draw a pane with its entrance/exit animation. Closing (scale) and stagger (blur) go
    /// through an offscreen sprite: glyphon text can't be scaled or blurred in place.
    pub fn draw_pane_animated(&mut self, p: &mut Painter, id: Pid, r: Rect, a: f32, live: bool) {
        let now = self.now;
        let pane = self.sh.pane(id);
        let mut op = a * pane.enter.get(now);
        let mut scale = 1.0;
        let mut dy = 0.0;
        let mut blur = 0.0;
        let mut sprite = false;
        if let Some(t0) = pane.closing {
            let t = (((now - t0) as f32) / dur::CLOSE).clamp(0.0, 1.0);
            op *= 1.0 - t;
            scale = 1.0 - 0.03 * ease(t);
            sprite = true;
        }
        if let Some(t0) = pane.stag {
            let t = (((now - t0) as f32) / dur::IN).clamp(0.0, 1.0);
            let e = ease(t);
            op *= e.clamp(0.0, 1.0);
            dy = 10.0 * (1.0 - e);
            blur = 6.0 * (1.0 - t);
            sprite = true;
        }
        if op <= 0.002 || r.w < 1.0 || r.h < 1.0 {
            return;
        }
        let live = live && pane.closing.is_none();
        if !sprite {
            p.save();
            p.opacity *= op;
            self.draw_pane(p, id, r, live);
            p.restore();
            return;
        }
        let m = 16.0;
        let hits = self.hits.len();
        let s = p.begin_sprite(r.w + 2.0 * m, r.h + 2.0 * m);
        self.draw_pane(p, id, Rect::new(m, m, r.w, r.h), false);
        p.end_sprite();
        self.hits.truncate(hits);
        p.draw_sprite_blur(s, r.cx(), r.cy() + dy, 0.0, scale, op, blur);
        if live {
            // still clickable while it fades in
            self.hits.push((r, Hit::Pane(id)));
        }
    }

    pub fn draw_pane(&mut self, p: &mut Painter, id: Pid, r: Rect, live: bool) {
        let now = self.now;
        let hits0 = self.hits.len();
        let (f, hov, kind, body_op, sec) = {
            let pn = self.sh.pane(id);
            (pn.focus_f.get(now), pn.hover_f.get(now), pn.kind, pn.body.get(now), pn.sec)
        };
        let machine = self.sh.sections[sec].machine;
        // focus edge (1.5 px outside) and dimmed fill, both crossfade with focus
        if f > 0.0 {
            p.rect_border(Rect::new(r.x - 1.5, r.y - 1.5, r.w + 3.0, r.h + 3.0), 13.5, [0.0; 4], 1.5, alpha(FOCUS(), f));
        }
        let bg = mix(mix(PANE(), BG(), 0.3), PANE(), f);
        p.rect_border(r, 12.0, bg, 1.0, LINE());
        self.hits.push((r, Hit::Pane(id)));
        p.save();
        p.clip_to(r);
        // title bar
        let tc = mix(MUTE(), FG(), f);
        let cy = r.y + 16.0;
        let ic = alpha(tc, 0.9);
        match kind {
            Kind::Health => icons::gauge(p, r.x + 12.0, cy - 7.0, 14.0, ic),
            Kind::Runs => icons::list(p, r.x + 12.0, cy - 7.0, 14.0, ic),
            Kind::Chart => icons::chart_icon(p, r.x + 12.0, cy - 7.0, 14.0, ic),
            Kind::Btop | Kind::Term => icons::term(p, r.x + 12.0, cy - 7.0, 14.0, ic),
            Kind::State => icons::pulse(p, r.x + 12.0, cy - 7.0, 14.0, ic),
            Kind::Batch => icons::grid(p, r.x + 12.0, cy - 7.0, 14.0, ic),
        }
        let title = match kind {
            Kind::Chart => format!("{}-s{}", chart::ARMS[self.world.arm], self.world.seed + 1),
            k => k.title().to_string(),
        };
        // tools (fade in on hover)
        let mut tools: Vec<Tool> = Vec::new();
        match kind {
            Kind::Health => tools.push(Tool::Btop),
            Kind::Btop => tools.push(Tool::Health),
            _ => {}
        }
        tools.extend([Tool::SplitRight, Tool::SplitDown, Tool::Zoom, Tool::Close]);
        let tw = tools.len() as f32 * 25.0;
        p.text_box(r.x + 34.0, cy - 8.0, (r.w - 34.0 - 8.0 - if hov > 0.0 { tw } else { 0.0 }).max(10.0), 1, &title, &T12M, tc);
        if hov > 0.0 || live {
            let mut x = r.r() - 6.0 - tw;
            for t in tools {
                let b = Rect::new(x, cy - 11.0, 24.0, 22.0);
                let bh = self.hover == Some(Hit::Tool(id, t));
                p.save();
                p.opacity *= hov;
                if bh {
                    p.rect(b, 6.0, H8());
                }
                let c = if bh { FG() } else { MUTE() };
                let (ix, iy) = (b.cx() - 7.0, b.cy() - 7.0);
                match t {
                    Tool::Btop => icons::term(p, ix, iy, 14.0, c),
                    Tool::Health => icons::gauge(p, ix, iy, 14.0, c),
                    Tool::SplitRight => icons::cols(p, ix, iy, 14.0, c),
                    Tool::SplitDown => icons::rows(p, ix, iy, 14.0, c),
                    Tool::Zoom => icons::maxi(p, ix, iy, 14.0, c),
                    Tool::Close => icons::cross(p, b.cx(), b.cy(), 14.0, c),
                }
                p.restore();
                // tools stay clickable at opacity 0, like CSS
                self.hits.push((b, Hit::Tool(id, t)));
                x += 25.0;
            }
        }
        // body
        let body = Rect::new(r.x, r.y + 32.0, r.w, (r.h - 32.0).max(0.0));
        p.save();
        p.opacity *= (0.5 + 0.5 * f) * body_op;
        p.clip_to(body);
        match kind {
            Kind::Health => self.draw_health(p, machine, body),
            Kind::Runs => self.draw_runs(p, id, machine, body),
            Kind::Chart => self.draw_chart(p, id, body),
            Kind::Btop => btop::draw(p, &self.world.machs[machine], &self.world.net[machine], body),
            Kind::Term => {
                let focused = self.sh.focus == id;
                term::draw(p, &self.sh.pane(id).term, body, focused);
            }
            Kind::State => self.draw_state(p, body),
            Kind::Batch => self.draw_batch(p, body),
        }
        p.restore();
        p.restore();
        if !live {
            self.hits.truncate(hits0);
        }
    }

    fn draw_health(&mut self, p: &mut Painter, mi: usize, body: Rect) {
        let m: &Mach = &self.world.machs[mi];
        let content = body.pad(14.0, 6.0, 14.0, 28.0 + 4.0);
        let compact = body.w - 28.0 <= 330.0;
        let rows: Vec<usize> = if compact { vec![0, 1, 2, 3] } else { vec![1, 2, 3] };
        let row_h = 38.0;
        let rows_h = rows.len() as f32 * row_h + (rows.len() as f32 - 1.0) * 10.0;
        let hx_h = if compact { rows_h } else { rows_h.max(104.0) };
        let hnow_h = 19.0 + m.procs.len() as f32 * 24.0;
        let total = hx_h + 14.0 + hnow_h;
        let top = content.y + ((content.h - total) * 0.5).max(0.0);
        let h0 = &m.m[0];
        if !compact {
            // hero ring
            let (cx, cy) = (content.x + 52.0, top + hx_h * 0.5);
            let hf = (h0.val / h0.max).min(1.0);
            p.arc(cx, cy, 45.5, 6.5, 0.0, PI * 2.0, LINE());
            p.arc(cx, cy, 45.5, 6.5, 0.0, PI * 2.0 * hf, lvl(hf, h0.name));
            let num = format!("{:.0}", h0.val);
            let nw = p.measure(&num, &M26)[0];
            let uw = p.measure(h0.unit, &T12)[0];
            let tx = cx - (nw + uw + 1.0) * 0.5;
            let ty = cy - 22.5;
            p.text(tx, ty, &num, &M26, FG(), Align::Left);
            p.text(tx + nw + 1.0, ty + 12.0, h0.unit, &T12, MUTE(), Align::Left);
            p.text(cx, ty + 30.0, h0.name, &T115, MUTE(), Align::Center);
        }
        let rx = if compact { content.x } else { content.x + 104.0 + 20.0 };
        let rw = content.r() - rx;
        let spark_w = (rw - 70.0 - 24.0 - 64.0).clamp(40.0, 96.0);
        let k_w = (rw - 70.0 - 24.0 - spark_w).max(0.0);
        let mut y = top + (hx_h - rows_h) * 0.5;
        for &i in &rows {
            let mt = &m.m[i];
            let frac = (mt.val / mt.max).min(1.0);
            p.text_box(rx, y, k_w.max(8.0), 1, mt.name, &T125M, FG());
            p.text_box(rx, y + 16.0, k_w.max(8.0), 1, &m.detail(i), &T115, MUTE());
            sparkline(p, Rect::new(rx + k_w + 12.0, y + 4.0, spark_w, 24.0), &m.hist[i]);
            let vr = rx + rw;
            let uw = p.text(vr, y + 11.0, mt.unit, &T11, MUTE(), Align::Right)[0];
            p.text(vr - uw - 2.0, y + 7.0, &format!("{:.0}", mt.val), &M15, FG(), Align::Right);
            let my = y + 35.0;
            p.rect(Rect::new(rx, my, rw, 3.0), 1.5, H6());
            p.rect(Rect::new(rx, my, rw * frac, 3.0), 1.5, lvl(frac, mt.name));
            y += row_h + 10.0;
        }
        // top jobs
        let hy = top + hx_h + 14.0;
        let lab = if h0.name.contains("CPU") { "TOP JOBS · SHARE OF CPU" } else { "TOP JOBS · SHARE OF GPU" };
        let lw = p.text(content.x, hy, lab, &T11M, MUTE(), Align::Left)[0];
        p.hline(content.x + lw + 10.0, content.r(), hy + 7.0, LINE());
        let mut y = hy + 19.0;
        for q in &m.procs {
            let cy = y + 12.0;
            p.circle(content.x + 4.0, cy, 3.0, if q.share > 5.0 { RUN() } else { OK() });
            let cols_w = content.w - 8.0 - 40.0 - if compact { 20.0 } else { 56.0 + 40.0 };
            let col = if compact { cols_w } else { cols_w * 0.5 };
            p.text_box(content.x + 18.0, cy - 8.0, col.max(8.0), 1, q.name, &M12, FG());
            if !compact {
                p.text_box(content.x + 18.0 + col + 10.0, cy - 8.0, col.max(8.0), 1, q.what, &T12, MUTE());
                let gx = content.r() - 40.0 - 10.0 - 56.0;
                p.rect(Rect::new(gx, cy - 2.0, 56.0, 4.0), 2.0, H6());
                p.rect(Rect::new(gx, cy - 2.0, 56.0 * q.share / 100.0, 4.0), 2.0, C3());
            }
            p.text_mid(content.r(), cy, &format!("{:.0}%", q.share), &M12, MUTE(), Align::Right);
            y += 24.0;
        }
        // footer
        let fy = body.b() - 16.0;
        p.circle(body.x + 17.0, fy, 3.0, OK());
        let ft = format!("Healthy · {} · up {}", m.jobs, m.up);
        let fw = p.text_mid(body.x + 28.0, fy, &ft, &T12, MUTE(), Align::Left)[0];
        let right = format!("{} · {}", h0.name, m.detail(0));
        let room = body.r() - 10.0 - (body.x + 28.0 + fw + 12.0);
        if room > 40.0 {
            let rw = p.measure(&right, &M11)[0].min(room);
            p.text_box(body.r() - 10.0 - rw, fy - 7.0, rw + 1.0, 1, &right, &M11, MUTE());
        }
    }

    fn draw_runs(&mut self, p: &mut Painter, id: Pid, mi: usize, body: Rect) {
        let rows = self.world.runs(mi);
        if rows.is_empty() {
            p.text_mid(body.cx(), body.cy(), &format!("No runs on {}", self.world.machs[mi].name), &T13, MUTE(), Align::Center);
            return;
        }
        let content_h = 2.0 + rows.len() as f32 * 30.0 + 8.0;
        let max_scroll = (content_h - body.h).max(0.0);
        let pane = self.sh.pane_mut(id);
        pane.scroll = pane.scroll.clamp(0.0, max_scroll);
        let scroll = pane.scroll;
        for (i, r) in rows.iter().enumerate() {
            let y = body.y + 2.0 + i as f32 * 30.0 - scroll;
            if y + 30.0 < body.y || y > body.b() {
                continue;
            }
            let row = Rect::new(body.x + 6.0, y, body.w - 12.0, 30.0);
            let sel = r.arm.is_some() && r.arm == Some(self.world.arm) && r.seed == self.world.seed;
            if sel {
                p.rect(row, 7.0, H11());
            } else if self.hover == Some(Hit::RunRow(id, i)) {
                p.rect(row, 7.0, H6());
            }
            self.hits.push((row.intersect(&body), Hit::RunRow(id, i)));
            let cy = row.cy();
            p.circle(row.x + 8.0 + 7.0, cy, 3.0, if r.running { RUN() } else { OK() });
            let vx = row.r() - 8.0;
            let pgx = vx - 46.0 - 10.0 - 64.0;
            let nx = row.x + 8.0 + 14.0 + 10.0;
            p.text_box(nx, cy - 9.0, (pgx - 10.0 - nx).max(8.0), 1, &r.name, &T13, FG());
            p.rect(Rect::new(pgx, cy - 1.5, 64.0, 3.0), 1.5, H8());
            p.rect(Rect::new(pgx, cy - 1.5, 64.0 * r.progress, 3.0), 1.5, alpha(FG(), 0.55));
            p.text_mid(vx, cy, &format!("{:.3}", r.val), &M12, MUTE(), Align::Right);
        }
    }

    fn draw_chart(&mut self, p: &mut Painter, id: Pid, body: Rect) {
        let arm = self.world.arm;
        let lens = [self.world.len[0], self.world.len[arm]];
        let plot = body.pad(PLOT_L, PLOT_T, PLOT_R, PLOT_B);
        let cols_n = plot.w.max(1.0) as usize;
        let (v, hover_x) = {
            let c = &mut self.sh.pane_mut(id).chart;
            c.plot = plot;
            (c.view, c.hover_x)
        };
        self.hits.push((Rect::new(plot.x, plot.y - PLOT_T, plot.w, plot.h + PLOT_T + PLOT_B), Hit::ChartPlot(id)));
        if plot.w < 10.0 || plot.h < 10.0 {
            return;
        }
        let mut cols: Vec<[ColVal; 2]> = std::mem::take(&mut self.col_buf);
        let (lo, hi) = chart::decimate(&self.world.series, v, cols_n, [0, arm], lens, &mut cols);
        let pad = (hi - lo).max(1e-3) * 0.04;
        let (tlo, thi) = (lo - pad, hi + pad);
        let (lo, hi) = {
            // y range follows the data, smoothed like the mockup (25 % per frame)
            let c = &mut self.sh.pane_mut(id).chart;
            if !c.yinit {
                c.ylo = tlo;
                c.yhi = thi;
                c.yinit = true;
            }
            c.ylo += (tlo - c.ylo) * 0.25;
            c.yhi += (thi - c.yhi) * 0.25;
            if (c.ylo - tlo).abs() < 1e-4 {
                c.ylo = tlo;
            }
            if (c.yhi - thi).abs() < 1e-4 {
                c.yhi = thi;
            }
            if c.ylo != tlo || c.yhi != thi {
                self.chart_settling = true;
            }
            (c.ylo, c.yhi.max(c.ylo + 1e-4))
        };
        let ymap = |y: f32| plot.y + (1.0 - (y - lo) / (hi - lo)) * plot.h;
        // four quiet grid lines + y labels
        for i in 0..=3 {
            let py = (plot.y + plot.h * i as f32 / 3.0).round();
            p.rect(Rect::new(plot.x, py, plot.w, 1.0), 0.0, alpha(LINE(), 0.7));
            let yv = lo + (hi - lo) * (1.0 - i as f32 / 3.0);
            p.text_mid(plot.x - 8.0, py, &format!("{:.2}", yv), &M11, MUTE(), Align::Right);
        }
        // x labels
        let step = nice_step(v.span(), (plot.w as f64 / 90.0).clamp(2.0, 5.0));
        let mut xv = (v.x0 / step).ceil() * step;
        while xv <= v.x1 + 1e-6 {
            let fx = ((xv - v.x0) / v.span()) as f32 * plot.w;
            p.text(plot.x + fx, body.b() - 18.0, &fmt_count(xv), &M11, MUTE(), Align::Center);
            xv += step;
        }
        let n = cols.len();
        let xs = |i: usize| plot.x + i as f32 + 0.5;
        p.save();
        p.clip_to(plot);
        let mut end = [None::<(usize, f32, f32)>; 2];
        for k in 0..2 {
            let col = ARM_COL[k];
            let band = alpha(col, 0.16);
            let mut line: Vec<[f32; 2]> = Vec::with_capacity(n);
            for i in 0..n {
                let Some((mn, mx, mean)) = cols[i][k] else { continue };
                if i + 1 < n {
                    if let Some((mn2, mx2, _)) = cols[i + 1][k] {
                        let (a0, b0, a1, b1) = (ymap(mx), ymap(mn), ymap(mx2), ymap(mn2));
                        p.tri([xs(i), a0], [xs(i + 1), a1], [xs(i + 1), b1], band, band, band);
                        p.tri([xs(i), a0], [xs(i + 1), b1], [xs(i), b0], band, band, band);
                    }
                }
                line.push([xs(i), ymap(mean)]);
                end[k] = Some((i, ymap(mean), mean));
            }
            glow(p, &line, 3.5, alpha(col, 0.10));
            p.polyline(&line, 2.0, col);
        }
        p.restore();
        // arm names at the right end of each line, nudged apart if they collide
        let names = [chart::ARMS[0], chart::ARMS[arm]];
        let mut ys = [end[0].map(|e| e.1).unwrap_or(plot.y), end[1].map(|e| e.1).unwrap_or(plot.y)];
        if (ys[0] - ys[1]).abs() < 16.0 && end[0].map(|e| e.0) == end[1].map(|e| e.0) {
            let mid = (ys[0] + ys[1]) * 0.5;
            let up = if ys[1] < ys[0] { 1 } else { 0 };
            ys[up] = mid - 9.0;
            ys[1 - up] = mid + 9.0;
        }
        for k in 0..2 {
            let Some((i, _, _)) = end[k] else { continue };
            let ex = xs(i);
            let tw = p.measure(names[k], &T12M)[0];
            if ex + 6.0 + tw < body.r() - 4.0 && i + 2 < n {
                p.text_mid(ex + 6.0, ys[k], names[k], &T12M, ARM_COL[k], Align::Left);
            } else {
                p.text_mid(plot.r() - 2.0, ys[k] - 13.0, names[k], &T12M, ARM_COL[k], Align::Right);
            }
        }
        // crosshair + dots, readout
        let mut readout: Option<(f64, [Option<f32>; 2])> = None;
        if let Some(hx) = hover_x {
            if n > 0 {
                let i = (hx.max(0.0) as usize).min(n - 1);
                let x = xs(i).round() + 0.5;
                p.rect(Rect::new(x - 0.5, plot.y, 1.0, plot.h), 0.0, alpha(FG(), 0.4));
                let mut vals = [None; 2];
                for k in 0..2 {
                    if let Some((_, _, mean)) = cols[i][k] {
                        vals[k] = Some(mean);
                        let y = ymap(mean);
                        p.circle(x, y, 5.5, PANE());
                        p.circle(x, y, 3.5, ARM_COL[k]);
                    }
                }
                readout = Some((v.x0 + (i as f64 + 0.5) * v.span() / n as f64, vals));
            }
        }
        let (step_at, vals) = readout.unwrap_or((v.x1.min(lens[1] as f64), [end[0].map(|e| e.2), end[1].map(|e| e.2)]));
        let sw = p.text_mid(plot.x, body.y + 12.0, &fmt_count(step_at.round()), &M12, MUTE(), Align::Left)[0];
        if let (Some(a), Some(b)) = (vals[0], vals[1]) {
            let d = b - a;
            p.text_mid(plot.x + sw + 14.0, body.y + 12.0, &format!("Δ {}{:.3}", if d >= 0.0 { "+" } else { "−" }, d.abs()), &M12, FG(), Align::Left);
        }
        self.col_buf = cols;
    }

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
