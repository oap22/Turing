//! GPUI transform + blur spike.
//!
//! Runs against the fork at ~/code/research/zed-gpui-fork (branch turing-spike),
//! which adds `.scale()`, `.rotate()`, `.blur()` and `.backdrop_blur()` to divs.
//!
//!   gpui-spike                      live window (needs a display)
//!   gpui-spike --screenshot out.png --view glass|board|stagger|all [--off] [--t 0.4]
//!   gpui-spike --bench out.json     headless frame cost, effects on vs off
//!   gpui-spike --hit-test           checks that hover follows a rotated card
//!
//! The last three need `--features shot`.

mod demo;
#[cfg(feature = "shot")]
mod shot;

use gpui::{App, AppContext, Bounds, TaskExt as _, WindowBounds, WindowOptions, px, size};
use std::borrow::Cow;

static INTER_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
static INTER_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Inter-Medium.ttf");
static JB_MONO: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf");

pub fn load_fonts(cx: &App) {
    cx.text_system()
        .add_fonts(vec![Cow::Borrowed(INTER_REGULAR), Cow::Borrowed(INTER_MEDIUM), Cow::Borrowed(JB_MONO)])
        .expect("fonts");
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

struct Logger;
impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        let message = format!("{}", record.args());
        if record.level() <= log::Level::Warn || message.contains("GPU") || message.contains("dapter") {
            eprintln!("[{}] {message}", record.level());
        }
    }
    fn flush(&self) {}
}

fn main() {
    log::set_logger(&Logger).ok();
    log::set_max_level(log::LevelFilter::Info);
    let args: Vec<String> = std::env::args().collect();
    #[cfg(feature = "shot")]
    {
        if let Some(out) = arg(&args, "--screenshot") {
            let view = arg(&args, "--view").unwrap_or_else(|| "all".into());
            let t = arg(&args, "--t").and_then(|v| v.parse().ok()).unwrap_or(1.0);
            shot::screenshot(out.into(), &view, !args.iter().any(|a| a == "--off"), t);
            return;
        }
        if let Some(out) = arg(&args, "--bench") {
            shot::bench(out.into());
            return;
        }
        if args.iter().any(|a| a == "--hit-test") {
            shot::hit_test();
            return;
        }
    }
    let _ = &args;
    gpui_platform::application().with_assets(demo::Assets).run(|cx: &mut App| {
        load_fonts(cx);
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions { title: Some("GPUI transform + blur spike".into()), ..Default::default() }),
            focus: true,
            ..Default::default()
        };
        cx.open_window(options, |window, cx| cx.new(|cx| demo::Demo::new(demo::View::All, true, None, window, cx)))
            .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
