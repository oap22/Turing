//! Pane bodies: Health, Runs, btop and the fake Terminal (Chart is in view_chart.rs).

use crate::data::{self, NAMES};
use crate::panes::{Kind, PaneId, prompt, seg};
use crate::shell::{BKey, Shell};
use crate::theme::*;
use crate::widgets::{ring, sparkline, styled_line};
use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, relative};

impl Shell {
    pub(crate) fn render_kind(&self, id: PaneId, focused: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = &self.panes.panes[&id];
        let body = self.bounds.borrow().get(&BKey::Body(id)).copied();
        let (w, h) = body.map(|b| (f32::from(b.size.width), f32::from(b.size.height))).unwrap_or((400.0, 300.0));
        match p.kind {
            Kind::Health => self.render_health(p.machine, w).into_any_element(),
            Kind::Runs => self.render_runs(id, p.machine, cx),
            Kind::Chart => self.render_chart(id, cx).into_any_element(),
            Kind::Btop => self.render_btop(p.machine, w, h),
            Kind::Term => self.render_term(id, focused, h),
            Kind::State => self.render_state(cx),
            Kind::Batch => self.render_batch(),
        }
    }

    /// The mockup's `drawHealth` (hero ring + 3 rows, top jobs, footer). Below 330 px wide the
    /// ring hides and its metric becomes the first row, like the mockup's container query.
    fn render_health(&self, machine: usize, w: f32) -> impl IntoElement {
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
    fn render_runs(&self, id: PaneId, machine: usize, cx: &mut Context<Self>) -> AnyElement {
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

    fn render_btop(&self, machine: usize, w: f32, h: f32) -> AnyElement {
        if w < 160.0 {
            return div().into_any_element();
        }
        let lines = crate::btop::lines(&self.machines[machine], &self.net[machine], w, h);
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
    fn render_term(&self, id: PaneId, focused: bool, h: f32) -> AnyElement {
        let p = &self.panes.panes[&id];
        const LH: f32 = 18.1; // 12.5 px * 1.45
        let fit = (((h - 12.0) / LH).floor() as usize).max(1);
        let mut last = prompt(p.machine);
        last.push(seg(p.term.buf.clone(), FG));
        let skip = (p.term.lines.len() + 1).saturating_sub(fit);
        let cursor = div()
            .flex_none()
            .w(px(7.5))
            .h(px(17.))
            .rounded(px(1.5))
            .when(focused, |d| d.bg(ca(FOCUS, 0.92)))
            .when(!focused, |d| d.border_1().border_color(c(FOCUS)));
        div()
            .absolute()
            .size_full()
            .px(px(12.))
            .py(px(6.))
            .font_family(MONO)
            .text_size(px(12.5))
            .line_height(px(LH))
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(p.term.lines.iter().skip(skip).map(|l| div().min_h(px(LH)).child(styled_line(l, 12.5))))
            .child(div().flex().items_center().child(styled_line(&last, 12.5)).child(cursor))
            .into_any_element()
    }
}
