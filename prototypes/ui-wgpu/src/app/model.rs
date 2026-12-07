//! Fake machine data, copied from the mockup's MACH / RUNS tables, with the mockup's 1 s drift.

use super::chart::{xorshift, Series, ARMS, N, SEEDS};
use std::collections::VecDeque;

pub struct Metric {
    pub name: &'static str,
    pub val: f32,
    pub unit: &'static str,
    pub max: f32,
}

pub struct Proc {
    pub name: &'static str,
    pub what: &'static str,
    pub share: f32,
}

pub struct Mach {
    pub name: &'static str,
    /// 0 server, 1 cloud, 2 laptop
    pub icon: u8,
    pub sub: &'static str,
    pub m: [Metric; 4],
    pub procs: Vec<Proc>,
    pub jobs: &'static str,
    pub up: &'static str,
    /// memory total GiB (btop)
    pub mt: u32,
    pub disk: f32,
    pub hist: [VecDeque<f32>; 4],
    /// 0 = built in, 1 = added GPU machine, 2 = added CPU machine (ADD-04)
    pub kind: u8,
    /// round trip shown in Settings › Machines
    pub rtt: &'static str,
}

fn mk(name: &'static str, val: f32, unit: &'static str, max: f32) -> Metric {
    Metric { name, val, unit, max }
}
fn pr(name: &'static str, what: &'static str, share: f32) -> Proc {
    Proc { name, what, share }
}

impl Mach {
    /// The detail line under a metric (the mockup's m[4] functions).
    pub fn detail(&self, i: usize) -> String {
        let v = self.m[i].val;
        match (self.kind, i) {
            (1, 0) => return "Idle, ready for jobs".into(),
            (1, 1) => return format!("{:.0}% of 64 GB", v / 64.0 * 100.0),
            (1, 2) => return "Cool".into(),
            (1, 3) => return "Mostly idle".into(),
            (2, 0) => return "4 cores".into(),
            (2, 1) => return format!("{:.0}% of 8 GB", v / 8.0 * 100.0),
            (2, 2) => return "Cool".into(),
            (2, 3) => return "64 GB SD card".into(),
            _ => {}
        }
        match (self.name, i) {
            ("cthulhu", 0) => "RTX Spark".into(),
            ("cthulhu", 1) => format!("{:.0}% of 128 GB unified", v / 128.0 * 100.0),
            ("cthulhu", 2) => if v > 80.0 { "Running hot".into() } else { "Peak 74 °C today".into() },
            ("cthulhu", 3) => format!("{:.0} W under the 100 W cap", (100.0 - v).max(0.0)),
            ("rosie", 0) => "Across 8 nodes".into(),
            ("rosie", 1) => if v > 0.0 { format!("Next starts in about {:.0} min", v * 2.0) } else { "Queue empty".into() },
            ("rosie", 2) => "Of 4 TB across nodes".into(),
            ("rosie", 3) => format!("/scratch {:.1} of 2.5 TB", v * 2.5 / 100.0),
            (_, 0) => "M3 Pro · 12 cores".into(),
            (_, 1) => format!("{:.0}% of 36 GB", v / 36.0 * 100.0),
            (_, 2) => "On power, charging".into(),
            _ => "Cool".into(),
        }
    }
    /// "77%", "28/32": the machine bar value.
    pub fn mval(&self) -> String {
        let m = &self.m[0];
        format!("{:.0}{}", m.val, m.unit)
    }
    /// "GPU 77%": the section header metric.
    pub fn head(&self) -> String {
        let m = &self.m[0];
        format!("{} {:.0}{}", m.name, m.val, m.unit)
    }
}

pub struct RunRow {
    pub name: String,
    /// arm index (cthulhu only)
    pub arm: Option<usize>,
    pub seed: usize,
    /// true = running (yellow), false = done (green)
    pub running: bool,
    pub progress: f32,
    pub val: f32,
}

pub struct World {
    pub machs: Vec<Mach>,
    rng: u64,
    pub next_tick: f64,
    /// Chart/Runs selection (mockup `ctx`): compared arm (1 or 2) and seed.
    pub arm: usize,
    pub seed: usize,
    /// steps done per arm (carry4x is still running, like the mockup's len.carry4x = 150/200)
    pub len: [usize; 3],
    /// mem-carry is waiting on Owen: "Batch cap reached. Continue?"
    pub ask: bool,
    pub next_len_tick: f64,
    pub series: Series,
    /// btop net history per machine
    pub net: Vec<VecDeque<f32>>,
    pub tick_no: u64,
}

impl World {
    pub fn new() -> Self {
        let machs = vec![
            Mach {
                name: "cthulhu",
                icon: 0,
                sub: "RTX Spark · 128 GB",
                m: [mk("GPU", 78.0, "%", 100.0), mk("Memory", 61.0, "GB", 128.0), mk("Temp", 71.0, "°C", 95.0), mk("Power", 88.0, "W", 100.0)],
                procs: vec![pr("carry4x-s3", "train.py", 41.0), pr("carry4x-s5", "train.py", 38.0), pr("turingd", "Turing daemon", 1.0)],
                jobs: "15 runs",
                up: "12 days",
                mt: 128,
                disk: 41.0,
                hist: Default::default(),
                kind: 0,
                rtt: "9 ms",
            },
            Mach {
                name: "rosie",
                icon: 4,
                sub: "Slurm · 8 nodes",
                m: [mk("GPUs busy", 27.0, "/32", 32.0), mk("Queue", 4.0, "jobs", 12.0), mk("Memory", 58.0, "%", 100.0), mk("Disk", 71.0, "%", 100.0)],
                procs: vec![pr("tok-unigram-s2", "node03 · 2 GPUs", 92.0), pr("tok-unigram-s3", "node05 · 2 GPUs", 88.0), pr("hf-eval", "node01 · another user", 64.0)],
                jobs: "6 runs",
                up: "31 days",
                mt: 4096,
                disk: 71.0,
                hist: Default::default(),
                kind: 0,
                rtt: "24 ms",
            },
            Mach {
                name: "nyarlathotep",
                icon: 3,
                sub: "MacBook · no GPU",
                m: [mk("CPU", 22.0, "%", 100.0), mk("Memory", 14.0, "GB", 36.0), mk("Battery", 84.0, "%", 100.0), mk("Temp", 44.0, "°C", 100.0)],
                procs: vec![pr("ghostty", "Terminal", 3.0), pr("turing", "Turing client", 1.0)],
                jobs: "no runs",
                up: "2 days",
                mt: 36,
                disk: 58.0,
                hist: Default::default(),
                kind: 0,
                rtt: "local",
            },
        ];
        let mut w = World {
            machs,
            rng: 0xC0FFEE_1234_5678,
            next_tick: 1.0,
            arm: 1,
            seed: 0,
            len: [N, N, N * 3 / 4],
            ask: true,
            next_len_tick: 0.7,
            series: Series::generate(),
            net: Vec::new(),
            tick_no: 0,
        };
        for m in &mut w.machs {
            for i in 0..4 {
                m.hist[i] = std::iter::repeat_n(m.m[i].val, 30).collect();
            }
        }
        for _ in 0..3 {
            let mut v = VecDeque::new();
            for i in 0..240 {
                let r = w.rnd();
                v.push_back(4.0 + 3.0 * (i as f32 / 7.0).sin() + r * 2.0);
            }
            w.net.push(v);
        }
        w
    }

    /// ADD-04: add a machine. `sub` is "source · what" (the source is dropped). Names are
    /// leaked to `&'static str` (a handful per run). Returns its index.
    pub fn add_machine(&mut self, name: &str, sub: &str, icon: u8, gpu: bool) -> usize {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let parts: Vec<&str> = sub.split(" · ").collect();
        let short = if parts.len() > 1 { parts[1..].join(" · ") } else { sub.to_string() };
        let m = if gpu {
            [mk("GPU", 12.0, "%", 100.0), mk("Memory", 9.0, "GB", 64.0), mk("Temp", 41.0, "°C", 95.0), mk("Power", 60.0, "W", 450.0)]
        } else {
            [mk("CPU", 8.0, "%", 100.0), mk("Memory", 2.0, "GB", 8.0), mk("Temp", 48.0, "°C", 90.0), mk("Disk", 30.0, "%", 100.0)]
        };
        let mut mach = Mach {
            name: leak(name.to_string()),
            icon,
            sub: leak(short),
            m,
            procs: vec![pr("turingd", "Turing daemon", 1.0)],
            jobs: "no runs yet",
            up: "just now",
            mt: if gpu { 64 } else { 8 },
            disk: 20.0,
            hist: Default::default(),
            kind: if gpu { 1 } else { 2 },
            rtt: if gpu { "14 ms" } else { "31 ms" },
        };
        for i in 0..4 {
            mach.hist[i] = std::iter::repeat_n(mach.m[i].val, 30).collect();
        }
        self.machs.push(mach);
        let mut v = VecDeque::new();
        for i in 0..240 {
            let r = self.rnd();
            v.push_back(2.0 + 1.5 * (i as f32 / 7.0).sin() + r);
        }
        self.net.push(v);
        self.machs.len() - 1
    }

    /// uniform [0, 1)
    pub fn rnd(&mut self) -> f32 {
        ((xorshift(&mut self.rng) >> 40) as f32) / (1u64 << 24) as f32
    }

    /// The mockup's 1 s drift: integer random walk per metric, proc shares wobble, 30-point history.
    pub fn tick(&mut self) {
        self.tick_no += 1;
        for mi in 0..self.machs.len() {
            for i in 0..self.machs[mi].procs.len() {
                let r = self.rnd();
                let q = &mut self.machs[mi].procs[i];
                if q.share > 5.0 {
                    q.share = (q.share + ((r - 0.5) * 4.0).round()).clamp(5.0, 99.0);
                }
            }
            for i in 0..4 {
                let r = self.rnd();
                let m = &mut self.machs[mi].m[i];
                let step = if matches!(m.unit, "%" | "°C" | "W") { 5.0 } else { 2.0 };
                m.val = (m.val + ((r - 0.5) * step).round()).max(1.0);
                m.val = m.val.min(if m.unit == "%" { 99.0 } else { m.max });
                let v = m.val;
                let h = &mut self.machs[mi].hist[i];
                h.push_back(v);
                h.pop_front();
            }
            let r = self.rnd();
            let n = &mut self.net[mi];
            let last = *n.back().unwrap();
            n.push_back((last + (r - 0.5) * 3.0).max(0.5));
            n.pop_front();
        }
    }

    /// carry4x keeps training: +1 mockup step (5000 of ours) every 0.7 s, like the mockup.
    pub fn tick_len(&mut self) -> bool {
        if self.len[2] < N {
            self.len[2] = (self.len[2] + 5000).min(N);
            true
        } else {
            false
        }
    }

    /// The mockup's machineRuns().
    pub fn runs(&self, mach: usize) -> Vec<RunRow> {
        match self.machs[mach].name {
            "cthulhu" => {
                let mut v = Vec::new();
                for (a, an) in ARMS.iter().enumerate() {
                    for s in 0..SEEDS {
                        v.push(RunRow {
                            name: format!("{}-s{}", an, s + 1),
                            arm: Some(a),
                            seed: s,
                            running: self.len[a] < N,
                            progress: self.len[a] as f32 / N as f32,
                            val: self.series.score(a, s, self.len[a]),
                        });
                    }
                }
                v
            }
            "rosie" => ["tok-bpe-s1", "tok-bpe-s2", "tok-bpe-s3", "tok-unigram-s1", "tok-unigram-s2", "tok-unigram-s3"]
                .iter()
                .enumerate()
                .map(|(i, n)| RunRow { name: n.to_string(), arm: None, seed: 0, running: i >= 4, progress: if i < 4 { 1.0 } else { 0.6 }, val: 0.4 + i as f32 * 0.01 })
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// Smallest gain worth having (the dashed line on the Batch pane).
pub const MDE: f32 = 0.02;

/// The mockup's stats(): per-seed difference from control, mean, 95 % CI (t, 4 df), verdict.
pub struct Stats {
    pub d: [f32; SEEDS],
    pub m: f32,
    pub lo: f32,
    pub hi: f32,
    pub verdict: &'static str,
    /// 0 ok, 1 running, 2 mute
    pub tone: u8,
}

impl World {
    pub fn stats(&self, a: usize) -> Stats {
        let mut d = [0.0f32; SEEDS];
        for (i, x) in d.iter_mut().enumerate() {
            *x = self.series.score(a, i, self.len[a]) - self.series.score(0, i, self.len[0]);
        }
        let m = d.iter().sum::<f32>() / SEEDS as f32;
        let sd = (d.iter().map(|x| (x - m).powi(2)).sum::<f32>() / (SEEDS - 1) as f32).sqrt();
        let h = 2.776 * sd / (SEEDS as f32).sqrt();
        let (verdict, tone) = if self.len[a] < N {
            ("Running", 1)
        } else if m - h > 0.0 {
            ("Better", 0)
        } else if m + h < MDE {
            ("No real gain", 2)
        } else {
            ("Not sure yet", 2)
        };
        Stats { d, m, lo: m - h, hi: m + h, verdict, tone }
    }
}
