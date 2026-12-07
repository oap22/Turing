//! 1 Hz system collector: NVML (via /usr/lib/wsl/lib/libnvidia-ml.so.1), /proc, statvfs,
//! GPU memory glitch filter (SPEC section 5), and throttle hint.

use crate::adapters::SystemSample;
use crate::health::median_f64;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::Nvml;
use std::collections::VecDeque;
use std::ffi::CString;
use std::fs;
use std::path::Path;

const WSL_NVML_PATH: &str = "/usr/lib/wsl/lib/libnvidia-ml.so.1";

#[derive(Debug, Clone, Copy, Default)]
struct CpuTimes {
    total: u64,
    idle: u64,
}

pub struct GlitchFilter {
    /// Recent non-glitch (ts, mem_used_mb) samples (30 s window)
    recent_mem: VecDeque<(f64, f64)>,
    /// Start time of continuous low-memory streak
    low_since: Option<f64>,
    /// True once a low streak has lasted > 15 s (accepted as real)
    accepted_real: bool,
}

impl GlitchFilter {
    pub fn new() -> Self {
        Self {
            recent_mem: VecDeque::with_capacity(64),
            low_since: None,
            accepted_real: false,
        }
    }

    /// Evaluate a sample. Returns `(is_glitch, clear_prev_glitches_since)`.
    pub fn evaluate(&mut self, ts: f64, trainers_alive: bool, mem_used_mb: Option<f64>) -> (bool, Option<f64>) {
        // Evict entries older than 30 s
        while let Some(&(t, _)) = self.recent_mem.front() {
            if ts - t > 30.0 {
                self.recent_mem.pop_front();
            } else {
                break;
            }
        }

        let Some(mem) = mem_used_mb else {
            return (false, None);
        };
        if !trainers_alive {
            self.low_since = None;
            self.accepted_real = false;
            self.recent_mem.push_back((ts, mem));
            return (false, None);
        }

        let vals: Vec<f64> = self.recent_mem.iter().map(|&(_, v)| v).collect();
        let med = median_f64(&vals);

        if let Some(m) = med {
            if m > 1000.0 && mem < m * 0.5 && !self.accepted_real {
                let start = *self.low_since.get_or_insert(ts);
                if ts - start > 15.0 {
                    // Lasted > 15 s: accept as real and tell caller to clear prior glitch flags!
                    self.accepted_real = true;
                    self.recent_mem.clear();
                    self.recent_mem.push_back((ts, mem));
                    self.low_since = None;
                    return (false, Some(start));
                }
                return (true, None);
            }
        }

        self.low_since = None;
        self.accepted_real = false;
        self.recent_mem.push_back((ts, mem));
        (false, None)
    }
}

pub struct ThrottleTracker {
    /// Recent (ts, clock_mhz) over last 24 h (downsampled per minute to stay tiny)
    clock_peaks: VecDeque<(f64, f64)>,
    last_peak_record: f64,
    cur_bucket_max: f64,
    throttle_since: Option<f64>,
}

impl ThrottleTracker {
    pub fn new() -> Self {
        Self {
            clock_peaks: VecDeque::with_capacity(1500),
            last_peak_record: 0.0,
            cur_bucket_max: 0.0,
            throttle_since: None,
        }
    }

    pub fn evaluate(&mut self, ts: f64, util: Option<f64>, clock_mhz: Option<f64>) -> bool {
        let (Some(u), Some(clk)) = (util, clock_mhz) else {
            self.throttle_since = None;
            return false;
        };
        if clk > self.cur_bucket_max {
            self.cur_bucket_max = clk;
        }
        if ts - self.last_peak_record >= 60.0 {
            self.clock_peaks.push_back((ts, self.cur_bucket_max));
            self.cur_bucket_max = clk;
            self.last_peak_record = ts;
            while let Some(&(t, _)) = self.clock_peaks.front() {
                if ts - t > 86400.0 {
                    self.clock_peaks.pop_front();
                } else {
                    break;
                }
            }
        }
        let max_24h = self
            .clock_peaks
            .iter()
            .map(|&(_, c)| c)
            .fold(self.cur_bucket_max, f64::max);

        if max_24h > 200.0 && u > 80.0 && clk < max_24h * 0.90 {
            let since = *self.throttle_since.get_or_insert(ts);
            ts - since >= 30.0
        } else {
            self.throttle_since = None;
            false
        }
    }
}

pub struct SystemCollector {
    nvml: Option<Nvml>,
    nvml_logged_err: bool,
    prev_cpu_total: Option<CpuTimes>,
    prev_cpu_cores: Vec<CpuTimes>,
    pub glitch_filter: GlitchFilter,
    pub throttle_tracker: ThrottleTracker,
    disk_path: String,
    proc_buf: String,
    tick: u64,
    cached_temp: Option<f64>,
    cached_clock: Option<f64>,
    cached_energy: Option<u64>,
    cached_disk: (f64, f64),
    cached_load: (f64, f64, f64),
}

impl SystemCollector {
    pub fn new(disk_path: &Path) -> Self {
        let nvml = init_nvml().ok();
        let dp = disk_path.to_string_lossy().into_owned();
        let cached_disk = read_disk_statvfs(&dp);
        Self {
            nvml,
            nvml_logged_err: false,
            prev_cpu_total: None,
            prev_cpu_cores: Vec::new(),
            glitch_filter: GlitchFilter::new(),
            throttle_tracker: ThrottleTracker::new(),
            disk_path: dp,
            proc_buf: String::with_capacity(4096),
            tick: 0,
            cached_temp: None,
            cached_clock: None,
            cached_energy: None,
            cached_disk,
            cached_load: (0.0, 0.0, 0.0),
        }
    }

    /// Take one system snapshot. Returns `(sample, clear_glitches_since)`.
    pub fn sample(&mut self, ts: f64, running_trainers: u32) -> (SystemSample, Option<f64>) {
        self.tick = self.tick.wrapping_add(1);
        let (gpu_util, gpu_mem_used_mb, gpu_mem_total_mb, gpu_power_w, gpu_temp_c, gpu_clock_mhz, gpu_energy_mj, gpu_stale) =
            self.read_gpu();

        let (gpu_glitch, clear_since) =
            self.glitch_filter
                .evaluate(ts, running_trainers > 0, gpu_mem_used_mb);
        let gpu_throttle = self
            .throttle_tracker
            .evaluate(ts, gpu_util, gpu_clock_mhz);

        let (cpu_pct, cpu_cores) = self.read_cpu();
        if self.tick % 5 == 1 {
            self.cached_load = self.read_loadavg();
            self.cached_disk = read_disk_statvfs(&self.disk_path);
        }
        let (load_1m, load_5m, load_15m) = self.cached_load;
        let (ram_used_gb, ram_total_gb, swap_used_gb, swap_total_gb) = self.read_meminfo();
        let (disk_free_gb, disk_total_gb) = self.cached_disk;

        let sample = SystemSample {
            ts,
            gpu_util,
            gpu_mem_used_mb,
            gpu_mem_total_mb,
            gpu_power_w,
            gpu_temp_c,
            gpu_clock_mhz,
            gpu_energy_mj,
            gpu_glitch,
            gpu_throttle,
            gpu_stale,
            cpu_pct,
            cpu_cores,
            load_1m,
            load_5m,
            load_15m,
            ram_used_gb,
            ram_total_gb,
            swap_used_gb,
            swap_total_gb,
            disk_free_gb,
            disk_total_gb,
            running_trainers,
        };
        (sample, clear_since)
    }

    fn read_gpu(
        &mut self,
    ) -> (
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<u64>,
        bool,
    ) {
        if self.nvml.is_none() {
            match init_nvml() {
                Ok(n) => {
                    self.nvml = Some(n);
                    self.nvml_logged_err = false;
                }
                Err(e) => {
                    if !self.nvml_logged_err {
                        tracing::warn!("NVML unavailable: {e}");
                        self.nvml_logged_err = true;
                    }
                    return (None, None, None, None, None, None, None, true);
                }
            }
        }

        let Some(ref nvml) = self.nvml else {
            return (None, None, None, None, None, None, None, true);
        };
        let dev = match nvml.device_by_index(0) {
            Ok(d) => d,
            Err(e) => {
                if !self.nvml_logged_err {
                    tracing::warn!("NVML device_by_index(0) failed: {e}; will re-init");
                    self.nvml_logged_err = true;
                }
                self.nvml = None;
                return (None, None, None, None, None, None, None, true);
            }
        };

        let util = dev.utilization_rates().ok().map(|u| u.gpu as f64);
        let mem = dev.memory_info().ok();
        let mem_used = mem.as_ref().map(|m| m.used as f64 / (1024.0 * 1024.0));
        let mem_total = mem.as_ref().map(|m| m.total as f64 / (1024.0 * 1024.0));
        let power = dev.power_usage().ok().map(|mw| mw as f64 / 1000.0);
        // Stagger slow-changing NVML VMBus queries (temp/clock every 2 s, cumulative energy every 5 s)
        if self.tick % 2 == 1 || self.cached_temp.is_none() {
            self.cached_temp = dev.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f64);
            self.cached_clock = dev.clock_info(Clock::Graphics).ok().map(|c| c as f64);
        }
        if self.tick % 5 == 1 || self.cached_energy.is_none() {
            self.cached_energy = dev.total_energy_consumption().ok();
        }
        let temp = self.cached_temp;
        let clock = self.cached_clock;
        let energy = self.cached_energy;

        if util.is_none() && mem_used.is_none() {
            if !self.nvml_logged_err {
                tracing::warn!("NVML returned empty GPU readings; will re-init");
                self.nvml_logged_err = true;
            }
            self.nvml = None;
            return (None, None, None, None, None, None, None, true);
        }

        self.nvml_logged_err = false;
        (util, mem_used, mem_total, power, temp, clock, energy, false)
    }

    fn read_cpu(&mut self) -> (f64, Vec<f32>) {
        self.proc_buf.clear();
        if let Ok(mut f) = fs::File::open("/proc/stat") {
            use std::io::Read;
            if f.read_to_string(&mut self.proc_buf).is_err() {
                return (0.0, Vec::new());
            }
        } else {
            return (0.0, Vec::new());
        }

        let mut total_pct = 0.0f64;
        let mut cur_cores = Vec::new();
        for line in self.proc_buf.lines() {
            if let Some(rest) = line.strip_prefix("cpu ") {
                if let Some(cur) = parse_cpu_times(rest) {
                    if let Some(prev) = self.prev_cpu_total {
                        total_pct = cpu_delta_pct(prev, cur);
                    }
                    self.prev_cpu_total = Some(cur);
                }
            } else if line.starts_with("cpu") {
                if let Some((tag, rest)) = line.split_once(' ') {
                    if tag[3..].bytes().all(|b| b.is_ascii_digit()) {
                        if let Some(cur) = parse_cpu_times(rest) {
                            cur_cores.push(cur);
                        }
                    }
                }
            } else {
                break;
            }
        }

        let mut core_pcts = Vec::with_capacity(cur_cores.len());
        for (i, &cur) in cur_cores.iter().enumerate() {
            let pct = self
                .prev_cpu_cores
                .get(i)
                .map(|&prev| cpu_delta_pct(prev, cur) as f32)
                .unwrap_or(0.0);
            core_pcts.push(pct);
        }
        self.prev_cpu_cores = cur_cores;

        (total_pct, core_pcts)
    }

    fn read_loadavg(&mut self) -> (f64, f64, f64) {
        self.proc_buf.clear();
        let Ok(mut f) = fs::File::open("/proc/loadavg") else {
            return (0.0, 0.0, 0.0);
        };
        use std::io::Read;
        if f.read_to_string(&mut self.proc_buf).is_err() {
            return (0.0, 0.0, 0.0);
        }
        let mut it = self.proc_buf.split_whitespace();
        let l1 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let l5 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let l15 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        (l1, l5, l15)
    }

    fn read_meminfo(&mut self) -> (f64, f64, f64, f64) {
        self.proc_buf.clear();
        let Ok(mut f) = fs::File::open("/proc/meminfo") else {
            return (0.0, 0.0, 0.0, 0.0);
        };
        use std::io::Read;
        if f.read_to_string(&mut self.proc_buf).is_err() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let mut mem_total = 0u64;
        let mut mem_avail = 0u64;
        let mut swap_total = 0u64;
        let mut swap_free = 0u64;
        for line in self.proc_buf.lines() {
            if let Some(v) = line.strip_prefix("MemTotal:") {
                mem_total = parse_kb(v);
            } else if let Some(v) = line.strip_prefix("MemAvailable:") {
                mem_avail = parse_kb(v);
            } else if let Some(v) = line.strip_prefix("SwapTotal:") {
                swap_total = parse_kb(v);
            } else if let Some(v) = line.strip_prefix("SwapFree:") {
                swap_free = parse_kb(v);
            }
        }
        const GIB: f64 = 1024.0 * 1024.0;
        let total_gb = mem_total as f64 / GIB;
        let used_gb = mem_total.saturating_sub(mem_avail) as f64 / GIB;
        let swap_tot_gb = swap_total as f64 / GIB;
        let swap_used_gb = swap_total.saturating_sub(swap_free) as f64 / GIB;
        (used_gb, total_gb, swap_used_gb, swap_tot_gb)
    }
}

fn init_nvml() -> Result<Nvml, String> {
    if Path::new(WSL_NVML_PATH).exists() {
        Nvml::builder()
            .lib_path(std::ffi::OsStr::new(WSL_NVML_PATH))
            .init()
            .map_err(|e| e.to_string())
    } else {
        Nvml::init().map_err(|e| e.to_string())
    }
}

fn parse_cpu_times(rest: &str) -> Option<CpuTimes> {
    let mut nums = rest.split_whitespace().filter_map(|s| s.parse::<u64>().ok());
    let user = nums.next()?;
    let nice = nums.next()?;
    let system = nums.next()?;
    let idle = nums.next()?;
    let iowait = nums.next().unwrap_or(0);
    let irq = nums.next().unwrap_or(0);
    let softirq = nums.next().unwrap_or(0);
    let steal = nums.next().unwrap_or(0);
    let total = user + nice + system + idle + iowait + irq + softirq + steal;
    Some(CpuTimes {
        total,
        idle: idle + iowait,
    })
}

fn cpu_delta_pct(prev: CpuTimes, cur: CpuTimes) -> f64 {
    let dt = cur.total.saturating_sub(prev.total);
    let di = cur.idle.saturating_sub(prev.idle);
    if dt == 0 {
        0.0
    } else {
        ((dt.saturating_sub(di)) as f64 / dt as f64) * 100.0
    }
}

fn parse_kb(s: &str) -> u64 {
    s.split_whitespace()
        .next()
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0)
}

fn read_disk_statvfs(path: &str) -> (f64, f64) {
    let target = if Path::new(path).exists() { path } else { "/" };
    let Ok(cpath) = CString::new(target) else {
        return (0.0, 0.0);
    };
    let mut vfs: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut vfs) };
    if rc != 0 {
        return (0.0, 0.0);
    }
    let frsize = vfs.f_frsize as f64;
    let free_gb = (vfs.f_bavail as f64 * frsize) / (1024.0 * 1024.0 * 1024.0);
    let total_gb = (vfs.f_blocks as f64 * frsize) / (1024.0 * 1024.0 * 1024.0);
    (free_gb, total_gb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_glitch_filter_flags_brief_drop_and_clears_sustained_drop() {
        let mut gf = GlitchFilter::new();
        for i in 0..10 {
            let (g, clr) = gf.evaluate(i as f64, true, Some(22000.0));
            assert!(!g);
            assert!(clr.is_none());
        }
        // Sudden drop to 200 MiB for 5 s -> flagged glitch
        for i in 10..15 {
            let (g, clr) = gf.evaluate(i as f64, true, Some(200.0));
            assert!(g, "expected glitch at t={i}");
            assert!(clr.is_none());
        }
        // Recovers -> not glitch
        let (g, _) = gf.evaluate(15.0, true, Some(22100.0));
        assert!(!g);

        // Now drop for > 15 s -> accepted as real after 15 s
        for i in 20..=35 {
            let (g, _) = gf.evaluate(i as f64, true, Some(200.0));
            assert!(g);
        }
        let (g, clr) = gf.evaluate(36.0, true, Some(200.0));
        assert!(!g);
        assert_eq!(clr, Some(20.0));
    }

    #[test]
    fn test_throttle_tracker() {
        let mut tt = ThrottleTracker::new();
        assert!(!tt.evaluate(0.0, Some(90.0), Some(2060.0)));
        assert!(!tt.evaluate(10.0, Some(90.0), Some(1700.0))); // 1700 < 0.9*2060 = 1854
        assert!(!tt.evaluate(35.0, Some(90.0), Some(1700.0))); // 25s < 30s
        assert!(tt.evaluate(41.0, Some(90.0), Some(1700.0))); // 31s >= 30s!
        assert!(!tt.evaluate(42.0, Some(50.0), Some(1700.0))); // util <= 80 resets
    }
}
