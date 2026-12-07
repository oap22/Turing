//! `--offscreen --screenshot out.png [--scene NAME] [--shot-at T]` (build with `--features shots`).
//!
//! WSLg's compositor keeps crashing on this box, so screenshots are rendered
//! offscreen: egui_kittest runs the real `App` (same `ui()` code) with a fixed
//! 1/60 s step and renders the frame with wgpu. In WSL, wgpu's only Vulkan
//! device is lavapipe (CPU), which is fine for pixels but says nothing about speed.

use crate::app::{App, Args};
use egui_kittest::Harness;

pub fn run(mut args: Args) {
    let out = args.screenshot.take().expect("--screenshot");
    let t = args.shot_at.unwrap_or(1.5);
    let (sw, sh) = args.size.unwrap_or((1440.0, 900.0));
    let mut h = Harness::builder()
        .with_size(egui::vec2(sw, sh))
        .with_pixels_per_point(args.ppp)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(100_000)
        .wgpu()
        .build_eframe(|cc| App::new(cc, args.clone()));
    let steps = (t * 60.0).round() as usize;
    for _ in 0..steps {
        if let Some(p) = h.state_mut().take_scene_ptr() {
            h.event(egui::Event::PointerMoved(p));
            if h.state_mut().take_scene_click() {
                h.step();
                h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
                h.step();
                h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
            }
        }
        h.step();
    }
    let img = h.render().expect("render");
    img.save(&out).expect("save png");
    println!("offscreen screenshot written to {out} ({}x{}) at t={t:.3}s", img.width(), img.height());
}

/// `--offscreen --selftest`: drives the v2 anim script through egui input
/// (keys and clicks, simulated time) and prints the pane state after each step.
pub fn selftest(args: Args) {
    use egui::{Event, Key, Modifiers, PointerButton};
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(100_000)
        .build_eframe(|cc| App::new(cc, args.clone()));
    let run = |h: &mut Harness<App>, s: f32| {
        for _ in 0..(s * 60.0) as usize {
            h.step();
        }
    };
    let key = |h: &mut Harness<App>, k: Key, m: Modifiers| {
        h.event(Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m });
        h.step();
        h.event(Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: m });
    };
    let click = |h: &mut Harness<App>, p: egui::Pos2| {
        h.event(Event::PointerMoved(p));
        h.step();
        h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    };
    let ctrl = Modifiers::COMMAND;
    let cs = Modifiers { shift: true, ..Modifiers::COMMAND };
    run(&mut h, 1.0);
    println!("start      {}", h.state().debug_state());
    let steps: Vec<(&str, Key, Modifiers)> = vec![
        ("split R", Key::D, ctrl),
        ("split D", Key::D, cs),
        ("focus L", Key::ArrowLeft, ctrl),
        ("focus R", Key::ArrowRight, ctrl),
        ("focus D", Key::ArrowDown, ctrl),
        ("focus U", Key::ArrowUp, ctrl),
        ("zoom", Key::Enter, cs),
        ("unzoom", Key::Escape, Modifiers::NONE),
        ("close", Key::W, ctrl),
        ("close", Key::W, ctrl),
        ("undo", Key::T, cs),
    ];
    for (name, k, m) in steps {
        key(&mut h, k, m);
        run(&mut h, 0.5);
        println!("{name:10} {}", h.state().debug_state());
    }
    let t = h.state().targets();
    if let Some(p) = t.health_tool {
        click(&mut h, t.health_title.unwrap());
        run(&mut h, 0.2);
        click(&mut h, p);
        run(&mut h, 0.6);
        println!("btop       {}", h.state().debug_state());
        let p = h.state().targets().health_tool.unwrap_or(p);
        click(&mut h, p);
        run(&mut h, 0.6);
        println!("health     {}", h.state().debug_state());
    }
    key(&mut h, Key::Num2, Modifiers::ALT);
    run(&mut h, 0.5);
    println!("mach cth   {}", h.state().debug_state());
    key(&mut h, Key::Num1, Modifiers::ALT);
    run(&mut h, 0.5);
    println!("all        {}", h.state().debug_state());
    key(&mut h, Key::Num2, ctrl);
    run(&mut h, 0.5);
    key(&mut h, Key::Num1, ctrl);
    run(&mut h, 0.2);
    println!("stagger    {}", h.state().debug_state());
    run(&mut h, 1.2);
    // terminal typing
    let order = h.state().debug_term_target();
    if let Some(p) = order {
        click(&mut h, p);
        for c in ["l", "s"] {
            h.event(Event::Text(c.into()));
            h.step();
        }
        key(&mut h, Key::Enter, Modifiers::NONE);
        run(&mut h, 0.2);
        println!("term       {}", h.state().debug_state());
    }
    // PANES.md §3: Mod+D's Chart is not allowed in nyarlathotep → a Terminal and a notice
    if let Some(p) = h.state().debug_pane_center("Term", 2) {
        click(&mut h, p);
        run(&mut h, 0.2);
        key(&mut h, Key::D, ctrl);
        run(&mut h, 0.5);
        println!("fallback   {} notice={:?}", h.state().debug_state(), h.state().debug_last_notice());
        key(&mut h, Key::W, ctrl);
        run(&mut h, 0.5);
    }
    // a Chart in cthulhu's section (Mod+D from its Terminal)
    if let Some(p) = h.state().debug_pane_center("Term", 0) {
        click(&mut h, p);
        run(&mut h, 0.2);
        key(&mut h, Key::D, ctrl);
        run(&mut h, 0.6);
    }
    // PANES.md §2: a click on a Runs row drives the run panes linked to it
    println!("links      {}", h.state().debug_links());
    if let Some(p) = h.state().debug_runs_row(12) {
        click(&mut h, p);
        run(&mut h, 0.3);
        println!("row 12     {}", h.state().debug_links());
    }
    // §2: switch cthulhu's section to nyarlathotep and back: run panes say "No runs", then return
    h.state_mut().debug_set_machine(0, 2);
    run(&mut h, 0.8);
    println!("to nyarl   {}", h.state().debug_links());
    h.state_mut().debug_set_machine(0, 0);
    run(&mut h, 0.8);
    println!("back       {}", h.state().debug_links());
    // v2.1: open a run (click the mem-carry card), tabs, quick look, the State ask, close
    key(&mut h, Key::Num2, ctrl);
    run(&mut h, 0.6);
    if let Some(p) = h.state().debug_open_target() {
        click(&mut h, p);
        run(&mut h, 0.25);
        println!("expanding  {}", h.state().debug_state());
        run(&mut h, 1.0);
        println!("session    {}", h.state().debug_state());
    }
    for (name, k, m) in [("tab ]", Key::CloseBracket, cs), ("tab ]", Key::CloseBracket, cs), ("tab [", Key::OpenBracket, cs), ("ctrl 1", Key::Num1, ctrl)] {
        key(&mut h, k, m);
        run(&mut h, 0.4);
        println!("{name:10} {}", h.state().debug_state());
    }
    key(&mut h, Key::D, ctrl);
    run(&mut h, 0.4);
    println!("ws split   {}", h.state().debug_state());
    key(&mut h, Key::W, ctrl);
    run(&mut h, 0.4);
    if let Some(p) = h.state().targets().ask {
        click(&mut h, p);
        run(&mut h, 0.3);
        println!("ask        {}", h.state().debug_state());
    }
    key(&mut h, Key::Y, ctrl);
    run(&mut h, 0.4);
    println!("ql on      {}", h.state().debug_state());
    key(&mut h, Key::Escape, Modifiers::NONE);
    run(&mut h, 0.4);
    println!("ql esc     {}", h.state().debug_state());
    key(&mut h, Key::Escape, Modifiers::NONE);
    run(&mut h, 0.3);
    println!("closing    {}", h.state().debug_state());
    run(&mut h, 1.0);
    println!("closed     {}", h.state().debug_state());
    let img = h.render();
    if let Ok(img) = img {
        let _ = img.save("selftest-end.png");
    }
}
