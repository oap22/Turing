//! Live health rules (SPEC section 7.7) and task random baselines (docs/reading-runs.md).

use crate::adapters::HealthFlag;
use crate::config::HealthConfig;

/// Cited random policy baselines from `$WM/docs/reading-runs.md`.
pub fn random_baseline(task: &str) -> Option<f64> {
    match task {
        "atari_pong" => Some(-20.7),
        "atari_breakout" => Some(1.7),
        "atari_boxing" => Some(0.1),
        "metadrive_drive" => Some(14.8),
        "metaworld_reach" => Some(974.5),
        "metaworld_push" => Some(23.6),
        "metaworld_pick-place" => Some(6.0),
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct LogHealthCounters {
    pub has_traceback: bool,
    pub has_hydra_error: bool,
    pub has_env_worker_died: bool,
    pub eval_worker_dead_count: u32,
    pub recompile_count: u32,
    pub recompile_limit_count: u32,
    pub cudagraph_skip_count: u32,
}

impl LogHealthCounters {
    pub fn scan_line(&mut self, line: &str) {
        if line.contains("Traceback (most recent call last):") {
            self.has_traceback = true;
        }
        if line.contains("Error executing job with overrides") {
            self.has_hydra_error = true;
        }
        if line.contains("EnvWorkerDied") {
            self.has_env_worker_died = true;
        }
        if line.contains("!!! EVAL ENV WORKER DEAD") {
            self.eval_worker_dead_count += 1;
        }
        if line.contains("Recompiling function") {
            self.recompile_count += 1;
        }
        if line.contains("recompile_limit") && line.contains("hit config.") {
            self.recompile_limit_count += 1;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("skipping cudagraphs")
            || lower.contains("cudagraph partition")
            || lower.contains("unable to hit fast path of cudagraphs")
        {
            self.cudagraph_skip_count += 1;
        }
    }
}

#[derive(Debug, Clone)]
pub struct HealthInput<'a> {
    pub state: &'a str,
    pub task: Option<&'a str>,
    pub train_or_fps_non_finite: Option<(i64, String)>,
    pub other_non_finite: Option<(i64, String)>,
    pub grad_scale_last: Option<f64>,
    pub grad_scale_median: Option<f64>,
    pub has_training_line_after_first: bool,
    pub has_finite_loss_image: bool,
    pub has_open_loop_clip: bool,
    pub eval_worker_restarts_max: f64,
    pub eval_scores: &'a [f64],
    pub run_fps_median: Option<f64>,
    pub sibling_fps_median: Option<f64>,
    pub log_counters: &'a LogHealthCounters,
    pub attempts: u32,
    pub resumed: bool,
    pub exit_train: Option<i32>,
    pub exit_health: Option<i32>,
    pub scorer_bad_exits: Vec<(&'static str, i32)>,
    pub last_metric_age_secs: Option<f64>,
    pub post_log_age_secs: Option<f64>,
    pub process_died: bool,
    pub cfg: &'a HealthConfig,
}

pub fn evaluate_health(inp: &HealthInput<'_>) -> Vec<HealthFlag> {
    let mut flags = Vec::new();

    if let Some((step, ref key)) = inp.train_or_fps_non_finite {
        flags.push(HealthFlag {
            sev: "red".into(),
            code: "nan_train".into(),
            msg: format!("non-finite {key} at step {step}"),
            count: None,
        });
    } else if let Some((step, ref key)) = inp.other_non_finite {
        flags.push(HealthFlag {
            sev: "red".into(),
            code: "nan_other".into(),
            msg: format!("non-finite {key} at step {step}"),
            count: None,
        });
    }

    if let Some(last_gs) = inp.grad_scale_last {
        let collapsed = last_gs <= 1.0
            || inp
                .grad_scale_median
                .map(|m| m > 0.0 && last_gs < m / 1000.0)
                .unwrap_or(false);
        if collapsed {
            flags.push(HealthFlag {
                sev: "red".into(),
                code: "grad_scale".into(),
                msg: format!("grad_scale collapsed ({last_gs:.1})"),
                count: None,
            });
        }
    }

    if inp.has_training_line_after_first {
        if !inp.has_finite_loss_image {
            flags.push(HealthFlag {
                sev: "red".into(),
                code: "no_image_loss".into(),
                msg: "no finite train/loss/image".into(),
                count: None,
            });
        }
        if !inp.has_open_loop_clip {
            flags.push(HealthFlag {
                sev: "red".into(),
                code: "no_open_loop".into(),
                msg: "no open_loop clip logged".into(),
                count: None,
            });
        }
    }

    if inp.eval_worker_restarts_max > 0.0 {
        flags.push(HealthFlag {
            sev: "amber".into(),
            code: "eval_restarts".into(),
            msg: format!("eval worker restarts ({:.0})", inp.eval_worker_restarts_max),
            count: Some(inp.eval_worker_restarts_max as u32),
        });
    }

    if inp.eval_scores.len() >= 3 {
        if let Some(task) = inp.task {
            if let Some(base) = random_baseline(task) {
                let n = inp.eval_scores.len();
                let mean3 = (inp.eval_scores[n - 3] + inp.eval_scores[n - 2] + inp.eval_scores[n - 1])
                    / 3.0;
                if mean3 <= base {
                    flags.push(HealthFlag {
                        sev: "amber".into(),
                        code: "below_random".into(),
                        msg: format!("last 3 eval mean {mean3:.1} <= random {base:.1}"),
                        count: None,
                    });
                }
            }
        }
    }

    if let (Some(rf), Some(sf)) = (inp.run_fps_median, inp.sibling_fps_median) {
        if sf > 0.0 && ((rf - sf).abs() / sf) > 0.30 {
            flags.push(HealthFlag {
                sev: "amber".into(),
                code: "fps_outlier".into(),
                msg: format!("median fps {rf:.1} deviates >30% from batch {sf:.1}"),
                count: None,
            });
        }
    }

    if inp.log_counters.has_traceback
        || inp.log_counters.has_hydra_error
        || inp.log_counters.has_env_worker_died
    {
        let mut reasons = Vec::new();
        if inp.log_counters.has_traceback {
            reasons.push("Traceback");
        }
        if inp.log_counters.has_hydra_error {
            reasons.push("Hydra error");
        }
        if inp.log_counters.has_env_worker_died {
            reasons.push("EnvWorkerDied");
        }
        flags.push(HealthFlag {
            sev: "red".into(),
            code: "log_error".into(),
            msg: format!("log error: {}", reasons.join(", ")),
            count: None,
        });
    }

    if inp.log_counters.eval_worker_dead_count > 0 {
        flags.push(HealthFlag {
            sev: "amber".into(),
            code: "eval_worker_dead".into(),
            msg: "eval env worker dead".into(),
            count: Some(inp.log_counters.eval_worker_dead_count),
        });
    }
    if inp.log_counters.recompile_count > 0 {
        flags.push(HealthFlag {
            sev: "amber".into(),
            code: "recompiles".into(),
            msg: "torch recompiles".into(),
            count: Some(inp.log_counters.recompile_count),
        });
    }
    if inp.log_counters.recompile_limit_count > 0 {
        flags.push(HealthFlag {
            sev: "amber".into(),
            code: "recompile_limit".into(),
            msg: "recompile limit hit".into(),
            count: Some(inp.log_counters.recompile_limit_count),
        });
    }
    if inp.log_counters.cudagraph_skip_count > 0 {
        flags.push(HealthFlag {
            sev: "amber".into(),
            code: "cudagraph_skip".into(),
            msg: "CUDA graph skip".into(),
            count: Some(inp.log_counters.cudagraph_skip_count),
        });
    }

    if inp.state == "done-warn" || inp.state == "done-clean" || inp.state == "done" {
        if inp.attempts >= 2 {
            flags.push(HealthFlag {
                sev: "amber".into(),
                code: "retried".into(),
                msg: format!("completed on attempt {}", inp.attempts),
                count: Some(inp.attempts),
            });
        }
        if inp.resumed {
            flags.push(HealthFlag {
                sev: "amber".into(),
                code: "resumed".into(),
                msg: "resumed from checkpoint".into(),
                count: None,
            });
        }
        if inp.exit_health == Some(3) {
            flags.push(HealthFlag {
                sev: "amber".into(),
                code: "exit_health".into(),
                msg: "health.py aborted (exit 3)".into(),
                count: None,
            });
        }
        for (name, code) in &inp.scorer_bad_exits {
            flags.push(HealthFlag {
                sev: "amber".into(),
                code: format!("scorer_{name}"),
                msg: format!("{name} exited {code}"),
                count: None,
            });
        }
    }

    if inp.state == "training" {
        if let Some(age) = inp.last_metric_age_secs {
            if age > inp.cfg.stall_red_secs as f64 {
                flags.push(HealthFlag {
                    sev: "red".into(),
                    code: "stalled".into(),
                    msg: format!("stalled: no metrics for {:.0}m", age / 60.0),
                    count: None,
                });
            } else if age > inp.cfg.stall_amber_secs as f64 {
                flags.push(HealthFlag {
                    sev: "amber".into(),
                    code: "stalled".into(),
                    msg: format!("slow: no metrics for {:.0}m", age / 60.0),
                    count: None,
                });
            }
        }
    } else if inp.state.starts_with("scoring") {
        if let Some(age) = inp.post_log_age_secs {
            if age > inp.cfg.scoring_stall_amber_secs as f64 {
                flags.push(HealthFlag {
                    sev: "amber".into(),
                    code: "scoring_stalled".into(),
                    msg: format!("scoring quiet for {:.0}m", age / 60.0),
                    count: None,
                });
            }
        }
    }

    if inp.process_died {
        flags.push(HealthFlag {
            sev: "red".into(),
            code: "process_died".into(),
            msg: "process died".into(),
            count: None,
        });
    }

    flags
}

pub fn median_f64(vals: &[f64]) -> Option<f64> {
    let mut clean: Vec<f64> = vals.iter().copied().filter(|v| v.is_finite()).collect();
    if clean.is_empty() {
        return None;
    }
    clean.sort_by(|a, b| a.total_cmp(b));
    let mid = clean.len() / 2;
    if clean.len() % 2 == 1 {
        Some(clean[mid])
    } else {
        Some((clean[mid - 1] + clean[mid]) * 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_health_rules_nan_grad_scale_and_stall() {
        let cfg = HealthConfig::default();
        let lc = LogHealthCounters::default();
        let evals = [-21.0, -21.0, -20.8];
        let flags = evaluate_health(&HealthInput {
            state: "training",
            task: Some("atari_pong"),
            train_or_fps_non_finite: Some((5000, "train/loss/image".into())),
            grad_scale_last: Some(1.0),
            grad_scale_median: Some(64.0),
            has_training_line_after_first: true,
            has_finite_loss_image: true,
            has_open_loop_clip: true,
            eval_scores: &evals,
            last_metric_age_secs: Some(950.0),
            post_log_age_secs: None,
            other_non_finite: None,
            eval_worker_restarts_max: 0.0,
            run_fps_median: None,
            sibling_fps_median: None,
            attempts: 1,
            resumed: false,
            exit_train: None,
            exit_health: None,
            scorer_bad_exits: Vec::new(),
            process_died: false,
            log_counters: &lc,
            cfg: &cfg,
        });
        assert!(flags.iter().any(|f| f.code == "nan_train" && f.sev == "red"));
        assert!(flags.iter().any(|f| f.code == "grad_scale" && f.sev == "red"));
        assert!(flags.iter().any(|f| f.code == "below_random" && f.sev == "amber"));
        assert!(flags.iter().any(|f| f.code == "stalled" && f.sev == "red"));
    }
}
