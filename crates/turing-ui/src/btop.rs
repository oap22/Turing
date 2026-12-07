//! Static btop text art, a port of the mockup's `drawBtop` (cpu box with a graph
//! that scrolls as the history moves, mem/net boxes, proc table with one
//! highlighted row), sized to the pane in character cells.
//!
//! Change from the mockup: the graphs use the 1/8 block characters (▁..█)
//! instead of braille, because JetBrains Mono has no braille glyphs and a
//! fallback font would break the monospace grid.

use crate::data::Machine;
use crate::panes::{Line, Seg, seg};
use crate::theme::{ANSI, FG, PANE};

const CW: f32 = 7.2; // JetBrains Mono 12 px advance
const LH: f32 = 16.2; // line height (1.35)

fn a(i: usize, t: impl Into<String>) -> Seg {
    seg(t, ANSI[i])
}
fn f(t: impl Into<String>) -> Seg {
    seg(t, FG)
}
fn vis(l: &Line) -> usize {
    l.iter().map(|s| s.text.chars().count()).sum()
}
fn pad(mut l: Line, n: usize) -> Line {
    let v = vis(&l);
    if v < n {
        l.push(f(" ".repeat(n - v)));
    }
    l
}
fn cat(mut a: Line, b: Line) -> Line {
    a.extend(b);
    a
}
fn gc(x: f32) -> usize {
    if x < 0.5 {
        2
    } else if x < 0.8 {
        3
    } else {
        1
    }
}
fn meter(x: f32, n: usize) -> Line {
    let on = (x.clamp(0.0, 1.0) * n as f32).round() as usize;
    (0..n).map(|i| if i < on { a(gc(i as f32 / n as f32), "■") } else { a(8, "■") }).collect()
}
fn bx(num: &str, t: &str, col: usize, w: usize, lines: Vec<Line>, right: Line) -> Vec<Line> {
    let dashes = w as isize - 4 - num.chars().count() as isize - t.chars().count() as isize - vis(&right) as isize;
    let mut top = vec![a(col, "╭─"), a(1, num), f(t), a(col, "─".repeat(dashes.max(1) as usize))];
    top.extend(right);
    top.push(a(col, "─╮"));
    let mut out = vec![top];
    for l in lines {
        let mut row = vec![a(col, "│")];
        row.extend(pad(l, w - 2));
        row.push(a(col, "│"));
        out.push(row);
    }
    out.push(vec![a(col, format!("╰{}╯", "─".repeat(w - 2)))]);
    out
}
fn graph(d: &[f32], w: usize, rows: usize) -> Vec<Line> {
    const B: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    let mn = d.iter().copied().fold(f32::MAX, f32::min);
    let mx = d.iter().copied().fold(f32::MIN, f32::max);
    let r = if mx - mn > 0.0 { mx - mn } else { 1.0 };
    let pts: Vec<f32> = (0..w)
        .map(|i| {
            let x = i as f32 / (w.max(2) - 1) as f32 * (d.len() - 1) as f32;
            let (lo, hi) = (x.floor() as usize, (x.floor() as usize + 1).min(d.len() - 1));
            ((d[lo] + (d[hi] - d[lo]) * (x - lo as f32)) - mn) / r * 0.75 + 0.15
        })
        .collect();
    (0..rows)
        .map(|row| {
            let lv = rows - 1 - row;
            let s: String = pts
                .iter()
                .map(|v| {
                    let h = v * rows as f32 * 8.0 - lv as f32 * 8.0;
                    B[h.ceil().clamp(0.0, 8.0) as usize]
                })
                .collect();
            vec![a(gc(lv as f32 / (rows.max(2) - 1) as f32), s)]
        })
        .collect()
}
fn trunc(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
fn pad_end(s: &str, n: usize) -> String {
    format!("{s:<n$}")
}
fn pad_start(s: &str, n: usize) -> String {
    format!("{s:>n$}")
}

/// Mix `ANSI[4]` at 32 % over the pane, for the highlighted proc row.
fn sel_bg() -> u32 {
    let ch = |v: u32, s: u32| ((v >> s) & 0xff) as f32;
    let m = |s: u32| (ch(PANE, s) + (ch(ANSI[4], s) - ch(PANE, s)) * 0.32).round() as u32;
    (m(16) << 16) | (m(8) << 8) | m(0)
}

/// PANES.md: S is the cpu box only, M the mockup, L all boxes with a taller cpu history
/// and more proc rows. The font never scales.
pub fn lines(m: &Machine, net: &[f32], w_px: f32, h_px: f32, sz: crate::sized::Sz) -> Vec<Line> {
    use crate::sized::Sz;
    let w = (((w_px - 24.0) / CW).floor() as usize).max(if sz == Sz::S { 24 } else { 40 });
    let hh = (((h_px - 10.0) / LH).floor() as usize).max(if sz == Sz::S { 4 } else { 14 });
    let g = match sz {
        Sz::S => hh.saturating_sub(2).clamp(1, 12),
        Sz::M => ((hh as isize - 14) / 2).clamp(2, 5) as usize,
        Sz::L => ((hh as isize - 14) / 2).clamp(4, 10) as usize,
    };
    let side = w >= 56;
    let gw = w - 2 - if side { 23 } else { 0 };
    let hist: Vec<f32> = m.hist[0].iter().copied().collect();
    let gl = graph(&hist, gw, g);
    let st: Vec<Line> = m
        .m
        .iter()
        .map(|x| {
            let mut l = vec![f(" ")];
            l.extend(pad(vec![f(trunc(x.name, 8))], 9));
            l.extend(meter(x.val / x.max, 7));
            l.push(f(" "));
            l.push(a(7, pad_start(&format!("{}{}", x.val, if x.unit == "%" { "%" } else { "" }), 4)));
            l
        })
        .collect();
    let cpu_lines = gl.into_iter().enumerate().map(|(i, l)| if side { cat(cat(l, vec![f(" ")]), st.get(i).cloned().unwrap_or_default()) } else { l }).collect();
    let cpu = bx("¹", "cpu", 2, w, cpu_lines, vec![a(2, "┤"), f("1000ms"), a(2, "├")]);
    if sz == Sz::S {
        let mut out = cpu;
        out.truncate(hh);
        return out;
    }

    let w1 = w / 2;
    let w2 = w - w1;
    let mm = m.m.iter().find(|x| x.name.contains("Memory")).unwrap_or(&m.m[1]);
    let mf = (mm.val / mm.max).min(1.0);
    let mw = (w1 as isize - 17).max(4) as usize;
    let pct = |x: f32| pad_start(&format!("{}%", (x * 100.0).round()), 4);
    let mem = bx(
        "²",
        "mem",
        3,
        w1,
        vec![
            vec![f(" "), f("Total:"), f(" "), f(pad_start(&format!("{} GiB", m.mt), (w1 as isize - 10).max(0) as usize))],
            cat(cat(vec![f(" Used: ")], meter(mf, mw)), vec![f(" "), a(7, pct(mf))]),
            cat(cat(vec![f(" Free: ")], meter(1.0 - mf, mw)), vec![f(" "), a(7, pct(1.0 - mf))]),
            cat(cat(vec![f(" Disk: ")], meter(m.disk / 100.0, mw)), vec![f(" "), a(7, pct(m.disk / 100.0))]),
        ],
        vec![],
    );
    let nv = *net.last().unwrap_or(&1.0);
    let mut nl = graph(net, w2 - 2, 3);
    nl.push(vec![f(" "), a(2, "▼"), f(format!(" {nv:.1} MiB/s  ")), a(1, "▲"), f(format!(" {:.1} MiB/s", nv / 5.0))]);
    let netb = bx("³", "net", 4, w2, nl, vec![]);

    let mut rows: Vec<(u32, String, String, f32)> = m
        .procs
        .iter()
        .enumerate()
        .map(|(i, (n, wh, p))| {
            let job = n.rsplit_once("-s").is_some_and(|(_, s)| s.chars().all(|c| c.is_ascii_digit()));
            let prog = if job || *n == "hf-eval" { "python3".to_string() } else { n.to_string() };
            let cmd = if job {
                let (arm, s) = n.rsplit_once("-s").unwrap();
                format!("train.py --arm {arm} --seed {s}")
            } else if *n == "hf-eval" {
                "eval.py --suite hf".into()
            } else {
                wh.to_string()
            };
            (31402 + i as u32 * 211, prog, cmd, *p)
        })
        .collect();
    rows.push((1022, "tailscaled".into(), "tailscaled --state=/var/lib/tailscale".into(), 0.4));
    rows.push((880, "sshd".into(), "sshd: owen [priv]".into(), 0.1));
    rows.push((2210, "zsh".into(), "-zsh".into(), 0.0));
    rows.push((1, "systemd".into(), "/sbin/init splash".into(), 0.0));
    if sz == Sz::L {
        for (pid, p, c, u) in [(412, "systemd-journal", "/lib/systemd/systemd-journald", 0.0), (733, "cron", "/usr/sbin/cron -f", 0.0), (2981, "tmux: server", "tmux new -s gpui-serve", 0.1), (3120, "python3", "-m http.server 8093", 0.0), (655, "dbus-daemon", "--system --address=systemd:", 0.0), (1188, "containerd", "/usr/bin/containerd", 0.2), (2440, "node", "vite --port 5173", 0.3)] {
            rows.push((pid, p.into(), c.into(), u));
        }
    }
    let cw = (w as isize - 32).max(6) as usize;
    let prows = (hh as isize - (g as isize + 2) - 6 - 3).max(1) as usize;
    let mut pl = vec![vec![f(format!("{}{}{}{}", pad_end(" Pid", 8), pad_end("Program", 12), pad_end("Command", cw), pad_start("Cpu%", 7)))]];
    for (i, (pid, prog, cmd, cpu)) in rows.iter().take(prows).enumerate() {
        let t = format!(" {}{}{}{}", pad_end(&pid.to_string(), 7), pad_end(&trunc(prog, 11), 12), pad_end(&trunc(cmd, cw - 1), cw), pad_start(&format!("{cpu:.1}"), 7));
        if i == 0 {
            pl.push(vec![Seg { text: pad_end(&t, w - 2), col: FG, bg: Some(sel_bg()) }]);
        } else {
            pl.push(vec![a(if *cpu > 20.0 { 3 } else { 7 }, t)]);
        }
    }
    let proc = bx("⁴", "proc", 1, w, pl, vec![a(1, "┤"), f("↑↓ select"), a(1, "├")]);

    let mut out = cpu;
    for (i, l) in mem.into_iter().enumerate() {
        out.push(cat(l, netb.get(i).cloned().unwrap_or_default()));
    }
    out.extend(proc);
    out.truncate(hh);
    out
}
