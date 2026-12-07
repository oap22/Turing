//! Machine data from the mockup (`MACH`, `RUNS`), with its slow drift
//! (one step per second, integer values, 30 points of history).

use std::collections::VecDeque;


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
    /// memory column (the mockup's 4th field, shown at L size)
    pub mem: &'static str,
}

pub struct Machine {
    pub key: &'static str,
    pub icon: &'static str,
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
        let mx = self.m[i].max;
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
            // added machines (the mockup's `addMachine`)
            (_, 0) if self.m[0].name == "GPU" => "Idle, ready for jobs".into(),
            (_, 0) => "4 cores".into(),
            (_, 1) => format!("{}% of {} GB", (v / mx * 100.0).round(), mx),
            (_, 2) => "Cool".into(),
            (_, 3) if self.m[3].name == "Power" => "Mostly idle".into(),
            (_, 3) => "64 GB SD card".into(),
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
    let mem = match name {
        "carry4x-s3" => "12 GB",
        "carry4x-s5" => "11 GB",
        "turingd" => "0.2 GB",
        "tok-unigram-s2" => "31 GB",
        "tok-unigram-s3" => "30 GB",
        "hf-eval" => "18 GB",
        "ghostty" => "0.4 GB",
        "turing" => "0.3 GB",
        _ => "0.1 GB",
    };
    Proc { name, what, share, mem }
}

pub fn machines() -> Vec<Machine> {
    vec![
        Machine {
            key: "cthulhu",
            icon: "server",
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
            icon: "cloud",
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
            icon: "laptop",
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
    use crate::chart::{ARMS, N, SEEDS, len};
    match machine {
        "cthulhu" => (0..ARMS.len())
            .flat_map(|a| {
                (0..SEEDS).map(move |i| RunRow {
                    name: format!("{}-s{}", ARMS[a], i + 1),
                    arm: Some(a),
                    seed: i,
                    running: len(a) < N,
                    p: len(a) as f32 / N as f32,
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

/// Round-trip times shown in the machine-bar tooltips (`RTT`).
pub fn rtt(key: &str) -> &'static str {
    match key {
        "cthulhu" => "9 ms",
        "rosie" => "24 ms",
        "nyarlathotep" => "local",
        _ => RTT_EXTRA.with(|r| r.borrow().iter().find(|x| x.0 == key).map(|x| x.1).unwrap_or("14 ms")),
    }
}
thread_local! {
    static RTT_EXTRA: std::cell::RefCell<Vec<(String, &'static str)>> = const { std::cell::RefCell::new(vec![]) };
}

/// The machine icons you can pick (`MICONS`).
pub const MICONS: [(&str, &str); 8] = [
    ("server", "Server"),
    ("chip", "GPU box"),
    ("monitor", "Desktop"),
    ("laptop", "Laptop"),
    ("cloud", "Cluster or cloud"),
    ("box", "Container or small board"),
    ("rocket", "Rocket"),
    ("zap", "Zap"),
];

/// Hosts found on Tailscale and in ~/.ssh/config (`FOUND`): host, where, icon, kind.
pub const FOUND: [(&str, &str, &str, &str); 3] = [
    ("yog-sothoth", "Tailscale · RTX 4090 desktop", "monitor", "gpu"),
    ("lambda-h100", "~/.ssh/config · 1× H100", "cloud", "gpu"),
    ("pi5", "Tailscale · Raspberry Pi 5", "box", "cpu"),
];

/// The mockup's `addMachine`: a new GPU or CPU machine with idle metrics.
pub fn new_machine(key: &str, sub: &str, icon: &'static str, gpu: bool) -> Machine {
    let key: &'static str = Box::leak(key.to_string().into_boxed_str());
    let s = sub.split(" · ").skip(1).collect::<Vec<_>>().join(" · ");
    let sub: &'static str = Box::leak((if s.is_empty() { sub.to_string() } else { s }).into_boxed_str());
    RTT_EXTRA.with(|r| r.borrow_mut().push((key.to_string(), if gpu { "14 ms" } else { "31 ms" })));
    Machine {
        key,
        icon,
        sub,
        mem_total: if gpu { 64 } else { 8 },
        disk: 20.0,
        m: if gpu {
            vec![metric("GPU", 12.0, "%", 100.0), metric("Memory", 9.0, "GB", 64.0), metric("Temp", 41.0, "°C", 95.0), metric("Power", 60.0, "W", 450.0)]
        } else {
            vec![metric("CPU", 8.0, "%", 100.0), metric("Memory", 2.0, "GB", 8.0), metric("Temp", 48.0, "°C", 90.0), metric("Disk", 30.0, "%", 100.0)]
        },
        procs: vec![proc_("turingd", "Turing daemon", 1.0)],
        jobs: "no runs yet",
        up: "just now",
    }
}

/// Agent CLIs (`AGENTS`, `AGSTAT`): id, name, command, glyph, ANSI colour, status.
pub const AGENTS: [(&str, &str, &str, &str, usize, &str); 5] = [
    ("claude", "Claude Code", "claude", "✻", 3, "Skill and MCP tools installed"),
    ("codex", "Codex", "codex", ">_", 6, "Skill and MCP tools installed"),
    ("pi", "pi", "pi", "π", 5, "Instructions and the turing CLI"),
    ("opencode", "opencode", "opencode", "◧", 4, "AGENTS.md and MCP tools"),
    ("antigravity", "Antigravity", "antigravity", "▲", 2, "Not found on this Mac"),
];
pub fn agent(id: &str) -> (&'static str, &'static str, &'static str, &'static str, usize, &'static str) {
    *AGENTS.iter().find(|a| a.0 == id).unwrap_or(&AGENTS[0])
}

/// New-pane kinds (`PKINDS`): id, name, icon, description.
pub const PKINDS: [(&str, &str, &str, &str); 8] = [
    ("health", "Health", "gauge", "GPU, memory, temperature and power at a glance"),
    ("btop", "btop", "term", "Runs btop on the machine in a terminal"),
    ("term", "Terminal", "term", "A shell on the machine"),
    ("claude", "Agent", "sparkle", "Claude Code, Codex, pi, opencode or Antigravity, pointed at the loop"),
    ("runs", "Runs", "list", "Runs on the machine, with progress"),
    ("chart", "Chart", "chart", "The linked run against control"),
    ("batch", "Batch", "grid", "Each arm against control, one dot per seed"),
    ("state", "State", "pulse", "What is happening, in one sentence"),
];

/// Does this machine have runs (run panes are allowed in its sections)?
pub fn has_runs(machine: &str) -> bool {
    matches!(machine, "cthulhu" | "rosie")
}
const ROSIE_RUNS: [&str; 6] = ["tok-bpe-s1", "tok-bpe-s2", "tok-bpe-s3", "tok-unigram-s1", "tok-unigram-s2", "tok-unigram-s3"];
/// The run names on a machine, in Runs-pane order.
pub fn run_names(machine: &str) -> Vec<String> {
    use crate::chart::{ARMS, SEEDS};
    match machine {
        "cthulhu" => (0..ARMS.len()).flat_map(|a| (0..SEEDS).map(move |i| format!("{}-s{}", ARMS[a], i + 1))).collect(),
        "rosie" => ROSIE_RUNS.iter().map(|s| s.to_string()).collect(),
        _ => vec![],
    }
}
pub fn run_name(machine: &str, row: usize) -> String {
    run_names(machine).get(row).cloned().unwrap_or_else(|| "run".into())
}
