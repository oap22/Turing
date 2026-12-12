#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]
#![cfg_attr(target_family = "wasm", no_main)]
//! Turing v2 UI slice in GPUI (Zed's UI framework). See RESULTS.md.

mod appicon;
mod bench;
mod board;
mod btop;
mod chart;
mod chrome;
mod data;
mod kinds;
mod live;
mod metrics;
mod motion;
mod onboarding;
mod overlays;
mod palette;
mod panes;
mod shell;
mod sized;
mod gen_data;
mod settings;
mod settings_view;
#[cfg(target_os = "macos")]
mod terminal;
#[cfg(target_os = "macos")]
mod devices;
mod theme;
mod view_board;
mod view_chart;
mod view_live_chart;
mod view_panes;
mod view_session;
mod widgets;
#[cfg(feature = "shot")]
mod shot;

use gpui::{App, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use std::borrow::Cow;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

static INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
static INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
static JB_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");

pub fn load_fonts(cx: &App) {
    cx.text_system()
        .add_fonts(vec![Cow::Borrowed(INTER_REGULAR), Cow::Borrowed(INTER_MEDIUM), Cow::Borrowed(JB_MONO)])
        .expect("fonts");
}

// ---- tiny logger: keeps GPUI's adapter-selection lines so we can report the backend ----
pub static SELECTED: Mutex<String> = Mutex::new(String::new());
struct Logger {
    verbose: bool,
}
impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record) {
        let msg = format!("{}", r.args());
        if msg.starts_with("Selected GPU") || msg.starts_with("Using GPU") {
            *SELECTED.lock().unwrap() = msg.clone();
        }
        if self.verbose || r.level() <= log::Level::Warn {
            eprintln!("[{} {}] {}", r.level(), r.target(), msg);
        }
    }
    fn flush(&self) {}
}

pub fn backend_name() -> String {
    if cfg!(target_os = "windows") {
        return "d3d11 (gpui_d3d11)".into();
    }
    if cfg!(target_os = "macos") {
        return "metal (gpui_macos)".into();
    }
    let s = SELECTED.lock().unwrap().clone();
    // "Selected GPU (passed configuration test): NAME (Gl)"
    if let Some(i) = s.rfind('(') {
        let b = s[i + 1..].trim_end_matches(')').to_lowercase();
        return format!("wgpu/{b}");
    }
    "wgpu/unknown".into()
}

fn platform_name() -> String {
    if cfg!(target_os = "windows") {
        "windows-arm64".into()
    } else if cfg!(target_os = "macos") {
        format!("macos-{}", std::env::consts::ARCH)
    } else if std::env::var_os("WSL_DISTRO_NAME").is_some() || std::path::Path::new("/mnt/wslg").exists() {
        "linux-wslg".into()
    } else {
        "linux".into()
    }
}

struct Args {
    bench: Option<PathBuf>,
    bench_headless: Option<PathBuf>,
    scale: f32,
    screenshot: Option<PathBuf>,
    shot_view: String,
    no_vsync: bool,
    width: f32,
    height: f32,
}

fn args() -> Args {
    let mut a = Args { bench: None, bench_headless: None, scale: 1.0, screenshot: None, shot_view: "panes".into(), no_vsync: false, width: 1440.0, height: 900.0 };
    let v: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < v.len() {
        match v[i].as_str() {
            "--bench" => {
                i += 1;
                a.bench = v.get(i).map(PathBuf::from);
            }
            "--bench-headless" => {
                i += 1;
                a.bench_headless = v.get(i).map(PathBuf::from);
            }
            "--scale" => {
                i += 1;
                a.scale = v.get(i).and_then(|s| s.parse().ok()).unwrap_or(1.0);
            }
            "--screenshot" => {
                i += 1;
                a.screenshot = v.get(i).map(PathBuf::from);
            }
            "--view" => {
                i += 1;
                a.shot_view = v.get(i).cloned().unwrap_or_default();
            }
            "--no-vsync" => a.no_vsync = true,
            "--size" => {
                i += 1;
                if let Some((w, h)) = v.get(i).and_then(|s| s.split_once('x')) {
                    a.width = w.parse().unwrap_or(1440.0);
                    a.height = h.parse().unwrap_or(900.0);
                }
            }
            "-h" | "--help" => {
                println!("turing-gpui [--bench out.json] [--screenshot out.png --view panes|agents|palette|approve|delete] [--size 1440x900]");
                std::process::exit(0);
            }
            _ => {}
        }
        i += 1;
    }
    a
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    let series = Arc::new(chart::Series::generate());
    let a = Args { bench: None, bench_headless: None, scale: 1.0, screenshot: None, shot_view: String::new(), no_vsync: false, width: 1440.0, height: 900.0 };
    run_app(gpui_platform::single_threaded_web(), series, &a);
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    let a = args();
    let verbose = std::env::var_os("RUST_LOG").is_some();
    log::set_boxed_logger(Box::new(Logger { verbose })).ok();
    log::set_max_level(log::LevelFilter::Info);
    if std::env::args().any(|x| x == "--live-check") {
        live::check::run(gpui_platform::application());
        return;
    }
    if std::env::args().any(|x| x == "--tailnet-check") {
        live::hosts::check(gpui_platform::application());
        return;
    }

    let series = if a.bench.is_some() || a.bench_headless.is_some() || a.screenshot.is_some() {
        Arc::new(chart::Series::generate())
    } else {
        Arc::new(chart::Series::default())
    };

    #[cfg(feature = "shot")]
    if let Some(out) = a.bench_headless.clone() {
        shot::bench_headless(series, out, a.width, a.height, a.scale);
        return;
    }
    if let Some(out) = a.screenshot {
        #[cfg(feature = "shot")]
        {
            shot::run(series, out, &a.shot_view, a.width, a.height);
            return;
        }
        #[cfg(not(feature = "shot"))]
        {
            let _ = out;
            eprintln!("--screenshot needs: cargo run --release --features shot");
            std::process::exit(2);
        }
    }
    if a.no_vsync {
        eprintln!("--no-vsync: GPUI has no public present-mode switch (wgpu Fifo / DXGI Present(0) are hard-coded); ignored");
    }

    run_app(gpui_platform::application(), series, &a);
}

fn run_app(app: gpui::Application, series: Arc<chart::Series>, a: &Args) {
    let metrics = Rc::new(RefCell::new(metrics::Metrics::default()));
    let bench = a.bench.clone();
    let (w, h) = (a.width, a.height);
    app.with_assets(theme::Assets).run(move |cx: &mut App| {
        load_fonts(cx);
        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions { title: Some("Turing".into()), ..Default::default() }),
            focus: true,
            app_id: Some("com.oap22.turing".into()),
            // Don't halve the frame rate when the window is not focused (bench runs unattended).
            inactive_frame_interval: None,
            ..Default::default()
        };
        let platform = platform_name();
        cx.open_window(opts, move |window, cx| {
            let m = metrics.clone();
            cx.new(|cx| {
                // the real app loads and saves settings; the bench starts from fixed ones
                #[cfg(feature = "shot")]
                let check = std::env::args().any(|v| v == "--workspace-check");
                #[cfg(not(feature = "shot"))]
                let check = false;
                let st = if check {
                    settings::Settings::default()
                } else if bench.is_some() {
                    settings::Settings { onboarded: true, appearance: "dark".into(), ..Default::default() }
                } else {
                    settings::enable_persistence();
                    settings::Settings::load()
                };
                let mut s = shell::Shell::new(series.clone(), m, st, window, cx);
                if bench.is_none() {
                    s.start_saved(cx);
                }
                #[cfg(feature = "shot")]
                if check { bench::workspace_check(window, cx); }
                if let Some(out) = bench.clone() {
                    bench::start(out, platform.clone(), window, cx);
                }
                s
            })
        })
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
