//! Kanagawa Dragon tokens (SPEC.md), text helpers, and the mockup's icons.
//!
//! Icons are the mockup's 24x24 stroke SVGs (`IP` in shell.html). GPUI draws an
//! `svg()` element as a monochrome mask tinted with the text colour, so the SVGs
//! are served from memory by a tiny `AssetSource`.

use gpui::{AssetSource, FontFeatures, Hsla, SharedString, Styled, Svg, px, rgb, svg};
use std::borrow::Cow;
use std::sync::Arc;

pub const BG: u32 = 0x0e0d0d;
pub const SIDE: u32 = 0x110f0f;
pub const PANE: u32 = 0x1e1c1c;
pub const LINE: u32 = 0x2f2d2d;
pub const FG: u32 = 0xc5c9c5;
pub const MUTE: u32 = 0x838683;
pub const FOCUS: u32 = 0xc8c093;
pub const OK: u32 = 0x8a9a7b;
pub const RUN: u32 = 0xc4b28a;
pub const BAD: u32 = 0xc4746e;
pub const WAIT: u32 = 0x8ba4b0;
pub const SERIES: [u32; 6] = [0x8ba4b0, 0xc4b28a, 0xa292a3, 0x8ea4a2, 0x8a9a7b, 0xc4746e];
/// The mockup's `--c3` (ansi 6): Health ring, sparklines, job bars.
pub const C3: u32 = 0x8ea4a2;
/// Kanagawa Dragon ANSI 0..8 (terminal and btop colours).
pub const ANSI: [u32; 9] = [0x0d0c0c, 0xc4746e, 0x8a9a7b, 0xc4b28a, 0x8ba4b0, 0xa292a3, 0x8ea4a2, 0xc8c093, 0xa6a69c];
/// Chart arm colours: control, then the compared arm. Brighter than the mockup so the lines pop.
pub const ARM_COL: [u32; 2] = [0x7fb4ca, 0xe6c384];

pub const MONO: &str = "JetBrains Mono";

#[cfg(target_os = "macos")]
pub const MOD: &str = "⌘";
#[cfg(not(target_os = "macos"))]
pub const MOD: &str = "Ctrl ";
/// The view switch uses ⌘ on Mac. Off-Mac it is Alt, as in the mockup, because
/// Ctrl+1..4 belongs to the machine bar (see RESULTS.md, "keys").
#[cfg(target_os = "macos")]
pub const VMOD: &str = "⌘";
#[cfg(not(target_os = "macos"))]
pub const VMOD: &str = "Alt ";

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}
pub fn ca(hex: u32, a: f32) -> Hsla {
    let mut h: Hsla = rgb(hex).into();
    h.a = a;
    h
}
/// sRGB mix like CSS `color-mix(in srgb, a (1-t), b t)`.
pub fn mix(a: u32, b: u32, t: f32) -> Hsla {
    let ch = |v: u32, s: u32| ((v >> s) & 0xff) as f32;
    let m = |s: u32| (ch(a, s) + (ch(b, s) - ch(a, s)) * t).round().clamp(0.0, 255.0) as u32;
    c((m(16) << 16) | (m(8) << 8) | m(0))
}
pub fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Search,
    Chev,
    Gear,
    X,
    Max,
    Cols,
    Rows,
    Term,
    Chart,
    Grid,
    List,
    Gauge,
    Server,
    Laptop,
    Cloud,
    Plus,
    #[allow(dead_code)]
    Check,
    Shield,
    ChevL,
    ChevR,
    Pulse,
    Msg,
}

impl Icon {
    fn name(self) -> &'static str {
        match self {
            Icon::Search => "search",
            Icon::Chev => "chev",
            Icon::Gear => "gear",
            Icon::X => "x",
            Icon::Max => "max",
            Icon::Cols => "cols",
            Icon::Rows => "rows",
            Icon::Term => "term",
            Icon::Chart => "chart",
            Icon::Grid => "grid",
            Icon::List => "list",
            Icon::Gauge => "gauge",
            Icon::Server => "server",
            Icon::Laptop => "laptop",
            Icon::Cloud => "cloud",
            Icon::Plus => "plus",
            Icon::Check => "check",
            Icon::Shield => "shield",
            Icon::ChevL => "chevl",
            Icon::ChevR => "chevr",
            Icon::Pulse => "pulse",
            Icon::Msg => "msg",
        }
    }
    fn body(name: &str) -> Option<&'static str> {
        Some(match name {
            "search" => r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"#,
            "chev" => r#"<path d="m6 9 6 6 6-6"/>"#,
            "gear" => r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#,
            "x" => r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#,
            "max" => r#"<path d="M15 3h6v6"/><path d="M9 21H3v-6"/><path d="m21 3-7 7"/><path d="m3 21 7-7"/>"#,
            "cols" => r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/>"#,
            "rows" => r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 12h18"/>"#,
            "term" => r#"<path d="m4 17 6-6-6-6"/><path d="M12 19h8"/>"#,
            "chart" => r#"<path d="M3 3v16a2 2 0 0 0 2 2h16"/><path d="m19 9-5 5-4-4-3 3"/>"#,
            "grid" => r#"<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/>"#,
            "list" => r#"<path d="M3 12h.01M3 18h.01M3 6h.01M8 12h13M8 18h13M8 6h13"/>"#,
            "gauge" => r#"<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>"#,
            "server" => r#"<rect width="20" height="8" x="2" y="2" rx="2"/><rect width="20" height="8" x="2" y="14" rx="2"/><path d="M6 6h.01M6 18h.01"/>"#,
            "laptop" => r#"<path d="M20 16V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9m16 0H4m16 0 1.28 2.55a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45L4 16"/>"#,
            "cloud" => r#"<path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/>"#,
            "plus" => r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#,
            "check" => r#"<path d="M20 6 9 17l-5-5"/>"#,
            "shield" => r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="M9.1 9a3 3 0 0 1 5.82 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>"#,
            "chevl" => r#"<path d="m15 18-6-6 6-6"/>"#,
            "chevr" => r#"<path d="m9 18 6-6-6-6"/>"#,
            "pulse" => r#"<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>"#,
            "msg" => r#"<path d="M7.9 20A9 9 0 1 0 4 16.1L2 22Z"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>"#,
            _ => return None,
        })
    }
}

/// `icon(Icon::Server, 14., FG)`: the mockup's stroke icon (stroke 1.5, round caps).
pub fn icon(i: Icon, size: f32, col: Hsla) -> Svg {
    svg().path(SharedString::from(format!("icons/{}.svg", i.name()))).size(px(size)).flex_none().text_color(col)
}

/// Serves `icons/<name>.svg` from the table above.
pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let Some(name) = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg")) else { return Ok(None) };
        let Some(body) = Icon::body(name) else { return Ok(None) };
        let s = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
        );
        Ok(Some(Cow::Owned(s.into_bytes())))
    }
    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
