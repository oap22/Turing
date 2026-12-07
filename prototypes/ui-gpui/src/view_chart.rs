//! The v2 chart (commit d0d9478's style), now per pane and wired to the Runs selection:
//! control vs the arm Runs picked. 5 seeds per arm; per pixel column each seed's mean
//! over the column; band = min..max across seeds at 16 %, mean line 2 px over a 7 px
//! glow at 10 %; hover crosshair with ringed dots; step and Δ readout.

use crate::chart;
use crate::panes::PaneId;
use crate::shell::{ChartCache, PLOT_B, PLOT_L, PLOT_R, PLOT_T, Shell};
use crate::sized::Sz;
use crate::theme::*;
use crate::widgets::stroke_round;
use gpui::{AnyElement, Bounds, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, ScrollEvent, SharedString, canvas, div, fill, point, prelude::*, px, size};

impl Shell {
    /// PANES.md: S is lines and bands with end values; M the v2 chart; L adds a legend with a
    /// seeds toggle, a readout table under the plot and more ticks.
    pub(crate) fn render_chart(&self, id: PaneId, sz: Sz, run: (usize, usize), cx: &mut Context<Self>) -> AnyElement {
        let series = self.series.clone();
        let v = self.chart.view;
        let arms = [0usize, run.0.max(1)];
        let small = sz == Sz::S;
        let large = sz == Sz::L;
        let seeds_on = large && self.chart_seeds;
        let (pl, pr, pt, pb) = if small { (8., 60., 10., 8.) } else { (PLOT_L, PLOT_R, PLOT_T, PLOT_B) };
        let ny = if large { 6 } else { 3 };
        let cache_cell = self.cache.clone();
        let step_t = self.step_t;
        let cache = self.cache.borrow();
        let empty = ChartCache::default();
        let cc = cache.get(&id).unwrap_or(&empty);
        // labels are positioned from last frame's layout; the plot itself is exact
        let (w, hgt) = (f32::from(cc.plot.size.width), f32::from(cc.plot.size.height));
        let mono = |s: String, col: u32| div().font_family(MONO).text_size(px(11.)).text_color(c(col)).child(s);
        let mut labels: Vec<AnyElement> = vec![];
        if w > 10.0 && small {
            // S: one value label at the end of each line
            let mut ys = [cc.end_y[0].unwrap_or(0.0), cc.end_y[1].unwrap_or(0.0)];
            if (ys[0] - ys[1]).abs() < 16.0 {
                let mid = (ys[0] + ys[1]) / 2.0;
                let up = if ys[1] < ys[0] { 1 } else { 0 };
                ys[up] = mid - 8.0;
                ys[1 - up] = mid + 8.0;
            }
            for k in 0..2 {
                if cc.end_y[k].is_some() {
                    labels.push(div().absolute().right(px(4.)).top(px(pt + ys[k] - 8.)).child(mono(format!("{:.3}", cc.end_v[k]), ARM_COL[k])).into_any_element());
                }
            }
        }
        if w > 10.0 && !small {
            let step = chart::nice_step(v.span(), if large { 10.0 } else { 5.0 });
            let mut x = (v.x0 / step).ceil() * step;
            while x <= v.x1 {
                let fx = ((x - v.x0) / v.span()) as f32 * w;
                labels.push(div().absolute().left(px(pl + fx - 30.)).bottom(px(4.)).w(px(60.)).flex().justify_center().child(mono(chart::fmt_count(x), MUTE)).into_any_element());
                x += step;
            }
            let (lo, hi) = cc.y_range;
            if hi > lo {
                for i in 0..=ny {
                    let y = lo + (hi - lo) * i as f32 / ny as f32;
                    let fy = (1.0 - i as f32 / ny as f32) * hgt;
                    labels.push(div().absolute().left(px(0.)).top(px(pt + fy - 7.)).w(px(pl - 8.)).flex().justify_end().child(mono(format!("{:.2}", y), MUTE)).into_any_element());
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
                        .right(px(pr + 2.))
                        .top(px(pt + ys[k] - 22.))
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
                    .left(px(pl))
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
        // L: the readout table, at the cursor's step (or the view's end)
        let table = large.then(|| {
            let step_at = cc.hover.map(|h| h.0).unwrap_or(v.x1);
            let win = (v.span() / w.max(1.0) as f64 * 2.0).max(1.0);
            let row = |name: String, col: u32, cells: [String; 4], head: bool| {
                let cell = |t: String| div().w(px(92.)).flex().justify_end().font_family(MONO).text_size(px(if head { 11. } else { 12. })).child(t);
                div()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .text_color(c(if head { MUTE } else { FG }))
                    .when(head, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(div().w(px(120.)).flex().items_center().gap(px(8.)).when(!head, |d| d.child(div().size(px(8.)).rounded(px(4.)).bg(c(col)))).child(name))
                    .children(cells.map(cell))
            };
            let mut t = div()
                .flex_none()
                .mx(px(pl))
                .mb(px(8.))
                .pt(px(6.))
                .border_t_1()
                .border_color(c(LINE))
                .flex()
                .flex_col()
                .child(row(format!("at {}", chart::fmt_count(step_at.round())), MUTE, ["MEAN".into(), "MIN".into(), "MAX".into(), "Δ".into()], true));
            let mut base = None;
            for k in 0..2 {
                let arm = arms[k];
                let b = (step_at as usize).min(chart::len(arm));
                if (step_at as usize) > chart::len(arm) + win as usize {
                    t = t.child(row(chart::ARMS[arm].into(), ARM_COL[k], ["—".into(), "—".into(), "—".into(), "not there yet".into()], false));
                    continue;
                }
                let a = b.saturating_sub(win as usize);
                let ys: Vec<f32> = (0..chart::SEEDS).map(|s| series.mean(arm, s, a, b.max(a + 1))).collect();
                let m = ys.iter().sum::<f32>() / ys.len() as f32;
                let (mn, mx) = ys.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
                let d = match base {
                    None => {
                        base = Some(m);
                        "—".to_string()
                    }
                    Some(b0) => format!("{}{:.3}", if m >= b0 { "+" } else { "−" }, (m - b0).abs()),
                };
                t = t.child(row(chart::ARMS[arm].into(), ARM_COL[k], [format!("{m:.3}"), format!("{mn:.3}"), format!("{mx:.3}"), d], false));
            }
            t
        });
        let legend = large.then(|| {
            let on = self.chart_seeds;
            div()
                .flex_none()
                .h(px(28.))
                .mx(px(pl))
                .flex()
                .items_center()
                .gap(px(16.))
                .children((0..2).map(|k| div().flex().items_center().gap(px(6.)).child(div().w(px(14.)).h(px(3.)).rounded(px(2.)).bg(c(ARM_COL[k])))
                    .child(div().text_size(px(12.)).child(chart::ARMS[arms[k]]))))
                .child(div().flex_1())
                .child(
                    div()
                        .id(SharedString::from(format!("seeds-{id}")))
                        .h(px(24.))
                        .px(px(10.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(c(LINE))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .cursor_pointer()
                        .when(on, |d| d.bg(ca(FG, 0.1)))
                        .hover(|s| s.bg(ca(FG, 0.06)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, cx| {
                                cx.stop_propagation();
                                s.input();
                                s.chart_seeds = !s.chart_seeds;
                                cx.notify();
                            }),
                        )
                        .child(div().size(px(8.)).rounded(px(2.)).border_1().border_color(c(MUTE)).when(on, |d| d.bg(c(FG))))
                        .child("seeds"),
                )
        });
        drop(cache);
        let plot_el = div()
            .id(SharedString::from(format!("chart-body-{id}")))
            .relative()
            .flex_1()
            .min_h(px(0.))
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
                if inside {
                    // CHT-08: hover sets the shared step; every chart's cursor eases to it
                    let v = s.chart.view;
                    let t = v.x0 + (x / f32::from(b.size.width).max(1.0)) as f64 * v.span();
                    s.step_t = Some(t.clamp(0.0, chart::N as f64));
                }
                if h != s.chart.hover || inside {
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
                            origin: point(bounds.origin.x + px(pl), bounds.origin.y + px(pt)),
                            size: size(bounds.size.width - px(pl + pr), bounds.size.height - px(pt + pb)),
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
                        // CHT-03: the range eases toward data min/max ± pad by 25 % per (60 Hz) frame
                        let pad = ((hi - lo).max(1e-3) * 0.04).min(0.01);
                        let (tlo, thi) = (lo - pad, hi + pad);
                        let now = web_time::Instant::now();
                        let dt = cc.last.map(|l| now.saturating_duration_since(l).as_secs_f32().min(0.064)).unwrap_or(0.0);
                        cc.last = Some(now);
                        let (mut lo, mut hi) = cc.yr.unwrap_or((tlo, thi));
                        if crate::motion::motion_off() {
                            (lo, hi) = (tlo, thi);
                        } else {
                            let k = 1.0 - 0.75f32.powf(dt * 60.0);
                            lo += (tlo - lo) * k;
                            hi += (thi - hi) * k;
                            if (tlo - lo).abs() < (thi - tlo) * 1e-3 && (thi - hi).abs() < (thi - tlo) * 1e-3 {
                                (lo, hi) = (tlo, thi);
                            } else {
                                window.request_animation_frame();
                            }
                        }
                        cc.yr = Some((lo, hi));
                        cc.y_range = (lo, hi);
                        // CHT-08: the cursor eases toward the shared step, k = 1 − exp(−dt / (focus × 0.9))
                        let cur = step_t.map(|t| {
                            let c0 = cc.cur.unwrap_or(t);
                            let tau = 0.120 * 0.9 * crate::motion::mult();
                            let c1 = if tau <= 0.0 { t } else { c0 + (t - c0) * (1.0 - (-(dt / tau) as f64).exp()) };
                            let c1 = if (t - c1).abs() < v.span() / pw.max(1) as f64 * 0.05 { t } else { c1 };
                            if c1 != t {
                                window.request_animation_frame();
                            }
                            c1
                        });
                        cc.cur = cur;
                        let hover = cur.and_then(|c| {
                            let x = ((c - v.x0) / v.span() * pw as f64) as f32;
                            (x >= 0.0 && x < pw as f32).then_some(x)
                        });
                        let ymap = |y: f32| oy + (1.0 - (y - lo) / (hi - lo)) * ph;
                        for i in 0..=ny {
                            if small {
                                break;
                            }
                            let py = (oy + ph * i as f32 / ny as f32).round();
                            window.paint_quad(fill(Bounds { origin: point(px(ox), px(py)), size: size(plot.size.width, px(1.)) }, ca(LINE, 0.7)));
                        }
                        let cols = &cc.cols;
                        let xs = |i: usize| ox + i as f32 + 0.5;
                        let nv = |k: usize| cols.iter().take_while(|c| c.arm[k].is_some()).count();
                        window.with_content_mask(Some(gpui::ContentMask { bounds: plot }), |window| {
                            if seeds_on {
                                // each seed as a thin line (column means straight from the prefix sums)
                                for k in 0..2 {
                                    let arm = arms[k];
                                    for seed in 0..chart::SEEDS {
                                        let mut pb = stroke_round(1.0);
                                        let mut started = false;
                                        for i in 0..pw {
                                            let a = v.x0 + i as f64 * v.span() / pw as f64;
                                            let b = a + v.span() / pw as f64;
                                            if a as usize >= chart::len(arm) {
                                                break;
                                            }
                                            let y = series.mean(arm, seed, a as usize, (b as usize).max(a as usize + 1));
                                            let p = point(px(xs(i)), px(ymap(y)));
                                            if started { pb.line_to(p) } else { pb.move_to(p); started = true }
                                        }
                                        if let Ok(path) = pb.build() {
                                            window.paint_path(path, ca(ARM_COL[k], 0.45));
                                        }
                                    }
                                }
                            }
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
            .children(labels);
        div().absolute().size_full().flex().flex_col().children(legend).child(plot_el).children(table).into_any_element()
    }
}
