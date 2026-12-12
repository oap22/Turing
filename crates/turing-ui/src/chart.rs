//! Loss curves in the mockup's style: control and carry2x x 5 seeds x 1M steps = 10,000,000 points,
//! plus carry4x (effect .012), which is still running at 75 % like in the mockup (750k steps x 5 seeds).
//! The chart compares control with whichever arm Runs selected, so it draws 10M (or 8.75M) points.
//! Each series is stored as an f64 prefix sum, so the mean of any step range is O(1).
//! Per pixel column we take each seed's mean over the column, then draw the band (min..max across
//! seeds) and the line (mean across seeds), like `drawChart` in docs/design/mockups/shell.html.

pub const ARMS: [&str; 3] = ["control", "carry2x", "carry4x"];
pub const SEEDS: usize = 5;
/// Steps per series.
pub const N: usize = 1_000_000;
/// Steps generated per arm. carry4x is generated in full but only `len(2)` steps are "done":
/// it starts at 150/200 like the mockup and grows one mockup step (5000) every 700 ms (LIVE-01).
const GEN: [usize; 3] = [N, N, N];
/// Total points held in memory.
pub const POINTS: usize = (GEN[0] + GEN[1] + GEN[2]) * SEEDS;
static DONE4: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(N * 3 / 4);
/// Steps done for an arm (live for carry4x).
pub fn len(arm: usize) -> usize {
    if arm == 2 { DONE4.load(std::sync::atomic::Ordering::Relaxed) } else { N }
}
/// LIVE-01: advance carry4x by one mockup step until 200. Returns true when it moved.
pub fn advance4() -> bool {
    let d = DONE4.load(std::sync::atomic::Ordering::Relaxed);
    if d >= N {
        return false;
    }
    DONE4.store((d + 5000).min(N), std::sync::atomic::Ordering::Relaxed);
    true
}
#[cfg(feature = "shot")]
pub fn set_len4(v: usize) {
    DONE4.store(v.min(N), std::sync::atomic::Ordering::Relaxed);
}
const EFF: [f64; 3] = [0.0, 0.034, 0.012];

#[derive(Default)]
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
    pub fn is_empty(&self) -> bool { self.pre.is_empty() }
    pub fn generate() -> Self {
        let mut r = Rng(0x9E3779B97F4A7C15);
        let s_off: Vec<f64> = (0..SEEDS).map(|_| r.next() * 0.05).collect();
        // The mockup has 200 steps; one mockup step = 5000 of ours. Coarse noise is an AR(1) on that
        // grid (interpolated), fine noise is per step so zooming in still shows texture.
        const K: usize = 5000;
        let mut pre = Vec::new();
        for (a, eff) in EFF.iter().enumerate() {
            let n = GEN[a];
            let mut arm = Vec::new();
            for seed in 0..SEEDS {
                let o = r.next() * 0.016;
                let knots = N / K + 2;
                let mut w = 0.0;
                let coarse: Vec<f64> = (0..knots).map(|_| { w = w * 0.9 + r.next() * 0.012; w }).collect();
                let mut fine = 0.0;
                let mut p = Vec::with_capacity(n + 1);
                let mut acc = 0.0f64;
                p.push(0.0);
                for i in 0..n {
                    let t = i as f64 / K as f64; // mockup step units, 0..200
                    let k = i / K;
                    let f = (i % K) as f64 / K as f64;
                    fine = fine * 0.97 + r.next() * 0.006;
                    let v = 0.22 + 0.5 * (1.0 - (-t / 55.0).exp())
                        + eff * (1.0 - (-t / 70.0).exp())
                        + s_off[seed] * (1.0 - (-t / 30.0).exp())
                        + o * t / 200.0
                        + coarse[k] * (1.0 - f) + coarse[k + 1] * f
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

    /// Mean of arm/seed over steps [a, b) (clamped to the steps that exist).
    pub fn mean(&self, arm: usize, seed: usize, a: usize, b: usize) -> f32 {
        let n = len(arm);
        let (a, b) = (a.min(n - 1), b.min(n).max(a.min(n - 1) + 1));
        let p = &self.pre[arm][seed];
        ((p[b] - p[a]) / (b - a) as f64) as f32
    }

    /// The run's score as in the mockup: mean of its last 10 mockup steps (50k of ours).
    pub fn score(&self, arm: usize, seed: usize) -> f32 {
        let n = len(arm);
        self.mean(arm, seed, n - 50_000, n)
    }
}

/// One pixel column: per shown arm (band low, band high, mean line). `None` past the arm's last step.
#[derive(Clone, Copy, Default)]
pub struct Col {
    pub arm: [Option<(f32, f32, f32)>; 2],
}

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

/// Per-pixel-column band and mean for the two shown arms (`arms`, e.g. [0, 2]). Returns the y range covered.
pub fn decimate(s: &Series, v: View, cols: usize, arms: [usize; 2], out: &mut Vec<Col>) -> (f32, f32) {
    out.clear();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let per = v.span() / cols as f64;
    for c in 0..cols {
        let a = (v.x0 + c as f64 * per).floor() as usize;
        let b = ((v.x0 + (c + 1) as f64 * per).floor() as usize).max(a + 1);
        let mut col = Col::default();
        for (k, &arm) in arms.iter().enumerate() {
            if a >= len(arm) {
                continue;
            }
            let (mut mn, mut mx, mut sum) = (f32::MAX, f32::MIN, 0.0f32);
            for seed in 0..SEEDS {
                let m = s.mean(arm, seed, a, b);
                mn = mn.min(m);
                mx = mx.max(m);
                sum += m;
            }
            lo = lo.min(mn);
            hi = hi.max(mx);
            col.arm[k] = Some((mn, mx, sum / SEEDS as f32));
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
    let m = if r < 1.5 { 1.0 } else if r < 3.5 { 2.0 } else if r < 7.5 { 5.0 } else { 10.0 };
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
    #[test]
    fn carry4x_stops_at_its_length() {
        let s = Series::generate();
        let mut out = vec![];
        decimate(&s, View::default(), 100, [0, 2], &mut out);
        assert!(out[50].arm[1].is_some() && out[80].arm[1].is_none() && out[99].arm[0].is_some());
    }
}
