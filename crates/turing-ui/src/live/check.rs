//! `turing-ui --live-check`: connect to turingd with no window, load one run's chart
//! data, wait for two live messages, print what arrived, and exit (0 = all good).

use super::client::{Live, Status};
use gpui::App;
use std::time::{Duration, Instant};

pub fn run(app: gpui::Application) {
    app.run(|cx: &mut App| {
        let live = Live::start(cx);
        let t0 = Instant::now();
        cx.spawn(async move |cx| {
            let mut asked = false;
            let mut seq0 = None;
            loop {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                let done = live
                    .update(cx, |l, cx| {
                        if l.status == Status::Live && !asked {
                            if let Some(id) = l.model.runs.iter().find(|r| !r.is_past_attempt).map(|r| r.id.clone()) {
                                l.want_series(&id, cx);
                                asked = true;
                            }
                        }
                        let m = &l.model;
                        // Count live messages from the first snapshot on, not from before it arrived.
                        if l.status == Status::Live && m.seq > 0 && seq0.is_none() {
                            seq0 = Some(m.seq);
                        }
                        let seq = seq0.unwrap_or(u64::MAX - 10);
                        let loaded = m.series.values().next();
                        if l.status == Status::Live && loaded.is_some() && m.seq >= seq + 5 {
                            let s = loaded.unwrap();
                            println!("live-check: OK in {:.1} s", t0.elapsed().as_secs_f64());
                            println!("  batches {} · runs {} · seq {} (+{} live)", m.batches.len(), m.runs.len(), m.seq, m.seq - seq);
                            if let Some(sys) = &m.sys {
                                println!("  cthulhu: gpu {:?}% · {:?} °C · ram {:.1}/{:.1} GB", sys.gpu_util, sys.gpu_temp_c, sys.ram_used_gb.unwrap_or(0.), sys.ram_total_gb.unwrap_or(0.));
                            }
                            println!("  series: {} points × {} metrics, last step {:?}", s.steps.len(), s.metrics.len(), s.steps.last());
                            return Some(0);
                        }
                        if t0.elapsed() > Duration::from_secs(20) {
                            println!("live-check: FAILED after 20 s. status {:?}, runs {}, series {}, seq {}", l.status, m.runs.len(), m.series.len(), m.seq);
                            return Some(1);
                        }
                        None
                    });
                if let Some(code) = done {
                    std::process::exit(code);
                }
            }
        })
        .detach();
    });
}
