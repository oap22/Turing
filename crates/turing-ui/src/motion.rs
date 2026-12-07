//! Easing curves taken from the mockup (docs/design/mockups/shell.html).
//!
//! The mockup's `--ease` in "natural" motion is `spring(.88)`: a damped spring
//! with w = 10 rad/s and damping ratio 0.88, time-normalised so it settles
//! (within 0.2 %) at t = 1. We evaluate the same closed form here instead of
//! the 41-point `linear()` CSS sample, which is the same curve.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;
use web_time::Instant;

const W: f64 = 10.0;
const Z: f64 = 0.88;

fn spring_raw(t: f64) -> f64 {
    let wd = W * (1.0 - Z * Z).sqrt();
    1.0 - (-Z * W * t).exp() * ((wd * t).cos() + Z * W / wd * (wd * t).sin())
}

fn settle_t0() -> f64 {
    static T0: OnceLock<f64> = OnceLock::new();
    *T0.get_or_init(|| {
        let mut t0 = 0.05;
        while t0 < 3.0 {
            if (1.0 - spring_raw(t0)).abs() < 0.002 && (1.0 - spring_raw(t0 + 0.1)).abs() < 0.002 {
                break;
            }
            t0 += 0.01;
        }
        t0
    })
}

/// Animation style (Settings › Animation style) and slow motion: the mockup's `mult()` and `--ease`.
/// 0 natural (spring, x1), 1 snappy (cubic-bezier(.2,.8,.2,1), x0.7), 2 off (x0, instant).
static STYLE: AtomicU8 = AtomicU8::new(0);
static SLOW: AtomicBool = AtomicBool::new(false);
static REDUCED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// MOT-07: the OS "reduce motion" preference. Like the mockup's `@media(prefers-reduced-motion)`,
/// it stops the looping and decorative animations (floating icon, spinners, card entrance,
/// drawn ring and checks); the user's Animation style still drives transitions.
pub fn reduced() -> bool {
    REDUCED.load(Ordering::Relaxed)
}
pub fn set_reduced(v: bool) {
    REDUCED.store(v, Ordering::Relaxed)
}
pub fn set_style(motion: &str, slow: bool) {
    STYLE.store(
        match motion {
            "snappy" => 1,
            "off" => 2,
            _ => 0,
        },
        Ordering::Relaxed,
    );
    SLOW.store(slow, Ordering::Relaxed);
}
/// `mult()`: Natural 1, Snappy 0.7, Off 0; Slow motion x5 on top.
pub fn mult() -> f32 {
    let m = match STYLE.load(Ordering::Relaxed) {
        0 => 1.0,
        1 => 0.7,
        _ => 0.0,
    };
    if SLOW.load(Ordering::Relaxed) { m * 5.0 } else { m }
}
pub fn motion_off() -> bool {
    STYLE.load(Ordering::Relaxed) == 2
}
/// `dur(k)`: a BASE duration scaled by `mult()`. `progress()` and `Anim` already apply it;
/// use this for timers and stagger delays.
pub fn dur(d: Duration) -> Duration {
    d.mul_f32(mult())
}

/// The mockup's `--ease`, p in [0,1] -> eased value: the spring (overshoots ~0.3 %) in
/// Natural, cubic-bezier(.2,.8,.2,1) in Snappy, linear when Off.
pub fn ease(p: f32) -> f32 {
    if p <= 0.0 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    match STYLE.load(Ordering::Relaxed) {
        0 => spring_raw(settle_t0() * p as f64) as f32,
        1 => cubic_bezier(0.2, 0.8, 0.2, 1.0, p),
        _ => p,
    }
}

/// CSS cubic-bezier(x1,y1,x2,y2) easing, solved with Newton + bisection.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bez = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let dbez = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * a + 6.0 * u * t * (b - a) + 3.0 * t * t * (1.0 - b)
    };
    let mut t = x;
    for _ in 0..8 {
        let err = bez(x1, x2, t) - x;
        let d = dbez(x1, x2, t);
        if err.abs() < 1e-5 {
            return bez(y1, y2, t);
        }
        if d.abs() < 1e-6 {
            break;
        }
        t -= err / d;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    t = x;
    for _ in 0..30 {
        let v = bez(x1, x2, t);
        if (v - x).abs() < 1e-5 {
            break;
        }
        if v < x {
            lo = t
        } else {
            hi = t
        }
        t = (lo + hi) / 2.0;
    }
    bez(y1, y2, t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Mockup durations (ms), `BASE` in shell.html, motion = natural (x1).
pub const T_FOCUS: Duration = Duration::from_millis(120);
pub const T_PAL: Duration = Duration::from_millis(100);
pub const T_FAST: Duration = Duration::from_millis(160);
pub const T_EXPAND: Duration = Duration::from_millis(480);
pub const T_SPLIT: Duration = Duration::from_millis(160);
pub const T_CLOSE: Duration = Duration::from_millis(130);
pub const T_ZOOM: Duration = Duration::from_millis(180);
pub const T_VIEW: Duration = Duration::from_millis(220);
pub const T_IN: Duration = Duration::from_millis(520);
pub const T_STAG: Duration = Duration::from_millis(55);
pub const T_TAB: Duration = Duration::from_millis(140);
pub const T_FLOAT: Duration = Duration::from_millis(130);

pub const T_ACT: Duration = Duration::from_millis(200);
pub const T_THEME: Duration = Duration::from_millis(200);
pub const T_ONB: Duration = Duration::from_millis(520);
pub const T_OUT: Duration = Duration::from_millis(200);
pub const T_MORPH: Duration = Duration::from_millis(420);
pub const T_DRAW: Duration = Duration::from_millis(440);

/// Progress of a BASE-duration animation, with `mult()` applied (Off: always done).
pub fn progress(start: Instant, now: Instant, d: Duration) -> f32 {
    let d = dur(d).as_secs_f32();
    if d <= 0.0 {
        return if now >= start { 1.0 } else { 0.0 };
    }
    (now.saturating_duration_since(start).as_secs_f32() / d).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    /// the mockup's "natural" spring (z = 0.88, w = 10)
    Spring,
    Linear,
}

/// One animated number. `to()` retargets from wherever the value is *now*, so every
/// animation is interruptible: a new one continues from the current value (position
/// is continuous; velocity is not carried over).
#[derive(Clone, Copy, Debug)]
pub struct Anim {
    from: f32,
    to: f32,
    start: Instant,
    dur: Duration,
    ease: Ease,
}

impl Anim {
    pub fn new(v: f32) -> Self {
        Self { from: v, to: v, start: Instant::now(), dur: Duration::ZERO, ease: Ease::Linear }
    }
    /// Value at `now`. A start time in the future holds the `from` value (used for stagger delays).
    pub fn get(&self, now: Instant) -> f32 {
        if self.dur.is_zero() {
            return self.to;
        }
        let p = progress(self.start, now, self.dur);
        let e = match self.ease {
            Ease::Spring => ease(p),
            Ease::Linear => p,
        };
        lerp(self.from, self.to, e)
    }
    pub fn to(&mut self, target: f32, now: Instant, dur: Duration, e: Ease) {
        self.from = self.get(now);
        self.to = target;
        self.start = now;
        self.dur = dur;
        self.ease = e;
    }
    /// Start a new animation `from -> to` at `start` (which may be in the future).
    pub fn run(&mut self, from: f32, to: f32, start: Instant, dur: Duration, e: Ease) {
        *self = Self { from, to, start, dur, ease: e };
    }
    pub fn set(&mut self, v: f32) {
        *self = Self::new(v);
    }
    pub fn target(&self) -> f32 {
        self.to
    }
    pub fn active(&self, now: Instant) -> bool {
        !self.dur.is_zero() && now < self.start + dur(self.dur)
    }
}
