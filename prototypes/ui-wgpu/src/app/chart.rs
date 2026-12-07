//! 10M-point loss curve + a min/max LOD pyramid so any view is decimated per pixel column
//! in O(columns * 16) work, independent of how many points are visible.

pub const N: usize = 10_000_000;
const FANOUT: usize = 8;

pub struct Series {
    pub y: Vec<f32>,
    /// levels[k] holds (min, max) per bucket of 8^(k+1) points
    levels: Vec<Vec<[f32; 2]>>,
    pub ymin: f32,
    pub ymax: f32,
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
        let mut s = 0x9E3779B97F4A7C15u64;
        let mut y = Vec::with_capacity(N);
        for i in 0..N {
            let x = i as f64;
            let r = (xorshift(&mut s) >> 11) as f64 / (1u64 << 53) as f64; // [0,1)
            let noise = (r * 2.0 - 1.0) * 0.05;
            let v = 2.5 * (-x / 2e6).exp() + 0.3 + noise + 0.03 * (x / 4e5).sin();
            y.push(v as f32);
        }
        let mut levels: Vec<Vec<[f32; 2]>> = Vec::new();
        // level 0 from raw
        let l0: Vec<[f32; 2]> = y
            .chunks(FANOUT)
            .map(|c| {
                let mut mn = f32::INFINITY;
                let mut mx = f32::NEG_INFINITY;
                for &v in c {
                    mn = mn.min(v);
                    mx = mx.max(v);
                }
                [mn, mx]
            })
            .collect();
        levels.push(l0);
        while levels.last().unwrap().len() > 64 {
            let prev = levels.last().unwrap();
            let next: Vec<[f32; 2]> = prev
                .chunks(FANOUT)
                .map(|c| c.iter().fold([f32::INFINITY, f32::NEG_INFINITY], |a, b| [a[0].min(b[0]), a[1].max(b[1])]))
                .collect();
            levels.push(next);
        }
        let top = levels.last().unwrap();
        let ymin = top.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
        let ymax = top.iter().map(|v| v[1]).fold(f32::NEG_INFINITY, f32::max);
        Series { y, levels, ymin, ymax }
    }

    /// min/max of y over index range [a, b) (clamped to data). Exact: uses whole buckets in the
    /// middle and recurses to finer levels at the ragged edges.
    pub fn range_minmax(&self, a: usize, b: usize) -> Option<[f32; 2]> {
        let a = a.min(N);
        let b = b.min(N);
        if a >= b {
            return None;
        }
        let mut acc = [f32::INFINITY, f32::NEG_INFINITY];
        self.minmax_rec(a, b, self.levels.len(), &mut acc);
        Some(acc)
    }

    fn minmax_rec(&self, a: usize, b: usize, level: usize, acc: &mut [f32; 2]) {
        // level L means bucket size FANOUT^L (L = 0 is raw)
        let mut lv = level;
        loop {
            if lv == 0 {
                for &v in &self.y[a..b] {
                    acc[0] = acc[0].min(v);
                    acc[1] = acc[1].max(v);
                }
                return;
            }
            let bs = FANOUT.pow(lv as u32);
            let first = a.div_ceil(bs);
            let last = b / bs;
            if first < last {
                for m in &self.levels[lv - 1][first..last] {
                    acc[0] = acc[0].min(m[0]);
                    acc[1] = acc[1].max(m[1]);
                }
                if a < first * bs {
                    self.minmax_rec(a, first * bs, lv - 1, acc);
                }
                if last * bs < b {
                    self.minmax_rec(last * bs, b, lv - 1, acc);
                }
                return;
            }
            lv -= 1;
        }
    }
}

/// View state: visible x range in sample-index space and a smoothed y range.
pub struct View {
    pub x0: f64,
    pub x1: f64,
    pub ylo: f32,
    pub yhi: f32,
    pub ylo_t: f32,
    pub yhi_t: f32,
}

impl View {
    pub fn full() -> Self {
        View { x0: 0.0, x1: N as f64, ylo: 0.0, yhi: 3.0, ylo_t: 0.0, yhi_t: 3.0 }
    }
    pub fn span(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn pan_px(&mut self, dx_px: f32, width_px: f32) {
        let d = -(dx_px as f64) * self.span() / width_px as f64;
        let span = self.span();
        let mut x0 = self.x0 + d;
        // keep at least 10 % of the view on the data
        x0 = x0.clamp(-0.9 * span, N as f64 - 0.1 * span);
        self.x0 = x0;
        self.x1 = x0 + span;
    }
    /// Zoom about a fraction `f` (0..1) of the width.
    pub fn zoom(&mut self, factor: f64, f: f64) {
        let span = self.span();
        let new_span = (span * factor).clamp(50.0, N as f64 * 1.5);
        let anchor = self.x0 + span * f;
        self.x0 = anchor - new_span * f;
        self.x1 = self.x0 + new_span;
    }
}

/// Nice tick step for a range.
pub fn nice_step(range: f64, target: usize) -> f64 {
    let raw = range / target.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    let m = if n < 1.5 { 1.0 } else if n < 3.0 { 2.0 } else if n < 7.0 { 5.0 } else { 10.0 };
    m * mag
}

pub fn fmt_steps(v: f64, step: f64) -> String {
    let a = v.abs();
    if a >= 1e6 {
        let dec = if step >= 1e6 { 0 } else if step >= 1e5 { 1 } else { 2 };
        format!("{:.*}M", dec, v / 1e6)
    } else if a >= 1e3 {
        let dec = if step >= 1e3 { 0 } else { 1 };
        format!("{:.*}k", dec, v / 1e3)
    } else {
        format!("{:.0}", v)
    }
}
