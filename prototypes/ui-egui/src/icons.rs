//! The mockup's Lucide-style icons (`IP`, `I()`): 24-unit strokes, no fill,
//! width 1.5, round caps and joins. Each icon is rasterised once per pixel size
//! with resvg into a white texture, then drawn tinted with the wanted colour.

use egui::{Color32, Context, Pos2, Rect, Shape, TextureHandle, TextureOptions, pos2, vec2};
use std::collections::HashMap;
use std::cell::RefCell;

thread_local! {
    static CTX: RefCell<Option<Context>> = const { RefCell::new(None) };
    static CACHE: RefCell<HashMap<(String, u32), TextureHandle>> = RefCell::new(HashMap::new());
}

/// Call once per frame so the painters can make textures.
pub fn set_ctx(ctx: &Context) {
    CTX.with(|c| {
        if c.borrow().is_none() {
            *c.borrow_mut() = Some(ctx.clone());
        }
    });
}

pub fn body(name: &str) -> &'static str {
    crate::icons_raw::IP.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or("")
}

/// Rasterise an SVG document at `px` pixels square (white strokes) and cache it.
pub fn svg_texture(key: &str, svg: &str, px: u32) -> Option<TextureHandle> {
    let ctx = CTX.with(|c| c.borrow().clone())?;
    let k = (key.to_string(), px);
    if let Some(t) = CACHE.with(|c| c.borrow().get(&k).cloned()) {
        return Some(t);
    }
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(svg, &opt).ok()?;
    let mut pm = resvg::tiny_skia::Pixmap::new(px, px)?;
    let sz = tree.size();
    let s = px as f32 / sz.width().max(sz.height());
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
    // tiny-skia stores premultiplied RGBA
    let img = egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], pm.data());
    let tex = ctx.load_texture(format!("svg:{key}:{px}"), img, TextureOptions::LINEAR);
    CACHE.with(|c| c.borrow_mut().insert(k, tex.clone()));
    Some(tex)
}

fn ppp() -> f32 {
    CTX.with(|c| c.borrow().as_ref().map(|c| c.pixels_per_point()).unwrap_or(1.0))
}

/// Draw icon `name` centred at `c`, `size` points square, in `col`. `sw` is the stroke width in 24-unit space.
pub fn icon_w(out: &mut Vec<Shape>, name: &str, c: Pos2, size: f32, col: Color32, sw: f32) {
    let px = (size * ppp()).round().max(4.0) as u32;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="#ffffff" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round">{}</svg>"##,
        body(name)
    );
    if let Some(t) = svg_texture(&format!("{name}@{sw}"), &svg, px) {
        let r = Rect::from_center_size(c, vec2(size, size));
        out.push(Shape::image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), col));
    }
}
pub fn icon(out: &mut Vec<Shape>, name: &str, c: Pos2, size: f32, col: Color32) {
    icon_w(out, name, c, size, col, 1.5);
}
/// A full-colour SVG (app icons, the QR): drawn untinted.
pub fn svg(out: &mut Vec<Shape>, key: &str, doc: &str, r: Rect, op: f32) {
    let px = (r.width() * ppp()).round().max(4.0) as u32;
    if let Some(t) = svg_texture(key, doc, px) {
        out.push(Shape::image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha((op * 255.0) as u8)));
    }
}
