use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub mod world_models;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchKind {
    BatchSha,
    Flat,
    Nested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueState {
    Running,
    Paused,
    Stopping,
    Idle,
    NotRunning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchSummary {
    pub id: String,
    pub job_folder: String,
    pub subpath: String,
    pub root_path: String,
    pub kind: BatchKind,
    pub sha: Option<String>,
    pub issue: Option<String>,
    pub canary: bool,
    pub has_queue: bool,
    pub has_locks: bool,
    pub has_train_files: bool,
    pub has_batch_sha: bool,
    pub slots: u32,
    pub paused: bool,
    pub stopping: bool,
    pub queue_alive: bool,
    pub queue_state: QueueState,
    pub queue_reason: Option<String>,
    pub tmux_session: Option<String>,
    pub running_count: u32,
    pub scoring_count: u32,
    pub queued_count: u32,
    pub done_count: u32,
    pub failed_count: u32,
    pub total_count: u32,
    pub eta_secs: Option<f64>,
    pub eta_at: Option<f64>,
    pub updated_at: f64,
    pub latest_activity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthFlag {
    /// "red" | "amber"
    pub sev: String,
    pub code: String,
    pub msg: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttemptInfo {
    pub attempt: u32,
    pub run_id: String,
    pub label: String,
    pub state: String,
    pub started_at: Option<f64>,
    pub ended_at: Option<f64>,
    pub exit_train: Option<i32>,
    pub logdir: Option<String>,
    pub no_logdir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipMeta {
    pub tag: String,
    pub step: i64,
    pub v: f64,
    pub bytes: u64,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuRunAgg {
    pub util_mean: Option<f64>,
    pub util_peak: Option<f64>,
    pub mem_peak_mb: Option<f64>,
    pub power_mean_w: Option<f64>,
    pub energy_wh: Option<f64>,
    pub avg_sharing: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunSummary {
    pub id: String,
    pub batch_id: String,
    pub job_folder: String,
    pub batch_subpath: String,
    pub name: String,
    pub variant: String,
    pub seed: Option<i64>,
    pub issue: Option<String>,
    pub task: Option<String>,
    pub code_sha: Option<String>,
    pub state: String,
    pub scoring_stage: Option<String>,
    pub canary: bool,
    pub resumed: bool,
    pub attempt: u32,
    pub attempt_count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attempts: Vec<AttemptInfo>,
    pub is_past_attempt: bool,
    pub parent_run_id: Option<String>,
    pub queue_pos: Option<u32>,
    pub queue_reason: Option<String>,
    pub step: i64,
    pub total_steps: i64,
    pub started_at: Option<f64>,
    pub trainer_started_at: Option<f64>,
    pub train_ended_at: Option<f64>,
    pub ended_at: Option<f64>,
    pub train_seconds: Option<f64>,
    pub total_seconds: Option<f64>,
    pub eval_score: Option<f64>,
    pub eval_best: Option<f64>,
    pub eval_win_rate: Option<f64>,
    pub total_loss: Option<f64>,
    pub fps_now: Option<f64>,
    pub fps_avg: Option<f64>,
    pub eta_secs: Option<f64>,
    pub eta_at: Option<f64>,
    pub exit_train: Option<i32>,
    pub exit_archive: Option<i32>,
    pub exit_health: Option<i32>,
    pub exit_eval: Option<i32>,
    pub exit_capture: Option<i32>,
    pub exit_recall: Option<i32>,
    pub exit_common: Option<i32>,
    pub cuda_graph_skips: Option<i32>,
    pub recompiles: Option<i32>,
    pub recompile_limit_hits: Option<i32>,
    pub health: Vec<HealthFlag>,
    pub last_metric_at: Option<f64>,
    /// Compact 40-point eval sparkline `[v0, v1, ...]`
    pub eval_spark: Vec<f64>,
    /// Compact 40-point loss sparkline `[v0, v1, ...]`
    pub loss_spark: Vec<f64>,
    pub clip_tags: Vec<String>,
    pub latest_clip_step: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_open_loop: Option<ClipMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_eval_video: Option<ClipMeta>,
    pub logdir: Option<String>,
    pub results_dir: Option<String>,
    pub tmux_session: Option<String>,
    pub source_kind: String, // "logdir" | "results" | "queue"
    pub gpu_agg: Option<GpuRunAgg>,
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemSample {
    pub ts: f64,
    pub gpu_util: Option<f64>,
    pub gpu_mem_used_mb: Option<f64>,
    pub gpu_mem_total_mb: Option<f64>,
    pub gpu_power_w: Option<f64>,
    pub gpu_temp_c: Option<f64>,
    pub gpu_clock_mhz: Option<f64>,
    pub gpu_energy_mj: Option<u64>,
    pub gpu_glitch: bool,
    pub gpu_throttle: bool,
    pub gpu_stale: bool,
    pub cpu_pct: f64,
    pub cpu_cores: Vec<f32>,
    pub load_1m: f64,
    pub load_5m: f64,
    pub load_15m: f64,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub swap_used_gb: f64,
    pub swap_total_gb: f64,
    pub disk_free_gb: f64,
    pub disk_total_gb: f64,
    pub running_trainers: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcSample {
    pub ts: f64,
    pub run_id: String,
    pub pid: u32,
    pub cpu_pct: f64,
    pub rss_anon_mb: f64,
    pub threads: u32,
    pub procs: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventItem {
    pub id: i64,
    pub ts: f64,
    pub sev: String, // "info" | "amber" | "red"
    pub kind: String,
    pub text: String,
    pub run_id: Option<String>,
    pub batch_id: Option<String>,
    pub ack: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunConfigPayload {
    pub overrides: Vec<String>,
    pub highlights: BTreeMap<String, serde_json::Value>,
    pub full: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct LiveProcInfo {
    pub run_logdir: Option<PathBuf>,
    pub batch_root: Option<PathBuf>,
    pub run_name: Option<String>,
    pub role: ProcRole,
    pub scoring_stage: Option<String>,
    pub pid: u32,
    pub cpu_pct: f64,
    pub rss_anon_mb: f64,
    pub threads: u32,
    pub proc_count: u32,
    pub tmux_session: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcRole {
    Trainer,
    JobShell,
    Scorer,
    QueueShell,
}

/// Discovered paths for a run (kept in memory on server, not sent raw to clients).
#[derive(Debug, Clone)]
pub struct RunFiles {
    pub batch_root: PathBuf,
    pub logdir: Option<PathBuf>,
    pub results_dir: Option<PathBuf>,
    pub train_log: Option<PathBuf>,
    pub post_log: Option<PathBuf>,
    pub queue_log: Option<PathBuf>,
    pub console_log: Option<PathBuf>,
    pub health_txt: Option<PathBuf>,
    pub done_file: Option<PathBuf>,
    pub train_file: Option<PathBuf>,
    pub refused_file: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct DiscoverySnapshot {
    pub batches: Vec<BatchSummary>,
    pub runs: Vec<(RunSummary, RunFiles)>,
}

pub trait SourceAdapter: Send + Sync {
    fn name(&self) -> &'static str;
    fn discover(
        &self,
        root: &Path,
        deep: bool,
        live_procs: &[LiveProcInfo],
        held_locks: &std::collections::HashSet<PathBuf>,
    ) -> DiscoverySnapshot;
}
