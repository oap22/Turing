export interface HealthFlag {
  sev: 'red' | 'amber' | string;
  code: string;
  msg: string;
  count?: number;
}

export interface AttemptInfo {
  attempt: number;
  run_id: string;
  label: string;
  state: string;
  started_at: number | null;
  ended_at: number | null;
  exit_train: number | null;
  logdir: string | null;
  no_logdir: boolean;
}

export interface ClipMeta {
  tag: string;
  step: number;
  v: number;
  bytes: number;
  w: number;
  h: number;
}

export interface GpuRunAgg {
  util_mean: number | null;
  util_peak: number | null;
  mem_peak_mb: number | null;
  power_mean_w: number | null;
  energy_wh: number | null;
  avg_sharing: number | null;
}

export interface BatchSummary {
  id: string;
  job_folder: string;
  subpath: string;
  root_path: string;
  kind: 'batch_sha' | 'flat' | 'nested';
  sha: string | null;
  issue: string | null;
  canary: boolean;
  has_queue: boolean;
  has_locks: boolean;
  has_train_files: boolean;
  has_batch_sha: boolean;
  slots: number;
  paused: boolean;
  stopping: boolean;
  queue_alive: boolean;
  queue_state: 'running' | 'paused' | 'stopping' | 'idle' | 'not_running';
  queue_reason: string | null;
  tmux_session: string | null;
  running_count: number;
  scoring_count: number;
  queued_count: number;
  done_count: number;
  failed_count: number;
  total_count: number;
  eta_secs: number | null;
  eta_at: number | null;
  updated_at: number;
  latest_activity: number;
}

export interface RunSummary {
  id: string;
  batch_id: string;
  job_folder: string;
  batch_subpath: string;
  name: string;
  variant: string;
  seed: number | null;
  issue: string | null;
  task: string | null;
  code_sha: string | null;
  state: string;
  scoring_stage: string | null;
  canary: boolean;
  resumed: boolean;
  attempt: number;
  attempt_count: number;
  attempts?: AttemptInfo[];
  is_past_attempt: boolean;
  parent_run_id: string | null;
  queue_pos: number | null;
  queue_reason: string | null;
  step: number;
  total_steps: number;
  started_at: number | null;
  trainer_started_at: number | null;
  train_ended_at: number | null;
  ended_at: number | null;
  train_seconds: number | null;
  total_seconds: number | null;
  eval_score: number | null;
  eval_best: number | null;
  eval_win_rate: number | null;
  total_loss: number | null;
  fps_now: number | null;
  fps_avg: number | null;
  eta_secs: number | null;
  eta_at: number | null;
  exit_train: number | null;
  exit_archive: number | null;
  exit_health: number | null;
  exit_eval: number | null;
  exit_capture: number | null;
  exit_recall: number | null;
  exit_common: number | null;
  cuda_graph_skips: number | null;
  recompiles: number | null;
  recompile_limit_hits: number | null;
  health: HealthFlag[];
  last_metric_at: number | null;
  eval_spark: number[];
  loss_spark: number[];
  clip_tags: string[];
  latest_clip_step: number | null;
  latest_open_loop?: ClipMeta | null;
  latest_eval_video?: ClipMeta | null;
  logdir: string | null;
  results_dir: string | null;
  tmux_session: string | null;
  source_kind: string;
  gpu_agg: GpuRunAgg | null;
  pid: number | null;
}

export interface SystemSample {
  ts: number;
  gpu_util: number | null;
  gpu_mem_used_mb: number | null;
  gpu_mem_total_mb: number | null;
  gpu_power_w: number | null;
  gpu_temp_c: number | null;
  gpu_clock_mhz: number | null;
  gpu_energy_mj: number | null;
  gpu_glitch: boolean;
  gpu_throttle: boolean;
  gpu_stale: boolean;
  cpu_pct: number;
  cpu_cores: number[];
  load_1m: number;
  load_5m: number;
  load_15m: number;
  ram_used_gb: number;
  ram_total_gb: number;
  swap_used_gb: number;
  swap_total_gb: number;
  disk_free_gb: number;
  disk_total_gb: number;
  running_trainers: number;
}

export interface SysColumnar {
  resolution?: string;
  ts: number[];
  gpu_util: (number | null)[];
  gpu_mem_used_mb: (number | null)[];
  gpu_mem_total_mb: (number | null)[];
  gpu_power_w: (number | null)[];
  gpu_temp_c: (number | null)[];
  gpu_clock_mhz: (number | null)[];
  gpu_glitch: boolean[];
  cpu_pct: number[];
  ram_used_gb: number[];
  ram_total_gb: number[];
  swap_used_gb?: number[];
  disk_free_gb: number[];
  running_trainers?: number[];
}

export interface ProcSample {
  ts: number;
  run_id: string;
  pid: number;
  cpu_pct: number;
  rss_anon_mb: number;
  threads: number;
  procs: number;
}

export interface EventItem {
  id: number;
  ts: number;
  sev: 'info' | 'amber' | 'red' | string;
  kind: string;
  text: string;
  run_id: string | null;
  batch_id: string | null;
  ack: boolean;
}

export interface BootSnapshot {
  schema: number;
  seq: number;
  server_time: number;
  timezone: string;
  ffmpeg_ok: boolean;
  batches: BatchSummary[];
  runs: RunSummary[];
  sys_current: SystemSample | null;
  sys_recent: SysColumnar;
  events: EventItem[];
}

export interface DecodedRunSeries {
  n: number;
  times_estimated: boolean;
  steps: Float64Array;
  times: Float64Array;
  series: Record<string, Float64Array>;
  clips: ClipMeta[];
}

export interface RunConfigPayload {
  overrides: string[];
  highlights: Record<string, unknown>;
  full: unknown;
}

export interface LogChunkResponse {
  file: string;
  lines: string[];
  next_before: number;
  has_more: boolean;
  size: number;
}

export type ViewMode = 'runs' | 'compare' | 'system';
export type ChartSurface = 'dark' | 'paper';
export type ThemeMode = 'dark' | 'light';
export type XAxisMode = 'step' | 'time';
export type SmoothLevel = 0 | 0.6 | 0.9;
export type StatusFilter = 'all' | 'running' | 'danger' | 'done';
export type DetailTab = 'overview' | 'metrics' | 'losses' | 'clips' | 'logs' | 'machine';

export interface ActivityFeedItem {
  id: number;
  ts: number;
  sev: 'ok' | 'running' | 'danger' | 'info';
  title: string;
  detail: string;
  runId?: string | null;
}
