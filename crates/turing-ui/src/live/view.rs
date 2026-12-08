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
            "failed" | "interrupted" => Self::Failed,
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
        // Not started yet (queued) counts as newest: it is the work still to come.
        let started = r.started_at.unwrap_or(f64::MAX);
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
        g.rows.sort_by(|a, b| (b.state == RunState::Running).cmp(&(a.state == RunState::Running)).then_with(|| natural(&a.name, &b.name)));
    }
    out
}

/// Runs whose chart data to load ahead, in the Runs pane's order (running batches, then
/// the newest), at most `cap`. A Chart then opens from data already here (DESIGN C11).
pub fn prefetch_order(m: &Model, cap: usize) -> Vec<RunId> {
    runs_groups(m).into_iter().flat_map(|g| g.rows.into_iter().map(|r| r.id)).take(cap).collect()
}

/// Compare names with their numbers as numbers: `s2` before `s10`.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, &str)> {
        let mut v = vec![];
        let mut start = 0;
        let b = s.as_bytes();
        for i in 1..=b.len() {
            if i == b.len() || b[i].is_ascii_digit() != b[i - 1].is_ascii_digit() {
                v.push((b[start].is_ascii_digit(), &s[start..i]));
                start = i;
            }
        }
        v
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(&cb) {
        let o = match (x, y) {
            ((true, x), (true, y)) => x.trim_start_matches('0').len().cmp(&y.trim_start_matches('0').len()).then(x.trim_start_matches('0').cmp(y.trim_start_matches('0'))),
            ((_, x), (_, y)) => x.cmp(y),
        };
        if o.is_ne() {
            return o;
        }
    }
    ca.len().cmp(&cb.len())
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

/// One variant on the Chart (ADR 0013 decision 3): the mean over its seeds, and a band from
/// the lowest to the highest seed, per step bucket. NaN where no seed has a value.
#[derive(Clone, Debug, PartialEq)]
pub struct VariantLine {
    pub variant: String,
    /// The picked run's variant: drawn highlighted.
    pub picked: bool,
    /// The step at the end of each bucket.
    pub xs: Vec<f64>,
    pub mean: Vec<f64>,
    pub lo: Vec<f64>,
    pub hi: Vec<f64>,
    /// Seeds with data for this metric.
    pub seeds: usize,
}

/// The runs the Chart needs for `pick`: every current run in its batch.
pub fn chart_runs(m: &Model, pick: &RunId) -> Vec<RunId> {
    let Some(p) = m.run(pick) else { return vec![] };
    let mut v: Vec<RunId> = m.runs.iter().filter(|r| r.batch_id == p.batch_id && !r.is_past_attempt).map(|r| r.id.clone()).collect();
    v.sort();
    v
}

/// Every variant of the picked run's batch, from the series loaded so far, in `buckets` step buckets.
pub fn chart_variants(m: &Model, pick: &RunId, key: &str, buckets: usize) -> Vec<VariantLine> {
    let Some(picked) = m.run(pick) else { return vec![] };
    let buckets = buckets.max(1);
    // (variant, values of the metric per bucket for one seed)
    let loaded: Vec<(&str, Vec<(f64, f64)>)> = chart_runs(m, pick)
        .iter()
        .filter_map(|id| {
            let r = m.run(id)?;
            let s = m.series.get(id)?;
            let col = s.get(key)?;
            let pts: Vec<(f64, f64)> = s.steps.iter().zip(col).filter(|(_, v)| v.is_finite()).map(|(&x, &v)| (x, v)).collect();
            (!pts.is_empty()).then_some((r.variant.as_str(), pts))
        })
        .collect();
    let max = loaded.iter().flat_map(|(_, p)| p.iter().map(|&(x, _)| x)).fold(0.0f64, f64::max);
    if loaded.is_empty() || max <= 0.0 {
        return vec![];
    }
    let w = max / buckets as f64;
    let bucket = |x: f64| if x <= 0.0 { 0 } else { ((x / w).ceil() as usize).saturating_sub(1).min(buckets - 1) };
    let mut by_variant: std::collections::BTreeMap<&str, Vec<Vec<f64>>> = Default::default();
    for (variant, pts) in &loaded {
        let (mut sum, mut n) = (vec![0.0; buckets], vec![0usize; buckets]);
        for &(x, v) in pts {
            let b = bucket(x);
            sum[b] += v;
            n[b] += 1;
        }
        let seed: Vec<f64> = sum.iter().zip(&n).map(|(s, &k)| if k > 0 { s / k as f64 } else { f64::NAN }).collect();
        by_variant.entry(variant).or_default().push(seed);
    }
    by_variant
        .into_iter()
        .map(|(variant, seeds)| {
            let (mut mean, mut lo, mut hi) = (vec![f64::NAN; buckets], vec![f64::NAN; buckets], vec![f64::NAN; buckets]);
            for b in 0..buckets {
                let vals: Vec<f64> = seeds.iter().map(|s| s[b]).filter(|v| v.is_finite()).collect();
                if !vals.is_empty() {
                    mean[b] = vals.iter().sum::<f64>() / vals.len() as f64;
                    lo[b] = vals.iter().copied().fold(f64::INFINITY, f64::min);
                    hi[b] = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                }
            }
            VariantLine {
                picked: variant == picked.variant,
                variant: variant.to_string(),
                xs: (1..=buckets).map(|i| i as f64 * w).collect(),
                mean,
                lo,
                hi,
                seeds: seeds.len(),
            }
        })
        .collect()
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
        let msg = r#"{"t":"run","seq":132249,"id":"gh395_mem_practice~carry_s13","batch_id":"gh395_mem_practice","name":"carry_s13","variant":"carry","seed":13,"state":"training","step":205000,"total_steps":410000,"eval_score":1.5,"fps_now":61.7,"eta_secs":1920.0,"started_at":1796000000.0}"#;
        m.apply(msg);
        let g = runs_groups(&m);
        assert_eq!(g[0].title, "gh395_mem_practice");
        let r = g[0].rows.iter().find(|r| r.name == "carry_s13").unwrap();
        assert_eq!(r.state, RunState::Running);
        assert_eq!(r.progress, Some(0.5));
        assert_eq!(r.detail, "step 205k / 410k · ETA 32 min · 62 fps");
    }

    #[test]
    fn in_a_batch_running_runs_come_first_and_seeds_sort_as_numbers() {
        let mut m = Model::default();
        m.runs = vec![run("B~a_s10", "B", "a", 10), run("B~a_s2", "B", "a", 2), run("B~a_s3", "B", "a", 3)];
        m.runs[2].state = "training".into();
        let names: Vec<_> = runs_groups(&m)[0].rows.iter().map(|r| r.name.clone()).collect();
        assert_eq!(names, ["B~a_s3", "B~a_s2", "B~a_s10"]);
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
        assert_eq!(RunState::of("interrupted"), RunState::Failed);
        for s in ["refused", "unknown", "resumed-set-aside"] {
            assert_eq!(RunState::of(s), RunState::Other, "{s}");
        }
    }

    #[test]
    fn chart_data_loads_ahead_for_running_batches_first_then_the_newest_up_to_a_cap() {
        let mut m = Model::default();
        let mut old = run("Old~a1", "Old", "a", 1);
        old.started_at = Some(100.0);
        let mut new = run("New~a1", "New", "a", 1);
        new.started_at = Some(300.0);
        let mut live = run("Live~a1", "Live", "a", 1);
        live.started_at = Some(50.0);
        live.state = "training".into();
        let mut past = run("Live~a0", "Live", "a", 0);
        past.is_past_attempt = true;
        m.runs = vec![old, new, live, past];
        let ids = |v: Vec<RunId>| v.into_iter().map(|r| r.0).collect::<Vec<_>>();
        assert_eq!(ids(prefetch_order(&m, 10)), ["Live~a1", "New~a1", "Old~a1"]);
        assert_eq!(ids(prefetch_order(&m, 2)), ["Live~a1", "New~a1"]);
    }

    fn run(id: &str, batch: &str, variant: &str, seed: i64) -> crate::live::model::Run {
        crate::live::model::Run {
            id: RunId(id.into()),
            batch_id: BatchId(batch.into()),
            name: id.into(),
            variant: variant.into(),
            seed: Some(seed),
            state: "done-clean".into(),
            ..Default::default()
        }
    }
    fn series(points: &[(f64, Option<f64>)]) -> crate::live::series_bin::RunSeries {
        let mut s = crate::live::series_bin::RunSeries::default();
        for &(step, v) in points {
            // a training line (no eval) then the eval line at the same step, like turingd
            s.put(step, 0.0, &[("train/loss".into(), Some(0.5))]);
            s.put(step, 0.0, &[("episode/eval_score".into(), v)]);
        }
        s
    }

    #[test]
    fn the_chart_shows_every_variant_of_the_picked_runs_batch() {
        let mut m = Model::default();
        m.runs = vec![run("B~a1", "B", "a", 1), run("B~a2", "B", "a", 2), run("B~b1", "B", "b", 1), run("C~a1", "C", "a", 1)];
        assert_eq!(chart_runs(&m, &RunId("B~a2".into())), vec![RunId("B~a1".into()), RunId("B~a2".into()), RunId("B~b1".into())]);

        m.series.insert(RunId("B~a1".into()), series(&[(0.0, None), (100.0, Some(1.0)), (200.0, Some(3.0))]));
        m.series.insert(RunId("B~a2".into()), series(&[(0.0, None), (100.0, Some(3.0)), (200.0, Some(5.0))]));
        m.series.insert(RunId("B~b1".into()), series(&[(0.0, None), (100.0, Some(10.0)), (200.0, Some(20.0))]));

        let v = chart_variants(&m, &RunId("B~a2".into()), "episode/eval_score", 2);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].variant.as_str(), v[0].picked, v[0].seeds), ("a", true, 2));
        assert_eq!(v[0].xs, vec![100.0, 200.0]);
        assert_eq!(v[0].mean, vec![2.0, 4.0]);
        assert_eq!(v[0].lo, vec![1.0, 3.0]);
        assert_eq!(v[0].hi, vec![3.0, 5.0]);
        assert_eq!((v[1].variant.as_str(), v[1].picked, v[1].seeds), ("b", false, 1));
        assert_eq!(v[1].mean, vec![10.0, 20.0]);
    }

    #[test]
    fn a_variant_whose_data_has_not_arrived_is_left_out() {
        let mut m = Model::default();
        m.runs = vec![run("B~a1", "B", "a", 1), run("B~b1", "B", "b", 1)];
        m.series.insert(RunId("B~a1".into()), series(&[(100.0, Some(1.0))]));
        let v = chart_variants(&m, &RunId("B~a1".into()), "episode/eval_score", 4);
        assert_eq!(v.iter().map(|x| x.variant.as_str()).collect::<Vec<_>>(), ["a"]);
    }

}
