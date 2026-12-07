//! Widgets shared by onboarding and settings: the app icon (spiral), the theme card,
//! segmented controls, toggles and buttons.

use super::theme::*;
use crate::gfx::paint::{alpha, hex, mix, Align, Painter, Rect, Rgba};

/// The six app-icon palettes (`icon()` in the mockup): background gradient (first, last
/// stop), spiral stroke (None = the rainbow), glow, end dot, light rim.
pub struct IconPal {
    pub bg: (Rgba, Rgba),
    pub diag: bool,
    pub stroke: Option<Rgba>,
    pub glow: f32,
    pub dot: Rgba,
    pub light: bool,
}

pub fn icon_pal(kind: &str) -> IconPal {
    match kind {
        "light" => IconPal { bg: (hex(0xffffff), hex(0xe9ebf2)), diag: false, stroke: None, glow: 0.35, dot: hex(0x3b3f8f), light: true },
        "tinted" => IconPal { bg: (hex(0x1d3f78), hex(0x0b1a38)), diag: false, stroke: Some(hex(0x9cc2ff)), glow: 0.25, dot: hex(0xe6f0ff), light: false },
        "aurora" => IconPal { bg: (hex(0x43d6d0), hex(0xb65cf0)), diag: true, stroke: Some(hex(0xffffff)), glow: 0.0, dot: hex(0xffffff), light: false },
        "ember" => IconPal { bg: (hex(0xffb35c), hex(0xd44a9b)), diag: true, stroke: Some(hex(0xffffff)), glow: 0.0, dot: hex(0xffffff), light: false },
        "paper" => IconPal { bg: (hex(0xfbf7ef), hex(0xe7dfcf)), diag: false, stroke: Some(hex(0x1f1b16)), glow: 0.0, dot: hex(0xc0501d), light: true },
        _ => IconPal { bg: (hex(0x2a2c36), hex(0x0a0b10)), diag: false, stroke: None, glow: 0.55, dot: hex(0xffffff), light: false },
    }
}

fn spiral() -> &'static [[f32; 2]] {
    static S: std::sync::OnceLock<Vec<[f32; 2]>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        (0..=140)
            .map(|i| {
                let a = -std::f32::consts::PI * 0.62 + i as f32 / 140.0 * std::f32::consts::PI * 3.5;
                let r = 30.0 - i as f32 / 140.0 * 23.5;
                [50.0 + a.cos() * r, 51.0 + a.sin() * r]
            })
            .collect()
    })
}

/// The rainbow gradient #5ee7df -> #6a8dff -> #b16cff -> #ff7ab6 at t (diagonal).
fn rainbow(t: f32) -> Rgba {
    let st = [(0.0, hex(0x5ee7df)), (0.35, hex(0x6a8dff)), (0.7, hex(0xb16cff)), (1.0, hex(0xff7ab6))];
    for w in st.windows(2) {
        if t <= w[1].0 {
            return mix(w[0].1, w[1].1, ((t - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0));
        }
    }
    st[3].1
}

/// The app icon: a squircle-ish rounded square (rx 22.4 %) with the spiral. Gradients have
/// two stops here (the mockup's aurora/ember have a middle stop too), and the glow is a wide
/// translucent stroke instead of a gaussian blur.
pub fn app_icon(p: &mut Painter, x: f32, y: f32, s: f32, kind: &str) {
    let pal = icon_pal(kind);
    let k = s / 100.0;
    let r = Rect::new(x, y, s, s);
    p.rect_grad(r, 22.4 * k, pal.bg.0, pal.bg.1, if pal.diag { [0.5, 0.5] } else { [0.0, 1.0] });
    let pts: Vec<[f32; 2]> = spiral().iter().map(|q| [x + q[0] * k, y + q[1] * k]).collect();
    let col = |q: [f32; 2]| -> Rgba {
        match pal.stroke {
            Some(c) => c,
            None => rainbow(((q[0] - x) + (q[1] - y)) / (2.0 * s)),
        }
    };
    if pal.glow > 0.0 {
        for w in pts.windows(2) {
            p.line(w[0], w[1], 14.0 * k, alpha(rainbow(((w[0][0] - x) + (w[0][1] - y)) / (2.0 * s)), pal.glow * 0.35));
        }
    }
    // soft drop shadow under the stroke
    for w in pts.windows(2) {
        p.line([w[0][0], w[0][1] + 1.6 * k], [w[1][0], w[1][1] + 1.6 * k], 9.0 * k, [0.0, 0.0, 0.0, 0.12]);
    }
    for w in pts.windows(2) {
        p.line(w[0], w[1], 8.2 * k, col(w[0]));
    }
    let e = *pts.last().unwrap();
    p.circle(e[0], e[1], 5.6 * k, pal.dot);
    // gloss: white 22 % at the top fading out by 42 %
    p.rect_grad(Rect::new(x, y, s, s * 0.42), 22.4 * k, [1.0, 1.0, 1.0, 0.22], [1.0, 1.0, 1.0, 0.0], [0.0, 1.0]);
    let rim = if pal.light { [0.0, 0.0, 0.0, 0.08] } else { [1.0, 1.0, 1.0, 0.14] };
    p.rect_border(r, 22.0 * k, [0.0; 4], 1.0, rim);
}

/// Theme card (SET-12): 176x100 in the theme's own colours, with its name below.
/// Returns the full hit rect (card + name).
pub fn theme_card(p: &mut Painter, x: f32, y: f32, t: &Ghostty, on: bool, hover: bool) -> Rect {
    let lift = if hover { -2.0 } else { 0.0 };
    let r = Rect::new(x, y + lift, 176.0, 100.0);
    if on {
        p.rect_border(Rect::new(r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 8.0), 17.0, [0.0; 4], 2.0, FG());
    }
    p.rect_border(r, 14.0, t.bg, 1.0, alpha(t.fg, 0.12));
    // row 1: Aa, ~/ tag, cursor block
    p.text(r.x + 14.0, r.y + 10.0, "Aa", &AA, t.fg, Align::Left);
    let tag = Rect::new(r.x + 62.0, r.y + 18.0, 26.0, 18.0);
    p.rect(tag, 4.0, mix(t.bg, t.ansi[4], 0.22));
    p.text_mid(tag.cx(), tag.cy(), "~/", &M11, t.ansi[4], Align::Center);
    p.rect(Rect::new(tag.r() + 6.0, r.y + 15.0, 11.0, 24.0), 1.5, t.cursor);
    // palette dots: 8 overlapping 17px dots with a bg ring
    for i in 0..8 {
        let c = if i == 0 { mix(t.bg, t.fg, 0.18) } else { t.ansi[i] };
        let cx = r.x + 14.0 + 8.5 + i as f32 * 12.0;
        let cy = r.b() - 14.0 - 8.5;
        p.circle(cx, cy, 10.0, t.bg);
        p.circle(cx, cy, 8.5, c);
    }
    let st = if on { &T12M } else { &T12 };
    p.text_box(x, y + 106.0, 176.0, 1, t.name, st, if on { FG() } else { MUTE() });
    Rect::new(x - 4.0, y - 4.0, 184.0, 128.0)
}

pub const AA: crate::gfx::text::TStyle = crate::gfx::text::TStyle::new(crate::gfx::text::Font::SansMed, 26.0).lh(32.0);

/// Segmented control (SET-04 / TOP-02 look): h8 track, 24px buttons, the on button gets a
/// pane fill with a ring and shadow. Returns each button's rect.
pub fn segment(p: &mut Painter, x: f32, y: f32, labels: &[&str], on: usize, hover: Option<usize>) -> Vec<Rect> {
    let pad = 2.0;
    let ws: Vec<f32> = labels.iter().map(|l| p.measure(l, &T12M)[0] + 20.0).collect();
    let total: f32 = ws.iter().sum::<f32>() + pad * 2.0;
    let track = Rect::new(x, y, total, 24.0 + pad * 2.0);
    p.rect(track, 8.0, H8());
    let mut out = Vec::new();
    let mut bx = x + pad;
    for (i, l) in labels.iter().enumerate() {
        let b = Rect::new(bx, y + pad, ws[i], 24.0);
        if i == on {
            p.shadow(b, 6.0, 1.0, 2.0, [0.0, 0.0, 0.0, 0.18]);
            p.rect_border(b, 6.0, PANE(), 1.0, LINE());
        } else if hover == Some(i) {
            p.rect(b, 6.0, H6());
        }
        p.text_mid(b.cx(), b.cy(), l, &T12M, if i == on || hover == Some(i) { FG() } else { MUTE() }, Align::Center);
        out.push(b);
        bx += ws[i];
    }
    out
}

/// Width a segment would take.
pub fn segment_w(p: &mut Painter, labels: &[&str]) -> f32 {
    labels.iter().map(|l| p.measure(l, &T12M)[0] + 20.0).sum::<f32>() + 4.0
}

/// Toggle (SET-05): 38x22, off h11, on ok with the knob moved 16px. `k` is 0..1 (animated).
pub fn toggle(p: &mut Painter, x: f32, y: f32, k: f32) -> Rect {
    let r = Rect::new(x, y, 38.0, 22.0);
    p.rect(r, 11.0, mix(H11(), OK(), k));
    let kx = r.x + 3.0 + 8.0 + 16.0 * k;
    p.shadow(Rect::new(kx - 8.0, r.y + 3.0, 16.0, 16.0), 8.0, 1.0, 2.0, [0.0, 0.0, 0.0, 0.2]);
    p.circle(kx, r.cy(), 8.0, [1.0, 1.0, 1.0, 1.0]);
    r
}

/// Button: `primary` is fg-filled with bg text (`.btn.pri`), `blue` wait-filled, otherwise a
/// bordered button.
pub fn button(p: &mut Painter, r: Rect, label: &str, kind: u8, hover: bool, enabled: bool) {
    let a = if enabled { 1.0 } else { 0.5 };
    p.save();
    p.opacity *= a;
    match kind {
        1 => {
            p.rect(r, 11.0, if hover { mix(FG(), BG(), 0.1) } else { FG() });
            p.text_mid(r.cx(), r.cy(), label, &T13M, BG(), Align::Center);
        }
        2 => {
            p.rect(r, 7.0, if hover { mix(WAIT(), FG(), 0.15) } else { WAIT() });
            p.text_mid(r.cx(), r.cy(), label, &T12M, BG(), Align::Center);
        }
        _ => {
            p.rect_border(r, 7.0, if hover { H8() } else { H4() }, 1.0, LINE());
            p.text_mid(r.cx(), r.cy(), label, &T12M, FG(), Align::Center);
        }
    }
    p.restore();
}
