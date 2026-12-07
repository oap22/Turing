//! Easing and tweens. The mockup's `--ease` (motion "natural") is a sampled
//! damped spring: z = 0.88, w = 10, sampled at 41 points into CSS `linear()`.
//! We compute the same 41 samples and interpolate between them.

use std::sync::OnceLock;

fn spring_table() -> &'static [f32; 41] {
    static T: OnceLock<[f32; 41]> = OnceLock::new();
    T.get_or_init(|| {
        let (z, w) = (0.88f64, 10.0f64);
        let wd = w * (1.0 - z * z).sqrt();
        let f = |t: f64| 1.0 - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin());
        let mut t0 = 0.05;
        while t0 < 3.0 {
            if (1.0 - f(t0)).abs() < 0.002 && (1.0 - f(t0 + 0.1)).abs() < 0.002 {
                break;
            }
            t0 += 0.01;
        }
        let mut p = [0f32; 41];
        for (i, v) in p.iter_mut().enumerate() {
            *v = f(t0 * i as f64 / 40.0) as f32;
        }
        p[40] = 1.0;
        p
    })
}

static MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// The motion setting picks `--ease`: 0 natural (spring), 1 snappy, 2 off (linear).
pub fn set_mode(m: &str) {
    MODE.store(match m { "snappy" => 1, "off" => 2, _ => 0 }, std::sync::atomic::Ordering::Relaxed);
}
/// The mockup's `--ease` for the current motion setting. x in [0,1].
pub fn ease(x: f32) -> f32 {
    match MODE.load(std::sync::atomic::Ordering::Relaxed) {
        1 => cubic_bezier(0.2, 0.8, 0.2, 1.0, x),
        2 => x.clamp(0.0, 1.0),
        _ => spring(x),
    }
}
/// The spring itself (z 0.88, w 10).
pub fn spring(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let t = spring_table();
    let s = x * 40.0;
    let i = (s.floor() as usize).min(39);
    let f = s - i as f32;
    t[i] + (t[i + 1] - t[i]) * f
}

/// CSS cubic-bezier(x1,y1,x2,y2) evaluated at x.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let bez = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        if bez(x1, x2, mid) < x {
            lo = mid
        } else {
            hi = mid
        }
    }
    bez(y1, y2, 0.5 * (lo + hi))
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Which curve a tween follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    /// The mockup's "natural" spring (see `ease`).
    Spring,
    Linear,
    /// CSS's default `ease` = cubic-bezier(.25,.1,.25,1) (used where the mockup sets no easing).
    CssEase,
}

/// A value that animates from `from` to `to` over `dur` seconds.
/// Interruptible: `set` starts the new tween from the value shown right now.
/// (Like a CSS transition being retargeted, it restarts the curve, so the
/// velocity is not carried over. A physics spring would carry it.)
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub t0: f64,
    pub dur: f64,
    pub curve: Curve,
}

impl Tween {
    pub fn fixed(v: f32) -> Self {
        Self { from: v, to: v, t0: 0.0, dur: 0.0, curve: Curve::Spring }
    }
    pub fn lin(v: f32) -> Self {
        Self { curve: Curve::Linear, ..Self::fixed(v) }
    }
    pub fn css(v: f32) -> Self {
        Self { curve: Curve::CssEase, ..Self::fixed(v) }
    }
    pub fn progress(&self, now: f64) -> f32 {
        if self.dur <= 0.0 {
            return 1.0;
        }
        (((now - self.t0) / self.dur) as f32).clamp(0.0, 1.0)
    }
    pub fn get(&self, now: f64) -> f32 {
        let p = self.progress(now);
        let e = match self.curve {
            Curve::Spring => ease(p),
            Curve::Linear => p,
            Curve::CssEase => cubic_bezier(0.25, 0.1, 0.25, 1.0, p),
        };
        lerp(self.from, self.to, e)
    }
    pub fn active(&self, now: f64) -> bool {
        self.dur > 0.0 && now - self.t0 < self.dur
    }
    /// True once the tween has started and moved off its start value (for the
    /// input-to-first-motion metric).
    pub fn moved(&self, now: f64) -> bool {
        self.active(now) && now > self.t0 && (self.get(now) - self.from).abs() > 1e-4
    }
    /// Retarget, starting from the current value.
    pub fn set(&mut self, to: f32, now: f64, dur: f64) {
        if (to - self.to).abs() < 1e-4 {
            return;
        }
        let cur = self.get(now);
        *self = Self { from: cur, to, t0: now, dur, curve: self.curve };
    }
    /// Jump to a value with no animation.
    pub fn snap(&mut self, v: f32) {
        *self = Self { from: v, to: v, t0: 0.0, dur: 0.0, curve: self.curve };
    }
    /// Start from `from` (even if not there now) and animate to `to`.
    pub fn run(&mut self, from: f32, to: f32, now: f64, dur: f64) {
        *self = Self { from, to, t0: now, dur, curve: self.curve };
    }
}
