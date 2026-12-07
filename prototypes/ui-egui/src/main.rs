//! Turing v2 UI slice in egui/eframe (speed baseline). See RESULTS.md.
#![allow(deprecated)]
mod anim;
mod app;
mod bench;
mod chart;
mod kinds;
#[cfg(not(target_arch = "wasm32"))]
mod headless;
mod model;
mod panes;
mod theme;
mod themes_raw;
mod icons_raw;
mod settings;
mod icons;
mod appicon;
mod sized;
mod tip;
mod keys;
#[cfg(feature = "shots")]
mod shots;

pub use bench::FrameRec as FrameRecT;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    env_logger::init();
    let args = app::Args::parse(std::env::args().collect());
    if args.headless {
        headless::run(args);
        return Ok(());
    }
    #[cfg(feature = "shots")]
    if args.offscreen {
        if args.selftest {
            shots::selftest(args);
            return Ok(());
        }
        shots::run(args);
        return Ok(());
    }
    let renderer = match args.renderer.as_str() {
        "wgpu" => eframe::Renderer::Wgpu,
        _ => eframe::Renderer::Glow,
    };
    let mut opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 900.0]).with_title("Turing · egui"),
        renderer,
        ..Default::default()
    };
    opts.glow_options.vsync = !args.no_vsync;
    opts.wgpu_options.surface.present_mode =
        if args.no_vsync { eframe::wgpu::PresentMode::AutoNoVsync } else { eframe::wgpu::PresentMode::Fifo };
    eframe::run_native("turing-egui", opts, Box::new(move |cc| Ok(Box::new(app::App::new(cc, args)))))
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast;
    eframe::WebLogger::init(log::LevelFilter::Warn).ok();
    wasm_bindgen_futures::spawn_local(async {
        let doc = web_sys::window().unwrap().document().unwrap();
        let canvas = doc.get_element_by_id("the_canvas").unwrap().dyn_into::<web_sys::HtmlCanvasElement>().unwrap();
        let opts = eframe::WebOptions::default();
        let r = eframe::WebRunner::new()
            .start(canvas, opts, Box::new(|cc| Ok(Box::new(app::App::new(cc, app::Args { renderer: "web".into(), shot_frames: 90, ..Default::default() })))))
            .await;
        if let Err(e) = r {
            web_sys::console::error_1(&e);
        }
    });
}
