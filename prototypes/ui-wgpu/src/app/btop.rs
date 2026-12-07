//! Static btop-like text art, ported from the mockup's drawBtop: cpu box with a scrolling graph,
//! mem/net boxes, proc table with one highlighted row; sized to the pane in character cells.
//! JetBrains Mono has no braille, so the graph uses block glyphs (▂▄▆█) instead of ⣀⣤⣶⣿.

use super::model::Mach;
use super::term::ansi;
use crate::gfx::paint::{alpha, Align, Painter, Rect};
use crate::gfx::text::{Font, TStyle};
use std::collections::VecDeque;

pub const BM: TStyle = TStyle::new(Font::Mono, 12.0).lh(16.2);
const CW: f32 = 7.2;
const FGC: u8 = 255;

type Row = Vec<(String, u8)>;

fn vis(r: &Row) -> usize {
    r.iter().map(|x| x.0.chars().count()).sum()
}
fn a(c: u8, t: &str) -> (String, u8) {
    (t.to_string(), c)
}
fn pad(mut r: Row, n: usize) -> Row {
    let v = vis(&r);
    if v < n {
        r.push((" ".repeat(n - v), FGC));
    }
    r
}
fn gc(f: f32) -> u8 {
    if f < 0.5 { 2 } else if f < 0.8 { 3 } else { 1 }
}
fn meter(f: f32, n: usize) -> Row {
    let on = (f.clamp(0.0, 1.0) * n as f32).round() as usize;
    (0..n).map(|i| if i < on { a(gc(i as f32 / n as f32), "■") } else { a(8, "■") }).collect()
}
fn bx(num: &str, t: &str, col: u8, w: usize, lines: Vec<Row>, right: Row) -> Vec<Row> {
    let mut out = Vec::new();
    let dash = w.saturating_sub(4 + num.chars().count() + t.chars().count() + vis(&right)).max(1);
    let mut top = vec![a(col, "╭─"), a(1, num), a(FGC, t), a(col, &"─".repeat(dash))];
    top.extend(right);
    top.push(a(col, "─╮"));
    out.push(top);
    for l in lines {
        let mut r = vec![a(col, "│")];
        r.extend(pad(l, w.saturating_sub(2)));
        r.push(a(col, "│"));
        out.push(r);
    }
    out.push(vec![a(col, &format!("╰{}╯", "─".repeat(w.saturating_sub(2))))]);
    out
}
fn graph(d: &VecDeque<f32>, w: usize, rows: usize) -> Vec<Row> {
    let mn = d.iter().cloned().fold(f32::MAX, f32::min);
    let mx = d.iter().cloned().fold(f32::MIN, f32::max);
    let n = d.len();
    let pts: Vec<f32> = (0..w)
        .map(|i| {
            let x = i as f32 / (w.max(2) - 1) as f32 * (n - 1) as f32;
            let a0 = x.floor() as usize;
            let b0 = (a0 + 1).min(n - 1);
            let v = d[a0] + (d[b0] - d[a0]) * (x - a0 as f32);
            (v - mn) / if mx > mn { mx - mn } else { 1.0 } * 0.75 + 0.15
        })
        .collect();
    (0..rows)
        .map(|r| {
            let lv = rows - 1 - r;
            let s: String = pts
                .iter()
                .map(|v| {
                    let h = v * rows as f32 * 4.0 - lv as f32 * 4.0;
                    if h <= 0.0 { ' ' } else if h >= 4.0 { '█' } else { ['▂', '▄', '▆', '█'][(h.ceil() as usize).clamp(1, 4) - 1] }
                })
                .collect();
            vec![a(gc(lv as f32 / (rows.max(2) - 1) as f32), &s)]
        })
        .collect()
}
fn lpad(s: String, n: usize) -> String {
    format!("{:>w$}", s, w = n)
}
fn rpad(s: &str, n: usize) -> String {
    let t: String = s.chars().take(n).collect();
    format!("{:<w$}", t, w = n)
}

/// `class`: 0 S (cpu box only), 1 M (the mockup), 2 L (all boxes, taller cpu history, more procs).
pub fn draw(p: &mut Painter, m: &Mach, net: &VecDeque<f32>, r: Rect, class: u8) {
    if r.w < 160.0 {
        return;
    }
    let w = (((r.w - 24.0) / CW).floor() as usize).max(if class == 0 { 24 } else { 40 });
    let hh = (((r.h - 10.0) / BM.line_h).floor() as usize).max(14);
    let g = match class {
        0 => hh.saturating_sub(3).clamp(2, 12),
        2 => ((hh as i32 - 14) / 2).clamp(2, 10) as usize,
        _ => ((hh as i32 - 14) / 2).clamp(2, 5) as usize,
    };
    let side = w >= 56;
    let gw = w - 2 - if side { 23 } else { 0 };
    let gl = graph(&m.hist[0], gw, g);
    let st: Vec<Row> = m
        .m
        .iter()
        .map(|x| {
            let mut row = vec![a(FGC, " ")];
            row.extend(pad(vec![a(FGC, &x.name.chars().take(8).collect::<String>())], 9));
            row.extend(meter(x.val / x.max, 7));
            row.push(a(FGC, " "));
            row.push(a(7, &lpad(format!("{:.0}{}", x.val, if x.unit == "%" { "%" } else { "" }), 4)));
            row
        })
        .collect();
    let cpu_lines: Vec<Row> = gl
        .into_iter()
        .enumerate()
        .map(|(i, mut l)| {
            if side {
                l.push(a(FGC, " "));
                if let Some(s) = st.get(i) {
                    l.extend(s.clone());
                }
            }
            l
        })
        .collect();
    let cpu = bx("¹", "cpu", 2, w, cpu_lines, vec![a(2, "┤"), a(FGC, "1000ms"), a(2, "├")]);
    let w1 = w / 2;
    let w2 = w - w1;
    let mm = m.m.iter().find(|x| x.name == "Memory").unwrap_or(&m.m[1]);
    let mf = (mm.val / mm.max).min(1.0);
    let mw = w1.saturating_sub(17).max(4);
    let pct = |f: f32| lpad(format!("{:.0}%", f * 100.0), 4);
    let line = |label: &str, f: f32| {
        let mut r = vec![a(FGC, label)];
        r.extend(meter(f, mw));
        r.push(a(FGC, " "));
        r.push(a(7, &pct(f)));
        r
    };
    let mem = bx(
        "²",
        "mem",
        3,
        w1,
        vec![
            vec![a(FGC, " "), a(FGC, "Total:"), a(FGC, &format!(" {}", lpad(format!("{} GiB", m.mt), w1.saturating_sub(10))))],
            line(" Used: ", mf),
            line(" Free: ", 1.0 - mf),
            line(" Disk: ", m.disk / 100.0),
        ],
        vec![],
    );
    let nv = *net.back().unwrap_or(&1.0);
    let mut nl = graph(net, w2.saturating_sub(2), 3);
    nl.push(vec![a(FGC, " "), a(2, "▼"), a(FGC, &format!(" {:.1} MiB/s  ", nv)), a(1, "▲"), a(FGC, &format!(" {:.1} MiB/s", nv / 5.0))]);
    let net_b = bx("³", "net", 4, w2, nl, vec![]);
    // procs
    let mut pr: Vec<(u32, String, String, f32)> = m
        .procs
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let job = q.name.len() > 3 && q.name.rsplit_once("-s").map(|(_, d)| d.chars().all(|c| c.is_ascii_digit())).unwrap_or(false);
            let prog = if job || q.name == "hf-eval" { "python3".to_string() } else { q.name.to_string() };
            let cmd = if job {
                let (arm, seed) = q.name.rsplit_once("-s").unwrap();
                format!("train.py --arm {} --seed {}", arm, seed)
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
    let cw = w.saturating_sub(32).max(6);
    let prows = (hh as i32 - (g as i32 + 2) - 6 - 3).max(1) as usize;
    let mut pl: Vec<Row> = vec![vec![a(FGC, &format!("{}{}{}{}", rpad(" Pid", 8), rpad("Program", 12), rpad("Command", cw), lpad("Cpu%".into(), 7)))]];
    for (pid, prog, cmd, share) in pr.iter().take(prows) {
        let t = format!(" {}{}{}{}", rpad(&pid.to_string(), 7), rpad(prog, 12), rpad(&cmd.chars().take(cw - 1).collect::<String>(), cw), lpad(format!("{:.1}", share), 7));
        pl.push(vec![a(if *share > 20.0 { 3 } else { 7 }, &t)]);
    }
    let proc_b = bx("⁴", "proc", 1, w, pl, vec![a(1, "┤"), a(FGC, "↑↓ select"), a(1, "├")]);
    let hl_row = if class == 0 { usize::MAX } else { cpu.len() + mem.len() + 2 }; // first proc row
    let cpu_n = cpu.len();
    let mut rows: Vec<Row> = cpu;
    for (i, l) in mem.into_iter().enumerate() {
        let mut l = l;
        if let Some(n) = net_b.get(i) {
            l.extend(n.clone());
        }
        rows.push(l);
    }
    if class == 0 {
        rows.truncate(cpu_n);
    } else {
        rows.extend(proc_b);
    }
    let x0 = r.x + 12.0;
    let y0 = r.y + 6.0;
    for (i, row) in rows.iter().take(hh).enumerate() {
        let y = y0 + i as f32 * BM.line_h;
        if i == hl_row {
            p.rect(Rect::new(x0 + CW, y, (w - 2) as f32 * CW, BM.line_h), 0.0, alpha(ansi(4), 0.32));
        }
        let mut col = 0usize;
        for (t, c) in row {
            let n = t.chars().count();
            if !t.trim().is_empty() {
                let color = if i == hl_row && *c != 1 { ansi(FGC) } else { ansi(*c) };
                p.text(x0 + col as f32 * CW, y, t, &BM, color, Align::Left);
            }
            col += n;
        }
    }
}
