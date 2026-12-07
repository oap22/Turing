//! `--headless-bench out.json`: the same `--bench` script, but with no window.
//!
//! Neither WSLg (its compositor crash-loops on this box) nor the Windows .exe
//! (WSL interop now starts it in session 0, which has no desktop) can show a
//! window from here, so this drives the real `App` directly: a 60 Hz
//! wall-clock loop builds each frame's `RawInput` (time + the script's events
//! via `raw_input_hook`), runs `ui()`, and tessellates the output. It does NOT
//! upload or draw anything on a GPU and does not wait for vsync, so frame_ms
//! here = egui CPU work (input, layout, painting lists, tessellation) only.

use crate::app::{App, Args};
use std::time::Duration;
use web_time::Instant;

pub fn run(args: Args) {
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = App::new(&cc, args);
    let t0 = Instant::now();
    let tick = Duration::from_secs_f64(1.0 / 60.0);
    let mut next = t0;
    let mut prev_cpu: Option<f32> = None;
    for _ in 0..60 * 600 {
        let start = Instant::now();
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
            time: Some((start - t0).as_secs_f64()),
            predicted_dt: 1.0 / 60.0,
            ..Default::default()
        };
        app.set_cpu_override(prev_cpu);
        <App as eframe::App>::raw_input_hook(&mut app, &ctx, &mut raw);
        let out = ctx.run_ui(raw, |ui| {
            <App as eframe::App>::logic(&mut app, ui.ctx(), &mut frame);
            <App as eframe::App>::ui(&mut app, ui, &mut frame);
        });
        let close = out.viewport_output.values().any(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)));
        let _prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        prev_cpu = Some(start.elapsed().as_secs_f32());
        if close {
            return;
        }
        next += tick;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now; // fell behind; don't try to catch up
        }
    }
    eprintln!("headless bench did not finish in 10 minutes");
}
