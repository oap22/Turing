//! The bundle and the in-app mark share one source.
use gpui::{Image, ImageFormat};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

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
    cached(format!("icon:{kind}:{px}"), move || {
        let svg = include_str!("../assets/turing.svg").replace("1024", &px.to_string());
        let (top, bottom, accent) = match kind {
            "light" => ("#40515b", "#233139", "#98ffe2"),
            "tinted" => ("#284770", "#112442", "#acd6ff"),
            "aurora" => ("#5443ae", "#1e2458", "#72ffe4"),
            "ember" => ("#a13a2e", "#421321", "#ffd675"),
            "paper" => ("#655747", "#302920", "#ffbc89"),
            _ => return svg,
        };
        svg.replace("#30383d", top).replace("#101417", bottom).replace("#6fefd0", accent)
    })
}
