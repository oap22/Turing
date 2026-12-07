//! The settings sheet (the mockup's `.sheet` / `renderSettings`) and `applyAll`.

use crate::motion::{T_THEME, motion_off};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{ScrollHandle, Window};
use web_time::Instant;

pub struct Sheet {
    pub page: &'static str,
    pub opened: Instant,
    pub closing: Option<Instant>,
    pub scroll: ScrollHandle,
    pub themes: [ScrollHandle; 2],
}

impl Shell {
    /// Is the dark theme in use? (System follows the OS: GPUI's window appearance, or the
    /// browser's prefers-color-scheme on the web.)
    pub fn is_dark(&self, window: &Window) -> bool {
        match self.settings.appearance.as_str() {
            "dark" => true,
            "light" => false,
            _ => crate::settings::web_sys_dark().unwrap_or_else(|| {
                matches!(window.appearance(), gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark)
            }),
        }
    }

    /// The mockup's `applyAll(animate)`: theme tokens (with the crossfade), motion, save.
    pub fn apply_all(&mut self, animate: bool, window: &Window) {
        crate::motion::set_style(&self.settings.motion, self.settings.slow);
        crate::theme::set_glass(self.settings.material == "glass");
        let dark = self.is_dark(window);
        let name = self.preview.clone().unwrap_or_else(|| if dark { self.settings.dark_theme.clone() } else { self.settings.light_theme.clone() });
        let pal = derive(&theme(&name));
        let fade = (animate && !motion_off()).then(|| crate::motion::dur(T_THEME));
        set_palette(pal, fade);
        self.cursor_jump = true;
        self.settings.save();
    }

    pub fn setting_str(&self, key: &str) -> String {
        let s = &self.settings;
        match key {
            "appearance" => s.appearance.clone(),
            "material" => s.material.clone(),
            "motion" => s.motion.clone(),
            "tcursor" => s.tcursor.clone(),
            "mbar" => s.mbar.clone(),
            "agent" => s.agent.clone(),
            "focus" => s.focus.clone(),
            "slow" => if s.slow { "on" } else { "off" }.into(),
            "inactive" => format!("{}", s.inactive),
            "iconStyle" => s.icon_style.clone(),
            "icon" => s.icon.clone(),
            k => s.get_extra(k, ""),
        }
    }
    pub fn set_setting(&mut self, key: &str, v: &str) {
        let s = &mut self.settings;
        match key {
            "appearance" => s.appearance = v.into(),
            "material" => s.material = v.into(),
            "motion" => s.motion = v.into(),
            "tcursor" => s.tcursor = v.into(),
            "mbar" => s.mbar = v.into(),
            "agent" => s.agent = v.into(),
            "focus" => s.focus = v.into(),
            "slow" => s.slow = v == "on",
            "inactive" => s.inactive = v.parse().unwrap_or(0.5),
            "iconStyle" => s.icon_style = v.into(),
            "icon" => s.icon = v.into(),
            k => s.set_extra(k, v),
        }
    }

    pub fn open_settings(&mut self, page: Option<&'static str>) {
        self.palette = None;
        self.menu = None;
        self.center_themes = true;
        self.sheet = Some(Sheet {
            page: page.unwrap_or("general"),
            opened: Instant::now(),
            closing: None,
            scroll: ScrollHandle::new(),
            themes: [ScrollHandle::new(), ScrollHandle::new()],
        });
    }
    pub fn close_settings(&mut self) {
        if let Some(s) = &mut self.sheet {
            if s.closing.is_none() {
                s.closing = Some(Instant::now());
            }
        }
    }
}

// ======================= rendering =======================

use crate::data::AGENTS;
use crate::motion::{T_FAST, T_FLOAT, ease, progress};
use crate::palette::{Act, Picker};
use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, MouseButton, SharedString, StyledText, div, img, linear_color_stop, linear_gradient, point,
    prelude::*, px,
};

/// The mockup's `PAGES`: id, title, tile icon, gradient top/bottom.
pub const PAGES: [(&str, &str, Icon, u32, u32); 9] = [
    ("general", "General", Icon::Gear, 0x8e8e93, 0x636366),
    ("machines", "Machines", Icon::Globe, 0xa35cf0, 0x6a5cf0),
    ("interface", "Interface", Icon::App, 0x3a3a3c, 0x1c1c1e),
    ("themes", "Themes", Icon::Palette, 0xff8a5c, 0xff4fa1),
    ("terminal", "Terminal", Icon::Term, 0x2c8a4b, 0x1d5e33),
    ("shortcuts", "Shortcuts", Icon::Command, 0x8e8e93, 0x48484a),
    ("agents", "Agents", Icon::Bot, 0x5b74f5, 0x3a4fd0),
    ("notifications", "Notifications", Icon::Bell, 0xff6b5c, 0xe0453a),
    ("config", "init.lua", Icon::List, 0x3b6fd8, 0x22449a),
];

fn hsla_raw(v: u32) -> gpui::Hsla {
    gpui::rgb(v).into()
}

pub fn tile(i: Icon, top: u32, bot: u32, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(size * 0.27))
        .bg(linear_gradient(180., linear_color_stop(hsla_raw(top), 0.), linear_color_stop(hsla_raw(bot), 1.)))
        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 1., 0.18), offset: point(px(0.), px(0.5)), blur_radius: px(0.), spread_radius: px(0.), inset: true }])
        .flex()
        .items_center()
        .justify_center()
        .child(icon(i, size * 0.6, gpui::white()))
}

impl Shell {
    /// The init.lua text, generated live from the settings and machines (the mockup's `luaText`).
    pub fn lua_text(&self) -> String {
        let s = &self.settings;
        let q = |v: &str| format!("{v:?}");
        let mut out = format!(
            "-- ~/.config/turing/init.lua
-- Turing reloads this file on save. The app, `turing config set` and agents all edit it.
local turing = require(\"turing\")

turing.setup({{
  appearance = {},
  theme = {{ dark = {}, light = {} }},
  material = {},
  motion = {{ style = {}, focus = {} }},
  inactive_panes = {},
  machine_bar = {},
  terminal = {{ cursor_animation = {}, font = \"JetBrains Mono\", size = 12.5 }},
  agents = {{ default = {} }},
}})

-- Machines Turing may launch jobs on.
",
            q(&s.appearance),
            q(&s.dark_theme),
            q(&s.light_theme),
            q(&s.material),
            q(&s.motion),
            q(&s.focus),
            s.inactive,
            q(&s.mbar),
            q(&s.tcursor),
            q(&s.agent)
        );
        for m in &self.machines {
            out += &format!("turing.machine({}, {{ icon = {}, {} }})\n", q(m.name), q(m.icon.name()), m.lua);
        }
        out += "
-- Any palette action can be bound to a key.
turing.keymap({
  [\"ctrl+cmd+c\"] = \"agent.open\",
  [\"cmd+n\"] = \"pane.new\",
  [\"ctrl+1\"] = { \"machine.focus\", \"all\" },
})

-- The panes a machine section starts with.
turing.layout(\"default\", turing.col({ \"health\", \"btop\" }))

-- Hooks run on events, like a needs-you gate.
turing.on(\"gate.opened\", function(ev)
  turing.notify(\"Needs you: \" .. ev.question)
end)";
        out
    }

    /// Syntax colours like `luaHTML`: comments mute, strings a2, keywords a5, `turing` a4, numbers a3.
    fn lua_styled(&self) -> StyledText {
        let src = self.lua_text();
        let b = src.as_bytes();
        let mut runs: Vec<(std::ops::Range<usize>, u32)> = vec![];
        let mut i = 0;
        let is_w = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        while i < b.len() {
            let c = b[i];
            if c == b'-' && b.get(i + 1) == Some(&b'-') {
                let e = src[i..].find('\n').map(|x| i + x).unwrap_or(b.len());
                runs.push((i..e, MUTE));
                i = e;
            } else if c == b'"' {
                let mut e = i + 1;
                while e < b.len() && b[e] != b'"' {
                    if b[e] == b'\\' {
                        e += 1;
                    }
                    e += 1;
                }
                runs.push((i..(e + 1).min(b.len()), ANSI[2]));
                i = e + 1;
            } else if is_w(c) && (i == 0 || !is_w(b[i - 1])) {
                let mut e = i;
                while e < b.len() && is_w(b[e]) {
                    e += 1;
                }
                let w = &src[i..e];
                let col = match w {
                    "local" | "function" | "end" | "return" | "true" | "false" | "nil" => Some(ANSI[5]),
                    "turing" => Some(ANSI[4]),
                    _ if w.chars().all(|c| c.is_ascii_digit()) => Some(ANSI[3]),
                    _ => None,
                };
                if let Some(col) = col {
                    // numbers may continue with ".5"
                    let mut e2 = e;
                    if col == ANSI[3] && b.get(e) == Some(&b'.') && b.get(e + 1).is_some_and(|c| c.is_ascii_digit()) {
                        e2 = e + 1;
                        while e2 < b.len() && b[e2].is_ascii_digit() {
                            e2 += 1;
                        }
                    }
                    runs.push((i..e2, col));
                    i = e2;
                } else {
                    i = e;
                }
            } else {
                i += src[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            }
        }
        let hl: Vec<_> = runs.into_iter().map(|(r, col)| (r, gpui::HighlightStyle { color: Some(c(col)), ..Default::default() })).collect();
        StyledText::new(src).with_highlights(hl)
    }

    fn seg_ctl(&self, key: &'static str, opts: &[(&'static str, &'static str)], cx: &mut Context<Self>) -> Div {
        let cur = self.setting_str(key);
        let mut d = div().flex().flex_wrap().p(px(2.)).gap(px(2.)).rounded(px(8.)).bg(ca(FG, 0.08));
        for &(v, l) in opts {
            let on = cur == v || (key == "inactive" && cur.parse::<f32>().ok() == v.parse::<f32>().ok());
            d = d.child(
                div()
                    .id(SharedString::from(format!("seg-{key}-{v}")))
                    .h(px(24.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .text_color(if on { c(FG) } else { c(MUTE) })
                    .when(on, |d| {
                        d.bg(c(PANE)).border_1().border_color(c(LINE)).shadow(vec![BoxShadow {
                            color: gpui::hsla(0., 0., 0., 0.12),
                            offset: point(px(0.), px(1.)),
                            blur_radius: px(2.),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                    })
                    .when(!on, |d| d.hover(|s| s.text_color(c(FG))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, window, cx| {
                            s.input();
                            s.set_setting(key, v);
                            s.apply_all(true, window);
                            cx.notify();
                        }),
                    )
                    .child(l),
            );
        }
        d
    }

    fn toggle(&self, name: &str, default_on: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let key = format!("tog:{name}");
        let on = self.settings.get_extra(&key, if default_on { "on" } else { "off" }) == "on";
        let k2 = key.clone();
        let p = self.toggles.get(&key).map(|t| progress(*t, Instant::now(), T_FAST)).unwrap_or(1.0);
        let x = if on { 2. + 16. * ease(p) } else { 18. - 16. * ease(p) };
        div()
            .id(SharedString::from(key))
            .relative()
            .flex_none()
            .w(px(38.))
            .h(px(22.))
            .rounded(px(11.))
            .bg(if on { c(OK) } else { ca(FG, 0.11) })
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, _, cx| {
                    let on = s.settings.get_extra(&k2, if default_on { "on" } else { "off" }) == "on";
                    s.settings.set_extra(&k2, if on { "off" } else { "on" });
                    s.toggles.insert(k2.clone(), Instant::now());
                    s.settings.save();
                    cx.notify();
                }),
            )
            .child(div().absolute().top(px(2.)).left(px(x)).size(px(18.)).rounded(px(9.)).bg(gpui::white()).shadow(vec![BoxShadow {
                color: gpui::hsla(0., 0., 0., 0.25),
                offset: point(px(0.), px(1.)),
                blur_radius: px(2.),
                spread_radius: px(0.),
                inset: false,
            }]))
    }

    fn btn(&self, id: &str, label: impl Into<SharedString>, ic: Option<Icon>, act: Option<Act>, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(SharedString::from(id.to_string()))
            .h(px(28.))
            .px(px(11.))
            .rounded(px(8.))
            .bg(ca(FG, 0.06))
            .border_1()
            .border_color(c(LINE))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.5))
            .hover(|s| s.bg(ca(FG, 0.11)))
            .cursor_pointer()
            .when_some(act, |d, act| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, window, cx| {
                        s.input();
                        s.exec(act.clone(), window, cx);
                    }),
                )
            })
            .children(ic.map(|i| icon(i, 14., c(FG))))
            .child(label.into())
    }

    fn render_page(&self, page: &str, now: Instant, cx: &mut Context<Self>) -> Div {
        let row = |t: AnyElement, d: Option<AnyElement>, ctl: AnyElement| {
            div()
                .min_h(px(48.))
                .px(px(14.))
                .py(px(9.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .border_b_1()
                .border_color(c(LINE))
                .child(div().flex_1().min_w(px(180.)).flex().flex_col().gap(px(2.)).child(div().font_weight(FontWeight::MEDIUM).child(t)).children(d.map(|d| div().text_size(px(12.)).text_color(c(MUTE)).child(d))))
                .child(ctl)
        };
        let txt = |s: &str| -> AnyElement { div().child(s.to_string()).into_any_element() };
        let group = |title: AnyElement, act: Option<AnyElement>, body: Div| {
            div()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(div().flex().items_center().gap(px(8.)).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title).child(div().flex_1()).children(act))
                .child(body)
        };
        let boxd = || div().min_w(px(0.)).rounded(px(14.)).bg(ca(FG, 0.04)).border_1().border_color(c(LINE)).overflow_hidden().flex().flex_col();
        let mut v = div().w_full().min_w(px(0.)).flex().flex_col().gap(px(22.));
        match page {
            "general" => {
                let style = self.settings.icon_style.clone();
                let iset = |id: &'static str, kinds: &[&str], on: bool, cx: &mut Context<Self>| {
                    let mut d = div()
                        .id(SharedString::from(format!("iset-{id}")))
                        .flex()
                        .gap(px(8.))
                        .p(px(6.))
                        .rounded(px(18.))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, window, cx| {
                                s.settings.icon_style = id.into();
                                s.apply_all(false, window);
                                cx.notify();
                            }),
                        );
                    if on {
                        d = d.border_2().border_color(c(SIDE)).shadow(vec![BoxShadow { color: c(FG), offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.), inset: false }]);
                    } else {
                        d = d.border_2().border_color(gpui::transparent_black());
                    }
                    for k in kinds {
                        d = d.child(img(crate::appicon::app_icon(k, 128)).size(px(64.)));
                    }
                    d
                };
                let alts = ["aurora", "ember", "paper"].map(|k| {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.))
                        .child(iset(k, &[k], style == k, cx))
                        .child(div().text_size(px(12.)).text_color(c(MUTE)).child(format!("{}{}", k[..1].to_uppercase(), &k[1..])))
                });
                v = v
                    .child(group(
                        txt("App Icon"),
                        None,
                        boxd()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(28.))
                                    .p(px(16.))
                                    .border_b_1()
                                    .border_color(c(LINE))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.))
                                            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(c(MUTE)).child("Dynamic"))
                                            .child(iset("dynamic", &["light", "dark", "tinted"], style == "dynamic", cx))
                                            .child(div().text_size(px(12.)).text_color(c(MUTE)).flex().gap(px(4.)).child(div().text_color(c(FG)).font_weight(FontWeight::SEMIBOLD).child("Converge")).child("· Default")),
                                    )
                                    .child(div().flex().flex_col().gap(px(8.)).child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(c(MUTE)).child("Alternates")).child(div().flex().gap(px(10.)).children(alts))),
                            )
                            .child(row(txt("Show app icon"), None, self.seg_ctl("dock", &[("both", "Dock and menu bar"), ("dock", "Dock only")], cx).into_any_element())),
                    ))
                    .child(group(
                        txt("Launch"),
                        None,
                        boxd()
                            .child(row(txt("Show window on launch"), None, self.toggle("launch", true, cx).into_any_element()))
                            .child(row(txt("Open to"), Some(txt("The view the app starts on")), self.seg_ctl("startView", &[("panes", "Panes"), ("board", "Agents")], cx).into_any_element())),
                    ));
            }
            "machines" => {
                let mut g = div().flex().flex_col().gap(px(12.));
                for (k, m) in self.machines.iter().enumerate() {
                    let perm: &'static str = Box::leak(format!("perm_{}", m.name).into_boxed_str());
                    let mut grid = div().flex().flex_wrap().gap(px(6.));
                    for (ic, label) in Icon::MACHINE {
                        let on = m.icon == ic;
                        let b = div()
                            .id(SharedString::from(format!("setic-{k}-{}", ic.name())))
                            .size(px(32.))
                            .rounded(px(8.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(if on { c(FG) } else { c(MUTE) })
                            .when(on, |d| d.bg(ca(FG, 0.11)).border(px(1.5)).border_color(c(FG)))
                            .hover(|s| s.bg(ca(FG, 0.08)))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, _, _, cx| {
                                    s.input();
                                    s.set_machine_icon(k, ic, cx);
                                    cx.notify();
                                }),
                            )
                            .child(icon(ic, 16., if on { c(FG) } else { c(MUTE) }));
                        grid = grid.child(self.tipped(b, &format!("setic-{k}-{}", ic.name()), label, None, cx));
                    }
                    g = g.child(
                        boxd()
                            .child(row(
                                div().flex().items_center().gap(px(8.)).child(icon(m.icon, 18., c(FG))).child(m.name).into_any_element(),
                                Some(txt(&format!("{} · {}", m.sub, m.rtt))),
                                self.seg_ctl(perm, &[("off", "No access"), ("approve", "Approve each"), ("allowed", "Allowed")], cx).into_any_element(),
                            ))
                            .child(row(txt("Icon"), Some(txt("Shown in the machine bar, section headers and cards")), grid.into_any_element())),
                    );
                }
                v = v.child(group(txt("Machines"), Some(self.btn("addm", "Add machine…", Some(Icon::Plus), Some(Act::Picker(Picker::AddMachine)), cx).into_any_element()), g));
            }
            "interface" => {
                v = v
                    .child(group(
                        txt("Appearance"),
                        None,
                        boxd()
                            .child(row(txt("Appearance"), Some(txt(if cfg!(target_os = "macos") { "System follows your Mac" } else { "System follows your OS" })), self.seg_ctl("appearance", &[("system", "System"), ("light", "Light"), ("dark", "Dark")], cx).into_any_element()))
                            .child(row(txt("Pane material"), Some(txt("Classic is solid. Glass lets the theme background show through")), self.seg_ctl("material", &[("glass", "Glass"), ("classic", "Classic")], cx).into_any_element()))
                            .child(row(txt("Inactive panes"), Some(txt("How much other panes fade")), self.seg_ctl("inactive", &[(".5", "Strong"), (".7", "Light"), ("1", "None")], cx).into_any_element()))
                            .child(row(
                                txt("Machine bar"),
                                Some(txt(if cfg!(target_os = "macos") { "Switch machines from it. ⌃1 to ⌃9 also work" } else { "Switch machines from it. Alt+1 to Alt+9 also work" })),
                                self.seg_ctl("mbar", &[("left", "Left"), ("top", "Top"), ("bottom", "Bottom"), ("right", "Right"), ("off", "Off")], cx).into_any_element(),
                            )),
                    ))
                    .child(group(
                        txt("Motion"),
                        None,
                        boxd()
                            .child(row(txt("Animation style"), Some(txt("Off when Reduce Motion is on")), self.seg_ctl("motion", &[("natural", "Natural"), ("snappy", "Snappy"), ("off", "Off")], cx).into_any_element()))
                            .child(row(txt("Focus highlight"), Some(txt("How the active edge moves")), self.seg_ctl("focus", &[("glide", "Glide"), ("draw", "Draw"), ("fade", "Fade"), ("instant", "Instant")], cx).into_any_element()))
                            .child(row(txt("Slow motion"), Some(txt("5× slower, for inspecting")), self.seg_ctl("slow", &[("off", "Off"), ("on", "On")], cx).into_any_element())),
                    ));
            }
            "themes" => {
                let dark_active = crate::theme::palette_dark();
                for (mi, dark) in [(0usize, false), (1usize, true)] {
                    let list: Vec<Theme> = themes().filter(|t| t.dark == dark).collect();
                    let n = list.len();
                    let cur = if dark { self.settings.dark_theme.clone() } else { self.settings.light_theme.clone() };
                    let mut scroller = div().flex().gap(px(12.)).px(px(16.)).py(px(14.));
                    for t in list {
                        scroller = scroller.child(self.theme_card(t, t.name == cur, dark, cx));
                    }
                    let handle = &self.sheet.as_ref().unwrap().themes[mi];
                    let title = div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(if dark { "Dark Mode" } else { "Light Mode" })
                        .when(dark == dark_active, |d| d.child(div().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(c(MUTE)).child("— Active")))
                        .into_any_element();
                    let fade = |left: bool| {
                        div().absolute().top_0().bottom_0().w(px(16.)).when(left, |d| d.left_0()).when(!left, |d| d.right_0()).bg(linear_gradient(
                            if left { 90. } else { 270. },
                            linear_color_stop(mix(SIDE, FG, 0.04), 0.),
                            linear_color_stop(gpui::transparent_black(), 1.),
                        ))
                    };
                    v = v.child(group(
                        title,
                        Some(div().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(c(MUTE)).child(format!("{n} themes")).into_any_element()),
                        boxd()
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .overflow_hidden()
                                    .border_b_1()
                                    .border_color(c(LINE))
                                    .child(div().id(SharedString::from(format!("tscroll-{mi}"))).w_full().overflow_x_scroll().track_scroll(handle).child(scroller))
                                    .child(fade(true))
                                    .child(fade(false)),
                            )
                            .child(row(txt("Use extended theme palette"), Some(txt("Off uses a standard set of extended colours")), self.toggle(&format!("extended{mi}"), true, cx).into_any_element())),
                    ));
                }
                v = v.child(group(txt("Import Theme"), None, boxd().child(row(txt("Import a Ghostty or iTerm theme file"), Some(txt("Saved to ~/.config/turing/themes")), self.btn("import", "Import", None, None, cx).into_any_element()))));
            }
            "terminal" => {
                v = v.child(group(
                    txt("Terminal"),
                    None,
                    boxd()
                        .child(row(txt("Font"), Some(txt("JetBrains Mono 12.5")), self.btn("font", "Change…", None, None, cx).into_any_element()))
                        .child(row(txt("Cursor"), Some(txt("Block, no blink (from your Ghostty config)")), self.seg_ctl("cursorStyle", &[("block", "Block"), ("bar", "Bar")], cx).into_any_element()))
                        .child(row(
                            txt("Cursor animation"),
                            Some(txt("The cursor glides to where you type, like Rex and Zed. Trail stretches it as it moves")),
                            self.seg_ctl("tcursor", &[("off", "Off"), ("smooth", "Smooth"), ("trail", "Smooth + trail")], cx).into_any_element(),
                        ))
                        .child(row(txt("Renderer"), Some(txt("libghostty-vt with our GPU renderer")), div().text_size(px(12.)).text_color(c(MUTE)).child("vt 1.0.2").into_any_element())),
                ));
            }
            "shortcuts" => {
                let mut t = boxd();
                let mut rows: Vec<(String, String, String)> = self.acts().into_iter().filter(|a| !a.3.is_empty() && a.0 != "@" && a.0 != "~").map(|a| (a.1, a.0.to_string(), a.3)).collect();
                rows.push(("Command palette".into(), "client.palette.toggle".into(), crate::palette::keys("⌘K")));
                for (n, api, k) in rows {
                    t = t.child(
                        div()
                            .h(px(34.))
                            .px(px(14.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .border_b_1()
                            .border_color(c(LINE))
                            .child(div().flex_1().child(n))
                            .child(div().w(px(200.)).font_family(MONO).text_size(px(11.5)).text_color(c(MUTE)).child(api))
                            .child(div().w(px(130.)).flex().justify_end().font_family(MONO).text_size(px(12.)).text_color(c(MUTE)).child(k)),
                    );
                }
                v = v.child(group(txt("Shortcuts"), None, t));
            }
            "agents" => {
                let opts: Vec<(&'static str, &'static str)> = AGENTS.iter().map(|a| (a.0, a.1)).collect();
                let mut clis = boxd();
                for a in AGENTS {
                    clis = clis.child(row(
                        txt(a.1),
                        Some(div().flex().gap(px(4.)).child(div().font_family(MONO).child(a.2)).child("·").child(a.5).into_any_element()),
                        self.toggle(&format!("cli-{}", a.0), a.0 != "antigravity", cx).into_any_element(),
                    ));
                }
                clis = clis.child(row(txt("Agents may arrange panes"), Some(txt("They call the same actions you do")), self.seg_ctl("agentsView", &[("on", "Allowed"), ("ask", "Ask"), ("off", "Off")], cx).into_any_element()));
                v = v
                    .child(group(
                        txt("Agents"),
                        None,
                        boxd().child(row(txt("Default agent"), Some(txt(&format!("{} opens it beside the focused pane, pointed at the loop", crate::palette::agent_key()))), self.seg_ctl("agent", &opts, cx).into_any_element())),
                    ))
                    .child(group(
                        div().flex().items_center().gap(px(6.)).child("Agent CLIs").child(div().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(c(MUTE)).child("— each gets the Turing skill and tools")).into_any_element(),
                        None,
                        clis,
                    ));
            }
            "notifications" => {
                v = v.child(group(
                    txt("Notifications"),
                    None,
                    boxd()
                        .child(row(txt("Phone"), Some(txt("Paired over your ntfy server")), self.btn("test", "Send test", None, None, cx).into_any_element()))
                        .child(row(txt("Notify me for"), None, self.seg_ctl("notify", &[("needs", "Needs you"), ("all", "Everything")], cx).into_any_element())),
                ));
            }
            _ => {
                let acts = div()
                    .flex()
                    .gap(px(6.))
                    .child(self.btn("lua-edit", "Open in editor", None, Some(Act::LuaEdit), cx))
                    .child(self.btn("lua-copy", "Copy", None, Some(Act::LuaCopy), cx));
                v = v.child(group(
                    div().flex().items_center().gap(px(6.)).child("Config file").child(div().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(c(MUTE)).child("— ~/.config/turing/init.lua")).into_any_element(),
                    Some(acts.into_any_element()),
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(c(MUTE))
                                .child("Settings here, turing config set and agents all edit this one file. Turing reloads it on save, and a bad edit is refused with the line number, so the last good config stays live."),
                        )
                        .child(
                            div()
                                .rounded(px(12.))
                                .bg(ca(FG, 0.04))
                                .border_1()
                                .border_color(c(LINE))
                                .p(px(14.))
                                .font_family(MONO)
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(self.lua_styled()),
                        ),
                ));
            }
        }
        let _ = now;
        v
    }

    /// The mockup's `themeCard`: 176x100 in the theme's own colours, name below.
    fn theme_card(&self, t: Theme, on: bool, dark: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let name = t.name;
        let raw = |v: u32| -> gpui::Hsla { gpui::rgb(v).into() };
        let dots = (0..8).map(|i| {
            let col = if i == 0 { mix_rgb(t.bg, t.fg, 0.18) } else { t.ansi[i] };
            div().size(px(17.)).ml(px(if i == 0 { 0. } else { -5. })).rounded(px(9.)).bg(raw(col)).border_2().border_color(raw(t.bg))
        });
        div()
            .id(SharedString::from(format!("tc-{name}")))
            .flex_none()
            .relative()
            .flex()
            .flex_col()
            .gap(px(7.))
            .w(px(176.))
            .text_size(px(12.))
            .text_color(if on { c(FG) } else { c(MUTE) })
            .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
            .cursor_pointer()
            .hover(|s| s.top(px(-2.)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, window, cx| {
                    s.input();
                    if dark {
                        s.settings.dark_theme = name.into();
                        s.settings.appearance = "dark".into();
                    } else {
                        s.settings.light_theme = name.into();
                        s.settings.appearance = "light".into();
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
                    .border_color(if on { c(SIDE) } else { gpui::transparent_black() })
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
            .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis().child(name))
    }

    pub fn render_settings(&mut self, now: Instant, animating: &mut bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sh = self.sheet.as_ref()?;
        let pin = progress(sh.opened, now, T_FLOAT);
        let pout = sh.closing.map(|t| progress(t, now, T_FLOAT)).unwrap_or(0.0);
        if sh.closing.is_some() && pout >= 1.0 {
            self.sheet = None;
            return None;
        }
        if pin < 1.0 || sh.closing.is_some() {
            *animating = true;
        }
        let k = pin.min(1.0 - pout);
        let e = if sh.closing.is_some() { k } else { ease(pin) };
        // centre the theme scrollers on their selections once laid out
        if self.center_themes {
            let sh = self.sheet.as_ref().unwrap();
            let mut done = true;
            for (mi, dark) in [(0usize, false), (1usize, true)] {
                let cur = if dark { &self.settings.dark_theme } else { &self.settings.light_theme };
                let idx = themes().filter(|t| t.dark == dark).position(|t| &t.name == cur).unwrap_or(0);
                let w = f32::from(sh.themes[mi].bounds().size.width);
                if w <= 0. {
                    done = false;
                    continue;
                }
                let x = 16. + idx as f32 * 188. + 88. - w / 2.;
                sh.themes[mi].set_offset(point(px(-x.max(0.)), px(0.)));
            }
            if done {
                self.center_themes = false;
            } else {
                *animating = true;
            }
        }
        let sh = self.sheet.as_ref().unwrap();
        let page = sh.page;
        let (vw, vh) = self.viewport;
        let narrow = vw <= 760.;
        // scale .97 -> 1 (faked: the window shrinks 3 % about its centre; GPUI has no transform on divs)
        let sc = 0.97 + 0.03 * e;
        let w = vw.min(920.) * sc;
        let h = vh.min(640.).min(vh * 0.92) * sc;
        let x = (vw - w) / 2.;
        let y = (vh - h) / 2. + 6. * (1. - e);
        let mut nav = div()
            .w(px(220.))
            .flex_none()
            .h_full()
            .bg(ca(FG, 0.02))
            .border_r_1()
            .border_color(c(LINE))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .h(px(30.))
                    .mb(px(8.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .bg(ca(FG, 0.06))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_color(c(MUTE))
                    .text_size(px(12.5))
                    .child(icon(Icon::Search, 14., c(MUTE)))
                    .child("Search Settings"),
            );
        for (i, p) in PAGES.iter().enumerate() {
            if matches!(i, 2 | 4 | 8) {
                nav = nav.child(div().h(px(10.)));
            }
            let on = p.0 == page;
            let id = p.0;
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("snav-{id}")))
                    .h(px(36.))
                    .px(px(7.))
                    .rounded(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .when(on, |d| d.bg(ca(FG, 0.11)))
                    .when(!on, |d| d.hover(|s| s.bg(ca(FG, 0.06))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            s.input();
                            if let Some(sh) = &mut s.sheet {
                                sh.page = id;
                                sh.scroll.set_offset(point(px(0.), px(0.)));
                            }
                            s.center_themes = true;
                            cx.notify();
                        }),
                    )
                    .child(tile(p.2, p.3, p.4, 24.))
                    .child(p.1),
            );
        }
        let title = PAGES.iter().find(|p| p.0 == page).map(|p| p.1).unwrap_or("");
        let body = div()
            .id("sbody")
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&sh.scroll)
            .child(div().h(px(56.)).px(px(24.)).flex().items_center().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().w_full().px(px(24.)).pb(px(28.)).child(self.render_page(page, now, cx)));
        Some(
            div()
                .id("sheet")
                .absolute()
                .size_full()
                .bg(gpui::hsla(0., 0., 0., 0.22 * k))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        s.close_settings();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("swin")
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px(w))
                        .h(px(h))
                        .opacity(k)
                        .bg(c(SIDE))
                        .border_1()
                        .border_color(c(LINE))
                        .rounded(px(16.))
                        .overflow_hidden()
                        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.45), offset: point(px(0.), px(30.)), blur_radius: px(90.), spread_radius: px(0.), inset: false }])
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .flex()
                        .when(!narrow, |d| d.child(nav))
                        .child(body),
                )
                .into_any_element(),
        )
    }
}

