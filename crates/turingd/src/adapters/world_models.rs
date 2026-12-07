//! World-models adapter (SPEC section 7).
//!
//! Strictly read-only: EVERY file read under a source root goes through `crate::fsread`.

use crate::adapters::{
    AttemptInfo, BatchKind, BatchSummary, ClipMeta, DiscoverySnapshot, LiveProcInfo, ProcRole,
    QueueState, RunConfigPayload, RunFiles, RunSummary, SourceAdapter,
};
use crate::fsread::{self, FileIdentity};
use crate::health::{LogHealthCounters, evaluate_health, median_f64, HealthInput};
use crate::config::HealthConfig;
use crate::tfevents::{self, ClipEntry};
use chrono::DateTime;
use regex::Regex;
use serde_json::Value as JsonValue;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

const RESERVED_DIRS: &[&str] = &[
    "logdir",
    "logs",
    "done",
    "results",
    "wandb",
    "evals",
    "capture",
    "recall",
    "common",
    "report",
    "claimed",
    "locks",
    "gate-view",
];

static RE_BATCH_SHA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^batch-([0-9a-f]{7})$").unwrap());
static RE_ATTEMPT_SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?P<name>.+?)\.(?:failed-(?P<stamp>\d{8}T\d{6}(?:-\d+)?)|failed\.(?P<epoch>\d{9,11})|resumed-(?P<k>\d+))$",
    )
    .unwrap()
});
static RE_QUEUE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<name>[^#\s]\S*)\s+(?P<variant>\S+)\s+(?P<seed>\d+)(?:\s+(?P<extra>.*))?$")
        .unwrap()
});
static RE_QUEUE_LOG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\[(?P<src>queue|note)\] (?:(?P<ts>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d) (?P<msg>.*)|(?P<word>start|stop) (?P<ts2>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d))$",
    )
    .unwrap()
});
static RE_JOB_HDR_NEW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\[job\] (?P<ts>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d) attempt (?P<attempt>\d+) code=(?P<code>[0-9a-f]{40}) name=(?P<name>\S+) variant=(?P<variant>\S+) seed=(?P<seed>\d+)",
    )
    .unwrap()
});
static RE_JOB_HDR_OLD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\[job\] (?P<ts>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d) code=(?P<code>[0-9a-f]{40}) name=(?P<name>\S+) variant=(?P<variant>\S+) seed=(?P<seed>\d+) resume=(?P<resume>\S+)",
    )
    .unwrap()
});
static RE_REFUSED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?P<ts>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d) exit (?P<code>\d+): (?P<why>.*)$",
    )
    .unwrap()
});
static RE_DONE_MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^step\s+(\d+)").unwrap());
static RE_SEED_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"_s(\d+)$").unwrap());
static RE_DONE_KV: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([a-z_]+)=(.*)$").unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
struct BatchFingerprint {
    entries: [Option<(i64, i64, u64)>; 7],
}

fn batch_fingerprint(batch_root: &Path) -> BatchFingerprint {
    // Note: creating/removing PAUSE, STOP, SLOTS, or claimed/ updates `batch_root`'s own dir mtime!
    let paths = [
        batch_root.to_path_buf(),
        batch_root.join("logdir"),
        batch_root.join("done"),
        batch_root.join("logs"),
        batch_root.join("queue.txt"),
        batch_root.join("queue.log"),
        batch_root.join("SLOTS"),
    ];
    let mut entries = [None; 7];
    for (i, p) in paths.iter().enumerate() {
        if let Ok(id) = fsread::file_identity(p) {
            entries[i] = Some((id.mtime_sec, id.mtime_nsec, id.size));
        }
    }
    BatchFingerprint { entries }
}

#[derive(Debug, Clone, Default)]
struct MetricsSummaryCache {
    last_step: i64,
    eval_score: Option<f64>,
    eval_best: Option<f64>,
    eval_win_rate: Option<f64>,
    total_loss: Option<f64>,
    fps_now: Option<f64>,
    fps_avg: Option<f64>,
    eval_spark: Vec<f64>,
    loss_spark: Vec<f64>,
    has_first_metric: bool,
    eval_scores: Vec<f64>,
    grad_scale_vals: Vec<f64>,
    train_nf: Option<(i64, String)>,
    other_nf: Option<(i64, String)>,
    has_train_after_first: bool,
    has_fin_img: bool,
    eval_restarts_max: f64,
}

#[derive(Debug, Clone)]
struct JobLogCacheEntry {
    dev: u64,
    ino: u64,
    offset: u64,
    headers: Vec<JobLogHeader>,
    counters: LogHealthCounters,
}

#[derive(Debug, Clone)]
struct MetricsIncCacheEntry {
    dev: u64,
    ino: u64,
    offset: u64,
    train_lines: usize,
    loss_vals: Vec<f64>,
    fps_vals: Vec<f64>,
    eval_map: BTreeMap<i64, f64>,
    summary: MetricsSummaryCache,
}

#[derive(Default)]
struct DiscoverCache {
    roots: HashMap<PathBuf, Vec<(String, String, PathBuf, BatchKind)>>,
    batches: HashMap<PathBuf, (BatchFingerprint, BatchSummary, Vec<(RunSummary, RunFiles)>)>,
    hydra: HashMap<PathBuf, (Option<FileIdentity>, Option<FileIdentity>, HydraMeta)>,
    job_logs: HashMap<PathBuf, JobLogCacheEntry>,
    metrics: HashMap<PathBuf, MetricsIncCacheEntry>,
    queue_txts: HashMap<PathBuf, (FileIdentity, Vec<QueueEntry>)>,
    queue_logs: HashMap<PathBuf, (FileIdentity, QueueLogState)>,
    logdir_ev_sets: HashMap<PathBuf, (FileIdentity, HashSet<String>)>,
    results_scans: HashMap<PathBuf, (FileIdentity, Vec<(String, String, PathBuf, HashSet<String>)>)>,
    closed_runs: HashMap<String, (FileIdentity, Option<FileIdentity>, usize, RunSummary, RunFiles, Vec<(RunSummary, RunFiles)>, Option<(f64, f64)>, f64)>,
}

pub struct WorldModelsAdapter {
    cache: Mutex<DiscoverCache>,
}

impl Default for WorldModelsAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldModelsAdapter {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(DiscoverCache::default()),
        }
    }
}

/// Incremental streaming line-by-line log header & health scanner.
/// Seeks directly to `entry.offset` when the same file has grown — O(new bytes)!
fn scan_job_log_incremental(path: &Path, id: FileIdentity, prev: Option<&JobLogCacheEntry>) -> JobLogCacheEntry {
    let mut entry = match prev {
        Some(p) if p.dev == id.dev && p.ino == id.ino && id.size >= p.offset => p.clone(),
        _ => JobLogCacheEntry {
            dev: id.dev,
            ino: id.ino,
            offset: 0,
            headers: Vec::new(),
            counters: LogHealthCounters::default(),
        },
    };
    if id.size <= entry.offset {
        return entry;
    }
    let Ok(mut f) = fsread::open_ro(path) else {
        return entry;
    };
    if entry.offset > 0 && f.seek(SeekFrom::Start(entry.offset)).is_err() {
        return entry;
    }
    let mut reader = BufReader::with_capacity(16 * 1024, f);
    let mut line = String::with_capacity(256);
    let is_fresh = (crate::db::now_unix() - id.mtime_sec as f64).abs() < 5.0;
    loop {
        line.clear();
        let n = match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        // Only hold back an incomplete trailing line while the file is actively being written
        if !line.ends_with('\n') && is_fresh {
            break;
        }
        entry.offset += n as u64;
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.starts_with("[job] ") {
            if let Some(c) = RE_JOB_HDR_NEW.captures(trimmed) {
                entry.headers.push(JobLogHeader {
                    attempt: c["attempt"].parse().unwrap_or((entry.headers.len() + 1) as u32),
                    ts: parse_iso_ts(&c["ts"]).unwrap_or(0.0),
                    code: c["code"].to_string(),
                    variant: c["variant"].to_string(),
                    seed: c["seed"].parse().unwrap_or(0),
                    resumed: false,
                });
            } else if let Some(c) = RE_JOB_HDR_OLD.captures(trimmed) {
                entry.headers.push(JobLogHeader {
                    attempt: (entry.headers.len() + 1) as u32,
                    ts: parse_iso_ts(&c["ts"]).unwrap_or(0.0),
                    code: c["code"].to_string(),
                    variant: c["variant"].to_string(),
                    seed: c["seed"].parse().unwrap_or(0),
                    resumed: &c["resume"] != "no",
                });
            }
        } else {
            entry.counters.scan_line(trimmed);
        }
    }
    entry
}

fn scan_metrics_summary_incremental(
    path: &Path,
    id: FileIdentity,
    prev: Option<&MetricsIncCacheEntry>,
) -> MetricsIncCacheEntry {
    let mut entry = match prev {
        Some(p) if p.dev == id.dev && p.ino == id.ino && id.size >= p.offset => p.clone(),
        _ => MetricsIncCacheEntry {
            dev: id.dev,
            ino: id.ino,
            offset: 0,
            train_lines: 0,
            loss_vals: Vec::new(),
            fps_vals: Vec::new(),
            eval_map: BTreeMap::new(),
            summary: MetricsSummaryCache::default(),
        },
    };
    if id.size <= entry.offset {
        return entry;
    }
    let Ok(mut f) = fsread::open_ro(path) else {
        return entry;
    };
    if entry.offset > 0 && f.seek(SeekFrom::Start(entry.offset)).is_err() {
        return entry;
    }
    let mut reader = BufReader::with_capacity(16 * 1024, f);
    let mut line = String::with_capacity(1024);
    let mut updated = false;
    let is_fresh = (crate::db::now_unix() - id.mtime_sec as f64).abs() < 5.0;

    loop {
        line.clear();
        let n = match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        if !line.ends_with('\n') && is_fresh {
            break;
        }
        entry.offset += n as u64;
        if let Some(pl) = parse_metric_line(&line) {
            updated = true;
            entry.summary.has_first_metric = true;
            if pl.step > entry.summary.last_step {
                entry.summary.last_step = pl.step;
            }
            if let Some(ref k) = pl.non_finite_train_or_fps {
                if entry.summary.train_nf.is_none() {
                    entry.summary.train_nf = Some((pl.step, k.clone()));
                }
            }
            if let Some(ref k) = pl.non_finite_other {
                if entry.summary.other_nf.is_none() {
                    entry.summary.other_nf = Some((pl.step, k.clone()));
                }
            }
            let is_t = pl.values.iter().any(|(k, _)| k.starts_with("train/"));
            if is_t {
                entry.train_lines += 1;
                if entry.train_lines >= 2 {
                    entry.summary.has_train_after_first = true;
                }
            }
            let is_first_zero = pl.step <= 300
                && pl.values.iter().any(|(k, v)| k == "fps/fps" && *v == 0.0);
            for (k, v) in pl.values {
                match k.as_str() {
                    "episode/eval_score" if v.is_finite() => {
                        entry.eval_map.insert(pl.step, v);
                    }
                    "episode/eval_win_rate" if v.is_finite() => {
                        entry.summary.eval_win_rate = Some(v);
                    }
                    "train/opt/loss" if v.is_finite() => {
                        entry.summary.total_loss = Some(v);
                        entry.loss_vals.push(v);
                    }
                    "train/loss/image" if v.is_finite() => {
                        entry.summary.has_fin_img = true;
                    }
                    "train/opt/grad_scale" if v.is_finite() => {
                        entry.summary.grad_scale_vals.push(v);
                    }
                    "eval/worker_restarts" if v.is_finite() => {
                        if v > entry.summary.eval_restarts_max {
                            entry.summary.eval_restarts_max = v;
                        }
                    }
                    "fps/fps" if v.is_finite() && !is_first_zero && v > 0.0 => {
                        entry.summary.fps_now = Some(v);
                        entry.fps_vals.push(v);
                    }
                    _ => {}
                }
            }
        }
    }
    if updated {
        entry.summary.eval_scores = entry.eval_map.values().copied().collect();
        entry.summary.eval_score = entry.summary.eval_scores.last().copied();
        entry.summary.eval_best = entry
            .summary
            .eval_scores
            .iter()
            .copied()
            .fold(None, |a: Option<f64>, v| Some(a.map_or(v, |x| x.max(v))));
        entry.summary.eval_spark = downsample_spark(&entry.summary.eval_scores, 40);
        entry.summary.loss_spark = downsample_spark(&entry.loss_vals, 40);
        if !entry.fps_vals.is_empty() {
            entry.summary.fps_avg = median_f64(&entry.fps_vals);
        }
    }
    entry
}

#[derive(Debug, Clone)]
pub struct ParsedMetricLine {
    pub step: i64,
    pub values: Vec<(String, f64)>,
    pub non_finite_train_or_fps: Option<String>,
    pub non_finite_other: Option<String>,
}

/// Sanitize Python's bare `NaN`, `Infinity`, `-Infinity` in JSONL lines before parsing.
pub fn sanitize_json_nonfinite(line: &str) -> (String, bool) {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len() + 16);
    let mut in_str = false;
    let mut esc = false;
    let mut had_nonfinite = false;
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            out.push(b as char);
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        let rest = &line[i..];
        let prev_ok = i == 0
            || matches!(
                bytes[i - 1],
                b':' | b',' | b'[' | b' ' | b'\t'
            );
        if prev_ok {
            if rest.starts_with("-Infinity") && next_delim(bytes, i + 9) {
                out.push_str("\"-Infinity\"");
                had_nonfinite = true;
                i += 9;
                continue;
            }
            if rest.starts_with("Infinity") && next_delim(bytes, i + 8) {
                out.push_str("\"Infinity\"");
                had_nonfinite = true;
                i += 8;
                continue;
            }
            if rest.starts_with("NaN") && next_delim(bytes, i + 3) {
                out.push_str("\"NaN\"");
                had_nonfinite = true;
                i += 3;
                continue;
            }
        }
        // Safe UTF-8 char step
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, had_nonfinite)
}

#[inline]
fn next_delim(bytes: &[u8], idx: usize) -> bool {
    idx >= bytes.len()
        || matches!(
            bytes[idx],
            b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n'
        )
}

pub fn parse_metric_line(line: &str) -> Option<ParsedMetricLine> {
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.starts_with('{') {
        return None;
    }
    let (sanitized, had_nf) = if trimmed.contains("NaN") || trimmed.contains("Infinity") {
        sanitize_json_nonfinite(trimmed)
    } else {
        (String::new(), false)
    };
    let src = if had_nf { sanitized.as_str() } else { trimmed };
    let val: JsonValue = serde_json::from_str(src).ok()?;
    let obj = val.as_object()?;
    let step = obj
        .get("step")
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))?;

    let mut values = Vec::with_capacity(obj.len());
    let mut non_finite_train_or_fps = None;
    let mut non_finite_other = None;

    for (k, v) in obj {
        if k == "step" {
            continue;
        }
        let num = match v {
            JsonValue::Number(n) => n.as_f64(),
            JsonValue::String(s) if s == "NaN" => Some(f64::NAN),
            JsonValue::String(s) if s == "Infinity" => Some(f64::INFINITY),
            JsonValue::String(s) if s == "-Infinity" => Some(f64::NEG_INFINITY),
            _ => None,
        };
        if let Some(f) = num {
            if !f.is_finite() {
                if k.starts_with("train/") || k == "fps/fps" {
                    if non_finite_train_or_fps.is_none() {
                        non_finite_train_or_fps = Some(k.clone());
                    }
                } else if non_finite_other.is_none() {
                    non_finite_other = Some(k.clone());
                }
            }
            values.push((k.clone(), f));
        }
    }

    Some(ParsedMetricLine {
        step,
        values,
        non_finite_train_or_fps,
        non_finite_other,
    })
}

pub fn parse_iso_ts(s: &str) -> Option<f64> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.timestamp() as f64 + dt.timestamp_subsec_nanos() as f64 * 1e-9)
}

pub fn strip_attempt_suffix(raw: &str) -> (String, Option<String>) {
    if let Some(caps) = RE_ATTEMPT_SUFFIX.captures(raw) {
        let base = caps.name("name").unwrap().as_str().to_string();
        let suffix = raw[base.len() + 1..].to_string();
        (base, Some(suffix))
    } else {
        (raw.to_string(), None)
    }
}

#[derive(Debug, Clone, Default)]
pub struct QueueEntry {
    pub name: String,
    pub variant: String,
    pub seed: i64,
    pub extra: Option<String>,
    pub pos: u32,
}

pub fn parse_queue_txt(text: &str) -> Vec<QueueEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(c) = RE_QUEUE_LINE.captures(l) {
            let pos = (out.len() + 1) as u32;
            out.push(QueueEntry {
                name: c["name"].to_string(),
                variant: c["variant"].to_string(),
                seed: c["seed"].parse().unwrap_or(0),
                extra: c.name("extra").map(|m| m.as_str().to_string()),
                pos,
            });
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct QueueLogState {
    pub last_gate_reason: Option<String>,
    pub last_event_per_run: HashMap<String, (f64, String)>,
    pub latest_ts: f64,
}

pub fn parse_queue_log(text: &str) -> QueueLogState {
    let mut st = QueueLogState::default();
    for line in text.lines() {
        let Some(caps) = RE_QUEUE_LOG.captures(line.trim()) else {
            continue;
        };
        if let Some(ts_str) = caps.name("ts").map(|m| m.as_str()) {
            let ts = parse_iso_ts(ts_str).unwrap_or(0.0);
            if ts > st.latest_ts {
                st.latest_ts = ts;
            }
            let msg = caps.name("msg").map(|m| m.as_str()).unwrap_or("");
            if msg.starts_with("start:") {
                st.last_gate_reason = None;
                if let Some(name) = msg.strip_prefix("start:").and_then(|s| s.split_whitespace().next()) {
                    st.last_event_per_run.insert(name.to_string(), (ts, msg.to_string()));
                }
            } else if msg.starts_with("nothing left to start") {
                st.last_gate_reason = Some("nothing left to start in queue.txt".into());
            } else if msg.starts_with("nvidia-smi ")
                || msg.starts_with("waiting:")
                || msg.starts_with("CODE_SHA ")
            {
                st.last_gate_reason = Some(msg.to_string());
            } else if let Some(rest) = msg.strip_prefix("RETRY ") {
                if let Some(name) = rest.split(':').next() {
                    st.last_event_per_run
                        .insert(name.trim().to_string(), (ts, format!("RETRY {rest}")));
                }
            } else if let Some(rest) = msg.strip_prefix("FAILED ") {
                if let Some(name) = rest.split(|c: char| c.is_whitespace() || c == ':').next() {
                    if name != "step" {
                        st.last_event_per_run
                            .insert(name.to_string(), (ts, format!("FAILED {rest}")));
                    }
                }
            } else if msg.contains(": logdir moved to ") {
                if let Some(name) = msg.split(':').next() {
                    st.last_event_per_run
                        .insert(name.trim().to_string(), (ts, msg.to_string()));
                }
            } else if let Some(rest) = msg.strip_prefix("done ") {
                if let Some(name) = rest.split(':').next() {
                    st.last_event_per_run
                        .insert(name.trim().to_string(), (ts, msg.to_string()));
                }
            } else if let Some(rest) = msg.strip_prefix("REFUSED ") {
                if let Some(name) = rest.split_whitespace().next() {
                    st.last_event_per_run
                        .insert(name.to_string(), (ts, msg.to_string()));
                }
            }
        } else if let Some(ts2) = caps.name("ts2").map(|m| m.as_str()) {
            let ts = parse_iso_ts(ts2).unwrap_or(0.0);
            if ts > st.latest_ts {
                st.latest_ts = ts;
            }
        }
    }
    st
}

#[derive(Debug, Clone, Default)]
pub struct DoneRecord {
    pub complete: bool,
    pub resumed: bool,
    pub attempts: Option<u32>,
    pub exit_train: Option<i32>,
    pub exit_archive: Option<i32>,
    pub exit_health: Option<i32>,
    pub cuda_graph_skips: Option<i32>,
    pub recompiles: Option<i32>,
    pub recompile_limit_hits: Option<i32>,
    pub exit_eval: Option<i32>,
    pub exit_capture: Option<i32>,
    pub exit_recall: Option<i32>,
    pub exit_common: Option<i32>,
    pub train_seconds: Option<f64>,
    pub total_seconds: Option<f64>,
    pub code: Option<String>,
    pub end_ts: Option<f64>,
}

pub fn parse_done_file(text: &str) -> Option<DoneRecord> {
    let line = text.lines().rev().find(|l| !l.trim().is_empty())?;
    let mut rec = DoneRecord::default();
    for tok in line.split_whitespace() {
        let Some(c) = RE_DONE_KV.captures(tok) else {
            continue;
        };
        let k = &c[1];
        let v = &c[2];
        match k {
            "resumed" => rec.resumed = v == "yes" || v == "true" || v == "checkpoint.resume=True",
            "attempts" => rec.attempts = v.parse().ok(),
            "exit_train" => rec.exit_train = v.parse().ok(),
            "exit_archive" => rec.exit_archive = v.parse().ok(),
            "exit_health" => rec.exit_health = v.parse().ok(),
            "cuda_graph_skips" => rec.cuda_graph_skips = v.parse().ok(),
            "recompiles" => rec.recompiles = v.parse().ok(),
            "recompile_limit_hits" => rec.recompile_limit_hits = v.parse().ok(),
            "exit_eval" => rec.exit_eval = v.parse().ok(),
            "exit_capture" => rec.exit_capture = v.parse().ok(),
            "exit_recall" => rec.exit_recall = v.parse().ok(),
            "exit_common" => rec.exit_common = v.parse().ok(),
            "train_seconds" => rec.train_seconds = v.parse().ok(),
            "total_seconds" => rec.total_seconds = v.parse().ok(),
            "code" => {
                if !v.is_empty() {
                    rec.code = Some(v.to_string());
                }
            }
            "end" => {
                rec.complete = true;
                rec.end_ts = parse_iso_ts(v);
            }
            _ => {}
        }
    }
    if rec.complete { Some(rec) } else { None }
}

#[derive(Debug, Clone, Default)]
pub struct TrainMarkerRecord {
    pub attempts: Option<u32>,
    pub et: Option<i32>,
    pub ea: Option<i32>,
    pub eh: Option<i32>,
    pub skips: Option<i32>,
    pub recomp: Option<i32>,
    pub limit: Option<i32>,
    pub train_s: Option<f64>,
}

pub fn parse_train_file(text: &str) -> TrainMarkerRecord {
    let mut r = TrainMarkerRecord::default();
    for line in text.lines() {
        if let Some((k, v)) = line.trim().split_once('=') {
            match k {
                "attempts" => r.attempts = v.parse().ok(),
                "et" => r.et = v.parse().ok(),
                "ea" => r.ea = v.parse().ok(),
                "eh" => r.eh = v.parse().ok(),
                "skips" => r.skips = v.parse().ok(),
                "recomp" => r.recomp = v.parse().ok(),
                "limit" => r.limit = v.parse().ok(),
                "train_s" => r.train_s = v.parse().ok(),
                _ => {}
            }
        }
    }
    r
}

#[derive(Debug, Clone)]
pub struct RefusedRecord {
    pub ts: f64,
    pub code: i32,
    pub why: String,
}

pub fn parse_refused_file(text: &str) -> Option<RefusedRecord> {
    let line = text.lines().rev().find(|l| !l.trim().is_empty())?;
    let c = RE_REFUSED.captures(line.trim())?;
    Some(RefusedRecord {
        ts: parse_iso_ts(&c["ts"]).unwrap_or(0.0),
        code: c["code"].parse().unwrap_or(90),
        why: c["why"].to_string(),
    })
}

#[derive(Debug, Clone)]
pub struct JobLogHeader {
    pub attempt: u32,
    pub ts: f64,
    pub code: String,
    pub variant: String,
    pub seed: i64,
    pub resumed: bool,
}

pub fn parse_job_log_headers(text: &str) -> (Vec<JobLogHeader>, LogHealthCounters) {
    let mut headers = Vec::new();
    let mut counters = LogHealthCounters::default();
    for line in text.lines() {
        if line.starts_with("[job] ") {
            if let Some(c) = RE_JOB_HDR_NEW.captures(line) {
                headers.push(JobLogHeader {
                    attempt: c["attempt"].parse().unwrap_or((headers.len() + 1) as u32),
                    ts: parse_iso_ts(&c["ts"]).unwrap_or(0.0),
                    code: c["code"].to_string(),
                    variant: c["variant"].to_string(),
                    seed: c["seed"].parse().unwrap_or(0),
                    resumed: false,
                });
            } else if let Some(c) = RE_JOB_HDR_OLD.captures(line) {
                headers.push(JobLogHeader {
                    attempt: (headers.len() + 1) as u32,
                    ts: parse_iso_ts(&c["ts"]).unwrap_or(0.0),
                    code: c["code"].to_string(),
                    variant: c["variant"].to_string(),
                    seed: c["seed"].parse().unwrap_or(0),
                    resumed: &c["resume"] != "no",
                });
            }
        } else {
            counters.scan_line(line);
        }
    }
    (headers, counters)
}

#[derive(Debug, Clone, Default)]
pub struct HydraMeta {
    pub issue: Option<String>,
    pub purpose: Option<String>,
    pub variant: Option<String>,
    pub notes: Option<String>,
    pub seed: Option<i64>,
    pub task: Option<String>,
    pub total_steps: Option<i64>,
    pub resumed_override: bool,
}

pub fn read_hydra_meta(logdir: &Path) -> HydraMeta {
    let mut meta = HydraMeta::default();
    let hydra = logdir.join(".hydra");

    let cfg_path = hydra.join("config.yaml");
    if let Ok(text) = fsread::read_string(&cfg_path) {
        if let Ok(yaml) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text) {
            if let Some(run) = yaml.get("run") {
                meta.issue = yaml_str(run.get("issue"));
                meta.purpose = yaml_str(run.get("purpose"));
                meta.variant = yaml_str(run.get("variant"));
                meta.notes = yaml_str(run.get("notes"));
            }
            meta.seed = yaml_i64(yaml.get("seed"));
            if let Some(env) = yaml.get("env") {
                meta.task = yaml_str(env.get("task"));
                meta.total_steps = yaml_i64(env.get("steps"));
            }
        }
    }

    let ov_path = hydra.join("overrides.yaml");
    if let Ok(text) = fsread::read_string(&ov_path) {
        for ov in parse_overrides_yaml(&text) {
            if ov == "checkpoint.resume=True" || ov == "checkpoint.resume=true" {
                meta.resumed_override = true;
            }
            if meta.variant.is_none() {
                if let Some(v) = ov
                    .strip_prefix("+run.variant=")
                    .or_else(|| ov.strip_prefix("run.variant="))
                {
                    meta.variant = Some(v.trim_matches(&['\'', '"'][..]).to_string());
                }
            }
            if meta.seed.is_none() {
                if let Some(s) = ov.strip_prefix("seed=") {
                    meta.seed = s.parse().ok();
                }
            }
            if meta.issue.is_none() {
                if let Some(iss) = ov
                    .strip_prefix("+run.issue=")
                    .or_else(|| ov.strip_prefix("run.issue="))
                {
                    meta.issue = Some(iss.trim_matches(&['\'', '"'][..]).to_string());
                }
            }
            if meta.task.is_none() {
                if let Some(t) = ov.strip_prefix("env.task=") {
                    meta.task = Some(t.trim_matches(&['\'', '"'][..]).to_string());
                }
            }
            if meta.total_steps.is_none() {
                if let Some(st) = ov.strip_prefix("env.steps=") {
                    meta.total_steps = st.parse::<f64>().ok().map(|f| f as i64);
                }
            }
        }
    }

    meta
}

pub fn parse_overrides_yaml(text: &str) -> Vec<String> {
    if let Ok(list) = serde_yaml_ng::from_str::<Vec<String>>(text) {
        return list;
    }
    text.lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix("- ")
                .map(|s| s.trim().trim_matches(&['\'', '"'][..]).to_string())
        })
        .collect()
}

pub fn read_run_config_payload(logdir: &Path) -> RunConfigPayload {
    let hydra = logdir.join(".hydra");
    let overrides = fsread::read_string(&hydra.join("overrides.yaml"))
        .map(|t| parse_overrides_yaml(&t))
        .unwrap_or_default();

    let full = fsread::read_string(&hydra.join("config.yaml"))
        .ok()
        .and_then(|t| serde_yaml_ng::from_str::<JsonValue>(&t).ok())
        .unwrap_or(JsonValue::Null);

    let mut highlights = BTreeMap::new();
    let paths: &[(&str, &[&str])] = &[
        ("run.issue", &["run", "issue"]),
        ("run.purpose", &["run", "purpose"]),
        ("run.variant", &["run", "variant"]),
        ("run.notes", &["run", "notes"]),
        ("seed", &["seed"]),
        ("env.task", &["env", "task"]),
        ("env.steps", &["env", "steps"]),
        ("trainer.eval_every", &["trainer", "eval_every"]),
        ("trainer.update_log_every", &["trainer", "update_log_every"]),
        ("model.deter", &["model", "deter"]),
        ("model.hidden", &["model", "hidden"]),
        ("model.discrete", &["model", "discrete"]),
        ("model.rssm.stoch", &["model", "rssm", "stoch"]),
        ("model.carry_memory.enabled", &["model", "carry_memory", "enabled"]),
        ("model.slot_memory.enabled", &["model", "slot_memory", "enabled"]),
        ("model.frame_diff.enabled", &["model", "frame_diff", "enabled"]),
        ("model.frame_diff.feed_gru", &["model", "frame_diff", "feed_gru"]),
        ("model.detail_stream.mode", &["model", "detail_stream", "mode"]),
    ];
    for &(label, keys) in paths {
        let mut cur = &full;
        for &k in keys {
            cur = match cur.get(k) {
                Some(v) => v,
                None => {
                    cur = &JsonValue::Null;
                    break;
                }
            };
        }
        if !cur.is_null() {
            highlights.insert(label.to_string(), cur.clone());
        }
    }

    RunConfigPayload {
        overrides,
        highlights,
        full,
    }
}

fn yaml_str(v: Option<&serde_yaml_ng::Value>) -> Option<String> {
    match v? {
        serde_yaml_ng::Value::String(s) if !s.is_empty() && !s.starts_with("${") => Some(s.clone()),
        serde_yaml_ng::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn yaml_i64(v: Option<&serde_yaml_ng::Value>) -> Option<i64> {
    match v? {
        serde_yaml_ng::Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        serde_yaml_ng::Value::String(s) => s.parse::<f64>().ok().map(|f| f as i64),
        _ => None,
    }
}

/// Complete parsed series + clip index for a run (kept in the 64-entry RAM LRU).
#[derive(Debug, Clone)]
pub struct ParsedRunData {
    pub steps: Vec<i64>,
    pub step_times: Vec<f64>,
    pub times_estimated: bool,
    pub series: BTreeMap<String, Vec<f64>>,
    pub clips: HashMap<(String, i64), ClipEntry>,
    pub clip_list: Vec<ClipMeta>,
    pub resumed_from_events: bool,
    pub train_or_fps_non_finite: Option<(i64, String)>,
    pub other_non_finite: Option<(i64, String)>,
    pub grad_scale_values: Vec<f64>,
    pub eval_scores: Vec<f64>,
    pub eval_best: Option<f64>,
    pub eval_win_rate: Option<f64>,
    pub total_loss_last: Option<f64>,
    pub fps_values_no_first: Vec<f64>,
    pub has_training_line_after_first: bool,
    pub has_finite_loss_image: bool,
    pub eval_worker_restarts_max: f64,
    pub last_step: i64,
    pub eval_spark: Vec<f64>,
    pub loss_spark: Vec<f64>,
    pub raw_step_times_pairs: Vec<(i64, f64)>,
}

impl Default for ParsedRunData {
    fn default() -> Self {
        Self {
            steps: Vec::new(),
            step_times: Vec::new(),
            times_estimated: false,
            series: BTreeMap::new(),
            clips: HashMap::new(),
            clip_list: Vec::new(),
            resumed_from_events: false,
            train_or_fps_non_finite: None,
            other_non_finite: None,
            grad_scale_values: Vec::new(),
            eval_scores: Vec::new(),
            eval_best: None,
            eval_win_rate: None,
            total_loss_last: None,
            fps_values_no_first: Vec::new(),
            has_training_line_after_first: false,
            has_finite_loss_image: false,
            eval_worker_restarts_max: 0.0,
            last_step: 0,
            eval_spark: Vec::new(),
            loss_spark: Vec::new(),
            raw_step_times_pairs: Vec::new(),
        }
    }
}

/// Downsample a sequence to at most `max_pts` points preserving first, last, and shape.
pub fn downsample_spark(vals: &[f64], max_pts: usize) -> Vec<f64> {
    let finite: Vec<f64> = vals.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.len() <= max_pts || max_pts < 2 {
        return finite;
    }
    let mut out = Vec::with_capacity(max_pts);
    let last_idx = finite.len() - 1;
    for i in 0..max_pts {
        let idx = (i * last_idx) / (max_pts - 1);
        out.push(finite[idx]);
    }
    out
}

/// Parse a run's `metrics.jsonl` + event files (or `results/.../media/`) into `ParsedRunData`.
pub fn parse_run_full(
    logdir: Option<&Path>,
    results_dir: Option<&Path>,
    started_at: Option<f64>,
    ended_at: Option<f64>,
) -> ParsedRunData {
    let mut data = ParsedRunData::default();

    // Choose effective logdir (prefer main logdir, fallback to results_dir/logdir)
    let eff_logdir = logdir
        .filter(|p| fsread::is_real_dir(p))
        .map(PathBuf::from)
        .or_else(|| {
            results_dir
                .map(|r| r.join("logdir"))
                .filter(|p| fsread::is_real_dir(p))
        });

    // 1. Scan event files in filename-epoch order for clip index + wall times
    let mut event_step_times: Vec<(i64, f64)> = Vec::new();
    let mut all_clips: Vec<ClipEntry> = Vec::new();

    if let Some(ref ld) = eff_logdir {
        let mut ev_files: Vec<(i64, PathBuf)> = Vec::new();
        if let Ok(rd) = fsread::read_dir(ld) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Some((epoch, _pid)) = tfevents::parse_tfevents_filename(&name) {
                    ev_files.push((epoch, entry.path()));
                }
            }
        }
        ev_files.sort_by_key(|(ep, _)| *ep);
        if ev_files.len() >= 2 {
            data.resumed_from_events = true;
        }
        for (_, ev_path) in &ev_files {
            if let Ok((scan, _)) = tfevents::scan_file_from(ev_path, 0, None) {
                for st in scan.step_times {
                    event_step_times.push((st.step, st.wall_time));
                }
                all_clips.extend(scan.clips);
            }
        }
    }

    // Also index pre-extracted GIFs in results_dir/media/<tag>/<step8>.gif when no event clip exists
    if let Some(rd) = results_dir {
        let media = rd.join("media");
        if fsread::is_real_dir(&media) {
            if let Ok(tags_rd) = fsread::read_dir(&media) {
                for tag_ent in tags_rd.flatten() {
                    let tag_path = tag_ent.path();
                    if !fsread::is_real_dir(&tag_path) {
                        continue;
                    }
                    let tag = tag_ent.file_name().to_string_lossy().into_owned();
                    if let Ok(files_rd) = fsread::read_dir(&tag_path) {
                        for fent in files_rd.flatten() {
                            let fname = fent.file_name().to_string_lossy().into_owned();
                            let Some(stem) = fname.strip_suffix(".gif") else {
                                continue;
                            };
                            let Ok(step) = stem.parse::<i64>() else {
                                continue;
                            };
                            if let Ok(id) = fsread::file_identity(&fent.path()) {
                                let wt = id.mtime_sec as f64;
                                all_clips.push(ClipEntry {
                                    tag: tag.clone(),
                                    step,
                                    wall_time: wt,
                                    dev: id.dev,
                                    ino: id.ino,
                                    path: fent.path(),
                                    gif_offset: 0,
                                    gif_len: id.size,
                                    width: 0,
                                    height: 0,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    data.clips = tfevents::dedup_clips(all_clips);
    rebuild_clip_list(&mut data);

    // 2. Parse metrics.jsonl
    let mut parsed_lines: Vec<ParsedMetricLine> = Vec::new();
    if let Some(ref ld) = eff_logdir {
        let metrics_path = ld.join("metrics.jsonl");
        if let Ok(text) = fsread::read_string(&metrics_path) {
            for line in text.lines() {
                if let Some(pl) = parse_metric_line(line) {
                    parsed_lines.push(pl);
                }
            }
        }
    }

    // Align step_times: n-th line of metrics.jsonl corresponds to n-th write group in event_step_times
    // Handle resumed runs where steps go backwards: newest wins for repeated step per key.
    let mut raw_rows: Vec<(i64, f64, ParsedMetricLine)> = Vec::with_capacity(parsed_lines.len());
    let has_ev_times = !event_step_times.is_empty();
    data.times_estimated = !has_ev_times && !parsed_lines.is_empty();

    let n_lines = parsed_lines.len();
    let t_start = started_at.unwrap_or(0.0);
    let t_end = ended_at.unwrap_or(t_start);

    for (idx, pl) in parsed_lines.into_iter().enumerate() {
        let wt = if idx < event_step_times.len() && event_step_times[idx].0 == pl.step {
            event_step_times[idx].1
        } else if idx < event_step_times.len() {
            event_step_times[idx].1
        } else if let Some(&(_, last_wt)) = event_step_times.last() {
            last_wt
        } else if n_lines > 1 && t_end > t_start {
            t_start + (t_end - t_start) * (idx as f64 / (n_lines - 1) as f64)
        } else {
            t_start
        };
        raw_rows.push((pl.step, wt, pl));
    }

    // Deduplicate repeated steps (newest wins) while preserving step order for each metric key
    // We store dense aligned arrays keyed by unique sorted steps so uPlot gets one x-axis cleanly!
    let mut step_index: BTreeMap<i64, usize> = BTreeMap::new();
    let mut step_wall: BTreeMap<i64, f64> = BTreeMap::new();
    let mut key_step_vals: BTreeMap<String, BTreeMap<i64, f64>> = BTreeMap::new();

    let mut train_line_count = 0usize;
    for (step, wt, pl) in raw_rows {
        step_wall.insert(step, wt);
        if pl.step > data.last_step {
            data.last_step = pl.step;
        }
        if let Some(ref k) = pl.non_finite_train_or_fps {
            if data.train_or_fps_non_finite.is_none() {
                data.train_or_fps_non_finite = Some((step, k.clone()));
            }
        }
        if let Some(ref k) = pl.non_finite_other {
            if data.other_non_finite.is_none() {
                data.other_non_finite = Some((step, k.clone()));
            }
        }
        let is_train_line = pl.values.iter().any(|(k, _)| k.starts_with("train/"));
        if is_train_line {
            train_line_count += 1;
            if train_line_count >= 2 {
                data.has_training_line_after_first = true;
            }
        }

        let is_first_zero_fps = step <= 300
            && pl
                .values
                .iter()
                .any(|(k, v)| k == "fps/fps" && *v == 0.0);

        for (k, v) in pl.values {
            if k == "train/loss/image" && v.is_finite() {
                data.has_finite_loss_image = true;
            }
            if k == "train/opt/grad_scale" && v.is_finite() {
                data.grad_scale_values.push(v);
            }
            if k == "eval/worker_restarts" && v.is_finite() && v > data.eval_worker_restarts_max {
                data.eval_worker_restarts_max = v;
            }
            if k == "fps/fps" && v.is_finite() && !is_first_zero_fps && v > 0.0 {
                data.fps_values_no_first.push(v);
            }
            key_step_vals.entry(k).or_default().insert(step, v);
        }
    }

    let n_steps = step_wall.len();
    data.steps = Vec::with_capacity(n_steps);
    data.step_times = Vec::with_capacity(n_steps);
    data.raw_step_times_pairs = Vec::with_capacity(n_steps);

    for (idx, (s, wt)) in step_wall.into_iter().enumerate() {
        step_index.insert(s, idx);
        data.steps.push(s);
        data.step_times.push(wt);
        data.raw_step_times_pairs.push((s, wt));
    }

    for (k, smap) in key_step_vals {
        let mut col = vec![f64::NAN; n_steps];
        for (s, v) in smap {
            if let Some(&idx) = step_index.get(&s) {
                col[idx] = v;
            }
        }
        data.series.insert(k, col);
    }

    // Derived summary stats
    if let Some(evals) = data.series.get("episode/eval_score") {
        data.eval_scores = evals.iter().copied().filter(|v| v.is_finite()).collect();
        data.eval_best = data
            .eval_scores
            .iter()
            .copied()
            .fold(None, |acc: Option<f64>, v| {
                Some(acc.map_or(v, |a| a.max(v)))
            });
        data.eval_spark = downsample_spark(&data.eval_scores, 40);
    }
    if let Some(wr) = data.series.get("episode/eval_win_rate") {
        data.eval_win_rate = wr.iter().rev().copied().find(|v| v.is_finite());
    }
    if let Some(loss) = data.series.get("train/opt/loss") {
        let fin: Vec<f64> = loss.iter().copied().filter(|v| v.is_finite()).collect();
        data.total_loss_last = fin.last().copied();
        data.loss_spark = downsample_spark(&fin, 40);
    }

    data
}

pub fn rebuild_clip_list(data: &mut ParsedRunData) {
    let mut list: Vec<ClipMeta> = data
        .clips
        .values()
        .map(|c| ClipMeta {
            tag: c.tag.clone(),
            step: c.step,
            v: c.wall_time,
            bytes: c.gif_len,
            w: c.width,
            h: c.height,
        })
        .collect();
    list.sort_by(|a, b| a.tag.cmp(&b.tag).then_with(|| a.step.cmp(&b.step)));
    data.clip_list = list;
}

/// Encode `ParsedRunData` into the zero-copy binary format of SPEC section 8:
/// `[4-byte u32 LE header_len][JSON header][padding to 8-byte align][Float64 LE arrays...]`
/// Header JSON: `{ "n": N, "times_estimated": bool, "step_offset": 0, "time_offset": N*8,
///                 "keys": [{ "key": "...", "offset": byte_off, "n": N }] }`
/// Plus `"clips": [...]` so the UI gets the full clip index in the exact same single request!
pub fn encode_series_binary(data: &ParsedRunData) -> Vec<u8> {
    let n = data.steps.len();
    let stride_bytes = n * 8;
    let mut keys_meta = Vec::with_capacity(data.series.len());

    // Block 0 = steps (as f64), Block 1 = step_times (as f64), Block 2.. = each metric key
    let mut cur_offset = stride_bytes * 2;
    for key in data.series.keys() {
        keys_meta.push(serde_json::json!({
            "key": key,
            "n": n,
            "offset": cur_offset,
        }));
        cur_offset += stride_bytes;
    }

    let header_json = serde_json::json!({
        "n": n,
        "times_estimated": data.times_estimated,
        "step_offset": 0,
        "time_offset": stride_bytes,
        "keys": keys_meta,
        "clips": data.clip_list,
    });
    let header_bytes = serde_json::to_vec(&header_json).unwrap();
    // Pad header so the Float64 payload starts at an exact 8-byte boundary (4 + padded_len % 8 == 0)
    let raw_prefix = 4 + header_bytes.len();
    let pad = (8 - (raw_prefix % 8)) % 8;
    let padded_header_len = header_bytes.len() + pad;

    let total_bytes = 4 + padded_header_len + cur_offset;
    let mut out = Vec::with_capacity(total_bytes);
    out.extend_from_slice(&(padded_header_len as u32).to_le_bytes());
    out.extend_from_slice(&header_bytes);
    for _ in 0..pad {
        out.push(b' ');
    }

    // Write steps as f64
    for &s in &data.steps {
        out.extend_from_slice(&(s as f64).to_le_bytes());
    }
    // Write step_times as f64
    for &t in &data.step_times {
        out.extend_from_slice(&t.to_le_bytes());
    }
    // Write each series column
    for col in data.series.values() {
        for &v in col {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

fn is_batch_root(d: &Path) -> bool {
    fsread::is_real_dir(&d.join("logdir"))
        && (fsread::is_real_dir(&d.join("logs")) || fsread::is_real_dir(&d.join("done")))
}

fn list_tfevents_basenames(dir: &Path) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(rd) = fsread::read_dir(dir) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            if name.starts_with("events.out.tfevents.") {
                set.insert(name);
            }
        }
    }
    set
}

fn find_results_dirs(batch_root: &Path) -> Vec<(String, String, PathBuf)> {
    // Returns (issue_key, run_folder_name, path) for batch_root/results/<KEY>/<name>
    let mut out = Vec::new();
    let res_root = batch_root.join("results");
    if !fsread::is_real_dir(&res_root) {
        return out;
    }
    let Ok(keys_rd) = fsread::read_dir(&res_root) else {
        return out;
    };
    for kent in keys_rd.flatten() {
        let kpath = kent.path();
        if !fsread::is_real_dir(&kpath) {
            continue;
        }
        let key_name = kent.file_name().to_string_lossy().into_owned();
        if key_name == "set-aside" {
            continue;
        }
        if let Ok(runs_rd) = fsread::read_dir(&kpath) {
            for rent in runs_rd.flatten() {
                let rpath = rent.path();
                if !fsread::is_real_dir(&rpath) {
                    continue;
                }
                let rname = rent.file_name().to_string_lossy().into_owned();
                out.push((key_name.clone(), rname, rpath));
            }
        }
    }
    out
}

fn read_run_json(dir: &Path) -> Option<JsonValue> {
    let text = fsread::read_string(&dir.join("run.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn infer_scoring_stage(
    batch_root: &Path,
    run_name: &str,
    issue_key: Option<&str>,
    has_train_files: bool,
    live_scorer_stage: Option<&str>,
) -> String {
    if let Some(st) = live_scorer_stage {
        return st.to_string();
    }
    if has_train_files {
        let key = issue_key.unwrap_or("GH-395");
        if !fsread::is_file(&batch_root.join("results").join(key).join(run_name).join("run.json")) {
            return "archive".into();
        }
        if !fsread::exists(&batch_root.join("logs").join(format!("{run_name}.health.txt"))) {
            return "health".into();
        }
        if !fsread::is_file(&batch_root.join("done").join(format!("{run_name}.train"))) {
            return "health".into();
        }
        if !fsread::is_file(&batch_root.join("evals").join(format!("{run_name}.json"))) {
            return "eval".into();
        }
        if !fsread::is_file(&batch_root.join("capture").join(format!("{run_name}.npz"))) {
            return "capture".into();
        }
        if !fsread::is_file(&batch_root.join("recall").join(format!("{run_name}.json"))) {
            return "recall".into();
        }
        if !fsread::is_file(&batch_root.join("common").join(format!("{run_name}.json"))) {
            return "common".into();
        }
    }
    "scoring".into()
}

/// Pure state classification function (also directly unit-tested against section 7.4 table).
#[derive(Debug, Clone, Default)]
pub struct StateEvidence {
    pub has_live_trainer: bool,
    pub has_first_metric: bool,
    pub has_live_scorer: bool,
    pub has_live_job_sh: bool,
    pub live_scorer_stage: Option<String>,
    pub last_qlog_retry_or_moved: bool,
    pub logdir_exists: bool,
    pub has_done_marker: bool,
    pub has_train_file: bool,
    pub claimed_age_secs: Option<f64>,
    pub done_exit_train: Option<i32>,
    pub done_is_clean: bool,
    pub refused_newer_than_done: bool,
    pub in_queue_txt: bool,
    pub has_claim: bool,
    pub has_done_file: bool,
}

pub fn classify_run_state(ev: &StateEvidence, inferred_scoring_stage: &str) -> (String, Option<String>) {
    // 1. training (shown as starting until first metrics line)
    if ev.has_live_trainer {
        if ev.has_first_metric {
            return ("training".into(), None);
        } else {
            return ("starting".into(), None);
        }
    }
    // 2. scoring:<stage>
    if ev.has_live_scorer {
        let st = ev
            .live_scorer_stage
            .clone()
            .unwrap_or_else(|| inferred_scoring_stage.to_string());
        return (format!("scoring:{st}"), Some(st));
    }
    // 3. retrying
    if ev.has_live_job_sh && ev.last_qlog_retry_or_moved && !ev.logdir_exists {
        return ("retrying".into(), None);
    }
    // 4. starting (live job.sh before DONE and .train) OR scoring (live job.sh after DONE or .train)
    if ev.has_live_job_sh {
        if !ev.has_done_marker && !ev.has_train_file {
            return ("starting".into(), None);
        }
        return (
            format!("scoring:{inferred_scoring_stage}"),
            Some(inferred_scoring_stage.to_string()),
        );
    }
    if let Some(age) = ev.claimed_age_secs {
        if age < 120.0 && !ev.logdir_exists && !ev.has_done_file && !ev.has_train_file {
            return ("starting".into(), None);
        }
    }
    // 7 checked before 5/6 when refused is newer than done? Wait: SPEC order:
    // 5: done, 6: failed, 7: refused (newer than any .done). If refused_newer_than_done, refused wins!
    if ev.refused_newer_than_done {
        return ("refused".into(), None);
    }
    // 5. done / 6. failed
    if let Some(et) = ev.done_exit_train {
        if et == 0 {
            if ev.done_is_clean {
                return ("done-clean".into(), None);
            } else {
                return ("done-warn".into(), None);
            }
        } else {
            return ("failed".into(), None);
        }
    }
    // 8. interrupted
    if (ev.logdir_exists && !ev.has_done_marker && !ev.has_done_file)
        || (ev.has_train_file && !ev.has_done_file)
        || (ev.has_done_marker && !ev.has_done_file)
    {
        return ("interrupted".into(), None);
    }
    // 9. queued
    if ev.in_queue_txt && !ev.has_claim && !ev.logdir_exists && !ev.has_done_file {
        return ("queued".into(), None);
    }
    // 10. unknown
    ("unknown".into(), None)
}

impl SourceAdapter for WorldModelsAdapter {
    fn name(&self) -> &'static str {
        "world_models"
    }

    fn discover(
        &self,
        root: &Path,
        deep: bool,
        live_procs: &[LiveProcInfo],
        _held_locks: &HashSet<PathBuf>,
    ) -> DiscoverySnapshot {
        let mut batches = Vec::new();
        let mut all_runs: Vec<(RunSummary, RunFiles)> = Vec::new();

        // Reuse discovered batch roots on light ticks unless deep == true or first pass
        let batch_roots: Vec<(String, String, PathBuf, BatchKind)> = {
            let cached = if !deep {
                self.cache.lock().unwrap().roots.get(root).cloned()
            } else {
                None
            };
            if let Some(roots) = cached {
                roots
            } else {
                let mut found = Vec::new();
                let jobs_dir = root.join("jobs");
                if let Ok(jobs_rd) = fsread::read_dir(&jobs_dir) {
                    let mut job_folders: Vec<(String, PathBuf)> = jobs_rd
                        .flatten()
                        .filter_map(|e| {
                            let p = e.path();
                            if fsread::is_real_dir(&p) {
                                Some((e.file_name().to_string_lossy().into_owned(), p))
                            } else {
                                None
                            }
                        })
                        .collect();
                    job_folders.sort_by(|a, b| a.0.cmp(&b.0));

                    for (job_folder, job_path) in job_folders {
                        let out_dir = job_path.join("out");
                        if !fsread::is_real_dir(&out_dir) {
                            continue;
                        }
                        if is_batch_root(&out_dir) {
                            found.push((job_folder.clone(), String::new(), out_dir.clone(), BatchKind::Flat));
                        }
                        if let Ok(out_rd) = fsread::read_dir(&out_dir) {
                            let mut children: Vec<(String, PathBuf)> = out_rd
                                .flatten()
                                .filter_map(|e| {
                                    let p = e.path();
                                    let name = e.file_name().to_string_lossy().into_owned();
                                    if !RESERVED_DIRS.contains(&name.as_str()) && fsread::is_real_dir(&p) {
                                        Some((name, p))
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            children.sort_by(|a, b| a.0.cmp(&b.0));
                            for (cname, cpath) in children {
                                if is_batch_root(&cpath) {
                                    let kind = if RE_BATCH_SHA.is_match(&cname) {
                                        BatchKind::BatchSha
                                    } else {
                                        BatchKind::Nested
                                    };
                                    found.push((job_folder.clone(), cname, cpath, kind));
                                }
                            }
                        }
                    }
                }
                self.cache
                    .lock()
                    .unwrap()
                    .roots
                    .insert(root.to_path_buf(), found.clone());
                found
            }
        };

        let now = crate::db::now_unix();
        let health_cfg = HealthConfig::default();

        for (job_folder, subpath, batch_root, kind) in batch_roots {
            let has_live_proc = live_procs
                .iter()
                .any(|p| p.batch_root.as_deref() == Some(batch_root.as_path()));
            let fp = batch_fingerprint(&batch_root);

            // Fast path: static archive batch whose fingerprint has not changed & has no live procs!
            if !has_live_proc {
                let hit = {
                    let guard = self.cache.lock().unwrap();
                    guard.batches.get(&batch_root).and_then(|(old_fp, b, rs)| {
                        if old_fp == &fp
                            && b.running_count == 0
                            && b.scoring_count == 0
                            && !b.queue_alive
                        {
                            Some((b.clone(), rs.clone()))
                        } else {
                            None
                        }
                    })
                };
                if let Some((cached_b, cached_rs)) = hit {
                    batches.push(cached_b);
                    all_runs.extend(cached_rs);
                    continue;
                }
            }

            let batch_id = if subpath.is_empty() {
                job_folder.clone()
            } else {
                format!("{job_folder}~{subpath}")
            };

            let has_queue = fsread::is_file(&batch_root.join("queue.txt"));
            let has_locks = fsread::is_real_dir(&batch_root.join("locks"));
            let has_batch_sha = fsread::is_file(&batch_root.join("BATCH_SHA"));
            let sha = RE_BATCH_SHA
                .captures(&subpath)
                .map(|c| c[1].to_string())
                .or_else(|| {
                    fsread::read_string(&batch_root.join("BATCH_SHA"))
                        .ok()
                        .map(|s| s.trim().chars().take(7).collect::<String>())
                        .filter(|s| !s.is_empty())
                });

            let canary = fsread::exists(&batch_root.join("all.done"))
                || fsread::exists(&batch_root.join("all.failed"))
                || subpath.starts_with("canary")
                || job_folder.ends_with("_canary");

            let slots: u32 = fsread::read_string(&batch_root.join("SLOTS"))
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(3);
            let paused = fsread::exists(&batch_root.join("PAUSE"));
            let stopping = fsread::exists(&batch_root.join("STOP"));

            let qtxt_path = batch_root.join("queue.txt");
            let queue_entries = match fsread::file_identity(&qtxt_path) {
                Ok(id) => {
                    let hit = self
                        .cache
                        .lock()
                        .unwrap()
                        .queue_txts
                        .get(&qtxt_path)
                        .and_then(|(old_id, v)| if *old_id == id { Some(v.clone()) } else { None });
                    if let Some(v) = hit {
                        v
                    } else {
                        let parsed = fsread::read_string(&qtxt_path)
                            .map(|t| parse_queue_txt(&t))
                            .unwrap_or_default();
                        self.cache
                            .lock()
                            .unwrap()
                            .queue_txts
                            .insert(qtxt_path, (id, parsed.clone()));
                        parsed
                    }
                }
                Err(_) => Vec::new(),
            };
            let queue_map: HashMap<String, QueueEntry> = queue_entries
                .iter()
                .map(|q| (q.name.clone(), q.clone()))
                .collect();

            let qlog_path = batch_root.join("queue.log");
            let qlog_state = match fsread::file_identity(&qlog_path) {
                Ok(id) => {
                    let hit = self
                        .cache
                        .lock()
                        .unwrap()
                        .queue_logs
                        .get(&qlog_path)
                        .and_then(|(old_id, v)| if *old_id == id { Some(v.clone()) } else { None });
                    if let Some(v) = hit {
                        v
                    } else {
                        let parsed = fsread::read_string(&qlog_path)
                            .map(|t| parse_queue_log(&t))
                            .unwrap_or_default();
                        self.cache
                            .lock()
                            .unwrap()
                            .queue_logs
                            .insert(qlog_path.clone(), (id, parsed.clone()));
                        parsed
                    }
                }
                Err(_) => QueueLogState::default(),
            };

            let queue_proc = live_procs.iter().find(|p| {
                p.role == ProcRole::QueueShell
                    && p.batch_root.as_deref() == Some(batch_root.as_path())
            });
            let queue_alive = queue_proc.is_some();
            let batch_tmux = queue_proc.and_then(|p| p.tmux_session.clone());

            // Scan done/ for has_train_files and run names; record exact filename sets so we never stat missing files!
            let mut has_train_files = false;
            let mut run_names: HashSet<String> = HashSet::new();
            let mut claimed_files: HashSet<String> = HashSet::new();
            let mut logs_files: HashSet<String> = HashSet::new();
            let mut done_files: HashSet<String> = HashSet::new();
            for q in &queue_entries {
                run_names.insert(q.name.clone());
            }

            // claimed/*
            if let Ok(rd) = fsread::read_dir(&batch_root.join("claimed")) {
                for ent in rd.flatten() {
                    let n = ent.file_name().to_string_lossy().into_owned();
                    let (base, _) = strip_attempt_suffix(&n);
                    run_names.insert(base);
                    claimed_files.insert(n);
                }
            }
            // logs/*.log (not .post.log)
            if let Ok(rd) = fsread::read_dir(&batch_root.join("logs")) {
                for ent in rd.flatten() {
                    let n = ent.file_name().to_string_lossy().into_owned();
                    if n.ends_with(".log") && !n.ends_with(".post.log") {
                        let stem = n.trim_end_matches(".log");
                        let (base, _) = strip_attempt_suffix(stem);
                        run_names.insert(base);
                    }
                    logs_files.insert(n);
                }
            }
            // done/*.{done,train,refused}
            if let Ok(rd) = fsread::read_dir(&batch_root.join("done")) {
                for ent in rd.flatten() {
                    let n = ent.file_name().to_string_lossy().into_owned();
                    if let Some(stem) = n.strip_suffix(".train") {
                        has_train_files = true;
                        let (base, _) = strip_attempt_suffix(stem);
                        run_names.insert(base);
                    } else if let Some(stem) = n
                        .strip_suffix(".done")
                        .or_else(|| n.strip_suffix(".refused"))
                    {
                        let (base, _) = strip_attempt_suffix(stem);
                        run_names.insert(base);
                    }
                    done_files.insert(n);
                }
            }

            // logdir/* (collect both current dirs and past attempt dirs)
            let mut attempt_dirs: HashMap<String, Vec<(String, PathBuf)>> = HashMap::new();
            let mut logdir_tfevents: HashMap<String, HashSet<String>> = HashMap::new();
            if let Ok(rd) = fsread::read_dir(&batch_root.join("logdir")) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if !fsread::is_real_dir(&p) {
                        continue;
                    }
                    let n = ent.file_name().to_string_lossy().into_owned();
                    let (base, suf) = strip_attempt_suffix(&n);
                    run_names.insert(base.clone());
                    if let Some(s) = suf {
                        attempt_dirs.entry(base).or_default().push((s, p));
                    } else {
                        let evs = match fsread::file_identity(&p) {
                            Ok(id) => {
                                let hit = self
                                    .cache
                                    .lock()
                                    .unwrap()
                                    .logdir_ev_sets
                                    .get(&p)
                                    .and_then(|(old_id, set)| {
                                        if *old_id == id { Some(set.clone()) } else { None }
                                    });
                                if let Some(set) = hit {
                                    set
                                } else {
                                    let set = list_tfevents_basenames(&p);
                                    self.cache
                                        .lock()
                                        .unwrap()
                                        .logdir_ev_sets
                                        .insert(p, (id, set.clone()));
                                    set
                                }
                            }
                            Err(_) => HashSet::new(),
                        };
                        logdir_tfevents.insert(base, evs);
                    }
                }
            }

            // results/<KEY>/* deduplicated against logdir/* by event-file basename set (cached by results/ dir identity!)
            let res_root = batch_root.join("results");
            let results_with_evs: Vec<(String, String, PathBuf, HashSet<String>)> =
                match fsread::file_identity(&res_root) {
                    Ok(id) => {
                        let hit = self
                            .cache
                            .lock()
                            .unwrap()
                            .results_scans
                            .get(&res_root)
                            .and_then(|(old_id, v)| {
                                if *old_id == id { Some(v.clone()) } else { None }
                            });
                        if let Some(v) = hit {
                            v
                        } else {
                            let scanned: Vec<_> = find_results_dirs(&batch_root)
                                .into_iter()
                                .map(|(k, n, p)| {
                                    let evs = list_tfevents_basenames(&p.join("logdir"));
                                    (k, n, p, evs)
                                })
                                .collect();
                            self.cache
                                .lock()
                                .unwrap()
                                .results_scans
                                .insert(res_root, (id, scanned.clone()));
                            scanned
                        }
                    }
                    Err(_) => Vec::new(),
                };
            let mut matched_results: HashMap<String, (String, PathBuf)> = HashMap::new();
            let mut standalone_results: Vec<(String, String, PathBuf)> = Vec::new();
            for (rkey, rname, rpath, res_evs) in results_with_evs {
                let (base, suf) = strip_attempt_suffix(&rname);
                if suf.is_some() {
                    continue;
                }
                // Try matching by exact non-empty event-file basename set first
                let mut matched_to: Option<String> = None;
                if !res_evs.is_empty() {
                    for (lname, levs) in &logdir_tfevents {
                        if !levs.is_empty() && levs == &res_evs {
                            matched_to = Some(lname.clone());
                            break;
                        }
                    }
                }
                if matched_to.is_none() && logdir_tfevents.contains_key(&base) && res_evs.is_empty() {
                    matched_to = Some(base.clone());
                }
                if let Some(target) = matched_to {
                    matched_results.insert(target, (rkey, rpath));
                } else {
                    run_names.insert(base.clone());
                    standalone_results.push((rkey, base, rpath));
                }
            }
            let standalone_map: HashMap<String, (String, PathBuf)> = standalone_results
                .into_iter()
                .map(|(k, n, p)| (n, (k, p)))
                .collect();

            let mut sorted_names: Vec<String> = run_names.into_iter().collect();
            sorted_names.sort();

            let mut batch_issue: Option<String> = None;
            let mut batch_runs_out: Vec<(RunSummary, RunFiles)> = Vec::new();
            let mut batch_latest_activity = qlog_state.latest_ts;
            let mut finished_train_total: Vec<(f64, f64)> = Vec::new();

            for run_name in sorted_names {
                let run_id = format!("{batch_id}~{run_name}");
                let logdir_path = batch_root.join("logdir").join(&run_name);
                let logdir_exists = logdir_tfevents.contains_key(&run_name);

                let done_fname = format!("{run_name}.done");
                let train_fname = format!("{run_name}.train");
                let refused_fname = format!("{run_name}.refused");
                let has_done_file_in_dir = done_files.contains(&done_fname);
                let has_train_file_in_dir = done_files.contains(&train_fname);
                let has_refused_file_in_dir = done_files.contains(&refused_fname);
                let has_claim_in_dir = claimed_files.contains(&run_name);

                let done_path = batch_root.join("done").join(&done_fname);
                let train_path = batch_root.join("done").join(&train_fname);
                let refused_path = batch_root.join("done").join(&refused_fname);
                let claimed_path = batch_root.join("claimed").join(&run_name);

                // Fast path: closed run inside an active batch (done/<name>.done exists & no live process!)
                let has_any_live_for_run = live_procs.iter().any(|p| {
                    p.run_logdir.as_deref() == Some(logdir_path.as_path())
                        || (p.batch_root.as_deref() == Some(batch_root.as_path())
                            && p.run_name.as_deref() == Some(run_name.as_str()))
                });
                let done_file_id = if has_done_file_in_dir {
                    fsread::file_identity(&done_path).ok()
                } else {
                    None
                };
                let refused_file_id = if has_refused_file_in_dir {
                    fsread::file_identity(&refused_path).ok()
                } else {
                    None
                };
                let att_cnt = attempt_dirs.get(&run_name).map(|v| v.len()).unwrap_or(0);
                if !has_any_live_for_run {
                    if let Some(did) = done_file_id {
                        let cached_closed = self
                            .cache
                            .lock()
                            .unwrap()
                            .closed_runs
                            .get(&run_id)
                            .and_then(|(old_did, old_rid, old_att, rs, rf, past, tt, act)| {
                                if *old_did == did && *old_rid == refused_file_id && *old_att == att_cnt {
                                    Some((rs.clone(), rf.clone(), past.clone(), *tt, *act))
                                } else {
                                    None
                                }
                            });
                        if let Some((rs, rf, past, tt, act)) = cached_closed {
                            if batch_issue.is_none() && rs.issue.is_some() {
                                batch_issue = rs.issue.clone();
                            }
                            if let Some(pair) = tt {
                                finished_train_total.push(pair);
                            }
                            if act > batch_latest_activity {
                                batch_latest_activity = act;
                            }
                            batch_runs_out.push((rs, rf));
                            batch_runs_out.extend(past);
                            continue;
                        }
                    }
                }

                let (res_issue, res_dir) = matched_results
                    .get(&run_name)
                    .or_else(|| standalone_map.get(&run_name))
                    .map(|(k, p)| (Some(k.clone()), Some(p.clone())))
                    .unwrap_or((None, None));

                let source_kind = if logdir_exists {
                    "logdir"
                } else if res_dir.is_some() {
                    "results"
                } else {
                    "queue"
                };

                let eff_logdir = if logdir_exists {
                    Some(logdir_path.clone())
                } else {
                    res_dir
                        .as_ref()
                        .map(|r| r.join("logdir"))
                        .filter(|p| fsread::is_real_dir(p))
                };

                let train_log_fname = format!("{run_name}.log");
                let post_log_fname = format!("{run_name}.post.log");
                let health_txt_fname = format!("{run_name}.health.txt");
                let train_log_path = batch_root.join("logs").join(&train_log_fname);
                let post_log_path = batch_root.join("logs").join(&post_log_fname);
                let health_txt_path = batch_root.join("logs").join(&health_txt_fname);
                let console_log_path = eff_logdir.as_ref().map(|d| d.join("console.log"));

                let done_rec = if has_done_file_in_dir {
                    fsread::read_string(&done_path)
                        .ok()
                        .and_then(|t| parse_done_file(&t))
                } else {
                    None
                };
                let train_rec = if has_train_file_in_dir {
                    fsread::read_string(&train_path)
                        .ok()
                        .map(|t| parse_train_file(&t))
                } else {
                    None
                };
                let refused_rec = if has_refused_file_in_dir {
                    fsread::read_string(&refused_path)
                        .ok()
                        .and_then(|t| parse_refused_file(&t))
                } else {
                    None
                };
                let run_json = res_dir.as_ref().and_then(|r| read_run_json(r));

                // Incremental cached streaming scan of logs/<name>.log (O(new bytes), 0 syscalls if absent!)
                let (job_headers, log_counters) = if logs_files.contains(&train_log_fname) {
                    match fsread::file_identity(&train_log_path) {
                        Ok(id) => {
                            let prev = self.cache.lock().unwrap().job_logs.get(&train_log_path).cloned();
                            let unchanged = prev
                                .as_ref()
                                .map(|p| p.dev == id.dev && p.ino == id.ino && p.offset == id.size)
                                .unwrap_or(false);
                            if unchanged {
                                let p = prev.unwrap();
                                (p.headers, p.counters)
                            } else {
                                let updated = scan_job_log_incremental(&train_log_path, id, prev.as_ref());
                                let res = (updated.headers.clone(), updated.counters.clone());
                                self.cache.lock().unwrap().job_logs.insert(train_log_path.clone(), updated);
                                res
                            }
                        }
                        Err(_) => (Vec::new(), LogHealthCounters::default()),
                    }
                } else {
                    (Vec::new(), LogHealthCounters::default())
                };
                let last_hdr = job_headers.last();

                // Cached .hydra config/overrides metadata
                let hydra_meta = match eff_logdir.as_deref() {
                    Some(ld) => {
                        let c_id = fsread::file_identity(&ld.join(".hydra/config.yaml")).ok();
                        let o_id = fsread::file_identity(&ld.join(".hydra/overrides.yaml")).ok();
                        let hit = self
                            .cache
                            .lock()
                            .unwrap()
                            .hydra
                            .get(ld)
                            .and_then(|(old_c, old_o, m)| {
                                if *old_c == c_id && *old_o == o_id {
                                    Some(m.clone())
                                } else {
                                    None
                                }
                            });
                        if let Some(m) = hit {
                            m
                        } else {
                            let m = read_hydra_meta(ld);
                            self.cache
                                .lock()
                                .unwrap()
                                .hydra
                                .insert(ld.to_path_buf(), (c_id, o_id, m.clone()));
                            m
                        }
                    }
                    None => HydraMeta::default(),
                };
                let q_entry = queue_map.get(&run_name);

                // Variant fallback chain (SPEC 7.6)
                let variant = hydra_meta
                    .variant
                    .clone()
                    .or_else(|| last_hdr.map(|h| h.variant.clone()))
                    .or_else(|| q_entry.map(|q| q.variant.clone()))
                    .unwrap_or_else(|| "unknown".into());

                // Seed fallback chain (SPEC 7.6)
                let seed = hydra_meta
                    .seed
                    .or_else(|| last_hdr.map(|h| h.seed))
                    .or_else(|| q_entry.map(|q| q.seed))
                    .or_else(|| {
                        run_json
                            .as_ref()
                            .and_then(|j| j.get("seed"))
                            .and_then(|v| v.as_i64())
                    })
                    .or_else(|| {
                        RE_SEED_SUFFIX
                            .captures(&run_name)
                            .and_then(|c| c[1].parse().ok())
                    });

                let issue = hydra_meta
                    .issue
                    .clone()
                    .or(res_issue)
                    .or_else(|| {
                        run_json
                            .as_ref()
                            .and_then(|j| j.get("issue"))
                            .and_then(|v| v.as_str())
                            .map(String::from)
                    });
                if batch_issue.is_none() && issue.is_some() {
                    batch_issue = issue.clone();
                }

                let task = hydra_meta.task.clone().or_else(|| {
                    run_json
                        .as_ref()
                        .and_then(|j| j.get("task"))
                        .and_then(|v| v.as_str())
                        .map(String::from)
                });
                let total_steps = hydra_meta.total_steps.unwrap_or(410_000);

                // Commit SHA per run (SPEC 7.1)
                let code_sha = last_hdr
                    .map(|h| h.code.clone())
                    .or_else(|| {
                        run_json
                            .as_ref()
                            .and_then(|j| j.get("git_commit"))
                            .and_then(|v| v.as_str())
                            .map(String::from)
                    })
                    .or_else(|| done_rec.as_ref().and_then(|d| d.code.clone()))
                    .map(|s| s.chars().take(7).collect::<String>());

                // Live process matching
                let trainer_proc = live_procs.iter().find(|p| {
                    p.role == ProcRole::Trainer
                        && p.run_logdir.as_deref() == Some(logdir_path.as_path())
                });
                let scorer_proc = live_procs.iter().find(|p| {
                    p.role == ProcRole::Scorer
                        && (p.run_logdir.as_deref() == Some(logdir_path.as_path())
                            || (p.batch_root.as_deref() == Some(batch_root.as_path())
                                && p.run_name.as_deref() == Some(run_name.as_str())))
                });
                let job_proc = live_procs.iter().find(|p| {
                    p.role == ProcRole::JobShell
                        && p.batch_root.as_deref() == Some(batch_root.as_path())
                        && p.run_name.as_deref() == Some(run_name.as_str())
                });

                let done_marker_path = eff_logdir.as_ref().map(|d| d.join("DONE"));
                let done_marker_meta = done_marker_path
                    .as_deref()
                    .and_then(|p| fsread::file_identity(p).ok());
                let has_done_marker = done_marker_meta.is_some();
                let done_marker_step = done_marker_path
                    .as_deref()
                    .and_then(|p| fsread::read_string(p).ok())
                    .and_then(|t| {
                        RE_DONE_MARKER
                            .captures(t.trim())
                            .and_then(|c| c[1].parse::<i64>().ok())
                    });

                // Lightweight metrics summary (full parse for live runs or small metrics.jsonl — ~200 lines is <0.3 ms!)
                let metrics_path = eff_logdir.as_ref().map(|d| d.join("metrics.jsonl"));
                let metrics_id = metrics_path
                    .as_deref()
                    .and_then(|p| fsread::file_identity(p).ok());
                let last_metric_at = metrics_id.map(|m| m.mtime_sec as f64);

                let m_sum = match (&metrics_path, metrics_id) {
                    (Some(mp), Some(id)) => {
                        let prev = self.cache.lock().unwrap().metrics.get(mp).cloned();
                        let unchanged = prev
                            .as_ref()
                            .map(|p| p.dev == id.dev && p.ino == id.ino && p.offset == id.size)
                            .unwrap_or(false);
                        if unchanged {
                            prev.unwrap().summary
                        } else {
                            let updated = scan_metrics_summary_incremental(mp, id, prev.as_ref());
                            let summary = updated.summary.clone();
                            self.cache.lock().unwrap().metrics.insert(mp.clone(), updated);
                            summary
                        }
                    }
                    _ => MetricsSummaryCache::default(),
                };

                let mut last_step = m_sum.last_step;
                let eval_score = m_sum.eval_score;
                let eval_best = m_sum.eval_best;
                let eval_win_rate = m_sum.eval_win_rate;
                let total_loss = m_sum.total_loss;
                let fps_now = m_sum.fps_now;
                let fps_avg = m_sum.fps_avg;
                let eval_spark = m_sum.eval_spark;
                let loss_spark = m_sum.loss_spark;
                let has_first_metric = m_sum.has_first_metric;
                let eval_scores = m_sum.eval_scores;
                let grad_scale_vals = m_sum.grad_scale_vals;
                let train_nf = m_sum.train_nf;
                let other_nf = m_sum.other_nf;
                let has_train_after_first = m_sum.has_train_after_first;
                let has_fin_img = m_sum.has_fin_img;
                let eval_restarts_max = m_sum.eval_restarts_max;

                let mut resumed = hydra_meta.resumed_override
                    || done_rec.as_ref().map(|d| d.resumed).unwrap_or(false)
                    || last_hdr.map(|h| h.resumed).unwrap_or(false);
                if let Some(ds) = done_marker_step {
                    if ds > last_step {
                        last_step = ds;
                    }
                }

                // Event files check for trainer_started_at + resumed flag (reuses logdir_tfevents, zero extra read_dir!)
                let mut ev_epochs: Vec<i64> = Vec::new();
                if let Some(ev_set) = logdir_tfevents.get(&run_name) {
                    for n in ev_set {
                        if let Some((ep, _)) = tfevents::parse_tfevents_filename(n) {
                            ev_epochs.push(ep);
                        }
                    }
                } else if let Some(ref ld) = eff_logdir {
                    if let Ok(rd) = fsread::read_dir(ld) {
                        for e in rd.flatten() {
                            let n = e.file_name().to_string_lossy().into_owned();
                            if let Some((ep, _)) = tfevents::parse_tfevents_filename(&n) {
                                ev_epochs.push(ep);
                            }
                        }
                    }
                }
                ev_epochs.sort();
                if ev_epochs.len() >= 2 {
                    resumed = true;
                }
                let trainer_started_at = ev_epochs.last().map(|&e| e as f64);

                let started_at = last_hdr
                    .map(|h| h.ts)
                    .or_else(|| {
                        run_json
                            .as_ref()
                            .and_then(|j| j.get("started_at"))
                            .and_then(|v| v.as_str())
                            .and_then(parse_iso_ts)
                    })
                    .or(trainer_started_at);
                let train_ended_at = done_marker_meta.map(|m| m.mtime_sec as f64);
                let ended_at = done_rec
                    .as_ref()
                    .and_then(|d| d.end_ts)
                    .or_else(|| {
                        run_json
                            .as_ref()
                            .and_then(|j| j.get("ended_at"))
                            .and_then(|v| v.as_str())
                            .and_then(parse_iso_ts)
                    })
                    .or(train_ended_at);

                let claimed_age_secs = if has_claim_in_dir {
                    fsread::file_identity(&claimed_path)
                        .ok()
                        .map(|id| (now - id.mtime_sec as f64).max(0.0))
                } else {
                    None
                };

                let done_is_clean = done_rec.as_ref().map(|d| {
                    let exits_ok = [
                        d.exit_train,
                        d.exit_archive,
                        d.exit_health,
                        d.exit_eval,
                        d.exit_capture,
                        d.exit_recall,
                        d.exit_common,
                    ]
                    .iter()
                    .all(|ex| matches!(ex, None | Some(0)));
                    exits_ok && !d.resumed && d.attempts.unwrap_or(1) <= 1
                }).unwrap_or(false);

                let refused_newer = match (&refused_rec, &done_rec) {
                    (Some(r), Some(d)) => r.ts > d.end_ts.unwrap_or(0.0),
                    (Some(_), None) => true,
                    _ => false,
                };

                let last_qlog_retry_or_moved = qlog_state
                    .last_event_per_run
                    .get(&run_name)
                    .map(|(_, m)| m.starts_with("RETRY ") || m.contains("logdir moved to "))
                    .unwrap_or(false);

                let inferred_stage = if scorer_proc.is_some() || job_proc.is_some() {
                    infer_scoring_stage(
                        &batch_root,
                        &run_name,
                        issue.as_deref(),
                        has_train_files,
                        scorer_proc.and_then(|p| p.scoring_stage.as_deref()),
                    )
                } else {
                    String::new()
                };

                let ev = StateEvidence {
                    has_live_trainer: trainer_proc.is_some(),
                    has_first_metric,
                    has_live_scorer: scorer_proc.is_some(),
                    has_live_job_sh: job_proc.is_some(),
                    live_scorer_stage: scorer_proc.and_then(|p| p.scoring_stage.clone()),
                    last_qlog_retry_or_moved,
                    logdir_exists: eff_logdir.is_some(),
                    has_done_marker,
                    has_train_file: train_rec.is_some(),
                    claimed_age_secs,
                    done_exit_train: done_rec.as_ref().and_then(|d| d.exit_train),
                    done_is_clean,
                    refused_newer_than_done: refused_newer,
                    in_queue_txt: q_entry.is_some(),
                    has_claim: has_claim_in_dir,
                    has_done_file: done_rec.is_some(),
                };
                let (state, scoring_stage) = classify_run_state(&ev, &inferred_stage);

                let run_canary = canary || run_name.contains("canary") || seed == Some(999);

                // Past attempts list
                let mut attempts_list = Vec::new();
                let mut past_runs_to_add = Vec::new();
                if let Some(past_dirs) = attempt_dirs.get(&run_name) {
                    let mut sorted_past = past_dirs.clone();
                    sorted_past.sort_by(|a, b| a.0.cmp(&b.0));
                    for (idx, (suf, pdir)) in sorted_past.into_iter().enumerate() {
                        let att_num = (idx + 1) as u32;
                        let att_id = format!("{run_id}.{suf}");
                        let no_logdir = fsread::exists(&pdir.join("NO_LOGDIR"));
                        let att_state = if suf.starts_with("resumed-") {
                            "resumed-set-aside".to_string()
                        } else {
                            "failed".to_string()
                        };
                        let att_hdr = job_headers.get(idx);
                        attempts_list.push(AttemptInfo {
                            attempt: att_num,
                            run_id: att_id.clone(),
                            label: suf.clone(),
                            state: att_state.clone(),
                            started_at: att_hdr.map(|h| h.ts),
                            ended_at: fsread::file_identity(&pdir).ok().map(|m| m.mtime_sec as f64),
                            exit_train: None,
                            logdir: if no_logdir { None } else { Some(pdir.to_string_lossy().into_owned()) },
                            no_logdir,
                        });
                        if !no_logdir {
                            let past_summary = RunSummary {
                                id: att_id,
                                batch_id: batch_id.clone(),
                                job_folder: job_folder.clone(),
                                batch_subpath: subpath.clone(),
                                name: format!("{run_name}.{suf}"),
                                variant: variant.clone(),
                                seed,
                                issue: issue.clone(),
                                task: task.clone(),
                                code_sha: att_hdr.map(|h| h.code.chars().take(7).collect()).or_else(|| code_sha.clone()),
                                state: att_state,
                                scoring_stage: None,
                                canary: run_canary,
                                resumed: suf.starts_with("resumed-"),
                                attempt: att_num,
                                attempt_count: 1,
                                attempts: Vec::new(),
                                is_past_attempt: true,
                                parent_run_id: Some(run_id.clone()),
                                queue_pos: None,
                                queue_reason: None,
                                step: 0,
                                total_steps,
                                started_at: att_hdr.map(|h| h.ts),
                                trainer_started_at: None,
                                train_ended_at: None,
                                ended_at: fsread::file_identity(&pdir).ok().map(|m| m.mtime_sec as f64),
                                train_seconds: None,
                                total_seconds: None,
                                eval_score: None,
                                eval_best: None,
                                eval_win_rate: None,
                                total_loss: None,
                                fps_now: None,
                                fps_avg: None,
                                eta_secs: None,
                                eta_at: None,
                                exit_train: None,
                                exit_archive: None,
                                exit_health: None,
                                exit_eval: None,
                                exit_capture: None,
                                exit_recall: None,
                                exit_common: None,
                                cuda_graph_skips: None,
                                recompiles: None,
                                recompile_limit_hits: None,
                                health: Vec::new(),
                                last_metric_at: None,
                                eval_spark: Vec::new(),
                                loss_spark: Vec::new(),
                                clip_tags: Vec::new(),
                                latest_clip_step: None,
                                latest_open_loop: None,
                                latest_eval_video: None,
                                logdir: Some(pdir.to_string_lossy().into_owned()),
                                results_dir: None,
                                tmux_session: batch_tmux.clone(),
                                source_kind: "logdir".into(),
                                gpu_agg: None,
                                pid: None,
                            };
                            let past_files = RunFiles {
                                batch_root: batch_root.clone(),
                                logdir: Some(pdir.clone()),
                                results_dir: None,
                                train_log: Some(train_log_path.clone()),
                                post_log: Some(post_log_path.clone()),
                                queue_log: Some(qlog_path.clone()),
                                console_log: Some(pdir.join("console.log")),
                                health_txt: None,
                                done_file: None,
                                train_file: None,
                                refused_file: None,
                            };
                            past_runs_to_add.push((past_summary, past_files));
                        }
                    }
                }

                let attempt_count = (attempts_list.len() + 1) as u32;
                let attempt = done_rec
                    .as_ref()
                    .and_then(|d| d.attempts)
                    .or_else(|| last_hdr.map(|h| h.attempt))
                    .unwrap_or(attempt_count);

                // Health evaluation
                let mut scorer_bad = Vec::new();
                if let Some(ref d) = done_rec {
                    for (nm, val) in [
                        ("eval", d.exit_eval),
                        ("capture", d.exit_capture),
                        ("recall", d.exit_recall),
                        ("common", d.exit_common),
                        ("archive", d.exit_archive),
                    ] {
                        if let Some(c) = val {
                            if c != 0 && c != -1 {
                                scorer_bad.push((nm, c));
                            }
                        }
                    }
                }
                let post_age = if logs_files.contains(&post_log_fname) {
                    fsread::file_identity(&post_log_path)
                        .ok()
                        .map(|m| (now - m.mtime_sec as f64).max(0.0))
                } else {
                    None
                };
                let metric_age = last_metric_at.map(|t| (now - t).max(0.0));

                let health = evaluate_health(&HealthInput {
                    state: &state,
                    task: task.as_deref(),
                    train_or_fps_non_finite: train_nf,
                    other_non_finite: other_nf,
                    grad_scale_last: grad_scale_vals.last().copied(),
                    grad_scale_median: median_f64(&grad_scale_vals),
                    has_training_line_after_first: has_train_after_first,
                    has_finite_loss_image: has_fin_img,
                    // For lightweight discovery we assume open_loop exists if event files exist;
                    // detailed check runs once event file is scanned.
                    has_open_loop_clip: !ev_epochs.is_empty() || !has_train_after_first,
                    eval_worker_restarts_max: eval_restarts_max,
                    eval_scores: &eval_scores,
                    run_fps_median: fps_avg,
                    sibling_fps_median: None,
                    log_counters: &log_counters,
                    attempts: attempt,
                    resumed,
                    exit_train: done_rec.as_ref().and_then(|d| d.exit_train),
                    exit_health: done_rec.as_ref().and_then(|d| d.exit_health),
                    scorer_bad_exits: scorer_bad,
                    last_metric_age_secs: metric_age,
                    post_log_age_secs: post_age,
                    process_died: false,
                    cfg: &health_cfg,
                });

                let queue_reason = if state == "queued" {
                    if paused {
                        Some("PAUSE file present".into())
                    } else if stopping {
                        Some("STOP file present".into())
                    } else if !queue_alive {
                        Some("queue not running".into())
                    } else {
                        qlog_state.last_gate_reason.clone()
                    }
                } else if state == "refused" {
                    refused_rec.as_ref().map(|r| format!("exit {}: {}", r.code, r.why))
                } else {
                    None
                };

                let train_total_pair = done_rec
                    .as_ref()
                    .and_then(|d| match (d.train_seconds, d.total_seconds) {
                        (Some(ts), Some(tot)) => Some((ts, tot)),
                        _ => None,
                    });
                if let Some(pair) = train_total_pair {
                    finished_train_total.push(pair);
                }

                let act = ended_at
                    .or(last_metric_at)
                    .or(started_at)
                    .unwrap_or(0.0);
                if act > batch_latest_activity {
                    batch_latest_activity = act;
                }

                let summary = RunSummary {
                    id: run_id.clone(),
                    batch_id: batch_id.clone(),
                    job_folder: job_folder.clone(),
                    batch_subpath: subpath.clone(),
                    name: run_name.clone(),
                    variant,
                    seed,
                    issue,
                    task,
                    code_sha,
                    state,
                    scoring_stage,
                    canary: run_canary,
                    resumed,
                    attempt,
                    attempt_count,
                    attempts: attempts_list,
                    is_past_attempt: false,
                    parent_run_id: None,
                    queue_pos: q_entry.map(|q| q.pos),
                    queue_reason,
                    step: last_step,
                    total_steps,
                    started_at,
                    trainer_started_at,
                    train_ended_at,
                    ended_at,
                    train_seconds: done_rec
                        .as_ref()
                        .and_then(|d| d.train_seconds)
                        .or_else(|| train_rec.as_ref().and_then(|t| t.train_s)),
                    total_seconds: done_rec.as_ref().and_then(|d| d.total_seconds),
                    eval_score,
                    eval_best,
                    eval_win_rate,
                    total_loss,
                    fps_now,
                    fps_avg,
                    eta_secs: None,
                    eta_at: None,
                    exit_train: done_rec
                        .as_ref()
                        .and_then(|d| d.exit_train)
                        .or_else(|| train_rec.as_ref().and_then(|t| t.et)),
                    exit_archive: done_rec
                        .as_ref()
                        .and_then(|d| d.exit_archive)
                        .or_else(|| train_rec.as_ref().and_then(|t| t.ea)),
                    exit_health: done_rec
                        .as_ref()
                        .and_then(|d| d.exit_health)
                        .or_else(|| train_rec.as_ref().and_then(|t| t.eh)),
                    exit_eval: done_rec.as_ref().and_then(|d| d.exit_eval),
                    exit_capture: done_rec.as_ref().and_then(|d| d.exit_capture),
                    exit_recall: done_rec.as_ref().and_then(|d| d.exit_recall),
                    exit_common: done_rec.as_ref().and_then(|d| d.exit_common),
                    cuda_graph_skips: done_rec
                        .as_ref()
                        .and_then(|d| d.cuda_graph_skips)
                        .or_else(|| train_rec.as_ref().and_then(|t| t.skips)),
                    recompiles: done_rec
                        .as_ref()
                        .and_then(|d| d.recompiles)
                        .or_else(|| train_rec.as_ref().and_then(|t| t.recomp)),
                    recompile_limit_hits: done_rec
                        .as_ref()
                        .and_then(|d| d.recompile_limit_hits)
                        .or_else(|| train_rec.as_ref().and_then(|t| t.limit)),
                    health,
                    last_metric_at,
                    eval_spark,
                    loss_spark,
                    clip_tags: Vec::new(),
                    latest_clip_step: None,
                    latest_open_loop: None,
                    latest_eval_video: None,
                    logdir: eff_logdir.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    results_dir: res_dir.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    tmux_session: trainer_proc
                        .or(job_proc)
                        .and_then(|p| p.tmux_session.clone())
                        .or_else(|| batch_tmux.clone()),
                    source_kind: source_kind.into(),
                    gpu_agg: None,
                    pid: trainer_proc.or(scorer_proc).or(job_proc).map(|p| p.pid),
                };

                let files = RunFiles {
                    batch_root: batch_root.clone(),
                    logdir: eff_logdir,
                    results_dir: res_dir,
                    train_log: Some(train_log_path),
                    post_log: Some(post_log_path),
                    queue_log: Some(qlog_path.clone()),
                    console_log: console_log_path,
                    health_txt: Some(health_txt_path),
                    done_file: Some(done_path),
                    train_file: Some(train_path),
                    refused_file: Some(refused_path),
                };

                if !has_any_live_for_run {
                    if let Some(did) = done_file_id {
                        self.cache.lock().unwrap().closed_runs.insert(
                            run_id.clone(),
                            (
                                did,
                                refused_file_id,
                                att_cnt,
                                summary.clone(),
                                files.clone(),
                                past_runs_to_add.clone(),
                                train_total_pair,
                                act,
                            ),
                        );
                    }
                }

                batch_runs_out.push((summary, files));
                batch_runs_out.extend(past_runs_to_add);
            }

            // Compute ETAs and sibling FPS median across this batch!
            let scoring_allow = crate::eta::batch_scoring_allowance(&finished_train_total);
            let finished_totals: Vec<f64> = finished_train_total.iter().map(|&(_, tot)| tot).collect();

            let all_fps: Vec<f64> = batch_runs_out
                .iter()
                .filter(|(r, _)| !r.is_past_attempt)
                .filter_map(|(r, _)| r.fps_avg)
                .collect();
            let sib_fps = if all_fps.len() >= 2 {
                median_f64(&all_fps)
            } else {
                None
            };

            let mut running_count = 0u32;
            let mut scoring_count = 0u32;
            let mut queued_count = 0u32;
            let mut done_count = 0u32;
            let mut failed_count = 0u32;
            let mut total_count = 0u32;
            let mut live_etas = Vec::new();
            let mut live_projected_totals = Vec::new();

            for (r, _) in &mut batch_runs_out {
                if r.is_past_attempt {
                    continue;
                }
                total_count += 1;

                // Sibling FPS outlier check
                if let (Some(rf), Some(sf)) = (r.fps_avg, sib_fps) {
                    if sf > 0.0
                        && ((rf - sf).abs() / sf) > 0.30
                        && !r.health.iter().any(|h| h.code == "fps_outlier")
                    {
                        r.health.push(crate::adapters::HealthFlag {
                            sev: "amber".into(),
                            code: "fps_outlier".into(),
                            msg: format!("median fps {rf:.1} deviates >30% from batch {sf:.1}"),
                            count: None,
                        });
                    }
                }

                // Compute run ETA
                let rate = r.fps_avg.or(r.fps_now);
                let scoring_elapsed = r
                    .train_ended_at
                    .map(|te| (now - te).max(0.0));
                if let Some(eta_s) = crate::eta::compute_run_eta(
                    &r.state,
                    r.step,
                    r.total_steps,
                    rate,
                    scoring_allow,
                    scoring_elapsed,
                ) {
                    r.eta_secs = Some(eta_s);
                    r.eta_at = Some(now + eta_s);
                    live_etas.push(eta_s);
                    if let Some(st) = r.started_at {
                        live_projected_totals.push((now - st).max(0.0) + eta_s);
                    }
                }

                if r.state == "training" || r.state == "starting" || r.state == "retrying" {
                    running_count += 1;
                } else if r.state.starts_with("scoring") {
                    scoring_count += 1;
                } else if r.state == "queued" {
                    queued_count += 1;
                } else if r.state.starts_with("done") {
                    done_count += 1;
                } else if r.state == "failed" || r.state == "interrupted" || r.state == "refused" {
                    failed_count += 1;
                }
            }

            let batch_eta = crate::eta::simulate_batch_eta(
                paused,
                slots,
                &live_etas,
                queued_count,
                &finished_totals,
                &live_projected_totals,
            );

            let queue_state = if stopping {
                QueueState::Stopping
            } else if paused {
                QueueState::Paused
            } else if running_count > 0 || scoring_count > 0 {
                QueueState::Running
            } else if queue_alive && queued_count == 0 {
                QueueState::Idle
            } else if queue_alive {
                QueueState::Running
            } else {
                QueueState::NotRunning
            };

            // Give active batches a slight recency bump so the live batch always pins at the top
            if running_count > 0 || scoring_count > 0 || queue_alive {
                batch_latest_activity = batch_latest_activity.max(now);
            }

            let batch_summary = BatchSummary {
                id: batch_id,
                job_folder,
                subpath,
                root_path: batch_root.to_string_lossy().into_owned(),
                kind,
                sha,
                issue: batch_issue,
                canary,
                has_queue,
                has_locks,
                has_train_files,
                has_batch_sha,
                slots,
                paused,
                stopping,
                queue_alive,
                queue_state,
                queue_reason: qlog_state.last_gate_reason,
                tmux_session: batch_tmux,
                running_count,
                scoring_count,
                queued_count,
                done_count,
                failed_count,
                total_count,
                eta_secs: batch_eta,
                eta_at: batch_eta.map(|e| now + e),
                updated_at: now,
                latest_activity: batch_latest_activity,
            };
            self.cache.lock().unwrap().batches.insert(
                batch_root.clone(),
                (fp, batch_summary.clone(), batch_runs_out.clone()),
            );
            batches.push(batch_summary);
            all_runs.extend(batch_runs_out);
        }

        // Sort batches: active first, then newest activity descending
        batches.sort_by(|a, b| {
            let a_live = a.running_count + a.scoring_count > 0 || a.queue_alive;
            let b_live = b.running_count + b.scoring_count > 0 || b.queue_alive;
            b_live
                .cmp(&a_live)
                .then_with(|| b.latest_activity.total_cmp(&a.latest_activity))
        });

        DiscoverySnapshot {
            batches,
            runs: all_runs,
        }
    }
}
