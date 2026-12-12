//! Notices (bottom-left stack), tooltips with shortcut hints, the machine menus with the
//! mockup's placement rules, the reconnect demo and the window-blur dim.

use crate::board;
use crate::data;
use crate::motion::{T_ACT, T_FAST, ease, progress};
use crate::shell::{Shell, ViewKind};
use crate::theme::*;
use gpui::{
    AnyElement, Bounds, BoxShadow, Context, Div, FontWeight, MouseButton, Pixels, SharedString, Stateful, div, point, prelude::*, px,
};
use std::time::Duration;
use web_time::Instant;

pub enum Undo {
    Card(board::Card, usize),
    Pane,
    /// a card dropped into Settled: (id, previous column)
    Settle(&'static str, board::Col),
}

pub struct Notice {
    pub id: u64,
    pub icon: Option<(Icon, u32)>,
    pub text: String,
    pub api: Option<String>,
    pub undo: Option<Undo>,
    pub start: Instant,
    pub leave: Option<Instant>,
}

pub struct Tip {
    pub key: String,
    pub text: String,
    pub kbd: Option<String>,
    pub since: Instant,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MenuKind {
    /// a section's machine chip
    Section(usize),
    AddSection,
    MbarAdd,
    /// a run pane's "Pick a run ▾"
    PickRun(crate::panes::PaneId),
}
pub enum Anchor {
    Hit(String),
}
pub struct Menu {
    pub kind: MenuKind,
    pub anchor: Bounds<Pixels>,
    pub opened: Instant,
}

impl Shell {
    // ---------------- notices ----------------

    /// The mockup's `notice()`: 3.2 s (5 s for delete), stacked bottom-left.
    pub fn notice_api(&mut self, ic: Option<Icon>, text: String, api: Option<String>, undo: Option<Undo>, cx: &mut Context<Self>) {
        self.notice_full(ic.map(|i| (i, MUTE)), text, api, undo, Duration::from_millis(3200), cx);
    }
    pub fn notice_full(&mut self, ic: Option<(Icon, u32)>, text: String, api: Option<String>, undo: Option<Undo>, dur: Duration, cx: &mut Context<Self>) {
        self.notice_seq += 1;
        let id = self.notice_seq;
        self.notices.push(Notice { id, icon: ic, text, api, undo, start: Instant::now(), leave: None });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(dur).await;
            this.update(cx, |s, cx| s.dismiss_notice(id, cx)).ok();
        })
        .detach();
    }
    /// Kept for old call sites: plain text, optional undo.
    pub fn notify_text(&mut self, text: String, undo: Option<Undo>, dur: Duration, cx: &mut Context<Self>) {
        self.notice_full(None, text, None, undo, dur, cx);
    }
    pub fn dismiss_notice(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(n) = self.notices.iter_mut().find(|n| n.id == id) else { return };
        if n.leave.is_some() {
            return;
        }
        n.leave = Some(Instant::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::motion::dur(T_FAST)).await;
            this.update(cx, |s, cx| {
                s.notices.retain(|n| n.id != id);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn render_notices(&self, now: Instant, animating: &mut bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.notices.is_empty() {
            return None;
        }
        let items = self.notices.iter().map(|n| {
            let pin = progress(n.start, now, T_ACT);
            let pout = n.leave.map(|t| progress(t, now, T_FAST)).unwrap_or(0.0);
            if pin < 1.0 || n.leave.is_some() {
                *animating = true;
            }
            let ein = ease(pin);
            let id = n.id;
            let undo_label = match n.undo {
                Some(Undo::Pane) => Some(("Undo", Some(crate::palette::keys("⇧⌘T")))),
                Some(Undo::Settle(..)) => Some(("Undo", Some(crate::palette::keys("⌘Z")))),
                Some(Undo::Card(..)) => Some(("Undo", None)),
                None => None,
            };
            div()
                .flex_none()
                .relative()
                .top(px(6. * (1. - ein) + 4. * pout))
                .opacity(pin.min(1.0 - pout))
                .flex()
                .items_center()
                .gap(px(10.))
                .bg(c(SIDE))
                .border_1()
                .border_color(c(LINE))
                .rounded(px(12.))
                .py(px(7.))
                .pl(px(12.))
                .pr(px(8.))
                .text_size(px(12.5))
                .max_w(px((self.viewport.0 - 32.).max(200.)))
                .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.25), offset: point(px(0.), px(10.)), blur_radius: px(30.), spread_radius: px(0.), inset: false }])
                .children(n.icon.map(|(i, col)| icon(i, 14., c(col))))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(n.text.clone())
                        .children(n.api.as_ref().map(|a| div().flex().gap(px(4.)).child("·").child(div().font_family(MONO).opacity(0.7).child(a.clone())))),
                )
                .children(undo_label.map(|(l, k)| {
                    div()
                        .id(SharedString::from(format!("undo-{id}")))
                        .h(px(24.))
                        .px(px(9.))
                        .rounded(px(7.))
                        .bg(ca(FG, 0.06))
                        .border_1()
                        .border_color(c(LINE))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(ca(FG, 0.11)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.input();
                                s.undo_notice(id, cx);
                            }),
                        )
                        .child(l)
                        .children(k.map(|k| div().font_family(MONO).text_size(px(11.)).opacity(0.65).child(k)))
                        .child(crate::widgets::rec(&self.hits, format!("undo-{id}")))
                }))
        });
        Some(div().absolute().left(px(16.)).bottom(px(16.)).flex().flex_col().items_start().gap(px(8.)).children(items).into_any_element())
    }

    /// Undo the newest notice that offers it (Ctrl/⌘+Z), or a given one (its button).
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.notices.iter().rev().find(|n| n.undo.is_some() && n.leave.is_none()).map(|n| n.id) {
            self.undo_notice(id, cx);
        }
    }
    pub fn undo_notice(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(n) = self.notices.iter_mut().find(|n| n.id == id) else { return };
        let undo = n.undo.take();
        self.dismiss_notice(id, cx);
        let now = Instant::now();
        match undo {
            Some(Undo::Card(card, idx)) => {
                if self.board.cards.iter().any(|c| c.id == card.id) {
                    return;
                }
                let id = card.id;
                self.board.flip(now, None, |b| {
                    let i = idx.min(b.cards.len());
                    b.cards.insert(i, card);
                });
                if !crate::motion::motion_off() {
                    self.board.anims.insert(id, board::Anim { kind: board::AnimKind::DropIn, start: now, from: board::Rect::default() });
                }
            }
            Some(Undo::Pane) => {
                self.motion();
                self.panes.undo_close(now);
            }
            Some(Undo::Settle(id, prev)) => {
                self.motion();
                self.board.flip(now, Some(id), |b| {
                    if let Some(c) = b.cards.iter_mut().find(|c| c.id == id) {
                        c.col = prev;
                    }
                });
            }
            None => {}
        }
        cx.notify();
    }

    // ---------------- tooltips ----------------

    /// Attach the mockup's `data-tip` to an element: shown 500 ms after hover, 6 px below it.
    pub fn tipped(&self, el: Stateful<Div>, key: &str, text: impl Into<String>, kbd: Option<String>, cx: &mut Context<Self>) -> Stateful<Div> {
        let key = key.to_string();
        let text = text.into();
        let k2 = key.clone();
        el.child(crate::widgets::rec(&self.hits, format!("tip:{key}"))).on_hover(cx.listener(move |s, hovered: &bool, _, cx| {
            if *hovered {
                if s.tip.as_ref().is_some_and(|t| t.key == k2) {
                    return;
                }
                s.tip = Some(Tip { key: k2.clone(), text: text.clone(), kbd: kbd.clone(), since: Instant::now() });
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(510)).await;
                    this.update(cx, |_, cx| cx.notify()).ok();
                })
                .detach();
            } else if s.tip.as_ref().is_some_and(|t| t.key == k2) {
                s.tip = None;
                cx.notify();
            }
        }))
    }

    pub fn render_tip(&self, now: Instant, animating: &mut bool) -> Option<AnyElement> {
        let t = self.tip.as_ref()?;
        let shown = t.since + Duration::from_millis(500);
        if now < shown {
            return None;
        }
        let b = *self.hits.borrow().get(&format!("tip:{}", t.key))?;
        let p = ((now - shown).as_secs_f32() / 0.09).min(1.0);
        if p < 1.0 {
            *animating = true;
        }
        // width estimate for centring and clamping (Inter 11.5 ≈ 6.1 px/char, mono kbd 6.9)
        let w = 16. + t.text.chars().count() as f32 * 6.1 + t.kbd.as_ref().map(|k| 8. + k.chars().count() as f32 * 6.9).unwrap_or(0.);
        let cxp = f32::from(b.origin.x) + f32::from(b.size.width) / 2.;
        let x = (cxp - w / 2.).clamp(8., (self.viewport.0 - w - 8.).max(8.));
        let mut y = f32::from(b.origin.y + b.size.height) + 6.;
        if y + 24. > self.viewport.1 - 8. {
            y = f32::from(b.origin.y) - 30.;
        }
        Some(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .opacity(p)
                .bg(c(FG))
                .text_color(c(BG))
                .text_size(px(11.5))
                .rounded(px(6.))
                .px(px(8.))
                .py(px(3.))
                .flex()
                .items_center()
                .gap(px(8.))
                .whitespace_nowrap()
                .child(t.text.clone())
                .children(t.kbd.as_ref().map(|k| div().font_family(MONO).opacity(0.65).child(k.clone())))
                .into_any_element(),
        )
    }

    // ---------------- menus ----------------

    pub fn open_menu(&mut self, kind: MenuKind, anchor: Anchor) {
        let Anchor::Hit(key) = anchor;
        let Some(b) = self.hits.borrow().get(&key).copied() else { return };
        if self.menu.as_ref().is_some_and(|m| m.kind == kind) {
            self.menu = None;
            return;
        }
        self.tip = None;
        self.menu = Some(Menu { kind, anchor: b, opened: Instant::now() });
    }

    fn menu_items(&self, kind: MenuKind) -> Vec<(Icon, String, String, bool, crate::palette::Act)> {
        use crate::palette::{Act, Picker};
        if let MenuKind::PickRun(id) = kind {
            let m = self.panes.section_of(id).map(|s| self.panes.sections[s].machine).unwrap_or(0);
            return self.runs[m]
                .iter()
                .enumerate()
                // rosie's runs have no curves in the mock data: they borrow mem-carry's series
                .map(|(i, r)| {
                    let (a, s) = r.arm.unwrap_or((1 + i % 2, i % crate::chart::SEEDS));
                    (Icon::Chart, r.name.clone(), format!("{:.3} · {:.0}% done", r.value, r.progress * 100.), false, Act::PinRun(id, a, s))
                })
                .collect();
        }
        let mut v: Vec<(Icon, String, String, bool, Act)> = self
            .machines
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let act = match kind {
                    MenuKind::Section(sec) => Act::SetSectionMachine(sec, i),
                    MenuKind::AddSection => Act::AddSection(i),
                    MenuKind::MbarAdd => Act::Machine(i + 1),
                    MenuKind::PickRun(_) => unreachable!(),
                };
                (m.icon, m.name.to_string(), if self.is_live() { String::new() } else { m.sub.to_string() }, !self.is_live(), act)
            })
            .collect();
        if self.is_live() { return v; }
        v.push((Icon::Plus, "Add machine…".into(), "SSH or Tailscale, with launch permission".into(), false, Act::Picker(Picker::AddMachine)));
        if let MenuKind::Section(sec) = kind {
            if let Some(s) = self.panes.sections.get(sec) {
                v.push((Icon::Palette, "Change icon…".into(), format!("For {}", data::mname(s.machine)), false, Act::Picker(Picker::IconFor(s.machine))));
            }
        }
        v
    }

    pub fn render_menu(&self, now: Instant, animating: &mut bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.menu.as_ref()?;
        let items = self.menu_items(m.kind);
        let n = items.len();
        let w = 270f32;
        let h = 10. + n as f32 * 44. + 11.;
        // placement (NTC-06)
        let a = m.anchor;
        let (ax, ay, aw, ah) = (f32::from(a.origin.x), f32::from(a.origin.y), f32::from(a.size.width), f32::from(a.size.height));
        let (vw, vh) = self.viewport;
        let (mut x, mut y);
        let near_side = aw < 90. && (ax < vw * 0.25 || ax + aw > vw * 0.75);
        if ah > 160. || near_side {
            // beside the anchor, vertically centred (or level with a small anchor)
            x = if ax + aw + 6. + w < vw - 8. { ax + aw + 6. } else { ax - 6. - w };
            y = if ah > 160. { ay + ah / 2. - h / 2. } else { ay + ah - h };
            if near_side && ah <= 160. && ay < vh / 2. {
                y = ay;
            }
        } else {
            x = ax;
            y = ay + ah + 6.;
            if y + h > vh - 8. {
                y = ay - 6. - h;
            }
        }
        x = x.clamp(8., (vw - w - 8.).max(8.));
        y = y.clamp(8., (vh - h - 8.).max(8.));
        let p = progress(m.opened, now, T_FAST);
        if p < 1.0 {
            *animating = true;
        }
        let e = ease(p);
        let sep_at = if matches!(m.kind, MenuKind::PickRun(_)) { usize::MAX } else { self.machines.len() };
        let mut list = div().flex().flex_col();
        for (i, (ic, title, sub, dot, act)) in items.into_iter().enumerate() {
            if i == sep_at {
                list = list.child(div().h(px(1.)).mx(px(8.)).my(px(5.)).bg(c(LINE)));
            }
            list = list.child(
                div()
                    .id(SharedString::from(format!("menu-{i}")))
                    .h(px(44.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .hover(|s| s.bg(ca(FG, 0.08)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, window, cx| {
                            cx.stop_propagation();
                            s.menu = None;
                            s.exec(act.clone(), window, cx);
                        }),
                    )
                    .child(div().w(px(18.)).flex().justify_center().child(icon(ic, 16., c(MUTE))))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(div().child(title))
                            .child(div().text_size(px(11.5)).text_color(c(MUTE)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(sub)),
                    )
                    .when(dot, |d| d.child(div().size(px(7.)).rounded(px(4.)).bg(c(OK)))),
            );
        }
        Some(
            div()
                .id("menu-scrim")
                .absolute()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        s.menu = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y - 4. * (1. - e)))
                        .w(px(w))
                        .opacity(p)
                        .p(px(5.))
                        .rounded(px(12.))
                        .bg(ca(SIDE, 0.97))
                        .border_1()
                        .border_color(c(LINE))
                        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.3), offset: point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(0.), inset: false }])
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(list),
                )
                .into_any_element(),
        )
    }

    // ---------------- reconnect demo, blur ----------------

    /// The mockup's `reconnectDemo()`: pill, dimmed and desaturated views for 2.6 s.
    pub fn reconnect_demo(&mut self, cx: &mut Context<Self>) {
        if self.ghost.is_some() {
            return;
        }
        let now = Instant::now();
        self.ghost = Some((now, None));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(2600)).await;
            this.update(cx, |s, cx| {
                s.ghost = Some((s.ghost.map(|g| g.0).unwrap_or(now), Some(Instant::now())));
                s.notice_api(Some(Icon::Check), "Reconnected · replayed 42 events".into(), None, None, cx);
                cx.notify();
            })
            .ok();
            cx.background_executor().timer(crate::motion::dur(T_FAST) + Duration::from_millis(20)).await;
            this.update(cx, |s, cx| {
                s.ghost = None;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
    /// 0..1 ghost level (fast 160 in and out).
    pub fn ghost_k(&self, now: Instant) -> f32 {
        match self.ghost {
            None => 0.0,
            Some((t, None)) => progress(t, now, T_FAST),
            Some((_, Some(t))) => 1.0 - progress(t, now, T_FAST),
        }
    }

    pub fn leave_session_quiet_if(&mut self) {
        if self.view == ViewKind::Session {
            self.leave_session_quiet();
            self.view = ViewKind::Agents;
        }
    }
}

/// Small helper for weight-500 labels.
pub fn medium(d: Div) -> Div {
    d.font_weight(FontWeight::MEDIUM)
}
