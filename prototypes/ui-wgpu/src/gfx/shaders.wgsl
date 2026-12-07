// All UI geometry: SDF rounded rects (fill, inner border, soft shadow), arcs, line segments,
// a plain triangle pipeline for area fills, and a textured-quad pipeline for sprites.

struct U {
    size: vec2<f32>,   // target size in logical px
    scale: f32,        // physical px per logical px
    srgb: f32,         // 1 if the target is an *Srgb format (we then linearise our sRGB colours)
};
@group(0) @binding(0) var<uniform> u: U;

fn to_target(c: vec4<f32>) -> vec4<f32> {
    if (u.srgb > 0.5) {
        return vec4<f32>(pow(c.rgb, vec3<f32>(2.2)), c.a);
    }
    return c;
}

fn ndc(p: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0, 0.0, 1.0);
}

const CORNERS = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));

struct ShapeIn {
    @location(0) center: vec2<f32>,
    @location(1) half: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) bcolor: vec4<f32>,
    @location(4) params: vec4<f32>,
    @location(5) extra: vec4<f32>,
    @location(6) xform: vec4<f32>,
};

struct ShapeOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) bcolor: vec4<f32>,
    @location(3) params: vec4<f32>,
    @location(4) extra: vec4<f32>,
    @location(5) half: vec2<f32>,
};

@vertex
fn vs_shape(@builtin(vertex_index) vi: u32, s: ShapeIn) -> ShapeOut {
    var corners = CORNERS;
    let c = corners[vi];
    let pad = s.params.z * 1.5 + 2.0;
    let local = c * (s.half + vec2<f32>(pad));
    let cs = cos(s.xform.x);
    let sn = sin(s.xform.x);
    let p = vec2<f32>(local.x * cs - local.y * sn, local.x * sn + local.y * cs) * s.xform.y + s.center;
    var o: ShapeOut;
    o.pos = ndc(p);
    o.local = local;
    o.color = s.color;
    o.bcolor = s.bcolor;
    o.params = s.params;
    o.extra = s.extra;
    o.half = s.half;
    return o;
}

fn sd_rrect(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_seg(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h);
}

fn cov(d: f32) -> f32 {
    return clamp(0.5 - d * u.scale, 0.0, 1.0);
}

const TAU: f32 = 6.28318530718;

@fragment
fn fs_shape(i: ShapeOut) -> @location(0) vec4<f32> {
    let kind = i.params.w;
    let p = i.local;
    if (kind < 0.5) {
        let r = min(i.params.x, min(i.half.x, i.half.y));
        let d = sd_rrect(p, i.half, r);
        let blur = i.params.z;
        if (blur > 0.0) {
            // soft shadow: approximates a gaussian with sigma = blur / 2
            let a = 1.0 - smoothstep(-blur, blur, d);
            return to_target(vec4<f32>(i.color.rgb, i.color.a * a * a * (3.0 - 2.0 * a) ));
        }
        let outer = cov(d);
        if (outer <= 0.0) { discard; }
        let bw = i.params.y;
        var col = i.color;
        if (i.extra.w > 0.5) {
            // linear gradient color -> bcolor along extra.xy (in half-size units)
            let g = clamp(dot(p / max(i.half, vec2<f32>(1.0, 1.0)), i.extra.xy) * 0.5 + 0.5, 0.0, 1.0);
            col = mix(i.color, i.bcolor, g);
        } else if (bw > 0.0) {
            let inner = cov(d + bw);
            col = mix(i.bcolor, i.color, inner);
        }
        return to_target(vec4<f32>(col.rgb, col.a * outer));
    } else if (kind < 1.5) {
        let start = i.extra.x;
        let sweep = i.extra.y;
        let rr = i.extra.z;
        let t = i.extra.w;
        var ang = atan2(p.x, -p.y);
        if (ang < 0.0) { ang = ang + TAU; }
        var rel = ang - start;
        rel = rel - floor(rel / TAU) * TAU;
        var d: f32;
        if (sweep >= TAU - 1e-4 || rel <= sweep) {
            d = abs(length(p) - rr) - t * 0.5;
        } else {
            let e0 = rr * vec2<f32>(sin(start), -cos(start));
            let e1 = rr * vec2<f32>(sin(start + sweep), -cos(start + sweep));
            d = min(length(p - e0), length(p - e1)) - t * 0.5;
        }
        let a = cov(d);
        if (a <= 0.0) { discard; }
        return to_target(vec4<f32>(i.color.rgb, i.color.a * a));
    } else {
        let d = sd_seg(p, i.extra.xy, i.extra.zw) - i.params.y * 0.5;
        // thin lines: keep perceived weight by limiting coverage instead of vanishing
        let a = cov(d);
        if (a <= 0.0) { discard; }
        return to_target(vec4<f32>(i.color.rgb, i.color.a * a));
    }
}

// ---- triangles (area fills) ----
struct MeshIn {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
};
struct MeshOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};
@vertex
fn vs_mesh(m: MeshIn) -> MeshOut {
    var o: MeshOut;
    o.pos = ndc(m.pos);
    o.color = m.color;
    return o;
}
@fragment
fn fs_mesh(i: MeshOut) -> @location(0) vec4<f32> {
    return to_target(i.color);
}

// ---- sprites (offscreen-rendered cards, composited with transform) ----
@group(1) @binding(0) var stex: texture_2d<f32>;
@group(1) @binding(1) var ssamp: sampler;

struct SpriteIn {
    @location(0) center: vec2<f32>,
    @location(1) half: vec2<f32>,
    @location(2) xform: vec4<f32>,
    @location(3) uv: vec2<f32>,
};
struct SpriteOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) blur: f32,
};
@vertex
fn vs_sprite(@builtin(vertex_index) vi: u32, s: SpriteIn) -> SpriteOut {
    var corners = CORNERS;
    let c = corners[vi];
    let local = c * s.half;
    let cs = cos(s.xform.x);
    let sn = sin(s.xform.x);
    let p = vec2<f32>(local.x * cs - local.y * sn, local.x * sn + local.y * cs) * s.xform.y + s.center;
    var o: SpriteOut;
    o.pos = ndc(p);
    o.uv = (c * 0.5 + vec2<f32>(0.5)) * s.uv;
    o.alpha = s.xform.z;
    o.blur = s.xform.w;
    return o;
}
@fragment
fn fs_sprite(i: SpriteOut) -> @location(0) vec4<f32> {
    // texture holds premultiplied colour
    if (i.blur < 0.05) {
        return textureSampleLevel(stex, ssamp, i.uv, 0.0) * i.alpha;
    }
    // cheap gaussian-ish blur: 7x7 taps spread over +-blur (CSS blur(r) has sigma = r)
    let px = vec2<f32>(1.0) / vec2<f32>(textureDimensions(stex)) * u.scale * i.blur / 3.0;
    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var y = -3; y <= 3; y++) {
        for (var x = -3; x <= 3; x++) {
            let d = vec2<f32>(f32(x), f32(y));
            let w = exp(-dot(d, d) / 4.5);
            acc += textureSampleLevel(stex, ssamp, i.uv + d * px, 0.0) * w;
            wsum += w;
        }
    }
    return acc / wsum * i.alpha;
}
