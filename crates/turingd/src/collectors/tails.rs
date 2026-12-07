//! Fast live tailer (250 ms tick) for active runs and subscribed logs.
//!
//! Only `stat`s active live run files; consumes only complete lines and complete
//! TFRecords, updates in-memory `ParsedRunData` + `RunSummary`, and broadcasts
//! `pt`, `clip`, `log`, `run`, and `ev` deltas immediately.

use crate::adapters::world_models::{downsample_spark, parse_metric_line, rebuild_clip_list};
use crate::adapters::ClipMeta;
use crate::db::now_unix;
use crate::fsread;
use crate::health::median_f64;
use crate::store::{AppStore, is_live_state};
use crate::tail::{LineTailer, TfEventsTailer};
use crate::tfevents;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

struct LiveRunTailers {
    metrics: LineTailer,
    tfevents: HashMap<PathBuf, TfEventsTailer>,
    cached_ev_paths: Vec<PathBuf>,
    last_ev_dir_scan: f64,
    train_log: LineTailer,
    post_log: LineTailer,
    console_log: LineTailer,
    queue_log: LineTailer,
    seen_nan: bool,
    seen_grad_collapse: bool,
}

impl LiveRunTailers {
    fn new() -> Self {
        Self {
            metrics: LineTailer::new(),
            tfevents: HashMap::new(),
            cached_ev_paths: Vec::new(),
            last_ev_dir_scan: 0.0,
            train_log: LineTailer::new(),
            post_log: LineTailer::new(),
            console_log: LineTailer::new(),
            queue_log: LineTailer::new(),
            seen_nan: false,
            seen_grad_collapse: false,
        }
    }
}

// Bitmask of subscribed log kinds for a target run (avoids 4 RwLock acquires per 250 ms tick!)
const LOG_TRAIN: u8 = 1 << 0;
const LOG_POST: u8 = 1 << 1;
const LOG_QUEUE: u8 = 1 << 2;
const LOG_CONSOLE: u8 = 1 << 3;

pub struct TailCollector {
    runs: HashMap<String, LiveRunTailers>,
    tick_count: u64,
    cached_disc_ts: u64,
    cached_sub_ver: u64,
    has_any_sub: bool,
    cached_targets: Vec<(String, crate::adapters::RunFiles, bool, u8)>,
}

impl TailCollector {
    pub fn new() -> Self {
        Self {
            runs: HashMap::new(),
            tick_count: 0,
            cached_disc_ts: u64::MAX,
            cached_sub_ver: u64::MAX,
            has_any_sub: false,
            cached_targets: Vec::new(),
        }
    }

    pub fn poll_once(&mut self, store: &Arc<AppStore>) -> bool {
        self.tick_count = self.tick_count.wrapping_add(1);
        let now = now_unix();

        // Single-atomic check: zero WsHub/AppStore locks and zero allocations on 98%+ of ticks!
        let disc_ts = store.last_disc_ts.load(Ordering::Relaxed);
        let sub_ver = store.ws.sub_version();
        if disc_ts != self.cached_disc_ts || sub_ver != self.cached_sub_ver {
            self.cached_disc_ts = disc_ts;
            self.cached_sub_ver = sub_ver;
            let subscribed = store.ws.subscribed_runs();
            self.has_any_sub = !subscribed.is_empty();
            self.cached_targets.clear();
            {
                let st = store.state.read().unwrap();
                for (id, run) in &st.runs {
                    let live = is_live_state(&run.state);
                    let mut log_mask = 0u8;
                    if subscribed.iter().any(|s| s == id) {
                        if store.ws.has_log_subscriber(id, "train") {
                            log_mask |= LOG_TRAIN;
                        }
                        if store.ws.has_log_subscriber(id, "post") {
                            log_mask |= LOG_POST;
                        }
                        if store.ws.has_log_subscriber(id, "queue") {
                            log_mask |= LOG_QUEUE;
                        }
                        if store.ws.has_log_subscriber(id, "console") {
                            log_mask |= LOG_CONSOLE;
                        }
                    }
                    if live || log_mask != 0 {
                        if let Some(files) = st.run_files.get(id) {
                            self.cached_targets
                                .push((id.clone(), files.clone(), live, log_mask));
                        }
                    }
                }
            }
            let active_ids: std::collections::HashSet<&str> = self
                .cached_targets
                .iter()
                .map(|(id, _, _, _)| id.as_str())
                .collect();
            self.runs.retain(|k, _| active_ids.contains(k.as_str()));
        }

        // When no client is subscribed to logs, caller sleeps 750 ms -> every tick polls metrics/events.
        // When subscribed (250 ms ticks), poll logs every 250 ms (<=500 ms budget) and metrics/events every 3rd tick (750 ms, <=1500 ms budget)!
        let poll_metrics_and_events = !self.has_any_sub || self.tick_count % 3 == 1;

        for idx in 0..self.cached_targets.len() {
            let (ref run_id, ref files, is_live, log_mask) = self.cached_targets[idx];
            if log_mask == 0 && !(is_live && poll_metrics_and_events) {
                continue;
            }
            let entry = match self.runs.get_mut(run_id) {
                Some(e) => e,
                None => {
                    self.runs.insert(run_id.clone(), LiveRunTailers::new());
                    self.runs.get_mut(run_id).unwrap()
                }
            };

            // 1. Tail metrics.jsonl and TFRecord event files every ~400 ms (still 3x faster than 1.5 s budget!)
            if is_live && poll_metrics_and_events {
                if let Some(ref ld) = files.logdir {
                    let mpath = ld.join("metrics.jsonl");
                    if let Ok(Some(batch)) = entry.metrics.poll(&mpath) {
                        if !batch.lines.is_empty() {
                            // Ensure run is parsed in live cache
                            if batch.reset {
                                store.invalidate_run_cache(&run_id);
                                let _ = store.get_or_parse_run_sync(&run_id);
                            } else {
                                let existing = store.get_or_parse_run_sync(&run_id);
                                if let Some(data_lock) = existing {
                                    let mut pts_to_send = Vec::new();
                                    let mut saw_eval = false;
                                    let mut saw_loss = false;
                                    let (
                                        last_step,
                                        eval_last,
                                        eval_best,
                                        eval_wr,
                                        total_loss_last,
                                        fps_now,
                                        fps_avg,
                                        eval_spark,
                                        loss_spark,
                                        rate,
                                    ) = {
                                        let mut data = data_lock.write().unwrap();
                                        for line in &batch.lines {
                                            let Some(pl) = parse_metric_line(line) else {
                                                continue;
                                            };
                                            let wall = now;
                                            let step = pl.step;
                                            let is_first_zero = step <= 300
                                                && pl.values.iter().any(|(k, v)| k == "fps/fps" && *v == 0.0);

                                            // Check health alerts
                                            if let Some(ref k) = pl.non_finite_train_or_fps {
                                                if data.train_or_fps_non_finite.is_none() {
                                                    data.train_or_fps_non_finite = Some((step, k.clone()));
                                                }
                                                if !entry.seen_nan {
                                                    entry.seen_nan = true;
                                                    store.push_event(
                                                        "red",
                                                        "nan_seen",
                                                        format!("{run_id}: non-finite {k} at step {step}"),
                                                        Some(run_id.clone()),
                                                        None,
                                                    );
                                                }
                                            }

                                            // Append or update step in columnar arrays IN PLACE (zero deep clone!)
                                            let col_idx = if data.steps.last() == Some(&step) {
                                                data.steps.len() - 1
                                            } else {
                                                let n_old = data.steps.len();
                                                data.steps.push(step);
                                                data.step_times.push(wall);
                                                data.raw_step_times_pairs.push((step, wall));
                                                for col in data.series.values_mut() {
                                                    col.push(f64::NAN);
                                                }
                                                n_old
                                            };

                                            let mut json_vals = serde_json::Map::new();
                                            let n_steps = data.steps.len();
                                            for (k, v) in &pl.values {
                                                let col = data
                                                    .series
                                                    .entry(k.clone())
                                                    .or_insert_with(|| vec![f64::NAN; n_steps]);
                                                if col.len() < n_steps {
                                                    col.resize(n_steps, f64::NAN);
                                                }
                                                col[col_idx] = *v;

                                                if v.is_finite() {
                                                    json_vals.insert(k.clone(), serde_json::json!(v));
                                                    if k == "episode/eval_score" {
                                                        saw_eval = true;
                                                    } else if k == "episode/eval_win_rate" {
                                                        data.eval_win_rate = Some(*v);
                                                    } else if k == "train/opt/loss" {
                                                        saw_loss = true;
                                                        data.total_loss_last = Some(*v);
                                                    } else if k == "train/opt/grad_scale" {
                                                        data.grad_scale_values.push(*v);
                                                        let med = median_f64(&data.grad_scale_values);
                                                        if (*v <= 1.0
                                                            || med.map(|m| m > 0.0 && *v < m / 1000.0).unwrap_or(false))
                                                            && !entry.seen_grad_collapse
                                                        {
                                                            entry.seen_grad_collapse = true;
                                                            store.push_event(
                                                                "red",
                                                                "grad_scale_collapse",
                                                                format!("{run_id}: grad_scale collapsed ({v:.1})"),
                                                                Some(run_id.clone()),
                                                                None,
                                                            );
                                                        }
                                                    } else if k == "fps/fps" && !is_first_zero && *v > 0.0 {
                                                        data.fps_values_no_first.push(*v);
                                                    }
                                                } else {
                                                    json_vals.insert(k.clone(), serde_json::Value::Null);
                                                }
                                            }

                                            if step > data.last_step {
                                                data.last_step = step;
                                            }
                                            pts_to_send.push(serde_json::json!({
                                                "id": run_id,
                                                "step": step,
                                                "wall": wall,
                                                "v": json_vals,
                                            }));
                                        }

                                        // Recompute derived sparklines ONLY when eval/loss actually updated!
                                        if saw_eval {
                                            if let Some(evals) = data.series.get("episode/eval_score") {
                                                data.eval_scores = evals.iter().copied().filter(|v| v.is_finite()).collect();
                                                data.eval_best = data
                                                    .eval_scores
                                                    .iter()
                                                    .copied()
                                                    .fold(None, |a, v| Some(a.map_or(v, |x| x.max(v))));
                                                data.eval_spark = downsample_spark(&data.eval_scores, 40);
                                            }
                                        }
                                        if saw_loss {
                                            if let Some(loss) = data.series.get("train/opt/loss") {
                                                let fin: Vec<f64> = loss.iter().copied().filter(|v| v.is_finite()).collect();
                                                data.total_loss_last = fin.last().copied();
                                                data.loss_spark = downsample_spark(&fin, 40);
                                            }
                                        }

                                        let fps_now = data.fps_values_no_first.last().copied();
                                        let fps_avg = median_f64(&data.fps_values_no_first);
                                        let rate = crate::eta::compute_run_rate(
                                            &data.raw_step_times_pairs,
                                            fps_now,
                                            30_000,
                                        );
                                        (
                                            data.last_step,
                                            data.eval_scores.last().copied(),
                                            data.eval_best,
                                            data.eval_win_rate,
                                            data.total_loss_last,
                                            fps_now,
                                            fps_avg,
                                            if saw_eval { Some(data.eval_spark.clone()) } else { None },
                                            if saw_loss { Some(data.loss_spark.clone()) } else { None },
                                            rate,
                                        )
                                    };

                                    let mut state_changed = false;
                                    let updated_run = {
                                        let mut st = store.state.write().unwrap();
                                        if let Some(r) = st.runs.get_mut(run_id.as_str()) {
                                            r.step = last_step;
                                            if r.state == "starting" && r.step >= 0 {
                                                r.state = "training".into();
                                                state_changed = true;
                                            }
                                            r.eval_score = eval_last;
                                            r.eval_best = eval_best;
                                            r.eval_win_rate = eval_wr;
                                            r.total_loss = total_loss_last;
                                            r.fps_now = fps_now;
                                            r.fps_avg = fps_avg;
                                            if let Some(es) = eval_spark {
                                                r.eval_spark = es;
                                            }
                                            if let Some(ls) = loss_spark {
                                                r.loss_spark = ls;
                                            }
                                            r.last_metric_at = Some(now);
                                            if let Some(eta_s) = crate::eta::compute_run_eta(
                                                &r.state,
                                                r.step,
                                                r.total_steps,
                                                rate,
                                                0.0,
                                                None,
                                            ) {
                                                r.eta_secs = Some(eta_s);
                                                r.eta_at = Some(now + eta_s);
                                            }
                                            Some(r.clone())
                                        } else {
                                            None
                                        }
                                    };

                                    for pt in pts_to_send {
                                        store.ws.broadcast("pt", &pt);
                                    }
                                    if let Some(ur) = updated_run {
                                        store.ws.broadcast("run", &ur);
                                        if state_changed {
                                            store.mark_dirty();
                                        } else {
                                            store.dirty_sys_only.store(true, Ordering::Release);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // 2. Tail TFRecord event files (cache event file path list; re-scan logdir at most every 10 s)
                    if entry.cached_ev_paths.is_empty() || now - entry.last_ev_dir_scan >= 10.0 {
                        entry.last_ev_dir_scan = now;
                        if let Ok(rd) = fsread::read_dir(ld) {
                            let mut ev_paths: Vec<PathBuf> = rd
                                .flatten()
                                .filter_map(|e| {
                                    let n = e.file_name().to_string_lossy().into_owned();
                                    if tfevents::parse_tfevents_filename(&n).is_some() {
                                        Some(e.path())
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            ev_paths.sort();
                            entry.cached_ev_paths = ev_paths;
                        }
                    }
                    let ev_paths = entry.cached_ev_paths.clone();
                    if !ev_paths.is_empty() {

                        for ev_path in ev_paths {
                            let is_new_tailer = !entry.tfevents.contains_key(&ev_path);
                            let tf_tailer = entry
                                .tfevents
                                .entry(ev_path.clone())
                                .or_insert_with(TfEventsTailer::new);

                            if let Ok(Some(batch)) = tf_tailer.poll(&ev_path) {
                                if !batch.scan.clips.is_empty() || !batch.scan.step_times.is_empty() {
                                    let existing = store.get_or_parse_run_sync(&run_id);
                                    if let Some(data_lock) = existing {
                                        let (announced_clips, tags, latest_clip_step, latest_ol, latest_ev) = {
                                            let mut data = data_lock.write().unwrap();
                                            let mut announced_clips: Vec<ClipMeta> = Vec::new();
                                            for c in batch.scan.clips {
                                                let key = (c.tag.clone(), c.step);
                                                let is_newer = data
                                                    .clips
                                                    .get(&key)
                                                    .map(|old| c.wall_time >= old.wall_time)
                                                    .unwrap_or(true);
                                                if is_newer {
                                                    if !is_new_tailer {
                                                        announced_clips.push(ClipMeta {
                                                            tag: c.tag.clone(),
                                                            step: c.step,
                                                            v: c.wall_time,
                                                            bytes: c.gif_len,
                                                            w: c.width,
                                                            h: c.height,
                                                        });
                                                    }
                                                    data.clips.insert(key, c);
                                                }
                                            }
                                            // Update step_times when real event wall_times arrive
                                            for st_pt in &batch.scan.step_times {
                                                if let Some(pos) =
                                                    data.steps.iter().position(|&s| s == st_pt.step)
                                                {
                                                    data.step_times[pos] = st_pt.wall_time;
                                                    data.raw_step_times_pairs[pos] =
                                                        (st_pt.step, st_pt.wall_time);
                                                }
                                            }
                                            rebuild_clip_list(&mut data);
                                            let mut tags: Vec<String> = data
                                                .clip_list
                                                .iter()
                                                .map(|c| c.tag.clone())
                                                .collect();
                                            tags.sort();
                                            tags.dedup();
                                            let latest_clip_step =
                                                data.clip_list.iter().map(|c| c.step).max();
                                            let latest_ol = data
                                                .clip_list
                                                .iter()
                                                .filter(|c| c.tag == "open_loop")
                                                .max_by_key(|c| c.step)
                                                .cloned();
                                            let latest_ev = data
                                                .clip_list
                                                .iter()
                                                .filter(|c| c.tag == "eval_video")
                                                .max_by_key(|c| c.step)
                                                .cloned();
                                            (announced_clips, tags, latest_clip_step, latest_ol, latest_ev)
                                        };
                                        {
                                            let mut st = store.state.write().unwrap();
                                            if let Some(r) = st.runs.get_mut(run_id.as_str()) {
                                                r.clip_tags = tags;
                                                r.latest_clip_step = latest_clip_step;
                                                r.latest_open_loop = latest_ol;
                                                r.latest_eval_video = latest_ev;
                                            }
                                        }

                                        for cm in announced_clips {
                                            store.ws.broadcast(
                                                "clip",
                                                &serde_json::json!({
                                                    "id": run_id,
                                                    "tag": cm.tag,
                                                    "step": cm.step,
                                                    "v": cm.v,
                                                    "bytes": cm.bytes,
                                                    "w": cm.w,
                                                    "h": cm.h,
                                                }),
                                            );
                                            store.mark_dirty();
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // 3. Tail logs only for the exact subscribed log kind(s) via bitmask (zero WsHub lock!)
            if (log_mask & LOG_TRAIN) != 0 {
                poll_log_stream(store, run_id, "train", files.train_log.as_deref(), &mut entry.train_log);
            }
            if (log_mask & LOG_POST) != 0 {
                poll_log_stream(store, run_id, "post", files.post_log.as_deref(), &mut entry.post_log);
            }
            if (log_mask & LOG_QUEUE) != 0 {
                poll_log_stream(store, run_id, "queue", files.queue_log.as_deref(), &mut entry.queue_log);
            }
            if (log_mask & LOG_CONSOLE) != 0 {
                poll_log_stream(store, run_id, "console", files.console_log.as_deref(), &mut entry.console_log);
            }
        }

        store.last_tail_ts.store(now as u64, Ordering::Relaxed);
        self.has_any_sub
    }
}

fn poll_log_stream(
    store: &Arc<AppStore>,
    run_id: &str,
    kind: &str,
    path: Option<&std::path::Path>,
    tailer: &mut LineTailer,
) {
    let Some(p) = path else {
        return;
    };
    let was_init = tailer.initialized;
    if let Ok(Some(batch)) = tailer.poll(p) {
        // On the very first poll, skip sending historical backlog (client gets history via GET /api/runs/:id/log)
        if !was_init {
            return;
        }
        if !batch.lines.is_empty() {
            store.ws.send_to_subscribers(
                run_id,
                Some(kind),
                "log",
                &serde_json::json!({
                    "id": run_id,
                    "file": kind,
                    "lines": batch.lines,
                }),
            );
        }
    }
}
