//! Live workspace device selection. SSH needs no Turing server.
use crate::{
    live::hosts::{Hosts, Probe},
    panes::{Dir, Kind},
    shell::Shell,
    terminal::Session,
    theme::*,
};
use gpui::{AnyElement, App, Context, Entity, Keystroke, MouseButton, div, prelude::*, px};
use std::collections::HashMap;
use web_time::Instant;

#[derive(Default)]
pub struct Picker {
    pub open: bool,
    pub hosts: Option<Entity<Hosts>>,
    pub parked: HashMap<String, Session>,
    user: String,
    error: Option<String>,
}

// The helper takes a whitespace-separated argv. Only pass one destination argument.
fn destination(user: &str, host: &str) -> Option<String> {
    let valid = |s: &str| {
        !s.is_empty()
            && !s.starts_with('-')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if !valid(host)
        || (!user.is_empty() && !valid(user))
        || host.split('.').any(str::is_empty)
        || user == "."
        || user == ".."
    {
        return None;
    }
    let target = if user.is_empty() {
        host.to_string()
    } else {
        format!("{user}@{host}")
    };
    (target.len() <= 240).then_some(target)
}

impl Shell {
    pub fn dashboard_name(&self, cx: &App) -> String {
        self.live
            .as_ref()
            .map(|l| {
                l.read(cx)
                    .base
                    .split_once("://")
                    .map(|(_, s)| s)
                    .unwrap_or("Server")
                    .split(&[':', '/'][..])
                    .next()
                    .unwrap_or("Server")
                    .to_string()
            })
            .unwrap_or_default()
    }

    pub fn show_devices(&mut self, cx: &mut Context<Self>) {
        let Some(live) = self.live.as_ref() else {
            return;
        };
        self.devices.open = true;
        self.devices.error = None;
        self.palette = None;
        self.menu = None;
        if let Some(hosts) = &self.devices.hosts {
            hosts.update(cx, |h, cx| h.refresh(cx));
        } else {
            let hosts = Hosts::with_http(live.read(cx).http.clone(), cx);
            cx.observe(&hosts, |_, _, cx| cx.notify()).detach();
            self.devices.hosts = Some(hosts);
        }
        cx.notify();
    }

    pub fn device_key(&mut self, k: &Keystroke, cx: &mut Context<Self>) {
        if !self.devices.open {
            self.show_devices(cx);
            return;
        }
        match k.key.as_str() {
            "escape" => self.devices.open = false,
            "backspace" => {
                self.devices.user.pop();
            }
            "d" if k.modifiers.platform => self.devices.open = false,
            "r" if k.modifiers.platform => self.show_devices(cx),
            _ if !k.modifiers.platform && !k.modifiers.control => {
                if let Some(c) = k
                    .key_char
                    .as_deref()
                    .or(Some(&k.key))
                    .filter(|s| s.len() == 1)
                {
                    if self.devices.user.len() < 64
                        && c.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                    {
                        self.devices.user.push_str(c);
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn focus_kind(&mut self, kind: Kind) {
        if let Some(id) = self
            .panes
            .visible()
            .into_iter()
            .find(|id| self.panes.panes[id].kind == kind)
        {
            self.panes.set_focus(id, Instant::now());
        } else {
            self.split(Dir::Row, kind);
        }
    }

    pub fn connect_device(&mut self, index: usize, ssh: bool, cx: &mut Context<Self>) {
        let Some(hosts) = &self.devices.hosts else {
            return;
        };
        let registry = hosts.read(cx);
        let Some(h) = registry.hosts.get(index) else {
            return;
        };
        let d = &h.device;
        if !d.online {
            return;
        }
        if ssh {
            let previous = self.terminal.as_ref().map(|t| t.target.clone());
            let host = if d.dns.is_empty() {
                d.ips.first().unwrap_or(&d.host)
            } else {
                &d.dns
            };
            let key = if d.is_self {
                String::new()
            } else {
                let Some(target) = destination(&self.devices.user, host) else {
                    self.devices.error = Some("Check the SSH username and device name.".into());
                    cx.notify();
                    return;
                };
                target
            };
            if let Some(t) = self.terminal.take() {
                self.devices.parked.insert(t.target.clone(), t);
            }
            let mut t = self
                .devices
                .parked
                .remove(&key)
                .unwrap_or_else(|| Session::for_target(key.clone(), cx));
            if !key.is_empty() {
                if let Err(e) = t.launch() {
                    self.devices.error = Some(e.to_string());
                    self.devices.parked.insert(key, t);
                    self.terminal = previous.and_then(|old| self.devices.parked.remove(&old));
                    cx.notify();
                    return;
                }
            }
            self.terminal = Some(t);
            self.focus_kind(Kind::Term);
        } else {
            if !matches!(h.probe, Probe::Server(_)) {
                return;
            }
            let Some(live) = registry.live(d.name()).cloned() else {
                return;
            };
            if self.live.as_ref() != Some(&live) {
                cx.observe(&live, |_, _, cx| cx.notify()).detach();
                self.live = Some(live);
                self.run_pick.clear();
                self.live_hover = None;
                self.step_t = None;
            }
            self.focus_kind(Kind::Runs);
        }
        self.devices.open = false;
        cx.notify();
    }

    pub fn device_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let registry = self.devices.hosts.as_ref().unwrap().read(cx);
        let button = |label: &'static str| {
            div()
                .px(px(10.))
                .py(px(5.))
                .rounded(px(5.))
                .bg(ca(FG, 0.07))
                .cursor_pointer()
                .child(label)
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .rounded(px(14.))
            .border_1()
            .border_color(c(LINE))
            .bg(c(PANE))
            .text_color(c(FG))
            .text_size(px(13.))
            .w(px(570.))
            .max_w_full()
            .max_h_full()
            .p(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().text_size(px(18.)).child("Tailscale devices"))
                    .child(div().flex_1())
                    .child(button("Refresh").id("refresh-hosts").on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| s.show_devices(cx)),
                    ))
                    .child(button("Close").id("close-hosts").on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            s.devices.open = false;
                            cx.notify()
                        }),
                    )),
            )
            .child(
                div()
                    .text_color(c(MUTE))
                    .child("Choose a dashboard for all data panes or SSH for all terminal panes."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child("SSH username")
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .font_family(MONO)
                            .bg(c(BG))
                            .rounded(px(6.))
                            .p(px(9.))
                            .child(if self.devices.user.is_empty() {
                                "│ Type here, or use your SSH default".to_string()
                            } else {
                                format!("{}│", self.devices.user)
                            }),
                    ),
            );
        if let Some(msg) = self.devices.error.as_ref().or(registry.cli_error.as_ref()) {
            panel = panel.child(div().text_color(c(BAD)).child(msg.clone()));
        }
        let mut list = div()
            .id("tailnet-list")
            .overflow_y_scroll()
            .min_h(px(0.))
            .max_h(px(375.));
        if registry.scanning && registry.hosts.is_empty() {
            list = list.child("Checking devices and Turing servers…");
        } else if registry.hosts.is_empty() {
            list = list.child("No devices found. Check Tailscale and refresh.");
        } else {
            for (i, h) in registry.hosts.iter().enumerate() {
                let d = &h.device;
                let (label, color) = match h.probe {
                    Probe::Checking => ("Online · checking dashboard…".into(), MUTE),
                    Probe::Offline => ("Offline".into(), MUTE),
                    Probe::NoServer(_) => ("Online · no dashboard".into(), WAIT),
                    Probe::Server(n) => (format!("{} runs", n.runs), OK),
                };
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(54.))
                    .border_t_1()
                    .border_color(c(LINE))
                    .child(div().size(px(7.)).rounded(px(4.)).bg(c(color)))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .child(d.name().to_string())
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(c(MUTE))
                                    .child(format!("{}  ·  {label}", d.os)),
                            ),
                    );
                if matches!(h.probe, Probe::Server(_)) {
                    row = row.child(
                        button("Dashboard")
                            .bg(ca(FOCUS, 0.13))
                            .id(("dashboard", i))
                            .hover(|s| s.bg(ca(FOCUS, 0.22)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, _, _, cx| s.connect_device(i, false, cx)),
                            ),
                    );
                }
                if d.online {
                    row = row.child(
                        button(if d.is_self { "This Mac" } else { "SSH" })
                            .id(("shell", i))
                            .hover(|s| s.bg(ca(FG, 0.14)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, _, _, cx| s.connect_device(i, true, cx)),
                            ),
                    );
                }
                list = list.child(row);
            }
        }
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(14.))
            .bg(gpui::hsla(0., 0., 0., 0.48))
            .occlude()
            .child(panel.child(list))
            .into_any_element()
    }
}

#[test]
fn ssh_destination_is_one_argument() {
    assert_eq!(
        destination("owen", "host.tail.ts.net").as_deref(),
        Some("owen@host.tail.ts.net")
    );
    assert_eq!(destination("", "100.64.0.1").as_deref(), Some("100.64.0.1"));
    for bad in ["-x", "../x", "a b", "a@b", ".."] {
        assert!(destination(bad, "host").is_none());
        assert!(destination("", bad).is_none());
    }
}

impl Shell {
    pub fn launcher(&self, cx: &mut Context<Self>) -> AnyElement {
        let (status, tint) = self.connection_label(cx);
        let heading = |s: &'static str| {
            div()
                .text_size(px(13.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(c(MUTE))
                .px(px(10.))
                .mb(px(8.))
                .child(s)
        };
        let mut actions = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .w(px(272.))
            .child(heading("Open"));
        for (i, (ic, label, hint, kind)) in [
            (Icon::Server, "Connect a device", "⌘D", None),
            (Icon::Term, "Terminal", "", Some(Kind::Term)),
            (Icon::Chart, "Runs and chart", "", Some(Kind::Runs)),
            (Icon::Pulse, "System health", "", Some(Kind::Health)),
            (Icon::Plus, "New pane", "⌘N", None),
        ]
        .into_iter()
        .enumerate()
        {
            actions = actions.child(
                div()
                    .id(("launch", i))
                    .h(px(38.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .cursor_pointer()
                    .hover(|s| s.bg(ca(FG, 0.065)))
                    .child(icon(ic, 16., c(if i == 0 { FOCUS } else { MUTE })))
                    .child(label)
                    .child(div().flex_1())
                    .child(div().text_color(c(MUTE)).text_size(px(12.)).child(hint))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            if let Some(k) = kind {
                                s.focus_kind(k);
                                if k == Kind::Runs {
                                    s.focus_kind(Kind::Chart);
                                }
                            } else if i == 0 {
                                s.show_devices(cx)
                            } else {
                                s.open_palette(crate::palette::Picker::NewPane(Dir::Row), "");
                            }
                            cx.notify();
                        }),
                    ),
            );
        }
        let mut recent = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap(px(3.))
            .child(heading("Recent batches"));
        let groups = self
            .live
            .as_ref()
            .map(|l| crate::live::view::runs_groups(&l.read(cx).model))
            .unwrap_or_default();
        if groups.is_empty() {
            let hint = if tint == BAD {
                "Select a dashboard in Devices to see runs here. SSH is still available."
            } else {
                "Batches appear here when your server reports runs."
            };
            recent = recent.child(
                div()
                    .max_w(px(320.))
                    .px(px(10.))
                    .text_color(c(MUTE))
                    .line_height(px(21.))
                    .child(hint),
            );
        }
        for (i, g) in groups.into_iter().take(5).enumerate() {
            let Some(first) = g.rows.first() else {
                continue;
            };
            let run = first.id.clone();
            let trend: Vec<f32> = self
                .live
                .as_ref()
                .and_then(|l| l.read(cx).model.runs.iter().find(|r| r.id == run))
                .map(|r| r.eval_spark.iter().flatten().map(|v| *v as f32).collect())
                .unwrap_or_default();
            let n = g.rows.len();
            recent = recent.child(
                div()
                    .id(("recent", i))
                    .h(px(38.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .cursor_pointer()
                    .rounded(px(6.))
                    .hover(|s| s.bg(ca(FG, 0.065)))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(MONO)
                            .text_size(px(13.))
                            .child(g.title),
                    )
                    .when(trend.len() > 1, |row| {
                        row.child(
                            crate::widgets::sparkline(trend, FOCUS, 1.25)
                                .w(px(62.))
                                .h(px(18.)),
                        )
                    })
                    .child(
                        div()
                            .text_color(c(MUTE))
                            .text_size(px(12.))
                            .w(px(54.))
                            .flex()
                            .justify_end()
                            .child(format!("{n} run{}", if n == 1 { "" } else { "s" })),
                    )
                    .child(icon(Icon::ChevR, 13., c(MUTE)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            s.focus_kind(Kind::Runs);
                            s.run_pick.insert(s.panes.focus, run.clone());
                            s.focus_kind(Kind::Chart);
                            cx.notify();
                        }),
                    ),
            );
        }
        let wide = self.viewport.0 > 790.;
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(if wide { 748. } else { 320. }))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .text_size(px(14.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.))
                            .px(px(10.))
                            .pb(px(23.))
                            .mb(px(20.))
                            .border_b_1()
                            .border_color(c(LINE))
                            .child(icon(Icon::Server, 32., c(FOCUS)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(
                                        div()
                                            .text_size(px(22.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(self.dashboard_name(cx)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(7.))
                                            .text_size(px(12.))
                                            .text_color(c(MUTE))
                                            .child(div().rounded(px(4.)).size(px(6.)).bg(c(tint)))
                                            .child(status),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(50.))
                            .child(actions)
                            .when(wide, |d| d.child(recent)),
                    ),
            )
            .into_any_element()
    }
}
