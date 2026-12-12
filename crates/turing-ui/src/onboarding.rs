//! First launch: appearance, live connection and workspace shortcuts.

use crate::motion::{Anim, Ease, T_IN, T_MORPH, T_ONB, T_OUT, T_STAG, dur, ease, progress};
use crate::shell::Shell;
use crate::theme::*;
use crate::widgets::rec;
use gpui::{AnyElement, BoxShadow, Context, FontWeight, MouseButton, ScrollHandle, SharedString, Window, div, img, point, prelude::*, px};
use std::time::Duration;
use web_time::Instant;

pub const CTA: [&str; 3] = ["Choose appearance", "Check connection", "Open workspace"];

pub struct Onb {
    pub step: usize,
    /// this step's items stagger in from here
    pub enter_at: Instant,
    /// items stagger out from here (step change or finish)
    pub out_at: Option<Instant>,
    /// the whole overlay fades (finish)
    pub gone_at: Option<Instant>,
    /// when the dots last changed (width and opacity over `in`)
    pub dots_at: Instant,
    pub prev_step: usize,
    /// shell height morph
    pub h: Anim,
    pub themes: ScrollHandle,
    pub center: bool,
    pub busy: bool,
    pub shown_at: Instant,
}

impl Shell {
    pub fn start_onboarding(&mut self) {
        self.palette = None;
        if let Some(s) = &mut self.sheet {
            s.closing.get_or_insert(Instant::now());
        }
        let now = Instant::now();
        self.onb = Some(Onb {
            step: 0,
            enter_at: now,
            out_at: None,
            gone_at: None,
            dots_at: now,
            prev_step: 0,
            h: Anim::new(-1.0),
            themes: ScrollHandle::new(),
            center: true,
            busy: false,
            shown_at: now,
        });
    }

    pub fn onb_key(&mut self, key: &str, _window: &mut Window, cx: &mut Context<Self>) {
        match key {
            "enter" => self.onb_go(1, cx),
            "escape" => self.onb_go(-1, cx),
            _ => {}
        }
        cx.notify();
    }

    fn onb_items(&self) -> usize {
        match self.onb.as_ref().map(|o| o.step).unwrap_or(0) {
            0 => 4,
            1 => 5,
            _ => 7,
        }
    }

    /// The mockup's `go(d)`: items leave, then the next step fills and enters.
    pub fn onb_go(&mut self, d: isize, cx: &mut Context<Self>) {
        let n_items = self.onb_items();
        let Some(o) = &mut self.onb else { return };
        if o.busy || o.gone_at.is_some() {
            return;
        }
        let n = o.step as isize + d;
        if n >= CTA.len() as isize {
            self.finish_onboarding(cx);
            return;
        }
        if n < 0 {
            return;
        }
        o.busy = true;
        o.out_at = Some(Instant::now());
        let wait = dur(T_OUT) + dur(T_STAG).mul_f32(0.4) * n_items as u32;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |s, cx| {
                if let Some(o) = &mut s.onb {
                    let now = Instant::now();
                    o.prev_step = o.step;
                    o.step = n as usize;
                    o.dots_at = now;
                    o.out_at = None;
                    o.enter_at = now;
                    o.busy = false;
                    o.center = true;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The mockup's `finishOnb()`: items leave, the overlay fades, the app comes back.
    pub fn finish_onboarding(&mut self, cx: &mut Context<Self>) {
        let Some(o) = &mut self.onb else { return };
        if o.gone_at.is_some() {
            return;
        }
        self.settings.onboarded = true;
        self.settings.save();
        let now = Instant::now();
        o.out_at.get_or_insert(now);
        o.gone_at = Some(now + dur(T_OUT));
        self.panes.ring_jump = true;
        let wait = dur(T_OUT) + dur(T_ONB) + Duration::from_millis(20);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |s, cx| {
                s.onb = None;
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// 1 while onboarding covers the app, 0 when the app is fully back (`#app.hidden`, onb 520).
    pub fn app_hidden(&self, now: Instant) -> f32 {
        match &self.onb {
            None => 0.0,
            Some(o) => match o.gone_at {
                Some(t) => 1.0 - progress(t, now, T_ONB),
                None => progress(o.shown_at, now, T_ONB).max(if self.settings.onboarded { 0.0 } else { 1.0 }),
            },
        }
    }

    pub fn render_onboarding(&mut self, now: Instant, animating: &mut bool, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let _ = window;
        let (state, color) = self.connection_label(cx);
        // shell height: follow the measured card height (morph 420)
        let measured = self.hits.borrow().get("ocard").map(|b| f32::from(b.size.height));
        let dark = palette_dark();
        let o = self.onb.as_mut()?;
        *animating |= o.busy || o.gone_at.is_some() || o.h.active(now)
            || now.saturating_duration_since(o.enter_at) < Duration::from_millis(900);
        if let Some(h) = measured {
            if o.h.target() < 0.0 {
                o.h.set(h);
            } else if (o.h.target() - h).abs() > 0.5 {
                o.h.to(h, now, T_MORPH, Ease::Spring);
            }
        }
        if o.center {
            let w = f32::from(o.themes.bounds().size.width);
            if w > 0.0 {
                let cur = if dark { &self.settings.dark_theme } else { &self.settings.light_theme };
                let idx = themes().filter(|t| t.dark == dark).position(|t| &t.name == cur).unwrap_or(0);
                let x = idx as f32 * 188. + 88. - w / 2.;
                o.themes.set_offset(point(px(-x.max(0.)), px(0.)));
                o.center = false;
            }
        }
        let o = self.onb.as_ref()?;
        let gone = o.gone_at.map(|t| progress(t, now, T_ONB)).unwrap_or(0.0);
        let step = o.step;
        // per-item stagger state
        let item = |i: usize, el: AnyElement| -> AnyElement {
            let (op, dy) = if let Some(t) = o.out_at {
                let p = progress(t + dur(T_STAG).mul_f32(0.4) * i as u32, now, T_OUT);
                (1.0 - p, -10.0 * ease(p))
            } else {
                let p = progress(o.enter_at + dur(T_STAG) * i as u32, now, T_IN);
                (p, 14.0 * (1.0 - ease(p)))
            };
            div().relative().top(px(dy)).opacity(op).flex().flex_col().items_center().child(el).into_any_element()
        };
        let h1 = |t: &str| div().mt(px(20.)).mb(px(10.)).text_size(px(32.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).child(t.to_string()).into_any_element();
        let lead = |t: &str| div().max_w(px(430.)).mb(px(26.)).text_color(c(MUTE)).text_size(px(15.)).line_height(px(22.)).text_center().child(t.to_string()).into_any_element();
        let mut items: Vec<AnyElement> = vec![];
        match step {
            0 => {
                items.push(div().flex().items_center().gap(px(14.))
                    .child(img(crate::appicon::app_icon(if dark {"dark"} else {"light"}, 112)).size(px(56.)))
                    .child(div().text_size(px(32.)).font_weight(FontWeight::SEMIBOLD).child("Turing")).into_any_element());
                items.push(div().mt(px(24.)).mb(px(22.)).text_size(px(16.)).child("Start on this Mac or connect to a machine over Tailscale.").into_any_element());
                let mut guide = div().w(px(420f32.min(self.viewport.0-64.))).flex().flex_col();
                for (ic,title,description) in [
                    (Icon::Term,"Terminal","Open a local shell or SSH into a device"),
                    (Icon::Chart,"Runs and chart","Compare training curves side by side"),
                    (Icon::Pulse,"Health","Watch memory and GPU activity"),
                ] {
                    guide = guide.child(div().h(px(44.)).flex().items_center().gap(px(10.)).border_t_1().border_color(c(LINE))
                        .child(icon(ic,16.,c(FOCUS))).child(div().w(px(112.)).font_weight(FontWeight::MEDIUM).child(title))
                        .child(div().flex_1().text_size(px(12.5)).text_color(c(MUTE)).child(description)));
                }
                items.push(guide.into_any_element());
            }
            1 => {
                items.push(h1("Appearance"));
                items.push(lead("Preview your terminal colors. You can change them later in Settings."));
                items.push(self.onb_seg(cx).into_any_element());
                let cur = if dark { self.settings.dark_theme.clone() } else { self.settings.light_theme.clone() };
                let mut row = div().flex().gap(px(12.)).px(px(16.)).pt(px(14.)).pb(px(8.));
                for t in themes().filter(|t| t.dark == dark) {
                    row = row.child(self.onb_theme_card(t, t.name == cur, dark, cx));
                }
                let vw = self.viewport.0;
                items.push(div().w(px(760f32.min(vw * 0.94))).child(div().id("otscroll").w_full().overflow_x_scroll().track_scroll(&o.themes).child(row)).into_any_element());
            }
            _ => {
                items.push(h1("Your connection"));
                #[cfg(target_os = "macos")]
                let state = if self.is_live() {format!("{}   ·   {state}", self.dashboard_name(cx))} else {state};
                items.push(div().flex().items_center().gap(px(8.)).mb(px(16.))
                    .child(div().size(px(7.)).rounded(px(4.)).bg(c(color)))
                    .child(state).into_any_element());
                items.push(lead(if color == BAD {
                    "Open Devices to choose a Tailscale machine. SSH works independently of the Turing server."
                } else {
                    "Choose a batch to open its runs and chart. For a remote shell, open Devices and enter your SSH username."
                }));
                for (label, key) in [("Tailscale devices", "⌘D"), ("Open a pane", "⌘N"), ("Find a command", "⌘K")] {
                    items.push(div().w(px(270.)).flex().items_center().py(px(7.)).border_b_1().border_color(c(LINE))
                        .child(label).child(div().flex_1()).child(div().font_family(MONO).text_color(c(MUTE))
                            .child(crate::palette::keys(key))).into_any_element());
                }
            }
        }
        // CTA row
        let btn_back = |id: &'static str, label: &'static str, d: isize, cx: &mut Context<Self>| {
            div()
                .id(id)
                .px(px(8.))
                .py(px(8.))
                .text_size(px(13.))
                .text_color(c(MUTE))
                .hover(|s| s.text_color(c(FG)))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, _, cx| s.onb_go(d, cx)))
                .child(label)
        };
        let mut cta = div().mt(px(28.)).flex().items_center().justify_center().gap(px(14.));
        if step > 0 {
            cta = cta.child(btn_back("oback", "Back", -1, cx));
        }
        cta = cta.child(
            div()
                .id("onext")
                .h(px(36.))
                .px(px(20.))
                .rounded(px(7.))
                .bg(c(FG))
                .text_color(c(BG))
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| s.onb_go(1, cx)))
                .hover(|s|s.opacity(0.86)).child(CTA[step]).child(div().ml(px(12.)).opacity(0.6).child("↵")),
        );
        items.push(cta.into_any_element());
        let items: Vec<AnyElement> = items.into_iter().enumerate().map(|(i, el)| item(i, el)).collect();
        // Named steps
        let dp = progress(o.dots_at, now, T_IN);
        let de = ease(dp);
        let dots = (0..CTA.len()).map(|i| {
            let (w, op) = |s: usize| -> (f32, f32) {
                if i == s {
                    (20., 0.7)
                } else if i < s {
                    (6., 0.45)
                } else {
                    (6., 0.2)
                }
            }(step);
            let (w0, op0) = if i == o.prev_step { (20., 0.7) } else if i < o.prev_step { (6., 0.45) } else { (6., 0.2) };
            div().flex().items_center().gap(px(7.)).text_size(px(12.)).text_color(c(if i==step { FG } else { MUTE }))
                .child(div().h(px(4.)).w(px(w0 + (w - w0) * de)).rounded(px(2.)).bg(c(if i<=step { FOCUS } else { FG })).opacity(op0 + (op - op0) * dp))
                .when(self.viewport.0 > 560., |d|d.child(["Workspace","Appearance","Connection"][i]))
        });
        let h = o.h.get(now);
        Some(
            div()
                .id("onb")
                .absolute()
                .size_full()
                .opacity(1.0 - gone)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .px(px(16.))
                .py(px(24.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(div().absolute().top(px(22.)).left_0().right_0().flex().justify_center().child(div().flex().gap(px(20.)).children(dots)))
                .child(
                    div()
                        .id("skipall")
                        .absolute()
                        .right(px(20.))
                        .top(px(16.))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(7.))
                        .text_size(px(12.))
                        .text_color(c(MUTE))
                        .hover(|s| s.bg(ca(FG, 0.08)).text_color(c(FG)))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| s.finish_onboarding(cx)))
                        .child("Skip"),
                )
                .child(
                    div()
                        .w(px(760f32.min(self.viewport.0 - 32.)))
                        .when(h > 0.0, |d| d.h(px(h)))
                        .overflow_hidden()
                        .child(div().relative().py(px(8.)).flex().flex_col().items_center().children(items).child(rec(&self.hits, "ocard".to_string()))),
                )
                .into_any_element(),
        )
    }

    fn onb_seg(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cur = self.settings.appearance.clone();
        let mut d = div().flex().p(px(2.)).gap(px(2.)).rounded(px(8.)).bg(ca(FG, 0.08));
        for (v, l) in [("system", "System"), ("light", "Light"), ("dark", "Dark")] {
            let on = cur == v;
            d = d.child(
                div()
                    .id(SharedString::from(format!("oapp-{v}")))
                    .h(px(24.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .text_color(if on { c(FG) } else { c(MUTE) })
                    .when(on, |d| d.bg(c(PANE)).border_1().border_color(c(LINE)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, window, cx| {
                            s.settings.appearance = v.into();
                            s.apply_all(true, window);
                            if let Some(o) = &mut s.onb {
                                o.center = true;
                            }
                            cx.notify();
                        }),
                    )
                    .child(l),
            );
        }
        d
    }

    fn onb_theme_card(&self, t: Theme, on: bool, dark: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let name = t.name;
        let raw = |v: u32| -> gpui::Hsla { gpui::rgb(v).into() };
        let dots = (0..8).map(|i| {
            let col = if i == 0 { mix_rgb(t.bg, t.fg, 0.18) } else { t.ansi[i] };
            div().size(px(17.)).ml(px(if i == 0 { 0. } else { -5. })).rounded(px(9.)).bg(raw(col)).border_2().border_color(raw(t.bg))
        });
        div()
            .id(SharedString::from(format!("otc-{name}")))
            .flex_none()
            .relative()
            .flex()
            .flex_col()
            .gap(px(7.))
            .w(px(176.))
            .text_size(px(12.))
            .text_color(if on { c(FG) } else { c(MUTE) })
            .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
            .hover(|s| s.top(px(-2.)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, window, cx| {
                    if dark {
                        s.settings.dark_theme = name.into();
                    } else {
                        s.settings.light_theme = name.into();
                    }
                    s.apply_all(true, window);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .h(px(100.))
                    .rounded(px(14.))
                    .bg(raw(t.bg))
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .border_2()
                    .border_color(if on { c(BG) } else { gpui::transparent_black() })
                    .when(on, |d| d.shadow(vec![BoxShadow { color: c(FG), offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.), inset: false }]))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).text_color(raw(t.fg)).child("Aa"))
                            .child(div().px(px(5.)).rounded(px(4.)).bg(raw(mix_rgb(t.bg, t.ansi[4], 0.22))).text_color(raw(t.ansi[4])).font_family(MONO).text_size(px(11.)).child("~/"))
                            .child(div().w(px(11.)).h(px(24.)).bg(raw(t.cursor))),
                    )
                    .child(div().flex().children(dots)),
            )
            .child(div().text_center().whitespace_nowrap().overflow_hidden().text_ellipsis().child(name))
    }
}
