//! The v2 chart (commit d0d9478's style), now per pane and wired to the Runs selection:
//! control vs the arm Runs picked. 5 seeds per arm; per pixel column each seed's mean
//! over the column; band = min..max across seeds at 16 %, mean line 2 px over a 7 px
//! glow at 10 %; hover crosshair with ringed dots; step and Δ readout.

use crate::chart;
use crate::panes::PaneId;
use crate::shell::{ChartCache, PLOT_B, PLOT_L, PLOT_R, PLOT_T, Shell};
use crate::theme::*;
use crate::widgets::stroke_round;
use gpui::{AnyElement, Bounds, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, ScrollEvent, SharedString, canvas, div, fill, point, prelude::*, px, size};

impl Shell {
    pub(crate) fn render_chart(&self, id: PaneId, cx: &mut Context<Self>) -> impl IntoElement {
        let series = self.series.clone();
        let v = self.chart.view;
        let arms = [0usize, self.panes.sel.0.max(1)];
        let cache_cell = self.cache.clone();
        let hover = self.chart.hover.filter(|h| h.0 == id).map(|h| h.1);
        let cache = self.cache.borrow();
        let empty = ChartCache::default();
        let cc = cache.get(&id).unwrap_or(&empty);
        // labels are positioned from last frame's layout; the plot itself is exact
        let (w, hgt) = (f32::from(cc.plot.size.width), f32::from(cc.plot.size.height));
        let mono = |s: String, col: u32| div().font_family(MONO).text_size(px(11.)).text_color(c(col)).child(s);
        let mut labels: Vec<AnyElement> = vec![];
        if w > 10.0 {
            let step = chart::nice_step(v.span(), 5.0);
            let mut x = (v.x0 / step).ceil() * step;
            while x <= v.x1 {
                let fx = ((x - v.x0) / v.span()) as f32 * w;
                labels.push(div().absolute().left(px(PLOT_L + fx - 30.)).bottom(px(4.)).w(px(60.)).flex().justify_center().child(mono(chart::fmt_count(x), MUTE)).into_any_element());
                x += step;
            }
            let (lo, hi) = cc.y_range;
            if hi > lo {
                for i in 0..=3 {
                    let y = lo + (hi - lo) * i as f32 / 3.0;
                    let fy = (1.0 - i as f32 / 3.0) * hgt;
                    labels.push(div().absolute().left(px(0.)).top(px(PLOT_T + fy - 7.)).w(px(PLOT_L - 8.)).flex().justify_end().child(mono(format!("{:.2}", y), MUTE)).into_any_element());
                }
            }
            // arm names at the right end of each line, nudged apart if they collide
            let mut ys = [cc.end_y[0].unwrap_or(0.0), cc.end_y[1].unwrap_or(0.0)];
            if cc.end_y[0].is_some() && cc.end_y[1].is_some() && (ys[0] - ys[1]).abs() < 16.0 {
                let mid = (ys[0] + ys[1]) / 2.0;
                let up = if ys[1] < ys[0] { 1 } else { 0 };
                ys[up] = mid - 9.0;
                ys[1 - up] = mid + 9.0;
            }
            for k in 0..2 {
                if cc.end_y[k].is_none() {
                    continue;
                }
                labels.push(
                    div()
                        .absolute()
                        .right(px(PLOT_R + 2.))
                        .top(px(PLOT_T + ys[k] - 22.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(ARM_COL[k]))
                        .child(chart::ARMS[arms[k]])
                        .into_any_element(),
                );
            }
            // step and delta readout, top-left (the cursor's, else the view's end)
            let (step_at, vals) = match cc.hover {
                Some((s, v)) => (s, v),
                None => (v.x1, [Some(cc.end_v[0]), Some(cc.end_v[1])]),
            };
            let delta = match vals {
                [Some(a), Some(b)] => format!("Δ {}{:.3}", if b >= a { "+" } else { "−" }, (b - a).abs()),
                _ => String::new(),
            };
            labels.push(
                div()
                    .absolute()
                    .left(px(PLOT_L))
                    .top(px(2.))
                    .flex()
                    .gap(px(14.))
                    .font_family(MONO)
                    .text_size(px(12.))
                    .child(div().text_color(c(MUTE)).child(chart::fmt_count(step_at.round())))
                    .child(div().text_color(c(FG)).child(delta))
                    .into_any_element(),
            );
        }
        drop(cache);
        div()
            .id(SharedString::from(format!("chart-body-{id}")))
            .absolute()
            .size_full()
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, ev: &MouseDownEvent, _, cx| {
                    s.input();
                    if ev.click_count >= 2 {
                        s.chart.view = chart::View::default();
                        s.chart.drag = None;
                    } else {
                        s.chart.drag = Some((id, f32::from(ev.position.x), s.chart.view));
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |s, ev: &MouseMoveEvent, _, cx| {
                let Some(b) = s.cache.borrow().get(&id).map(|c| c.plot) else { return };
                let x = f32::from(ev.position.x) - f32::from(b.origin.x);
                let inside = x >= 0.0 && x <= f32::from(b.size.width) && ev.position.y >= b.origin.y - px(PLOT_T) && ev.position.y <= b.origin.y + b.size.height + px(PLOT_B);
                let h = if inside { Some((id, x)) } else { None };
                if h != s.chart.hover {
                    s.chart.hover = h;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(move |s, hovered: &bool, _, cx| {
                if !*hovered && s.chart.hover.is_some_and(|h| h.0 == id) {
                    s.chart.hover = None;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(move |s, ev: &ScrollEvent, _, cx| {
                let Some(b) = s.cache.borrow().get(&id).map(|c| c.plot) else { return };
                let dy = match ev.delta {
                    gpui::ScrollDelta::Pixels(p) => f32::from(p.y) / 40.0,
                    gpui::ScrollDelta::Lines(l) => l.y,
                };
                if dy == 0.0 {
                    return;
                }
                let frac = ((f32::from(ev.position.x) - f32::from(b.origin.x)) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0);
                s.chart.view.zoom_about(0.8f64.powf(dy as f64), frac as f64);
                s.input();
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, _, _| bounds,
                    move |bounds, _, window, _| {
                        let plot = Bounds {
                            origin: point(bounds.origin.x + px(PLOT_L), bounds.origin.y + px(PLOT_T)),
                            size: size(bounds.size.width - px(PLOT_L + PLOT_R), bounds.size.height - px(PLOT_T + PLOT_B)),
                        };
                        let mut cache = cache_cell.borrow_mut();
                        let cc = cache.entry(id).or_default();
                        cc.plot = plot;
                        if f32::from(plot.size.width) < 4.0 || f32::from(plot.size.height) < 4.0 {
                            return;
                        }
                        let pw = f32::from(plot.size.width).max(1.0) as usize;
                        let ph = f32::from(plot.size.height);
                        let ox = f32::from(plot.origin.x);
                        let oy = f32::from(plot.origin.y);
                        let (lo, hi) = chart::decimate(&series, v, pw, arms, &mut cc.cols);
                        let pad = (hi - lo).max(1e-3) * 0.04;
                        let (lo, hi) = (lo - pad, hi + pad);
                        cc.y_range = (lo, hi);
                        let ymap = |y: f32| oy + (1.0 - (y - lo) / (hi - lo)) * ph;
                        for i in 0..=3 {
                            let py = (oy + ph * i as f32 / 3.0).round();
                            window.paint_quad(fill(Bounds { origin: point(px(ox), px(py)), size: size(plot.size.width, px(1.)) }, ca(LINE, 0.7)));
                        }
                        let cols = &cc.cols;
                        let xs = |i: usize| ox + i as f32 + 0.5;
                        let nv = |k: usize| cols.iter().take_while(|c| c.arm[k].is_some()).count();
                        window.with_content_mask(Some(gpui::ContentMask { bounds: plot }), |window| {
                            for k in 0..2 {
                                let n = nv(k);
                                if n < 2 {
                                    continue;
                                }
                                let col = ARM_COL[k];
                                let at = |i: usize| cols[i].arm[k].unwrap();
                                let mut pb = PathBuilder::fill();
                                for i in 0..n {
                                    let p = point(px(xs(i)), px(ymap(at(i).1)));
                                    if i == 0 { pb.move_to(p) } else { pb.line_to(p) }
                                }
                                for i in (0..n).rev() {
                                    pb.line_to(point(px(xs(i)), px(ymap(at(i).0))));
                                }
                                pb.close();
                                if let Ok(path) = pb.build() {
                                    window.paint_path(path, ca(col, 0.16));
                                }
                                for (wid, alpha) in [(7.0, 0.10), (2.0, 1.0)] {
                                    let mut pb = stroke_round(wid);
                                    for i in 0..n {
                                        let p = point(px(xs(i)), px(ymap(at(i).2)));
                                        if i == 0 { pb.move_to(p) } else { pb.line_to(p) }
                                    }
                                    if let Ok(path) = pb.build() {
                                        window.paint_path(path, ca(col, alpha));
                                    }
                                }
                            }
                        });
                        let n = cols.len();
                        let mut end_y = [None; 2];
                        let mut end_v = [0.0; 2];
                        for k in 0..2 {
                            let m = nv(k);
                            if m > 0 {
                                let val = cols[m - 1].arm[k].unwrap().2;
                                end_y[k] = Some(ymap(val) - oy);
                                end_v[k] = val;
                            }
                        }
                        let mut hv = None;
                        if n > 0 {
                            if let Some(hx) = hover {
                                let i = (hx.max(0.0) as usize).min(n - 1);
                                let x = xs(i).round() + 0.5;
                                window.paint_quad(fill(Bounds { origin: point(px(x - 0.5), px(oy)), size: size(px(1.), px(ph)) }, ca(FG, 0.4)));
                                let mut vals = [None; 2];
                                for k in 0..2 {
                                    if let Some((_, _, val)) = cols[i].arm[k] {
                                        vals[k] = Some(val);
                                        let y = ymap(val);
                                        window.paint_quad(fill(Bounds { origin: point(px(x - 5.5), px(y - 5.5)), size: size(px(11.), px(11.)) }, c(PANE)).corner_radii(px(5.5)));
                                        window.paint_quad(fill(Bounds { origin: point(px(x - 3.5), px(y - 3.5)), size: size(px(7.), px(7.)) }, c(ARM_COL[k])).corner_radii(px(3.5)));
                                    }
                                }
                                hv = Some((v.x0 + (i as f64 + 0.5) * v.span() / n as f64, vals));
                            }
                        }
                        cc.end_y = end_y;
                        cc.end_v = end_v;
                        cc.hover = hv;
                    },
                )
                .size_full(),
            )
            .children(labels)
    }
}
