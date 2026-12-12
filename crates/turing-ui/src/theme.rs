//! Colour tokens derived at runtime from a Ghostty theme (the mockup's `derive()`),
//! text helpers, and the mockup's icons.
//!
//! The colour constants (`BG`, `PANE`, `FG`, `ANSI[i]`, ...) are **token ids**, not colours:
//! values at or above `0x0100_0000` that `c()`, `ca()` and `mix()` resolve against the
//! current theme. So every view picks up a theme change on its next frame, and during the
//! theme crossfade (`theme` 200, linear) `resolve()` blends the old and new palettes. That
//! is how the mockup's `.theming` transition on every element is done here: GPUI has no
//! CSS transitions, but we redraw every frame while it runs.
//!
//! Icons are the mockup's 24x24 stroke SVGs (`IP` in shell.html, generated into
//! `gen_data.rs`). GPUI draws an `svg()` as a monochrome mask tinted with the text colour,
//! so the SVGs are served from memory by a tiny `AssetSource`.

use crate::gen_data;
use gpui::{AssetSource, FontFeatures, Hsla, SharedString, Styled, Svg, px, rgb, svg};
use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

const T0: u32 = 0x0100_0000;
pub const BG: u32 = T0;
pub const SIDE: u32 = T0 + 1;
pub const PANE: u32 = T0 + 2;
pub const LINE: u32 = T0 + 3;
pub const FG: u32 = T0 + 4;
pub const MUTE: u32 = T0 + 5;
pub const FOCUS: u32 = T0 + 6;
pub const OK: u32 = T0 + 7;
pub const RUN: u32 = T0 + 8;
pub const BAD: u32 = T0 + 9;
pub const WAIT: u32 = T0 + 10;
pub const C1: u32 = T0 + 11;
pub const C2: u32 = T0 + 12;
pub const C3: u32 = T0 + 13;
pub const CURSOR: u32 = T0 + 14;
/// Chart arm colours (SPEC-v2's #7fb4ca / #e6c384 are Kanagawa Dragon's bright blue and
/// bright yellow, so they are taken from ansi 12 / 11 of the theme, with a 3:1 contrast floor).
pub const ARM_COL: [u32; 2] = [T0 + 15, T0 + 16];
/// The theme's 16 ANSI colours.
pub const ANSI: [u32; 16] = [
    T0 + 32,
    T0 + 33,
    T0 + 34,
    T0 + 35,
    T0 + 36,
    T0 + 37,
    T0 + 38,
    T0 + 39,
    T0 + 40,
    T0 + 41,
    T0 + 42,
    T0 + 43,
    T0 + 44,
    T0 + 45,
    T0 + 46,
    T0 + 47,
];
const NTOK: usize = 48;

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    v: [u32; NTOK],
    pub dark: bool,
}

fn chan(v: u32, s: u32) -> f32 {
    ((v >> s) & 0xff) as f32
}
/// The mockup's `mix(a, b, t)` on raw rgb.
pub fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let m = |s: u32| (chan(a, s) + (chan(b, s) - chan(a, s)) * t).round().clamp(0.0, 255.0) as u32;
    (m(16) << 16) | (m(8) << 8) | m(0)
}
fn lum(h: u32) -> f32 {
    let f = |s: u32| {
        let v = chan(h, s) / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
}
pub fn contrast(a: u32, b: u32) -> f32 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
/// The mockup's `ensure()`: mix toward fg in 5 % steps until the contrast ratio is met.
fn ensure(col: u32, bg: u32, fg: u32, r: f32) -> u32 {
    let (mut t, mut o) = (0.0, col);
    while contrast(o, bg) < r && t < 1.0 {
        t += 0.05;
        o = mix_rgb(col, fg, t);
    }
    o
}

/// One Ghostty theme from `gen_data::THEMES`.
#[derive(Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    pub bg: u32,
    pub fg: u32,
    pub cursor: u32,
    pub ansi: [u32; 16],
}
pub fn themes() -> impl Iterator<Item = Theme> {
    let turing = [
        Theme { name: "Turing Graphite", dark: true, bg: 0x1b2026, fg: 0xe2e8ed, cursor: 0x75daca,
            ansi: [0x161a20,0xf28787,0x74d7b4,0xe6bd7c,0x8db8ea,0xc0a6ee,0x71cad8,0xc8d1da,
                   0x7a8794,0xff9d98,0x94e2c7,0xffd590,0x96c6ff,0xd8baff,0x8ce2e5,0xf1f4f7] },
        Theme { name: "Turing Mist", dark: false, bg: 0xffffff, fg: 0x202932, cursor: 0x00776c,
            ansi: [0x202932,0xb53e4e,0x11735e,0x966018,0x3563a5,0x7c52a0,0x176d86,0xc6cdd4,
                   0x697581,0xbf4a53,0x157f67,0x9b6314,0x315fa5,0x8252ac,0x267889,0xf7f9fa] },
    ];
    turing.into_iter().chain(gen_data::THEMES.iter().map(|t| Theme { name: t.0, dark: t.2, bg: t.3, fg: t.4, cursor: t.5, ansi: t.7 }))
}
/// Keep the original fallback for unknown saved themes.
pub fn theme(name: &str) -> Theme {
    themes().find(|t| t.name == name).unwrap_or_else(|| themes().find(|t| t.name == "Kanagawa Dragon").unwrap())
}

/// The mockup's `derive()`.
pub fn derive(th: &Theme) -> Palette {
    let d = th.dark;
    let (bg, fg, a) = (th.bg, th.fg, th.ansi);
    let pane = if d { mix_rgb(bg, fg, 0.035) } else { mix_rgb(bg, 0xffffff, 0.55) };
    let mut v = [0u32; NTOK];
    v[0] = mix_rgb(bg, 0, if d { 0.4 } else { 0.07 });
    v[1] = mix_rgb(bg, 0, if d { 0.3 } else { 0.045 });
    v[2] = pane;
    v[3] = mix_rgb(pane, fg, if d { 0.1 } else { 0.13 });
    if th.name == "Turing Mist" {
        v[0] = 0xf6f8fa;
        v[1] = 0xffffff;
        v[3] = 0xdce2e7;
    }
    v[4] = fg;
    v[5] = ensure(mix_rgb(fg, bg, 0.42), pane, fg, 4.5);
    v[6] = ensure(th.cursor, pane, fg, 3.0);
    v[7] = ensure(a[2], pane, fg, 3.0);
    v[8] = ensure(a[3], pane, fg, 3.0);
    v[9] = ensure(a[1], pane, fg, 3.0);
    v[10] = ensure(a[4], pane, fg, 3.0);
    v[11] = ensure(mix_rgb(fg, bg, 0.45), pane, fg, 2.2);
    v[12] = ensure(a[5], pane, fg, 3.0);
    v[13] = ensure(a[6], pane, fg, 3.0);
    v[14] = th.cursor;
    v[15] = ensure(a[12], pane, fg, 3.0);
    v[16] = ensure(a[11], pane, fg, 3.0);
    v[32..48].copy_from_slice(&a);
    Palette { v, dark: d }
}

struct State {
    cur: Palette,
    prev: Palette,
    fade: Option<(Instant, Duration)>,
    desat: f32,
}
thread_local! {
    static ST: RefCell<State> = RefCell::new({
        let p = derive(&theme("Kanagawa Dragon"));
        State { cur: p, prev: p, fade: None, desat: 0.0 }
    });
}

/// Switch palettes; with `fade` the old one crossfades into the new (the mockup's `.theming`).
pub fn set_palette(p: Palette, fade: Option<Duration>) {
    ST.with(|s| {
        let mut s = s.borrow_mut();
        if s.cur == p {
            return;
        }
        let now = Instant::now();
        // start from what is on screen now, so a retarget mid-fade does not jump
        let shown = Palette { v: std::array::from_fn(|i| resolve_in(&s, T0 + i as u32, now)), dark: s.cur.dark };
        s.prev = shown;
        s.cur = p;
        s.fade = fade.filter(|d| !d.is_zero()).map(|d| (now, d));
    });
}
pub fn palette_dark() -> bool {
    ST.with(|s| s.borrow().cur.dark)
}
/// True while the theme crossfade runs (the view must keep drawing frames).
pub fn fading(now: Instant) -> bool {
    ST.with(|s| s.borrow().fade.is_some_and(|(t, d)| now.saturating_duration_since(t) < d))
}
/// Desaturate every resolved colour (the reconnect demo's `saturate(.4)` on the views).
pub fn set_desat(f: f32) {
    ST.with(|s| s.borrow_mut().desat = f);
}
fn resolve_in(s: &State, v: u32, now: Instant) -> u32 {
    if v < T0 {
        return v;
    }
    let i = ((v - T0) as usize).min(NTOK - 1);
    match s.fade {
        Some((t, d)) => {
            let p = (now.saturating_duration_since(t).as_secs_f32() / d.as_secs_f32()).min(1.0);
            if p >= 1.0 { s.cur.v[i] } else { mix_rgb(s.prev.v[i], s.cur.v[i], p) }
        }
        None => s.cur.v[i],
    }
}
/// Token id (or plain 0xRRGGBB) -> 0xRRGGBB for this frame.
pub fn resolve(v: u32) -> u32 {
    if v < T0 {
        return v;
    }
    ST.with(|s| resolve_in(&s.borrow(), v, Instant::now()))
}

pub const MONO: &str = "JetBrains Mono";

// Keys (decided by Owen): on macOS exactly the mockup (⌘1/⌘2 views, ⌃1..4 machines);
// on Windows/Linux/web Ctrl+1/2 switch views and Alt+1..4 pick machines.
#[cfg(target_os = "macos")]
pub const MOD: &str = "⌘";
#[cfg(not(target_os = "macos"))]
pub const MOD: &str = "Ctrl ";
#[cfg(target_os = "macos")]
pub const SHIFT: &str = "⇧";
#[cfg(not(target_os = "macos"))]
pub const SHIFT: &str = "Shift ";
/// Machine-bar modifier label.
#[cfg(target_os = "macos")]
pub const MMOD: &str = "⌃";
#[cfg(not(target_os = "macos"))]
pub const MMOD: &str = "Alt ";
/// The real Ctrl key (the mockup's ⌃, e.g. ⌃⌘C).
#[cfg(target_os = "macos")]
pub const CTRL: &str = "⌃";
#[cfg(not(target_os = "macos"))]
pub const CTRL: &str = "Ctrl ";
/// A shortcut label: `k("D", true)` -> "⇧⌘D" on Mac, "Ctrl Shift D" elsewhere.
pub fn k(key: &str, shift: bool) -> String {
    if cfg!(target_os = "macos") {
        format!("{}⌘{key}", if shift { "⇧" } else { "" })
    } else {
        format!("Ctrl {}{key}", if shift { "Shift " } else { "" })
    }
}

fn to_hsla(hex: u32) -> Hsla {
    let mut h: Hsla = rgb(hex).into();
    let d = ST.with(|s| s.borrow().desat);
    if d > 0.0 {
        h.s *= 1.0 - d;
    }
    h
}
pub fn c(hex: u32) -> Hsla {
    to_hsla(resolve(hex))
}
static GLASS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// TOK-14: pane material. Glass makes panes 68 %, cards 70 % and the expander 80 % opaque, with a
/// 1 px top highlight on panes. The backdrop blur and saturate cannot be done (GPUI has no blur).
pub fn set_glass(on: bool) {
    GLASS.store(on, std::sync::atomic::Ordering::Relaxed)
}
pub fn glass() -> bool {
    GLASS.load(std::sync::atomic::Ordering::Relaxed)
}
/// `h` at alpha `a` when Glass is on, solid otherwise.
pub fn glass_a(mut h: Hsla, a: f32) -> Hsla {
    if glass() {
        h.a = a;
    }
    h
}
pub fn ca(hex: u32, a: f32) -> Hsla {
    let mut h = c(hex);
    h.a = a;
    h
}
/// sRGB mix like CSS `color-mix(in srgb, a (1-t), b t)`.
pub fn mix(a: u32, b: u32, t: f32) -> Hsla {
    to_hsla(mix_rgb(resolve(a), resolve(b), t))
}
pub fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// Every icon in the mockup's `IP` table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Search,
    Chev,
    ChevL,
    ChevR,
    Check,
    Clock,
    Undo,
    Gear,
    X,
    Max,
    Cols,
    Rows,
    Shield,
    Alert,
    Done,
    Msg,
    Term,
    Chart,
    Grid,
    List,
    Pulse,
    Gauge,
    Server,
    Laptop,
    Cloud,
    Phone,
    Bot,
    Eye,
    Command,
    Plus,
    Palette,
    Bell,
    App,
    Globe,
    Sparkle,
    Import,
    Arrow,
    Flask,
    Chip,
    Monitor,
    Box,
    Rocket,
    Zap,
}

impl Icon {
    pub fn name(self) -> &'static str {
        use Icon::*;
        match self {
            Search => "search",
            Chev => "chev",
            ChevL => "chevL",
            ChevR => "chevR",
            Check => "check",
            Clock => "clock",
            Undo => "undo",
            Gear => "gear",
            X => "x",
            Max => "max",
            Cols => "cols",
            Rows => "rows",
            Shield => "shield",
            Alert => "alert",
            Done => "done",
            Msg => "msg",
            Term => "term",
            Chart => "chart",
            Grid => "grid",
            List => "list",
            Pulse => "pulse",
            Gauge => "gauge",
            Server => "server",
            Laptop => "laptop",
            Cloud => "cloud",
            Phone => "phone",
            Bot => "bot",
            Eye => "eye",
            Command => "command",
            Plus => "plus",
            Palette => "palette",
            Bell => "bell",
            App => "app",
            Globe => "globe",
            Sparkle => "sparkle",
            Import => "import",
            Arrow => "arrow",
            Flask => "flask",
            Chip => "chip",
            Monitor => "monitor",
            Box => "box",
            Rocket => "rocket",
            Zap => "zap",
        }
    }
    /// The mockup's `MICONS`: the 8 machine icons with labels.
    pub const MACHINE: [(Icon, &'static str); 8] = [
        (Icon::Server, "Server"),
        (Icon::Chip, "GPU box"),
        (Icon::Monitor, "Desktop"),
        (Icon::Laptop, "Laptop"),
        (Icon::Cloud, "Cluster or cloud"),
        (Icon::Box, "Container or small board"),
        (Icon::Rocket, "Rocket"),
        (Icon::Zap, "Zap"),
    ];
}

/// `icon(Icon::Server, 14., c(FG))`: the mockup's stroke icon (stroke 1.5, round caps).
pub fn icon(i: Icon, size: f32, col: Hsla) -> Svg {
    svg().path(SharedString::from(format!("icons/{}.svg", i.name()))).size(px(size)).flex_none().text_color(col)
}

/// Serves `icons/<name>.svg` from the generated table.
pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let Some(name) = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg")) else { return Ok(None) };
        let Some(body) = gen_data::ICONS.iter().find(|(n, _)| *n == name).map(|x| x.1) else { return Ok(None) };
        let s = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
        );
        Ok(Some(Cow::Owned(s.into_bytes())))
    }
    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
