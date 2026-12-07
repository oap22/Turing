//! Run ETA and batch queue-simulation ETA (SPEC section 10).

use crate::health::median_f64;

/// Compute run step rate (env steps / wall-clock second) over the last `window_steps` (30_000)
/// of `(step, wall_time)` pairs. Falls back to `latest_fps` if history is insufficient.
pub fn compute_run_rate(
    step_times: &[(i64, f64)],
    latest_fps: Option<f64>,
    window_steps: i64,
) -> Option<f64> {
    if step_times.len() >= 2 {
        let (last_step, last_t) = *step_times.last().unwrap();
        let target_step = last_step - window_steps;
        // Find the point closest to (<=) target_step, or earliest point if span < window_steps.
        let mut anchor = step_times[0];
        for &(s, t) in step_times {
            if s <= target_step {
                anchor = (s, t);
            } else {
                break;
            }
        }
        let ds = last_step - anchor.0;
        let dt = last_t - anchor.1;
        if ds >= 2500 && dt > 5.0 {
            let rate = ds as f64 / dt;
            if rate.is_finite() && rate > 0.1 {
                return Some(rate);
            }
        }
    }
    latest_fps.filter(|v| v.is_finite() && *v > 0.1)
}

/// Compute remaining seconds for a single live run.
pub fn compute_run_eta(
    state: &str,
    step: i64,
    total_steps: i64,
    rate: Option<f64>,
    scoring_allowance_secs: f64,
    scoring_elapsed_secs: Option<f64>,
) -> Option<f64> {
    if state == "training" || state == "starting" {
        let rem_steps = (total_steps - step).max(0) as f64;
        let r = rate?;
        Some((rem_steps / r) + scoring_allowance_secs.max(0.0))
    } else if state.starts_with("scoring") {
        if scoring_allowance_secs > 0.0 {
            let elapsed = scoring_elapsed_secs.unwrap_or(0.0);
            Some((scoring_allowance_secs - elapsed).max(30.0))
        } else {
            Some(480.0) // 8-minute typical scoring time if no batch history
        }
    } else {
        None
    }
}

/// Median scoring allowance = median(`total_seconds - train_seconds`) over finished runs in batch.
pub fn batch_scoring_allowance(finished_pairs: &[(f64, f64)]) -> f64 {
    let diffs: Vec<f64> = finished_pairs
        .iter()
        .filter_map(|&(train_s, total_s)| {
            if total_s >= train_s && train_s > 0.0 {
                Some(total_s - train_s)
            } else {
                None
            }
        })
        .collect();
    median_f64(&diffs).unwrap_or(0.0)
}

/// Simulate queue execution across `slots` slots with 90s start gap (`queue.sh` SETTLE).
/// Returns total remaining seconds until the entire batch completes, or `None` if paused/nothing left.
pub fn simulate_batch_eta(
    paused: bool,
    slots: u32,
    running_etas: &[f64],
    queued_count: u32,
    finished_total_secs: &[f64],
    running_projected_total_secs: &[f64],
) -> Option<f64> {
    if paused {
        return None;
    }
    if running_etas.is_empty() && queued_count == 0 {
        return None;
    }
    let slots = slots.max(1) as usize;
    let mut slot_free_at: Vec<f64> = Vec::with_capacity(slots);

    // Fill slots with currently running runs (sorted by remaining ETA ascending).
    let mut run_rem: Vec<f64> = running_etas
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .collect();
    run_rem.sort_by(|a, b| a.total_cmp(b));

    for r in run_rem.iter().take(slots) {
        slot_free_at.push(*r);
    }
    while slot_free_at.len() < slots {
        slot_free_at.push(0.0);
    }
    // If more runs are live than SLOTS (e.g. SLOTS lowered live), keep track of max live ETA too.
    let mut max_finish = run_rem.iter().copied().fold(0.0f64, f64::max);

    if queued_count > 0 {
        let est_duration = median_f64(finished_total_secs).or_else(|| {
            let valid: Vec<f64> = running_projected_total_secs
                .iter()
                .copied()
                .filter(|v| v.is_finite() && *v > 0.0)
                .collect();
            if valid.is_empty() {
                None
            } else {
                Some(valid.iter().sum::<f64>() / valid.len() as f64)
            }
        })?;

        const START_GAP: f64 = 90.0;
        let mut last_launch = -START_GAP;

        for _ in 0..queued_count {
            // Find earliest free slot.
            let (idx, &free_t) = slot_free_at
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            let launch_t = free_t.max(last_launch + START_GAP);
            let finish_t = launch_t + est_duration;
            slot_free_at[idx] = finish_t;
            last_launch = launch_t;
            if finish_t > max_finish {
                max_finish = finish_t;
            }
        }
    }

    Some(max_finish)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_run_rate_and_eta() {
        let st = vec![
            (0, 1000.0),
            (10_000, 1200.0),
            (20_000, 1400.0),
            (40_000, 1800.0),
        ];
        let rate = compute_run_rate(&st, Some(40.0), 30_000).unwrap();
        // Anchor is (10_000, 1200.0), last is (40_000, 1800.0) -> 30000 / 600 = 50.0
        assert!((rate - 50.0).abs() < 1e-6);
        let eta = compute_run_eta("training", 40_000, 410_000, Some(rate), 480.0, None).unwrap();
        assert!((eta - (370_000.0 / 50.0 + 480.0)).abs() < 1e-6);
    }

    #[test]
    fn test_batch_simulation() {
        // 3 slots, 2 running (1000s, 2000s), 2 queued, each takes 3000s.
        // Slot 2 is free at 0 -> queued #1 launches at 0, finishes at 3000.
        // Slot 0 is free at 1000 -> queued #2 launches at 1000, finishes at 4000.
        let eta = simulate_batch_eta(false, 3, &[1000.0, 2000.0], 2, &[3000.0], &[]).unwrap();
        assert!((eta - 4000.0).abs() < 1e-6);
        assert!(simulate_batch_eta(true, 3, &[1000.0], 2, &[3000.0], &[]).is_none());
    }
}
