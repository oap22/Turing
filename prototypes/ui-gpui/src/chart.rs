//! 10,000,000-point loss curve with a min/max pyramid for per-pixel decimation.

pub const N: usize = 10_000_000;
const BLOCK: usize = 64;

pub struct Series {
    pub y: Vec<f32>,
    /// levels[0][k] = (min,max) of y[k*64 .. k*64+64]; levels[l+1][k] merges levels[l][2k..2k+2].
    levels: Vec<Vec<(f32, f32)>>,
}

impl Series {
    pub fn generate() -> Self {
        let mut s: u64 = 0x9E3779B97F4A7C15;
        let mut y = Vec::with_capacity(N);
        for i in 0..N {
            // xorshift64
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let u = (s >> 11) as f64 / (1u64 << 53) as f64; // [0,1)
            let x = i as f64;
            let v = 2.5 * (-x / 2e6).exp() + 0.3 + (u * 2.0 - 1.0) * 0.05 + 0.03 * (x / 3e5).sin();
            y.push(v as f32);
        }
        let mut levels = Vec::new();
        let mut base: Vec<(f32, f32)> = y
            .chunks(BLOCK)
            .map(|c| c.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v))))
            .collect();
        loop {
            let next: Vec<(f32, f32)> = base
                .chunks(2)
                .map(|c| c.iter().fold((f32::MAX, f32::MIN), |(a, b), &(lo, hi)| (a.min(lo), b.max(hi))))
                .collect();
            let done = next.len() <= 1;
            levels.push(base);
            if done {
                levels.push(next);
                break;
            }
            base = next;
        }
        Self { y, levels }
    }

    /// (min,max) of y[a..b], O(log n) plus at most 126 raw reads.
    pub fn minmax(&self, mut a: usize, b: usize) -> (f32, f32) {
        let b = b.min(N);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        if a >= b {
            return (lo, hi);
        }
        let mut e = b;
        while a < e && a % BLOCK != 0 {
            let v = self.y[a];
            lo = lo.min(v);
            hi = hi.max(v);
            a += 1;
        }
        while e > a && e % BLOCK != 0 {
            e -= 1;
            let v = self.y[e];
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let (mut i, mut j) = (a / BLOCK, e / BLOCK);
        let mut l = 0;
        while i < j && l < self.levels.len() {
            let lvl = &self.levels[l];
            if i & 1 == 1 {
                lo = lo.min(lvl[i].0);
                hi = hi.max(lvl[i].1);
                i += 1;
            }
            if j & 1 == 1 {
                j -= 1;
                lo = lo.min(lvl[j].0);
                hi = hi.max(lvl[j].1);
            }
            i >>= 1;
            j >>= 1;
            l += 1;
        }
        (lo, hi)
    }
}

/// Visible x range in sample units.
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

/// Per-pixel-column decimation: (min,max) per column, plus y range.
pub fn decimate(s: &Series, v: View, cols: usize, out: &mut Vec<(f32, f32)>) -> (f32, f32) {
    out.clear();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let per = v.span() / cols as f64;
    for c in 0..cols {
        let a = (v.x0 + c as f64 * per).floor() as usize;
        let b = ((v.x0 + (c + 1) as f64 * per).ceil() as usize).max(a + 1);
        let mm = s.minmax(a, b);
        if mm.0 <= mm.1 {
            lo = lo.min(mm.0);
            hi = hi.max(mm.1);
        }
        out.push(mm);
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
    fn minmax_matches_brute_force() {
        let s = Series::generate();
        for &(a, b) in &[(0, 1), (3, 200), (63, 64), (64, 128), (1000, 999_999), (5, N), (N - 70, N), (12345, 12345 + 64 * 37 + 5)] {
            let bf = s.y[a..b].iter().fold((f32::MAX, f32::MIN), |(x, y), &v| (x.min(v), y.max(v)));
            assert_eq!(s.minmax(a, b), bf, "{a}..{b}");
        }
    }
}
