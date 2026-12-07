//! ui-wgpu: Turing v2 UI slice on a hand-rolled wgpu toolkit.
//! `gfx` = the toolkit (renderer, shapes, text, motion); `app` = the slice.

pub mod app;
pub mod gfx;

use app::{App, Input, K};
use gfx::paint::Painter;
use std::sync::Arc;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

#[derive(Default, Clone)]
pub struct Opts {
    pub bench: Option<String>,
    pub screenshot: Option<String>,
    pub shot_view: Option<String>,
    pub no_vsync: bool,
    pub force_gl: bool,
    pub size: Option<(u32, u32)>,
    pub headless: bool,
    pub backend: Option<String>,
}

impl Opts {
    pub fn parse(args: &[String]) -> Self {
        let mut o = Opts::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--bench" => {
                    o.bench = args.get(i + 1).cloned();
                    i += 1;
                }
                "--screenshot" => {
                    o.screenshot = args.get(i + 1).cloned();
                    i += 1;
                }
                "--shot" => {
                    o.shot_view = args.get(i + 1).cloned();
                    i += 1;
                }
                "--size" => {
                    if let Some(s) = args.get(i + 1) {
                        let v: Vec<u32> = s.split('x').filter_map(|x| x.parse().ok()).collect();
                        if v.len() == 2 {
                            o.size = Some((v[0], v[1]));
                        }
                    }
                    i += 1;
                }
                "--no-vsync" => o.no_vsync = true,
                "--gl" => o.force_gl = true,
                "--headless" => o.headless = true,
                "--backend" => {
                    o.backend = args.get(i + 1).cloned();
                    i += 1;
                }
                _ => {}
            }
            i += 1;
        }
        o
    }
}

pub struct Gfx {
    _instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: gfx::render::Renderer,
    adapter_name: String,
    backend: String,
}

pub enum UserEv {
    Gfx(Box<Gfx>),
}

async fn init_gfx(instance: wgpu::Instance, window: Arc<Window>, no_vsync: bool) -> Option<Gfx> {
    let size = window.inner_size();
    let surface = instance.create_surface(window.clone()).ok()?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .ok()?;
    let info = adapter.get_info();
    let backend = format!("{:?}", info.backend).to_lowercase();
    let adapter_name = if info.driver.is_empty() { info.name.clone() } else { format!("{} ({} {})", info.name, info.driver, info.driver_info) };
    log::info!("adapter: {} backend: {}", adapter_name, backend);
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("ui-wgpu: adapter \"{}\" backend {} (type {:?})", adapter_name, backend, info.device_type);
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("ui-wgpu"),
            required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        })
        .await
        .ok()?;
    let caps = surface.get_capabilities(&adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
        .unwrap_or(caps.formats[0]);
    let present_mode = if no_vsync {
        if caps.present_modes.contains(&wgpu::PresentMode::Immediate) { wgpu::PresentMode::Immediate } else { wgpu::PresentMode::AutoNoVsync }
    } else {
        wgpu::PresentMode::Fifo
    };
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
        color_space: Default::default(),
    };
    if caps.formats.is_empty() {
        return None;
    }
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    surface.configure(&device, &config);
    if let Some(e) = scope.pop().await {
        log::warn!("surface configure failed on {}: {}", backend, e);
        #[cfg(not(target_arch = "wasm32"))]
        eprintln!("ui-wgpu: {} surface failed ({}), trying next backend", backend, e);
        return None;
    }
    let renderer = gfx::render::Renderer::new(&device, &queue, format);
    Some(Gfx { _instance: instance, device, queue, surface, config, renderer, adapter_name, backend: format!("{} {:?}", backend, format) })
}

struct Runner {
    opts: Opts,
    window: Option<Arc<Window>>,
    gfx: Option<Gfx>,
    app: Option<App>,
    painter: Option<Painter>,
    t0: Instant,
    mods: ModifiersState,
    proxy: Option<EventLoopProxy<UserEv>>,
    shot: Option<(f64, String)>,
    shot_setup: bool,
    exit_code: i32,
}

impl Runner {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    fn platform() -> &'static str {
        if cfg!(target_arch = "wasm32") {
            "web"
        } else if cfg!(windows) {
            "windows"
        } else if std::env::var("WSL_DISTRO_NAME").is_ok() || std::path::Path::new("/mnt/wslg").exists() {
            "linux-wslg"
        } else {
            "linux"
        }
    }

    fn input(&mut self, ev: Input) {
        let now = self.now();
        if let Some(app) = &mut self.app {
            app.input(ev, now);
            if let Some(w) = &self.window {
                // mouse cursor shapes (CUR-07)
                use winit::window::CursorIcon;
                let c = match app.mouse_cursor() {
                    1 => CursorIcon::Pointer,
                    2 => CursorIcon::Text,
                    3 => CursorIcon::ColResize,
                    4 => CursorIcon::RowResize,
                    _ => CursorIcon::Default,
                };
                w.set_cursor(c);
                w.request_redraw();
            }
        }
    }

    fn frame(&mut self) {
        let start = self.now();
        dbg_once("frame: start");
        let (Some(app), Some(gfx), Some(p), Some(window)) = (&mut self.app, &mut self.gfx, &mut self.painter, &self.window) else { return };
        app.bench_dispatch(start);
        app.update(start);
        // screenshot scenarios
        if let (Some((at, path)), false) = (&self.shot, false) {
            if !self.shot_setup {
                self.shot_setup = true;
                match self.opts.shot_view.as_deref() {
                    Some("agents") | Some("approve") | Some("delete") => app.set_view(app::ViewKind::Agents),
                    Some("palette") => app.palette.open(start),
                    Some("perf") => app.toggle_perf(),
                    _ => {}
                }
            }
            if self.opts.shot_view.as_deref() == Some("approve") && start > 1.0 && app.board.cards.iter().all(|c| c.decided.is_none() && c.lift.is_none() && c.lift_from.is_none()) && start < at - 0.3 {
                let id = app.board.cards.iter().find(|c| c.gate.is_some()).map(|c| c.id).unwrap();
                app.board.approve(id, start);
            }
            if self.opts.shot_view.as_deref() == Some("delete") && start > 1.0 && app.board.ghosts.is_empty() && start < at - 0.2 {
                let id = app.board.cards.iter().find(|c| c.gate.is_some()).map(|c| c.id).unwrap();
                app.board.delete(id, start, app.size[1]);
            }
            if start >= *at {
                let path = path.clone();
                p.begin_frame();
                app.build(p);
                save_screenshot(gfx, p, app.scale, &path);
                eprintln!("ui-wgpu: wrote {}", path);
                self.shot = None;
                self.exit_code = 0;
                #[cfg(not(target_arch = "wasm32"))]
                std::process::exit(0);
            }
        }
        p.begin_frame();
        app.build(p);
        let tex = match gfx.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                gfx.surface.configure(&gfx.device, &gfx.config);
                window.request_redraw();
                return;
            }
            _ => {
                window.request_redraw();
                return;
            }
        };
        let view = tex.texture.create_view(&wgpu::TextureViewDescriptor::default());
        if app.frames < 4 {
            dbg_step("frame: acquired");
        }
        let cb = gfx.renderer.render(&gfx.device, &gfx.queue, p, &view, gfx.config.width, gfx.config.height, app.scale, app::theme::BG());
        gfx.queue.submit([cb]);
        window.pre_present_notify();
        gfx.queue.present(tex);
        let end = self.t0.elapsed().as_secs_f64();
        let anim = app.ui_animating();
        let phase = app.bench.as_ref().map(|b| b.phase(start, anim)).unwrap_or(0);
        app.perf.on_present(start, end, phase);
        p.text.end_frame();
        gfx.renderer.end_frame();
        app.needs_redraw = false;
        #[cfg(target_arch = "wasm32")]
        if app.frames % 10 == 1 {
            if let Some(w) = web_sys::window() {
                let _ = js_sys::Reflect::set(&w, &"__FRAMES".into(), &(app.frames as f64).into());
                let _ = js_sys::Reflect::set(&w, &"__ADAPTER".into(), &format!("{} | {}", app.backend, app.adapter).into());
                let _ = js_sys::Reflect::set(&w, &"__FRAME_MS".into(), &(((end - start) * 1000.0) as f64).into());
            }
        }
        // bench finished?
        let done = app.bench.as_ref().map(|b| b.done).unwrap_or(false);
        if done {
            let full = app.bench.as_ref().unwrap().full;
            if full {
                let platform = Runner::platform();
                let json = app.bench_result_json(platform, self.opts.no_vsync);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    if let Some(path) = &self.opts.bench {
                        std::fs::write(path, &json).expect("write bench json");
                    }
                    println!("{}", json);
                    std::process::exit(0);
                }
                #[cfg(target_arch = "wasm32")]
                {
                    web_report(&json);
                    app.bench = None;
                    app.notice("Bench done · result in console / window.__BENCH", false, 6.0);
                }
            } else {
                let s = app.pan_summary();
                log::info!("{}", s);
                app.bench = None;
                app.perf.record = false;
                app.perf.frames.clear();
                app.perf.lat.clear();
                app.notice(s, false, 8.0);
            }
        }
    }

    fn schedule(&mut self, el: &ActiveEventLoop) {
        let now = self.now();
        let Some(app) = &mut self.app else { return };
        app.tick_clock(now);
        if app.bench.is_some() {
            app.bench_dispatch(now);
        }
        if self.window.is_none() {
            return;
        }
        let busy = app.animating() || app.bench.is_some() || self.shot.is_some();
        let tick_due = now >= app.world.next_tick - 0.0005;
        let want = busy || app.needs_redraw || tick_due;
        let next_wake = if busy {
            // with a bench, wake for the next scripted input (4 ms spacing)
            let next = app.bench.as_ref().and_then(|b| b.next_due()).unwrap_or(now + 0.004);
            next.max(now + 0.001).min(now + 0.016)
        } else {
            app.next_wake().max(now + 0.001)
        };
        if want {
            // Native: draw right here instead of waiting for RedrawRequested. Windows does not
            // deliver WM_PAINT to a window in a disconnected/locked session, and this keeps the
            // frame loop under our control everywhere. Fifo present paces it to the display.
            #[cfg(not(target_arch = "wasm32"))]
            self.frame();
            #[cfg(target_arch = "wasm32")]
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.t0 + web_time::Duration::from_secs_f64(next_wake)));
    }
}

fn save_screenshot(gfx: &mut Gfx, p: &mut Painter, scale: f32, path: &str) {
    let (w, h, f) = (gfx.config.width, gfx.config.height, gfx.config.format);
    shot_to_png(&gfx.device, &gfx.queue, &mut gfx.renderer, f, w, h, p, scale, path);
}

#[allow(clippy::too_many_arguments)]
fn shot_to_png(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut gfx::render::Renderer, format: wgpu::TextureFormat, w: u32, h: u32, p: &mut Painter, scale: f32, path: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        struct G<'a> { device: &'a wgpu::Device, queue: &'a wgpu::Queue, renderer: &'a mut gfx::render::Renderer, config: Cfg }
        struct Cfg { format: wgpu::TextureFormat }
        let gfx = G { device, queue, renderer, config: Cfg { format } };
        let tex = gfx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shot"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: gfx.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let cb = gfx.renderer.render(&gfx.device, &gfx.queue, p, &view, w, h, scale, app::theme::BG());
        let bpr = (w * 4).div_ceil(256) * 256;
        let buf = gfx.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (bpr * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = gfx.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: None } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        gfx.queue.submit([cb, enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = gfx.device.poll(wgpu::PollType::wait_indefinitely());
        let data = slice.get_mapped_range().expect("map");
        let bgra = matches!(gfx.config.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let row = &data[(y * bpr) as usize..(y * bpr + w * 4) as usize];
            for px in row.chunks(4) {
                if bgra {
                    out.extend_from_slice(&[px[2], px[1], px[0], 255]);
                } else {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
        }
        let f = std::fs::File::create(path).expect("create png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&out).unwrap();
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (device, queue, renderer, format, w, h, p, scale, path);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn headless_device(opts: &Opts) -> (wgpu::Device, wgpu::Queue, wgpu::AdapterInfo) {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    if let Some(b) = &opts.backend {
        desc.backends = wgpu::Backends::from_comma_list(b);
    } else if cfg!(windows) && std::env::var("WGPU_BACKEND").is_err() {
        desc.backends = wgpu::Backends::DX12;
    }
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).expect("adapter");
    let info = adapter.get_info();
    eprintln!("ui-wgpu headless: adapter \"{}\" backend {:?}", info.name, info.backend);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .expect("device");
    (device, queue, info)
}

/// The --bench script without a window: frames render into an offscreen texture and
/// "present" = submit + wait for the GPU. Paced by a 60 Hz timer (simulated vsync) unless
/// --no-vsync. Used when no desktop session is available (WSLg compositor down, or the
/// Windows exe launched from a non-interactive session).
#[cfg(not(target_arch = "wasm32"))]
pub fn headless_bench(opts: &Opts) {
    let (w, h) = opts.size.unwrap_or((1440, 900));
    let (device, queue, info) = headless_device(opts);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = gfx::render::Renderer::new(&device, &queue, format);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let t0 = Instant::now();
    let now = || t0.elapsed().as_secs_f64();
    let mut app = App::new([w as f32, h as f32], 1.0);
    app.adapter = info.name.clone();
    app.backend = format!("{:?} offscreen", info.backend).to_lowercase();
    app.bench = Some(app::bench::Script::full(now()));
    let mut p = Painter::new();
    let period = 1.0 / 60.0;
    let mut next_vsync = now() + period;
    let mut acc = [0f64; 4];
    let mut nf = 0f64;
    loop {
        let start = now();
        app.bench_dispatch(start);
        app.update(start);
        p.begin_frame();
        app.build(&mut p);
        let t_build = now();
        let cb = renderer.render(&device, &queue, &mut p, &view, w, h, 1.0, app::theme::BG());
        let t_rec = now();
        queue.submit([cb]);
        let t_sub = now();
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let work_end = now();
        acc[0] += t_build - start;
        acc[1] += t_rec - t_build;
        acc[2] += t_sub - t_rec;
        acc[3] += work_end - t_sub;
        nf += 1.0;
        if !opts.no_vsync {
            // simulated display: the frame becomes visible at the next 60 Hz tick
            let t = now();
            while next_vsync < t {
                next_vsync += period;
            }
            std::thread::sleep(std::time::Duration::from_secs_f64((next_vsync - now()).max(0.0)));
            next_vsync += period;
        }
        let end = now();
        let anim = app.ui_animating();
        let phase = app.bench.as_ref().map(|b| b.phase(start, anim)).unwrap_or(0);
        app.perf.on_present2(start, work_end, end, phase);
        p.text.end_frame();
        renderer.end_frame();
        if app.bench.as_ref().map(|b| b.done).unwrap_or(false) {
            break;
        }
    }
    eprintln!(
        "ui-wgpu: mean per frame: build {:.2} ms, prepare+encode {:.2} ms, submit {:.2} ms, gpu wait {:.2} ms",
        acc[0] / nf * 1e3,
        acc[1] / nf * 1e3,
        acc[2] / nf * 1e3,
        acc[3] / nf * 1e3
    );
    let plat = if cfg!(windows) { "windows-offscreen" } else { "linux-wsl-offscreen" };
    let json = app.bench_result_json(plat, opts.no_vsync);
    if let Some(path) = &opts.bench {
        std::fs::write(path, &json).expect("write bench json");
    }
    println!("{}", json);
}

/// Offscreen render of a scenario with a simulated clock (no window, no compositor).
#[cfg(not(target_arch = "wasm32"))]
pub fn headless_shot(opts: &Opts) {
    let (w, h) = opts.size.unwrap_or((1440, 900));
    let scale = 1.0f32;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("adapter");
    let info = adapter.get_info();
    eprintln!("ui-wgpu headless: adapter \"{}\" backend {:?}", info.name, info.backend);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .expect("device");
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = gfx::render::Renderer::new(&device, &queue, format);
    let mut app = App::new([w as f32, h as f32], scale);
    app.adapter = info.name.clone();
    app.backend = format!("{:?} (headless)", info.backend).to_lowercase();
    let mut p = Painter::new();
    let view = opts.shot_view.as_deref().unwrap_or("panes");
    let shot_at = match view {
        "approve" => 1.0 + 0.34 + 0.27,
        "approve-end" => 3.0,
        "delete" => 1.0 + 0.3,
        "split-mid" => 1.0 + 0.045,
        "close-mid" => 1.0 + 0.07,
        "stagger-mid" => 1.0 + 0.2,
        "session-overview" => 2.6,
        "session-batch" => 2.8,
        "session-open-mid" => 1.0 + 0.12,
        _ => 1.2,
    };
    let key = |c: K, shift: bool| Input::Key { key: c, ctrl: true, alt: false, shift, meta: false };
    let mut t = 0.0f64;
    while t <= shot_at + 1e-9 {
        if t == 0.0 {
            match view {
                "agents" | "approve" | "approve-end" | "delete" | "hover" | "stagger-mid" | "session-overview" | "session-batch" | "session-open-mid" => app.set_view(app::ViewKind::Agents),
                "palette" => app.palette.open(t),
                "perf" => app.toggle_perf(),
                "chart-zoom" | "chart-hover" => {
                    app.ensure_chart();
                }
                _ => {}
            }
        }
        if t == 0.0 {
            app.settings_shot(view, 0);
            app.onb_shot(view, 0);
            app.palette_shot(view, 0);
            app.board_shot(view, 0);
            app.panes_shot(view, 0);
            app.chrome_shot(view, 0);
        }
        app.update(t);
        if (t - 0.5).abs() < 1e-6 {
            app.settings_shot(view, 1);
            app.onb_shot(view, 1);
            app.palette_shot(view, 1);
            app.board_shot(view, 1);
            app.panes_shot(view, 1);
            app.chrome_shot(view, 1);
            match view {
                "palette" => {
                    for c in "res".chars() {
                        app.input(Input::Key { key: K::Char(c), ctrl: false, alt: false, shift: false, meta: false }, t);
                    }
                }
                "zoomed" => app.input(key(K::Enter, true), t),
                "machine-focus" => app.focus_machine(1),
                "btop" => {
                    let f = app.sh.focus;
                    app.sh.morph(f, app::tree::Kind::Btop, t);
                }
                "close-mid" => app.input(key(K::Char('d'), false), t),
                "session-overview" | "session-batch" => app.open_session(1),
                "quicklook" => app.input(key(K::Char('y'), false), t),
                "chart-zoom" => {
                    if let Some(id) = app.active_chart {
                        let v = &mut app.sh.pane_mut(id).chart.view;
                        v.x0 = 300_000.0;
                        v.x1 = 300_400.0;
                    }
                }
                _ => {}
            }
        }
        if (t - 1.0).abs() < 1e-6 {
            let gate = app.board.cards.iter().find(|c| c.gate.is_some()).map(|c| c.id);
            match (view, gate) {
                ("approve", Some(id)) | ("approve-end", Some(id)) => app.board.approve(id, t),
                ("delete", Some(id)) => {
                    app.board.delete(id, t, h as f32);
                }
                ("hover", Some(id)) => {
                    if let Some(r) = app.hit_rect(app::Hit::Card(id)) {
                        app.input(Input::Move([r.cx(), r.y + 60.0]), t);
                    }
                }
                ("split-mid", _) => app.input(key(K::Char('d'), false), t),
                ("close-mid", _) => app.input(key(K::Char('w'), false), t),
                ("stagger-mid", _) => app.input(key(K::Char('1'), false), t),
                ("session-open-mid", _) => app.open_session(1),
                ("chart-hover", _) => {
                    let id = app.active_chart.unwrap();
                    let r = app.sh.pane(id).chart.plot;
                    app.input(Input::Move([r.x + r.w * 0.62, r.cy()]), t);
                }
                _ => {}
            }
        }
        if (t - 2.0).abs() < 1e-6 && view == "session-batch" {
            app.input(key(K::Char(']'), true), t);
        }
        p.begin_frame();
        app.build(&mut p);
        p.text.end_frame();
        t += 1.0 / 60.0;
        t = (t * 60.0).round() / 60.0;
    }
    app.now = shot_at;
    p.begin_frame();
    app.build(&mut p);
    let path = opts.screenshot.clone().unwrap_or_else(|| "shot.png".into());
    shot_to_png(&device, &queue, &mut renderer, format, w, h, &mut p, scale, &path);
    eprintln!("ui-wgpu: wrote {}", path);
}

#[cfg(target_arch = "wasm32")]
fn web_report(json: &str) {
    web_sys::console::log_1(&format!("BENCH {}", json).into());
    if let Some(w) = web_sys::window() {
        let _ = js_sys::Reflect::set(&w, &"__BENCH".into(), &json.into());
    }
}

fn map_key(k: &Key) -> K {
    match k {
        Key::Named(NamedKey::ArrowUp) => K::Up,
        Key::Named(NamedKey::ArrowDown) => K::Down,
        Key::Named(NamedKey::ArrowLeft) => K::Left,
        Key::Named(NamedKey::ArrowRight) => K::Right,
        Key::Named(NamedKey::Enter) => K::Enter,
        Key::Named(NamedKey::Escape) => K::Escape,
        Key::Named(NamedKey::Backspace) => K::Backspace,
        Key::Named(NamedKey::F12) => K::F12,
        Key::Named(NamedKey::Tab) => K::Tab,
        Key::Named(NamedKey::Space) => K::Char(' '),
        Key::Character(s) => s.chars().next().map(|c| K::Char(c)).unwrap_or(K::Other),
        _ => K::Other,
    }
}

impl ApplicationHandler<UserEv> for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (w, h) = self.opts.size.unwrap_or((1440, 900));
        #[cfg(not(target_arch = "wasm32"))]
        let attrs = Window::default_attributes().with_title("Turing · wgpu prototype").with_inner_size(winit::dpi::LogicalSize::new(w as f64, h as f64));
        #[cfg(target_arch = "wasm32")]
        let attrs = {
            use winit::platform::web::WindowAttributesExtWebSys;
            let _ = (w, h);
            Window::default_attributes().with_title("Turing · wgpu prototype").with_append(true).with_focusable(true).with_prevent_default(true)
        };
        dbg_step("creating window");
        let window = Arc::new(el.create_window(attrs).expect("window"));
        dbg_step("window created");
        self.window = Some(window.clone());
        let scale = window.scale_factor() as f32;
        let sz = window.inner_size();
        let mut app = App::new([sz.width as f32 / scale, sz.height as f32 / scale], scale);
        app.sys_dark = window.theme().map(|t| t == winit::window::Theme::Dark).unwrap_or(true);
        if self.opts.bench.is_none() && self.opts.screenshot.is_none() {
            // a real session: load saved settings (and onboarding on first run)
            app.load_prefs();
        }
        if self.opts.bench.is_some() {
            app.bench = Some(app::bench::Script::full(self.now()));
        }
        self.app = Some(app);
        self.painter = Some(Painter::new());
        if let Some(path) = &self.opts.screenshot {
            let at = match self.opts.shot_view.as_deref() {
                Some("approve") => 1.0 + 0.34 + 0.27,
                Some("delete") => 1.0 + 0.3,
                _ => 1.2,
            };
            self.shot = Some((at, path.clone()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Backend order: --backend / WGPU_BACKEND if given; Windows tries DX12 then GL
            // (one at a time: letting wgpu probe all backends at once can hang in a
            // disconnected session); elsewhere wgpu's default.
            let explicit = self.opts.backend.clone().or_else(|| std::env::var("WGPU_BACKEND").ok()).or(if self.opts.force_gl { Some("gl".into()) } else { None });
            let tries: Vec<wgpu::Backends> = match explicit {
                Some(b) => vec![wgpu::Backends::from_comma_list(&b)],
                None if cfg!(windows) => vec![wgpu::Backends::DX12, wgpu::Backends::GL, wgpu::Backends::VULKAN],
                None => vec![wgpu::Backends::all()],
            };
            dbg_step("init gpu");
            let mut got = None;
            for b in tries {
                let mut desc = wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(el.owned_display_handle()));
                desc.backends = b;
                let instance = wgpu::Instance::new(desc);
                if let Some(g) = pollster::block_on(init_gfx(instance, window.clone(), self.opts.no_vsync)) {
                    got = Some(g);
                    break;
                }
            }
            let g = got.expect("no usable GPU backend (tried DX12, GL, Vulkan on Windows)");
            self.set_gfx(g);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let proxy = self.proxy.clone().unwrap();
            let force_gl = self.opts.force_gl;
            let no_vsync = self.opts.no_vsync;
            wasm_bindgen_futures::spawn_local(async move {
                let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
                desc.backends = if force_gl { wgpu::Backends::GL } else { wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL };
                let instance = wgpu::util::new_instance_with_webgpu_detection(desc).await;
                let g = match init_gfx(instance, window.clone(), no_vsync).await {
                    Some(g) => g,
                    None => {
                        // WebGPU present failed: retry on WebGL2
                        let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
                        d.backends = wgpu::Backends::GL;
                        let inst = wgpu::Instance::new(d);
                        init_gfx(inst, window, no_vsync).await.expect("no WebGPU or WebGL2")
                    }
                };
                let _ = proxy.send_event(UserEv::Gfx(Box::new(g)));
            });
        }
    }

    fn user_event(&mut self, _el: &ActiveEventLoop, ev: UserEv) {
        match ev {
            UserEv::Gfx(g) => self.set_gfx(*g),
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        let scale = self.app.as_ref().map(|a| a.scale).unwrap_or(1.0);
        let lp = |x: f64, y: f64| [x as f32 / scale, y as f32 / scale];
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::ThemeChanged(t) => {
                if let Some(app) = &mut self.app {
                    app.sys_dark = t == winit::window::Theme::Dark;
                    app.apply_all(true);
                    app.needs_redraw = true;
                }
            }
            WindowEvent::Focused(f) => {
                if let Some(app) = &mut self.app {
                    app.blurred = !f;
                    app.needs_redraw = true;
                }
            }
            WindowEvent::Resized(sz) => {
                if let Some(g) = &mut self.gfx {
                    g.config.width = sz.width.max(1);
                    g.config.height = sz.height.max(1);
                    g.surface.configure(&g.device, &g.config);
                }
                if let (Some(app), Some(w)) = (&mut self.app, &self.window) {
                    app.scale = w.scale_factor() as f32;
                    app.size = [sz.width as f32 / app.scale, sz.height as f32 / app.scale];
                    app.needs_redraw = true;
                    w.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(app) = &mut self.app {
                    app.scale = scale_factor as f32;
                }
            }
            WindowEvent::RedrawRequested => self.frame(),
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => self.input(Input::Move(lp(position.x, position.y))),
            WindowEvent::CursorLeft { .. } => self.input(Input::Move([-100.0, -100.0])),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let p = self.app.as_ref().map(|a| a.mouse).unwrap_or([0.0; 2]);
                self.input(if state == ElementState::Pressed { Input::Down(p) } else { Input::Up(p) });
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                let p = self.app.as_ref().map(|a| a.mouse).unwrap_or([0.0; 2]);
                self.input(Input::Wheel(p, dy));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    let ctrl = self.mods.control_key();
                    let meta = self.mods.super_key();
                    let alt = self.mods.alt_key();
                    let shift = self.mods.shift_key();
                    let key = map_key(&event.logical_key);
                    // Ctrl+Alt+arrow may come through as a different logical key; use the physical key too
                    self.input(Input::Key { key, ctrl, alt, shift, meta });
                }
            }
            WindowEvent::Touch(t) => {
                let phase = match t.phase {
                    TouchPhase::Started => 0,
                    TouchPhase::Moved => 1,
                    _ => 2,
                };
                self.input(Input::Touch { id: t.id, phase, pos: lp(t.location.x, t.location.y) });
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.schedule(el);
    }
}

impl Runner {
    fn set_gfx(&mut self, g: Gfx) {
        if let Some(app) = &mut self.app {
            app.adapter = g.adapter_name.clone();
            app.backend = g.backend.clone();
        }
        self.gfx = Some(g);
        if let Some(w) = &self.window {
            // pick up any resize that happened while the GPU was initialising
            let sz = w.inner_size();
            if let (Some(g), Some(app)) = (&mut self.gfx, &mut self.app) {
                g.config.width = sz.width.max(1);
                g.config.height = sz.height.max(1);
                g.surface.configure(&g.device, &g.config);
                app.scale = w.scale_factor() as f32;
                app.size = [sz.width as f32 / app.scale, sz.height as f32 / app.scale];
            }
            w.request_redraw();
        }
    }
}

pub fn run(opts: Opts) {
    #[cfg(not(target_arch = "wasm32"))]
    if opts.headless {
        if opts.bench.is_some() {
            headless_bench(&opts);
        } else {
            headless_shot(&opts);
        }
        return;
    }
    dbg_step("building event loop");
    let el = EventLoop::<UserEv>::with_user_event().build().expect("event loop");
    let proxy = el.create_proxy();
    let runner = Runner {
        opts,
        window: None,
        gfx: None,
        app: None,
        painter: None,
        t0: Instant::now(),
        mods: ModifiersState::empty(),
        proxy: Some(proxy),
        shot: None,
        shot_setup: false,
        exit_code: 0,
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut runner = runner;
        el.run_app(&mut runner).expect("run");
    }
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        el.spawn_app(runner);
    }
}

#[cfg(windows)]
pub fn win_rss_mb() -> f32 {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct Pmc {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        a: usize,
        b: usize,
        c: usize,
        d: usize,
        e: usize,
        f: usize,
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(h: isize, p: *mut Pmc, cb: u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
    }
    unsafe {
        let mut p: Pmc = std::mem::zeroed();
        p.cb = std::mem::size_of::<Pmc>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut p, p.cb) != 0 {
            return p.WorkingSetSize as f32 / (1024.0 * 1024.0);
        }
    }
    0.0
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn web_main() {
    console_error_panic_hook::set_once();
    let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
    let mut o = Opts::default();
    if search.contains("bench") {
        o.bench = Some("console".into());
    }
    if search.contains("gl=1") {
        o.force_gl = true;
    }
    run(o);
}

fn dbg_step(s: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var("UI_DEBUG").is_ok() {
        eprintln!("[ui-wgpu] {s}");
    }
    let _ = s;
}

fn dbg_once(s: &str) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    if N.fetch_add(1, Ordering::Relaxed) < 4 {
        dbg_step(s);
    }
}
