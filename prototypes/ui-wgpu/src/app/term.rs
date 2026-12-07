//! Fake terminal pane (the mockup's termBoot / termKey / claudeBoot): boot lines, a prompt,
//! typed keys echo when focused, Enter runs a few canned commands, agent CLIs (`claude`,
//! `codex`, `pi`, `opencode`, `antigravity`) switch the pane into agent mode. No pty.
//! The block cursor is drawn either inline or as an animated overlay (CUR-01..06).

use super::theme::*;
use crate::gfx::paint::{alpha, Align, Painter, Rect, Rgba};
use crate::gfx::text::{Font, TStyle};

pub const TM: TStyle = TStyle::new(Font::Mono, 12.5).lh(18.0);
pub const TCW: f32 = 7.5; // JetBrains Mono advance = 0.6 em

pub type Line = Vec<(String, u8)>; // (text, ansi colour index; 255 = fg)

/// One agent CLI (the mockup's AGENTS / AGSTAT).
pub struct Agent {
    pub id: &'static str,
    pub name: &'static str,
    pub glyph: &'static str,
    /// ANSI colour of the glyph
    pub color: u8,
    pub status: &'static str,
}

pub const AGENTS: [Agent; 5] = [
    Agent { id: "claude", name: "Claude Code", glyph: "*", color: 3, status: "Skill and MCP tools installed" },
    Agent { id: "codex", name: "Codex", glyph: ">_", color: 6, status: "Skill and MCP tools installed" },
    Agent { id: "pi", name: "pi", glyph: "π", color: 5, status: "Instructions and the turing CLI" },
    Agent { id: "opencode", name: "opencode", glyph: "□", color: 4, status: "AGENTS.md and MCP tools" },
    Agent { id: "antigravity", name: "Antigravity", glyph: "▲", color: 2, status: "Not found on this Mac" },
];

/// Index of an agent CLI by its command (`claude` ...).
pub fn agent_index(id: &str) -> Option<usize> {
    AGENTS.iter().position(|a| a.id == id)
}

#[derive(Clone)]
pub struct Term {
    pub machine: usize,
    pub lines: Vec<Line>,
    pub buf: String,
    /// agent mode (index into AGENTS): prompt "> ", title = the agent's name
    pub agent: Option<usize>,
}

#[derive(Debug, PartialEq)]
pub enum TermOut {
    None,
    Btop,
    /// an agent CLI booted in this pane
    Agent(usize),
}

const MACHS: [&str; 3] = ["cthulhu", "rosie", "nyarlathotep"];

fn s(t: &str, c: u8) -> (String, u8) {
    (t.to_string(), c)
}

fn host(machine: usize) -> &'static str {
    MACHS.get(machine).copied().unwrap_or("localhost")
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

    /// A terminal opened straight into an agent CLI (TRM-08): the boot prints the command.
    pub fn boot_agent(machine: usize, agent: usize) -> Self {
        let mut t = Term { machine, lines: Vec::new(), buf: String::new(), agent: None };
        let mut l = t.prompt();
        l.push(s(AGENTS[agent].id, 255));
        t.lines.push(l);
        t.agent_banner(agent);
        t
    }

    /// The mockup's claudeBoot (after the command line): glyph line, skill line, mock note.
    fn agent_banner(&mut self, i: usize) {
        let a = &AGENTS[i];
        self.agent = Some(i);
        self.lines.push(vec![s(a.glyph, a.color), s(&format!(" {} ", a.name), 255), s("· ~/code/world-models", 8)]);
        self.lines.push(vec![s("turing skill loaded · loop mem-carry · 2 items need you", 8)]);
        self.lines.push(vec![s(&format!("(mockup: {} is not really running here)", a.name), 8)]);
        self.lines.push(vec![]);
    }

    /// Pane title: the agent's name in agent mode, else "Terminal" (PAN-03).
    pub fn title(&self) -> &'static str {
        self.agent.map(|i| AGENTS[i].name).unwrap_or("Terminal")
    }

    pub fn prompt(&self) -> Line {
        if self.agent.is_some() {
            return vec![s("> ", 8)];
        }
        vec![s(&format!("owen@{}", host(self.machine)), 2), s(" ", 255), s("~/code/world-models", 4), s(" ", 255), s("❯", 5), s(" ", 255)]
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
        if let Some(i) = self.agent {
            if !c.is_empty() {
                self.lines.push(vec![s(&format!("(mockup) {} would answer here.", AGENTS[i].name), 8)]);
                self.lines.push(vec![]);
            }
            return TermOut::None;
        }
        if c == "clear" {
            self.lines.clear();
        } else if let Some(i) = agent_index(&c) {
            // the typed line already shows the command, so only the banner follows
            self.agent_banner(i);
            return TermOut::Agent(i);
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

type Rows = Vec<Vec<(usize, String, u8)>>;

/// Wrap spans into rows of `cols` characters (break-all, like the mockup's CSS).
fn wrap(line: &Line, cols: usize, rows: &mut Rows) {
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

/// Rows to show, the first visible row, and the cursor cell (row, col) in body-local px.
fn layout(t: &Term, r: Rect) -> (Rows, usize, Rect, Rect) {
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
    // auto-scroll to the bottom
    let fit = ((inner.h / TM.line_h).floor() as usize).max(1);
    let first = rows.len().saturating_sub(fit);
    let cell = Rect::new(inner.x - r.x + ccol as f32 * TCW, inner.y - r.y + (crow as f32 - first as f32) * TM.line_h, TCW, TM.line_h);
    (rows, first, inner, cell)
}

/// Where the block cursor sits, relative to the body's top-left (for the overlay follower).
pub fn cursor_target(t: &Term, r: Rect) -> Rect {
    layout(t, r).3
}

/// How the block cursor is drawn: inline (Cursor animation Off) or as an overlay rect
/// (body-local) with an opacity (Smooth .92, Trail .75 while moving).
pub enum Cur {
    Inline,
    Overlay(Rect, f32),
}

pub fn draw(p: &mut Painter, t: &Term, r: Rect, focused: bool, cur: Cur) {
    let (rows, first, inner, cell) = layout(t, r);
    for (i, row) in rows[first..].iter().enumerate() {
        let y = inner.y + i as f32 * TM.line_h;
        if y > r.b() {
            break;
        }
        for (col, text, c) in row {
            p.text(inner.x + *col as f32 * TCW, y, text, &TM, ansi(*c), Align::Left);
        }
    }
    let (cr, op) = match cur {
        Cur::Inline => (cell.translate(r.x, r.y), 1.0),
        Cur::Overlay(o, a) => (o.translate(r.x, r.y), a),
    };
    if cr.y + 2.0 < r.y || cr.y > r.b() {
        return;
    }
    // block in the theme cursor colour; hollow when the pane isn't focused (CUR-01, CUR-06)
    if focused {
        p.rect(cr, 1.5, alpha(CURSOR(), op));
    } else {
        p.rect_border(cr, 1.5, [0.0; 4], 1.0, alpha(CURSOR(), op));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(t: &mut Term, cmd: &str) -> TermOut {
        for c in cmd.chars() {
            t.key_char(c);
        }
        t.enter()
    }
    fn text(l: &Line) -> String {
        l.iter().map(|x| x.0.as_str()).collect()
    }

    #[test]
    fn agent_commands_boot_each_cli() {
        for (i, a) in AGENTS.iter().enumerate() {
            let mut t = Term::boot(0);
            assert_eq!(t.title(), "Terminal");
            assert_eq!(run(&mut t, a.id), TermOut::Agent(i));
            assert_eq!(t.title(), a.name);
            let n = t.lines.len();
            assert_eq!(text(&t.lines[n - 5]), format!("owen@cthulhu ~/code/world-models ❯ {}", a.id));
            assert_eq!(text(&t.lines[n - 4]), format!("{} {} · ~/code/world-models", a.glyph, a.name));
            assert_eq!(t.lines[n - 4][0].1, a.color);
            assert_eq!(text(&t.lines[n - 3]), "turing skill loaded · loop mem-carry · 2 items need you");
            assert_eq!(text(&t.lines[n - 2]), format!("(mockup: {} is not really running here)", a.name));
            // agent mode: "> " prompt, canned answer
            assert_eq!(text(&t.prompt()), "> ");
            assert_eq!(run(&mut t, "hello"), TermOut::None);
            assert_eq!(text(&t.lines[t.lines.len() - 2]), format!("(mockup) {} would answer here.", a.name));
            // an empty line just reprints the prompt
            let n = t.lines.len();
            run(&mut t, "");
            assert_eq!(t.lines.len(), n + 1);
        }
    }

    #[test]
    fn shell_commands() {
        let mut t = Term::boot(2);
        assert_eq!(run(&mut t, "btop"), TermOut::Btop);
        run(&mut t, "ls");
        assert_eq!(text(t.lines.last().unwrap()), "configs/  src/  pyproject.toml");
        run(&mut t, "foo");
        assert_eq!(text(t.lines.last().unwrap()), "zsh: command not found: foo");
        assert_eq!(t.lines.last().unwrap()[0].1, 1);
        run(&mut t, "clear");
        assert!(t.lines.is_empty());
        // a pane opened as an agent prints the command once
        let a = Term::boot_agent(1, 1);
        assert_eq!(text(&a.lines[0]), "owen@rosie ~/code/world-models ❯ codex");
        assert_eq!(a.title(), "Codex");
    }
}
