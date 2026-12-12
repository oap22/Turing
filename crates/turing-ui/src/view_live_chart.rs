//! The Chart pane on turingd's data (ADR 0013 decision 3): eval score against step, one mean
//! line per variant of the picked run's batch with a light band for its seeds, the picked
//! run's variant highlighted. Hover shows each variant's value at that step.
//! The demo Chart (view_chart.rs) stays for benches and screenshots.

use crate::live::model::RunId;
use crate::live::view::{VariantLine, chart_runs, chart_variants, runs_groups};
use crate::panes::{Kind, PaneId};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{AnyElement, Bounds, Context, MouseMoveEvent, PathBuilder, Pixels, SharedString, canvas, div, fill, point, prelude::*, px, size};

/// The metric the Chart shows (`series.bin` key).
pub const KEY: &str = "episode/eval_score";
const BUCKETS: usize = 120;
const PL: f32 = 46.;
const PR: f32 = 12.;
const PT: f32 = 8.;
const PB: f32 = 22.;

/// One colour per variant, from the theme's bright ANSI colours.
fn variant_col(i: usize) -> u32 {
    ANSI[[12, 11, 10, 13, 14, 9, 3, 6][i % 8]]
}

/// Pick, from each line, the value at bucket `b` (NaN when that variant has none there).
fn at(v: &VariantLine, b: usize) -> f64 {
    v.mean.get(b).copied().unwrap_or(f64::NAN)
}

/// The value nearest to bucket `b` (evals are sparser than buckets, so most buckets are empty).
fn near(v: &VariantLine, b: usize) -> Option<f64> {
    (0..v.mean.len()).filter(|&i| at(v, i).is_finite()).min_by_key(|&i| i.abs_diff(b)).map(|i| at(v, i))
}

impl Shell {
    /// The run a live run pane follows (PANES.md: the nearest Runs pane): the pick in a Runs
    /// pane of its section, else the first run the Runs pane lists.
    pub(crate) fn live_pick(&self, id: PaneId, cx: &gpui::App) -> Option<RunId> {
        if let Some(sec) = self.panes.section_of(id) {
            let mut ids = vec![];
            crate::panes::Panes::leaves(&self.panes.sections[sec].root, &mut ids);
            for p in ids {
                if self.panes.panes.get(&p).is_some_and(|x| x.kind == Kind::Runs) {
                    if let Some(r) = self.run_pick.get(&p) {
                        return Some(r.clone());
                    }
                }
            }
        }
        let live = self.live.as_ref()?;
        runs_groups(&live.read(cx).model).first()?.rows.first().map(|r| r.id.clone())
    }

    pub(crate) fn render_chart_live(&self, id: PaneId, machine: usize, cx: &mut Context<Self>) -> AnyElement {
        let note = |t: String| div().absolute().size_full().flex().items_center().justify_center().text_color(c(MUTE)).child(t).into_any_element();
        let name = crate::data::mname(machine);
        let Some(live) = self.live.clone() else { return note(format!("No Turing server on {name}")) };
        if Some(machine) != crate::data::machine_index("cthulhu") {
            return note(format!("No Turing server on {name}"));
        }
        let Some(pick) = self.live_pick(id, cx) else {
            use crate::live::client::Status;
            return note(match &live.read(cx).status {
                Status::Connecting => format!("Connecting to {name}…"),
                Status::Offline(_) => format!("{name} is offline · retrying"),
                Status::Live => format!("No runs on {name}"),
            });
        };
        let (lines, run_name, missing) = {
            let l = live.read(cx);
            let missing: Vec<RunId> = chart_runs(&l.model, &pick).into_iter().filter(|r| !l.model.series.contains_key(r)).collect();
            let run_name = l.model.run(&pick).map(|r| r.name.clone()).unwrap_or_default();
            (chart_variants(&l.model, &pick, KEY, BUCKETS), run_name, missing)
        };
        // `want_series` asks once per snapshot, so a refetched snapshot loads the data again.
        if !missing.is_empty() {
            live.update(cx, |l, cx| missing.iter().for_each(|r| l.want_series(r, cx)));
        }
        if lines.is_empty() {
            return note(format!("No eval score yet for {run_name}"));
        }

        let hover = self.live_hover.filter(|(p, _)| *p == id).map(|(_, b)| b);
        let last = |v: &VariantLine| (0..v.mean.len()).rev().map(|b| at(v, b)).find(|x| x.is_finite());
        let legend = lines.iter().enumerate().map(|(i, v)| {
            let val = match hover {
                Some(b) => near(v, b),
                None => last(v),
            };
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .opacity(if v.picked { 1.0 } else { 0.75 })
                .child(div().size(px(8.)).rounded(px(2.)).bg(c(variant_col(i))))
                .child(div().text_color(c(if v.picked { FG } else { MUTE })).child(format!("{} ×{}", v.variant, v.seeds)))
                .child(div().font_family(MONO).text_color(c(MUTE)).child(val.map(|x| format!("{x:.2}")).unwrap_or_else(|| "—".into())))
        }).collect::<Vec<_>>();
        let xmax = lines.iter().filter_map(|v| v.xs.last().copied()).fold(0.0, f64::max);
        let (ylo, yhi) = {
            let vals = lines.iter().flat_map(|v| v.lo.iter().chain(v.hi.iter())).copied().filter(|x| x.is_finite());
            let (lo, hi) = vals.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
            let pad = ((hi - lo).abs() * 0.06).max(0.5);
            (lo - pad, hi + pad)
        };
        let mono = |s: String| div().font_family(MONO).text_size(px(10.5)).text_color(c(MUTE)).child(s);
        let hover_step = hover.map(|b| xmax * (b + 1) as f64 / BUCKETS as f64);
        let cache = self.cache.clone();
        let plot = canvas(
            move |bounds, _, _| bounds,
            move |bounds: Bounds<Pixels>, _, window, _| {
                let plot = Bounds {
                    origin: point(bounds.origin.x + px(PL), bounds.origin.y + px(PT)),
                    size: size(bounds.size.width - px(PL + PR), bounds.size.height - px(PT + PB)),
                };
                cache.borrow_mut().entry(id).or_default().plot = plot;
                let (ox, oy) = (f32::from(plot.origin.x), f32::from(plot.origin.y));
                let (pw, ph) = (f32::from(plot.size.width), f32::from(plot.size.height));
                if pw < 8. || ph < 8. {
                    return;
                }
                let xmap = |x: f64| ox + (x / xmax) as f32 * pw;
                let ymap = |y: f64| oy + (1.0 - ((y - ylo) / (yhi - ylo)) as f32) * ph;
                for f in [0.0, 0.5, 1.0] {
                    window.paint_quad(fill(Bounds { origin: point(px(ox), px(oy + ph * f)), size: size(px(pw), px(1.)) }, ca(LINE, 0.6)));
                }
                // The buckets with data, joined: evals come every ~10k steps, buckets are finer.
                let segments = |v: &VariantLine| vec![(0..v.mean.len()).filter(|&b| at(v, b).is_finite()).collect::<Vec<usize>>()];
                // Others first, the picked variant on top.
                let mut order: Vec<usize> = (0..lines.len()).collect();
                order.sort_by_key(|&i| lines[i].picked);
                for i in order {
                    let v = &lines[i];
                    let col = variant_col(i);
                    for seg in segments(v) {
                        if seg.len() >= 2 && v.seeds > 1 {
                            let mut pb = PathBuilder::fill();
                            for (k, &b) in seg.iter().enumerate() {
                                let p = point(px(xmap(v.xs[b])), px(ymap(v.hi[b])));
                                if k == 0 { pb.move_to(p) } else { pb.line_to(p) }
                            }
                            for &b in seg.iter().rev() {
                                pb.line_to(point(px(xmap(v.xs[b])), px(ymap(v.lo[b]))));
                            }
                            pb.close();
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, ca(col, if v.picked { 0.16 } else { 0.06 }));
                            }
                        }
                        if seg.len() >= 2 {
                            let mut pb = PathBuilder::stroke(px(if v.picked { 2.0 } else { 1.25 }));
                            for (k, &b) in seg.iter().enumerate() {
                                let p = point(px(xmap(v.xs[b])), px(ymap(v.mean[b])));
                                if k == 0 { pb.move_to(p) } else { pb.line_to(p) }
                            }
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, ca(col, if v.picked { 1.0 } else { 0.55 }));
                            }
                        }
                    }
                }
                if let Some(x) = hover_step {
                    let x = xmap(x);
                    window.paint_quad(fill(Bounds { origin: point(px(x - 0.5), px(oy)), size: size(px(1.), px(ph)) }, ca(FG, 0.35)));
                }
            },
        )
        .absolute()
        .size_full();
        let labels = div()
            .absolute()
            .size_full()
            .child(div().absolute().left(px(0.)).top(px(PT - 6.)).w(px(PL - 6.)).flex().justify_end().child(mono(format!("{yhi:.1}"))))
            .child(div().absolute().left(px(0.)).bottom(px(PB - 6.)).w(px(PL - 6.)).flex().justify_end().child(mono(format!("{ylo:.1}"))))
            .child(div().absolute().left(px(PL)).bottom(px(3.)).child(mono("0".into())))
            .child(div().absolute().right(px(PR)).bottom(px(3.)).child(mono(match hover_step {
                Some(s) => format!("step {}", crate::chart::fmt_count(s)),
                None => crate::chart::fmt_count(xmax),
            })));
        div()
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(14.))
                    .gap_y(px(2.))
                    .px(px(10.))
                    .pt(px(4.))
                    .pb(px(6.))
                    .text_size(px(11.5))
                    .child(div().text_color(c(MUTE)).child(format!("eval score · {run_name}")))
                    .children(legend),
            )
            .child(
                div()
                    .id(SharedString::from(format!("livechart-{id}")))
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                        let plot = s.cache.borrow().get(&id).map(|c| c.plot);
                        let Some(plot) = plot else { return };
                        let fx = (f32::from(e.position.x - plot.origin.x) / f32::from(plot.size.width).max(1.)).clamp(0., 1.);
                        let b = ((fx * BUCKETS as f32).ceil() as usize).saturating_sub(1).min(BUCKETS - 1);
                        if s.live_hover != Some((id, b)) {
                            s.live_hover = Some((id, b));
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(move |s, h: &bool, _, cx| {
                        if !*h && s.live_hover.is_some_and(|(p, _)| p == id) {
                            s.live_hover = None;
                            cx.notify();
                        }
                    }))
                    .child(plot)
                    .child(labels),
            )
            .into_any_element()
    }
}
