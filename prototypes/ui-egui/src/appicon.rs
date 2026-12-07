//! The mockup's app icons (`icon(kind)`, shell.html l.445 to 458): a rounded
//! square with a spiral stroke ending in a dot. Ported to an SVG string and
//! rasterised by resvg (gradients, blur and drop shadow included).

use std::fmt::Write;

fn spiral() -> String {
    let mut s = String::new();
    for i in 0..=140 {
        let a = -std::f64::consts::PI * 0.62 + i as f64 / 140.0 * std::f64::consts::PI * 3.5;
        let r = 30.0 - i as f64 / 140.0 * 23.5;
        let _ = write!(s, "{:.2},{:.2} ", 50.0 + a.cos() * r, 51.0 + a.sin() * r);
    }
    s
}
fn end() -> (f64, f64) {
    let a = -std::f64::consts::PI * 0.62 + std::f64::consts::PI * 3.5;
    let r = 30.0 - 23.5;
    (50.0 + a.cos() * r, 51.0 + a.sin() * r)
}

pub const KINDS: [&str; 6] = ["light", "dark", "tinted", "aurora", "ember", "paper"];

/// The SVG for one icon kind.
pub fn svg(kind: &str) -> String {
    let rainbow = r##"<linearGradient id="r" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5ee7df"/><stop offset=".35" stop-color="#6a8dff"/><stop offset=".7" stop-color="#b16cff"/><stop offset="1" stop-color="#ff7ab6"/></linearGradient>"##;
    let (bg, stroke, glow, dot) = match kind {
        "light" => (r##"<linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#e9ebf2"/></linearGradient>"##, "url(#r)", 0.35, "#3b3f8f"),
        "tinted" => (r##"<linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1d3f78"/><stop offset="1" stop-color="#0b1a38"/></linearGradient>"##, "#9cc2ff", 0.25, "#e6f0ff"),
        "aurora" => (r##"<linearGradient id="b" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#43d6d0"/><stop offset=".45" stop-color="#5b74f5"/><stop offset="1" stop-color="#b65cf0"/></linearGradient>"##, "#fff", 0.0, "#fff"),
        "ember" => (r##"<linearGradient id="b" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffb35c"/><stop offset=".5" stop-color="#ff6a6a"/><stop offset="1" stop-color="#d44a9b"/></linearGradient>"##, "#fff", 0.0, "#fff"),
        "paper" => (r##"<linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fbf7ef"/><stop offset="1" stop-color="#e7dfcf"/></linearGradient>"##, "#1f1b16", 0.0, "#c0501d"),
        _ => (r##"<linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2a2c36"/><stop offset="1" stop-color="#0a0b10"/></linearGradient>"##, "url(#r)", 0.55, "#fff"),
    };
    let sp = spiral();
    let (ex, ey) = end();
    let glow_el = if glow > 0.0 { format!(r##"<polyline points="{sp}" fill="none" stroke="url(#r)" stroke-width="12" opacity="{glow}" filter="url(#f)"/>"##) } else { String::new() };
    let light = kind == "light" || kind == "paper";
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"><defs><clipPath id="c"><rect width="100" height="100" rx="22.4"/></clipPath><linearGradient id="h" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".22"/><stop offset=".42" stop-color="#fff" stop-opacity="0"/></linearGradient>{rainbow}{bg}<filter id="f" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="6"/></filter><filter id="s" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="0" dy="1.6" stdDeviation="1.6" flood-opacity=".28"/></filter></defs><g clip-path="url(#c)"><rect width="100" height="100" fill="url(#b)"/>{glow_el}<polyline points="{sp}" fill="none" stroke="{stroke}" stroke-width="8.2" stroke-linecap="round" stroke-linejoin="round" filter="url(#s)"/><circle cx="{ex:.2}" cy="{ey:.2}" r="5.6" fill="{dot}" filter="url(#s)"/><rect width="100" height="100" fill="url(#h)"/></g><rect x=".5" y=".5" width="99" height="99" rx="22" fill="none" stroke="{}" stroke-opacity="{}"/></svg>"##,
        if light { "#000" } else { "#fff" },
        if light { 0.08 } else { 0.14 }
    )
}

/// The icon the settings pick (`iconSVG`): Dynamic follows the theme.
pub fn current_kind() -> &'static str {
    let st = crate::settings::get("iconStyle");
    match st.as_str() {
        "aurora" => "aurora",
        "ember" => "ember",
        "paper" => "paper",
        _ => {
            if crate::theme::dark() {
                "dark"
            } else {
                "light"
            }
        }
    }
}

/// Draw icon `kind` into `r`, with the `.iset svg` drop shadow (0 6 10 at 30 %).
pub fn draw(out: &mut Vec<egui::Shape>, kind: &str, r: egui::Rect, op: f32, shadow: bool) {
    if shadow {
        let sh = egui::epaint::Shadow { offset: [0, 6], blur: 10, spread: 0, color: egui::Color32::from_black_alpha((77.0 * op) as u8) };
        out.push(egui::Shape::Rect(sh.as_shape(r.shrink(r.width() * 0.04), (r.width() * 0.224) as u8)));
    }
    crate::icons::svg(out, &format!("appicon-{kind}"), &svg(kind), r, op);
}
