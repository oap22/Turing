//! Agents board rendering (v1 code, unchanged in behaviour): columns, cards,
//! FLIP approve and the bounce-and-fall delete ghosts.

use crate::board::{self, Col, Rect};
use crate::shell::Shell;
use crate::theme::*;
use crate::widgets::{rec, sparkline};
use gpui::{AnyElement, BoxShadow, Context, FontWeight, MouseButton, SharedString, Window, div, point, prelude::*, px};
use web_time::Instant;

impl Shell {
    pub(crate) fn render_board(&mut self, now: Instant, animating: &mut bool, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.board.gc(now) {
            *animating = true;
        }
        let layout = self.board.layout();
        let counts = [
            self.board.cards.iter().filter(|c| c.col == Col::Working).count(),
            self.board.cards.iter().filter(|c| c.col == Col::Needs).count(),
        ];
        let mut root = div().size_full().relative();
        // column headers (window coords are offset by the body: left 88, top 44)
        for (k, name) in ["Working", "Needs you"].iter().enumerate() {
            root = root.child(
                div()
                    .absolute()
                    .left(px(board::COL_X[k] - 88. + 6.))
                    .top(px(10.))
                    .w(px(board::COL_W - 12.))
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(MUTE))
                    .child(*name)
                    .child(div().flex_1().h(px(1.)).bg(c(LINE)))
                    .child(div().font_family(MONO).text_size(px(12.)).child(counts[k].to_string())),
            );
            if counts[k] == 0 {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(board::COL_X[k] - 88.))
                        .top(px(board::TOP - 44.))
                        .w(px(board::COL_W))
                        .h(px(60.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(c(MUTE))
                        .text_size(px(12.))
                        .child(if k == 1 { "All clear. Agents ask here when they need you." } else { "Nothing here" }),
                );
            }
        }
        // draw order: static cards, then sliding, then lifted on top
        let mut items: Vec<(u8, AnyElement)> = vec![];
        for (i, target) in layout {
            let card = self.board.cards[i].clone();
            if self.hidden.contains(&card.id) {
                continue;
            }
            let anim = self.board.anims.get(card.id).copied();
            let (vis, _) = board::visual(target, anim.as_ref(), now);
            let z = match anim.map(|a| a.kind) {
                Some(board::AnimKind::Lift) => 2,
                Some(_) => 1,
                None => 0,
            };
            let lines = self.board.lines(card.id);
            items.push((z, self.card_el(&card, lines, vis.r, vis.opacity, vis.lift, true, cx)));
        }
        items.sort_by_key(|(z, _)| *z);
        root = root.children(items.into_iter().map(|(_, e)| e));
        for g in self.board.ghosts.clone() {
            let (r, op, _) = g.at(now);
            root = root.child(self.card_el(&g.card, g.q_lines, r, op, 0.6, false, cx));
        }
        root
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn card_el(&self, card: &board::Card, lines: u32, r: Rect, opacity: f32, lift: f32, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = card.id;
        let hovered = live && self.board.hovered == Some(id);
        let spark_color = if card.col == Col::Needs { WAIT } else { SERIES[2] };
        let status_icon = if card.col == Col::Needs { icon(Icon::Shield, 14., c(WAIT)).into_any_element() } else { icon_dots() };
        let mut el = div()
            .id(SharedString::from(format!("card-{id}{}", if live { "" } else { "-ghost" })))
            .absolute()
            .left(px(r.x - 88.))
            .top(px(r.y - 44.))
            .w(px(r.w))
            .h(px(r.h))
            .opacity(opacity)
            .rounded(px(12.))
            .bg(c(PANE))
            .border_1()
            .border_color(c(LINE))
            .overflow_hidden()
            .pt(px(12.))
            .px(px(12.))
            .flex()
            .flex_col();
        if lift > 0.01 {
            el = el.shadow(vec![BoxShadow {
                color: gpui::hsla(0., 0., 0., 0.35 * lift),
                offset: point(px(0.), px(22. * lift)),
                blur_radius: px(50. * lift),
                spread_radius: px(0.),
                inset: false,
            }]);
        }
        if live {
            el = el
                .cursor_pointer()
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.motion();
                    s.open_session(id, cx);
                }))
                .child(rec(&self.hits, format!("card-{id}")))
                .on_hover(cx.listener(move |s, h: &bool, _, cx| {
                if *h {
                    s.board.hovered = Some(id);
                } else if s.board.hovered == Some(id) {
                    s.board.hovered = None;
                }
                cx.notify();
            }));
        }
        let top = div()
            .h(px(20.))
            .flex()
            .items_center()
            .gap(px(7.))
            .text_size(px(12.5))
            .text_color(c(MUTE))
            .child(status_icon)
            .child(card.loop_name)
            .child(div().px(px(5.)).h(px(15.)).rounded(px(4.)).bg(ca(FG, 0.08)).flex().items_center().text_size(px(10.5)).child(card.agent))
            .child(div().flex_1())
            .child(if hovered {
                div()
                    .id(SharedString::from(format!("del-{id}")))
                    .size(px(18.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c(FG))
                    .hover(|s| s.bg(ca(FG, 0.11)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |s, _, window, cx| {
                        s.input();
                        s.delete(id, window, cx);
                    }))
                    .relative()
                    .child("×")
                    .child(rec(&self.hits, format!("del-{id}")))
                    .into_any_element()
            } else {
                div().font_family(MONO).text_size(px(12.)).child(card.age).into_any_element()
            });
        el = el
            .child(top)
            .child(
                div()
                    .mt(px(4.))
                    .h(px(18. * lines as f32))
                    .line_height(px(18.))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(FG))
                    .child(card.q),
            )
            .child(sparkline(card.spark.clone(), spark_color, 1.5).mt(px(6.)).h(px(30.)).w_full())
            .child(
                div()
                    .mt(px(6.))
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(12.5))
                    .text_color(c(MUTE))
                    .child(icon(if card.cloud { Icon::Cloud } else { Icon::Server }, 12., c(MUTE)))
                    .child(div().text_color(c(FG)).child(card.machine))
                    .child("·")
                    .child(div().flex_1().whitespace_nowrap().overflow_hidden().text_ellipsis().child(card.state.clone())),
            );
        if let Some(g) = card.gate {
            let approved = card.approved;
            el = el.child(
                div()
                    .mt(px(9.))
                    .pt(px(9.))
                    .border_t_1()
                    .border_color(c(LINE))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().h(px(18.)).text_size(px(13.)).child(g))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                div()
                                    .id(SharedString::from(format!("ok-{id}{}", if live { "" } else { "-g" })))
                                    .h(px(24.))
                                    .px(px(11.))
                                    .rounded(px(6.))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(12.5))
                                    .text_color(c(BG))
                                    .bg(if approved { c(OK) } else { c(WAIT) })
                                    .when(!approved, |d| d.hover(|s| s.opacity(0.9)).cursor_pointer())
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.input();
                                        s.approve(id, cx);
                                    }))
                                    .relative()
                                    .child(if approved { "✓ Approved" } else { "Approve" })
                                    .when(live, |d| d.child(rec(&self.hits, format!("ok-{id}")))),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("no-{id}{}", if live { "" } else { "-g" })))
                                    .h(px(24.))
                                    .px(px(11.))
                                    .rounded(px(6.))
                                    .flex()
                                    .items_center()
                                    .border_1()
                                    .border_color(c(LINE))
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .hover(|s| s.bg(ca(FG, 0.06)))
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.input();
                                        if !approved {
                                            s.deny(id, cx);
                                        }
                                    }))
                                    .child("Deny"),
                            ),
                    ),
            );
        }
        el.into_any_element()
    }
}

fn icon_dots() -> AnyElement {
    let dot = |l: f32| div().absolute().left(px(l)).top(px(6.)).size(px(2.5)).rounded(px(1.5)).bg(c(MUTE)).into_any_element();
    div().relative().size(px(14.)).children(vec![dot(1.), dot(5.5), dot(10.)]).into_any_element()
}
