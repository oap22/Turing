//! The immediate-mode draw list. Widgets push SDF shapes, triangles, text and sprites into
//! layers; the renderer turns each layer into a few batched draw calls.

use super::text::{TStyle, TextCache};
use bytemuck::{Pod, Zeroable};

pub type Rgba = [f32; 4];

pub const fn hex(v: u32) -> Rgba {
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0]
}
pub const fn alpha(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn r(&self) -> f32 { self.x + self.w }
    pub fn b(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w * 0.5 }
    pub fn cy(&self) -> f32 { self.y + self.h * 0.5 }
    pub fn contains(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x && p[0] < self.r() && p[1] >= self.y && p[1] < self.b()
    }
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    pub fn pad(&self, l: f32, t: f32, r: f32, b: f32) -> Rect {
        Rect::new(self.x + l, self.y + t, (self.w - l - r).max(0.0), (self.h - t - b).max(0.0))
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.r().min(o.r());
        let b = self.b().min(o.b());
        Rect::new(x, y, (r - x).max(0.0), (b - y).max(0.0))
    }
    pub fn translate(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
}

pub const K_RRECT: f32 = 0.0;
pub const K_ARC: f32 = 1.0;
pub const K_SEG: f32 = 2.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct ShapeInst {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub color: [f32; 4],
    pub bcolor: [f32; 4],
    /// radius, border width (or line width), blur, kind
    pub params: [f32; 4],
    /// arc: start, sweep, mid radius, thickness / segment: a.xy, b.xy (relative to center)
    pub extra: [f32; 4],
    /// rotation (rad), scale, -, -
    pub xform: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct MeshVert {
    pub pos: [f32; 2],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct SpriteInst {
    pub center: [f32; 2],
    pub half: [f32; 2],
    /// rotation, scale, alpha, -
    pub xform: [f32; 4],
    /// uv extent (w/texW, h/texH)
    pub uv: [f32; 2],
    pub _pad: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Shapes { start: u32, end: u32, clip: Option<Rect> },
    Mesh { start: u32, end: u32, clip: Option<Rect> },
    Sprite { sprite: usize, inst: SpriteInst },
}

#[derive(Clone, Copy, Debug)]
pub struct TextItem {
    pub entry: usize,
    pub x: f32,
    pub y: f32,
    pub color: Rgba,
    pub clip: Option<Rect>,
}

#[derive(Default)]
pub struct LayerData {
    pub cmds: Vec<Cmd>,
    pub texts: Vec<TextItem>,
}

pub struct SpriteReq {
    pub w: f32,
    pub h: f32,
    pub layer: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub const MAIN_LAYERS: usize = 4;

pub struct Painter {
    pub shapes: Vec<ShapeInst>,
    pub mesh: Vec<MeshVert>,
    pub layers: Vec<LayerData>,
    pub sprites: Vec<SpriteReq>,
    pub text: TextCache,
    pub cur: usize,
    pub clip: Option<Rect>,
    pub opacity: f32,
    pub origin: [f32; 2],
    saved: Vec<(usize, Option<Rect>, f32, [f32; 2])>,
}

impl Painter {
    pub fn new() -> Self {
        Painter {
            shapes: Vec::with_capacity(8192),
            mesh: Vec::with_capacity(8192),
            layers: (0..MAIN_LAYERS).map(|_| LayerData::default()).collect(),
            sprites: Vec::new(),
            text: TextCache::new(),
            cur: 0,
            clip: None,
            opacity: 1.0,
            origin: [0.0, 0.0],
            saved: Vec::new(),
        }
    }

    pub fn begin_frame(&mut self) {
        self.shapes.clear();
        self.mesh.clear();
        self.layers.truncate(MAIN_LAYERS);
        for l in &mut self.layers {
            l.cmds.clear();
            l.texts.clear();
        }
        self.sprites.clear();
        self.cur = 0;
        self.clip = None;
        self.opacity = 1.0;
        self.origin = [0.0, 0.0];
    }

    pub fn layer(&mut self, l: usize) {
        self.cur = l;
    }
    pub fn save(&mut self) {
        self.saved.push((self.cur, self.clip, self.opacity, self.origin));
    }
    pub fn restore(&mut self) {
        let (c, cl, o, org) = self.saved.pop().unwrap();
        self.cur = c;
        self.clip = cl;
        self.opacity = o;
        self.origin = org;
    }
    /// Intersect the clip with `r` (in current coordinates).
    pub fn clip_to(&mut self, r: Rect) {
        let r = r.translate(self.origin[0], self.origin[1]);
        self.clip = Some(match self.clip {
            Some(c) => c.intersect(&r),
            None => r,
        });
    }

    /// Start recording into an offscreen sprite of size w x h (logical px). Returns sprite id.
    pub fn begin_sprite(&mut self, w: f32, h: f32) -> usize {
        self.save();
        self.layers.push(LayerData::default());
        let layer = self.layers.len() - 1;
        self.sprites.push(SpriteReq { w, h, layer });
        self.cur = layer;
        self.clip = None;
        self.opacity = 1.0;
        self.origin = [0.0, 0.0];
        self.sprites.len() - 1
    }
    pub fn end_sprite(&mut self) {
        self.restore();
    }
    /// Composite a sprite: centre (cx,cy), rotation, scale, alpha.
    pub fn draw_sprite(&mut self, id: usize, cx: f32, cy: f32, rot: f32, scale: f32, a: f32) {
        self.draw_sprite_blur(id, cx, cy, rot, scale, a, 0.0)
    }
    /// Composite a sprite with a gaussian blur of radius `blur` logical px (CSS filter: blur()).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_sprite_blur(&mut self, id: usize, cx: f32, cy: f32, rot: f32, scale: f32, a: f32, blur: f32) {
        let s = &self.sprites[id];
        let inst = SpriteInst {
            center: [cx + self.origin[0], cy + self.origin[1]],
            half: [s.w * 0.5, s.h * 0.5],
            xform: [rot, scale, a * self.opacity, blur],
            uv: [0.0, 0.0], // filled by the renderer (depends on texture size)
            _pad: [0.0; 2],
        };
        self.layers[self.cur].cmds.push(Cmd::Sprite { sprite: id, inst });
    }

    fn push_shape(&mut self, mut s: ShapeInst) {
        s.center[0] += self.origin[0];
        s.center[1] += self.origin[1];
        s.color[3] *= self.opacity;
        s.bcolor[3] *= self.opacity;
        let i = self.shapes.len() as u32;
        self.shapes.push(s);
        let clip = self.clip;
        let cmds = &mut self.layers[self.cur].cmds;
        if let Some(Cmd::Shapes { end, clip: c, .. }) = cmds.last_mut() {
            if *end == i && *c == clip {
                *end = i + 1;
                return;
            }
        }
        cmds.push(Cmd::Shapes { start: i, end: i + 1, clip });
    }

    pub fn rect(&mut self, r: Rect, radius: f32, color: Rgba) {
        if color[3] <= 0.0 { return; }
        self.push_shape(ShapeInst {
            center: [r.cx(), r.cy()],
            half: [r.w * 0.5, r.h * 0.5],
            color,
            bcolor: color,
            params: [radius, 0.0, 0.0, K_RRECT],
            extra: [0.0; 4],
            xform: [0.0, 1.0, 0.0, 0.0],
        });
    }
    /// Rounded rect filled with a linear gradient from `c0` to `c1` along `dir` (in units of
    /// the half size: [0, 1] is top to bottom, [0.5, 0.5] is top-left to bottom-right).
    pub fn rect_grad(&mut self, r: Rect, radius: f32, c0: Rgba, c1: Rgba, dir: [f32; 2]) {
        self.push_shape(ShapeInst {
            center: [r.cx(), r.cy()],
            half: [r.w * 0.5, r.h * 0.5],
            color: c0,
            bcolor: c1,
            params: [radius, 0.0, 0.0, K_RRECT],
            extra: [dir[0], dir[1], 0.0, 1.0],
            xform: [0.0, 1.0, 0.0, 0.0],
        });
    }
    /// Filled rounded rect with an inner border (like CSS inset 0 0 0 Npx).
    pub fn rect_border(&mut self, r: Rect, radius: f32, fill: Rgba, bw: f32, bcolor: Rgba) {
        self.push_shape(ShapeInst {
            center: [r.cx(), r.cy()],
            half: [r.w * 0.5, r.h * 0.5],
            color: fill,
            bcolor,
            params: [radius, bw, 0.0, K_RRECT],
            extra: [0.0; 4],
            xform: [0.0, 1.0, 0.0, 0.0],
        });
    }
    /// Soft shadow (CSS box-shadow 0 dy blur rgba).
    pub fn shadow(&mut self, r: Rect, radius: f32, dy: f32, blur: f32, color: Rgba) {
        if color[3] <= 0.0 { return; }
        self.push_shape(ShapeInst {
            center: [r.cx(), r.cy() + dy],
            half: [r.w * 0.5, r.h * 0.5],
            color,
            bcolor: color,
            params: [radius, 0.0, blur.max(0.5), K_RRECT],
            extra: [0.0; 4],
            xform: [0.0, 1.0, 0.0, 0.0],
        });
    }
    pub fn circle(&mut self, cx: f32, cy: f32, rad: f32, color: Rgba) {
        self.rect(Rect::new(cx - rad, cy - rad, rad * 2.0, rad * 2.0), rad, color);
    }
    /// Arc with round caps. Angles in radians, 0 = 12 o'clock, clockwise.
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, thick: f32, start: f32, sweep: f32, color: Rgba) {
        if color[3] <= 0.0 { return; }
        let h = r + thick * 0.5;
        self.push_shape(ShapeInst {
            center: [cx, cy],
            half: [h, h],
            color,
            bcolor: color,
            params: [0.0, thick, 0.0, K_ARC],
            extra: [start, sweep, r, thick],
            xform: [0.0, 1.0, 0.0, 0.0],
        });
    }
    /// Anti-aliased line segment with round caps.
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], w: f32, color: Rgba) {
        if color[3] <= 0.0 { return; }
        let cx = (a[0] + b[0]) * 0.5;
        let cy = (a[1] + b[1]) * 0.5;
        let hw = (a[0] - b[0]).abs() * 0.5 + w;
        let hh = (a[1] - b[1]).abs() * 0.5 + w;
        self.push_shape(ShapeInst {
            center: [cx, cy],
            half: [hw, hh],
            color,
            bcolor: color,
            params: [0.0, w, 0.0, K_SEG],
            extra: [a[0] - cx, a[1] - cy, b[0] - cx, b[1] - cy],
            xform: [0.0, 1.0, 0.0, 0.0],
        });
    }
    pub fn polyline(&mut self, pts: &[[f32; 2]], w: f32, color: Rgba) {
        for p in pts.windows(2) {
            self.line(p[0], p[1], w, color);
        }
    }
    /// Horizontal/vertical hairline snapped to the pixel grid.
    pub fn hline(&mut self, x0: f32, x1: f32, y: f32, color: Rgba) {
        self.rect(Rect::new(x0, y.floor(), x1 - x0, 1.0), 0.0, color);
    }
    pub fn vline(&mut self, x: f32, y0: f32, y1: f32, color: Rgba) {
        self.rect(Rect::new(x.floor(), y0, 1.0, y1 - y0), 0.0, color);
    }

    pub fn tri(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], ca: Rgba, cb: Rgba, cc: Rgba) {
        let o = self.origin;
        let op = self.opacity;
        let v = |p: [f32; 2], c: Rgba| MeshVert { pos: [p[0] + o[0], p[1] + o[1]], color: [c[0], c[1], c[2], c[3] * op] };
        let i = self.mesh.len() as u32;
        self.mesh.push(v(a, ca));
        self.mesh.push(v(b, cb));
        self.mesh.push(v(c, cc));
        let clip = self.clip;
        let cmds = &mut self.layers[self.cur].cmds;
        if let Some(Cmd::Mesh { end, clip: cl, .. }) = cmds.last_mut() {
            if *end == i && *cl == clip {
                *end = i + 3;
                return;
            }
        }
        cmds.push(Cmd::Mesh { start: i, end: i + 3, clip });
    }
    /// Area under a polyline down to `base_y`, fading from `top` to `bottom` colour.
    pub fn area(&mut self, pts: &[[f32; 2]], base_y: f32, top: Rgba, bottom: Rgba) {
        for p in pts.windows(2) {
            let (a, b) = (p[0], p[1]);
            self.tri(a, b, [b[0], base_y], top, top, bottom);
            self.tri(a, [b[0], base_y], [a[0], base_y], top, bottom, bottom);
        }
    }

    // ---- text ----
    pub fn measure(&mut self, s: &str, st: &TStyle) -> [f32; 2] {
        let i = self.text.get(s, st, None, 1);
        self.text.size(i)
    }
    fn push_text(&mut self, entry: usize, x: f32, y: f32, color: Rgba) {
        if color[3] <= 0.0 { return; }
        let c = [color[0], color[1], color[2], color[3] * self.opacity];
        let clip = self.clip;
        self.layers[self.cur].texts.push(TextItem { entry, x: x + self.origin[0], y: y + self.origin[1], color: c, clip });
    }
    /// Single line of text; (x, y) is the top-left of the line box (or right edge for Align::Right).
    pub fn text(&mut self, x: f32, y: f32, s: &str, st: &TStyle, color: Rgba, align: Align) -> [f32; 2] {
        let i = self.text.get(s, st, None, 1);
        let sz = self.text.size(i);
        let x = match align {
            Align::Left => x,
            Align::Center => x - sz[0] * 0.5,
            Align::Right => x - sz[0],
        };
        self.push_text(i, x, y, color);
        sz
    }
    /// Text centred vertically on `cy`.
    pub fn text_mid(&mut self, x: f32, cy: f32, s: &str, st: &TStyle, color: Rgba, align: Align) -> [f32; 2] {
        self.text(x, cy - st.line_h * 0.5, s, st, color, align)
    }
    /// Wrapped / ellipsized text in a box of width `w`, at most `lines` lines.
    pub fn text_box(&mut self, x: f32, y: f32, w: f32, lines: u8, s: &str, st: &TStyle, color: Rgba) -> [f32; 2] {
        let i = self.text.get(s, st, Some(w), lines);
        let sz = self.text.size(i);
        self.push_text(i, x, y, color);
        sz
    }
    pub fn measure_box(&mut self, w: f32, lines: u8, s: &str, st: &TStyle) -> [f32; 2] {
        let i = self.text.get(s, st, Some(w), lines);
        self.text.size(i)
    }
}
