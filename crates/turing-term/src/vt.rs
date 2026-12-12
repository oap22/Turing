//! Small helpers over libghostty-vt shared by the daemon, the client and the tests.

use libghostty_vt::{
    Terminal,
    color::{Palette, PaletteIndex, Rgb},
    render::{CellIterator, RenderState, RowIterator},
    screen::Screen,
    style::Underline,
};

/// Kanagawa Dragon, from ~/cthulhu-setup/dotfiles/ghostty/themes/odev-kanagawa-dragon.
pub const ANSI16: [u32; 16] = [
    0x0d0c0c, 0xc4746e, 0x8a9a7b, 0xc4b28a, 0x8ba4b0, 0xa292a3, 0x8ea4a2, 0xc8c093, 0xa6a69c, 0xe46876, 0x87a987,
    0xe6c384, 0x7fb4ca, 0x938aa9, 0x7aa89f, 0xc5c9c5,
];
pub const FG: u32 = 0xc5c9c5;
/// Pane fill from prototypes/SPEC.md (the theme's own background is #181616).
pub const PANE_BG: u32 = 0x1e1c1c;
pub const WINDOW_BG: u32 = 0x0e0d0d;
pub const CURSOR: u32 = 0xc8c093;

pub fn rgb(c: u32) -> Rgb {
    Rgb { r: (c >> 16) as u8, g: (c >> 8) as u8, b: c as u8 }
}

/// Apply the theme. Both daemon and client do this so OSC colour queries and
/// the rendered colours agree.
pub fn apply_theme(t: &mut Terminal<'_>) {
    let mut p = Palette::default();
    for (i, c) in ANSI16.iter().enumerate() {
        p.set(PaletteIndex(i as _), rgb(*c));
    }
    let _ = t.set_default_color_palette(Some(p));
    let _ = t.set_default_fg_color(Some(rgb(FG)));
    let _ = t.set_default_bg_color(Some(rgb(PANE_BG)));
    let _ = t.set_default_cursor_color(Some(rgb(CURSOR)));
}

pub fn new_terminal(cols: u16, rows: u16) -> Terminal<'static> {
    let mut t = Terminal::new(cols, rows).expect("ghostty terminal");
    let _ = t.set_scrollback_max_lines(Some(10_000));
    apply_theme(&mut t);
    t
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CellView {
    /// Grapheme text; empty for blank cells and wide-char tails.
    pub text: String,
    pub fg: u32,
    /// `None` = default background (draw nothing, the pane shows through).
    pub bg: Option<u32>,
    pub bold: bool,
    pub underline: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GridView {
    pub cols: u16,
    pub rows: u16,
    pub cells: Vec<CellView>,
    pub cursor: Option<(u16, u16)>,
    pub cursor_visible: bool,
    pub alt_screen: bool,
}

impl GridView {
    pub fn cell(&self, x: u16, y: u16) -> Option<&CellView> {
        if x < self.cols && y < self.rows { self.cells.get(y as usize * self.cols as usize + x as usize) } else { None }
    }
}

fn pack(c: Rgb) -> u32 {
    ((c.r as u32) << 16) | ((c.g as u32) << 8) | c.b as u32
}

/// Reads the whole visible screen. Reuses the render state and iterators.
pub struct Reader {
    state: RenderState<'static>,
    rows: RowIterator<'static>,
    cells: CellIterator<'static>,
}

impl Reader {
    pub fn new() -> Self {
        Reader {
            state: RenderState::new().unwrap(),
            rows: RowIterator::new().unwrap(),
            cells: CellIterator::new().unwrap(),
        }
    }

    pub fn read(&mut self, t: &Terminal<'_>, out: &mut GridView) {
        let snap = self.state.update(t).unwrap();
        let cols = snap.cols().unwrap();
        let rows = snap.rows().unwrap();
        let colors = snap.colors().unwrap();
        let default_bg = pack(colors.background);
        let default_fg = pack(colors.foreground);
        out.cols = cols;
        out.rows = rows;
        out.cells.clear();
        out.cells.resize(cols as usize * rows as usize, CellView::default());
        let cur = snap.cursor().unwrap();
        out.cursor_visible = cur.visible;
        out.cursor = cur.viewport.map(|v| (v.x, v.y));
        out.alt_screen = matches!(t.active_screen(), Ok(Screen::Alternate));
        let mut ri = self.rows.update(&snap).unwrap();
        let mut y = 0usize;
        while let Some(row) = ri.next() {
            if y >= rows as usize {
                break;
            }
            let mut ci = self.cells.update(row).unwrap();
            let mut x = 0usize;
            while let Some(cell) = ci.next() {
                if x >= cols as usize {
                    break;
                }
                let st = cell.style().unwrap();
                let mut fg = cell.fg_color().unwrap().map(pack).unwrap_or(default_fg);
                let mut bg = cell.bg_color().unwrap().map(pack);
                if st.inverse {
                    let b = bg.unwrap_or(default_bg);
                    bg = Some(fg);
                    fg = b;
                }
                if bg == Some(default_bg) {
                    bg = None;
                }
                let cv = &mut out.cells[y * cols as usize + x];
                cv.text.clear();
                if !st.invisible {
                    let _ = cell.graphemes_utf8(&mut cv.text);
                }
                cv.fg = fg;
                cv.bg = bg;
                cv.bold = st.bold;
                cv.underline = st.underline != Underline::None;
                x += 1;
            }
            let _ = row.set_dirty(false);
            y += 1;
        }
        let _ = snap.clean();
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

/// A text dump that captures every cell (text, colours, flags) and the
/// cursor, for comparing two terminals cell for cell.
pub fn dump(g: &GridView) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(s, "size {}x{} alt={} cursor={:?} visible={}", g.cols, g.rows, g.alt_screen, g.cursor, g.cursor_visible);
    for y in 0..g.rows {
        let mut text = String::new();
        let mut attrs = String::new();
        for x in 0..g.cols {
            let c = g.cell(x, y).unwrap();
            text.push_str(if c.text.is_empty() { " " } else { &c.text });
            if c.fg != FG || c.bg.is_some() || c.bold || c.underline {
                let _ = write!(attrs, " {x}:{:06x}/{}/{}{}", c.fg, c.bg.map(|b| format!("{b:06x}")).unwrap_or("-".into()), c.bold as u8, c.underline as u8);
            }
        }
        let _ = writeln!(s, "{:3}|{}|{}", y, text.trim_end(), attrs);
    }
    s
}

/// Client-side replica. Reconnects start with a full snapshot, so a missing
/// output frame can never silently shift the next session's screen.
#[derive(Default)]
pub struct Replica {
    screen: Option<Terminal<'static>>,
    reader: Reader,
    pub grid: GridView,
    seq: u64,
}

impl Replica {
    pub fn ready(&self) -> bool { self.screen.is_some() }

    pub fn receive(&mut self, kind: u8, p: &[u8]) {
        use crate::proto::*;
        match kind {
            SNAPSHOT if p.len() >= 12 => {
                self.screen = libghostty_vt::snapshot::Decoder::new_buf(&p[12..])
                    .and_then(|d| d.decode()).ok();
                if let Some(t) = &mut self.screen { apply_theme(t); }
                self.seq = u64_at(p, 0);
                self.reader = Reader::new();
            }
            OUTPUT if p.len() >= 8 && u64_at(p, 0) == self.seq => {
                if let Some(t) = &mut self.screen {
                    t.vt_write(&p[8..]);
                    self.seq += (p.len() - 8) as u64;
                }
            }
            SIZE if p.len() == 12 => {
                if let Some(t) = &mut self.screen {
                    let _ = t.resize(u16_at(p, 0), u16_at(p, 2), u32_at(p, 4), u32_at(p, 8));
                }
            }
            BYE | OUTPUT | SNAPSHOT => self.screen = None,
            _ => return,
        }
    }

    pub fn refresh(&mut self) {
        if let Some(t) = &self.screen { self.reader.read(t, &mut self.grid); }
    }
}
