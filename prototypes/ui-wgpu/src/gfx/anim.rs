//! Motion: the mockup's spring easing (sampled exactly like shell.html's `spring(.88)`),
//! cubic-bezier curves, and small tween helpers.

use std::sync::OnceLock;

/// Sampled spring curve, same maths as the mockup (w = 10, damping ratio z).
pub struct Spring {
    samples: [f32; 41],
}

impl Spring {
    pub fn new(z: f64) -> Self {
        let w = 10.0f64;
        let f = |t: f64| -> f64 {
            if z >= 1.0 {
                1.0 - (-w * t).exp() * (1.0 + w * t)
            } else {
                let wd = w * (1.0 - z * z).sqrt();
                1.0 - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin())
            }
        };
        let mut t0 = 0.05;
        while t0 < 3.0 {
            if (1.0 - f(t0)).abs() < 0.002 && (1.0 - f(t0 + 0.1)).abs() < 0.002 {
                break;
            }
            t0 += 0.01;
        }
        let mut samples = [0f32; 41];
        for (i, s) in samples.iter_mut().enumerate() {
            *s = f(t0 * i as f64 / 40.0) as f32;
        }
        samples[40] = 1.0;
        Spring { samples }
    }
    pub fn at(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0) * 40.0;
        let i = (t.floor() as usize).min(39);
        let f = t - i as f32;
        self.samples[i] + (self.samples[i + 1] - self.samples[i]) * f
    }
}

static EASE_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// MOT-02: 0 Natural (spring), 1 Snappy (cubic-bezier(.2,.8,.2,1)), 2 Off (linear).
pub fn set_ease_mode(m: u8) {
    EASE_MODE.store(m, std::sync::atomic::Ordering::Relaxed);
}

/// The app-wide `--ease` (mockup "natural" motion = spring(.88)).
pub fn ease(t: f32) -> f32 {
    static S: OnceLock<Spring> = OnceLock::new();
    match EASE_MODE.load(std::sync::atomic::Ordering::Relaxed) {
        1 => bezier(0.2, 0.8, 0.2, 1.0, t),
        2 => t.clamp(0.0, 1.0),
        _ => S.get_or_init(|| Spring::new(0.88)).at(t),
    }
}

/// CSS cubic-bezier(x1,y1,x2,y2) evaluated at x = t.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let sx = |u: f32| ((ax * u + bx) * u + cx) * u;
    let dx = |u: f32| (3.0 * ax * u + 2.0 * bx) * u + cx;
    let mut u = t;
    for _ in 0..8 {
        let e = sx(u) - t;
        let d = dx(u);
        if e.abs() < 1e-5 || d.abs() < 1e-6 {
            break;
        }
        u -= e / d;
    }
    // bisection fallback
    if (sx(u) - t).abs() > 1e-3 {
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        u = t;
        for _ in 0..30 {
            if sx(u) < t { lo = u } else { hi = u }
            u = (lo + hi) * 0.5;
        }
    }
    ((ay * u + by) * u + cy) * u
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A value that glides from `from` to `to` over `dur` seconds with the spring ease.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub start: f64,
    pub dur: f32,
    pub linear: bool,
}

impl Tween {
    pub fn new(v: f32) -> Self {
        Tween { from: v, to: v, start: 0.0, dur: 0.0, linear: false }
    }
    pub fn linear(v: f32) -> Self {
        Tween { linear: true, ..Tween::new(v) }
    }
    pub fn progress(&self, now: f64) -> f32 {
        if self.dur <= 0.0 {
            return 1.0;
        }
        (((now - self.start) as f32) / self.dur).clamp(0.0, 1.0)
    }
    pub fn get(&self, now: f64) -> f32 {
        let p = self.progress(now);
        let e = if self.linear { p } else { ease(p) };
        lerp(self.from, self.to, e)
    }
    /// Retarget; starts from the current value so motion never jumps.
    pub fn set(&mut self, to: f32, now: f64, dur: f32) {
        if (to - self.to).abs() < 1e-4 {
            return;
        }
        self.from = self.get(now);
        self.to = to;
        self.start = now;
        self.dur = dur;
    }
    pub fn snap(&mut self, v: f32) {
        *self = Tween { from: v, to: v, start: 0.0, dur: 0.0, linear: self.linear };
    }
    pub fn active(&self, now: f64) -> bool {
        self.dur > 0.0 && now - self.start < self.dur as f64
    }
}
