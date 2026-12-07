use crate::gfx::paint::{alpha, hex, Rgba};
use crate::gfx::text::{Font, TStyle};

pub const BG: Rgba = hex(0x0e0d0d);
pub const SIDE: Rgba = hex(0x110f0f);
pub const PANE: Rgba = hex(0x1e1c1c);
pub const LINE: Rgba = hex(0x2f2d2d);
pub const FG: Rgba = hex(0xc5c9c5);
pub const MUTE: Rgba = hex(0x838683);
pub const FOCUS: Rgba = hex(0xc8c093);
pub const OK: Rgba = hex(0x8a9a7b);
pub const RUN: Rgba = hex(0xc4b28a);
pub const BAD: Rgba = hex(0xc4746e);
pub const WAIT: Rgba = hex(0x8ba4b0);
pub const C2: Rgba = hex(0xa292a3);
pub const SERIES: [Rgba; 6] = [hex(0x8ba4b0), hex(0xc4b28a), hex(0xa292a3), hex(0x8ea4a2), hex(0x8a9a7b), hex(0xc4746e)];
pub const H4: Rgba = alpha(FG, 0.04);
pub const H6: Rgba = alpha(FG, 0.06);
pub const H8: Rgba = alpha(FG, 0.08);
pub const H11: Rgba = alpha(FG, 0.11);

pub const T12: TStyle = TStyle::new(Font::Sans, 12.0).lh(16.0);
pub const T12M: TStyle = TStyle::new(Font::SansMed, 12.0).lh(16.0);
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

/// Kanagawa Dragon's 16 ANSI colours (terminal + btop).
pub const ANSI: [Rgba; 16] = [
    hex(0x0d0c0c), hex(0xc4746e), hex(0x8a9a7b), hex(0xc4b28a), hex(0x8ba4b0), hex(0xa292a3), hex(0x8ea4a2), hex(0xc8c093),
    hex(0xa6a69c), hex(0xe46876), hex(0x87a987), hex(0xe6c384), hex(0x7fb4ca), hex(0x938aa9), hex(0x7aa89f), hex(0xc5c9c5),
];
/// The mockup's derived c3 (ansi 6): sparklines, ring, job gauges.
pub const C3: Rgba = hex(0x8ea4a2);
/// Chart arm colours (SPEC-v2: brighter than the mockup): control, the compared arm.
pub const ARM_COL: [Rgba; 2] = [hex(0x7fb4ca), hex(0xe6c384)];
pub const T125M: TStyle = TStyle::new(Font::SansMed, 12.5).lh(16.0);
pub const T115: TStyle = TStyle::new(Font::Sans, 11.5).lh(15.0);
pub const M15: TStyle = TStyle::new(Font::Mono, 15.0).lh(17.0);
pub const M26: TStyle = TStyle::new(Font::Mono, 26.0).lh(28.0);
pub const T19M: TStyle = TStyle::new(Font::SansMed, 19.0).lh(25.0);
