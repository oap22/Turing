//! Pane bodies: Health, Runs, btop and the fake Terminal (Chart is in view_chart.rs).

use crate::data::{self, NAMES};
use crate::panes::{Kind, PaneId, prompt, seg};
use crate::shell::{BKey, Shell};
use crate::theme::*;
use crate::widgets::{ring, sparkline, styled_line};
use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, relative};

impl Shell {
    /// The mockup's `drawHealth` (hero ring + 3 rows, top jobs, footer). Below 330 px wide the
    /// ring hides and its metric becomes the first row, like the mockup's container query.
    pub(crate) fn render_health(&self, machine: usize, w: f32) -> impl IntoElement {
        let m = &self.machines[machine];
        let wide = w > 330.0;
        let h0 = &m.m[0];
        let hf = (h0.val / h0.max).min(1.0);
        let row = |i: usize| {
            let x = &m.m[i];
            let f = (x.val / x.max).min(1.0);
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).whitespace_nowrap().overflow_hidden().child(x.name))
                                .child(div().text_size(px(11.5)).text_color(c(MUTE)).whitespace_nowrap().overflow_hidden().text_ellipsis().child((x.detail)(x.val))),
                        )
                        .child(sparkline(m.hist[i].iter().copied().collect(), C3, 1.5).flex_basis(px(96.)).flex_shrink_1().min_w(px(40.)).h(px(24.)))
                        .child(
                            div()
                                .w(px(70.))
                                .flex_none()
                                .flex()
                                .justify_end()
                                .items_baseline()
                                .child(div().font_family(MONO).text_size(px(15.)).font_weight(FontWeight::MEDIUM).font_features(tnum()).child(format!("{}", x.val)))
                                .child(div().ml(px(2.)).text_size(px(11.)).text_color(c(MUTE)).child(x.unit)),
                        ),
                )
                .child(div().h(px(3.)).w_full().rounded(px(2.)).bg(ca(FG, 0.06)).child(div().h_full().w(relative(f)).rounded(px(2.)).bg(c(data::lvl(f, x.name)))))
        };
        let hero = div()
            .relative()
            .size(px(104.))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(div().absolute().top_0().left_0().child(ring(hf, data::lvl(hf, h0.name), LINE, 104.)))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .child(div().font_family(MONO).text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(format!("{}", h0.val)))
                    .child(div().ml(px(1.)).text_size(px(12.)).text_color(c(MUTE)).child(h0.unit)),
            )
            .child(div().mt(px(4.)).text_size(px(11.5)).text_color(c(MUTE)).child(h0.name));
        let rows: Vec<_> = (if wide { 1 } else { 0 }..m.m.len()).map(row).collect();
        let cpu = h0.name.contains("CPU");
        let jobs = m.procs.iter().map(|(n, wh, p)| {
            div()
                .h(px(24.))
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(12.))
                .child(div().w(px(8.)).flex().justify_center().child(div().size(px(7.)).rounded(px(4.)).bg(c(if *p > 5.0 { RUN } else { OK }))))
                .child(div().flex_1().min_w(px(0.)).font_family(MONO).whitespace_nowrap().overflow_hidden().text_ellipsis().child(*n))
                .when(wide, |d| {
                    d.child(div().flex_1().min_w(px(0.)).text_color(c(MUTE)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(*wh))
                        .child(div().w(px(56.)).h(px(4.)).rounded(px(2.)).bg(ca(FG, 0.06)).child(div().h_full().w(relative(p / 100.0)).rounded(px(2.)).bg(c(C3))))
                })
                .child(div().w(px(40.)).flex().justify_end().font_family(MONO).text_color(c(MUTE)).child(format!("{p}%")))
        });
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom(px(28.))
                    .px(px(14.))
                    .pt(px(6.))
                    .pb(px(4.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(14.))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(20.))
                            .when(wide, |d| d.child(hero))
                            .child(div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(10.)).children(rows)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .mb(px(4.))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c(MUTE))
                                    .whitespace_nowrap()
                                    .child(if cpu { "TOP JOBS · SHARE OF CPU" } else { "TOP JOBS · SHARE OF GPU" })
                                    .child(div().flex_1().h(px(1.)).bg(c(LINE))),
                            )
                            .children(jobs),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(14.))
                    .right(px(10.))
                    .bottom(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(c(MUTE))
                    .whitespace_nowrap()
                    .child(div().size(px(7.)).rounded(px(4.)).bg(c(OK)))
                    .child(format!("Healthy · {} · up {}", m.jobs, m.up))
                    .child(div().flex_1())
                    .child(div().font_family(MONO).overflow_hidden().text_ellipsis().child(format!("{} · {}", h0.name, (h0.detail)(h0.val)))),
            )
    }

    /// The mockup's `drawRuns`. Clicking a cthulhu row selects that arm and seed; the Chart follows.
    /// Real data from turingd, or demo data (benches, shots)?
    pub(crate) fn is_live(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        return self.live.is_some();
        #[cfg(target_family = "wasm")]
        return false;
    }

    /// The Runs pane on turingd's data (ADR 0013): grouped by batch; a status dot, the name,
    /// the eval score, and a progress bar only while running. Hover shows step, ETA and fps.
    pub(crate) fn render_runs_live(&self, id: PaneId, machine: usize, cx: &mut Context<Self>) -> AnyElement {
        use crate::live::view::{RunState, runs_groups};
        let note = |t: String| div().absolute().size_full().flex().items_center().justify_center().text_color(c(MUTE)).child(t).into_any_element();
        #[cfg(not(target_os = "macos"))]
        let name = data::mname(machine);
        #[cfg(target_os = "macos")]
        let name = self.dashboard_name(cx);
        #[cfg(target_family = "wasm")]
        return note(format!("No Turing server on {name}"));
        #[cfg(not(target_family = "wasm"))]
        {
            use crate::live::client::Status;
            let Some(live) = self.live.as_ref() else { return note(format!("No Turing server on {name}")) };
            if Some(machine) != data::machine_index("cthulhu") {
                return note(format!("No Turing server on {name}"));
            }
            let (groups, status) = {
                let l = live.read(cx);
                (runs_groups(&l.model), l.status.clone())
            };
            if groups.is_empty() {
                return note(match status {
                    Status::Connecting => format!("Connecting to {name}…"),
                    Status::Offline(why) => format!("{name} is not reachable · {why}"),
                    Status::Live => format!("No runs on {name}"),
                });
            }
            let pick = self.run_pick.get(&id).cloned();
            let mut list = div()
                .id(SharedString::from(format!("liveruns-{id}")))
                .absolute()
                .size_full()
                .overflow_y_scroll()
                .px(px(6.))
                .pt(px(2.))
                .pb(px(8.))
                .flex()
                .flex_col();
            if let Status::Offline(why) = &status {
                list = list.child(div().px(px(8.)).py(px(4.)).text_size(px(11.5)).text_color(c(WAIT)).child(format!("Reconnecting · {why}")));
            }
            for (gi, g) in groups.into_iter().enumerate() {
                list = list.child(
                    div()
                        .flex_none()
                        .px(px(8.))
                        .pt(px(if gi == 0 { 4. } else { 12. }))
                        .pb(px(4.))
                        .text_size(px(11.))
                        .text_color(c(MUTE))
                        .font_weight(gpui::FontWeight::MEDIUM).child(g.title),
                );
                for r in g.rows {
                    let col = match r.state {
                        RunState::Running => RUN,
                        RunState::Done => OK,
                        RunState::Warn | RunState::Queued => WAIT,
                        RunState::Failed => BAD,
                        RunState::Other => MUTE,
                    };
                    let is_sel = pick.as_ref() == Some(&r.id);
                    let rid = r.id.clone();
                    let row = div()
                        .id(SharedString::from(format!("lr-{id}-{}", r.id.0)))
                        .flex_none()
                        .h(px(31.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .hover(|s| s.bg(ca(FG, 0.06)))
                        .when(is_sel, |d| d.bg(ca(FG, 0.11)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, _, cx| {
                                s.input();
                                s.run_pick.insert(id, rid.clone());
                                cx.notify();
                            }),
                        )
                        .child(div().w(px(14.)).flex().justify_center().child(div().size(px(7.)).rounded(px(4.)).bg(c(col))))
                        .child(div().flex_1().min_w(px(0.)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(r.name.clone()))
                        .when_some(r.progress, |d, p| d.child(div().w(px(64.)).h(px(3.)).rounded(px(2.)).bg(ca(FG, 0.08)).child(div().h_full().w(relative(p)).bg(c(RUN)))))
                        .child(
                            div()
                                .w(px(56.))
                                .flex()
                                .justify_end()
                                .font_family(MONO)
                                .text_size(px(12.))
                                .text_color(c(MUTE))
                                .child(r.score.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".into())),
                        );
                    let key = format!("lr-{id}-{}", r.id.0);
                    list = list.child(self.tipped(row, &key, r.detail, None, cx));
                }
            }
            list.into_any_element()
        }
    }

    pub(crate) fn render_runs(&self, id: PaneId, machine: usize, cx: &mut Context<Self>) -> AnyElement {
        let rows = &self.runs[machine];
        if rows.is_empty() {
            return div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(c(MUTE))
                .child(format!("No runs on {}", data::mname(machine)))
                .into_any_element();
        }
        let sel = self.panes.sel;
        let items = rows.iter().enumerate().map(|(i, r)| {
            let is_sel = r.arm == Some(sel);
            let arm = r.arm;
            div()
                .id(SharedString::from(format!("rr-{id}-{i}")))
                .relative()
                .flex_none()
                .h(px(30.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap(px(10.))
                .hover(|s| s.bg(ca(FG, 0.06)))
                .when(is_sel, |d| d.bg(ca(FG, 0.11)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, _, cx| {
                        if let Some((a, seed)) = arm {
                            s.input();
                            if a != 0 {
                                s.panes.sel.0 = a;
                            }
                            s.panes.sel.1 = seed;
                            cx.notify();
                        }
                    }),
                )
                .child(div().w(px(14.)).flex().justify_center().child(div().size(px(7.)).rounded(px(4.)).bg(c(r.status))))
                .child(div().flex_1().min_w(px(0.)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(r.name.clone()))
                .child(div().w(px(64.)).h(px(3.)).rounded(px(2.)).bg(ca(FG, 0.08)).child(div().h_full().w(relative(r.progress)).bg(ca(FG, 0.55))))
                .child(div().w(px(46.)).flex().justify_end().font_family(MONO).text_size(px(12.)).text_color(c(MUTE)).child(format!("{:.3}", r.value)))
                .child(crate::widgets::rec(&self.hits, format!("rr-{i}")))
        });
        div()
            .id(SharedString::from(format!("runs-{id}")))
            .absolute()
            .size_full()
            .overflow_y_scroll()
            .px(px(6.))
            .pt(px(2.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .children(items)
            .into_any_element()
    }

    pub(crate) fn render_btop(&self, machine: usize, w: f32, h: f32, sz: crate::sized::Sz) -> AnyElement {
        if w < 160.0 {
            return div().into_any_element();
        }
        let lines = crate::btop::lines(&self.machines[machine], &self.net[machine], w, h, sz);
        div()
            .absolute()
            .size_full()
            .px(px(12.))
            .py(px(5.))
            .font_family(MONO)
            .text_size(px(12.))
            .line_height(px(16.2))
            .whitespace_nowrap()
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(lines.iter().map(|l| div().h(px(16.2)).child(styled_line(l, 12.))))
            .into_any_element()
    }

    /// Fake shell (the mockup's `termBoot`/`termKey`): echo when focused, canned replies on Enter,
    /// block cursor that turns hollow when the pane loses focus.
    pub(crate) fn render_term(&self, id: PaneId, focused: bool, h: f32) -> AnyElement {
        let p = &self.panes.panes[&id];
        const LH: f32 = 18.1; // 12.5 px * 1.45
        let fit = (((h - 12.0) / LH).floor() as usize).max(1);
        let mut last = prompt(p.machine);
        last.push(seg(p.term.buf.clone(), FG));
        let skip = (p.term.lines.len() + 1).saturating_sub(fit);
        let mode = self.settings.tcursor.as_str();
        // CUR-02: with animation on the inline cursor is invisible and an overlay moves instead
        let overlay = mode != "off" && !crate::motion::motion_off();
        let cursor = div()
            .flex_none()
            .relative()
            .w(px(7.5))
            .h(px(17.))
            .rounded(px(1.5))
            .when(!overlay && focused, |d| d.bg(ca(FOCUS, 0.92)))
            .when(!overlay && !focused, |d| d.border_1().border_color(c(FOCUS)))
            .child(crate::widgets::rec(&self.hits, format!("tc-{id}")));
        let mut root = div()
            .absolute()
            .size_full()
            .px(px(12.))
            .py(px(6.))
            .cursor_text()
            .font_family(MONO)
            .text_size(px(12.5))
            .line_height(px(LH))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(crate::widgets::rec(&self.hits, format!("tb-{id}")))
            .children(p.term.lines.iter().skip(skip).map(|l| div().min_h(px(LH)).child(styled_line(l, 12.5))))
            .child(div().flex().items_center().child(styled_line(&last, 12.5)).child(cursor));
        if overlay {
            let hits = self.hits.borrow();
            if let (Some(t), Some(b)) = (hits.get(&format!("tc-{id}")), hits.get(&format!("tb-{id}"))) {
                let tx = f32::from(t.origin.x - b.origin.x);
                let ty = f32::from(t.origin.y - b.origin.y);
                let now = web_time::Instant::now();
                let key = format!("{mode}/{}/{}/{}", self.settings.appearance, self.settings.dark_theme, self.settings.light_theme);
                let mut map = self.tcur.borrow_mut();
                let e = map.entry(id).or_insert_with(|| TCur { lead: (tx, ty), tail: (tx, ty), last: now, key: key.clone() });
                if e.key != key {
                    // CUR-05: jump after a theme or setting change
                    *e = TCur { lead: (tx, ty), tail: (tx, ty), last: now, key };
                }
                let dt = now.saturating_duration_since(e.last).as_secs_f32().min(0.064) * 1000.0;
                e.last = now;
                let m = crate::motion::mult().max(0.01);
                let lt = 26.0 * m;
                let tt = if mode == "trail" { 95.0 } else { 26.0 } * m;
                let f = |a: f32, b: f32, tau: f32| a + (b - a) * (1.0 - (-dt / tau).exp());
                e.lead = (f(e.lead.0, tx, lt), f(e.lead.1, ty, lt));
                e.tail = (f(e.tail.0, tx, tt), f(e.tail.1, ty, tt));
                let d = |p: (f32, f32)| (p.0 - tx).abs() + (p.1 - ty).abs();
                let moving = d(e.lead) > 0.25 || d(e.tail) > 0.25;
                if moving {
                    self.sz_anim.set(true);
                } else {
                    e.lead = (tx, ty);
                    e.tail = (tx, ty);
                }
                // CUR-03: the drawn box is the bounding box of lead and tail
                let x0 = e.lead.0.min(e.tail.0);
                let y0 = e.lead.1.min(e.tail.1);
                let x1 = e.lead.0.max(e.tail.0) + 7.5;
                let y1 = e.lead.1.max(e.tail.1) + 17.0;
                let op = if mode == "trail" && moving { 0.75 } else { 0.92 };
                root = root.child(
                    div()
                        .absolute()
                        .left(px(x0))
                        .top(px(y0))
                        .w(px(x1 - x0))
                        .h(px(y1 - y0))
                        .rounded(px(1.5))
                        // CUR-06: hollow when unfocused
                        .when(focused, |d| d.bg(ca(FOCUS, op)))
                        .when(!focused, |d| d.border_1().border_color(c(FOCUS))),
                );
            } else {
                self.sz_anim.set(true);
            }
        }
        root.into_any_element()
    }
}

/// The overlay terminal cursor (mockup `tickCursor`): a lead and a tail point in pane-local px.
pub struct TCur {
    pub lead: (f32, f32),
    pub tail: (f32, f32),
    pub last: web_time::Instant,
    pub key: String,
}
