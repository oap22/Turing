//! wgpu renderer for the Painter's draw list.

use super::paint::{Cmd, LayerData, MeshVert, Painter, Rect, Rgba, ShapeInst, SpriteInst, MAIN_LAYERS};
use glyphon::{Cache, Color, ColorMode, Resolution, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport};


struct Target {
    ubuf: wgpu::Buffer,
    bg: wgpu::BindGroup,
    viewport: Viewport,
}

struct SpriteTex {
    _tex: wgpu::Texture,
    view: wgpu::TextureView,
    tbg: wgpu::BindGroup,
    pw: u32,
    ph: u32,
    target: Target,
}

pub struct Renderer {
    pub format: wgpu::TextureFormat,
    srgb: bool,
    shape_pl: wgpu::RenderPipeline,
    mesh_pl: wgpu::RenderPipeline,
    sprite_pl: wgpu::RenderPipeline,
    ulayout: wgpu::BindGroupLayout,
    tlayout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    shape_buf: wgpu::Buffer,
    mesh_buf: wgpu::Buffer,
    sprite_buf: wgpu::Buffer,
    main: Target,
    sprites: Vec<SpriteTex>,
    gcache: Cache,
    atlas: TextAtlas,
    swash: SwashCache,
    text_rs: Vec<TextRenderer>,
    pub draw_calls: u32,
}

fn make_target(device: &wgpu::Device, ulayout: &wgpu::BindGroupLayout, gcache: &Cache) -> Target {
    let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("uniforms"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: ulayout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
    });
    Target { ubuf, bg, viewport: Viewport::new(device, gcache) }
}

fn grow_buffer(device: &wgpu::Device, buf: &mut wgpu::Buffer, need: u64, usage: wgpu::BufferUsages) {
    if buf.size() < need {
        let size = need.next_power_of_two().max(4096);
        *buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    }
}

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let srgb = format.is_srgb();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });
        let ulayout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("uniform layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let tlayout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pl1 = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&ulayout)],
            ..Default::default()
        });
        let pl2 = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&ulayout), Some(&tlayout)],
            ..Default::default()
        });
        let shape_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4];
        let mesh_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let sprite_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x2];
        let mk = |label: &str, layout: &wgpu::PipelineLayout, vs: &str, fs: &str, vb: wgpu::VertexBufferLayout, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers: &[Some(vb)],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                cache: None,
                multiview_mask: None,
            })
        };
        let shape_pl = mk(
            "shapes",
            &pl1,
            "vs_shape",
            "fs_shape",
            wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<ShapeInst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &shape_attrs },
            wgpu::BlendState::ALPHA_BLENDING,
        );
        let mesh_pl = mk(
            "mesh",
            &pl1,
            "vs_mesh",
            "fs_mesh",
            wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<MeshVert>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &mesh_attrs },
            wgpu::BlendState::ALPHA_BLENDING,
        );
        let sprite_pl = mk(
            "sprites",
            &pl2,
            "vs_sprite",
            "fs_sprite",
            wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<SpriteInst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &sprite_attrs },
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sprite sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let vb = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST;
        let mkbuf = |size: u64| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: vb, mapped_at_creation: false });
        let gcache = Cache::new(device);
        let color_mode = if srgb { ColorMode::Accurate } else { ColorMode::Web };
        let atlas = TextAtlas::with_color_mode(device, queue, &gcache, format, color_mode);
        let main = make_target(device, &ulayout, &gcache);
        Renderer {
            format,
            srgb,
            shape_pl,
            mesh_pl,
            sprite_pl,
            ulayout,
            tlayout,
            sampler,
            shape_buf: mkbuf(1 << 16),
            mesh_buf: mkbuf(1 << 16),
            sprite_buf: mkbuf(4096),
            main,
            sprites: Vec::new(),
            gcache,
            atlas,
            swash: SwashCache::new(),
            text_rs: Vec::new(),
            draw_calls: 0,
        }
    }

    fn ensure_sprite(&mut self, device: &wgpu::Device, i: usize, pw: u32, ph: u32) {
        let ok = self.sprites.get(i).map(|s| s.pw >= pw && s.ph >= ph).unwrap_or(false);
        if ok {
            return;
        }
        let (pw, ph) = (((pw + 63) / 64) * 64, ((ph + 63) / 64) * 64);
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sprite"),
            size: wgpu::Extent3d { width: pw, height: ph, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let tbg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.tlayout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let target = make_target(device, &self.ulayout, &self.gcache);
        let s = SpriteTex { _tex: tex, view, tbg, pw, ph, target };
        if i < self.sprites.len() {
            self.sprites[i] = s;
        } else {
            self.sprites.push(s);
        }
    }

    /// Render the painter's frame into `view` (physical size pw x ph).
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        p: &mut Painter,
        view: &wgpu::TextureView,
        pw: u32,
        ph: u32,
        scale: f32,
        clear: Rgba,
    ) -> wgpu::CommandBuffer {
        self.draw_calls = 0;
        // 1. sprite textures
        for (i, s) in p.sprites.iter().enumerate() {
            let w = (s.w * scale).ceil().max(1.0) as u32;
            let h = (s.h * scale).ceil().max(1.0) as u32;
            self.ensure_sprite(device, i, w, h);
        }
        // 2. sprite composite instances
        let mut sprite_insts: Vec<SpriteInst> = Vec::new();
        let mut sprite_idx: Vec<Vec<u32>> = Vec::with_capacity(p.layers.len());
        for l in &p.layers {
            let mut v = Vec::new();
            for c in &l.cmds {
                if let Cmd::Sprite { sprite, inst } = c {
                    let mut inst = *inst;
                    let req = &p.sprites[*sprite];
                    let t = &self.sprites[*sprite];
                    inst.uv = [req.w * scale / t.pw as f32, req.h * scale / t.ph as f32];
                    v.push(sprite_insts.len() as u32);
                    sprite_insts.push(inst);
                }
            }
            sprite_idx.push(v);
        }
        // 3. uploads
        let vb = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST;
        let shape_bytes: &[u8] = bytemuck::cast_slice(&p.shapes);
        let mesh_bytes: &[u8] = bytemuck::cast_slice(&p.mesh);
        let sprite_bytes: &[u8] = bytemuck::cast_slice(&sprite_insts);
        grow_buffer(device, &mut self.shape_buf, shape_bytes.len() as u64, vb);
        grow_buffer(device, &mut self.mesh_buf, mesh_bytes.len() as u64, vb);
        grow_buffer(device, &mut self.sprite_buf, sprite_bytes.len() as u64, vb);
        if !shape_bytes.is_empty() { queue.write_buffer(&self.shape_buf, 0, shape_bytes); }
        if !mesh_bytes.is_empty() { queue.write_buffer(&self.mesh_buf, 0, mesh_bytes); }
        if !sprite_bytes.is_empty() { queue.write_buffer(&self.sprite_buf, 0, sprite_bytes); }
        let srgbf = if self.srgb { 1.0f32 } else { 0.0 };
        let u = [pw as f32 / scale, ph as f32 / scale, scale, srgbf];
        queue.write_buffer(&self.main.ubuf, 0, bytemuck::cast_slice(&u));
        self.main.viewport.update(queue, Resolution { width: pw, height: ph });
        for i in 0..p.sprites.len() {
            let t = &mut self.sprites[i];
            let u = [t.pw as f32 / scale, t.ph as f32 / scale, scale, srgbf];
            queue.write_buffer(&t.target.ubuf, 0, bytemuck::cast_slice(&u));
            t.target.viewport.update(queue, Resolution { width: t.pw, height: t.ph });
        }
        // 4. text prepare: one TextRenderer per (target, layer)
        let n_text = MAIN_LAYERS + p.sprites.len();
        while self.text_rs.len() < n_text {
            self.text_rs.push(TextRenderer::new(&mut self.atlas, device, wgpu::MultisampleState::default(), None));
        }
        {
            let tc = &mut p.text;
            let fs = &mut tc.fs;
            let entries = &tc.entries;
            for k in 0..n_text {
                let (layer, vp, tw, th) = if k < MAIN_LAYERS {
                    (k, &self.main.viewport, pw, ph)
                } else {
                    let si = k - MAIN_LAYERS;
                    (p.sprites[si].layer, &self.sprites[si].target.viewport, self.sprites[si].pw, self.sprites[si].ph)
                };
                let areas = p.layers[layer].texts.iter().map(|t| {
                    let e = entries[t.entry].as_ref().unwrap();
                    let bounds = match t.clip {
                        Some(c) => TextBounds {
                            left: (c.x * scale).floor() as i32,
                            top: (c.y * scale).floor() as i32,
                            right: (c.r() * scale).ceil() as i32,
                            bottom: (c.b() * scale).ceil() as i32,
                        },
                        None => TextBounds { left: 0, top: 0, right: tw as i32, bottom: th as i32 },
                    };
                    let c = t.color;
                    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    TextArea {
                        buffer: &e.buf,
                        left: (t.x * scale).round(),
                        top: (t.y * scale).round(),
                        scale,
                        bounds,
                        default_color: Color::rgba(q(c[0]), q(c[1]), q(c[2]), q(c[3])),
                        custom_glyphs: &[],
                    }
                });
                let _ = self.text_rs[k].prepare(device, queue, fs, &mut self.atlas, vp, areas, &mut self.swash);
            }
        }
        // 5. encode
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        for si in 0..p.sprites.len() {
            let t = &self.sprites[si];
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sprite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let layer = p.sprites[si].layer;
            self.draw_layer(&mut pass, &p.layers[layer], &sprite_idx[layer], &t.target, t.pw, t.ph, scale);
            // the last shape batch may have left a scissor set; text has its own bounds
            pass.set_scissor_rect(0, 0, t.pw, t.ph);
            let _ = self.text_rs[MAIN_LAYERS + si].render(&self.atlas, &t.target.viewport, &mut pass);
            self.draw_calls += 1;
        }
        {
            let lin = |v: f32| if self.srgb { v.powf(2.2) } else { v } as f64;
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: lin(clear[0]), g: lin(clear[1]), b: lin(clear[2]), a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for l in 0..MAIN_LAYERS {
                self.draw_layer(&mut pass, &p.layers[l], &sprite_idx[l], &self.main, pw, ph, scale);
                if !p.layers[l].texts.is_empty() {
                    pass.set_scissor_rect(0, 0, pw, ph);
                    let _ = self.text_rs[l].render(&self.atlas, &self.main.viewport, &mut pass);
                    self.draw_calls += 1;
                }
            }
        }
        enc.finish()
    }

    pub fn end_frame(&mut self) {
        self.atlas.trim();
    }

    fn draw_layer(&self, pass: &mut wgpu::RenderPass, l: &LayerData, sidx: &[u32], t: &Target, tw: u32, th: u32, scale: f32) {
        // note: draw_calls is counted approximately (not mutated here to keep &self)
        pass.set_bind_group(0, &t.bg, &[]);
        let mut si = 0;
        let scissor = |pass: &mut wgpu::RenderPass, clip: &Option<Rect>| -> bool {
            match clip {
                None => {
                    pass.set_scissor_rect(0, 0, tw, th);
                    true
                }
                Some(c) => {
                    let x0 = ((c.x * scale).floor().max(0.0) as u32).min(tw);
                    let y0 = ((c.y * scale).floor().max(0.0) as u32).min(th);
                    let x1 = ((c.r() * scale).ceil().max(0.0) as u32).min(tw);
                    let y1 = ((c.b() * scale).ceil().max(0.0) as u32).min(th);
                    if x1 <= x0 || y1 <= y0 {
                        return false;
                    }
                    pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                    true
                }
            }
        };
        for c in &l.cmds {
            match c {
                Cmd::Shapes { start, end, clip } => {
                    if !scissor(pass, clip) { continue; }
                    pass.set_pipeline(&self.shape_pl);
                    pass.set_vertex_buffer(0, self.shape_buf.slice(..));
                    pass.draw(0..6, *start..*end);
                }
                Cmd::Mesh { start, end, clip } => {
                    if !scissor(pass, clip) { continue; }
                    pass.set_pipeline(&self.mesh_pl);
                    pass.set_vertex_buffer(0, self.mesh_buf.slice(..));
                    pass.draw(*start..*end, 0..1);
                }
                Cmd::Sprite { sprite, .. } => {
                    let idx = sidx[si];
                    si += 1;
                    scissor(pass, &None);
                    pass.set_pipeline(&self.sprite_pl);
                    pass.set_bind_group(1, &self.sprites[*sprite].tbg, &[]);
                    pass.set_vertex_buffer(0, self.sprite_buf.slice(..));
                    pass.draw(0..6, idx..idx + 1);
                }
            }
        }
    }
}

