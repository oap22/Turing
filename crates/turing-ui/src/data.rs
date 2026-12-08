//! The mockup's `MACH` and `RUNS` tables (docs/design/mockups/shell.html), with the
//! same slow drift: once a second every metric takes a small random step and each
//! sparkline keeps 30 points of history.

use crate::chart::{self, Series};
use crate::theme::{BAD, C3, Icon, OK, RUN};
use std::collections::VecDeque;

pub const NAMES: [&str; 3] = ["cthulhu", "rosie", "nyarlathotep"];

thread_local! {
    /// Machine names by index, including machines added at runtime (ADD-04).
    static MNAMES: std::cell::RefCell<Vec<&'static str>> = std::cell::RefCell::new(NAMES.to_vec());
}
pub fn mname(m: usize) -> &'static str {
    MNAMES.with(|v| v.borrow().get(m).copied().unwrap_or("?"))
}
/// The machine with this name, if the app knows it.
pub fn machine_index(name: &str) -> Option<usize> {
    MNAMES.with(|v| v.borrow().iter().position(|n| *n == name))
}
pub fn set_mnames(ms: &[Machine]) {
    MNAMES.with(|v| *v.borrow_mut() = ms.iter().map(|m| m.name).collect());
}

/// The mockup's `AGENTS` / `AGSTAT`: id, name, command, glyph, ANSI colour, install status.
pub const AGENTS: [(&str, &str, &str, &str, usize, &str); 5] = [
    ("claude", "Claude Code", "claude", "✻", 3, "Skill and MCP tools installed"),
    ("codex", "Codex", "codex", ">_", 6, "Skill and MCP tools installed"),
    ("pi", "pi", "pi", "π", 5, "Instructions and the turing CLI"),
    ("opencode", "opencode", "opencode", "◧", 4, "AGENTS.md and MCP tools"),
    ("antigravity", "Antigravity", "antigravity", "▲", 2, "Not found on this Mac"),
];
pub fn agent_idx(id: &str) -> usize {
    AGENTS.iter().position(|a| a.0 == id).unwrap_or(0)
}

/// The mockup's `FOUND`: hosts discoverable on Tailscale and in ~/.ssh/config (name, sub, icon, gpu).
pub const FOUND: [(&str, &str, Icon, bool); 3] = [
    ("yog-sothoth", "Tailscale · RTX 4090 desktop", Icon::Monitor, true),
    ("lambda-h100", "~/.ssh/config · 1× H100", Icon::Cloud, true),
    ("pi5", "Tailscale · Raspberry Pi 5", Icon::Box, false),
];
pub const HIST: usize = 30;

pub struct Metric {
    pub name: &'static str,
    pub val: f32,
    pub unit: &'static str,
    pub max: f32,
    pub detail: fn(f32) -> String,
}

pub struct Machine {
    pub name: &'static str,
    pub icon: Icon,
    /// "RTX Spark · 128 GB" (the mockup's `MACH[k].sub`) and round-trip time
    pub sub: &'static str,
    pub rtt: &'static str,
    /// init.lua host line (`MLUA`)
    pub lua: String,
    pub m: Vec<Metric>,
    pub hist: Vec<VecDeque<f32>>,
    /// (name, where, share %, mem)
    pub procs: Vec<(&'static str, &'static str, f32)>,
    pub jobs: &'static str,
    pub up: &'static str,
    /// memory total (GiB) and disk % for btop
    pub mt: u32,
    pub disk: f32,
}

impl Machine {
    /// "77%" / "28/32" / "20%": the machine bar's one metric.
    pub fn short(&self) -> String {
        let m = &self.m[0];
        format!("{}{}", m.val, if m.unit == "%" { "%" } else { m.unit })
    }
    /// "GPU 77%" / "GPUs busy 28/32": the section header metric.
    pub fn head(&self) -> String {
        let m = &self.m[0];
        format!("{} {}{}", m.name, m.val, m.unit)
    }
}

fn metric(name: &'static str, val: f32, unit: &'static str, max: f32, detail: fn(f32) -> String) -> Metric {
    Metric { name, val, unit, max, detail }
}

pub fn machines() -> Vec<Machine> {
    let mk = |name, icon, m: Vec<Metric>, procs, jobs, up, mt, disk| {
        let hist = m.iter().map(|x: &Metric| std::iter::repeat_n(x.val, HIST).collect()).collect();
        let (sub, rtt, lua) = match name {
            "cthulhu" => ("RTX Spark · 128 GB", "9 ms", r#"host = "cthulhu", gpu = true, launch = "ask""#),
            "rosie" => ("Slurm · 8 nodes", "24 ms", r#"host = "rosie", scheduler = "slurm", launch = "off""#),
            _ => ("MacBook · no GPU", "local", r#"host = "localhost", launch = "off""#),
        };
        Machine { name, icon, sub, rtt, lua: lua.into(), m, hist, procs, jobs, up, mt, disk }
    };
    vec![
        mk(
            "cthulhu",
            Icon::Server,
            vec![
                metric("GPU", 78., "%", 100., |_| "RTX Spark".into()),
                metric("Memory", 61., "GB", 128., |v| format!("{}% of 128 GB unified", (v / 128. * 100.).round())),
                metric("Temp", 71., "°C", 95., |v| if v > 80. { "Running hot".into() } else { "Peak 74 °C today".into() }),
                metric("Power", 88., "W", 100., |v| format!("{} W under the 100 W cap", (100. - v).max(0.))),
            ],
            vec![("carry4x-s3", "train.py", 41.), ("carry4x-s5", "train.py", 38.), ("turingd", "Turing daemon", 1.)],
            "15 runs",
            "12 days",
            128,
            41.,
        ),
        mk(
            "rosie",
            Icon::Cloud,
            vec![
                metric("GPUs busy", 27., "/32", 32., |_| "Across 8 nodes".into()),
                metric("Queue", 4., "jobs", 12., |v| if v > 0. { format!("Next starts in about {} min", v * 2.) } else { "Queue empty".into() }),
                metric("Memory", 58., "%", 100., |_| "Of 4 TB across nodes".into()),
                metric("Disk", 71., "%", 100., |v| format!("/scratch {:.1} of 2.5 TB", v * 2.5 / 100.)),
            ],
            vec![("tok-unigram-s2", "node03 · 2 GPUs", 92.), ("tok-unigram-s3", "node05 · 2 GPUs", 88.), ("hf-eval", "node01 · another user", 64.)],
            "6 runs",
            "31 days",
            4096,
            71.,
        ),
        mk(
            "nyarlathotep",
            Icon::Laptop,
            vec![
                metric("CPU", 22., "%", 100., |_| "M3 Pro · 12 cores".into()),
                metric("Memory", 14., "GB", 36., |v| format!("{}% of 36 GB", (v / 36. * 100.).round())),
                metric("Battery", 84., "%", 100., |_| "On power, charging".into()),
                metric("Temp", 44., "°C", 100., |_| "Cool".into()),
            ],
            vec![("ghostty", "Terminal", 3.), ("turing", "Turing client", 1.)],
            "no runs",
            "2 days",
            36,
            58.,
        ),
    ]
}

/// The mockup's `addMachine()`: a new host with idle metrics.
pub fn new_machine(name: &str, sub: &str, icon: Icon, gpu: bool) -> Machine {
    let name: &'static str = Box::leak(name.to_string().into_boxed_str());
    let sub_short = sub.split(" · ").skip(1).collect::<Vec<_>>().join(" · ");
    let sub: &'static str = Box::leak(if sub_short.is_empty() { sub.to_string() } else { sub_short }.into_boxed_str());
    let m = if gpu {
        vec![
            metric("GPU", 12., "%", 100., |_| "Idle, ready for jobs".into()),
            metric("Memory", 9., "GB", 64., |v| format!("{}% of 64 GB", (v / 64. * 100.).round())),
            metric("Temp", 41., "°C", 95., |_| "Cool".into()),
            metric("Power", 60., "W", 450., |_| "Mostly idle".into()),
        ]
    } else {
        vec![
            metric("CPU", 8., "%", 100., |_| "4 cores".into()),
            metric("Memory", 2., "GB", 8., |v| format!("{}% of 8 GB", (v / 8. * 100.).round())),
            metric("Temp", 48., "°C", 90., |_| "Cool".into()),
            metric("Disk", 30., "%", 100., |_| "64 GB SD card".into()),
        ]
    };
    let hist = m.iter().map(|x: &Metric| std::iter::repeat_n(x.val, HIST).collect()).collect();
    Machine {
        name,
        icon,
        sub,
        rtt: if gpu { "14 ms" } else { "31 ms" },
        lua: format!(r#"host = "{name}", launch = "ask""#),
        m,
        hist,
        procs: vec![("turingd", "Turing daemon", 1.)],
        jobs: "no runs yet",
        up: "just now",
        mt: if gpu { 64 } else { 8 },
        disk: 20.,
    }
}

/// The mockup's Park-Miller generator (`seed*16807 % 2147483647`).
pub struct Rnd(pub u64);
impl Rnd {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0 * 16807 % 2147483647;
        self.0 as f32 / 2147483647.0
    }
}

/// One drift step for every machine (the mockup's 1 s interval).
pub fn drift(ms: &mut [Machine], r: &mut Rnd) {
    for mach in ms.iter_mut() {
        for p in &mut mach.procs {
            if p.2 > 5. {
                p.2 = (p.2 + ((r.next() - 0.5) * 4.).round()).clamp(5., 99.);
            }
        }
        for (i, m) in mach.m.iter_mut().enumerate() {
            let step = if matches!(m.unit, "%" | "°C" | "W") { 5. } else { 2. };
            m.val = (m.val + ((r.next() - 0.5) * step).round()).max(1.);
            m.val = m.val.min(if m.unit == "%" { 99. } else { m.max });
            let h = &mut mach.hist[i];
            h.push_back(m.val);
            if h.len() > HIST {
                h.pop_front();
            }
        }
    }
}

/// The mockup's `lvl()`: warn colours for Memory/Temp/Power/Disk, `--c3` otherwise.
pub fn lvl(f: f32, name: &str) -> u32 {
    let warn = ["Memory", "Temp", "Power", "Disk"].iter().any(|w| name.contains(w));
    if !warn {
        C3
    } else if f < 0.7 {
        OK
    } else if f < 0.9 {
        RUN
    } else {
        BAD
    }
}

#[derive(Clone)]
pub struct RunRow {
    pub name: String,
    /// (arm, seed index) for cthulhu's arms; None for other machines' runs
    pub arm: Option<(usize, usize)>,
    pub status: u32,
    pub progress: f32,
    pub value: f32,
}

/// The mockup's `machineRuns()`: cthulhu = 3 arms x 5 seeds, rosie = `RUNS.rosie`, others empty.
pub fn machine_runs(m: usize, s: &Series) -> Vec<RunRow> {
    match m {
        0 => (0..chart::ARMS.len())
            .flat_map(|a| {
                (0..chart::SEEDS).map(move |i| RunRow {
                    name: format!("{}-s{}", chart::ARMS[a], i + 1),
                    arm: Some((a, i)),
                    status: if chart::len(a) < chart::N { RUN } else { OK },
                    progress: chart::len(a) as f32 / chart::N as f32,
                    value: s.score(a, i),
                })
            })
            .collect(),
        1 => ["tok-bpe-s1", "tok-bpe-s2", "tok-bpe-s3", "tok-unigram-s1", "tok-unigram-s2", "tok-unigram-s3"]
            .iter()
            .enumerate()
            .map(|(i, n)| RunRow {
                name: n.to_string(),
                arm: None,
                status: if i < 4 { OK } else { RUN },
                progress: if i < 4 { 1.0 } else { 0.6 },
                value: 0.4 + i as f32 * 0.01,
            })
            .collect(),
        _ => vec![],
    }
}
