//! Text: cosmic-text shaping with a buffer cache keyed by (string, font, size, width).
//! Glyph rasterising and the atlas live in glyphon (see render.rs).

use glyphon::cosmic_text::{Ellipsize, EllipsizeHeightLimit, Wrap};
use glyphon::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Weight};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

static INTER_REG: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
static INTER_MED: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
static JB_MONO: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    Sans,
    SansMed,
    Mono,
}

#[derive(Clone, Copy, Debug)]
pub struct TStyle {
    pub font: Font,
    pub size: f32,
    pub line_h: f32,
}

impl TStyle {
    pub const fn new(font: Font, size: f32) -> Self {
        TStyle { font, size, line_h: (size * 1.35) }
    }
    pub const fn lh(mut self, lh: f32) -> Self {
        self.line_h = lh;
        self
    }
}

pub struct Entry {
    pub buf: Buffer,
    pub w: f32,
    pub h: f32,
    s: String,
    font: Font,
    size: u32,
    lh: u32,
    maxw: u32,
    lines: u8,
    used: u64,
}

pub struct TextCache {
    pub fs: FontSystem,
    map: HashMap<u64, usize>,
    pub entries: Vec<Option<Entry>>,
    free: Vec<usize>,
    frame: u64,
    pub shaped_this_frame: u32,
}

impl TextCache {
    pub fn new() -> Self {
        let mut db = glyphon::fontdb::Database::new();
        db.load_font_data(INTER_REG.to_vec());
        db.load_font_data(INTER_MED.to_vec());
        db.load_font_data(JB_MONO.to_vec());
        let fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
        TextCache { fs, map: HashMap::new(), entries: Vec::new(), free: Vec::new(), frame: 0, shaped_this_frame: 0 }
    }

    fn hash(s: &str, st: &TStyle, maxw: u32, lines: u8) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        s.hash(&mut h);
        st.font.hash(&mut h);
        st.size.to_bits().hash(&mut h);
        st.line_h.to_bits().hash(&mut h);
        maxw.hash(&mut h);
        lines.hash(&mut h);
        h.finish()
    }

    /// Shape (or fetch) a text buffer. `maxw` wraps (lines > 1) or ellipsizes (lines == 1).
    pub fn get(&mut self, s: &str, st: &TStyle, maxw: Option<f32>, lines: u8) -> usize {
        let mw = maxw.map(|w| w.max(1.0).to_bits()).unwrap_or(0);
        let key = Self::hash(s, st, mw, lines);
        if let Some(&i) = self.map.get(&key) {
            if let Some(e) = &mut self.entries[i] {
                if e.s == s && e.font == st.font && e.size == st.size.to_bits() && e.lh == st.line_h.to_bits() && e.maxw == mw && e.lines == lines {
                    e.used = self.frame;
                    return i;
                }
            }
        }
        self.shaped_this_frame += 1;
        let mut buf = Buffer::new(&mut self.fs, Metrics::new(st.size, st.line_h));
        let (family, weight) = match st.font {
            Font::Sans => (Family::Name("Inter"), Weight::NORMAL),
            Font::SansMed => (Family::Name("Inter"), Weight::MEDIUM),
            Font::Mono => (Family::Name("JetBrains Mono"), Weight::NORMAL),
        };
        let attrs = Attrs::new().family(family).weight(weight);
        if let Some(w) = maxw {
            if lines > 1 {
                buf.set_wrap(Wrap::Word);
            } else {
                buf.set_wrap(Wrap::None);
            }
            if lines <= 1 {
                buf.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
            }
            buf.set_size(Some(w), None);
        } else {
            buf.set_wrap(Wrap::None);
            buf.set_size(None, None);
        }
        buf.set_text(s, &attrs, Shaping::Advanced, None);
        buf.shape_until_scroll(&mut self.fs, false);
        let mut w = 0f32;
        let mut n = 0;
        for run in buf.layout_runs() {
            if n >= lines.max(1) as usize && maxw.is_some() {
                break;
            }
            w = w.max(run.line_w);
            n += 1;
        }
        let h = n.max(1) as f32 * st.line_h;
        let e = Entry { buf, w, h, s: s.to_string(), font: st.font, size: st.size.to_bits(), lh: st.line_h.to_bits(), maxw: mw, lines, used: self.frame };
        let i = if let Some(i) = self.free.pop() {
            self.entries[i] = Some(e);
            i
        } else {
            self.entries.push(Some(e));
            self.entries.len() - 1
        };
        self.map.insert(key, i);
        i
    }

    pub fn size(&self, i: usize) -> [f32; 2] {
        let e = self.entries[i].as_ref().unwrap();
        [e.w, e.h]
    }

    pub fn end_frame(&mut self) {
        self.frame += 1;
        self.shaped_this_frame = 0;
        if self.frame % 120 == 0 {
            let f = self.frame;
            let mut dead = Vec::new();
            self.map.retain(|_, &mut i| {
                let keep = self.entries[i].as_ref().map(|e| f - e.used < 240).unwrap_or(false);
                if !keep {
                    dead.push(i);
                }
                keep
            });
            for i in dead {
                self.entries[i] = None;
                self.free.push(i);
            }
        }
    }
}
