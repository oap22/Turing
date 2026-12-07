//! Fake terminal pane (the mockup's termBoot / termKey): boot lines, a prompt, typed keys echo
//! when focused, Enter prints a canned reply, block cursor (hollow when unfocused). No pty.

use super::theme::*;
use crate::gfx::paint::{alpha, Align, Painter, Rect, Rgba};
use crate::gfx::text::{Font, TStyle};

pub const TM: TStyle = TStyle::new(Font::Mono, 12.5).lh(18.0);
pub const TCW: f32 = 7.5; // JetBrains Mono advance = 0.6 em

pub type Line = Vec<(String, u8)>; // (text, ansi colour index; 255 = fg)

#[derive(Clone)]
pub struct Term {
    pub machine: usize,
    pub lines: Vec<Line>,
    pub buf: String,
    /// agent prompt ("> ") after `claude` etc.
    pub agent: Option<&'static str>,
}

pub enum TermOut {
    None,
    Btop,
}

const MACHS: [&str; 3] = ["cthulhu", "rosie", "nyarlathotep"];
const AGENTS: [(&str, &str, &str, u8); 5] = [
    ("claude", "Claude Code", "✻", 3),
    ("codex", "Codex", ">_", 6),
    ("pi", "pi", "π", 5),
    ("opencode", "opencode", "◧", 4),
    ("antigravity", "Antigravity", "▲", 2),
];

fn s(t: &str, c: u8) -> (String, u8) {
    (t.to_string(), c)
}

impl Term {
    pub fn boot(machine: usize) -> Self {
        let mut t = Term { machine, lines: Vec::new(), buf: String::new(), agent: None };
        let mut l = t.prompt();
        l.push(s("turing status", 255));
        t.lines.push(l);
        t.lines.push(vec![s("mem-carry", 5), s("  b03 ", 255), s("running", 3), s(" · carry2x ahead", 255)]);
        t.lines.push(vec![s("gh-fine-tune", 5), s("  b04 ", 255), s("waiting on you", 4)]);
        t.lines.push(vec![]);
        t
    }

    pub fn prompt(&self) -> Line {
        if self.agent.is_some() {
            return vec![s("> ", 8)];
        }
        vec![s(&format!("owen@{}", MACHS[self.machine.min(2)]), 2), s(" ", 255), s("~/code/world-models", 4), s(" ", 255), s("❯", 5), s(" ", 255)]
    }

    pub fn key_char(&mut self, c: char) {
        self.buf.push(c);
    }
    pub fn backspace(&mut self) {
        self.buf.pop();
    }
    pub fn enter(&mut self) -> TermOut {
        let c = self.buf.trim().to_string();
        let mut l = self.prompt();
        l.push(s(&self.buf, 255));
        self.lines.push(l);
        self.buf.clear();
        if let Some(name) = self.agent {
            if !c.is_empty() {
                self.lines.push(vec![s(&format!("(mockup) {} would answer here.", name), 8)]);
                self.lines.push(vec![]);
            }
            return TermOut::None;
        }
        if c == "clear" {
            self.lines.clear();
        } else if let Some(a) = AGENTS.iter().find(|a| a.0 == c) {
            self.agent = Some(a.1);
            self.lines.push(vec![s(a.2, a.3), s(&format!(" {} ", a.1), 255), s("· ~/code/world-models", 8)]);
            self.lines.push(vec![s("turing skill loaded · loop mem-carry · 2 items need you", 8)]);
            self.lines.push(vec![s(&format!("(mockup: {} is not really running here)", a.1), 8)]);
            self.lines.push(vec![]);
        } else if c == "btop" {
            return TermOut::Btop;
        } else if c == "ls" {
            self.lines.push(vec![s("configs/", 4), s("  ", 255), s("src/", 4), s("  pyproject.toml", 255)]);
        } else if !c.is_empty() {
            self.lines.push(vec![s(&format!("zsh: command not found: {}", c), 1)]);
        }
        TermOut::None
    }
}

pub fn ansi(c: u8) -> Rgba {
    if c == 255 { FG() } else { ANSI()[c as usize & 15] }
}

/// Wrap spans into rows of `cols` characters (break-all, like the mockup's CSS).
fn wrap(line: &Line, cols: usize, rows: &mut Vec<Vec<(usize, String, u8)>>) {
    let mut row: Vec<(usize, String, u8)> = Vec::new();
    let mut col = 0usize;
    for (t, c) in line {
        let mut cur = String::new();
        let mut start = col;
        for ch in t.chars() {
            if col >= cols {
                if !cur.is_empty() {
                    row.push((start, std::mem::take(&mut cur), *c));
                }
                rows.push(std::mem::take(&mut row));
                col = 0;
                start = 0;
            }
            cur.push(ch);
            col += 1;
        }
        if !cur.is_empty() {
            row.push((start, cur, *c));
        }
    }
    rows.push(row);
}

pub fn draw(p: &mut Painter, t: &Term, r: Rect, focused: bool) {
    let inner = r.pad(12.0, 6.0, 12.0, 6.0);
    let cols = ((inner.w / TCW).floor() as usize).max(4);
    let mut rows = Vec::new();
    for l in &t.lines {
        wrap(l, cols, &mut rows);
    }
    let mut cur = t.prompt();
    cur.push((t.buf.clone(), 255));
    let before = rows.len();
    wrap(&cur, cols, &mut rows);
    // cursor goes after the last character of the input line
    let n_in: usize = cur.iter().map(|x| x.0.chars().count()).sum();
    let (crow, ccol) = (before + n_in / cols, n_in % cols);
    while rows.len() <= crow {
        rows.push(Vec::new());
    }
    let fit = ((inner.h / TM.line_h).floor() as usize).max(1);
    let first = rows.len().saturating_sub(fit);
    for (i, row) in rows[first..].iter().enumerate() {
        let y = inner.y + i as f32 * TM.line_h;
        for (col, text, c) in row {
            p.text(inner.x + *col as f32 * TCW, y, text, &TM, ansi(*c), Align::Left);
        }
    }
    if crow >= first {
        let cr = Rect::new(inner.x + ccol as f32 * TCW, inner.y + (crow - first) as f32 * TM.line_h, TCW, TM.line_h);
        if focused {
            p.rect(cr, 1.5, alpha(FOCUS(), 0.92));
        } else {
            p.rect_border(cr, 1.5, [0.0; 4], 1.0, FOCUS());
        }
    }
}
