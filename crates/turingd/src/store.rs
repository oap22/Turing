//! In-memory state store with microsecond locks, 64-run LRU of parsed series/clips,
//! pre-built & pre-compressed boot HTML and JSON snapshot bytes, and daemon health stats.

use crate::adapters::world_models::{self, ParsedRunData};
use crate::adapters::{
    BatchSummary, EventItem, LiveProcInfo, ProcSample, RunFiles, RunSummary, SystemSample,
};
use crate::config::Config;
use crate::db::{DbHandle, DbMsg, now_unix};
use crate::ws::{SCHEMA_VERSION, WsHub};
use bytes::Bytes;
use lru::LruCache;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

const SYS_RECENT_CAP: usize = 600; // 10 min at 1 Hz
const EVENTS_CAP: usize = 200;
const PARSED_LRU_CAP: usize = 64;

#[derive(Clone)]
pub struct PrebuiltPayload {
    pub raw: Bytes,
    pub br: Bytes,
    pub gz: Bytes,
}

impl PrebuiltPayload {
    pub fn from_bytes(raw_vec: Vec<u8>) -> Self {
        let br = compress_br_fast(&raw_vec);
        let gz = compress_gz_fast(&raw_vec);
        Self {
            raw: Bytes::from(raw_vec),
            br: Bytes::from(br),
            gz: Bytes::from(gz),
        }
    }
}

#[derive(Default, Clone)]
pub struct LiveGpuAggAcc {
    pub count: u64,
    pub util_sum: f64,
    pub util_peak: f64,
    pub mem_peak_mb: f64,
    pub power_sum: f64,
    pub sharing_sum: f64,
    pub energy_start_mj: Option<u64>,
    pub energy_last_mj: Option<u64>,
}

impl LiveGpuAggAcc {
    pub fn record(&mut self, s: &SystemSample) {
        if s.gpu_stale || s.gpu_glitch {
            return;
        }
        self.count += 1;
        if let Some(u) = s.gpu_util {
            self.util_sum += u;
            if u > self.util_peak {
                self.util_peak = u;
            }
        }
        if let Some(m) = s.gpu_mem_used_mb {
            if m > self.mem_peak_mb {
                self.mem_peak_mb = m;
            }
        }
        if let Some(p) = s.gpu_power_w {
            self.power_sum += p;
        }
        self.sharing_sum += (s.running_trainers.max(1)) as f64;
        if let Some(e) = s.gpu_energy_mj {
            if self.energy_start_mj.is_none() {
                self.energy_start_mj = Some(e);
            }
            self.energy_last_mj = Some(e);
        }
    }

    pub fn to_agg(&self) -> Option<crate::adapters::GpuRunAgg> {
        if self.count < 3 {
            return None;
        }
        let n = self.count as f64;
        let avg_sharing = (self.sharing_sum / n).max(1.0);
        let energy_wh = match (self.energy_start_mj, self.energy_last_mj) {
            (Some(e0), Some(e1)) if e1 >= e0 => Some(((e1 - e0) as f64 / 3_600_000.0) / avg_sharing),
            _ => None,
        };
        Some(crate::adapters::GpuRunAgg {
            util_mean: Some(self.util_sum / n),
            util_peak: Some(self.util_peak),
            mem_peak_mb: Some(self.mem_peak_mb),
            power_mean_w: Some(self.power_sum / n),
            energy_wh,
            avg_sharing: Some(avg_sharing),
        })
    }
}

#[derive(Default)]
pub struct StateData {
    pub batches: Vec<BatchSummary>,
    pub runs: HashMap<String, RunSummary>,
    pub run_order: Vec<String>,
    pub run_files: HashMap<String, RunFiles>,
    pub sys_current: Option<SystemSample>,
    pub sys_recent: VecDeque<SystemSample>,
    pub events: VecDeque<EventItem>,
    pub live_procs: Vec<LiveProcInfo>,
    pub proc_latest: HashMap<String, ProcSample>,
    pub live_gpu_acc: HashMap<String, LiveGpuAggAcc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SysRecentColumnar {
    pub ts: Vec<f64>,
    pub gpu_util: Vec<Option<f64>>,
    pub gpu_mem_used_mb: Vec<Option<f64>>,
    pub gpu_mem_total_mb: Vec<Option<f64>>,
    pub gpu_power_w: Vec<Option<f64>>,
    pub gpu_temp_c: Vec<Option<f64>>,
    pub gpu_clock_mhz: Vec<Option<f64>>,
    pub gpu_glitch: Vec<bool>,
    pub cpu_pct: Vec<f64>,
    pub ram_used_gb: Vec<f64>,
    pub ram_total_gb: Vec<f64>,
    pub disk_free_gb: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BootSnapshot {
    pub schema: u32,
    pub seq: u64,
    pub server_time: f64,
    pub timezone: String,
    pub ffmpeg_ok: bool,
    pub batches: Vec<BatchSummary>,
    pub runs: Vec<RunSummary>,
    pub sys_current: Option<SystemSample>,
    pub sys_recent: SysRecentColumnar,
    pub events: Vec<EventItem>,
}

#[derive(Default)]
pub struct LoopLagStats {
    pub samples_us: VecDeque<u64>,
}

impl LoopLagStats {
    #[inline]
    pub fn record(&mut self, lag_us: u64) {
        if self.samples_us.len() >= 40 {
            self.samples_us.pop_front();
        }
        self.samples_us.push_back(lag_us);
    }

    pub fn percentiles(&self) -> (f64, f64) {
        if self.samples_us.is_empty() {
            return (0.0, 0.0);
        }
        let mut sorted: Vec<u64> = self.samples_us.iter().copied().collect();
        sorted.sort_unstable();
        let p50 = sorted[sorted.len() / 2] as f64 / 1000.0;
        let idx99 = ((sorted.len() * 99) / 100).min(sorted.len() - 1);
        let p99 = sorted[idx99] as f64 / 1000.0;
        (p50, p99)
    }
}

pub struct AppStore {
    pub config: Config,
    pub db: DbHandle,
    pub ws: Arc<WsHub>,
    pub state: RwLock<StateData>,
    /// LRU of 64 closed/archive runs
    pub parsed_lru: Mutex<LruCache<String, Arc<RwLock<ParsedRunData>>>>,
    /// Pinned parsed data for live runs (never evicted while live; RwLock allows zero-clone in-place tailing!)
    pub parsed_live: RwLock<HashMap<String, Arc<RwLock<ParsedRunData>>>>,
    /// Pre-built `GET /` HTML (raw, br, gz)
    prebuilt_index: RwLock<Arc<PrebuiltPayload>>,
    /// Pre-built `GET /api/snapshot` JSON (raw, br, gz)
    prebuilt_snapshot: RwLock<Arc<PrebuiltPayload>>,
    /// Raw index.html template with `__BOOT_SNAPSHOT__` placeholder
    index_template: String,
    pub dirty_snapshot: AtomicBool,
    pub dirty_sys_only: AtomicBool,
    pub next_event_id: AtomicI64,
    pub start_instant: Instant,
    pub loop_lag: Mutex<LoopLagStats>,
    pub last_sys_ts: AtomicU64,
    pub last_proc_ts: AtomicU64,
    pub last_disc_ts: AtomicU64,
    pub last_tail_ts: AtomicU64,
    pub ffmpeg_ok: AtomicBool,
    pub mp4_sem: tokio::sync::Semaphore,
}

impl AppStore {
    pub fn new(
        config: Config,
        db: DbHandle,
        ws: Arc<WsHub>,
        index_template: String,
        ffmpeg_ok: bool,
    ) -> Arc<Self> {
        let mut state_data = StateData::default();
        let mut max_ev_id = 1i64;

        if let Ok((batches, runs, sys_rows, events)) = db.load_startup() {
            state_data.batches = batches;
            for r in runs {
                state_data.run_order.push(r.id.clone());
                state_data.runs.insert(r.id.clone(), r);
            }
            for s in sys_rows {
                if state_data.sys_recent.len() >= SYS_RECENT_CAP {
                    state_data.sys_recent.pop_front();
                }
                state_data.sys_current = Some(s.clone());
                state_data.sys_recent.push_back(s);
            }
            for ev in events {
                if ev.id >= max_ev_id {
                    max_ev_id = ev.id + 1;
                }
                if state_data.events.len() >= EVENTS_CAP {
                    state_data.events.pop_front();
                }
                state_data.events.push_back(ev);
            }
        }

        let placeholder = Arc::new(PrebuiltPayload::from_bytes(b"{}".to_vec()));
        let store = Arc::new(Self {
            config,
            db,
            ws,
            state: RwLock::new(state_data),
            parsed_lru: Mutex::new(LruCache::new(NonZeroUsize::new(PARSED_LRU_CAP).unwrap())),
            parsed_live: RwLock::new(HashMap::new()),
            prebuilt_index: RwLock::new(placeholder.clone()),
            prebuilt_snapshot: RwLock::new(placeholder),
            index_template,
            dirty_snapshot: AtomicBool::new(true),
            dirty_sys_only: AtomicBool::new(false),
            next_event_id: AtomicI64::new(max_ev_id),
            start_instant: Instant::now(),
            loop_lag: Mutex::new(LoopLagStats::default()),
            last_sys_ts: AtomicU64::new(0),
            last_proc_ts: AtomicU64::new(0),
            last_disc_ts: AtomicU64::new(0),
            last_tail_ts: AtomicU64::new(0),
            ffmpeg_ok: AtomicBool::new(ffmpeg_ok),
            mp4_sem: tokio::sync::Semaphore::new(1),
        });
        store.rebuild_prebuilt_now();
        store
    }

    pub fn get_prebuilt_index(&self) -> Arc<PrebuiltPayload> {
        self.prebuilt_index.read().unwrap().clone()
    }

    pub fn get_prebuilt_snapshot(&self) -> Arc<PrebuiltPayload> {
        self.prebuilt_snapshot.read().unwrap().clone()
    }

    pub fn mark_dirty(&self) {
        self.dirty_snapshot.store(true, Ordering::Release);
    }

    /// Build `BootSnapshot` while holding the state read lock for microseconds only,
    /// then serialize & compress completely outside the lock.
    pub fn rebuild_prebuilt_now(&self) {
        let snap = {
            let st = self.state.read().unwrap();
            let mut runs: Vec<RunSummary> = st.runs.values().cloned().collect();
            runs.sort_by(|a, b| a.id.cmp(&b.id));
            let sys_recent = build_sys_recent_columnar(&st.sys_recent);
            BootSnapshot {
                schema: SCHEMA_VERSION,
                seq: self.ws.current_seq(),
                server_time: now_unix(),
                timezone: self.config.display.timezone.clone(),
                ffmpeg_ok: self.ffmpeg_ok.load(Ordering::Relaxed),
                batches: st.batches.clone(),
                runs,
                sys_current: st.sys_current.clone(),
                sys_recent,
                events: st.events.iter().cloned().collect(),
            }
        };

        let json_bytes = serde_json::to_vec(&snap).unwrap_or_else(|_| b"{}".to_vec());
        let snap_payload = Arc::new(PrebuiltPayload::from_bytes(json_bytes.clone()));

        // Escape `</` as `<\/` so inline JSON in `<script type="application/json">` is always safe
        let json_str = String::from_utf8_lossy(&json_bytes).replace("</", "<\\/");
        let html = if self.index_template.contains("__BOOT_SNAPSHOT__") {
            self.index_template.replace("__BOOT_SNAPSHOT__", &json_str)
        } else {
            self.index_template.clone()
        };
        let index_payload = Arc::new(PrebuiltPayload::from_bytes(html.into_bytes()));

        *self.prebuilt_snapshot.write().unwrap() = snap_payload;
        *self.prebuilt_index.write().unwrap() = index_payload;
        self.dirty_snapshot.store(false, Ordering::Release);
        self.dirty_sys_only.store(false, Ordering::Release);
    }

    pub fn push_sys_sample(&self, sample: SystemSample, clear_glitches_since: Option<f64>) {
        self.last_sys_ts.store(sample.ts as u64, Ordering::Relaxed);
        {
            let mut st = self.state.write().unwrap();
            if let Some(since) = clear_glitches_since {
                for prev in &mut st.sys_recent {
                    if prev.ts >= since {
                        prev.gpu_glitch = false;
                    }
                }
            }
            if st.sys_recent.len() >= SYS_RECENT_CAP {
                st.sys_recent.pop_front();
            }
            st.sys_current = Some(sample.clone());
            st.sys_recent.push_back(sample.clone());
            // O(1) in-memory GPU accumulator for live training runs (zero SQLite queries!)
            let live_ids: Vec<String> = st
                .runs
                .iter()
                .filter(|(_, r)| r.state == "training" || r.state == "starting")
                .map(|(id, _)| id.clone())
                .collect();
            for lid in live_ids {
                let acc = st.live_gpu_acc.entry(lid.clone()).or_default();
                acc.record(&sample);
                let agg = acc.to_agg();
                if let Some(r) = st.runs.get_mut(&lid) {
                    if agg.is_some() {
                        r.gpu_agg = agg;
                    }
                }
            }
        }
        self.db.send(DbMsg::SysSample(sample.clone()));
        self.ws.broadcast("sys", &sample);
        self.dirty_sys_only.store(true, Ordering::Release);
    }

    pub fn push_event(
        &self,
        sev: &str,
        kind: &str,
        text: String,
        run_id: Option<String>,
        batch_id: Option<String>,
    ) {
        let id = self.next_event_id.fetch_add(1, Ordering::Relaxed);
        let ev = EventItem {
            id,
            ts: now_unix(),
            sev: sev.to_string(),
            kind: kind.to_string(),
            text,
            run_id,
            batch_id,
            ack: false,
        };
        {
            let mut st = self.state.write().unwrap();
            if st.events.len() >= EVENTS_CAP {
                st.events.pop_front();
            }
            st.events.push_back(ev.clone());
        }
        self.db.send(DbMsg::InsertEvent(ev.clone()));
        self.ws.broadcast("ev", &ev);
        self.mark_dirty();
    }

    pub fn ack_all_events(&self) {
        {
            let mut st = self.state.write().unwrap();
            for ev in &mut st.events {
                ev.ack = true;
            }
        }
        self.db.send(DbMsg::AckAllEvents);
        self.mark_dirty();
    }

    /// Fetch or lazily parse `ParsedRunData` (live cache -> LRU -> blocking disk parse).
    pub fn get_or_parse_run_sync(&self, run_id: &str) -> Option<Arc<RwLock<ParsedRunData>>> {
        if let Some(d) = self.parsed_live.read().unwrap().get(run_id) {
            return Some(d.clone());
        }
        if let Some(d) = self.parsed_lru.lock().unwrap().get(run_id) {
            return Some(d.clone());
        }
        let (files, started_at, ended_at, is_live) = {
            let st = self.state.read().unwrap();
            let run = st.runs.get(run_id)?;
            let files = st.run_files.get(run_id)?.clone();
            let is_live = is_live_state(&run.state);
            (files, run.started_at, run.ended_at, is_live)
        };
        let parsed = world_models::parse_run_full(
            files.logdir.as_deref(),
            files.results_dir.as_deref(),
            started_at,
            ended_at,
        );
        // Also populate clip_tags / latest_clip_step / latest_open_loop / latest_eval_video on summary
        if !parsed.clip_list.is_empty() {
            let mut tags: Vec<String> = parsed.clip_list.iter().map(|c| c.tag.clone()).collect();
            tags.sort();
            tags.dedup();
            let latest_step = parsed.clip_list.iter().map(|c| c.step).max();
            let latest_ol = parsed
                .clip_list
                .iter()
                .filter(|c| c.tag == "open_loop")
                .max_by_key(|c| c.step)
                .cloned();
            let latest_ev = parsed
                .clip_list
                .iter()
                .filter(|c| c.tag == "eval_video")
                .max_by_key(|c| c.step)
                .cloned();
            let mut st = self.state.write().unwrap();
            if let Some(r) = st.runs.get_mut(run_id) {
                r.clip_tags = tags;
                r.latest_clip_step = latest_step;
                r.latest_open_loop = latest_ol;
                r.latest_eval_video = latest_ev;
            }
        }
        let wrapped = Arc::new(RwLock::new(parsed));
        if is_live {
            self.parsed_live
                .write()
                .unwrap()
                .insert(run_id.to_string(), wrapped.clone());
        } else {
            self.parsed_lru
                .lock()
                .unwrap()
                .put(run_id.to_string(), wrapped.clone());
        }
        Some(wrapped)
    }

    pub fn invalidate_run_cache(&self, run_id: &str) {
        self.parsed_live.write().unwrap().remove(run_id);
        self.parsed_lru.lock().unwrap().pop(run_id);
    }

    pub fn run_files(&self, run_id: &str) -> Option<RunFiles> {
        self.state.read().unwrap().run_files.get(run_id).cloned()
    }
}

pub fn is_live_state(state: &str) -> bool {
    state == "training" || state == "starting" || state == "retrying" || state.starts_with("scoring")
}

fn build_sys_recent_columnar(samples: &VecDeque<SystemSample>) -> SysRecentColumnar {
    let n = samples.len();
    let mut out = SysRecentColumnar {
        ts: Vec::with_capacity(n),
        gpu_util: Vec::with_capacity(n),
        gpu_mem_used_mb: Vec::with_capacity(n),
        gpu_mem_total_mb: Vec::with_capacity(n),
        gpu_power_w: Vec::with_capacity(n),
        gpu_temp_c: Vec::with_capacity(n),
        gpu_clock_mhz: Vec::with_capacity(n),
        gpu_glitch: Vec::with_capacity(n),
        cpu_pct: Vec::with_capacity(n),
        ram_used_gb: Vec::with_capacity(n),
        ram_total_gb: Vec::with_capacity(n),
        disk_free_gb: Vec::with_capacity(n),
    };
    for s in samples {
        out.ts.push(s.ts);
        out.gpu_util.push(s.gpu_util);
        out.gpu_mem_used_mb.push(s.gpu_mem_used_mb);
        out.gpu_mem_total_mb.push(s.gpu_mem_total_mb);
        out.gpu_power_w.push(s.gpu_power_w);
        out.gpu_temp_c.push(s.gpu_temp_c);
        out.gpu_clock_mhz.push(s.gpu_clock_mhz);
        out.gpu_glitch.push(s.gpu_glitch);
        out.cpu_pct.push(s.cpu_pct);
        out.ram_used_gb.push(s.ram_used_gb);
        out.ram_total_gb.push(s.ram_total_gb);
        out.disk_free_gb.push(s.disk_free_gb);
    }
    out
}

/// Ultra-fast brotli quality 0 (~0.4 ms on 100 KB snapshot while still ~75% ratio).
fn compress_br_fast(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 3);
    let mut writer = brotli::CompressorWriter::new(&mut out, 4096, 0, 16);
    let _ = writer.write_all(data);
    drop(writer);
    out
}

/// Ultra-fast gzip level 1 (<0.15 ms on 50 KB snapshot).
fn compress_gz_fast(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::with_capacity(data.len() / 3), flate2::Compression::fast());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}
