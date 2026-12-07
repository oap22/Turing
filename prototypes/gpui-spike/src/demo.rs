//! The demo view: a busy "Health + chart" background, glass panes, a board
//! with a lifted card, a closing pane, a pressed button, the command palette
//! over it all, and a row of panes staggering in from blur.

use gpui::prelude::FluentBuilder;
use gpui::{
    AssetSource, Context, Hsla, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement,
    PathBuilder, Render, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, img, point, px, rgb,
    svg,
};
use std::borrow::Cow;
use std::sync::Arc;
use web_time::Instant;

// Kanagawa Dragon, as in the mockup.
const BG: u32 = 0x181616;
const PANE: u32 = 0x1d1c19;
const SIDE: u32 = 0x12120f;
const FG: u32 = 0xc5c9c5;
const MUTE: u32 = 0x737c73;
const LINE: u32 = 0x2d2c28;
const COLORS: [u32; 6] = [0x8ba4b0, 0x87a987, 0xc4b28a, 0xc4746e, 0xa292a3, 0xb6927b];

/// Stagger timings from the mockup: each pane fades in over 520 ms, 55 ms apart.
pub const STAGGER_MS: f32 = 520.0;
pub const STAGGER_GAP_MS: f32 = 55.0;
pub const STAGGER_PANES: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Glass,
    Board,
    Stagger,
    All,
}

impl View {
    pub fn parse(name: &str) -> Self {
        match name {
            "glass" => View::Glass,
            "board" => View::Board,
            "stagger" => View::Stagger,
            _ => View::All,
        }
    }
    fn palette(self) -> bool {
        matches!(self, View::Glass | View::All)
    }
    fn board(self) -> bool {
        matches!(self, View::Board | View::All)
    }
    fn stagger(self) -> bool {
        matches!(self, View::Stagger | View::All)
    }
}

pub struct Demo {
    pub view: View,
    /// false draws the same tree without any transform or blur (what stock GPUI can do).
    pub effects: bool,
    /// With `effects`: which kinds to use (for attributing cost in the bench).
    pub transforms: bool,
    pub blurs: bool,
    /// Fixed animation time 0..1 for screenshots; `None` runs off the clock.
    pub fixed_t: Option<f32>,
    pub start: Instant,
    /// Extra card rotation, used by the hit test to make the difference measurable.
    pub card_extra_rotate: f32,
    pub card_hovered: bool,
    pub button_pressed: bool,
    pub card_scale: f32,
    pub card_rotate: f32,
    /// Bench layout: only the palette backdrop and the three transforms.
    pub minimal: bool,
    /// The lifted card's layout bounds (before its transform), recorded each frame.
    pub card_bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    image: Arc<Image>,
}

impl Demo {
    pub fn new(view: View, effects: bool, fixed_t: Option<f32>, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        let svg_image = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#8ba4b0"/><stop offset="1" stop-color="#c4746e"/></linearGradient></defs>
<rect x="2" y="2" width="60" height="60" rx="14" fill="url(#g)"/><circle cx="32" cy="32" r="14" fill="#181616" opacity="0.6"/></svg>"##;
        Self {
            view,
            effects,
            transforms: true,
            blurs: true,
            fixed_t,
            start: Instant::now(),
            card_extra_rotate: 0.0,
            card_hovered: false,
            button_pressed: fixed_t.is_some(),
            card_scale: 1.02,
            card_rotate: 1.2,
            minimal: false,
            card_bounds: Default::default(),
            image: Arc::new(Image::from_bytes(ImageFormat::Svg, svg_image.as_bytes().to_vec())),
        }
    }

    fn t(&self, window: &mut Window) -> f32 {
        match self.fixed_t {
            Some(t) => t,
            None => {
                // Loop the stagger every 2.5 s in the live window.
                window.request_animation_frame();
                let ms = self.start.elapsed().as_secs_f32() * 1000.0 % 2500.0;
                (ms / (STAGGER_MS + STAGGER_GAP_MS * STAGGER_PANES as f32)).min(1.0)
            }
        }
    }
}

fn hsla(color: u32, alpha: f32) -> Hsla {
    let mut c: Hsla = rgb(color).into();
    c.a = alpha;
    c
}

fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

fn label(text: impl Into<SharedString>, size: f32, color: u32) -> impl IntoElement {
    div().text_size(px(size)).text_color(rgb(color)).child(text.into())
}

/// A busy chart: six noisy series with filled areas and a grid.
fn chart(seed: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            for i in 0..6 {
                let y = y0 + h * i as f32 / 5.0;
                let mut grid = PathBuilder::stroke(px(1.0));
                grid.move_to(point(px(x0), px(y)));
                grid.line_to(point(px(x0 + w), px(y)));
                if let Ok(p) = grid.build() {
                    window.paint_path(p, hsla(FG, 0.06));
                }
            }
            for (k, color) in COLORS.iter().enumerate() {
                let n = 120;
                let pts: Vec<_> = (0..=n)
                    .map(|i| {
                        let x = i as f32 / n as f32;
                        let s = (seed as f32) * 0.7 + k as f32 * 1.3;
                        let v = 0.5
                            + 0.25 * (x * 9.0 + s).sin()
                            + 0.12 * (x * 31.0 + s * 2.0).sin()
                            + 0.06 * (x * 77.0 + s * 3.0).cos()
                            - 0.3 * x * (k as f32 / 6.0);
                        point(px(x0 + x * w), px(y0 + h * (1.0 - v.clamp(0.02, 0.98))))
                    })
                    .collect();
                let mut area = PathBuilder::fill();
                area.move_to(point(px(x0), px(y0 + h)));
                for p in &pts {
                    area.line_to(*p);
                }
                area.line_to(point(px(x0 + w), px(y0 + h)));
                area.close();
                if let Ok(p) = area.build() {
                    window.paint_path(p, hsla(*color, 0.10));
                }
                let mut line = PathBuilder::stroke(px(1.6));
                line.move_to(pts[0]);
                for p in &pts[1..] {
                    line.line_to(*p);
                }
                if let Ok(p) = line.build() {
                    window.paint_path(p, rgb(*color));
                }
            }
        },
    )
    .size_full()
}

fn pane(title: &str, body: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(px(12.))
        .bg(rgb(PANE))
        .border_1()
        .border_color(rgb(LINE))
        .overflow_hidden()
        .child(label(title.to_string(), 12., MUTE))
        .child(body)
}

fn bars(seed: usize) -> impl IntoElement {
    div().flex().items_end().gap_1().h(px(60.)).children((0..24).map(move |i| {
        let v = 0.2 + 0.8 * (((i * 7 + seed * 13) % 17) as f32 / 16.0);
        div().w(px(8.)).h(px(60. * v)).rounded(px(2.)).bg(rgb(COLORS[(i + seed) % 6]))
    }))
}

fn health_grid() -> impl IntoElement {
    let metric = |name: &str, value: &str, seed: usize| {
        pane(
            name,
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(label(value.to_string(), 28., FG))
                .child(bars(seed)),
        )
        .flex_1()
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .size_full()
        .child(pane("Loss · runs/wm-ablate-03", div().h(px(330.)).child(chart(3))).flex_none())
        .child(
            div()
                .flex()
                .gap_2()
                .child(metric("GPU util", "94 %", 1))
                .child(metric("Memory", "71.2 GB", 2))
                .child(metric("Power", "88 W", 3)),
        )
        .child(
            div().flex().gap_2().child(metric("Tokens/s", "41 803", 4)).child(metric("Queue", "12 jobs", 5)),
        )
}

const ICON_SEARCH: &str = "icons/search.svg";
const ICON_ROW: &str = "icons/row.svg";

fn palette(effects: bool) -> impl IntoElement {
    let rows = [
        ("Open run · wm-ablate-03", "↵"),
        ("Split pane right", "Ctrl D"),
        ("Restart job on cthulhu", ""),
        ("Toggle glass material", ""),
        ("Settings", "Ctrl ,"),
    ];
    div()
        .absolute()
        .top(px(120.))
        .left(px(150.))
        .w(px(600.))
        .rounded(px(14.))
        .border_1()
        .border_color(hsla(FG, 0.10))
        // Glass: a tinted fill over a blurred backdrop. Without blur the same tint
        // has to be nearly opaque to keep the text readable.
        .bg(if effects { hsla(SIDE, 0.62) } else { hsla(SIDE, 0.90) })
        .when(effects, |d| d.backdrop_blur(px(30.)))
        .shadow(vec![gpui::BoxShadow {
            color: hsla(0x000000, 0.35),
            offset: point(px(0.), px(20.)),
            blur_radius: px(60.),
            spread_radius: px(0.),
            inset: false,
        }])
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_4()
                .h(px(52.))
                .border_b_1()
                .border_color(hsla(FG, 0.08))
                .child(svg().path(ICON_SEARCH).size(px(16.)).text_color(rgb(MUTE)))
                .child(label("res", 16., FG))
                .child(div().w(px(2.)).h(px(18.)).bg(rgb(COLORS[0]))),
        )
        .child(div().flex().flex_col().p_1().children(rows.iter().enumerate().map(|(i, (name, key))| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(40.))
                .rounded(px(8.))
                .when(i == 0, |d| d.bg(hsla(FG, 0.08)))
                .child(svg().path(ICON_ROW).size(px(14.)).text_color(rgb(COLORS[i % 6])))
                .child(div().flex_1().child(label(name.to_string(), 14., FG)))
                .child(label(key.to_string(), 12., MUTE))
        })))
}

/// Glass panes over a colourful wallpaper, like `[data-material=glass]`.
fn glass_strip(effects: bool) -> impl IntoElement {
    let blob = |x: f32, y: f32, s: f32, color: u32| {
        div().absolute().left(px(x)).top(px(y)).size(px(s)).rounded(px(s / 2.)).bg(rgb(color))
    };
    let glass = |title: &str, x: f32| {
        div()
            .absolute()
            .left(px(x))
            .top(px(30.))
            .w(px(200.))
            .h(px(120.))
            .p_3()
            .rounded(px(12.))
            .border_1()
            .border_color(hsla(FG, 0.10))
            .bg(hsla(PANE, 0.68))
            .when(effects, |d| d.backdrop_blur(px(26.)))
            .child(label(title.to_string(), 12., MUTE))
            .child(label("glass 68 %", 20., FG))
    };
    div()
        .relative()
        .h(px(180.))
        .rounded(px(12.))
        .overflow_hidden()
        .bg(rgb(0x223249))
        .child(blob(20., 20., 120., COLORS[3]))
        .child(blob(190., 70., 90., COLORS[2]))
        .child(blob(300., -20., 140., COLORS[1]))
        .child(blob(470., 60., 100., COLORS[4]))
        .child(div().absolute().left(px(10.)).top(px(140.)).child(label("wallpaper", 12., FG)))
        .child(glass("Pane A", 60.))
        .child(glass("Pane B", 300.))
}

fn card(title: &str, sub: &str, image: Option<Arc<Image>>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded(px(10.))
        .bg(rgb(0x22211d))
        .border_1()
        .border_color(rgb(LINE))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .children(image.map(|i| img(i).size(px(22.))))
                .child(label(title.to_string(), 13., FG)),
        )
        .child(label(sub.to_string(), 11., MUTE))
        .child(div().h(px(24.)).child(chart(7)))
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.t(window);
        let transforms = self.effects && self.transforms;
        let blurs = self.effects && self.blurs;
        let effects = self.effects;
        let view = self.view;

        let columns = ["Queued", "Working", "Done"];
        let board = div()
            .flex()
            .gap_2()
            .children(columns.iter().enumerate().map(|(c, name)| {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(200.))
                    .p_2()
                    .rounded(px(12.))
                    .bg(rgb(PANE))
                    .child(label(name.to_string(), 12., MUTE))
                    .children((0..3).map(move |i| card(&format!("Session {}", c * 3 + i + 1), "agent · 3 min ago", None)))
            }));

        let lifted_rotate = self.card_rotate + self.card_extra_rotate;
        let lifted = card("Lifted card · drag", "rotate 1.2° · scale 1.02", Some(self.image.clone()))
            .id("lifted")
            .absolute()
            .left(px(120.))
            .top(px(70.))
            .w(px(200.))
            .bg(rgb(0x2a2925))
            .shadow(vec![gpui::BoxShadow {
                color: hsla(0x000000, 0.45),
                offset: point(px(0.), px(18.)),
                blur_radius: px(40.),
                spread_radius: px(0.),
                inset: false,
            }])
            .child({
                let cell = self.card_bounds.clone();
                canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
            })
            .when(self.card_hovered, |d| d.border_color(rgb(COLORS[2])))
            .when(transforms, |d| d.rotate(lifted_rotate).scale(self.card_scale))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.card_hovered = *hovered;
                cx.notify();
            }));

        let closing = pane("Closing pane · 0.97", label("scale(.97) + fade", 14., FG))
            .w(px(300.))
            .h(px(110.))
            .opacity(0.55)
            .when(transforms, |d| d.scale(0.97));

        let button = div()
            .id("button")
            .px_4()
            .py_2()
            .rounded(px(8.))
            .bg(rgb(COLORS[0]))
            .text_color(rgb(BG))
            .text_size(px(13.))
            .child("Approve (pressed .97)")
            .when(transforms && self.button_pressed, |d| d.scale(0.97))
            .when(transforms, |d| d.active(|s| s.scale(0.97)));

        let stagger = div().flex().gap_2().h(px(130.)).children((0..STAGGER_PANES).map(|i| {
            let total = STAGGER_MS + STAGGER_GAP_MS * STAGGER_PANES as f32;
            let p = ease_out((t * total - i as f32 * STAGGER_GAP_MS) / STAGGER_MS);
            pane(&format!("Pane {}", i + 1), bars(i + 2))
                .flex_1()
                .opacity(p)
                .relative()
                .top(px(10. * (1. - p)))
                .when(blurs, |d| d.blur(px(6. * (1. - p))))
        }));

        let left = div().flex().flex_col().gap_2().w(px(840.)).h_full().child(health_grid());
        let right = div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .when(view.board(), |d| {
                d.child(div().relative().child(board).child(lifted))
                    .child(div().flex().gap_3().items_center().child(closing).child(button))
            })
            .when(view.palette() && !self.minimal, |d| d.child(glass_strip(blurs)))
            .when(view.stagger() && !self.minimal, |d| d.child(label("Stagger-in: blur 6px → 0", 12., MUTE)).child(stagger));

        div()
            .relative()
            .size_full()
            .bg(rgb(BG))
            .font_family("Inter")
            .text_color(rgb(FG))
            .flex()
            .gap_3()
            .p_3()
            .child(left)
            .child(right)
            .when(view.palette(), |d| d.child(palette(blurs)))
            .child(
                div()
                    .absolute()
                    .bottom(px(6.))
                    .left(px(12.))
                    .child(label(
                        if effects { "fork: transforms + blur ON" } else { "stock GPUI look: effects OFF" },
                        11.,
                        MUTE,
                    )),
            )
    }
}

pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let body = match path {
            ICON_SEARCH => r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>"#,
            ICON_ROW => r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#,
            _ => return Ok(None),
        };
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }
    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

