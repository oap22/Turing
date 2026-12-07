//! The mockup's app icon (`icon()`, a gradient tile with a spiral) and the fake QR code
//! (`qr()`), built as the same SVG text and drawn in full colour with GPUI's `img()`
//! (resvg underneath, so the gradients, the glow blur and the drop shadow all render).

use gpui::{Image, ImageFormat};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

fn spiral() -> (String, (f32, f32)) {
    let mut pts = vec![];
    for i in 0..=140 {
        let a = -std::f32::consts::PI * 0.62 + i as f32 / 140. * std::f32::consts::PI * 3.5;
        let r = 30. - i as f32 / 140. * 23.5;
        pts.push((50. + a.cos() * r, 51. + a.sin() * r));
    }
    let s = pts.iter().map(|p| format!("{:.2},{:.2}", p.0, p.1)).collect::<Vec<_>>().join(" ");
    (s, *pts.last().unwrap())
}

/// The icon's SVG body (inside a 100x100 viewBox), for `kind` = dark, light, tinted, aurora, ember, paper.
fn body(kind: &str, g: &str) -> String {
    let (sps, end) = spiral();
    let (bg, stroke, glow, dot) = match kind {
        "light" => (r##"<linearGradient id="GB" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#e9ebf2"/></linearGradient>"##, "url(#GR)", 0.35, "#3b3f8f"),
        "tinted" => (r##"<linearGradient id="GB" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1d3f78"/><stop offset="1" stop-color="#0b1a38"/></linearGradient>"##, "#9cc2ff", 0.25, "#e6f0ff"),
        "aurora" => (r##"<linearGradient id="GB" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#43d6d0"/><stop offset=".45" stop-color="#5b74f5"/><stop offset="1" stop-color="#b65cf0"/></linearGradient>"##, "#fff", 0.0, "#fff"),
        "ember" => (r##"<linearGradient id="GB" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffb35c"/><stop offset=".5" stop-color="#ff6a6a"/><stop offset="1" stop-color="#d44a9b"/></linearGradient>"##, "#fff", 0.0, "#fff"),
        "paper" => (r##"<linearGradient id="GB" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fbf7ef"/><stop offset="1" stop-color="#e7dfcf"/></linearGradient>"##, "#1f1b16", 0.0, "#c0501d"),
        _ => (r##"<linearGradient id="GB" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2a2c36"/><stop offset="1" stop-color="#0a0b10"/></linearGradient>"##, "url(#GR)", 0.55, "#fff"),
    };
    let light = matches!(kind, "light" | "paper");
    let glow_el = if glow > 0.0 {
        format!(r##"<polyline points="{sps}" fill="none" stroke="url(#GR)" stroke-width="12" opacity="{glow}" filter="url(#GF)"/>"##)
    } else {
        String::new()
    };
    let s = format!(
        r##"<defs><clipPath id="GC"><rect width="100" height="100" rx="22.4"/></clipPath><linearGradient id="GH" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".22"/><stop offset=".42" stop-color="#fff" stop-opacity="0"/></linearGradient><linearGradient id="GR" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5ee7df"/><stop offset=".35" stop-color="#6a8dff"/><stop offset=".7" stop-color="#b16cff"/><stop offset="1" stop-color="#ff7ab6"/></linearGradient>{bg}<filter id="GF" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="6"/></filter><filter id="GS" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="0" dy="1.6" stdDeviation="1.6" flood-opacity=".28"/></filter></defs><g clip-path="url(#GC)"><rect width="100" height="100" fill="url(#GB)"/>{glow_el}<polyline points="{sps}" fill="none" stroke="{stroke}" stroke-width="8.2" stroke-linecap="round" stroke-linejoin="round" filter="url(#GS)"/><circle cx="{:.2}" cy="{:.2}" r="5.6" fill="{dot}" filter="url(#GS)"/><rect width="100" height="100" fill="url(#GH)"/></g><rect x=".5" y=".5" width="99" height="99" rx="22" fill="none" stroke="{}" stroke-opacity="{}"/>"##,
        end.0,
        end.1,
        if light { "#000" } else { "#fff" },
        if light { 0.08 } else { 0.14 }
    );
    s.replace("\"G", &format!("\"{g}")).replace("(#G", &format!("(#{g}"))
}

thread_local! {
    static CACHE: RefCell<HashMap<String, Arc<Image>>> = RefCell::new(HashMap::new());
}
fn cached(key: String, make: impl FnOnce() -> String) -> Arc<Image> {
    CACHE.with(|c| {
        c.borrow_mut().entry(key).or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, make().into_bytes()))).clone()
    })
}

/// The app icon as an image (`px` = rendered size; the SVG is sized for it so it stays crisp).
pub fn app_icon(kind: &str, px: u32) -> Arc<Image> {
    let k = kind.to_string();
    cached(format!("icon:{kind}:{px}"), move || {
        format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="{px}" height="{px}">{}</svg>"##, body(&k, "a"))
    })
}

/// The mockup's `qr()`: seeded dots (seed 11, 25x25), three finder squares, the aurora icon in the middle.
pub fn qr(px: u32) -> Arc<Image> {
    cached(format!("qr:{px}"), move || {
        let mut s: u64 = 11;
        let mut r = || {
            s = s * 16807 % 2147483647;
            s as f32 / 2147483647.
        };
        let (n, c) = (25, 6.4f32);
        let mut parts = String::new();
        for y in 0..n {
            for x in 0..n {
                let in_f = (x < 8 && y < 8) || (x > 16 && y < 8) || (x < 8 && y > 16);
                let in_c = x > 8 && x < 16 && y > 8 && y < 16;
                if !in_f && !in_c && r() > 0.5 {
                    parts += &format!(r##"<circle cx="{}" cy="{}" r="{}" fill="#111"/>"##, x as f32 * c + c / 2., y as f32 * c + c / 2., c * 0.42);
                }
            }
        }
        for (x, y) in [(0., 0.), (18., 0.), (0., 18.)] {
            parts += &format!(
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="none" stroke="#111" stroke-width="{c}"/><rect x="{}" y="{}" width="{}" height="{}" rx="{c}" fill="#111"/>"##,
                x * c + c / 2.,
                y * c + c / 2.,
                6. * c,
                6. * c,
                2.1 * c,
                (x + 2.) * c,
                (y + 2.) * c,
                3. * c,
                3. * c
            );
        }
        let w = n as f32 * c;
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {w}" width="{px}" height="{px}">{parts}<g transform="translate({} {}) scale({})">{}</g></svg>"##,
            9.4 * c,
            9.4 * c,
            6.2 * c / 100.,
            body("aurora", "q")
        )
    })
}
