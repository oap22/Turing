use crate::gfx::paint::{alpha, hex, mix, Rgba};
use super::themes_data::RAW;
use crate::gfx::text::{Font, TStyle};

pub const T12: TStyle = TStyle::new(Font::Sans, 12.0).lh(16.0);
pub const T12M: TStyle = TStyle::new(Font::SansMed, 12.0).lh(16.0);
pub const T105: TStyle = TStyle::new(Font::Sans, 10.5).lh(13.0);
pub const M105: TStyle = TStyle::new(Font::Mono, 10.5).lh(13.0);
pub const T105B: TStyle = TStyle::new(Font::SansMed, 10.5).lh(13.0);
pub const T11: TStyle = TStyle::new(Font::Sans, 11.0).lh(14.0);
pub const T11M: TStyle = TStyle::new(Font::SansMed, 11.0).lh(14.0);
pub const T125: TStyle = TStyle::new(Font::Sans, 12.5).lh(17.0);
pub const T13: TStyle = TStyle::new(Font::Sans, 13.0).lh(18.0);
pub const T13M: TStyle = TStyle::new(Font::SansMed, 13.0).lh(18.0);
pub const T135M: TStyle = TStyle::new(Font::SansMed, 13.5).lh(18.2);
pub const T15: TStyle = TStyle::new(Font::Sans, 15.0).lh(20.0);
pub const M10: TStyle = TStyle::new(Font::Mono, 10.0).lh(13.0);
pub const M11: TStyle = TStyle::new(Font::Mono, 11.0).lh(14.0);
pub const M12: TStyle = TStyle::new(Font::Mono, 12.0).lh(16.0);
pub const M16: TStyle = TStyle::new(Font::Mono, 16.0).lh(20.0);
pub const BIG: TStyle = TStyle::new(Font::SansMed, 28.0).lh(32.0);

/// Chart arm colours (SPEC-v2: brighter than the mockup): control, the compared arm.
pub const ARM_COL: [Rgba; 2] = [hex(0x7fb4ca), hex(0xe6c384)];
pub const T125M: TStyle = TStyle::new(Font::SansMed, 12.5).lh(16.0);
pub const T115: TStyle = TStyle::new(Font::Sans, 11.5).lh(15.0);
pub const M15: TStyle = TStyle::new(Font::Mono, 15.0).lh(17.0);
pub const M26: TStyle = TStyle::new(Font::Mono, 26.0).lh(28.0);
pub const T19M: TStyle = TStyle::new(Font::SansMed, 19.0).lh(25.0);

// ---------------- runtime theme (TOK-01..05): every colour is derived from one Ghostty theme

/// A Ghostty theme from the mockup's RAW table.
#[derive(Clone)]
pub struct Ghostty {
    pub name: &'static str,
    pub family: &'static str,
    pub dark: bool,
    pub bg: Rgba,
    pub fg: Rgba,
    pub cursor: Rgba,
    pub selbg: Rgba,
    pub ansi: [Rgba; 16],
}

fn hx(s: &str) -> Rgba {
    let s = s.trim_start_matches('#');
    hex(u32::from_str_radix(&s[..6], 16).unwrap_or(0))
}

pub fn themes() -> &'static [Ghostty] {
    static T: std::sync::OnceLock<Vec<Ghostty>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        RAW.iter()
            .map(|r| {
                let mut ansi = [[0.0; 4]; 16];
                for (i, a) in ansi.iter_mut().enumerate() {
                    *a = hx(&r.7[i * 6..i * 6 + 6]);
                }
                Ghostty { name: r.0, family: r.1, dark: r.2, bg: hx(r.3), fg: hx(r.4), cursor: hx(r.5), selbg: hx(r.6), ansi }
            })
            .collect()
    })
}

/// Theme by name; unknown names fall back to THEMES[1] (Kanagawa Dragon), like the mockup.
pub fn theme_by_name(n: &str) -> &'static Ghostty {
    let t = themes();
    t.iter().find(|x| x.name == n).unwrap_or(&t[1])
}

fn lum(c: Rgba) -> f32 {
    let f = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
/// Mix `c` toward `fg` in 5 % steps until it reaches `r`:1 contrast against `bg`.
fn ensure(c: Rgba, bg: Rgba, fg: Rgba, r: f32) -> Rgba {
    let mut t = 0.0;
    let mut o = c;
    while contrast(o, bg) < r && t < 1.0 {
        t += 0.05;
        o = mix(c, fg, t);
    }
    o
}

/// The derived UI colours (the mockup's `T`).
#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Rgba,
    pub pane: Rgba,
    pub side: Rgba,
    pub fg: Rgba,
    pub line: Rgba,
    pub mute: Rgba,
    pub focus: Rgba,
    pub ok: Rgba,
    pub run: Rgba,
    pub bad: Rgba,
    pub wait: Rgba,
    pub c1: Rgba,
    pub c2: Rgba,
    pub c3: Rgba,
    pub cursor: Rgba,
    pub dark: f32,
    pub ansi: [Rgba; 16],
    /// the raw theme bg (the window wall behind glass panes)
    pub wall: Rgba,
}

const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
const BLACK: Rgba = [0.0, 0.0, 0.0, 1.0];

pub fn derive(t: &Ghostty) -> Theme {
    let d = t.dark;
    let pane = if d { mix(t.bg, t.fg, 0.035) } else { mix(t.bg, WHITE, 0.55) };
    Theme {
        bg: mix(t.bg, BLACK, if d { 0.4 } else { 0.07 }),
        pane,
        side: mix(t.bg, BLACK, if d { 0.3 } else { 0.045 }),
        fg: t.fg,
        line: mix(pane, t.fg, if d { 0.1 } else { 0.13 }),
        mute: ensure(mix(t.fg, t.bg, 0.42), pane, t.fg, 4.5),
        focus: ensure(t.cursor, pane, t.fg, 3.0),
        ok: ensure(t.ansi[2], pane, t.fg, 3.0),
        run: ensure(t.ansi[3], pane, t.fg, 3.0),
        bad: ensure(t.ansi[1], pane, t.fg, 3.0),
        wait: ensure(t.ansi[4], pane, t.fg, 3.0),
        c1: ensure(mix(t.fg, t.bg, 0.45), pane, t.fg, 2.2),
        c2: ensure(t.ansi[5], pane, t.fg, 3.0),
        c3: ensure(t.ansi[6], pane, t.fg, 3.0),
        cursor: t.cursor,
        dark: if d { 1.0 } else { 0.0 },
        ansi: t.ansi,
        wall: t.bg,
    }
}

impl Theme {
    /// Crossfade between two themes (the `.theming` 200 ms transition, TOK-11).
    pub fn blend(&self, o: &Theme, k: f32) -> Theme {
        let m = |a: Rgba, b: Rgba| mix(a, b, k);
        let mut ansi = self.ansi;
        for (i, a) in ansi.iter_mut().enumerate() {
            *a = m(*a, o.ansi[i]);
        }
        Theme {
            bg: m(self.bg, o.bg),
            pane: m(self.pane, o.pane),
            side: m(self.side, o.side),
            fg: m(self.fg, o.fg),
            line: m(self.line, o.line),
            mute: m(self.mute, o.mute),
            focus: m(self.focus, o.focus),
            ok: m(self.ok, o.ok),
            run: m(self.run, o.run),
            bad: m(self.bad, o.bad),
            wait: m(self.wait, o.wait),
            c1: m(self.c1, o.c1),
            c2: m(self.c2, o.c2),
            c3: m(self.c3, o.c3),
            cursor: m(self.cursor, o.cursor),
            dark: self.dark + (o.dark - self.dark) * k,
            ansi,
            wall: m(self.wall, o.wall),
        }
    }
}

// The current theme. The app is single-threaded (winit loop / browser main thread), and the
// theme only changes between frames in App::update, so a plain static is enough here.
static mut CUR: Option<Theme> = None;

#[allow(static_mut_refs)]
#[inline]
pub fn th() -> &'static Theme {
    unsafe {
        if CUR.is_none() {
            CUR = Some(derive(theme_by_name("Kanagawa Dragon")));
        }
        CUR.as_ref().unwrap()
    }
}
#[allow(static_mut_refs)]
pub fn set_theme(t: Theme) {
    unsafe { CUR = Some(t) }
}

#[allow(non_snake_case)]
mod names {
    use super::*;
    #[inline] pub fn BG() -> Rgba { th().bg }
    #[inline] pub fn SIDE() -> Rgba { th().side }
    #[inline] pub fn PANE() -> Rgba { th().pane }
    #[inline] pub fn LINE() -> Rgba { th().line }
    #[inline] pub fn FG() -> Rgba { th().fg }
    #[inline] pub fn MUTE() -> Rgba { th().mute }
    #[inline] pub fn FOCUS() -> Rgba { th().focus }
    #[inline] pub fn OK() -> Rgba { th().ok }
    #[inline] pub fn RUN() -> Rgba { th().run }
    #[inline] pub fn BAD() -> Rgba { th().bad }
    #[inline] pub fn WAIT() -> Rgba { th().wait }
    #[inline] pub fn C1() -> Rgba { th().c1 }
    #[inline] pub fn C2() -> Rgba { th().c2 }
    #[inline] pub fn C3() -> Rgba { th().c3 }
    #[inline] pub fn CURSOR() -> Rgba { th().cursor }
    #[inline] pub fn ANSI() -> &'static [Rgba; 16] { &th().ansi }
    #[inline] pub fn H4() -> Rgba { alpha(th().fg, 0.04) }
    #[inline] pub fn H6() -> Rgba { alpha(th().fg, 0.06) }
    #[inline] pub fn H8() -> Rgba { alpha(th().fg, 0.08) }
    #[inline] pub fn H11() -> Rgba { alpha(th().fg, 0.11) }
}
pub use names::*;
