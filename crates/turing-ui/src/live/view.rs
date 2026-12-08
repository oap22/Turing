//! What the panes show, built from the live model (ADR 0013: essentials, details on hover).
//! Pure functions, so they are tested without a window.

use super::model::{BatchId, Model, Run, RunId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Running,
    Queued,
    Done,
    Warn,
    Failed,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunsRow {
    pub id: RunId,
    pub name: String,
    pub state: RunState,
    pub score: Option<f64>,
    /// 0..1, only while running.
    pub progress: Option<f32>,
    /// The hover line: step, ETA, fps.
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunsGroup {
    pub batch: BatchId,
    pub title: String,
    pub rows: Vec<RunsRow>,
}

impl RunState {
    /// turingd's run states (SPEC.md §7.4; world_models.rs `classify_run_state`).
    /// Scoring (`scoring:<stage>`) counts as running: the run is still working.
    pub fn of(state: &str) -> Self {
        match state {
            "training" | "starting" | "retrying" => Self::Running,
            s if s.starts_with("scoring:") => Self::Running,
            "queued" => Self::Queued,
            "done-clean" => Self::Done,
            "done-warn" => Self::Warn,
            "failed" => Self::Failed,
            _ => Self::Other,
        }
    }
}

/// The Runs pane: runs grouped by batch. Batches with a running run come first, then the
/// newest. Past attempts (a run that was resumed under a new name) are left out.
pub fn runs_groups(m: &Model) -> Vec<RunsGroup> {
    let mut groups: Vec<(RunsGroup, bool, f64)> = vec![];
    for r in m.runs.iter().filter(|r| !r.is_past_attempt) {
        let row = runs_row(r);
        let running = row.state == RunState::Running;
        let started = r.started_at.unwrap_or(0.0);
        match groups.iter_mut().find(|(g, _, _)| g.batch == r.batch_id) {
            Some((g, any_running, newest)) => {
                g.rows.push(row);
                *any_running |= running;
                *newest = newest.max(started);
            }
            None => {
                let title = match m.batch(&r.batch_id) {
                    Some(b) if !b.subpath.is_empty() => format!("{}/{}", b.job_folder, b.subpath),
                    Some(b) if !b.job_folder.is_empty() => b.job_folder.clone(),
                    _ => r.batch_id.0.clone(),
                };
                groups.push((RunsGroup { batch: r.batch_id.clone(), title, rows: vec![row] }, running, started));
            }
        }
    }
    groups.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)));
    let mut out: Vec<RunsGroup> = groups.into_iter().map(|(g, _, _)| g).collect();
    for g in &mut out {
        g.rows.sort_by(|a, b| a.name.cmp(&b.name));
    }
    out
}

fn runs_row(r: &Run) -> RunsRow {
    let state = RunState::of(&r.state);
    let progress = match (state, r.step, r.total_steps) {
        (RunState::Running, Some(s), Some(t)) if t > 0 => Some((s as f32 / t as f32).clamp(0.0, 1.0)),
        _ => None,
    };
    let mut parts = vec![];
    if let (Some(s), Some(t)) = (r.step, r.total_steps) {
        parts.push(format!("step {} / {}", crate::chart::fmt_count(s as f64), crate::chart::fmt_count(t as f64)));
    }
    if let (RunState::Running, Some(eta)) = (state, r.eta_secs) {
        parts.push(format!("ETA {} min", (eta / 60.0).round()));
    }
    if let Some(fps) = r.fps_now {
        parts.push(format!("{} fps", fps.round()));
    }
    RunsRow { id: r.id.clone(), name: r.name.clone(), state, score: r.eval_score, progress, detail: parts.join(" · ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNAPSHOT: &[u8] = include_bytes!("../../fixtures/snapshot.json");

    #[test]
    fn runs_are_grouped_by_batch_newest_first_without_past_attempts() {
        let m = Model::from_snapshot(SNAPSHOT).unwrap();
        let g = runs_groups(&m);
        let titles: Vec<_> = g.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, ["gh433_framediff_fp16", "gh395_mem_practice"]);
        assert_eq!(g[1].rows.len(), 12);
        assert!(g[1].rows.iter().all(|r| !r.name.contains("resumed")));
        let first = &g[1].rows[0];
        assert_eq!(first.name, "bundle_s10");
        assert_eq!(first.state, RunState::Done);
        assert_eq!(first.score, Some(-3.6000001430511475));
        assert_eq!(first.progress, None);
        assert_eq!(first.detail, "step 410k / 410k · 60 fps");
    }

    #[test]
    fn a_running_run_shows_progress_and_puts_its_batch_first() {
        let mut m = Model::from_snapshot(SNAPSHOT).unwrap();
        let msg = r#"{"t":"run","seq":999999999,"id":"gh395_mem_practice~carry_s13","batch_id":"gh395_mem_practice","name":"carry_s13","variant":"carry","seed":13,"state":"training","step":205000,"total_steps":410000,"eval_score":1.5,"fps_now":61.7,"eta_secs":1920.0,"started_at":1796600000.0}"#;
        m.apply(msg);
        let g = runs_groups(&m);
        assert_eq!(g[0].title, "gh395_mem_practice");
        let r = g[0].rows.iter().find(|r| r.name == "carry_s13").unwrap();
        assert_eq!(r.state, RunState::Running);
        assert_eq!(r.progress, Some(0.5));
        assert_eq!(r.detail, "step 205k / 410k · ETA 32 min · 62 fps");
    }

    #[test]
    fn turingds_run_states_map_to_what_the_dot_shows() {
        // crates/turingd/src/adapters/world_models.rs classify_run_state, SPEC.md §7.4
        for s in ["training", "starting", "retrying", "scoring:eval", "scoring:capture"] {
            assert_eq!(RunState::of(s), RunState::Running, "{s}");
        }
        assert_eq!(RunState::of("queued"), RunState::Queued);
        assert_eq!(RunState::of("done-clean"), RunState::Done);
        assert_eq!(RunState::of("done-warn"), RunState::Warn);
        assert_eq!(RunState::of("failed"), RunState::Failed);
        for s in ["interrupted", "refused", "unknown", "resumed-set-aside"] {
            assert_eq!(RunState::of(s), RunState::Other, "{s}");
        }
    }
}
