//! Draws the mockup's own icon table (`IP`: Lucide-style SVG snippets) with the SDF
//! primitives. A tiny SVG subset: <path d> (M L H V C S A Z, absolute and relative),
//! <circle>, <rect rx>. Curves and arcs are flattened once and cached per icon.

use super::icon_data::IP;
use crate::gfx::paint::{Painter, Rect, Rgba};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::OnceLock;

enum Prim {
    Line(Vec<[f32; 2]>),
    Circle(f32, f32, f32, bool),
    RRect(f32, f32, f32, f32, f32),
}

fn attr(el: &str, name: &str) -> Option<String> {
    let key = format!(" {}=\"", name);
    let i = el.find(&key)? + key.len();
    let j = el[i..].find('"')? + i;
    Some(el[i..j].to_string())
}
fn num(el: &str, name: &str) -> f32 {
    attr(el, name).and_then(|s| s.parse().ok()).unwrap_or(0.0)
}

/// Split path data into commands and numbers ("1.5-2" and ".5.5" are two numbers each).
fn tokens(d: &str) -> Vec<Result<char, f32>> {
    let mut out = Vec::new();
    let b = d.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        if c.is_ascii_alphabetic() {
            out.push(Ok(c));
            i += 1;
        } else if c == '-' || c == '.' || c.is_ascii_digit() {
            let s = i;
            i += 1;
            let mut dot = c == '.';
            while i < b.len() {
                let ch = b[i] as char;
                if ch.is_ascii_digit() {
                    i += 1;
                } else if ch == '.' && !dot {
                    dot = true;
                    i += 1;
                } else if (ch == 'e' || ch == 'E') && i + 1 < b.len() {
                    i += 1;
                    if b[i] == b'-' {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            out.push(Err(d[s..i].parse().unwrap_or(0.0)));
        } else {
            i += 1;
        }
    }
    out
}

fn cubic(out: &mut Vec<[f32; 2]>, p0: [f32; 2], c1: [f32; 2], c2: [f32; 2], p3: [f32; 2]) {
    for k in 1..=10 {
        let t = k as f32 / 10.0;
        let u = 1.0 - t;
        let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        out.push([f(p0[0], c1[0], c2[0], p3[0]), f(p0[1], c1[1], c2[1], p3[1])]);
    }
}

/// SVG endpoint arc -> points (the spec's F.6.5 conversion).
#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Vec<[f32; 2]>, p0: [f32; 2], mut rx: f32, mut ry: f32, phi: f32, large: bool, sweep: bool, p1: [f32; 2]) {
    if rx.abs() < 1e-6 || ry.abs() < 1e-6 {
        out.push(p1);
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    let (s, c) = (phi.to_radians().sin(), phi.to_radians().cos());
    let dx = (p0[0] - p1[0]) / 2.0;
    let dy = (p0[1] - p1[1]) / 2.0;
    let x1 = c * dx + s * dy;
    let y1 = -s * dx + c * dy;
    let lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lam > 1.0 {
        rx *= lam.sqrt();
        ry *= lam.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let cx1 = co * rx * y1 / ry;
    let cy1 = -co * ry * x1 / rx;
    let cx = c * cx1 - s * cy1 + (p0[0] + p1[0]) / 2.0;
    let cy = s * cx1 + c * cy1 + (p0[1] + p1[1]) / 2.0;
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        a
    };
    let t1 = ang(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = ang((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    if !sweep && dt > 0.0 {
        dt -= 2.0 * PI;
    } else if sweep && dt < 0.0 {
        dt += 2.0 * PI;
    }
    let n = ((dt.abs() / (PI / 12.0)).ceil() as usize).max(2);
    for k in 1..=n {
        let t = t1 + dt * k as f32 / n as f32;
        let (x, y) = (rx * t.cos(), ry * t.sin());
        out.push([c * x - s * y + cx, s * x + c * y + cy]);
    }
}

fn parse_path(d: &str, prims: &mut Vec<Prim>) {
    let toks = tokens(d);
    let mut i = 0;
    let mut cur = [0.0f32; 2];
    let mut start = cur;
    let mut last_c2: Option<[f32; 2]> = None;
    let mut line: Vec<[f32; 2]> = Vec::new();
    let mut cmd = 'M';
    let flush = |line: &mut Vec<[f32; 2]>, prims: &mut Vec<Prim>| {
        if line.len() > 1 {
            prims.push(Prim::Line(std::mem::take(line)));
        } else {
            line.clear();
        }
    };
    let mut nums = |i: &mut usize, n: usize| -> Option<Vec<f32>> {
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            match toks.get(*i) {
                Some(Err(x)) => {
                    v.push(*x);
                    *i += 1;
                }
                _ => return None,
            }
        }
        Some(v)
    };
    while i < toks.len() {
        if let Ok(c) = toks[i] {
            cmd = c;
            i += 1;
            if c == 'Z' || c == 'z' {
                line.push(start);
                cur = start;
                flush(&mut line, prims);
                last_c2 = None;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { cur } else { [0.0, 0.0] };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let Some(v) = nums(&mut i, 2) else { break };
                flush(&mut line, prims);
                cur = [base[0] + v[0], base[1] + v[1]];
                start = cur;
                line.push(cur);
                cmd = if rel { 'l' } else { 'L' };
                last_c2 = None;
            }
            'L' => {
                let Some(v) = nums(&mut i, 2) else { break };
                cur = [base[0] + v[0], base[1] + v[1]];
                line.push(cur);
                last_c2 = None;
            }
            'H' => {
                let Some(v) = nums(&mut i, 1) else { break };
                cur = [if rel { cur[0] + v[0] } else { v[0] }, cur[1]];
                line.push(cur);
                last_c2 = None;
            }
            'V' => {
                let Some(v) = nums(&mut i, 1) else { break };
                cur = [cur[0], if rel { cur[1] + v[0] } else { v[0] }];
                line.push(cur);
                last_c2 = None;
            }
            'C' => {
                let Some(v) = nums(&mut i, 6) else { break };
                let c1 = [base[0] + v[0], base[1] + v[1]];
                let c2 = [base[0] + v[2], base[1] + v[3]];
                let p3 = [base[0] + v[4], base[1] + v[5]];
                if line.is_empty() {
                    line.push(cur);
                }
                cubic(&mut line, cur, c1, c2, p3);
                last_c2 = Some(c2);
                cur = p3;
            }
            'S' => {
                let Some(v) = nums(&mut i, 4) else { break };
                let c1 = match last_c2 {
                    Some(c) => [2.0 * cur[0] - c[0], 2.0 * cur[1] - c[1]],
                    None => cur,
                };
                let c2 = [base[0] + v[0], base[1] + v[1]];
                let p3 = [base[0] + v[2], base[1] + v[3]];
                if line.is_empty() {
                    line.push(cur);
                }
                cubic(&mut line, cur, c1, c2, p3);
                last_c2 = Some(c2);
                cur = p3;
            }
            'A' => {
                let Some(v) = nums(&mut i, 7) else { break };
                let p1 = [base[0] + v[5], base[1] + v[6]];
                if line.is_empty() {
                    line.push(cur);
                }
                arc(&mut line, cur, v[0], v[1], v[2], v[3] != 0.0, v[4] != 0.0, p1);
                cur = p1;
                last_c2 = None;
            }
            _ => {
                i += 1;
            }
        }
    }
    flush(&mut line, prims);
}

fn parse(svg: &str) -> Vec<Prim> {
    let mut prims = Vec::new();
    for el in svg.split('<').filter(|e| !e.trim().is_empty()) {
        let el = format!(" {}", el);
        if el.starts_with(" path") {
            if let Some(d) = attr(&el, "d") {
                parse_path(&d, &mut prims);
            }
        } else if el.starts_with(" circle") {
            let filled = attr(&el, "fill").map(|f| f != "none").unwrap_or(false);
            prims.push(Prim::Circle(num(&el, "cx"), num(&el, "cy"), num(&el, "r"), filled));
        } else if el.starts_with(" rect") {
            prims.push(Prim::RRect(num(&el, "x"), num(&el, "y"), num(&el, "width"), num(&el, "height"), num(&el, "rx")));
        }
    }
    prims
}

fn cache() -> &'static HashMap<&'static str, Vec<Prim>> {
    static C: OnceLock<HashMap<&'static str, Vec<Prim>>> = OnceLock::new();
    C.get_or_init(|| IP.iter().map(|(n, s)| (*n, parse(s))).collect())
}

pub fn has(name: &str) -> bool {
    cache().contains_key(name)
}

/// Draw icon `name` with its top-left at (x, y), `s` px square, stroke 1.5 units.
pub fn icon(p: &mut Painter, name: &str, x: f32, y: f32, s: f32, c: Rgba) {
    let Some(prims) = cache().get(name) else { return };
    let k = s / 24.0;
    let w = (1.5 * k).max(0.9);
    let q = |v: [f32; 2]| [x + v[0] * k, y + v[1] * k];
    for pr in prims {
        match pr {
            Prim::Line(pts) => {
                let v: Vec<[f32; 2]> = pts.iter().map(|&v| q(v)).collect();
                p.polyline(&v, w, c);
            }
            Prim::Circle(cx, cy, r, filled) => {
                let [px, py] = q([*cx, *cy]);
                if *filled {
                    p.circle(px, py, r * k, c);
                } else {
                    p.arc(px, py, r * k, w, 0.0, 2.0 * PI, c);
                }
            }
            Prim::RRect(rx, ry, rw, rh, rr) => {
                let [px, py] = q([*rx, *ry]);
                let r = Rect::new(px - w * 0.5, py - w * 0.5, rw * k + w, rh * k + w);
                p.rect_border(r, rr * k + w * 0.5, [0.0; 4], w, c);
            }
        }
    }
}

/// The 8 machine icons (MICONS) and their labels.
pub const MICONS: [(&str, &str); 8] = [
    ("server", "Server"),
    ("chip", "GPU box"),
    ("monitor", "Desktop"),
    ("laptop", "Laptop"),
    ("cloud", "Cluster or cloud"),
    ("box", "Container or small board"),
    ("rocket", "Rocket"),
    ("zap", "Zap"),
];
