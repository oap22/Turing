//! Agents board rendering (BRD): four columns (Working, Needs you, Review and a 220 px
//! Settled), cards with live Working dots, unread dots, compact settled cards, drag with
//! a lifted card and a dashed placeholder, FLIP approve/deny, the bounce-and-fall delete
//! ghosts and empty states.

use crate::board::{self, COL_NAMES, COLS, Col, Rect};
use crate::motion::{T_ACT, ease, progress};
use crate::shell::Shell;
use crate::theme::*;
use crate::widgets::{rec, sparkline};
use gpui::{AnyElement, BoxShadow, Context, FontWeight, MouseButton, MouseDownEvent, SharedString, Window, div, point, prelude::*, px};
use web_time::Instant;

impl Shell {
    pub(crate) fn render_board(&mut self, now: Instant, animating: &mut bool, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.board.gc(now) {
            *animating = true;
        }
        let enter = if crate::motion::reduced() { 1.0 } else { progress(self.board.enter_at, now, T_ACT) };
        if enter < 1.0 {
            *animating = true;
        }
        let (layout, ph) = self.board.layout_full();
        let (ox, oy) = (self.board.ox, self.board.oy);
        let drag = self.board.drag;
        let mut root = div().size_full().relative().overflow_hidden().on_scroll_wheel(cx.listener(|s, ev: &gpui::ScrollWheelEvent, _, cx| {
            let d = ev.delta.pixel_delta(px(18.));
            let (dx, dy) = (f32::from(d.x), f32::from(d.y));
            // vertical: scroll the column under the pointer; sideways (or a column that fits, when
            // narrow): page the narrow board
            if dy.abs() >= dx.abs() {
                let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
                if let Some(k) = s.board.col_at(x, y).and_then(|c| board::COLS.iter().position(|q| *q == c)) {
                    if s.board.scroll_col(k, -dy) {
                        cx.notify();
                        return;
                    }
                }
            }
            let v = if dx.abs() > dy.abs() { -dx } else { -dy };
            if s.board.wheel_by(v, Instant::now()) {
                cx.notify();
            }
        }));
        for (k, name) in COL_NAMES.iter().enumerate() {
            let col = COLS[k];
            let n = self.board.cards.iter().filter(|c| c.col == col && self.board.shown(c)).count();
            let x = self.board.col_x(k) - ox;
            let w = self.board.col_w(k);
            let target = drag.is_some_and(|d| d.target == Some(col));
            if target {
                // BRD-15: the column under the pointer highlights
                root = root.child(div().absolute().left(px(x)).top(px(board::HEAD - 4.)).w(px(w)).h(px(self.board.h - board::HEAD + 4.)).rounded(px(12.)).bg(ca(FG, 0.04)));
            }
            root = root.child(
                div()
                    .absolute()
                    .left(px(x + 4.))
                    .top(px(0.))
                    .w(px(w - 8.))
                    .h(px(board::HEAD))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(MUTE))
                    .child(*name)
                    .child(div().flex_1().h(px(1.)).bg(ca(LINE, 0.7)))
                    .child(div().font_family(MONO).font_features(tnum()).child(n.to_string())),
            );
            let hovering_here = drag.is_some_and(|d| d.target == Some(col));
            if n == 0 && !hovering_here && !drag.is_some_and(|d| self.board.cards.iter().any(|c| c.id == d.id && c.col == col) && n == 0) {
                let text = match (self.board.filter, col) {
                    (Some(m), _) => format!("Nothing on {m}"),
                    (None, Col::Needs) => "All clear. Agents ask here when they need you.".into(),
                    _ => "Nothing here".into(),
                };
                root = root.child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(board::HEAD))
                        .w(px(w))
                        .p(px(22.))
                        .rounded(px(12.))
                        .border_1()
                        .border_dashed()
                        .border_color(c(LINE))
                        .flex()
                        .justify_center()
                        .text_center()
                        .text_color(c(MUTE))
                        .text_size(px(12.))
                        .child(text),
                );
            }
        }
        if let Some(r) = ph {
            // the dashed placeholder left behind (BRD-15)
            let hot = drag.is_some_and(|d| d.target.is_some());
            root = root.child(
                div()
                    .absolute()
                    .left(px(r.x - ox))
                    .top(px(r.y - oy))
                    .w(px(r.w))
                    .h(px(r.h))
                    .rounded(px(12.))
                    .border_1()
                    .border_dashed()
                    .border_color(if hot { ca(FG, 0.45) } else { c(LINE) })
                    .when(hot, |d| d.bg(ca(FG, 0.04))),
            );
        }
        // draw order: static cards, then sliding, then lifted on top
        let ey = 6.0 * (1.0 - ease(enter));
        let mut items: Vec<(u8, AnyElement)> = vec![];
        for (i, target) in layout {
            let card = self.board.cards[i].clone();
            if self.hidden.contains(&card.id) {
                continue;
            }
            let anim = self.board.anims.get(card.id).copied();
            let (vis, _) = board::visual(target, anim.as_ref(), now);
            let z = match anim.map(|a| a.kind) {
                Some(board::AnimKind::Lift | board::AnimKind::Glide) => 2,
                Some(_) => 1,
                None => 0,
            };
            let lines = self.board.lines(card.id);
            let r = Rect { x: vis.r.x - ox, y: vis.r.y - oy + ey, w: vis.r.w, h: vis.r.h };
            items.push((z, self.card_el(&card, lines, r, vis.opacity * enter.clamp(0.0, 1.0), vis.lift, true, cx)));
        }
        items.sort_by_key(|(z, _)| *z);
        // cards live in a lane under the column headers, so a scrolled column clips there
        const LANE: f32 = board::HEAD - 6.0;
        root = root.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(LANE))
                .bottom_0()
                .overflow_hidden()
                .child(div().absolute().left_0().top(px(-LANE)).size_full().children(items.into_iter().map(|(_, e)| e))),
        );
        // the lifted card follows the pointer (scale 1.02 faked by size; rotate 1.2° is not possible on a div)
        if let Some(d) = drag {
            if let Some(card) = self.board.cards.iter().find(|c| c.id == d.id).cloned() {
                let w = d.w * 1.02;
                let h = d.h * 1.02;
                let r = Rect { x: d.pos.0 - d.grab.0 - ox - (w - d.w) / 2., y: d.pos.1 - d.grab.1 - oy - (h - d.h) / 2., w, h };
                let lines = self.board.lines(card.id);
                root = root.child(self.card_el(&card, lines, r, 1.0, 0.85, false, cx));
            }
        }
        for g in self.board.ghosts.clone() {
            let (r, op, _) = g.at(now);
            let r = Rect { x: r.x - ox, y: r.y - oy, ..r };
            root = root.child(self.card_el(&g.card, g.q_lines, r, op, 0.6, false, cx));
        }
        root
    }

    /// One card at `r` (relative to its container).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn card_el(&self, card: &board::Card, lines: u32, r: Rect, opacity: f32, lift: f32, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = card.id;
        let hovered = live && self.board.hovered == Some(id);
        let settled = card.col == Col::Settled;
        let spark_color = match card.col {
            Col::Needs => WAIT,
            Col::Review => OK,
            _ => C2,
        };
        let status_icon = match card.col {
            Col::Working => icon_dots(self.board.dot_step),
            Col::Needs => icon(if card.gate.is_some() { Icon::Shield } else { Icon::Msg }, 14., c(WAIT)).into_any_element(),
            Col::Review => icon(Icon::Done, 14., c(OK)).into_any_element(),
            Col::Settled => icon(Icon::Check, 14., c(MUTE)).into_any_element(),
        };
        let mut el = div()
            .id(SharedString::from(format!("card-{id}{}", if live { "" } else { "-ghost" })))
            .absolute()
            .left(px(r.x))
            .top(px(r.y))
            .w(px(r.w))
            .h(px(r.h))
            .opacity(opacity * if settled && !hovered { 0.75 } else { 1.0 })
            .rounded(px(12.))
            .bg(glass_a(c(PANE), 0.70))
            .border_1()
            .border_color(if hovered { ca(FG, 0.22) } else { c(LINE) })
            .overflow_hidden()
            .when(settled, |d| d.pt(px(8.)).px(px(10.)))
            .when(!settled, |d| d.pt(px(12.)).px(px(12.)))
            .flex()
            .flex_col();
        if lift > 0.01 {
            el = el.shadow(vec![BoxShadow {
                color: gpui::hsla(0., 0., 0., 0.30 * lift),
                offset: point(px(0.), px(18. * lift)),
                blur_radius: px(40. * lift),
                spread_radius: px(0.),
                inset: false,
            }]);
        } else if hovered {
            el = el.shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.12), offset: point(px(0.), px(6.)), blur_radius: px(20.), spread_radius: px(0.), inset: false }]);
        }
        if live {
            el = el
                .cursor_default()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, ev: &MouseDownEvent, _, _| {
                        // a click opens the session, a 5 px move starts a drag (handled on the root)
                        s.board.press = Some((id, f32::from(ev.position.x), f32::from(ev.position.y)));
                    }),
                )
                .child(rec(&self.hits, format!("card-{id}")))
                .on_hover(cx.listener(move |s, h: &bool, _, cx| {
                    if *h {
                        s.board.hovered = Some(id);
                    } else if s.board.hovered == Some(id) {
                        s.board.hovered = None;
                    }
                    cx.notify();
                }));
            if card.unread {
                el = el.child(div().absolute().left(px(5.)).top(px(16.)).size(px(4.)).rounded(px(2.)).bg(c(OK)));
            }
        }
        let del = div()
            .id(SharedString::from(format!("del-{id}")))
            .size(px(20.))
            .rounded(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .hover(|s| s.bg(ca(BAD, 0.14)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, window, cx| {
                    cx.stop_propagation();
                    s.input();
                    s.delete(id, window, cx);
                }),
            )
            .relative()
            .group("ib")
            .child(icon(Icon::X, 12., c(MUTE)).group_hover("ib", |s| s.text_color(c(BAD))))
            .child(rec(&self.hits, format!("del-{id}")));
        let top = div()
            .h(px(20.))
            .flex()
            .items_center()
            .gap(px(7.))
            .text_size(px(12.))
            .text_color(c(MUTE))
            .whitespace_nowrap()
            .child(status_icon)
            .child(card.loop_name)
            .when(!settled, |d| d.child(div().px(px(5.)).h(px(15.)).rounded(px(5.)).bg(ca(FG, 0.06)).flex().items_center().text_size(px(10.5)).child(card.agent)))
            .child(div().flex_1())
            .child(if hovered {
                self.tipped(del, &format!("del-{id}"), "Delete", None, cx).into_any_element()
            } else {
                div().font_family(MONO).font_features(tnum()).child(card.age).into_any_element()
            });
        el = el.child(top);
        if settled {
            return el
                .child(div().mt(px(4.)).h(px(18.)).line_height(px(18.)).text_size(px(12.5)).whitespace_nowrap().overflow_hidden().text_ellipsis().text_color(c(FG)).child(card.q))
                .into_any_element();
        }
        let spark: Vec<f32> = if card.live { self.mem_spark() } else { card.spark.clone() };
        let state = if card.live { self.mem_state() } else { card.state.clone() };
        el = el
            .child(div().mt(px(4.)).h(px(18. * lines as f32)).line_height(px(18.)).text_size(px(13.5)).font_weight(FontWeight::MEDIUM).text_color(c(FG)).overflow_hidden().child(card.q))
            .child(sparkline(spark, spark_color, 1.5).mt(px(6.)).h(px(30.)).w_full())
            .child(
                div()
                    .mt(px(6.))
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(12.))
                    .text_color(c(MUTE))
                    .whitespace_nowrap()
                    .child(icon(if card.cloud { Icon::Cloud } else { Icon::Server }, 12., ca(FG, 0.8)))
                    .child(div().text_color(ca(FG, 0.8)).child(card.machine))
                    .child("·")
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().text_ellipsis().child(state)),
            );
        if let Some(g) = card.gate {
            let ans = card.answered;
            let btn = |yes: bool, cx: &mut Context<Self>| {
                let done = ans == Some(yes);
                let label = match (yes, done) {
                    (true, true) => "✓ Approved",
                    (false, true) => "✓ Denied",
                    (true, false) => "Approve",
                    (false, false) => "Deny",
                };
                div()
                    .id(SharedString::from(format!("{}-{id}{}", if yes { "ok" } else { "no" }, if live { "" } else { "-g" })))
                    .relative()
                    .h(px(24.))
                    .px(px(11.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(12.5))
                    .when(done, |d| d.bg(c(OK)).text_color(c(BG)))
                    .when(!done && yes, |d| d.bg(c(WAIT)).text_color(c(BG)))
                    .when(!done && !yes, |d| d.border_1().border_color(c(LINE)))
                    .when(ans.is_some() && !done, |d| d.opacity(0.5))
                    .when(ans.is_none(), |d| d.cursor_pointer().hover(|s| s.opacity(0.9)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.input();
                            s.answer_gate(id, yes, cx);
                        }),
                    )
                    .child(label)
                    .when(live, |d| d.child(rec(&self.hits, format!("{}-{id}", if yes { "ok" } else { "no" }))))
            };
            el = el.child(
                div()
                    .mt(px(9.))
                    .pt(px(9.))
                    .border_t_1()
                    .border_color(c(LINE))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().h(px(18.)).text_size(px(12.5)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(g))
                    .child(div().flex().gap(px(6.)).child(btn(true, cx)).child(btn(false, cx))),
            );
        }
        el.into_any_element()
    }

    /// BRD-07: the mem card's live spark, carry2x seed 1 every 10th mockup step, as long as carry4x has run.
    pub fn mem_spark(&self) -> Vec<f32> {
        let n = (200 * crate::chart::len(2) / crate::chart::N).div_ceil(10);
        (0..n).map(|i| self.series.mean(1, 0, i * 50_000, i * 50_000 + 5_000)).collect()
    }
    /// BRD-25: "b03 · <len>/200k · carry2x ahead", then "b03 finished · verdict ready".
    pub fn mem_state(&self) -> String {
        let len = crate::chart::len(2);
        if len >= crate::chart::N {
            "b03 finished · verdict ready".into()
        } else {
            format!("b03 · {}k/200k · carry2x ahead", 200 * len / crate::chart::N)
        }
    }
}

/// Working: three 3 px dots stepping every 320 ms in run colour (BRD-05).
fn icon_dots(step: usize) -> AnyElement {
    let dot = |i: usize, l: f32| div().absolute().left(px(l)).top(px(5.5)).size(px(3.)).rounded(px(1.5)).bg(c(RUN)).opacity(if i == step % 3 { 1.0 } else { 0.35 }).into_any_element();
    div().relative().size(px(14.)).children(vec![dot(0, 1.), dot(1, 5.5), dot(2, 10.)]).into_any_element()
}
