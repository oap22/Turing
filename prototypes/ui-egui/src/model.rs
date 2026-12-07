//! Machine data from the mockup (`MACH`, `RUNS`), with its slow drift
//! (one step per second, integer values, 30 points of history).

use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Server,
    Cloud,
    Laptop,
}

pub struct Metric {
    pub name: &'static str,
    pub v: f32,
    pub unit: &'static str,
    pub max: f32,
    pub hist: VecDeque<f32>,
}

pub struct Proc {
    pub name: &'static str,
    pub what: &'static str,
    pub share: f32,
}

pub struct Machine {
    pub key: &'static str,
    pub icon: Icon,
    pub sub: &'static str,
    pub mem_total: u32,
    pub disk: f32,
    pub m: Vec<Metric>,
    pub procs: Vec<Proc>,
    pub jobs: &'static str,
    pub up: &'static str,
}

impl Machine {
    /// The detail line under each metric (the mockup's `m[4](v)`).
    pub fn detail(&self, i: usize) -> String {
        let v = self.m[i].v;
        match (self.key, i) {
            ("cthulhu", 0) => "RTX Spark".into(),
            ("cthulhu", 1) => format!("{}% of 128 GB unified", (v / 128.0 * 100.0).round()),
            ("cthulhu", 2) => if v > 80.0 { "Running hot".into() } else { "Peak 74 °C today".into() },
            ("cthulhu", 3) => format!("{} W under the 100 W cap", (100.0 - v).max(0.0)),
            ("rosie", 0) => "Across 8 nodes".into(),
            ("rosie", 1) => if v > 0.0 { format!("Next starts in about {} min", v * 2.0) } else { "Queue empty".into() },
            ("rosie", 2) => "Of 4 TB across nodes".into(),
            ("rosie", 3) => format!("/scratch {:.1} of 2.5 TB", v * 2.5 / 100.0),
            ("nyarlathotep", 0) => "M3 Pro · 12 cores".into(),
            ("nyarlathotep", 1) => format!("{}% of 36 GB", (v / 36.0 * 100.0).round()),
            ("nyarlathotep", 2) => "On power, charging".into(),
            ("nyarlathotep", 3) => "Cool".into(),
            _ => String::new(),
        }
    }
    /// "77%" or "28/32" style short value (the mockup's `mval`).
    pub fn short(&self) -> String {
        let m = &self.m[0];
        if m.unit == "%" { format!("{}%", m.v) } else { format!("{}{}", m.v, m.unit) }
    }
    /// Header metric, e.g. "GPU 77%".
    pub fn head(&self) -> String {
        let m = &self.m[0];
        format!("{} {}{}", m.name, m.v, m.unit)
    }
}

fn metric(name: &'static str, v: f32, unit: &'static str, max: f32) -> Metric {
    Metric { name, v, unit, max, hist: std::iter::repeat_n(v, 30).collect() }
}
fn proc_(name: &'static str, what: &'static str, share: f32) -> Proc {
    Proc { name, what, share }
}

pub fn machines() -> Vec<Machine> {
    vec![
        Machine {
            key: "cthulhu",
            icon: Icon::Server,
            sub: "RTX Spark · 128 GB",
            mem_total: 128,
            disk: 41.0,
            m: vec![metric("GPU", 78.0, "%", 100.0), metric("Memory", 61.0, "GB", 128.0), metric("Temp", 71.0, "°C", 95.0), metric("Power", 88.0, "W", 100.0)],
            procs: vec![proc_("carry4x-s3", "train.py", 41.0), proc_("carry4x-s5", "train.py", 38.0), proc_("turingd", "Turing daemon", 1.0)],
            jobs: "15 runs",
            up: "12 days",
        },
        Machine {
            key: "rosie",
            icon: Icon::Cloud,
            sub: "Slurm · 8 nodes",
            mem_total: 4096,
            disk: 71.0,
            m: vec![metric("GPUs busy", 27.0, "/32", 32.0), metric("Queue", 4.0, "jobs", 12.0), metric("Memory", 58.0, "%", 100.0), metric("Disk", 71.0, "%", 100.0)],
            procs: vec![proc_("tok-unigram-s2", "node03 · 2 GPUs", 92.0), proc_("tok-unigram-s3", "node05 · 2 GPUs", 88.0), proc_("hf-eval", "node01 · another user", 64.0)],
            jobs: "6 runs",
            up: "31 days",
        },
        Machine {
            key: "nyarlathotep",
            icon: Icon::Laptop,
            sub: "MacBook · no GPU",
            mem_total: 36,
            disk: 58.0,
            m: vec![metric("CPU", 22.0, "%", 100.0), metric("Memory", 14.0, "GB", 36.0), metric("Battery", 84.0, "%", 100.0), metric("Temp", 44.0, "°C", 100.0)],
            procs: vec![proc_("ghostty", "Terminal", 3.0), proc_("turing", "Turing client", 1.0)],
            jobs: "no runs",
            up: "2 days",
        },
    ]
}

/// The mockup's seeded `rnd()` (Park-Miller), so the drift looks the same kind of random.
pub struct Lcg(pub u64);
impl Lcg {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0 * 16807 % 2147483647;
        self.0 as f32 / 2147483647.0
    }
}

/// One drift step (the mockup's 1 s interval).
pub fn drift(ms: &mut [Machine], r: &mut Lcg) {
    for m in ms.iter_mut() {
        for q in &mut m.procs {
            if q.share > 5.0 {
                q.share = (q.share + ((r.next() - 0.5) * 4.0).round()).clamp(5.0, 99.0);
            }
        }
    }
    for m in ms.iter_mut() {
        for x in &mut m.m {
            let step = if matches!(x.unit, "%" | "°C" | "W") { 5.0 } else { 2.0 };
            let mut v = (x.v + (r.next() - 0.5) * step).round().max(1.0);
            v = v.min(if x.unit == "%" { 99.0 } else { x.max });
            x.v = v;
            x.hist.push_back(v);
            x.hist.pop_front();
        }
    }
}

/// A row in the Runs pane.
pub struct RunRow {
    pub name: String,
    pub arm: Option<usize>,
    pub seed: usize,
    pub running: bool,
    pub p: f32,
    pub v: f32,
}

/// The mockup's `machineRuns()`: cthulhu has 3 arms x 5 seeds; rosie has `RUNS.rosie`.
pub fn machine_runs(machine: &str, series: &crate::chart::Series) -> Vec<RunRow> {
    use crate::chart::{ARMS, LEN, N, SEEDS};
    match machine {
        "cthulhu" => (0..ARMS.len())
            .flat_map(|a| {
                (0..SEEDS).map(move |i| RunRow {
                    name: format!("{}-s{}", ARMS[a], i + 1),
                    arm: Some(a),
                    seed: i,
                    running: LEN[a] < N,
                    p: LEN[a] as f32 / N as f32,
                    v: series.score(a, i),
                })
            })
            .collect(),
        "rosie" => ["tok-bpe-s1", "tok-bpe-s2", "tok-bpe-s3", "tok-unigram-s1", "tok-unigram-s2", "tok-unigram-s3"]
            .iter()
            .enumerate()
            .map(|(i, n)| RunRow { name: n.to_string(), arm: None, seed: 0, running: i >= 4, p: if i < 4 { 1.0 } else { 0.6 }, v: 0.4 + i as f32 * 0.01 })
            .collect(),
        _ => vec![],
    }
}
