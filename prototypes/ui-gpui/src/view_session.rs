//! v2.1: opening a run (the mockup's session view).
//!
//! - Card expand: a copy of the clicked card is drawn at a rect that springs from the
//!   card's board rect to the session area (`expand` 480). Its contents fade as it grows;
//!   at 55 % the session view turns on and its panes stagger in; then the copy fades
//!   (`fast` 160). Close runs the same in reverse into the card's current board rect.
//!   GPUI cannot animate an element's box, so the copy is an absolutely placed div
//!   whose left/top/width/height we lerp each frame. The card's content inside keeps
//!   the card's own width (like the mockup's `--cw`), so it does not reflow.
//! - Workspace tabs: each tab is a split tree (a `Section` with `ws = Some(tab)`), so
//!   split/close/zoom/focus work unchanged. Switching slides the old area 20 px out and
//!   the new one 20 px in (`tab` 140).
//! - State and Batch panes, and the Ctrl+Y quick look (a floating Chart pane).

use crate::board::{self, Rect};
use crate::chart::{self, len, N, SEEDS, Series};
use crate::motion::{Anim, Ease, T_EXPAND, T_FAST, T_FLOAT, T_TAB, T_VIEW, lerp};
use crate::panes::{Kind, WTABS};
use crate::shell::{Shell, ViewKind};
use crate::theme::*;
use crate::widgets::rec;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, HighlightStyle, MouseButton, SharedString, StyledText, Window, div, point, prelude::*, px,
    relative,
};
use std::time::Duration;
use web_time::Instant;

/// The open (or last opened) run.
pub struct SessionUi {
    pub card: &'static str,
    pub loop_name: &'static str,
    pub tab: usize,
    /// the tab sliding out, and the slide direction (+1 = to a later tab)
    pub prev: Option<usize>,
    pub dir: f32,
    pub tab_lin: Anim,
    pub tab_e: Anim,
    pub open: bool,
}

/// The flying card copy.
pub struct Expand {
    pub card: board::Card,
    pub lines: u32,
    /// the card's board rect (window coordinates)
    pub from: Rect,
    /// 0 = card rect, 1 = session rect (spring)
    pub t: Anim,
    /// opacity of the card's contents inside the copy
    pub clone: Anim,
    /// opacity of the whole copy
    pub op: Anim,
    pub unhide_at: Instant,
    pub until: Instant,
}

/// The mockup's `stats()`: per-seed difference from control, mean, 95 % CI (t = 2.776, 4 df), verdict.
pub struct Stats {
    pub d: [f32; SEEDS],
    pub m: f32,
    pub lo: f32,
    pub hi: f32,
    pub verdict: (&'static str, u32),
}
pub const MDE: f32 = 0.02;
pub fn stats(s: &Series, arm: usize) -> Stats {
    let mut d = [0.0; SEEDS];
    for (i, x) in d.iter_mut().enumerate() {
        *x = s.score(arm, i) - s.score(0, i);
    }
    let n = SEEDS as f32;
    let m = d.iter().sum::<f32>() / n;
    let sd = (d.iter().map(|x| (x - m).powi(2)).sum::<f32>() / (n - 1.0)).sqrt();
    let h = 2.776 * sd / n.sqrt();
    let (lo, hi) = (m - h, m + h);
    let verdict = if len(arm) < N {
        ("Running", RUN)
    } else if lo > 0.0 {
        ("Better", OK)
    } else if hi < MDE {
        ("No real gain", MUTE)
    } else {
        ("Not sure yet", MUTE)
    };
    Stats { d, m, lo, hi, verdict }
}
pub fn f3(v: f32) -> String {
    format!("{}{:.3}", if v >= 0.0 { "+" } else { "−" }, v.abs())
}

impl Shell {
    pub fn session_open(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.open)
    }

    /// Where the session view sits (the mockup's `#vSession` rect, inset as the expander uses it).
    fn session_rect(&self) -> Rect {
        let (w, h) = self.viewport;
        Rect { x: 10.0, y: 46.0, w: w - 20.0, h: h - 56.0 }
    }

    /// The mockup's `openSession()`.
    pub fn open_session(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.open_session_at(id, Instant::now(), cx);
    }
    /// `now` may be in the past (screenshots of a settled or mid-flight state).
    pub fn open_session_at(&mut self, id: &'static str, now: Instant, cx: &mut Context<Self>) {
        if self.ex.is_some() || self.session_open() {
            return;
        }
        if self.view == ViewKind::Panes {
            self.set_view(ViewKind::Agents);
        }
        let Some(r) = self.board.visuals(now).get(id).copied() else { return };
        let Some(card) = self.board.cards.iter().find(|c| c.id == id).cloned() else { return };
        self.menu = None;
        self.board.hovered = None;
        if let Some(c) = self.board.cards.iter_mut().find(|c| c.id == id) {
            c.unread = false;
        }
        let tab = self.session.as_ref().map(|s| s.tab).unwrap_or(0);
        self.session = Some(SessionUi {
            card: id,
            loop_name: card.loop_name,
            tab,
            prev: None,
            dir: 1.0,
            tab_lin: Anim::new(1.0),
            tab_e: Anim::new(1.0),
            open: true,
        });
        let mid = now + crate::motion::dur(T_EXPAND.mul_f32(0.55));
        let mut ex = Expand {
            lines: self.board.lines(id),
            card,
            from: r,
            t: Anim::new(0.0),
            clone: Anim::new(1.0),
            op: Anim::new(1.0),
            unhide_at: now + crate::motion::dur(T_EXPAND + T_FAST),
            until: now + crate::motion::dur(T_EXPAND + T_FAST),
        };
        ex.t.run(0.0, 1.0, now, T_EXPAND, Ease::Spring);
        ex.clone.run(1.0, 0.0, now, T_EXPAND.mul_f32(0.5), Ease::Linear);
        ex.op.run(1.0, 0.0, now + crate::motion::dur(T_EXPAND), T_FAST, Ease::Linear);
        self.hidden.push(id);
        self.ex = Some(ex);
        self.board_off.run(0.0, 1.0, now, T_VIEW, Ease::Linear);
        self.sess_on.run(0.0, 1.0, mid, T_VIEW, Ease::Linear);
        self.mbar_off.to(1.0, now, T_FAST, Ease::Linear);
        self.crumb.to(1.0, now, T_FAST, Ease::Spring);
        self.view = ViewKind::Session;
        self.view_op.to(1.0, now, T_VIEW, Ease::Linear);
        self.view_slide.to(1.0, now, T_VIEW, Ease::Spring);
        self.seg_t.to(1.0, now, T_FAST, Ease::Spring);
        self.panes.set_scope(Some(tab), now);
        self.panes.stagger_at(mid);
        self.panes.busy(now + crate::motion::dur(T_EXPAND + T_FAST + Duration::from_millis(20)));
        cx.notify();
    }

    /// Leave the session view without the card animation (switching to Panes, or a reset).
    pub fn leave_session_quiet(&mut self) {
        let now = Instant::now();
        if let Some(s) = &mut self.session {
            s.open = false;
        }
        self.panes.set_scope(None, now);
        self.sess_on.to(0.0, now, T_VIEW, Ease::Linear);
        self.board_off.to(0.0, now, T_VIEW, Ease::Linear);
        self.mbar_off.to(0.0, now, T_FAST, Ease::Linear);
        self.crumb.to(0.0, now, T_FAST, Ease::Spring);
        self.panes.busy(now + crate::motion::dur(T_VIEW));
    }

    /// The mockup's `closeSession()`: the session rect shrinks back into the card's current board rect.
    pub fn close_session(&mut self, cx: &mut Context<Self>) {
        if self.ex.is_some() || !self.session_open() {
            return;
        }
        let now = Instant::now();
        let id = self.session.as_ref().unwrap().card;
        self.leave_session_quiet();
        self.view = ViewKind::Agents;
        let (Some(r), Some(card)) = (self.board.visuals(now).get(id).copied(), self.board.cards.iter().find(|c| c.id == id).cloned()) else {
            cx.notify();
            return;
        };
        let mut ex = Expand {
            lines: self.board.lines(id),
            card,
            from: r,
            t: Anim::new(1.0),
            clone: Anim::new(0.0),
            op: Anim::new(1.0),
            unhide_at: now + crate::motion::dur(T_EXPAND),
            until: now + crate::motion::dur(T_EXPAND + T_FAST),
        };
        ex.t.run(1.0, 0.0, now, T_EXPAND, Ease::Spring);
        ex.clone.run(0.0, 1.0, now + crate::motion::dur(T_EXPAND.mul_f32(0.45)), T_FAST, Ease::Linear);
        ex.op.run(1.0, 0.0, now + crate::motion::dur(T_EXPAND), T_FAST, Ease::Linear);
        self.hidden.push(id);
        self.ex = Some(ex);
        self.panes.busy(now + crate::motion::dur(T_EXPAND + T_FAST + Duration::from_millis(20)));
        cx.notify();
    }

    /// The mockup's `goW()`.
    pub fn go_tab(&mut self, i: usize) {
        self.go_tab_at(i, Instant::now());
    }
    pub fn go_tab_at(&mut self, i: usize, now: Instant) {
        let Some(s) = self.session.as_mut().filter(|s| s.open) else { return };
        if i == s.tab || i >= WTABS.len() {
            return;
        }
        s.dir = if i > s.tab { 1.0 } else { -1.0 };
        // PAN-09: the ring jumps (no glide) on a tab change
        self.panes.ring_jump = true;
        s.prev = Some(s.tab);
        s.tab = i;
        s.tab_lin.run(0.0, 1.0, now, T_TAB, Ease::Linear);
        s.tab_e.run(0.0, 1.0, now, T_TAB, Ease::Spring);
        self.panes.set_scope(Some(i), now);
        self.panes.busy(now + crate::motion::dur(T_TAB));
    }
    pub fn tab_step(&mut self, d: i32) {
        if let Some(t) = self.session.as_ref().filter(|s| s.open).map(|s| s.tab as i32 + d) {
            if t >= 0 {
                self.go_tab(t as usize);
            }
        }
    }

    /// The mockup's `quickLook()`: a floating Chart, opacity linear and scale .96 -> 1 (`float` 130).
    pub fn toggle_quick_look(&mut self) {
        let now = Instant::now();
        // PANES.md: Ctrl+Y shows the focused run pane (its kind and run), else Chart
        let f = self.panes.focus;
        let (kind, run) = match self.panes.panes.get(&f) {
            Some(p) if crate::sized::is_run_kind(p.kind) && !matches!(self.run_src(f), crate::sized::RunSrc::NoRuns(_) | crate::sized::RunSrc::Pick(_)) => (p.kind, self.run_src(f).run(self.panes.sel)),
            _ => (Kind::Chart, None),
        };
        if !self.ql_open {
            let id = *self.ql.get_or_insert_with(|| self.panes.float_pane(kind, 0));
            if let Some(p) = self.panes.panes.get_mut(&id) {
                p.kind = kind;
                p.pin = run;
            }
        }
        self.ql_open = !self.ql_open;
        let t = if self.ql_open { 1.0 } else { 0.0 };
        self.ql_op.to(t, now, T_FLOAT, Ease::Linear);
        self.ql_sc.to(t, now, T_FLOAT, Ease::Spring);
        self.panes.busy(now + crate::motion::dur(T_FLOAT));
    }

    /// Per frame: finish the card copy's flight.
    pub fn tick_session(&mut self, now: Instant) {
        let Some(ex) = &self.ex else { return };
        if now >= ex.unhide_at {
            let id = ex.card.id;
            self.hidden.retain(|h| *h != id);
        }
        if now >= ex.until {
            self.ex = None;
        }
    }

    /// The State pane's "Batch cap reached. Continue?" answer.
    pub fn answer_ask(&mut self, yes: bool, cx: &mut Context<Self>) {
        if let Some(c) = self.board.cards.iter_mut().find(|c| c.id == "mc") {
            c.ask = false;
            c.state = if yes { "Continued · b04 starts next".into() } else { "Stopped · agent writes up b03".into() };
        }
        let label = if yes { "Continue" } else { "Stop here" };
        self.notify_text(format!("✓ {label} · loop.escalation.answer"), None, Duration::from_secs(3), cx);
        cx.notify();
    }

    // ---------------- rendering ----------------

    /// Workspace bar + the tab areas, drawn where the board is.
    pub(crate) fn render_session(&self, now: Instant, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.session.as_ref()?;
        let op = self.sess_on.get(now).clamp(0.0, 1.0);
        if op <= 0.001 {
            return None;
        }
        let tab_btn = |i: usize, cx: &mut Context<Self>| {
            let on = i == s.tab;
            let (name, ic) = WTABS[i];
            div()
                .id(SharedString::from(format!("wtab-{i}")))
                .relative()
                .h(px(28.))
                .px(px(11.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(7.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { c(FG) } else { c(MUTE) })
                .when(on, |d| d.bg(ca(FG, 0.11)))
                .hover(|d| d.bg(ca(FG, 0.08)).text_color(c(FG)))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, _, cx| {
                        s.motion();
                        s.go_tab(i);
                        cx.notify();
                    }),
                )
                .child(icon(ic, 14., if on { c(FG) } else { c(MUTE) }))
                .child(name)
                .child(rec(&self.hits, format!("wtab-{i}")))
        };
        let wbar = div()
            .absolute()
            .left(px(10.))
            .right(px(10.))
            .top(px(0.))
            .h(px(38.))
            .px(px(2.))
            .flex()
            .items_center()
            .gap(px(4.))
            .child(self.tipped(
                div()
                    .id("wback")
                    .relative()
                    .size(px(30.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|d| d.bg(ca(FG, 0.08)))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            s.motion();
                            s.close_session(cx);
                        }),
                    )
                    .child(icon(Icon::ChevL, 16., c(MUTE)))
                    .child(rec(&self.hits, "wback".to_string())),
                "wback",
                "Back to agents",
                Some("Esc".to_string()),
                cx,
            ))
            .children((0..WTABS.len()).map(|i| tab_btn(i, cx)));
        // the current tab sliding in, and the previous one sliding out
        let e = s.tab_e.get(now);
        let lin = s.tab_lin.get(now).clamp(0.0, 1.0);
        let mut areas = vec![(s.tab, 20.0 * s.dir * (1.0 - e), lin)];
        if let Some(p) = s.prev.filter(|_| s.tab_lin.active(now)) {
            areas.insert(0, (p, -20.0 * s.dir * e, 1.0 - lin));
        }
        let mut stage = div().absolute().left(px(10.)).right(px(10.)).top(px(38.)).bottom(px(10.));
        for (tab, x, o) in areas {
            let Some(sec) = self.panes.ws_section(tab) else { continue };
            stage = stage.child(div().absolute().top_0().bottom_0().left(px(x)).right(px(-x)).opacity(o).flex().child(self.render_area(sec, now, cx)));
        }
        Some(div().absolute().left_0().right_0().top(px(46.)).bottom_0().opacity(op).child(wbar).child(stage).into_any_element())
    }

    /// The flying card copy (above the views).
    pub(crate) fn render_expander(&self, now: Instant, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ex = self.ex.as_ref()?;
        let t = ex.t.get(now);
        let tg = self.session_rect();
        let f = ex.from;
        let r = Rect { x: lerp(f.x, tg.x, t), y: lerp(f.y, tg.y, t), w: lerp(f.w, tg.w, t), h: lerp(f.h, tg.h, t) };
        // the card's own content at its own size (rect offset by the board container's 88/44)
        let inner = self.card_el(&ex.card, ex.lines, Rect { x: 0.0, y: 0.0, w: f.w, h: f.h }, ex.clone.get(now).clamp(0.0, 1.0), 0.0, false, cx);
        Some(
            div()
                .absolute()
                .left(px(r.x))
                .top(px(r.y))
                .w(px(r.w.max(1.0)))
                .h(px(r.h.max(1.0)))
                .opacity(ex.op.get(now).clamp(0.0, 1.0))
                .rounded(px(12.))
                .bg(glass_a(c(PANE), 0.80))
                .border_1()
                .border_color(c(LINE))
                .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: point(px(0.), px(20.)), blur_radius: px(60.), spread_radius: px(0.), inset: false }])
                .overflow_hidden()
                .child(inner)
                .into_any_element(),
        )
    }

    /// The quick look: a floating Chart over the middle of the window (inset 10 % / 12 %).
    pub(crate) fn render_quick_look(&self, now: Instant, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.ql?;
        let op = self.ql_op.get(now).clamp(0.0, 1.0);
        if op <= 0.001 {
            return None;
        }
        let vp = window.viewport_size();
        let (w, h) = (f32::from(vp.width), f32::from(vp.height));
        // No scale on divs in GPUI: shrink the box about its centre instead (text does not scale).
        let s = lerp(0.96, 1.0, self.ql_sc.get(now));
        let (bw, bh) = (w * 0.76, h * 0.8);
        let (sw, sh) = (bw * s, bh * s);
        let pane = self.render_float_pane(id, now, cx);
        Some(
            div()
                .absolute()
                .left(px(w * 0.12 + (bw - sw) / 2.0))
                .top(px(h * 0.1 + (bh - sh) / 2.0))
                .w(px(sw))
                .h(px(sh))
                .opacity(op)
                .flex()
                .rounded(px(12.))
                .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: point(px(0.), px(24.)), blur_radius: px(70.), spread_radius: px(0.), inset: false }])
                .child(pane)
                .into_any_element(),
        )
    }

    /// The mockup's `drawState`.
    pub(crate) fn render_state(&self, cx: &mut Context<Self>) -> AnyElement {
        let s2 = stats(&self.series, 1);
        let head = "carry2x is ahead of control by ".to_string();
        let num = f3(s2.m);
        let text = format!("{head}{num}.");
        let hl = StyledText::new(text).with_highlights(vec![(head.len()..head.len() + num.len(), HighlightStyle { color: Some(c(OK)), ..Default::default() })]);
        let left = len(2) < N;
        let sub = if left {
            let pct = len(2) * 100 / N;
            format!("carry4x is {pct}% done, about {} min left.", ((N - len(2)) as f32 / N as f32 * 200.0 * 0.7).round())
        } else {
            "All arms finished. The verdict is ready to review.".to_string()
        };
        let ask = self.board.cards.iter().any(|c| c.id == "mc" && c.ask);
        let btn = |key: &'static str, label: &'static str, blue: bool, cx: &mut Context<Self>| {
            div()
                .id(key)
                .relative()
                .h(px(26.))
                .px(px(10.))
                .rounded(px(7.))
                .border_1()
                .flex()
                .items_center()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .when(blue, |d| d.bg(c(WAIT)).border_color(c(WAIT)).text_color(c(BG)))
                .when(!blue, |d| d.border_color(c(LINE)).hover(|s| s.bg(ca(FG, 0.06))))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, _, cx| {
                    s.input();
                    s.answer_ask(blue, cx);
                }))
                .child(label)
                .child(rec(&self.hits, key.to_string()))
        };
        div()
            .absolute()
            .size_full()
            .pt(px(6.))
            .px(px(16.))
            .pb(px(14.))
            .flex()
            .items_center()
            .gap(px(18.))
            .overflow_hidden()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(div().max_w(px(440.)).text_size(px(19.)).line_height(px(24.7)).font_weight(FontWeight::MEDIUM).child(hl))
                    .child(div().mt(px(5.)).text_color(c(MUTE)).child(sub)),
            )
            .when(ask, |d| {
                d.child(
                    div()
                        .flex_none()
                        .w(relative(0.4))
                        .max_w(px(300.))
                        .border_1()
                        .border_color(mix(LINE, WAIT, 0.45))
                        .rounded(px(12.))
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .font_weight(FontWeight::MEDIUM)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(icon(Icon::Msg, 16., c(WAIT)))
                                .child("Batch cap reached. Continue?"),
                        )
                        .child(div().mt(px(9.)).flex().gap(px(6.)).child(btn("ask-continue", "Continue", true, cx)).child(btn("ask-stop", "Stop here", false, cx))),
                )
            })
            .into_any_element()
    }

    /// The mockup's `drawBatch`: per arm, difference from control on a -0.04..+0.08 track.
    pub(crate) fn render_batch(&self) -> AnyElement {
        let (lo, hi) = (-0.04f32, 0.08f32);
        let x = |v: f32| relative(((v - lo) / (hi - lo)).clamp(0.0, 1.0));
        let grid = |a: AnyElement, b: AnyElement, cc: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(div().w(px(72.)).flex_none().child(a))
                .child(div().flex_1().min_w(px(0.)).relative().child(b))
                .child(div().w(px(96.)).flex_none().flex().justify_end().child(cc))
        };
        let none = || div().into_any_element();
        let ticks = [-0.04f32, 0.0, 0.04, 0.08];
        let mut ax = div().relative().h(px(14.)).font_family(MONO).text_size(px(11.)).text_color(c(MUTE));
        for (i, v) in ticks.iter().enumerate() {
            let label = format!("{}{:.2}", if *v > 0.0 { "+" } else { "" }, v);
            let l = div().absolute().top_0().whitespace_nowrap();
            ax = ax.child(match i {
                0 => l.left_0().child(label),
                3 => l.right_0().child(label),
                _ => l.left(x(*v)).child(div().absolute().top_0().left(px(-30.)).w(px(60.)).flex().justify_center().child(label)),
            });
        }
        let mut col = div()
            .absolute()
            .size_full()
            .pt(px(8.))
            .px(px(16.))
            .pb(px(12.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(16.))
            .text_color(c(FG))
            .child(grid(none(), ax.into_any_element(), none()));
        for arm in 1..chart::ARMS.len() {
            let st = stats(&self.series, arm);
            let mut track = div()
                .relative()
                .h(px(30.))
                .child(div().absolute().top_0().bottom_0().left(x(0.0)).w(px(1.)).bg(c(LINE)))
                .child(div().absolute().top_0().bottom_0().left(x(MDE)).w(px(1.)).border_l_1().border_dashed().border_color(c(C2)))
                .child(
                    div()
                        .absolute()
                        .top(px(12.))
                        .h(px(6.))
                        .left(x(st.lo))
                        .w(relative((((st.hi.min(hi) - st.lo.max(lo)) / (hi - lo)).max(0.0)).min(1.0)))
                        .rounded(px(3.))
                        .bg(ca(FG, 0.16)),
                );
            for d in st.d {
                track = track.child(div().absolute().top(px(11.5)).left(x(d)).ml(px(-3.5)).size(px(7.)).rounded(px(4.)).bg(ca(C2, 0.85)));
            }
            track = track.child(div().absolute().top(px(7.)).left(x(st.m)).ml(px(-1.5)).w(px(3.)).h(px(16.)).rounded(px(2.)).bg(c(FG)));
            col = col.child(grid(
                div().font_weight(FontWeight::MEDIUM).child(chart::ARMS[arm]).into_any_element(),
                track.into_any_element(),
                div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(c(st.verdict.1)).child(st.verdict.0).into_any_element(),
            ));
        }
        col.child(grid(
            none(),
            div()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(c(MUTE))
                .child("Difference from control, each dot one seed. Dashed line: smallest gain worth having.")
                .into_any_element(),
            none(),
        ))
        .into_any_element()
    }
}
