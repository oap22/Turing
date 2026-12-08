//! `turingd`'s snapshot and WebSocket messages as typed structs.
//!
//! Field names follow `crates/turingd/src/adapters/mod.rs` (RunSummary, BatchSummary)
//! and `GET /api/snapshot`. Every field the UI does not need is ignored, and every
//! field it does need has a default, so a newer `turingd` does not break the client.

use crate::live::series_bin::RunSeries;
use serde::Deserialize;
use std::collections::HashMap;

/// A run's key in turingd: `<job_folder>[~<batch_subpath>]~<run_name>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Default)]
#[serde(transparent)]
pub struct RunId(pub String);

/// A batch's key in turingd: `<job_folder>[~<batch_subpath>]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Default)]
#[serde(transparent)]
pub struct BatchId(pub String);

/// One batch (BatchSummary): a queue of runs that share a commit.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Batch {
    pub id: BatchId,
    pub job_folder: String,
    pub subpath: String,
    pub issue: Option<String>,
    pub canary: bool,
    pub slots: u32,
    pub paused: bool,
    pub queue_state: Option<String>,
    pub queue_reason: Option<String>,
    pub running_count: u32,
    pub scoring_count: u32,
    pub queued_count: u32,
    pub done_count: u32,
    pub failed_count: u32,
    pub total_count: u32,
}

/// One run (RunSummary). `state` is turingd's run state (SPEC.md §7), e.g.
/// `training`, `starting`, `retrying`, `scoring:<stage>`, `queued`, `done-clean`, `done-warn`,
/// `failed`, `interrupted`, `refused`, `unknown`, `resumed-set-aside`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Run {
    pub id: RunId,
    pub batch_id: BatchId,
    pub name: String,
    pub variant: String,
    pub seed: Option<i64>,
    pub issue: Option<String>,
    pub task: Option<String>,
    pub state: String,
    pub is_past_attempt: bool,
    pub step: Option<u64>,
    pub total_steps: Option<u64>,
    pub eval_score: Option<f64>,
    pub eval_best: Option<f64>,
    pub fps_now: Option<f64>,
    pub eta_secs: Option<f64>,
    pub started_at: Option<f64>,
    pub ended_at: Option<f64>,
    /// The last 40 eval scores, oldest first.
    pub eval_spark: Vec<Option<f64>>,
}

/// One system sample from Cthulhu (`sys_current`, and each `sys` message).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Sys {
    pub ts: f64,
    pub gpu_util: Option<f64>,
    pub gpu_mem_used_mb: Option<f64>,
    pub gpu_mem_total_mb: Option<f64>,
    pub gpu_power_w: Option<f64>,
    pub gpu_temp_c: Option<f64>,
    pub cpu_pct: Option<f64>,
    pub ram_used_gb: Option<f64>,
    pub ram_total_gb: Option<f64>,
    pub disk_free_gb: Option<f64>,
    pub disk_total_gb: Option<f64>,
    pub running_trainers: Option<u32>,
}

/// The last minutes of system samples, columnar like `sys_recent`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SysHistory {
    pub ts: Vec<f64>,
    pub gpu_util: Vec<Option<f64>>,
    pub gpu_power_w: Vec<Option<f64>>,
    pub gpu_temp_c: Vec<Option<f64>>,
    pub cpu_pct: Vec<Option<f64>>,
    pub ram_used_gb: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Default)]
pub struct Model {
    /// The last message number applied; `resume` from here after a reconnect.
    pub seq: u64,
    pub batches: Vec<Batch>,
    pub runs: Vec<Run>,
    pub sys: Option<Sys>,
    pub sys_hist: SysHistory,
    /// Chart data of the runs the UI has asked for; live `pt` messages extend them.
    pub series: HashMap<RunId, RunSeries>,
    /// Live points for runs whose chart data is on its way; applied when it arrives.
    pending: HashMap<RunId, Vec<(f64, f64, Vec<(String, Option<f64>)>)>>,
    /// Runs a pane draws. A point for any other run is kept with no redraw.
    shown: std::collections::HashSet<RunId>,
    /// Frames that came before a lower seq still on its way (turingd sends a resume's replay
    /// after newer live frames). Applied in order when the hole fills.
    ahead: std::collections::BTreeMap<u64, String>,
    /// Server time (`srv_ms`) of the first frame held for the current hole.
    ahead_since_ms: Option<u64>,
}

/// How long (server time) a hole may stay open before it counts as lost. turingd drops
/// frames for a slow client with no resync, and the hole never fills on that connection.
const HOLD_MS: u64 = 2000;

/// Frames to hold for a hole before calling it lost and fetching the snapshot.
const AHEAD_KEEP: usize = 256;

/// Points kept per run while its chart data loads (a few seconds of training at most).
const PENDING_KEEP: usize = 4096;

/// What one live message did to the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    /// Old, duplicate or unknown message: nothing to redraw.
    Nothing,
    Changed,
    /// The server lost our place: fetch `/api/snapshot` again.
    Resync,
}

/// How many system samples to keep (10 minutes at one per second).
pub const SYS_KEEP: usize = 600;

impl Model {
    /// Parse `GET /api/snapshot`.
    pub fn from_snapshot(bytes: &[u8]) -> anyhow::Result<Self> {
        #[derive(Deserialize)]
        #[serde(default)]
        struct Snapshot {
            seq: u64,
            batches: Vec<Batch>,
            runs: Vec<Run>,
            sys_current: Option<Sys>,
            sys_recent: SysHistory,
        }
        impl Default for Snapshot {
            fn default() -> Self {
                Self { seq: 0, batches: vec![], runs: vec![], sys_current: None, sys_recent: SysHistory::default() }
            }
        }
        let s: Snapshot = serde_json::from_slice(bytes)?;
        Ok(Self { seq: s.seq, batches: s.batches, runs: s.runs, sys: s.sys_current, sys_hist: s.sys_recent, series: HashMap::new(), pending: HashMap::new(), shown: Default::default(), ahead: Default::default(), ahead_since_ms: None })
    }

    pub fn run(&self, id: &RunId) -> Option<&Run> {
        self.runs.iter().find(|r| &r.id == id)
    }

    pub fn batch(&self, id: &BatchId) -> Option<&Batch> {
        self.batches.iter().find(|b| &b.id == id)
    }

    /// Drop all chart data, as if none had been asked for (the bench's cold pane open).
    pub fn forget_series(&mut self) {
        self.series.clear();
        self.pending.clear();
        self.shown.clear();
    }

    /// A pane draws this run's chart data: its new points redraw the window.
    pub fn show(&mut self, id: &RunId) {
        if !self.shown.contains(id) {
            self.shown.insert(id.clone());
        }
    }

    pub fn is_shown(&self, id: &RunId) -> bool {
        self.shown.contains(id)
    }

    /// The UI asked for this run's chart data: keep its live points until the data arrives.
    pub fn want(&mut self, id: &RunId) {
        if !self.series.contains_key(id) {
            self.pending.entry(id.clone()).or_default();
        }
    }

    /// The run's chart data arrived: add the live points it does not have yet.
    pub fn insert_series(&mut self, id: RunId, mut s: RunSeries) {
        let last = s.steps.last().copied().unwrap_or(f64::NEG_INFINITY);
        for (step, wall, values) in self.pending.remove(&id).unwrap_or_default() {
            // `>=`: the same step merges (an eval line written after the file was read).
            if step >= last {
                s.put(step, wall, &values);
            }
        }
        self.series.insert(id, s);
    }

    /// Apply one `/ws` text message.
    pub fn apply(&mut self, msg: &str) -> Applied {
        let mut out = self.apply_one(msg);
        if out == Applied::Resync {
            self.ahead.clear();
            self.ahead_since_ms = None;
            return out;
        }
        loop {
            while self.ahead.first_key_value().is_some_and(|(&q, _)| q <= self.seq) {
                self.ahead.pop_first();
            }
            let Some(next) = self.ahead.remove(&(self.seq + 1)) else { break };
            match self.apply_one(&next) {
                Applied::Changed => out = Applied::Changed,
                Applied::Resync => {
                    self.ahead.clear();
                    self.ahead_since_ms = None;
                    return Applied::Resync;
                }
                Applied::Nothing => {}
            }
        }
        if self.ahead.is_empty() {
            self.ahead_since_ms = None;
        }
        out
    }

    fn apply_one(&mut self, msg: &str) -> Applied {
        #[derive(Deserialize)]
        struct Head {
            t: String,
            #[serde(default)]
            seq: u64,
            #[serde(default)]
            srv_ms: u64,
        }
        let Ok(head) = serde_json::from_str::<Head>(msg) else { return Applied::Nothing };
        if head.t == "resync" {
            return Applied::Resync;
        }
        if head.t == "hello" {
            // A lower seq than ours: turingd restarted and counts from 1 again.
            return if self.seq > 0 && head.seq < self.seq { Applied::Resync } else { Applied::Nothing };
        }
        if head.seq <= self.seq {
            return Applied::Nothing;
        }
        // turingd numbers every broadcast and sends it to every client, so a jump means a frame
        // still on its way (a resume replays after newer live frames) or a lost one (a full
        // queue). Hold it; if the hole does not fill, the snapshot puts the model right again.
        // `log` and `proc` reuse the current seq; they are not used yet and must skip this filter.
        if self.seq > 0 && head.seq > self.seq + 1 {
            self.ahead.insert(head.seq, msg.to_string());
            let since = *self.ahead_since_ms.get_or_insert(head.srv_ms);
            let lost = self.ahead.len() > AHEAD_KEEP || head.srv_ms.saturating_sub(since) > HOLD_MS;
            return if lost { Applied::Resync } else { Applied::Nothing };
        }
        self.seq = head.seq;
        match head.t.as_str() {
            "sys" => {
                let Ok(s) = serde_json::from_str::<Sys>(msg) else { return Applied::Nothing };
                let h = &mut self.sys_hist;
                h.ts.push(s.ts);
                h.gpu_util.push(s.gpu_util);
                h.gpu_power_w.push(s.gpu_power_w);
                h.gpu_temp_c.push(s.gpu_temp_c);
                h.cpu_pct.push(s.cpu_pct);
                h.ram_used_gb.push(s.ram_used_gb);
                if h.ts.len() > SYS_KEEP {
                    let cut = h.ts.len() - SYS_KEEP;
                    h.ts.drain(..cut);
                    h.gpu_util.drain(..cut);
                    h.gpu_power_w.drain(..cut);
                    h.gpu_temp_c.drain(..cut);
                    h.cpu_pct.drain(..cut);
                    h.ram_used_gb.drain(..cut);
                }
                self.sys = Some(s);
                Applied::Changed
            }
            // turingd sends the whole summary on every change (collectors/discovery.rs).
            "run" => {
                let Ok(r) = serde_json::from_str::<Run>(msg) else { return Applied::Nothing };
                match self.runs.iter_mut().find(|x| x.id == r.id) {
                    Some(x) => *x = r,
                    None => self.runs.push(r),
                }
                Applied::Changed
            }
            "batch" => {
                let Ok(b) = serde_json::from_str::<Batch>(msg) else { return Applied::Nothing };
                match self.batches.iter_mut().find(|x| x.id == b.id) {
                    Some(x) => *x = b,
                    None => self.batches.push(b),
                }
                Applied::Changed
            }
            "pt" => {
                #[derive(Deserialize)]
                struct Pt {
                    id: RunId,
                    step: f64,
                    #[serde(default)]
                    wall: f64,
                    #[serde(default)]
                    v: serde_json::Map<String, serde_json::Value>,
                }
                let Ok(pt) = serde_json::from_str::<Pt>(msg) else { return Applied::Nothing };
                let values: Vec<(String, Option<f64>)> = pt.v.into_iter().map(|(k, v)| (k, v.as_f64())).collect();
                if let Some(s) = self.series.get_mut(&pt.id) {
                    s.put(pt.step, pt.wall, &values);
                    return if self.shown.contains(&pt.id) { Applied::Changed } else { Applied::Nothing };
                }
                if let Some(p) = self.pending.get_mut(&pt.id) {
                    if p.len() < PENDING_KEEP {
                        p.push((pt.step, pt.wall, values));
                    }
                }
                Applied::Nothing
            }
            _ => Applied::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNAPSHOT: &[u8] = include_bytes!("../../fixtures/snapshot.json");
    /// Recorded from turingd: a `hello`, then one `sys`.
    const WS: &str = include_str!("../../fixtures/ws-hello-sys.jsonl");

    #[test]
    fn snapshot_gives_batches_runs_and_cthulhu_now() {
        let m = Model::from_snapshot(SNAPSHOT).unwrap();
        assert_eq!(m.seq, 132248);
        assert_eq!(m.batches.len(), 2);
        assert_eq!(m.runs.len(), 14);

        let r = m.run(&RunId("gh395_mem_practice~bundle_s10".into())).unwrap();
        assert_eq!(r.batch_id, BatchId("gh395_mem_practice".into()));
        assert_eq!((r.variant.as_str(), r.seed, r.state.as_str()), ("bundle", Some(10), "done-clean"));
        assert_eq!((r.step, r.total_steps), (Some(410000), Some(410000)));
        assert_eq!(r.eval_spark.len(), 40);

        let b = m.batch(&BatchId("gh395_mem_practice".into())).unwrap();
        assert_eq!((b.done_count, b.total_count), (12, 12));

        let sys = m.sys.as_ref().unwrap();
        assert_eq!(sys.gpu_temp_c, Some(57.0));
        assert_eq!(m.sys_hist.ts.len(), 30);
    }

    #[test]
    fn a_live_sys_message_updates_now_and_extends_history() {
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        // The fixture's WebSocket capture (hello seq 132459) was taken after its snapshot (132248).
        m.seq = 132459;
        let sys_line = WS.lines().nth(1).unwrap();
        assert_eq!(m.apply(sys_line), Applied::Changed);
        assert_eq!(m.seq, 132460);
        assert_eq!(m.sys.as_ref().unwrap().gpu_temp_c, Some(47.0));
        assert_eq!(m.sys_hist.ts.len(), 31);
        assert_eq!(*m.sys_hist.ts.last().unwrap(), 1796757910.2403822);
        assert_eq!(*m.sys_hist.gpu_temp_c.last().unwrap(), Some(47.0));
    }

    #[test]
    fn run_and_batch_messages_replace_the_summary_or_add_a_new_one() {
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        let new_run = r#"{"t":"run","seq":132249,"id":"gh395_mem_practice~bundle_s20","batch_id":"gh395_mem_practice","name":"bundle_s20","variant":"bundle","seed":20,"state":"training","step":1000,"total_steps":410000}"#;
        assert_eq!(m.apply(new_run), Applied::Changed);
        assert_eq!(m.runs.len(), 15);
        assert_eq!(m.run(&RunId("gh395_mem_practice~bundle_s20".into())).unwrap().step, Some(1000));

        let changed = r#"{"t":"run","seq":132250,"id":"gh395_mem_practice~bundle_s10","batch_id":"gh395_mem_practice","name":"bundle_s10","variant":"bundle","seed":10,"state":"done-warn","step":410000}"#;
        assert_eq!(m.apply(changed), Applied::Changed);
        assert_eq!(m.runs.len(), 15);
        assert_eq!(m.run(&RunId("gh395_mem_practice~bundle_s10".into())).unwrap().state, "done-warn");

        let batch = r#"{"t":"batch","seq":132251,"id":"gh395_mem_practice","done_count":12,"total_count":13,"running_count":1}"#;
        assert_eq!(m.apply(batch), Applied::Changed);
        let b = m.batch(&BatchId("gh395_mem_practice".into())).unwrap();
        assert_eq!((b.running_count, b.total_count), (1, 13));
        assert_eq!(m.batches.len(), 2);
    }

    #[test]
    fn a_replayed_message_changes_nothing() {
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        // The fixture's WebSocket capture (hello seq 132459) was taken after its snapshot (132248).
        m.seq = 132459;
        let sys_line = WS.lines().nth(1).unwrap();
        assert_eq!(m.apply(sys_line), Applied::Changed);
        assert_eq!(m.apply(sys_line), Applied::Nothing);
        assert_eq!(m.sys_hist.ts.len(), 31);
    }

    #[test]
    fn frames_that_arrive_early_wait_for_the_missing_ones_then_apply_in_order() {
        // Resume race, seen live: the client is at 4; turingd sends live frame 7 before it
        // replays 5 and 6, then sends 7 again in the replay.
        let run = |seq: u64| format!(r#"{{"t":"run","seq":{seq},"id":"B~r{seq}","batch_id":"B","name":"r{seq}","state":"training"}}"#);
        let mut m = Model::default();
        m.seq = 4;
        assert_eq!(m.apply(&run(7)), Applied::Nothing);
        assert_eq!(m.seq, 4);
        assert!(m.runs.is_empty());
        assert_eq!(m.apply(&run(5)), Applied::Changed);
        assert_eq!(m.apply(&run(6)), Applied::Changed);
        assert_eq!(m.seq, 7, "6 lets the waiting 7 apply");
        assert_eq!(m.runs.len(), 3);
        assert_eq!(m.apply(&run(7)), Applied::Nothing);
        assert_eq!(m.runs.len(), 3);
    }

    #[test]
    fn a_hole_that_stays_open_two_seconds_means_fetch_the_snapshot() {
        // turingd drops a sys tick for a slow client and sends no resync; on an idle server
        // the next frames come once a second, so a count limit alone would wait minutes.
        let sys = |seq: u64, ms: u64| format!(r#"{{"t":"sys","seq":{seq},"srv_ms":{ms},"ts":1.0}}"#);
        let mut m = Model::default();
        m.seq = 1001;
        assert_eq!(m.apply(&sys(1003, 10_000)), Applied::Nothing);
        assert_eq!(m.apply(&sys(1004, 11_000)), Applied::Nothing);
        assert_eq!(m.apply(&sys(1005, 12_001)), Applied::Resync);
    }

    #[test]
    fn a_message_that_never_comes_means_fetch_the_snapshot() {
        // turingd drops frames for a slow client; the hole never fills.
        let run = |seq: u64| format!(r#"{{"t":"run","seq":{seq},"id":"B~r{seq}","batch_id":"B","name":"r{seq}","state":"training"}}"#);
        let mut m = Model::default();
        m.seq = 4;
        let got: Vec<Applied> = (6..6 + 300).map(|q| m.apply(&run(q))).collect();
        assert!(got.contains(&Applied::Resync));
        assert_eq!(m.seq, 4);
    }

    #[test]
    fn a_restarted_server_says_hello_with_a_lower_seq_so_fetch_the_snapshot() {
        // turingd's seq starts at 1 after a restart; the old seq would hide every new message.
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        assert_eq!(m.apply(r#"{"t":"hello","seq":3,"v":1}"#), Applied::Resync);
        assert_eq!(m.apply(r#"{"t":"hello","seq":132300,"v":1}"#), Applied::Nothing);
    }

    #[test]
    fn points_that_arrive_while_the_chart_data_loads_are_kept() {
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        let id = RunId("gh395_mem_practice~bundle_s10".into());
        m.want(&id);
        let bin = RunSeries::decode(include_bytes!("../../fixtures/series-bundle_s10.bin")).unwrap();
        let last = *bin.steps.last().unwrap();
        let pt = |seq: u64, step: f64| format!(r#"{{"t":"pt","seq":{seq},"id":"{}","step":{step},"wall":1.0,"v":{{"episode/eval_score":5.0}}}}"#, id.0);
        // one point the fetched data already has, one it does not
        assert_eq!(m.apply(&pt(132249, last)), Applied::Nothing);
        assert_eq!(m.apply(&pt(132250, last + 1000.0)), Applied::Nothing);
        m.insert_series(id.clone(), bin);
        let s = &m.series[&id];
        assert_eq!(s.steps.len(), 192);
        assert_eq!(*s.steps.last().unwrap(), last + 1000.0);
        assert_eq!(*s.get("episode/eval_score").unwrap().last().unwrap(), 5.0);
        // The same step as the fetched data's last: the eval line came after the file was read.
        let evals = s.get("episode/eval_score").unwrap();
        assert_eq!(evals[evals.len() - 2], 5.0);
    }

    #[test]
    fn a_point_for_a_run_no_pane_shows_is_kept_without_a_redraw() {
        // Chart data loaded ahead for 120 runs must not redraw the window on each point.
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        let id = RunId("gh395_mem_practice~bundle_s10".into());
        let bin = RunSeries::decode(include_bytes!("../../fixtures/series-bundle_s10.bin")).unwrap();
        let last = *bin.steps.last().unwrap();
        m.insert_series(id.clone(), bin);
        let pt = |seq: u64, step: f64| format!(r#"{{"t":"pt","seq":{seq},"id":"{}","step":{step},"wall":1.0,"v":{{"episode/eval_score":5.0}}}}"#, id.0);
        assert_eq!(m.apply(&pt(132249, last + 10.0)), Applied::Nothing);
        assert_eq!(*m.series[&id].steps.last().unwrap(), last + 10.0);
        m.show(&id);
        assert_eq!(m.apply(&pt(132250, last + 20.0)), Applied::Changed);
    }

    #[test]
    fn resync_asks_for_a_new_snapshot() {
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        assert_eq!(m.apply(r#"{"t":"resync","seq":1}"#), Applied::Resync);
    }

    #[test]
    fn a_point_extends_a_loaded_run_and_skips_runs_not_loaded() {
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        let id = RunId("gh395_mem_practice~bundle_s10".into());
        let bin = include_bytes!("../../fixtures/series-bundle_s10.bin");
        m.series.insert(id.clone(), RunSeries::decode(bin).unwrap());
        m.show(&id); // a Chart draws it

        let pt = r#"{"t":"pt","seq":132249,"id":"gh395_mem_practice~bundle_s10","step":410000,"wall":1796361400.0,"v":{"episode/eval_score":-2.0,"train/loss":null}}"#;
        assert_eq!(m.apply(pt), Applied::Changed);
        let s = &m.series[&id];
        assert_eq!(s.steps.len(), 192);
        assert_eq!(*s.steps.last().unwrap(), 410000.0);
        assert_eq!(*s.times.last().unwrap(), 1796361400.0);
        assert_eq!(*s.get("episode/eval_score").unwrap().last().unwrap(), -2.0);
        assert!(s.get("episode/eval_length").unwrap().last().unwrap().is_nan());
        assert!(s.metrics.iter().all(|(_, v)| v.len() == 192));

        let other = r#"{"t":"pt","seq":132250,"id":"gh433_framediff_fp16~framediff_s1","step":5,"wall":1.0,"v":{"x":1.0}}"#;
        assert_eq!(m.apply(other), Applied::Nothing);
    }

    fn loaded(m: &mut Model) -> RunId {
        let id = RunId("gh395_mem_practice~bundle_s10".into());
        let bin = include_bytes!("../../fixtures/series-bundle_s10.bin");
        m.series.insert(id.clone(), RunSeries::decode(bin).unwrap());
        id
    }

    #[test]
    fn a_point_at_the_last_step_merges_into_it() {
        // turingd sends one `pt` per metrics line; a train line and an episode line can share a step.
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        let id = loaded(&mut m);
        m.show(&id); // a Chart draws it
        let last = *m.series[&id].steps.last().unwrap();
        let pt = format!(r#"{{"t":"pt","seq":132249,"id":"{}","step":{last},"wall":1.0,"v":{{"episode/eval_score":7.5}}}}"#, id.0);
        assert_eq!(m.apply(&pt), Applied::Changed);
        let s = &m.series[&id];
        assert_eq!(s.steps.len(), 191);
        assert_eq!(*s.get("episode/eval_score").unwrap().last().unwrap(), 7.5);
        // a replay of the same point changes nothing more
        let again = pt.replace("132249", "132250");
        m.apply(&again);
        assert_eq!(m.series[&id].steps.len(), 191);
    }

    #[test]
    fn a_point_with_a_lower_step_replaces_the_tail_newest_wins() {
        // SPEC.md §7.2: a resumed logdir's steps go backwards once; newest wins.
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        let id = loaded(&mut m);
        m.show(&id); // a Chart draws it
        let steps = m.series[&id].steps.clone();
        let back = steps[100];
        let pt = format!(r#"{{"t":"pt","seq":132249,"id":"{}","step":{back},"wall":1.0,"v":{{"episode/eval_score":1.25}}}}"#, id.0);
        assert_eq!(m.apply(&pt), Applied::Changed);
        let s = &m.series[&id];
        assert_eq!(s.steps.len(), 101);
        assert_eq!(*s.steps.last().unwrap(), back);
        assert_eq!(*s.get("episode/eval_score").unwrap().last().unwrap(), 1.25);
        assert!(s.metrics.iter().all(|(_, v)| v.len() == 101));
    }
}
