//! Terminal pane client: attaches to turingd, mirrors the terminal in its own
//! libghostty-vt instance, draws the grid with wgpu + a glyph atlas, encodes
//! keys with libghostty's key encoder, and does mosh-style predictive echo.
//!
//! Keys: F2 echo on/off, F3 / F4 latency -20 / +20 ms, F5 smooth cursor on/off.
//!
//!   termpane [--state-dir DIR] [--delay-ms 80] [--echo on|off] [--no-vsync] [--block-cursor]
//!            [--type "seq 1 200000\n"] [--test-dump FILE] [--bench OUT.json]

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libghostty_vt::{Terminal, key, snapshot::Decoder};
use turing_term::net::{Incoming, Net};
use turing_term::predict::{KeyClass, PredKind, Predictor};
use turing_term::proto::{self, *};
use turing_term::vt::{self, GridView};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{Window, WindowId};

static FONT: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
const FONT_PT: f32 = 14.0;
const MARGIN: f32 = 8.0;
const PAD: f32 = 12.0;
const HEADER: f32 = 30.0;
const MUTE: u32 = 0x838683;
const CURSOR_TEXT: u32 = 0x181616;
const TAU_MS: f32 = 26.0; // D9 cursor lead point

// ---------------------------------------------------------------- options

struct Opts {
    state_dir: PathBuf,
    delay_ms: u64,
    echo: bool,
    vsync: bool,
    smooth_cursor: bool,
    type_str: Option<String>,
    test_dump: Option<PathBuf>,
    bench: Option<PathBuf>,
    bench_delays: Vec<u64>,
    bench_keys: usize,
    size: (u32, u32),
    offscreen: bool,
    screenshot: Option<PathBuf>,
}

fn parse_opts() -> Opts {
    let a: Vec<String> = std::env::args().collect();
    let get = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1).cloned());
    let has = |n: &str| a.iter().any(|x| x == n);
    Opts {
        state_dir: get("--state-dir").map(Into::into).unwrap_or_else(proto::default_state_dir),
        delay_ms: get("--delay-ms").and_then(|v| v.parse().ok()).unwrap_or(0),
        echo: get("--echo").map(|v| v != "off").unwrap_or(true),
        vsync: !has("--no-vsync"),
        smooth_cursor: !has("--block-cursor"),
        type_str: get("--type").map(|s| s.replace("\\n", "\n")),
        test_dump: get("--test-dump").map(Into::into),
        bench: get("--bench").map(Into::into),
        bench_delays: get("--bench-delays")
            .map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect())
            .unwrap_or(vec![0, 50, 100]),
        bench_keys: get("--bench-keys").and_then(|v| v.parse().ok()).unwrap_or(30),
        size: get("--size")
            .and_then(|s| s.split_once('x').map(|(w, h)| (w.parse().unwrap_or(1100), h.parse().unwrap_or(700))))
            .unwrap_or((1100, 700)),
        offscreen: has("--offscreen"),
        screenshot: get("--screenshot").map(Into::into),
    }
}

// ---------------------------------------------------------------- glyph atlas

#[derive(Clone, Copy)]
struct Glyph {
    uv: [f32; 4],
    off: [f32; 2],
    size: [f32; 2],
}

const ATLAS: u32 = 2048;

struct Atlas {
    font: fontdue::Font,
    px: f32,
    cell_w: f32,
    cell_h: f32,
    ascent: f32,
    map: HashMap<char, Option<Glyph>>,
    x: u32,
    y: u32,
    row_h: u32,
    uploads: Vec<(u32, u32, u32, u32, Vec<u8>)>,
}

impl Atlas {
    fn new(scale: f32) -> Atlas {
        let font = fontdue::Font::from_bytes(FONT, fontdue::FontSettings::default()).unwrap();
        let px = (FONT_PT * scale).round();
        let lm = font.horizontal_line_metrics(px).unwrap();
        let m = font.metrics('M', px);
        let cell_w = m.advance_width.round();
        let cell_h = (lm.new_line_size * 1.1).round();
        let ascent = ((cell_h - (lm.ascent - lm.descent)) / 2.0 + lm.ascent).round();
        Atlas { font, px, cell_w, cell_h, ascent, map: HashMap::new(), x: 1, y: 1, row_h: 0, uploads: vec![] }
    }

    fn get(&mut self, ch: char) -> Option<Glyph> {
        if let Some(g) = self.map.get(&ch) {
            return *g;
        }
        let (m, bmp) = self.font.rasterize(ch, self.px);
        let g = if m.width == 0 || m.height == 0 {
            None
        } else {
            let (w, h) = (m.width as u32, m.height as u32);
            if self.x + w + 1 >= ATLAS {
                self.x = 1;
                self.y += self.row_h + 1;
                self.row_h = 0;
            }
            if self.y + h + 1 >= ATLAS {
                // full: a real renderer would evict; the spike just stops adding glyphs
                return None;
            }
            let (gx, gy) = (self.x, self.y);
            self.x += w + 1;
            self.row_h = self.row_h.max(h);
            self.uploads.push((gx, gy, w, h, bmp));
            let a = ATLAS as f32;
            Some(Glyph {
                uv: [gx as f32 / a, gy as f32 / a, w as f32 / a, h as f32 / a],
                off: [m.xmin as f32, self.ascent - (m.ymin as f32 + h as f32)],
                size: [w as f32, h as f32],
            })
        };
        self.map.insert(ch, g);
        g
    }
}

// ---------------------------------------------------------------- gpu

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Inst {
    rect: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
    extra: [f32; 4], // kind (0 solid, 1 glyph, 2 rounded rect), radius
}

fn col(c: u32, a: f32) -> [f32; 4] {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, a]
}
fn solid(x: f32, y: f32, w: f32, h: f32, c: [f32; 4]) -> Inst {
    Inst { rect: [x, y, w, h], uv: [0.0; 4], color: c, extra: [0.0; 4] }
}
fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32, c: [f32; 4]) -> Inst {
    Inst { rect: [x, y, w, h], uv: [0.0; 4], color: c, extra: [2.0, r, 0.0, 0.0] }
}

const SHADER: &str = r#"
struct U { screen: vec2<f32>, srgb: f32, pad: f32 };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
struct VOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
  @location(1) color: vec4<f32>,
  @location(2) local: vec2<f32>,
  @location(3) size: vec2<f32>,
  @location(4) extra: vec2<f32>,
};
@vertex fn vs(@builtin(vertex_index) vi: u32, @location(0) rect: vec4<f32>, @location(1) uvr: vec4<f32>,
              @location(2) color: vec4<f32>, @location(3) extra: vec4<f32>) -> VOut {
  var corners = array<vec2<f32>, 6>(vec2(0.,0.), vec2(1.,0.), vec2(0.,1.), vec2(0.,1.), vec2(1.,0.), vec2(1.,1.));
  let c = corners[vi];
  let p = rect.xy + c * rect.zw;
  var o: VOut;
  o.pos = vec4(p.x / u.screen.x * 2. - 1., 1. - p.y / u.screen.y * 2., 0., 1.);
  o.uv = uvr.xy + c * uvr.zw;
  var cc = color;
  if (u.srgb > 0.5) { cc = vec4(pow(cc.rgb, vec3(2.2)), cc.a); }
  o.color = cc;
  o.local = c * rect.zw;
  o.size = rect.zw;
  o.extra = extra.xy;
  return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
  let t = textureSampleLevel(tex, samp, i.uv, 0.0).r;
  if (i.extra.x < 0.5) { return i.color; }
  if (i.extra.x < 1.5) { return vec4(i.color.rgb, i.color.a * t); }
  let r = i.extra.y;
  let h = i.size * 0.5;
  let q = abs(i.local - h) - (h - vec2(r));
  let d = length(max(q, vec2(0.))) + min(max(q.x, q.y), 0.) - r;
  return vec4(i.color.rgb, i.color.a * clamp(0.5 - d, 0., 1.));
}
"#;

struct Gpu {
    /// None = offscreen: render into `offscreen` and wait for the GPU instead of presenting.
    surface: Option<wgpu::Surface<'static>>,
    offscreen: Option<wgpu::Texture>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    ubuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    icap: usize,
    tex: wgpu::Texture,
    srgb: bool,
    adapter: String,
}

impl Gpu {
    fn new(window: Option<(Arc<Window>, winit::event_loop::OwnedDisplayHandle)>, size: (u32, u32), vsync: bool) -> Gpu {
        let (instance, surface) = match window {
            Some((window, display)) => {
                let desc = wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(display));
                let instance = wgpu::Instance::new(desc);
                dbg_step("instance");
                let surface = instance.create_surface(window.clone()).expect("surface");
                dbg_step("surface");
                (instance, Some(surface))
            }
            None => (wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env()), None),
        };
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface.as_ref(),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("adapter");
        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?}, driver {})", info.name, info.backend, info.driver_info);
        eprintln!("termpane: adapter {adapter_name}");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .expect("device");
        let mut offscreen = None;
        let config = if let Some(surface) = &surface {
            let mut config = surface.get_default_config(&adapter, size.0.max(1), size.1.max(1)).expect("config");
            let caps = surface.get_capabilities(&adapter);
            if let Some(f) = caps.formats.iter().find(|f| !f.is_srgb()) {
                config.format = *f;
            }
            config.present_mode = if vsync {
                wgpu::PresentMode::Fifo
            } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
                wgpu::PresentMode::Immediate
            } else {
                wgpu::PresentMode::AutoNoVsync
            };
            config.desired_maximum_frame_latency = 1;
            surface.configure(&device, &config);
            eprintln!("termpane: surface {:?} {:?}", config.format, config.present_mode);
            config
        } else {
            let format = wgpu::TextureFormat::Rgba8Unorm;
            offscreen = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            }));
            eprintln!("termpane: offscreen {}x{} {:?} (no window; frame done = GPU finished)", size.0, size.1, format);
            wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                color_space: Default::default(),
                width: size.0,
                height: size.1,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 1,
                alpha_mode: wgpu::CompositeAlphaMode::Opaque,
                view_formats: vec![],
            }
        };
        let srgb = config.format.is_srgb();

        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let samp = device.create_sampler(&wgpu::SamplerDescriptor::default());
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&samp) },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Inst>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let icap = 16384;
        let ibuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (icap * std::mem::size_of::<Inst>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Gpu { surface, offscreen, device, queue, config, pipeline, bind, ubuf, ibuf, icap, tex, srgb, adapter: adapter_name }
    }

    fn resize(&mut self, w: u32, h: u32) {
        self.config.width = w.max(1);
        self.config.height = h.max(1);
        if let Some(sf) = &self.surface {
            sf.configure(&self.device, &self.config);
        }
    }

    /// Draw and present. Returns false if no frame was presented.
    fn draw(&mut self, atlas: &mut Atlas, insts: &[Inst]) -> bool {
        for (x, y, w, h, data) in atlas.uploads.drain(..) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &self.tex, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All },
                &data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
        if insts.len() > self.icap {
            self.icap = insts.len().next_power_of_two();
            self.ibuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (self.icap * std::mem::size_of::<Inst>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        let u = [self.config.width as f32, self.config.height as f32, if self.srgb { 1.0 } else { 0.0 }, 0.0];
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::cast_slice(&u));
        self.queue.write_buffer(&self.ibuf, 0, bytemuck::cast_slice(insts));
        let frame = match &self.surface {
            Some(sf) => match sf.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
                _ => {
                    sf.configure(&self.device, &self.config);
                    return false;
                }
            },
            None => None,
        };
        let view = match &frame {
            Some(f) => f.texture.create_view(&Default::default()),
            None => self.offscreen.as_ref().unwrap().create_view(&Default::default()),
        };
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let bg = col(vt::WINDOW_BG, 1.0);
            let lin = |c: f32| if self.srgb { (c as f64).powf(2.2) } else { c as f64 };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: lin(bg[0]), g: lin(bg[1]), b: lin(bg[2]), a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_vertex_buffer(0, self.ibuf.slice(..));
            pass.draw(0..6, 0..insts.len() as u32);
        }
        self.queue.submit([enc.finish()]);
        match frame {
            Some(f) => self.queue.present(f),
            None => {
                let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            }
        }
        true
    }

    /// Offscreen only: read the last frame back and save it as a PNG.
    fn screenshot(&self, path: &std::path::Path) {
        let Some(tex) = &self.offscreen else { return };
        let (w, h) = (self.config.width, self.config.height);
        let bpr = (w * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (bpr * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let data = buf.slice(..).get_mapped_range().expect("map");
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let row = &data[(y * bpr) as usize..(y * bpr + w * 4) as usize];
            rgba.extend_from_slice(row);
        }
        let f = std::fs::File::create(path).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&rgba).unwrap();
        eprintln!("termpane: screenshot {}", path.display());
    }
}

// ---------------------------------------------------------------- input

#[derive(Clone)]
struct KeyInput {
    code: KeyCode,
    text: Option<String>,
    mods: ModifiersState,
}

fn map_key(c: KeyCode) -> (key::Key, char) {
    use key::Key as K;
    macro_rules! m {
        ($($w:ident => $g:ident, $ch:expr);* $(;)?) => {
            match c { $(KeyCode::$w => (K::$g, $ch),)* _ => (K::Unidentified, '\0') }
        };
    }
    m! {
        KeyA => A, 'a'; KeyB => B, 'b'; KeyC => C, 'c'; KeyD => D, 'd'; KeyE => E, 'e'; KeyF => F, 'f';
        KeyG => G, 'g'; KeyH => H, 'h'; KeyI => I, 'i'; KeyJ => J, 'j'; KeyK => K, 'k'; KeyL => L, 'l';
        KeyM => M, 'm'; KeyN => N, 'n'; KeyO => O, 'o'; KeyP => P, 'p'; KeyQ => Q, 'q'; KeyR => R, 'r';
        KeyS => S, 's'; KeyT => T, 't'; KeyU => U, 'u'; KeyV => V, 'v'; KeyW => W, 'w'; KeyX => X, 'x';
        KeyY => Y, 'y'; KeyZ => Z, 'z';
        Digit0 => Digit0, '0'; Digit1 => Digit1, '1'; Digit2 => Digit2, '2'; Digit3 => Digit3, '3';
        Digit4 => Digit4, '4'; Digit5 => Digit5, '5'; Digit6 => Digit6, '6'; Digit7 => Digit7, '7';
        Digit8 => Digit8, '8'; Digit9 => Digit9, '9';
        Backquote => Backquote, '`'; Backslash => Backslash, '\\'; BracketLeft => BracketLeft, '[';
        BracketRight => BracketRight, ']'; Comma => Comma, ','; Equal => Equal, '='; Minus => Minus, '-';
        Period => Period, '.'; Quote => Quote, '\''; Semicolon => Semicolon, ';'; Slash => Slash, '/';
        Space => Space, ' '; Enter => Enter, '\0'; Tab => Tab, '\0'; Backspace => Backspace, '\0';
        Delete => Delete, '\0'; Escape => Escape, '\0'; Insert => Insert, '\0'; Home => Home, '\0';
        End => End, '\0'; PageUp => PageUp, '\0'; PageDown => PageDown, '\0';
        ArrowUp => ArrowUp, '\0'; ArrowDown => ArrowDown, '\0'; ArrowLeft => ArrowLeft, '\0'; ArrowRight => ArrowRight, '\0';
        F1 => F1, '\0'; F6 => F6, '\0'; F7 => F7, '\0'; F8 => F8, '\0'; F9 => F9, '\0';
        F10 => F10, '\0'; F11 => F11, '\0'; F12 => F12, '\0';
        NumpadEnter => NumpadEnter, '\0';
    }
}

fn mods_of(m: ModifiersState) -> key::Mods {
    let mut o = key::Mods::empty();
    if m.shift_key() {
        o |= key::Mods::SHIFT;
    }
    if m.control_key() {
        o |= key::Mods::CTRL;
    }
    if m.alt_key() {
        o |= key::Mods::ALT;
    }
    if m.super_key() {
        o |= key::Mods::SUPER;
    }
    o
}

// ---------------------------------------------------------------- bench

struct Probe {
    t: Instant,
    x: u16,
    y: u16,
    ch: String,
    done: Option<f64>,
}

#[derive(PartialEq)]
enum BPhase {
    Settle(Instant),
    Typing { i: usize, next: Instant, base: (u16, u16) },
    Drain(Instant),
}

struct Bench {
    out: PathBuf,
    configs: Vec<(bool, u64)>,
    ci: usize,
    burst: usize,
    phase: BPhase,
    samples: Vec<Vec<f64>>,
    misses: Vec<usize>,
    rollbacks: Vec<u64>,
}

const BENCH_BURSTS: usize = 2;
const BENCH_INTERVAL_MS: u64 = 70;

fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[((s.len() - 1) as f64 * p).round() as usize]
}

// ---------------------------------------------------------------- app

#[derive(Debug)]
enum UserEv {
    Wake,
}

struct App {
    o: Opts,
    proxy: Option<EventLoopProxy<UserEv>>,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    atlas: Option<Atlas>,
    net: Option<Net>,
    term: Option<Terminal<'static>>,
    reader: vt::Reader,
    grid: GridView,
    seq: u64,
    resume: Arc<Mutex<Option<u64>>>,
    size_req: Arc<Mutex<(u16, u16)>>,
    input_seq: u64,
    pred: Predictor,
    encoder: key::Encoder<'static>,
    kev: key::Event<'static>,
    mods: ModifiersState,
    focused: bool,
    connected: bool,
    exited: bool,
    cursor_lead: Option<(f32, f32)>,
    last_frame: Instant,
    insts: Vec<Inst>,
    frame_ms: Vec<f64>,
    probes: Vec<Probe>,
    type_queue: VecDeque<KeyInput>,
    type_at: Option<Instant>,
    attach_t0: Instant,
    attach_reported: bool,
    first_snapshot: bool,
    last_output: Instant,
    bench: Option<Bench>,
    scale: f32,
    needs_redraw: std::cell::Cell<bool>,
}

impl App {
    fn layout(&self) -> (f32, f32, f32, f32) {
        let g = self.gpu.as_ref().unwrap();
        let s = self.scale;
        let (w, h) = (g.config.width as f32, g.config.height as f32);
        (MARGIN * s, MARGIN * s, w - 2.0 * MARGIN * s, h - 2.0 * MARGIN * s)
    }

    fn grid_origin(&self) -> (f32, f32) {
        let s = self.scale;
        let (px, py, _, _) = self.layout();
        (px + PAD * s, py + HEADER * s)
    }

    fn fit_size(&mut self) {
        let s = self.scale;
        let (_, _, pw, ph) = self.layout();
        let a = self.atlas.as_ref().unwrap();
        let cols = (((pw - 2.0 * PAD * s) / a.cell_w).floor() as i32).clamp(10, 1000) as u16;
        let rows = (((ph - HEADER * s - PAD * s) / a.cell_h).floor() as i32).clamp(3, 1000) as u16;
        let mut cur = self.size_req.lock().unwrap();
        if *cur != (cols, rows) {
            *cur = (cols, rows);
            drop(cur);
            if let Some(n) = &self.net {
                let mut p = Vec::new();
                p.extend_from_slice(&cols.to_le_bytes());
                p.extend_from_slice(&rows.to_le_bytes());
                p.extend_from_slice(&(a.cell_w as u32).to_le_bytes());
                p.extend_from_slice(&(a.cell_h as u32).to_le_bytes());
                n.send(RESIZE, &p);
            }
        }
    }

    fn handle_key(&mut self, ki: KeyInput) {
        // client-only controls
        match ki.code {
            KeyCode::F2 => {
                self.pred.set_enabled(!self.pred.enabled);
                return self.redraw();
            }
            KeyCode::F3 | KeyCode::F4 => {
                if let Some(n) = &self.net {
                    let d = n.delay_ms.load(Ordering::Relaxed) as i64 + if ki.code == KeyCode::F3 { -20 } else { 20 };
                    n.delay_ms.store(d.clamp(0, 1000) as u64, Ordering::Relaxed);
                }
                return self.redraw();
            }
            KeyCode::F5 => {
                self.o.smooth_cursor = !self.o.smooth_cursor;
                return self.redraw();
            }
            _ => {}
        }
        let Some(term) = self.term.as_ref() else { return };
        let (k, unshifted) = map_key(ki.code);
        let mods = mods_of(ki.mods);
        let text = ki.text.clone().filter(|t| !t.is_empty() && !t.chars().all(|c| c.is_control()));
        let mut consumed = key::Mods::empty();
        if unshifted != '\0' && mods.contains(key::Mods::SHIFT) {
            consumed |= key::Mods::SHIFT;
        }
        self.kev
            .set_action(key::Action::Press)
            .set_key(k)
            .set_mods(mods)
            .set_consumed_mods(consumed)
            .set_unshifted_codepoint(unshifted)
            .set_utf8(text.clone());
        let mut bytes = Vec::new();
        let _ = self.encoder.set_options_from_terminal(term).encode_to_vec(&self.kev, &mut bytes);
        if bytes.is_empty()
            && let Some(t) = &text
        {
            bytes.extend_from_slice(t.as_bytes());
        }
        if bytes.is_empty() {
            return;
        }
        let plain = !ki.mods.control_key() && !ki.mods.alt_key() && !ki.mods.super_key();
        let class = if k == key::Key::Backspace && ki.mods.is_empty() {
            KeyClass::Backspace
        } else if let Some(t) = text.filter(|t| plain && t.as_bytes() == bytes.as_slice()) {
            KeyClass::Printable(t)
        } else {
            KeyClass::Control
        };
        self.input_seq += 1;
        self.pred.on_key(self.input_seq, class, &self.grid);
        let mut p = self.input_seq.to_le_bytes().to_vec();
        p.extend_from_slice(&bytes);
        if let Some(n) = &self.net {
            n.send(INPUT, &p);
        }
        self.redraw();
    }

    fn redraw(&self) {
        self.needs_redraw.set(true);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn pump_net(&mut self) {
        let Some(net) = &self.net else { return };
        let mut items = Vec::new();
        net.drain_due(&mut items);
        if items.is_empty() {
            return;
        }
        let mut changed = false;
        for it in items {
            match it {
                Incoming::Connected => {
                    self.connected = true;
                    self.attach_t0 = Instant::now();
                    self.attach_reported = false;
                }
                Incoming::Disconnected => {
                    self.connected = false;
                    changed = true;
                }
                Incoming::Frame(kind, p) => match kind {
                    SNAPSHOT => {
                        let s = u64_at(&p, 0);
                        let (c, r) = (u16_at(&p, 8), u16_at(&p, 10));
                        let t = match Decoder::new_buf(&p[12..]).and_then(|d| d.decode()) {
                            Ok(mut t) => {
                                vt::apply_theme(&mut t);
                                t
                            }
                            Err(e) => {
                                eprintln!("termpane: snapshot decode failed ({e:?}); starting blank");
                                vt::new_terminal(c, r)
                            }
                        };
                        // SAFETY of 'static: decode() uses the default allocator.
                        self.term = Some(t);
                        self.seq = s;
                        self.pred.reset();
                        self.first_snapshot = true;
                        println!("snapshot_seq={s} snapshot_bytes={}", p.len() - 12);
                        self.last_output = Instant::now();
                        changed = true;
                    }
                    REPLAY => {
                        let s = u64_at(&p, 0);
                        if s != self.seq {
                            eprintln!("termpane: replay from {s} but I am at {}", self.seq);
                        }
                    }
                    OUTPUT => {
                        let start = u64_at(&p, 0);
                        let data = &p[8..];
                        let end = start + data.len() as u64;
                        if end > self.seq && start <= self.seq {
                            let off = (self.seq - start) as usize;
                            if let Some(t) = self.term.as_mut() {
                                t.vt_write(&data[off..]);
                            }
                            self.seq = end;
                            self.last_output = Instant::now();
                            changed = true;
                        } else if start > self.seq {
                            eprintln!("termpane: gap {}..{}", self.seq, start);
                        }
                    }
                    SIZE => {
                        if let Some(t) = self.term.as_mut() {
                            let _ = t.resize(u16_at(&p, 0), u16_at(&p, 2), u32_at(&p, 4), u32_at(&p, 8));
                        }
                        changed = true;
                    }
                    ECHO_ACK => {
                        self.pred.on_ack(u64_at(&p, 0));
                        changed = true;
                    }
                    BYE => {
                        self.exited = true;
                        changed = true;
                    }
                    _ => {}
                },
            }
        }
        *self.resume.lock().unwrap() = if self.term.is_some() { Some(self.seq) } else { None };
        if changed {
            if let Some(t) = &self.term {
                self.reader.read(t, &mut self.grid);
            }
            self.pred.verify(&self.grid);
            self.redraw();
        }
    }

    /// What the frame shows at a cell (prediction first).
    fn shown(&self, x: u16, y: u16) -> &str {
        match self.pred.overlay(x, y) {
            Some(PredKind::Char(t)) => t,
            Some(PredKind::Erase) => "",
            None => self.grid.cell(x, y).map(|c| c.text.as_str()).unwrap_or(""),
        }
    }

    fn build(&mut self, dt_ms: f32) -> bool {
        let s = self.scale;
        let (px, py, pw, ph) = self.layout();
        let (gx, gy) = self.grid_origin();
        let mut insts = std::mem::take(&mut self.insts);
        insts.clear();
        let mut glyphs: Vec<Inst> = Vec::new();
        let mut over: Vec<Inst> = Vec::new();
        let atlas = self.atlas.as_mut().unwrap();
        let (cw, ch) = (atlas.cell_w, atlas.cell_h);
        // pane + focus edge
        if self.focused {
            insts.push(rrect(px - 1.5 * s, py - 1.5 * s, pw + 3.0 * s, ph + 3.0 * s, 13.5 * s, col(vt::CURSOR, 1.0)));
        }
        insts.push(rrect(px, py, pw, ph, 12.0 * s, col(vt::PANE_BG, 1.0)));
        let text = |atlas: &mut Atlas, out: &mut Vec<Inst>, x: f32, y: f32, s: &str, c: [f32; 4]| -> f32 {
            let mut x = x;
            for chr in s.chars() {
                if let Some(g) = atlas.get(chr) {
                    out.push(Inst {
                        rect: [x + g.off[0], y + g.off[1], g.size[0], g.size[1]],
                        uv: g.uv,
                        color: c,
                        extra: [1.0, 0.0, 0.0, 0.0],
                    });
                }
                x += atlas.cell_w;
            }
            x
        };
        // header: title left, badge right
        let hy = py + (HEADER * s - ch) / 2.0;
        let title = if self.exited {
            "cthulhu · shell exited".to_string()
        } else if self.connected {
            "cthulhu · turingd".to_string()
        } else {
            "cthulhu · Reconnecting…".to_string()
        };
        text(atlas, &mut glyphs, gx, hy, &title, col(MUTE, 1.0));
        let delay = self.net.as_ref().map(|n| n.delay_ms.load(Ordering::Relaxed)).unwrap_or(0);
        let badge = format!("echo {} · +{} ms", if self.pred.enabled { "on" } else { "off" }, delay);
        let bw = badge.chars().count() as f32 * cw + 16.0 * s;
        let bx = px + pw - PAD * s - bw;
        let badge_fill = if self.pred.enabled { col(vt::ANSI16[2], 0.18) } else { col(vt::FG, 0.08) };
        insts.push(rrect(bx, hy - 2.0 * s, bw, ch + 4.0 * s, 6.0 * s, badge_fill));
        text(atlas, &mut glyphs, bx + 8.0 * s, hy, &badge, col(if self.pred.enabled { vt::ANSI16[2] } else { MUTE }, 1.0));

        // cursor target
        let target = if self.grid.cursor_visible { self.pred.cursor(&self.grid) } else { None };
        let mut cursor_cell = None;
        let mut animating = false;
        if let Some((cx, cy)) = target {
            let tx = gx + cx as f32 * cw;
            let ty = gy + cy as f32 * ch;
            let lead = match (self.cursor_lead, self.o.smooth_cursor) {
                (Some((lx, ly)), true) => {
                    let k = 1.0 - (-dt_ms / TAU_MS).exp();
                    let (nx, ny) = (lx + (tx - lx) * k, ly + (ty - ly) * k);
                    if (nx - tx).abs() < 0.5 && (ny - ty).abs() < 0.5 { (tx, ty) } else { (nx, ny) }
                }
                _ => (tx, ty),
            };
            animating = lead != (tx, ty);
            self.cursor_lead = Some(lead);
            let cc = col(vt::CURSOR, 1.0);
            if self.focused {
                insts.push(solid(lead.0, lead.1, cw, ch, cc));
                if !animating {
                    cursor_cell = Some((cx, cy));
                }
            } else {
                let t = 1.0 * s.max(1.0);
                over.push(solid(lead.0, lead.1, cw, t, cc));
                over.push(solid(lead.0, lead.1 + ch - t, cw, t, cc));
                over.push(solid(lead.0, lead.1, t, ch, cc));
                over.push(solid(lead.0 + cw - t, lead.1, t, ch, cc));
            }
        }
        // cells
        let (cols, rows) = (self.grid.cols, self.grid.rows);
        let ul = (s * 1.0).max(1.0);
        for y in 0..rows {
            for x in 0..cols {
                let cell = &self.grid.cells[y as usize * cols as usize + x as usize];
                let (x0, y0) = (gx + x as f32 * cw, gy + y as f32 * ch);
                let ov = self.pred.overlay(x, y);
                if let Some(bg) = cell.bg
                    && ov.is_none()
                {
                    // bg quads go before the cursor so the cursor shows over them
                    insts.insert(insts.len().saturating_sub(if target.is_some() && self.focused { 1 } else { 0 }), solid(x0, y0, cw, ch, col(bg, 1.0)));
                }
                let (t, fg, under) = match ov {
                    Some(PredKind::Char(t)) => (t.as_str(), vt::FG, true),
                    Some(PredKind::Erase) => ("", vt::FG, false),
                    None => (cell.text.as_str(), cell.fg, cell.underline),
                };
                let fg = if cursor_cell == Some((x, y)) { CURSOR_TEXT } else { fg };
                if let Some(c0) = t.chars().next()
                    && c0 != ' '
                    && let Some(g) = atlas.get(c0)
                {
                    glyphs.push(Inst {
                        rect: [x0 + g.off[0], y0 + g.off[1], g.size[0], g.size[1]],
                        uv: g.uv,
                        color: col(fg, 1.0),
                        extra: [1.0, 0.0, 0.0, 0.0],
                    });
                }
                if under {
                    let uc = if ov.is_some() { col(vt::ANSI16[3], 1.0) } else { col(fg, 1.0) };
                    over.push(solid(x0, y0 + ch - 2.0 * ul, cw, ul, uc));
                }
            }
        }
        insts.extend(glyphs);
        insts.extend(over);
        self.insts = insts;
        animating
    }

    fn render(&mut self) {
        if self.gpu.is_none() || self.atlas.is_none() {
            return;
        }
        let t0 = Instant::now();
        let dt = t0.duration_since(self.last_frame).as_secs_f32() * 1000.0;
        self.last_frame = t0;
        let animating = self.build(dt.min(100.0));
        let insts = std::mem::take(&mut self.insts);
        let presented = self.gpu.as_mut().unwrap().draw(self.atlas.as_mut().unwrap(), &insts);
        self.insts = insts;
        let t1 = Instant::now();
        if !presented {
            self.redraw();
            return;
        }
        self.frame_ms.push((t1 - t0).as_secs_f64() * 1000.0);
        // latency probes: first presented frame that shows the glyph
        let mut done = Vec::new();
        for (i, pr) in self.probes.iter().enumerate() {
            if pr.done.is_none() && self.shown(pr.x, pr.y) == pr.ch {
                done.push((i, (t1 - pr.t).as_secs_f64() * 1000.0));
            }
        }
        for (i, ms) in done {
            self.probes[i].done = Some(ms);
        }
        if self.first_snapshot && !self.attach_reported {
            self.attach_reported = true;
            println!("attach_ms={:.1}", (t1 - self.attach_t0).as_secs_f64() * 1000.0);
        }
        if animating {
            self.redraw();
        }
    }

    fn tick(&mut self, el: &ActiveEventLoop) {
        let (mut next, exit) = self.tick_common();
        if exit {
            el.exit();
            return;
        }
        if self.o.bench.is_some() {
            match self.bench_step() {
                Some(t) => next = Some(next.map_or(t, |n: Instant| n.min(t))),
                None => {
                    el.exit();
                    return;
                }
            }
        }
        el.set_control_flow(match next {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }

    /// Network, --type and --test-dump. Returns (next wake time, exit now).
    fn tick_common(&mut self) -> (Option<Instant>, bool) {
        self.pump_net();
        let now = Instant::now();
        let mut next: Option<Instant> = self.net.as_ref().and_then(|n| n.next_due());
        let mut want = |t: Instant| next = Some(next.map_or(t, |n: Instant| n.min(t)));
        // --type
        if self.first_snapshot && !self.type_queue.is_empty() {
            let at = *self.type_at.get_or_insert(now + Duration::from_millis(400));
            if now >= at {
                if let Some(k) = self.type_queue.pop_front() {
                    self.handle_key(k);
                }
                self.type_at = Some(now + Duration::from_millis(15));
            }
            want(self.type_at.unwrap());
        }
        // --test-dump: when output has been quiet for a while, write the screen and exit
        if let Some(path) = self.o.test_dump.clone()
            && self.first_snapshot
            && self.type_queue.is_empty()
            && self.attach_reported
        {
            let quiet = now.duration_since(self.last_output);
            if quiet >= Duration::from_millis(1500) {
                let s = format!("seq {}\n{}", self.seq, vt::dump(&self.grid));
                std::fs::write(&path, s).unwrap();
                return (None, true);
            }
            want(self.last_output + Duration::from_millis(1500));
        }
        (next, false)
    }

    /// No window: same network, terminal and prediction code, used by tests
    /// when no display is available.
    fn run_headless(&mut self) {
        if self.o.offscreen {
            let gpu = Gpu::new(None, self.o.size, true);
            let mut atlas = Atlas::new(1.0);
            for c in 32u8..127 {
                atlas.get(c as char);
            }
            self.gpu = Some(gpu);
            self.atlas = Some(atlas);
            self.fit_size();
        }
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        self.attach_t0 = Instant::now();
        self.net = Some(Net::start(self.o.state_dir.clone(), self.o.delay_ms, self.size_req.clone(), self.resume.clone(), wake));
        loop {
            let (_, mut exit) = self.tick_common();
            if self.o.bench.is_some() && !exit && self.bench_step().is_none() {
                exit = true;
            }
            if self.gpu.is_some() && (self.needs_redraw.get() || exit) {
                self.needs_redraw.set(false);
                self.render();
            }
            if exit || self.exited {
                if let (Some(p), Some(g)) = (&self.o.screenshot, &self.gpu) {
                    g.screenshot(p);
                }
                return;
            }
            if self.gpu.is_none() && self.first_snapshot && !self.attach_reported {
                self.attach_reported = true;
                println!("attach_ms={:.1} (headless: snapshot decoded and read)", self.attach_t0.elapsed().as_secs_f64() * 1000.0);
            }
            // short sleep so latency probes stay accurate (~0.2 ms granularity)
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    /// Returns the next time the bench wants to run, or None when finished.
    fn bench_step(&mut self) -> Option<Instant> {
        let now = Instant::now();
        if !self.first_snapshot || !self.attach_reported {
            return Some(now + Duration::from_millis(20));
        }
        if self.bench.is_none() {
            let mut configs = Vec::new();
            for &d in &self.o.bench_delays {
                configs.push((false, d));
                configs.push((true, d));
            }
            let n = configs.len();
            self.bench = Some(Bench {
                out: self.o.bench.clone().unwrap(),
                configs,
                ci: 0,
                burst: 0,
                phase: BPhase::Settle(now + Duration::from_millis(800)),
                samples: vec![vec![]; n],
                misses: vec![0; n],
                rollbacks: vec![0; n],
            });
            let (on, d) = self.bench.as_ref().unwrap().configs[0];
            self.pred.set_enabled(on);
            self.net.as_ref().unwrap().delay_ms.store(d, Ordering::Relaxed);
        }
        let nkeys = self.o.bench_keys;
        let b = self.bench.as_mut().unwrap();
        match b.phase {
            BPhase::Settle(t) => {
                if now < t || self.pred.blocked() || !self.pred.preds.is_empty() {
                    return Some(t.max(now + Duration::from_millis(10)));
                }
                let base = self.grid.cursor.unwrap_or((0, 0));
                b.phase = BPhase::Typing { i: 0, next: now, base };
                self.pred.stats = Default::default();
                Some(now)
            }
            BPhase::Typing { i, next, base } => {
                if now < next {
                    return Some(next);
                }
                if i >= nkeys {
                    let (_, d) = b.configs[b.ci];
                    b.phase = BPhase::Drain(now + Duration::from_millis(1500 + 2 * d));
                    return Some(now);
                }
                let letters = b"abcdefghijklmnopqrstuvwxyz";
                let c = letters[i % 26] as char;
                let code = [
                    KeyCode::KeyA, KeyCode::KeyB, KeyCode::KeyC, KeyCode::KeyD, KeyCode::KeyE, KeyCode::KeyF, KeyCode::KeyG,
                    KeyCode::KeyH, KeyCode::KeyI, KeyCode::KeyJ, KeyCode::KeyK, KeyCode::KeyL, KeyCode::KeyM, KeyCode::KeyN,
                    KeyCode::KeyO, KeyCode::KeyP, KeyCode::KeyQ, KeyCode::KeyR, KeyCode::KeyS, KeyCode::KeyT, KeyCode::KeyU,
                    KeyCode::KeyV, KeyCode::KeyW, KeyCode::KeyX, KeyCode::KeyY, KeyCode::KeyZ,
                ][i % 26];
                let probe = Probe { t: Instant::now(), x: base.0 + i as u16, y: base.1, ch: c.to_string(), done: None };
                b.phase = BPhase::Typing { i: i + 1, next: next + Duration::from_millis(BENCH_INTERVAL_MS), base };
                self.probes.push(probe);
                // same path as a real key press
                self.handle_key(KeyInput { code, text: Some(c.to_string()), mods: ModifiersState::empty() });
                Some(now + Duration::from_millis(BENCH_INTERVAL_MS))
            }
            BPhase::Drain(t) => {
                let all = self.probes.iter().all(|p| p.done.is_some());
                if now < t && !all {
                    return Some(t.min(now + Duration::from_millis(10)));
                }
                let ci = b.ci;
                for p in self.probes.drain(..) {
                    match p.done {
                        Some(ms) => b.samples[ci].push(ms),
                        None => b.misses[ci] += 1,
                    }
                }
                b.rollbacks[ci] += self.pred.stats.rollbacks;
                b.burst += 1;
                if b.burst >= BENCH_BURSTS {
                    b.burst = 0;
                    b.ci += 1;
                }
                let finished = b.ci >= b.configs.len();
                let next_cfg = if finished { None } else { Some(b.configs[b.ci]) };
                let settle = now + Duration::from_millis(500 + 2 * next_cfg.map(|c| c.1).unwrap_or(0));
                b.phase = BPhase::Settle(settle);
                // clear the line (Ctrl-U) so the next burst starts at the prompt
                self.handle_key(KeyInput { code: KeyCode::KeyU, text: None, mods: ModifiersState::CONTROL });
                if let Some((on, d)) = next_cfg {
                    self.pred.set_enabled(on);
                    self.net.as_ref().unwrap().delay_ms.store(d, Ordering::Relaxed);
                    Some(now)
                } else {
                    self.write_bench();
                    None
                }
            }
        }
    }

    fn write_bench(&self) {
        let b = self.bench.as_ref().unwrap();
        let g = self.gpu.as_ref().unwrap();
        let mut rows = Vec::new();
        println!("keystroke -> presented frame showing the glyph (ms)");
        println!("{:>6} {:>5} {:>4} {:>7} {:>7} {:>7} {:>7} {:>5} {:>9}", "echo", "delay", "n", "p50", "p95", "max", "mean", "miss", "rollbacks");
        for (i, (on, d)) in b.configs.iter().enumerate() {
            let s = &b.samples[i];
            let mean = if s.is_empty() { f64::NAN } else { s.iter().sum::<f64>() / s.len() as f64 };
            let max = s.iter().cloned().fold(f64::NAN, f64::max);
            println!(
                "{:>6} {:>5} {:>4} {:>7.2} {:>7.2} {:>7.2} {:>7.2} {:>5} {:>9}",
                if *on { "on" } else { "off" },
                d,
                s.len(),
                pct(s, 0.5),
                pct(s, 0.95),
                max,
                mean,
                b.misses[i],
                b.rollbacks[i]
            );
            rows.push(format!(
                "{{\"echo\":{},\"delay_ms\":{},\"n\":{},\"p50\":{:.3},\"p95\":{:.3},\"max\":{:.3},\"mean\":{:.3},\"missed\":{},\"rollbacks\":{}}}",
                on, d, s.len(), pct(s, 0.5), pct(s, 0.95), max, mean, b.misses[i], b.rollbacks[i]
            ));
        }
        let f = &self.frame_ms;
        let json = format!(
            "{{\"platform\":\"{}\",\"adapter\":{:?},\"present_mode\":\"{:?}\",\"surface\":\"{:?}\",\"keys_per_burst\":{},\"bursts\":{},\"interval_ms\":{},\"frame_ms\":{{\"p50\":{:.3},\"p99\":{:.3},\"n\":{}}},\"latency\":[{}]}}\n",
            format!("{}{}", if cfg!(windows) { "windows-arm64" } else { "linux-wsl" }, if g.surface.is_none() { "-offscreen" } else { "-window" }),
            g.adapter,
            g.config.present_mode,
            g.config.format,
            self.o.bench_keys,
            BENCH_BURSTS,
            BENCH_INTERVAL_MS,
            pct(f, 0.5),
            pct(f, 0.99),
            f.len(),
            rows.join(",")
        );
        println!("frame_ms p50 {:.2} p99 {:.2} (CPU build + submit + present return)", pct(f, 0.5), pct(f, 0.99));
        std::fs::write(&b.out, json).unwrap();
    }
}

impl ApplicationHandler<UserEv> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Turing terminal (spike)")
            .with_inner_size(winit::dpi::LogicalSize::new(self.o.size.0, self.o.size.1));
        dbg_step("create window");
        let window = Arc::new(el.create_window(attrs).expect("window"));
        dbg_step("window created");
        let sz = window.inner_size();
        let gpu = Gpu::new(Some((window.clone(), el.owned_display_handle())), (sz.width, sz.height), self.o.vsync);
        self.scale = window.scale_factor() as f32;
        let atlas = Atlas::new(self.scale);
        // warm the atlas with ASCII so typing never rasterizes on the hot path
        let mut atlas = atlas;
        for c in 32u8..127 {
            atlas.get(c as char);
        }
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.atlas = Some(atlas);
        self.fit_size();
        let proxy = self.proxy.clone().unwrap();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = proxy.send_event(UserEv::Wake);
        });
        self.attach_t0 = Instant::now();
        self.net = Some(Net::start(self.o.state_dir.clone(), self.o.delay_ms, self.size_req.clone(), self.resume.clone(), wake));
        self.redraw();
    }

    fn user_event(&mut self, el: &ActiveEventLoop, _e: UserEv) {
        self.tick(el);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.tick(el);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(sz) => {
                if let Some(g) = self.gpu.as_mut() {
                    g.resize(sz.width, sz.height);
                    self.fit_size();
                    self.redraw();
                }
            }
            WindowEvent::Focused(f) => {
                self.focused = f;
                self.redraw();
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => {
                if event.state != ElementState::Pressed || self.o.bench.is_some() {
                    return;
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    let text = event.text.as_ref().map(|t| t.to_string());
                    self.handle_key(KeyInput { code, text, mods: self.mods });
                }
            }
            WindowEvent::RedrawRequested => {
                self.needs_redraw.set(false);
                self.pump_net();
                self.render();
            }
            _ => {}
        }
    }
}

/// Exit without running library teardown: on Windows the GPU driver's DLL
/// detach can hang after the bench, so terminate the process directly.
fn hard_exit() -> ! {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    #[cfg(windows)]
    unsafe {
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn TerminateProcess(h: isize, code: u32) -> i32;
        }
        TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}

fn dbg_step(s: &str) {
    if std::env::var_os("TERMPANE_DEBUG").is_some() {
        eprintln!("termpane: {s}");
    }
}

fn main() {
    dbg_step("main");
    let o = parse_opts();
    let headless = std::env::args().any(|a| a == "--headless" || a == "--offscreen");
    let el = if headless { None } else { Some(EventLoop::<UserEv>::with_user_event().build().expect("event loop")) };
    let mut type_queue = VecDeque::new();
    if let Some(s) = &o.type_str {
        for c in s.chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                ' ' => KeyCode::Space,
                '0'..='9' => [
                    KeyCode::Digit0, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4,
                    KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
                ][c as usize - '0' as usize],
                _ => KeyCode::KeyA, // text drives the bytes for other printables
            };
            let text = if c == '\n' { None } else { Some(c.to_string()) };
            type_queue.push_back(KeyInput { code, text, mods: ModifiersState::empty() });
        }
    }
    let echo = o.echo;
    let mut app = App {
        proxy: el.as_ref().map(|e| e.create_proxy()),
        window: None,
        gpu: None,
        atlas: None,
        net: None,
        term: None,
        reader: vt::Reader::new(),
        grid: GridView::default(),
        seq: 0,
        resume: Arc::new(Mutex::new(None)),
        size_req: Arc::new(Mutex::new((100, 30))),
        input_seq: 0,
        pred: Predictor::new(echo),
        encoder: key::Encoder::new().unwrap(),
        kev: key::Event::new().unwrap(),
        mods: ModifiersState::empty(),
        focused: true,
        connected: false,
        exited: false,
        cursor_lead: None,
        last_frame: Instant::now(),
        insts: Vec::new(),
        frame_ms: Vec::new(),
        probes: Vec::new(),
        type_queue,
        type_at: None,
        attach_t0: Instant::now(),
        attach_reported: false,
        first_snapshot: false,
        last_output: Instant::now(),
        bench: None,
        scale: 1.0,
        needs_redraw: std::cell::Cell::new(true),
        o,
    };
    match el {
        None => {
            app.run_headless();
            // don't wait for the network threads or GPU teardown
            hard_exit();
        }
        Some(el) => {
            dbg_step("run_app");
            el.run_app(&mut app).expect("run");
            hard_exit();
        }
    }
}
