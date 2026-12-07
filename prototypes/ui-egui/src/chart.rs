//! Loss curves in the mockup's style. Data model copied from
//! `prototypes/ui-gpui/src/chart.rs` (commit d0d9478), plus the third arm.
//!
//! 3 arms (control, carry2x, carry4x) x 5 seeds x 1M steps = 15,000,000 points.
//! The chart shows 2 arms at a time (control + the arm Runs selected), so
//! 10,000,000 points are on screen. Each series is stored as an f64 prefix
//! sum, so the mean of any step range is O(1). Per pixel column we take each
//! seed's mean over the column, then draw the band (min..max across seeds) and
//! the line (mean across seeds), like `drawChart` in the mockup.
//!
//! carry4x is still "running" in the mockup (150 of 200 steps), so it only has
//! data up to 750k steps; columns past that are empty.

pub const ARMS: [&str; 3] = ["control", "carry2x", "carry4x"];
pub const SEEDS: usize = 5;
/// Steps per series.
pub const N: usize = 1_000_000;
/// Steps that exist per arm (carry4x is 75 % done, like the mockup's len.carry4x = 150/200).
/// carry4x's live length (the mockup grows it one step every 700 ms, 150 to 200 of 200).
pub static LEN4: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(750_000);
/// Steps done for an arm (control and carry2x are finished).
pub fn len(arm: usize) -> usize {
    if arm == 2 { LEN4.load(std::sync::atomic::Ordering::Relaxed) } else { N }
}
const EFF: [f64; 3] = [0.0, 0.034, 0.012];

pub struct Series {
    /// pre[arm][seed][i] = sum of y[0..i]
    pre: Vec<Vec<Vec<f64>>>,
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

impl Series {
    pub fn generate() -> Self {
        let mut r = Rng(0x9E3779B97F4A7C15);
        let s_off: Vec<f64> = (0..SEEDS).map(|_| r.next() * 0.05).collect();
        // The mockup has 200 steps; one mockup step = 5000 of ours. Coarse noise is an AR(1) on that
        // grid (interpolated), fine noise is per step so zooming in still shows texture.
        const K: usize = 5000;
        let mut pre = Vec::new();
        for (a, eff) in EFF.iter().enumerate() {
            let mut arm = Vec::new();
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
                let n = N;
                let mut p = Vec::with_capacity(n + 1);
                let mut acc = 0.0f64;
                p.push(0.0);
                for i in 0..n {
                    let t = i as f64 / K as f64; // mockup step units, 0..200
                    let k = i / K;
                    let f = (i % K) as f64 / K as f64;
                    fine = fine * 0.97 + r.next() * 0.006;
                    let v = 0.22
                        + 0.5 * (1.0 - (-t / 55.0).exp())
                        + eff * (1.0 - (-t / 70.0).exp())
                        + s_off[seed] * (1.0 - (-t / 30.0).exp())
                        + o * t / 200.0
                        + coarse[k] * (1.0 - f)
                        + coarse[k + 1] * f
                        + fine;
                    acc += v;
                    p.push(acc);
                }
                arm.push(p);
            }
            pre.push(arm);
        }
        Self { pre }
    }

    /// Mean of arm/seed over steps [a, b). Caller keeps a < len(arm).
    pub fn mean(&self, arm: usize, seed: usize, a: usize, b: usize) -> f32 {
        let n = len(arm);
        let (a, b) = (a.min(n - 1), b.min(n).max(a.min(n - 1) + 1));
        let p = &self.pre[arm][seed];
        ((p[b] - p[a]) / (b - a) as f64) as f32
    }

    /// The Runs pane's value for one seed: mean of the last 1 % of its steps.
    pub fn score(&self, arm: usize, seed: usize) -> f32 {
        let n = len(arm);
        self.mean(arm, seed, n - n / 100, n)
    }
}

/// Smallest gain worth having (the mockup's MDE).
pub const MDE: f32 = 0.02;

/// The verdict on one arm against control (the mockup's `stats()`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verdict {
    Running,
    Better,
    NoGain,
    NotSure,
}

pub struct Stats {
    /// per-seed difference from control
    pub d: [f32; SEEDS],
    pub m: f32,
    pub lo: f32,
    pub hi: f32,
    pub out: Verdict,
}

/// Per seed: arm score minus control score; mean; 95 % t interval (t = 2.776, 4 df).
pub fn stats(s: &Series, arm: usize) -> Stats {
    let mut d = [0f32; SEEDS];
    for (i, x) in d.iter_mut().enumerate() {
        *x = s.score(arm, i) - s.score(0, i);
    }
    let m = d.iter().sum::<f32>() / SEEDS as f32;
    let sd = (d.iter().map(|x| (x - m).powi(2)).sum::<f32>() / (SEEDS - 1) as f32).sqrt();
    let h = 2.776 * sd / (SEEDS as f32).sqrt();
    let out = if len(arm) < N {
        Verdict::Running
    } else if m - h > 0.0 {
        Verdict::Better
    } else if m + h < MDE {
        Verdict::NoGain
    } else {
        Verdict::NotSure
    };
    Stats { d, m, lo: m - h, hi: m + h, out }
}

/// `+0.034` / `−0.012`, like the mockup's f3.
pub fn f3(v: f32) -> String {
    format!("{}{:.3}", if v >= 0.0 { "+" } else { "\u{2212}" }, v.abs())
}

/// One pixel column: per shown arm (band low, band high, mean line). NaN = no data.
#[derive(Clone, Copy, Default)]
pub struct Col {
    pub arm: [(f32, f32, f32); 2],
    /// per arm, each seed's mean in this column (for the L-size "seeds" lines)
    pub seeds: [[f32; SEEDS]; 2],
}

/// Visible x range in steps.
#[derive(Clone, Copy, Debug, PartialEq)]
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

/// Per-pixel-column band and mean for `arms` (two arm indices). Returns the y range covered.
pub fn decimate(s: &Series, arms: [usize; 2], v: View, cols: usize, out: &mut Vec<Col>) -> (f32, f32) {
    out.clear();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let per = v.span() / cols as f64;
    for c in 0..cols {
        let a = (v.x0 + c as f64 * per).floor() as usize;
        let b = ((v.x0 + (c + 1) as f64 * per).floor() as usize).max(a + 1);
        let mut col = Col::default();
        for (k, &arm) in arms.iter().enumerate() {
            if a >= len(arm) {
                col.arm[k] = (f32::NAN, f32::NAN, f32::NAN);
                continue;
            }
            let (mut mn, mut mx, mut sum) = (f32::MAX, f32::MIN, 0.0f32);
            for seed in 0..SEEDS {
                let m = s.mean(arm, seed, a, b);
                col.seeds[k][seed] = m;
                mn = mn.min(m);
                mx = mx.max(m);
                sum += m;
            }
            lo = lo.min(mn);
            hi = hi.max(mx);
            col.arm[k] = (mn, mx, sum / SEEDS as f32);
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

/// "Nice" tick step for a range so we get about `n` ticks.
pub fn nice_step(range: f64, n: f64) -> f64 {
    let raw = range / n;
    let mag = 10f64.powf(raw.log10().floor());
    let r = raw / mag;
    let m = if r < 1.5 {
        1.0
    } else if r < 3.5 {
        2.0
    } else if r < 7.5 {
        5.0
    } else {
        10.0
    };
    m * mag
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mean_matches_brute_force() {
        let s = Series::generate();
        for &(a, b) in &[(0, 1), (3, 200), (1000, 999_999), (N - 70, N)] {
            let p = &s.pre[1][2];
            let bf: f64 = (a..b).map(|i| p[i + 1] - p[i]).sum::<f64>() / (b - a) as f64;
            assert!((s.mean(1, 2, a, b) as f64 - bf).abs() < 1e-5, "{a}..{b}");
        }
    }
    #[test]
    fn carry2x_ends_above_control() {
        let s = Series::generate();
        let m = |arm| (0..SEEDS).map(|k| s.mean(arm, k, N - 50_000, N)).sum::<f32>() / SEEDS as f32;
        assert!(m(1) > m(0));
    }
}
