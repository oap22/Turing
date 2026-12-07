//! Discovery collector: reconciles disk state against RAM state, emits `run`, `batch`,
//! and `ev` WebSocket deltas, computes whole-GPU aggregates when runs finish, and persists
//! updated summaries to SQLite.

use crate::adapters::world_models::WorldModelsAdapter;
use crate::adapters::{BatchSummary, LiveProcInfo, RunSummary, SourceAdapter};
use crate::db::{DbMsg, now_unix};
use crate::store::{AppStore, is_live_state};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub struct DiscoveryRunner {
    adapter: WorldModelsAdapter,
    initialized: bool,
    prev_run_states: HashMap<String, String>,
    prev_batch_paused: HashMap<String, (bool, bool)>,
    prev_batch_done: HashMap<String, bool>,
    checked_closed_gpu_agg: HashSet<String>,
}

impl DiscoveryRunner {
    pub fn new() -> Self {
        Self {
            adapter: WorldModelsAdapter::new(),
            initialized: false,
            prev_run_states: HashMap::new(),
            prev_batch_paused: HashMap::new(),
            prev_batch_done: HashMap::new(),
            checked_closed_gpu_agg: HashSet::new(),
        }
    }

    pub fn run_once(
        &mut self,
        store: &Arc<AppStore>,
        deep: bool,
        live_procs: &[LiveProcInfo],
        held_locks: &HashSet<PathBuf>,
    ) {
        let now = now_unix();
        let mut all_batches: Vec<BatchSummary> = Vec::new();
        let mut all_runs: Vec<(RunSummary, crate::adapters::RunFiles)> = Vec::new();

        for src in &store.config.source {
            if src.adapter == "world_models" {
                let snap = self.adapter.discover(&src.root, deep, live_procs, held_locks);
                all_batches.extend(snap.batches);
                all_runs.extend(snap.runs);
            }
        }

        // Preserve existing clip_tags / latest_clip_step / gpu_agg / live tailed fields
        // and compute whole-GPU aggregates for runs that have training windows overlapping sys_1s.
        let mut changed_runs: Vec<RunSummary> = Vec::new();
        let mut changed_batches: Vec<BatchSummary> = Vec::new();
        let mut structural_change = !self.initialized;
        let mut events_to_push: Vec<(&'static str, &'static str, String, Option<String>, Option<String>)> =
            Vec::new();

        {
            let mut st = store.state.write().unwrap();

            // Check batch changes
            let prev_batches_map: HashMap<String, BatchSummary> = st
                .batches
                .iter()
                .map(|b| (b.id.clone(), b.clone()))
                .collect();

            for b in &all_batches {
                let changed = prev_batches_map
                    .get(&b.id)
                    .map(|old| {
                        old.running_count != b.running_count
                            || old.scoring_count != b.scoring_count
                            || old.queued_count != b.queued_count
                            || old.done_count != b.done_count
                            || old.failed_count != b.failed_count
                            || old.slots != b.slots
                            || old.paused != b.paused
                            || old.stopping != b.stopping
                            || old.queue_state != b.queue_state
                            || old.queue_reason != b.queue_reason
                            || (old.eta_secs.unwrap_or(-1.0) - b.eta_secs.unwrap_or(-1.0)).abs() > 15.0
                    })
                    .unwrap_or(true);
                if changed {
                    if prev_batches_map
                        .get(&b.id)
                        .map(|old| {
                            old.running_count != b.running_count
                                || old.scoring_count != b.scoring_count
                                || old.queued_count != b.queued_count
                                || old.done_count != b.done_count
                                || old.failed_count != b.failed_count
                                || old.paused != b.paused
                                || old.stopping != b.stopping
                                || old.slots != b.slots
                        })
                        .unwrap_or(true)
                    {
                        structural_change = true;
                    }
                    changed_batches.push(b.clone());
                }

                if self.initialized {
                    let prev_ps = self.prev_batch_paused.get(&b.id).copied().unwrap_or((false, false));
                    if b.paused && !prev_ps.0 {
                        events_to_push.push((
                            "amber",
                            "queue_paused",
                            format!("{} queue paused", b.id),
                            None,
                            Some(b.id.clone()),
                        ));
                    }
                    if b.stopping && !prev_ps.1 {
                        events_to_push.push((
                            "amber",
                            "queue_stopped",
                            format!("{} STOP marker set", b.id),
                            None,
                            Some(b.id.clone()),
                        ));
                    }
                    let all_finished = b.total_count > 0
                        && b.running_count == 0
                        && b.scoring_count == 0
                        && b.queued_count == 0;
                    let was_done = self.prev_batch_done.get(&b.id).copied().unwrap_or(true);
                    if all_finished && !was_done {
                        events_to_push.push((
                            "info",
                            "batch_finished",
                            format!(
                                "{} finished ({} done, {} failed)",
                                b.id, b.done_count, b.failed_count
                            ),
                            None,
                            Some(b.id.clone()),
                        ));
                    }
                }
                self.prev_batch_paused.insert(b.id.clone(), (b.paused, b.stopping));
                self.prev_batch_done.insert(
                    b.id.clone(),
                    b.total_count > 0
                        && b.running_count == 0
                        && b.scoring_count == 0
                        && b.queued_count == 0,
                );
            }

            let mut new_runs_map = HashMap::with_capacity(all_runs.len());
            let mut new_files_map = HashMap::with_capacity(all_runs.len());
            let mut new_order = Vec::with_capacity(all_runs.len());

            for (mut r, files) in all_runs {
                if let Some(old) = st.runs.get(&r.id) {
                    // Carry over cached clip metadata & gpu_agg if still valid
                    if r.clip_tags.is_empty() && !old.clip_tags.is_empty() {
                        r.clip_tags = old.clip_tags.clone();
                        r.latest_clip_step = old.latest_clip_step;
                        r.latest_open_loop = old.latest_open_loop.clone();
                        r.latest_eval_video = old.latest_eval_video.clone();
                    }
                    if r.gpu_agg.is_none() && old.gpu_agg.is_some() {
                        r.gpu_agg = old.gpu_agg.clone();
                    }
                    // If the live tailer already pushed a newer step/eval/loss than discovery's snapshot, keep newer
                    if is_live_state(&r.state) && old.step > r.step {
                        r.step = old.step;
                        if old.eval_score.is_some() {
                            r.eval_score = old.eval_score;
                        }
                        if old.total_loss.is_some() {
                            r.total_loss = old.total_loss;
                        }
                        if old.fps_now.is_some() {
                            r.fps_now = old.fps_now;
                        }
                    }
                }

                // State transitions & process-died detection (SPEC 7.7)
                if let Some(prev_state) = self.prev_run_states.get(&r.id) {
                    if prev_state != &r.state {
                        if prev_state == "training" && r.state == "interrupted" {
                            r.health.push(crate::adapters::HealthFlag {
                                sev: "red".into(),
                                code: "process_died".into(),
                                msg: "process died".into(),
                                count: None,
                            });
                            events_to_push.push((
                                "red",
                                "process_died",
                                format!("{} process died (became interrupted)", r.name),
                                Some(r.id.clone()),
                                Some(r.batch_id.clone()),
                            ));
                        } else if self.initialized {
                            if (r.state == "training" || r.state == "starting")
                                && prev_state == "queued"
                            {
                                events_to_push.push((
                                    "info",
                                    "run_started",
                                    format!("{} started ({})", r.name, r.variant),
                                    Some(r.id.clone()),
                                    Some(r.batch_id.clone()),
                                ));
                            } else if r.state.starts_with("done") && !prev_state.starts_with("done") {
                                let sev = if r.state == "done-warn" { "amber" } else { "info" };
                                events_to_push.push((
                                    sev,
                                    "run_finished",
                                    format!("{} finished ({})", r.name, r.state),
                                    Some(r.id.clone()),
                                    Some(r.batch_id.clone()),
                                ));
                            } else if r.state == "failed" && prev_state != "failed" {
                                events_to_push.push((
                                    "red",
                                    "run_failed",
                                    format!(
                                        "{} failed (exit {:?})",
                                        r.name,
                                        r.exit_train.unwrap_or(-1)
                                    ),
                                    Some(r.id.clone()),
                                    Some(r.batch_id.clone()),
                                ));
                            } else if r.state == "retrying" && prev_state != "retrying" {
                                events_to_push.push((
                                    "amber",
                                    "retry_started",
                                    format!("{} retrying from frame 0", r.name),
                                    Some(r.id.clone()),
                                    Some(r.batch_id.clone()),
                                ));
                            }
                        }
                    }
                }
                self.prev_run_states.insert(r.id.clone(), r.state.clone());

                let run_changed = st
                    .runs
                    .get(&r.id)
                    .map(|old| {
                        old.state != r.state
                            || old.scoring_stage != r.scoring_stage
                            || old.step != r.step
                            || old.eval_score != r.eval_score
                            || old.total_loss != r.total_loss
                            || old.health != r.health
                            || old.queue_reason != r.queue_reason
                            || (old.eta_secs.unwrap_or(-1.0) - r.eta_secs.unwrap_or(-1.0)).abs() > 15.0
                    })
                    .unwrap_or(true);
                if run_changed {
                    if st
                        .runs
                        .get(&r.id)
                        .map(|old| {
                            old.state != r.state
                                || old.scoring_stage != r.scoring_stage
                                || old.health != r.health
                                || old.queue_reason != r.queue_reason
                        })
                        .unwrap_or(true)
                    {
                        structural_change = true;
                    }
                    changed_runs.push(r.clone());
                }

                new_order.push(r.id.clone());
                new_runs_map.insert(r.id.clone(), r);
                new_files_map.insert(new_order.last().unwrap().clone(), files);
            }

            st.batches = all_batches;
            st.runs = new_runs_map;
            st.run_files = new_files_map;
            st.run_order = new_order;
        }

        // Compute whole-GPU aggregates from SQLite ONLY ONCE for closed runs not yet checked
        // (live runs update O(1) in RAM on every 1 Hz sys tick — zero SQLite queries!).
        let gpu_agg_candidates: Vec<(String, f64, f64)> = {
            let st = store.state.read().unwrap();
            st.runs
                .values()
                .filter_map(|r| {
                    let live = is_live_state(&r.state);
                    if live || r.gpu_agg.is_some() || self.checked_closed_gpu_agg.contains(&r.id) {
                        return None;
                    }
                    let start = r.trainer_started_at.or(r.started_at)?;
                    let end = r.train_ended_at.or(r.ended_at)?;
                    if end > start + 3.0 {
                        Some((r.id.clone(), start, end))
                    } else {
                        None
                    }
                })
                .collect()
        };

        for (rid, s, e) in gpu_agg_candidates {
            self.checked_closed_gpu_agg.insert(rid.clone());
            if let Some(agg) = store.db.compute_gpu_run_agg(s, e) {
                let mut st = store.state.write().unwrap();
                if let Some(r) = st.runs.get_mut(&rid) {
                    r.gpu_agg = Some(agg);
                }
            }
        }

        // Evict closed runs from `parsed_live` into `parsed_lru`
        {
            let st = store.state.read().unwrap();
            let mut live_map = store.parsed_live.write().unwrap();
            let closed_ids: Vec<String> = live_map
                .keys()
                .filter(|id| {
                    st.runs
                        .get(*id)
                        .map(|r| !is_live_state(&r.state))
                        .unwrap_or(true)
                })
                .cloned()
                .collect();
            let mut lru = store.parsed_lru.lock().unwrap();
            for cid in closed_ids {
                if let Some(parsed) = live_map.remove(&cid) {
                    lru.put(cid, parsed);
                }
            }
        }

        // Persist changed batches and runs to SQLite and broadcast WS deltas
        for b in &changed_batches {
            store.db.send(DbMsg::UpsertBatch(b.clone()));
            if self.initialized {
                store.ws.broadcast("batch", b);
            }
        }
        for r in &changed_runs {
            store.db.send(DbMsg::UpsertRun(r.clone()));
            if self.initialized {
                store.ws.broadcast("run", r);
            }
        }
        for (sev, kind, text, rid, bid) in events_to_push {
            store.push_event(sev, kind, text, rid, bid);
        }

        if structural_change {
            store.mark_dirty();
        } else if !changed_batches.is_empty() || !changed_runs.is_empty() {
            store.dirty_sys_only.store(true, Ordering::Release);
        }
        store.last_disc_ts.store(now as u64, Ordering::Relaxed);
        self.initialized = true;
    }
}
