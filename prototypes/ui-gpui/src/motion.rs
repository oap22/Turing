//! Easing curves taken from the mockup (docs/design/mockups/shell.html).
//!
//! The mockup's `--ease` in "natural" motion is `spring(.88)`: a damped spring
//! with w = 10 rad/s and damping ratio 0.88, time-normalised so it settles
//! (within 0.2 %) at t = 1. We evaluate the same closed form here instead of
//! the 41-point `linear()` CSS sample, which is the same curve.

use std::sync::OnceLock;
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

/// The mockup's spring ease, p in [0,1] -> eased value (overshoots ~0.3 %).
pub fn ease(p: f32) -> f32 {
    if p <= 0.0 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    spring_raw(settle_t0() * p as f64) as f32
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

pub fn progress(start: Instant, now: Instant, d: Duration) -> f32 {
    (now.saturating_duration_since(start).as_secs_f32() / d.as_secs_f32()).clamp(0.0, 1.0)
}
