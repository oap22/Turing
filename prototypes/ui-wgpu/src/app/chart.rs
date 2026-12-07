//! Loss curves in the mockup's v2 style, ported from prototypes/ui-gpui/src/chart.rs (same model,
//! same RNG order): arms x 5 seeds x 1M steps, stored as f64 prefix sums so the mean of any step
//! range is O(1). Here we also generate carry4x (effect .012), so 3 x 5 x 1M = 15M points
//! (120 MB of prefix sums); the chart shows control vs the arm Runs selected = 10M points at a time.

pub const ARMS: [&str; 3] = ["control", "carry2x", "carry4x"];
pub const SEEDS: usize = 5;
/// Steps per series.
pub const N: usize = 1_000_000;
const EFF: [f64; 3] = [0.0, 0.034, 0.012];

pub struct Series {
    /// pre[(arm * SEEDS + seed) * (N + 1) + i] = sum of y[0..i]
    pre: Vec<f64>,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    }
}

pub fn xorshift(s: &mut u64) -> u64 {
    let mut x = *s;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *s = x;
    x
}

impl Series {
    pub fn generate() -> Self {
        let mut r = Rng(0x9E3779B97F4A7C15);
        let s_off: Vec<f64> = (0..SEEDS).map(|_| r.next() * 0.05).collect();
        // The mockup has 200 steps; one mockup step = 5000 of ours. Coarse noise is an AR(1) on that
        // grid (interpolated), fine noise is per step so zooming in still shows texture.
        const K: usize = 5000;
        let mut pre = Vec::with_capacity(ARMS.len() * SEEDS * (N + 1));
        for eff in EFF.iter() {
            for seed in 0..SEEDS {
                let o = r.next() * 0.016;
                let knots = N / K + 2;
                let mut w = 0.0;
                let coarse: Vec<f64> = (0..knots)
                    .map(|_| {
                        w = w * 0.9 + r.next() * 0.012;
                        w
                    })
                    .collect();
                let mut fine = 0.0;
                let mut acc = 0.0f64;
                pre.push(0.0);
                for i in 0..N {
                    let t = i as f64 / K as f64;
                    let k = i / K;
                    let f = (i % K) as f64 / K as f64;
                    fine = fine * 0.97 + r.next() * 0.006;
                    let v = 0.22 + 0.5 * (1.0 - (-t / 55.0).exp())
                        + eff * (1.0 - (-t / 70.0).exp())
                        + s_off[seed] * (1.0 - (-t / 30.0).exp())
                        + o * t / 200.0
                        + coarse[k] * (1.0 - f)
                        + coarse[k + 1] * f
                        + fine;
                    acc += v;
                    pre.push(acc);
                }
            }
        }
        Self { pre }
    }

    /// Mean of arm/seed over steps [a, b).
    pub fn mean(&self, arm: usize, seed: usize, a: usize, b: usize) -> f32 {
        let (a, b) = (a.min(N - 1), b.min(N).max(a.min(N - 1) + 1));
        let base = (arm * SEEDS + seed) * (N + 1);
        ((self.pre[base + b] - self.pre[base + a]) / (b - a) as f64) as f32
    }

    /// The Runs pane value: mean of the last 50k steps (= the mockup's last 10 steps).
    pub fn score(&self, arm: usize, seed: usize, len: usize) -> f32 {
        self.mean(arm, seed, len.saturating_sub(50_000), len)
    }
}

/// One pixel column for one arm: band low, band high, mean line. None past the arm's progress.
pub type ColVal = Option<(f32, f32, f32)>;

/// Visible x range in steps.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub x0: f64,
    pub x1: f64,
}

impl Default for View {
    fn default() -> Self {
        Self { x0: 0.0, x1: N as f64 }
    }
}

impl View {
    pub fn span(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn clamp(&mut self) {
        let span = self.span().clamp(50.0, N as f64);
        let mut x0 = self.x0.clamp(0.0, N as f64 - span);
        if !x0.is_finite() {
            x0 = 0.0;
        }
        self.x0 = x0;
        self.x1 = x0 + span;
    }
    pub fn pan_px(&mut self, dx_px: f64, width_px: f64) {
        let d = dx_px / width_px * self.span();
        self.x0 -= d;
        self.x1 -= d;
        self.clamp();
    }
    pub fn zoom_about(&mut self, factor: f64, frac: f64) {
        let c = self.x0 + frac * self.span();
        let span = (self.span() * factor).clamp(50.0, N as f64);
        self.x0 = c - frac * span;
        self.x1 = self.x0 + span;
        self.clamp();
    }
}

/// Per-pixel-column band and mean for the given arms. `lens` = steps available per arm.
/// Returns the y range covered.
pub fn decimate(s: &Series, v: View, cols: usize, arms: [usize; 2], lens: [usize; 2], out: &mut Vec<[ColVal; 2]>) -> (f32, f32) {
    out.clear();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let per = v.span() / cols as f64;
    for c in 0..cols {
        let a = (v.x0 + c as f64 * per).floor() as usize;
        let b = ((v.x0 + (c + 1) as f64 * per).floor() as usize).max(a + 1);
        let mut col = [None; 2];
        for k in 0..2 {
            if a >= lens[k] {
                continue;
            }
            let b = b.min(lens[k]);
            let (mut mn, mut mx, mut sum) = (f32::MAX, f32::MIN, 0.0f32);
            for seed in 0..SEEDS {
                let m = s.mean(arms[k], seed, a, b);
                mn = mn.min(m);
                mx = mx.max(m);
                sum += m;
            }
            lo = lo.min(mn);
            hi = hi.max(mx);
            col[k] = Some((mn, mx, sum / SEEDS as f32));
        }
        out.push(col);
    }
    (lo, hi)
}

pub fn fmt_count(x: f64) -> String {
    if x >= 1e6 {
        let v = x / 1e6;
        if (v - v.round()).abs() < 1e-9 { format!("{}M", v.round()) } else { format!("{:.1}M", v) }
    } else if x >= 1e3 {
        let v = x / 1e3;
        if (v - v.round()).abs() < 1e-9 { format!("{}k", v.round()) } else { format!("{:.1}k", v) }
    } else {
        format!("{}", x.round())
    }
}

/// Per-pixel-column mean of every seed of one arm (the L chart's "seeds" toggle).
/// Columns past the arm's progress are None.
pub fn decimate_seeds(s: &Series, v: View, cols: usize, arm: usize, len: usize, out: &mut Vec<Option<[f32; SEEDS]>>) {
    out.clear();
    let per = v.span() / cols.max(1) as f64;
    for c in 0..cols {
        let a = (v.x0 + c as f64 * per).floor() as usize;
        let b = ((v.x0 + (c + 1) as f64 * per).floor() as usize).max(a + 1);
        if a >= len {
            out.push(None);
            continue;
        }
        let b = b.min(len);
        let mut m = [0.0f32; SEEDS];
        for (seed, x) in m.iter_mut().enumerate() {
            *x = s.mean(arm, seed, a, b);
        }
        out.push(Some(m));
    }
}

/// Mean, min and max across seeds of one arm around step `t` (the L readout table).
pub fn at_step(s: &Series, arm: usize, t: usize) -> (f32, f32, f32) {
    let a = t.saturating_sub(2500);
    let b = (t + 2500).min(N);
    let (mut mn, mut mx, mut sum) = (f32::MAX, f32::MIN, 0.0);
    for seed in 0..SEEDS {
        let v = s.mean(arm, seed, a, b);
        mn = mn.min(v);
        mx = mx.max(v);
        sum += v;
    }
    (sum / SEEDS as f32, mn, mx)
}

/// "Nice" tick step for a range so we get about `n` ticks.
pub fn nice_step(range: f64, n: f64) -> f64 {
    let raw = range / n;
    let mag = 10f64.powf(raw.log10().floor());
    let r = raw / mag;
    let m = if r < 1.5 { 1.0 } else if r < 3.5 { 2.0 } else if r < 7.5 { 5.0 } else { 10.0 };
    m * mag
}
