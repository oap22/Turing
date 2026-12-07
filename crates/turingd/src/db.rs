//! SQLite WAL persistence (dedicated single writer thread, 5 s batched commits)
//! and MP4 cache management (~/.cache/turing/mp4, 2 GB LRU cap).
//!
//! Together with `config.rs`, this is the ONLY module allowed to write files.

use crate::adapters::{BatchSummary, EventItem, GpuRunAgg, ProcSample, RunSummary, SystemSample};
use rusqlite::{Connection, params};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub enum DbMsg {
    SysSample(SystemSample),
    ProcSample(ProcSample),
    UpsertBatch(BatchSummary),
    UpsertRun(RunSummary),
    InsertEvent(EventItem),
    AckAllEvents,
    RunRollup,
    Shutdown,
}

#[derive(Clone)]
pub struct DbHandle {
    pub db_path: PathBuf,
    tx: Sender<DbMsg>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SysHistoryColumnar {
    pub resolution: &'static str,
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
    pub swap_used_gb: Vec<f64>,
    pub disk_free_gb: Vec<f64>,
    pub running_trainers: Vec<u32>,
}

impl DbHandle {
    pub fn open(state_dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(state_dir)
            .map_err(|e| format!("create state dir {}: {e}", state_dir.display()))?;
        let db_path = state_dir.join("turingd.db");

        // Initialize schema synchronously so startup reads succeed immediately.
        let conn = open_conn(&db_path)?;
        init_schema(&conn)?;
        drop(conn);

        let (tx, rx) = mpsc::channel::<DbMsg>();
        let writer_path = db_path.clone();
        thread::Builder::new()
            .name("rv-sqlite-writer".into())
            .spawn(move || writer_loop(writer_path, rx))
            .map_err(|e| format!("spawn sqlite writer: {e}"))?;

        Ok(Self { db_path, tx })
    }

    pub fn send(&self, msg: DbMsg) {
        let _ = self.tx.send(msg);
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(DbMsg::Shutdown);
    }

    /// Fast startup load of cached batches, runs, recent 10m sys samples, and recent events.
    pub fn load_startup(&self) -> Result<(Vec<BatchSummary>, Vec<RunSummary>, Vec<SystemSample>, Vec<EventItem>), String> {
        let conn = open_conn(&self.db_path)?;

        let mut batches = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT payload FROM batches ORDER BY latest_activity DESC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                if let Ok(b) = serde_json::from_str::<BatchSummary>(&r) {
                    batches.push(b);
                }
            }
        }

        let mut runs = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT payload FROM runs")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                if let Ok(run) = serde_json::from_str::<RunSummary>(&r) {
                    runs.push(run);
                }
            }
        }

        let now = now_unix();
        let mut sys = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT ts, gpu_util, gpu_mem_used_mb, gpu_mem_total_mb, gpu_power_w, gpu_temp_c,
                            gpu_clock_mhz, gpu_energy_mj, gpu_glitch, gpu_throttle, gpu_stale,
                            cpu_pct, load_1m, load_5m, load_15m, ram_used_gb, ram_total_gb,
                            swap_used_gb, swap_total_gb, disk_free_gb, disk_total_gb, running_trainers
                     FROM sys_1s WHERE ts >= ?1 ORDER BY ts ASC",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![now - 600.0], |row| {
                    Ok(SystemSample {
                        ts: row.get(0)?,
                        gpu_util: row.get(1)?,
                        gpu_mem_used_mb: row.get(2)?,
                        gpu_mem_total_mb: row.get(3)?,
                        gpu_power_w: row.get(4)?,
                        gpu_temp_c: row.get(5)?,
                        gpu_clock_mhz: row.get(6)?,
                        gpu_energy_mj: row.get::<_, Option<i64>>(7)?.map(|v| v as u64),
                        gpu_glitch: row.get::<_, i64>(8)? != 0,
                        gpu_throttle: row.get::<_, i64>(9)? != 0,
                        gpu_stale: row.get::<_, i64>(10)? != 0,
                        cpu_pct: row.get(11)?,
                        cpu_cores: Vec::new(),
                        load_1m: row.get(12)?,
                        load_5m: row.get(13)?,
                        load_15m: row.get(14)?,
                        ram_used_gb: row.get(15)?,
                        ram_total_gb: row.get(16)?,
                        swap_used_gb: row.get(17)?,
                        swap_total_gb: row.get(18)?,
                        disk_free_gb: row.get(19)?,
                        disk_total_gb: row.get(20)?,
                        running_trainers: row.get::<_, i64>(21)? as u32,
                    })
                })
                .map_err(|e| e.to_string())?;
            for s in rows.flatten() {
                sys.push(s);
            }
        }

        let mut events = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT id, ts, sev, kind, text, run_id, batch_id, ack
                     FROM events ORDER BY id DESC LIMIT 200",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(EventItem {
                        id: row.get(0)?,
                        ts: row.get(1)?,
                        sev: row.get(2)?,
                        kind: row.get(3)?,
                        text: row.get(4)?,
                        run_id: row.get(5)?,
                        batch_id: row.get(6)?,
                        ack: row.get::<_, i64>(7)? != 0,
                    })
                })
                .map_err(|e| e.to_string())?;
            for ev in rows.flatten() {
                events.push(ev);
            }
        }
        events.reverse();

        Ok((batches, runs, sys, events))
    }

    pub fn query_sys_history(&self, from_ts: f64, to_ts: f64) -> Result<SysHistoryColumnar, String> {
        let conn = open_conn(&self.db_path)?;
        let span = (to_ts - from_ts).max(1.0);
        let (table, resolution) = if span <= 3600.0 * 2.0 {
            ("sys_1s", "1s")
        } else if span <= 3600.0 * 36.0 {
            ("sys_10s", "10s")
        } else {
            ("sys_60s", "60s")
        };

        let mut out = SysHistoryColumnar {
            resolution,
            ts: Vec::new(),
            gpu_util: Vec::new(),
            gpu_mem_used_mb: Vec::new(),
            gpu_mem_total_mb: Vec::new(),
            gpu_power_w: Vec::new(),
            gpu_temp_c: Vec::new(),
            gpu_clock_mhz: Vec::new(),
            gpu_glitch: Vec::new(),
            cpu_pct: Vec::new(),
            ram_used_gb: Vec::new(),
            ram_total_gb: Vec::new(),
            swap_used_gb: Vec::new(),
            disk_free_gb: Vec::new(),
            running_trainers: Vec::new(),
        };

        if table == "sys_1s" {
            let mut stmt = conn
                .prepare(
                    "SELECT ts, gpu_util, gpu_mem_used_mb, gpu_mem_total_mb, gpu_power_w, gpu_temp_c,
                            gpu_clock_mhz, gpu_glitch, cpu_pct, ram_used_gb, ram_total_gb,
                            swap_used_gb, disk_free_gb, running_trainers
                     FROM sys_1s WHERE ts >= ?1 AND ts <= ?2 ORDER BY ts ASC",
                )
                .map_err(|e| e.to_string())?;
            let mut rows = stmt.query(params![from_ts, to_ts]).map_err(|e| e.to_string())?;
            while let Some(row) = rows.next().map_err(|e| e.to_string())? {
                out.ts.push(row.get(0).unwrap_or(0.0));
                out.gpu_util.push(row.get(1).ok());
                out.gpu_mem_used_mb.push(row.get(2).ok());
                out.gpu_mem_total_mb.push(row.get(3).ok());
                out.gpu_power_w.push(row.get(4).ok());
                out.gpu_temp_c.push(row.get(5).ok());
                out.gpu_clock_mhz.push(row.get(6).ok());
                out.gpu_glitch.push(row.get::<_, i64>(7).unwrap_or(0) != 0);
                out.cpu_pct.push(row.get(8).unwrap_or(0.0));
                out.ram_used_gb.push(row.get(9).unwrap_or(0.0));
                out.ram_total_gb.push(row.get(10).unwrap_or(0.0));
                out.swap_used_gb.push(row.get(11).unwrap_or(0.0));
                out.disk_free_gb.push(row.get(12).unwrap_or(0.0));
                out.running_trainers.push(row.get::<_, i64>(13).unwrap_or(0) as u32);
            }
        } else {
            let sql = format!(
                "SELECT ts, gpu_util_mean, gpu_mem_used_mean, gpu_mem_total_mean, gpu_power_mean,
                        gpu_temp_mean, gpu_clock_mean, cpu_pct_mean, ram_used_mean, ram_total_mean,
                        swap_used_mean, disk_free_mean, running_trainers_max
                 FROM {table} WHERE ts >= ?1 AND ts <= ?2 ORDER BY ts ASC"
            );
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let mut rows = stmt.query(params![from_ts, to_ts]).map_err(|e| e.to_string())?;
            while let Some(row) = rows.next().map_err(|e| e.to_string())? {
                out.ts.push(row.get(0).unwrap_or(0.0));
                out.gpu_util.push(row.get(1).ok());
                out.gpu_mem_used_mb.push(row.get(2).ok());
                out.gpu_mem_total_mb.push(row.get(3).ok());
                out.gpu_power_w.push(row.get(4).ok());
                out.gpu_temp_c.push(row.get(5).ok());
                out.gpu_clock_mhz.push(row.get(6).ok());
                out.gpu_glitch.push(false);
                out.cpu_pct.push(row.get(7).unwrap_or(0.0));
                out.ram_used_gb.push(row.get(8).unwrap_or(0.0));
                out.ram_total_gb.push(row.get(9).unwrap_or(0.0));
                out.swap_used_gb.push(row.get(10).unwrap_or(0.0));
                out.disk_free_gb.push(row.get(11).unwrap_or(0.0));
                out.running_trainers.push(row.get::<_, i64>(12).unwrap_or(0) as u32);
            }
            // Fallback to sys_1s if rollup table hasn't been populated yet for recent span
            if out.ts.is_empty() {
                return self.query_sys_1s_decimated(&conn, from_ts, to_ts, 1200);
            }
        }
        Ok(out)
    }

    fn query_sys_1s_decimated(
        &self,
        conn: &Connection,
        from_ts: f64,
        to_ts: f64,
        max_pts: usize,
    ) -> Result<SysHistoryColumnar, String> {
        let span = (to_ts - from_ts).max(1.0);
        let bucket = (span / max_pts as f64).ceil().max(1.0);
        let mut stmt = conn
            .prepare(
                "SELECT CAST(ts / ?3 AS INTEGER) * ?3 AS bts,
                        AVG(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                        AVG(CASE WHEN gpu_glitch=0 THEN gpu_mem_used_mb END),
                        AVG(gpu_mem_total_mb),
                        AVG(CASE WHEN gpu_glitch=0 THEN gpu_power_w END),
                        AVG(gpu_temp_c),
                        AVG(gpu_clock_mhz),
                        AVG(cpu_pct),
                        AVG(ram_used_gb),
                        AVG(ram_total_gb),
                        AVG(swap_used_gb),
                        AVG(disk_free_gb),
                        MAX(running_trainers)
                 FROM sys_1s WHERE ts >= ?1 AND ts <= ?2
                 GROUP BY CAST(ts / ?3 AS INTEGER)
                 ORDER BY bts ASC",
            )
            .map_err(|e| e.to_string())?;
        let mut out = SysHistoryColumnar {
            resolution: "1s",
            ts: Vec::new(),
            gpu_util: Vec::new(),
            gpu_mem_used_mb: Vec::new(),
            gpu_mem_total_mb: Vec::new(),
            gpu_power_w: Vec::new(),
            gpu_temp_c: Vec::new(),
            gpu_clock_mhz: Vec::new(),
            gpu_glitch: Vec::new(),
            cpu_pct: Vec::new(),
            ram_used_gb: Vec::new(),
            ram_total_gb: Vec::new(),
            swap_used_gb: Vec::new(),
            disk_free_gb: Vec::new(),
            running_trainers: Vec::new(),
        };
        let mut rows = stmt
            .query(params![from_ts, to_ts, bucket])
            .map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            out.ts.push(row.get(0).unwrap_or(0.0));
            out.gpu_util.push(row.get(1).ok());
            out.gpu_mem_used_mb.push(row.get(2).ok());
            out.gpu_mem_total_mb.push(row.get(3).ok());
            out.gpu_power_w.push(row.get(4).ok());
            out.gpu_temp_c.push(row.get(5).ok());
            out.gpu_clock_mhz.push(row.get(6).ok());
            out.gpu_glitch.push(false);
            out.cpu_pct.push(row.get(7).unwrap_or(0.0));
            out.ram_used_gb.push(row.get(8).unwrap_or(0.0));
            out.ram_total_gb.push(row.get(9).unwrap_or(0.0));
            out.swap_used_gb.push(row.get(10).unwrap_or(0.0));
            out.disk_free_gb.push(row.get(11).unwrap_or(0.0));
            out.running_trainers.push(row.get::<_, i64>(12).unwrap_or(0) as u32);
        }
        Ok(out)
    }

    /// Compute whole-GPU aggregate over a run's training window (SPEC section 5).
    pub fn compute_gpu_run_agg(&self, start_ts: f64, end_ts: f64) -> Option<GpuRunAgg> {
        let conn = open_conn(&self.db_path).ok()?;
        let row = conn
            .query_row(
                "SELECT COUNT(*),
                        AVG(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                        MAX(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                        MAX(CASE WHEN gpu_glitch=0 THEN gpu_mem_used_mb END),
                        AVG(CASE WHEN gpu_glitch=0 THEN gpu_power_w END),
                        AVG(CASE WHEN running_trainers > 0 THEN running_trainers ELSE 1 END),
                        MIN(gpu_energy_mj),
                        MAX(gpu_energy_mj)
                 FROM sys_1s WHERE ts >= ?1 AND ts <= ?2 AND gpu_stale = 0",
                params![start_ts, end_ts],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, Option<f64>>(1)?,
                        r.get::<_, Option<f64>>(2)?,
                        r.get::<_, Option<f64>>(3)?,
                        r.get::<_, Option<f64>>(4)?,
                        r.get::<_, Option<f64>>(5)?,
                        r.get::<_, Option<i64>>(6)?,
                        r.get::<_, Option<i64>>(7)?,
                    ))
                },
            )
            .ok()?;

        if row.0 < 3 {
            return None;
        }
        let avg_sharing = row.5.map(|v| v.max(1.0));
        let energy_wh = match (row.6, row.7, avg_sharing) {
            (Some(e0), Some(e1), Some(sh)) if e1 >= e0 => {
                // millijoules -> watt-hours: / 3_600_000.0
                Some(((e1 - e0) as f64 / 3_600_000.0) / sh)
            }
            _ => None,
        };
        Some(GpuRunAgg {
            util_mean: row.1,
            util_peak: row.2,
            mem_peak_mb: row.3,
            power_mean_w: row.4,
            energy_wh,
            avg_sharing,
        })
    }

    pub fn query_proc_history(&self, run_id: &str, from_ts: f64, to_ts: f64) -> Vec<ProcSample> {
        let Ok(conn) = open_conn(&self.db_path) else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT ts, pid, cpu_pct, rss_anon_mb, threads, procs
             FROM proc_5s WHERE run_id = ?1 AND ts >= ?2 AND ts <= ?3 ORDER BY ts ASC",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map(params![run_id, from_ts, to_ts], |r| {
            Ok(ProcSample {
                ts: r.get(0)?,
                run_id: run_id.to_string(),
                pid: r.get::<_, i64>(1)? as u32,
                cpu_pct: r.get(2)?,
                rss_anon_mb: r.get(3)?,
                threads: r.get::<_, i64>(4)? as u32,
                procs: r.get::<_, i64>(5)? as u32,
            })
        }) else {
            return Vec::new();
        };
        rows.flatten().collect()
    }
}

fn open_conn(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("open sqlite {}: {e}", path.display()))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -4000;",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}

fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sys_1s (
            ts REAL PRIMARY KEY,
            gpu_util REAL,
            gpu_mem_used_mb REAL,
            gpu_mem_total_mb REAL,
            gpu_power_w REAL,
            gpu_temp_c REAL,
            gpu_clock_mhz REAL,
            gpu_energy_mj INTEGER,
            gpu_glitch INTEGER NOT NULL DEFAULT 0,
            gpu_throttle INTEGER NOT NULL DEFAULT 0,
            gpu_stale INTEGER NOT NULL DEFAULT 0,
            cpu_pct REAL NOT NULL,
            load_1m REAL NOT NULL,
            load_5m REAL NOT NULL,
            load_15m REAL NOT NULL,
            ram_used_gb REAL NOT NULL,
            ram_total_gb REAL NOT NULL,
            swap_used_gb REAL NOT NULL,
            swap_total_gb REAL NOT NULL,
            disk_free_gb REAL NOT NULL,
            disk_total_gb REAL NOT NULL,
            running_trainers INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS sys_10s (
            ts REAL PRIMARY KEY,
            gpu_util_min REAL, gpu_util_mean REAL, gpu_util_max REAL,
            gpu_mem_used_mean REAL, gpu_mem_used_max REAL, gpu_mem_total_mean REAL,
            gpu_power_mean REAL, gpu_power_max REAL,
            gpu_temp_mean REAL, gpu_temp_max REAL,
            gpu_clock_mean REAL,
            cpu_pct_mean REAL, cpu_pct_max REAL,
            ram_used_mean REAL, ram_total_mean REAL,
            swap_used_mean REAL, disk_free_mean REAL,
            running_trainers_max INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS sys_60s (
            ts REAL PRIMARY KEY,
            gpu_util_min REAL, gpu_util_mean REAL, gpu_util_max REAL,
            gpu_mem_used_mean REAL, gpu_mem_used_max REAL, gpu_mem_total_mean REAL,
            gpu_power_mean REAL, gpu_power_max REAL,
            gpu_temp_mean REAL, gpu_temp_max REAL,
            gpu_clock_mean REAL,
            cpu_pct_mean REAL, cpu_pct_max REAL,
            ram_used_mean REAL, ram_total_mean REAL,
            swap_used_mean REAL, disk_free_mean REAL,
            running_trainers_max INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS proc_5s (
            ts REAL NOT NULL,
            run_id TEXT NOT NULL,
            pid INTEGER NOT NULL,
            cpu_pct REAL NOT NULL,
            rss_anon_mb REAL NOT NULL,
            threads INTEGER NOT NULL,
            procs INTEGER NOT NULL,
            PRIMARY KEY (run_id, ts)
        );
        CREATE TABLE IF NOT EXISTS batches (
            id TEXT PRIMARY KEY,
            latest_activity REAL NOT NULL,
            payload TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS runs (
            id TEXT PRIMARY KEY,
            batch_id TEXT NOT NULL,
            state TEXT NOT NULL,
            payload TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS events (
            id INTEGER PRIMARY KEY,
            ts REAL NOT NULL,
            sev TEXT NOT NULL,
            kind TEXT NOT NULL,
            text TEXT NOT NULL,
            run_id TEXT,
            batch_id TEXT,
            ack INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_events_ts ON events(ts);
        CREATE INDEX IF NOT EXISTS idx_proc_ts ON proc_5s(ts);",
    )
    .map_err(|e| format!("init schema: {e}"))
}

fn writer_loop(db_path: PathBuf, rx: Receiver<DbMsg>) {
    let Ok(mut conn) = open_conn(&db_path) else {
        return;
    };
    let mut pending: Vec<DbMsg> = Vec::with_capacity(64);
    let mut last_flush = std::time::Instant::now();

    loop {
        let timeout = Duration::from_secs(5).saturating_sub(last_flush.elapsed());
        match rx.recv_timeout(timeout) {
            Ok(DbMsg::Shutdown) => {
                if !pending.is_empty() {
                    let _ = flush_batch(&mut conn, &mut pending);
                }
                break;
            }
            Ok(msg) => {
                pending.push(msg);
                if pending.len() >= 128 || last_flush.elapsed() >= Duration::from_secs(5) {
                    let _ = flush_batch(&mut conn, &mut pending);
                    last_flush = std::time::Instant::now();
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !pending.is_empty() {
                    let _ = flush_batch(&mut conn, &mut pending);
                }
                last_flush = std::time::Instant::now();
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if !pending.is_empty() {
                    let _ = flush_batch(&mut conn, &mut pending);
                }
                break;
            }
        }
    }
}

fn flush_batch(conn: &mut Connection, pending: &mut Vec<DbMsg>) -> Result<(), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut do_rollup = false;
    for msg in pending.drain(..) {
        match msg {
            DbMsg::SysSample(s) => {
                let _ = tx.execute(
                    "INSERT OR REPLACE INTO sys_1s
                     (ts, gpu_util, gpu_mem_used_mb, gpu_mem_total_mb, gpu_power_w, gpu_temp_c,
                      gpu_clock_mhz, gpu_energy_mj, gpu_glitch, gpu_throttle, gpu_stale,
                      cpu_pct, load_1m, load_5m, load_15m, ram_used_gb, ram_total_gb,
                      swap_used_gb, swap_total_gb, disk_free_gb, disk_total_gb, running_trainers)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)",
                    params![
                        s.ts,
                        s.gpu_util,
                        s.gpu_mem_used_mb,
                        s.gpu_mem_total_mb,
                        s.gpu_power_w,
                        s.gpu_temp_c,
                        s.gpu_clock_mhz,
                        s.gpu_energy_mj.map(|v| v as i64),
                        s.gpu_glitch as i64,
                        s.gpu_throttle as i64,
                        s.gpu_stale as i64,
                        s.cpu_pct,
                        s.load_1m,
                        s.load_5m,
                        s.load_15m,
                        s.ram_used_gb,
                        s.ram_total_gb,
                        s.swap_used_gb,
                        s.swap_total_gb,
                        s.disk_free_gb,
                        s.disk_total_gb,
                        s.running_trainers as i64,
                    ],
                );
            }
            DbMsg::ProcSample(p) => {
                let _ = tx.execute(
                    "INSERT OR REPLACE INTO proc_5s (ts, run_id, pid, cpu_pct, rss_anon_mb, threads, procs)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        p.ts,
                        p.run_id,
                        p.pid as i64,
                        p.cpu_pct,
                        p.rss_anon_mb,
                        p.threads as i64,
                        p.procs as i64,
                    ],
                );
            }
            DbMsg::UpsertBatch(b) => {
                if let Ok(payload) = serde_json::to_string(&b) {
                    let _ = tx.execute(
                        "INSERT OR REPLACE INTO batches (id, latest_activity, payload) VALUES (?1, ?2, ?3)",
                        params![b.id, b.latest_activity, payload],
                    );
                }
            }
            DbMsg::UpsertRun(r) => {
                if let Ok(payload) = serde_json::to_string(&r) {
                    let _ = tx.execute(
                        "INSERT OR REPLACE INTO runs (id, batch_id, state, payload) VALUES (?1, ?2, ?3, ?4)",
                        params![r.id, r.batch_id, r.state, payload],
                    );
                }
            }
            DbMsg::InsertEvent(ev) => {
                let _ = tx.execute(
                    "INSERT OR REPLACE INTO events (id, ts, sev, kind, text, run_id, batch_id, ack)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        ev.id,
                        ev.ts,
                        ev.sev,
                        ev.kind,
                        ev.text,
                        ev.run_id,
                        ev.batch_id,
                        ev.ack as i64,
                    ],
                );
            }
            DbMsg::AckAllEvents => {
                let _ = tx.execute("UPDATE events SET ack = 1 WHERE ack = 0", []);
            }
            DbMsg::RunRollup => {
                do_rollup = true;
            }
            DbMsg::Shutdown => {}
        }
    }

    if do_rollup {
        let now = now_unix();
        // Rollup sys_1s -> sys_10s and sys_60s (excluding glitch samples from GPU aggregates)
        let _ = tx.execute(
            "INSERT OR REPLACE INTO sys_10s
             SELECT CAST(ts / 10.0 AS INTEGER) * 10.0 AS bts,
                    MIN(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                    AVG(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                    MAX(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                    AVG(CASE WHEN gpu_glitch=0 THEN gpu_mem_used_mb END),
                    MAX(CASE WHEN gpu_glitch=0 THEN gpu_mem_used_mb END),
                    AVG(gpu_mem_total_mb),
                    AVG(CASE WHEN gpu_glitch=0 THEN gpu_power_w END),
                    MAX(CASE WHEN gpu_glitch=0 THEN gpu_power_w END),
                    AVG(gpu_temp_c),
                    MAX(gpu_temp_c),
                    AVG(gpu_clock_mhz),
                    AVG(cpu_pct), MAX(cpu_pct),
                    AVG(ram_used_gb), AVG(ram_total_gb),
                    AVG(swap_used_gb), AVG(disk_free_gb),
                    MAX(running_trainers)
             FROM sys_1s WHERE ts >= ?1
             GROUP BY CAST(ts / 10.0 AS INTEGER)",
            params![now - 3600.0],
        );
        let _ = tx.execute(
            "INSERT OR REPLACE INTO sys_60s
             SELECT CAST(ts / 60.0 AS INTEGER) * 60.0 AS bts,
                    MIN(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                    AVG(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                    MAX(CASE WHEN gpu_glitch=0 THEN gpu_util END),
                    AVG(CASE WHEN gpu_glitch=0 THEN gpu_mem_used_mb END),
                    MAX(CASE WHEN gpu_glitch=0 THEN gpu_mem_used_mb END),
                    AVG(gpu_mem_total_mb),
                    AVG(CASE WHEN gpu_glitch=0 THEN gpu_power_w END),
                    MAX(CASE WHEN gpu_glitch=0 THEN gpu_power_w END),
                    AVG(gpu_temp_c),
                    MAX(gpu_temp_c),
                    AVG(gpu_clock_mhz),
                    AVG(cpu_pct), MAX(cpu_pct),
                    AVG(ram_used_gb), AVG(ram_total_gb),
                    AVG(swap_used_gb), AVG(disk_free_gb),
                    MAX(running_trainers)
             FROM sys_1s WHERE ts >= ?1
             GROUP BY CAST(ts / 60.0 AS INTEGER)",
            params![now - 7200.0],
        );
        // Retention pruning: sys_1s 48h, sys_10s 30d, proc_5s 7d, events 90d
        let _ = tx.execute("DELETE FROM sys_1s WHERE ts < ?1", params![now - 48.0 * 3600.0]);
        let _ = tx.execute("DELETE FROM sys_10s WHERE ts < ?1", params![now - 30.0 * 86400.0]);
        let _ = tx.execute("DELETE FROM proc_5s WHERE ts < ?1", params![now - 7.0 * 86400.0]);
        let _ = tx.execute("DELETE FROM events WHERE ts < ?1", params![now - 90.0 * 86400.0]);
    }

    tx.commit().map_err(|e| e.to_string())
}

pub fn now_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// MP4 cache helpers (all local cache writes stay confined to `db.rs`).
pub fn ensure_mp4_cache_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create mp4 cache dir: {e}"))
}

pub fn mp4_temp_path(dir: &Path, key: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    dir.join(format!(".tmp-{key}-{nanos}.mp4"))
}

pub fn finalize_mp4_cache(tmp: &Path, dest: &Path, dir: &Path, max_bytes: u64) -> Result<(), String> {
    fs::rename(tmp, dest).map_err(|e| format!("rename mp4 cache: {e}"))?;
    prune_mp4_cache(dir, max_bytes);
    Ok(())
}

pub fn remove_temp_file(path: &Path) {
    let _ = fs::remove_file(path);
}

pub fn write_small_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = File::create(path)?;
    f.write_all(bytes)
}

fn prune_mp4_cache(dir: &Path, max_bytes: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                let len = meta.len();
                total += len;
                let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
                files.push((path, len, mtime));
            }
        }
    }
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|(_, _, mtime)| *mtime);
    for (path, len, _) in files {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}
