//! First-run onboarding (the mockup's `#onb`, `STEPS`, `go`, `enter`, `checkSeq`,
//! `startOnb`, `finishOnb`): five steps, progress dots, staggered enter and exit,
//! a height morph between steps, machine checks with spinners, the agent-skill install.

use crate::motion::{Anim, Ease, T_FAST, T_IN, T_MORPH, T_ONB, T_OUT, T_STAG, dur, ease, progress};
use crate::shell::Shell;
use crate::theme::*;
use crate::widgets::{check_draw, rec, spinner};
use gpui::{AnyElement, BoxShadow, Context, FontWeight, MouseButton, ScrollHandle, SharedString, Window, div, img, point, prelude::*, px};
use std::time::Duration;
use web_time::Instant;

pub const CTA: [&str; 5] = ["Get started", "Continue", "Continue", "Continue", "Open Turing"];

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
    /// machine permissions on step 3 (0 off, 1 ask, 2 allowed) and when their checks started
    pub perm: [usize; 3],
    pub checks: [Option<Instant>; 3],
    pub install: Option<Instant>,
    pub themes: ScrollHandle,
    pub center: bool,
    pub busy: bool,
    pub shown_at: Instant,
}

fn check_iv() -> Duration {
    Duration::from_millis(220).max(dur(T_IN).mul_f32(0.8))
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
            perm: [1, 0, 0],
            checks: [None; 3],
            install: None,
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
            2 => 7,
            3 => 4,
            _ => 5,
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
        if n >= 5 {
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
                    if o.step == 2 && o.perm[0] > 0 {
                        o.checks[0] = Some(now + dur(T_IN));
                    }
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
        let n_items = self.onb_items();
        // shell height: follow the measured card height (morph 420)
        let measured = self.hits.borrow().get("ocard").map(|b| f32::from(b.size.height));
        let dark = palette_dark();
        let o = self.onb.as_mut()?;
        *animating = true; // floating icon, spinners, staggers: onboarding always moves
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
                let t = now.saturating_duration_since(o.shown_at).as_secs_f32();
                let fy = if crate::motion::reduced() { 0.0 } else { -4.0 * (0.5 - 0.5 * (t / 6.0 * std::f32::consts::TAU).cos()) };
                let kind = if self.settings.icon_style == "dynamic" { if dark { "dark" } else { "light" } } else { self.settings.icon_style.as_str() };
                items.push(
                    div()
                        .relative()
                        .top(px(fy))
                        .size(px(120.))
                        .rounded(px(27.))
                        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: point(px(0.), px(18.)), blur_radius: px(30.), spread_radius: px(-8.), inset: false }])
                        .child(img(crate::appicon::app_icon(kind, 240)).size(px(120.)))
                        .into_any_element(),
                );
                items.push(h1("Welcome to Turing"));
                items.push(lead("Your research loops, judged fairly, on every machine you own. It asks you only when it matters."));
            }
            1 => {
                items.push(h1("Choose a look"));
                items.push(lead("Every Ghostty theme, by name. Click one to try it."));
                items.push(self.onb_seg(cx).into_any_element());
                let cur = if dark { self.settings.dark_theme.clone() } else { self.settings.light_theme.clone() };
                let mut row = div().flex().gap(px(12.)).px(px(16.)).pt(px(14.)).pb(px(8.));
                for t in themes().filter(|t| t.dark == dark) {
                    row = row.child(self.onb_theme_card(t, t.name == cur, dark, cx));
                }
                let vw = self.viewport.0;
                items.push(div().w(px(760f32.min(vw * 0.94))).child(div().id("otscroll").w_full().overflow_x_scroll().track_scroll(&o.themes).child(row)).into_any_element());
            }
            2 => {
                items.push(h1("Which machines can it use?"));
                items.push(lead("Turing launches jobs only where you allow it."));
                let ms = [(Icon::Server, "cthulhu", "This machine · RTX Spark"), (Icon::Cloud, "rosie", "Slurm cluster · over SSH"), (Icon::Laptop, "nyarlathotep", "MacBook · over Tailscale")];
                for (i, (ic, n, sub)) in ms.into_iter().enumerate() {
                    let perm = o.perm[i];
                    let checks = (perm > 0).then(|| self.check_row(&["Connected", "GPU", "Python env"], o.checks[i], now));
                    let mut seg = div().flex().p(px(2.)).gap(px(2.)).rounded(px(8.)).bg(ca(FG, 0.08));
                    for (v, l) in ["Off", "Ask", "Allowed"].into_iter().enumerate() {
                        let on = v == perm;
                        seg = seg.child(
                            div()
                                .id(SharedString::from(format!("operm-{i}-{v}")))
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
                                    cx.listener(move |s, _, _, cx| {
                                        if let Some(o) = &mut s.onb {
                                            let was = o.perm[i];
                                            o.perm[i] = v;
                                            if v == 0 {
                                                o.checks[i] = None;
                                            } else if was == 0 {
                                                o.checks[i] = Some(Instant::now());
                                            }
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(l),
                        );
                    }
                    items.push(
                        div()
                            .w(px(520f32.min(self.viewport.0 - 32.)))
                            .rounded(px(14.))
                            .border_1()
                            .border_color(c(LINE))
                            .bg(ca(FG, 0.04))
                            .px(px(14.))
                            .py(px(12.))
                            .mb(px(10.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .child(div().size(px(34.)).rounded(px(9.)).bg(ca(FG, 0.08)).flex().items_center().justify_center().child(icon(ic, 16., c(FG))))
                                    .child(div().flex_1().flex().flex_col().gap(px(3.)).child(div().font_weight(FontWeight::MEDIUM).child(n)).child(div().text_size(px(12.)).text_color(c(MUTE)).child(sub)))
                                    .child(seg),
                            )
                            .children(checks.map(|c| div().pl(px(46.)).mt(px(6.)).child(c)))
                            .into_any_element(),
                    );
                }
                items.push(div().mt(px(4.)).flex().items_center().gap(px(8.)).text_color(c(MUTE)).text_size(px(12.5)).child(icon(Icon::Check, 14., c(MUTE))).child("Found 38 runs in ~/research-results").into_any_element());
            }
            3 => {
                items.push(h1("Answer from your phone"));
                items.push(lead("Scan to pair. Questions arrive with buttons, so one tap approves a batch."));
                items.push(
                    div()
                        .size(px(170.))
                        .p(px(13.))
                        .bg(gpui::white())
                        .rounded(px(18.))
                        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.22), offset: point(px(0.), px(14.)), blur_radius: px(34.), spread_radius: px(0.), inset: false }])
                        .child(img(crate::appicon::qr(288)).size(px(144.)))
                        .into_any_element(),
                );
            }
            _ => {
                items.push(h1("Let agents drive it"));
                items.push(lead("Claude Code, Codex, pi, opencode and Antigravity get the Turing skill and tools, so they can run loops and pull data the same way you do."));
                let names: Vec<&str> = crate::data::AGENTS.iter().map(|a| a.1).collect();
                let done = o.install.is_some_and(|t| now >= t + check_iv() * names.len() as u32);
                let label = match (o.install, done) {
                    (None, _) => "Install",
                    (Some(_), false) => "Installing…",
                    _ => "Installed",
                };
                let checks = o.install.map(|t| self.check_row(&names, Some(t), now));
                items.push(
                    div()
                        .w(px(440f32.min(self.viewport.0 - 32.)))
                        .rounded(px(14.))
                        .border_1()
                        .border_color(c(LINE))
                        .bg(ca(FG, 0.04))
                        .px(px(14.))
                        .py(px(12.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .child(div().size(px(34.)).rounded(px(9.)).bg(ca(FG, 0.08)).flex().items_center().justify_center().child(icon(Icon::Bot, 16., c(FG))))
                                .child(div().flex_1().flex().flex_col().gap(px(3.)).child(div().font_weight(FontWeight::MEDIUM).child("Turing skill")).child(div().text_size(px(12.)).text_color(c(MUTE)).child("For every agent CLI it finds")))
                                .child(
                                    div()
                                        .id("inst")
                                        .h(px(28.))
                                        .px(px(12.))
                                        .rounded(px(8.))
                                        .border_1()
                                        .border_color(c(LINE))
                                        .bg(ca(FG, 0.06))
                                        .flex()
                                        .items_center()
                                        .text_size(px(12.5))
                                        .when(o.install.is_some(), |d| d.opacity(0.6))
                                        .when(o.install.is_none(), |d| {
                                            d.cursor_pointer().hover(|s| s.bg(ca(FG, 0.11))).on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|s, _, _, cx| {
                                                    if let Some(o) = &mut s.onb {
                                                        o.install = Some(Instant::now());
                                                    }
                                                    cx.notify();
                                                }),
                                            )
                                        })
                                        .child(label),
                                ),
                        )
                        .children(checks.map(|c| div().pl(px(46.)).mt(px(6.)).child(c)))
                        .into_any_element(),
                );
                items.push(
                    div()
                        .mt(px(18.))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_color(c(MUTE))
                        .text_size(px(13.5))
                        .child("Press")
                        .child(div().px(px(5.)).rounded(px(5.)).bg(ca(FG, 0.08)).font_family(MONO).text_size(px(12.)).text_color(c(FG)).child(crate::palette::agent_key()))
                        .child("anywhere to open your default agent beside your work.")
                        .into_any_element(),
                );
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
                .rounded(px(11.))
                .bg(c(FG))
                .text_color(c(BG))
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| s.onb_go(1, cx)))
                .child(CTA[step]),
        );
        if step == 3 || step == 4 {
            cta = cta.child(btn_back("oskip", "Skip", 1, cx));
        }
        items.push(cta.into_any_element());
        let _ = n_items;
        let items: Vec<AnyElement> = items.into_iter().enumerate().map(|(i, el)| item(i, el)).collect();
        // progress dots
        let dp = progress(o.dots_at, now, T_IN);
        let de = ease(dp);
        let dots = (0..5).map(|i| {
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
            div().h(px(6.)).w(px(w0 + (w - w0) * de)).rounded(px(3.)).bg(c(FG)).opacity(op0 + (op - op0) * dp)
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
                .child(div().absolute().top(px(22.)).left_0().right_0().flex().justify_center().child(div().flex().gap(px(6.)).children(dots)))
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

    /// The mockup's `checkSeq`: spinners that turn into drawn ok checks one after another.
    fn check_row(&self, labels: &[&str], start: Option<Instant>, now: Instant) -> impl IntoElement {
        let iv = check_iv();
        let t = now.saturating_duration_since(self.onb.as_ref().map(|o| o.shown_at).unwrap_or(now)).as_secs_f32();
        let mut row = div().flex().flex_wrap().gap_x(px(14.)).gap_y(px(4.)).text_size(px(12.));
        for (i, l) in labels.iter().enumerate() {
            let at = start.map(|s| s + iv * (i as u32 + 1));
            let ok = at.is_some_and(|a| now >= a);
            let el = if ok {
                let p = progress(at.unwrap(), now, T_IN);
                let cp = progress(at.unwrap(), now, T_FAST);
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_color(mix(MUTE, OK, cp))
                    .child(check_draw(ease(p), OK, 12.))
                    .child(l.to_string())
            } else {
                div().flex().items_center().gap(px(5.)).text_color(c(MUTE)).child(spinner(t, MUTE, 10.)).child(l.to_string())
            };
            row = row.child(el);
        }
        row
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
