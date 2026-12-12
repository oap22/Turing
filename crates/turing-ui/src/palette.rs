//! The command palette and its pickers (the mockup's `ACTS`, `openRoot`, `openPicker`,
//! `pickFrom`, `newPanePicker`, `addMachineFlow`, `pickMachineIcon`).
//!
//! One registry of actions, each with an API name, icon and shortcut. The palette shows
//! them fuzzy-matched; `>` keeps actions, `@` machines and `~` agent sessions. Pickers are
//! the same panel with a title and their own item list; picking may open the next picker.

use crate::data::{self, AGENTS, FOUND};
use crate::motion::{T_PAL, ease, progress};
use crate::panes::{Dir, Kind};
use crate::shell::{Shell, ViewKind};
use crate::theme::*;
use gpui::{AnyElement, BoxShadow, Context, FontWeight, MouseButton, ScrollHandle, SharedString, Window, div, point, prelude::*, px};
use web_time::Instant;

/// Everything the palette, keys, menus and buttons can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// pin a run pane to (arm, seed) from "Pick a run ▾"
    PinRun(crate::panes::PaneId, usize, usize),
    NewPane(Dir),
    NewPaneKind(Dir, usize),
    NewPaneOn(Dir, usize, usize),
    SplitRight,
    SplitDown,
    Zoom,
    ClosePane,
    UndoClose,
    OpenAgent(Option<usize>),
    Picker(Picker),
    /// a `pickFrom` choice: settings key, value
    SetOpt(&'static str, &'static str),
    /// 0 = all, k = machine k-1
    Machine(usize),
    AddHost(String, String, Icon, bool),
    AddMachineWith(String, String, Icon, bool, Icon),
    SetIcon(usize, Icon),
    ConfigOpen,
    LuaEdit,
    LuaCopy,
    Delete(&'static str),
    SplitKind(Kind),
    SetSectionMachine(usize, usize),
    CloseSection(usize),
    AddSection(usize),
    AddSectionMenu,
    Panes,
    Agents,
    QuickLook,
    Settings,
    ThemeSet,
    SlowMo,
    Onboarding,
    Reconnect,
    Open(&'static str),
    FocusSection(usize),
    // prototype extras (perf and benches)
    Overlay,
    ResetBoard,
    ResetPanes,
    ResetChart,
    PanBench,
    AnimBench,
    FocusNext,
    Btop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Picker {
    Root,
    NewPane(Dir),
    NewPaneMachine(Dir, usize),
    Agent,
    Opt(&'static str),
    Machine,
    AddMachine,
    AddIcon(String, String, Icon, bool),
    IconWhich,
    IconFor(usize),
    Delete,
}

pub struct PItem {
    pub icon: Icon,
    pub title: String,
    pub sub: String,
    /// sub is an API name (mono)
    pub mono: bool,
    pub detail: String,
    pub act: Act,
    /// not allowed here (PANES.md §3): dimmed, can't be picked, `sub` says why
    pub dis: bool,
}
fn it(icon: Icon, title: impl Into<String>, sub: impl Into<String>, mono: bool, detail: impl Into<String>, act: Act) -> PItem {
    PItem { icon, title: title.into(), sub: sub.into(), mono, detail: detail.into(), act, dis: false }
}

pub struct Palette {
    pub query: String,
    pub sel: usize,
    pub opened: Instant,
    pub picker: Picker,
    pub scroll: ScrollHandle,
}
impl Palette {
    pub fn new(picker: Picker, query: &str) -> Self {
        Self { query: query.into(), sel: 0, opened: Instant::now(), picker, scroll: ScrollHandle::new() }
    }
}

/// The mockup's `PKINDS`: the eight new-pane kinds.
pub const PKINDS: [(&str, &str, Icon, &str); 8] = [
    ("health", "Health", Icon::Gauge, "GPU, memory, temperature and power at a glance"),
    ("btop", "btop", Icon::Term, "Runs btop on the machine in a terminal"),
    ("term", "Terminal", Icon::Term, "Attach to the shared turing-ptyd session"),
    ("claude", "Agent", Icon::Sparkle, "Claude Code, Codex, pi, opencode or Antigravity, pointed at the loop"),
    ("runs", "Runs", Icon::List, "Runs on the machine, with progress"),
    ("chart", "Chart", Icon::Chart, "Compare variants in the selected batch"),
    ("batch", "Batch", Icon::Grid, "Each arm against control, one dot per seed"),
    ("state", "State", Icon::Pulse, "What is happening, in one sentence"),
];
pub fn pkind(i: usize) -> Kind {
    match PKINDS[i].0 {
        "health" => Kind::Health,
        "btop" => Kind::Btop,
        "runs" => Kind::Runs,
        "chart" => Kind::Chart,
        "batch" => Kind::Batch,
        "state" => Kind::State,
        _ => Kind::Term,
    }
}

/// The `pickFrom` option lists: (settings key, title, [(value, label)]).
pub fn opt_list(key: &str) -> (&'static str, &'static [(&'static str, &'static str)]) {
    match key {
        "appearance" => ("Appearance", &[("system", "System"), ("light", "Light"), ("dark", "Dark")]),
        "material" => ("Pane material", &[("glass", "Glass"), ("classic", "Classic")]),
        "motion" => ("Animation style", &[("natural", "Natural"), ("snappy", "Snappy"), ("off", "Off")]),
        "tcursor" => ("Terminal cursor animation", &[("smooth", "Smooth"), ("trail", "Smooth + trail"), ("off", "Off")]),
        "mbar" => ("Machine bar", &[("left", "Left"), ("top", "Top"), ("bottom", "Bottom"), ("right", "Right"), ("off", "Hidden")]),
        _ => (
            "Default agent",
            &[("claude", "Claude Code"), ("codex", "Codex"), ("pi", "pi"), ("opencode", "opencode"), ("antigravity", "Antigravity")],
        ),
    }
}

/// The mockup's `fuzzy()`: in-order characters, consecutive matches score 3, others 1; -1 = no match.
pub fn fuzzy(q: &str, s: &str) -> i32 {
    let q = q.to_lowercase();
    let s: Vec<char> = s.to_lowercase().chars().collect();
    let (mut i, mut sc, mut last) = (0usize, 0i32, -2i64);
    for ch in q.chars() {
        let Some(j) = (i..s.len()).find(|&j| s[j] == ch) else { return -1 };
        sc += if j as i64 == last + 1 { 3 } else { 1 };
        last = j as i64;
        i = j + 1;
    }
    sc
}

/// Shortcut labels as the platform shows them: "⇧⌘N" stays on Mac, "Ctrl+Shift+N" elsewhere.
pub fn keys(k: &str) -> String {
    if cfg!(target_os = "macos") || k.is_empty() {
        return k.to_string();
    }
    let (mut ctrl, mut shift, mut rest) = (false, false, String::new());
    for ch in k.chars() {
        match ch {
            '⌘' | '⌃' => ctrl = true,
            '⇧' => shift = true,
            '↩' => rest.push_str("Enter"),
            c => rest.push(c),
        }
    }
    format!("{}{}{rest}", if ctrl { "Ctrl+" } else { "" }, if shift { "Shift+" } else { "" })
}
/// Machine-bar keys: ⌃N on Mac, Alt+N elsewhere (decided by Owen).
pub fn mkey(n: usize) -> String {
    if cfg!(target_os = "macos") { format!("⌃{n}") } else { format!("Alt+{n}") }
}
/// ⌃⌘C on Mac; Ctrl+Alt+C elsewhere (Ctrl+Ctrl is not a chord).
pub fn agent_key() -> String {
    if cfg!(target_os = "macos") { "⌃⌘C".into() } else { "Ctrl+Alt+C".into() }
}

impl Shell {
    /// The root registry (ACTS): (api, title, icon, keys, act, sub).
    pub fn acts(&self) -> Vec<(&'static str, String, Icon, String, Act, String)> {
        let chart = if self.is_live() { "Chart".into() } else { crate::panes::title(Kind::Chart, self.panes.sel) };
        let mut v: Vec<(&'static str, String, Icon, String, Act, String)> = vec![
            ("pane.new", "New Pane…".into(), Icon::Plus, keys("⌘N"), Act::Picker(Picker::NewPane(Dir::Row)), String::new()),
            ("pane.new.down", "New Pane Below…".into(), Icon::Rows, keys("⇧⌘N"), Act::Picker(Picker::NewPane(Dir::Col)), String::new()),
            ("pane.split.right", "Split Right".into(), Icon::Cols, keys("⌘D"), Act::SplitRight, String::new()),
            ("pane.split.down", "Split Down".into(), Icon::Rows, keys("⇧⌘D"), Act::SplitDown, String::new()),
            ("pane.zoom", "Zoom Pane".into(), Icon::Max, keys("⇧⌘↩"), Act::Zoom, String::new()),
            ("pane.close", "Close Pane".into(), Icon::X, keys("⌘W"), Act::ClosePane, String::new()),
            ("session.undo_close", "Undo Close".into(), Icon::Undo, keys("⇧⌘T"), Act::UndoClose, String::new()),
            ("agent.open", "Open Default Agent".into(), Icon::Sparkle, agent_key(), Act::OpenAgent(None), String::new()),
            ("agent.open.pick", "Open Agent…".into(), Icon::Bot, String::new(), Act::Picker(Picker::Agent), String::new()),
            ("client.default_agent", "Change Default Agent…".into(), Icon::Bot, String::new(), Act::Picker(Picker::Opt("agent")), String::new()),
            ("machine.focus", "Switch to Machine…".into(), Icon::Server, mkey(1), Act::Picker(Picker::Machine), String::new()),
            ("client.machine_bar", "Move Machine Bar…".into(), Icon::Cols, String::new(), Act::Picker(Picker::Opt("mbar")), String::new()),
            ("machine.add", "Add Machine…".into(), Icon::Plus, String::new(), Act::Picker(Picker::AddMachine), String::new()),
            ("machine.icon", "Change Machine Icon…".into(), Icon::Palette, String::new(), Act::Picker(Picker::IconWhich), String::new()),
            ("client.config.open", "Open Config (init.lua)".into(), Icon::List, String::new(), Act::ConfigOpen, String::new()),
            ("loop.delete", "Delete Agent Session…".into(), Icon::X, String::new(), Act::Picker(Picker::Delete), String::new()),
            ("term.open", "New Terminal".into(), Icon::Term, String::new(), Act::SplitKind(Kind::Term), String::new()),
            ("term.btop", "Open btop".into(), Icon::Gauge, String::new(), Act::SplitKind(Kind::Btop), String::new()),
            ("pane.open.health", "Open Health Pane".into(), Icon::Gauge, String::new(), Act::SplitKind(Kind::Health), String::new()),
            ("pane.open.runs", "Open Runs Pane".into(), Icon::List, String::new(), Act::SplitKind(Kind::Runs), String::new()),
            ("pane.open.chart", format!("Open {chart} Pane"), Icon::Chart, String::new(), Act::SplitKind(Kind::Chart), String::new()),
            ("pane.open.batch", "Open Batch b03 Pane".into(), Icon::Grid, String::new(), Act::SplitKind(Kind::Batch), String::new()),
            ("pane.open.state", "Open State Pane".into(), Icon::Pulse, String::new(), Act::SplitKind(Kind::State), String::new()),
            ("section.add", "Add Machine Section…".into(), Icon::Server, String::new(), Act::AddSectionMenu, String::new()),
            ("client.view.panes", "Show Panes".into(), Icon::Cols, keys("⌘1"), Act::Panes, String::new()),
            ("client.view.agents", "Show Agents".into(), Icon::Grid, keys("⌘2"), Act::Agents, String::new()),
            ("client.quick_look", "Quick Look".into(), Icon::Eye, keys("⌘Y"), Act::QuickLook, String::new()),
            ("client.settings", "Settings…".into(), Icon::Gear, keys("⌘,"), Act::Settings, String::new()),
            ("theme.set", "Change Theme…".into(), Icon::Palette, String::new(), Act::ThemeSet, String::new()),
            ("client.appearance", "Change Appearance…".into(), Icon::Palette, String::new(), Act::Picker(Picker::Opt("appearance")), String::new()),
            ("client.material", "Change Pane Material…".into(), Icon::Eye, String::new(), Act::Picker(Picker::Opt("material")), String::new()),
            ("client.motion", "Change Animation Style…".into(), Icon::Sparkle, String::new(), Act::Picker(Picker::Opt("motion")), String::new()),
            (
                "client.terminal_cursor",
                "Change Terminal Cursor Animation…".into(),
                Icon::Term,
                String::new(),
                Act::Picker(Picker::Opt("tcursor")),
                String::new(),
            ),
            ("client.slowmo", "Toggle Slow Motion (5×)".into(), Icon::Clock, String::new(), Act::SlowMo, String::new()),
            ("client.onboarding", "Replay Onboarding…".into(), Icon::Flask, String::new(), Act::Onboarding, String::new()),
            ("client.reconnect_demo", "Simulate Lost Connection".into(), Icon::Alert, String::new(), Act::Reconnect, String::new()),
            // prototype extras, kept from v1/v2 (perf work)
            ("debug.perf_overlay", "Toggle Perf Overlay".into(), Icon::Gauge, "F12".into(), Act::Overlay, String::new()),
            ("board.reset", "Reset Board".into(), Icon::Undo, String::new(), Act::ResetBoard, String::new()),
            ("panes.reset", "Reset Panes".into(), Icon::Undo, String::new(), Act::ResetPanes, String::new()),
            ("chart.reset", "Reset Chart View".into(), Icon::Chart, "dbl-click".into(), Act::ResetChart, String::new()),
            ("bench.pan", "Run Chart Pan Benchmark".into(), Icon::Zap, String::new(), Act::PanBench, String::new()),
            ("bench.anim", "Run Animation Benchmark".into(), Icon::Zap, String::new(), Act::AnimBench, String::new()),
        ];
        // One "close all" per machine with panes open (Owen, 8 Dec 2026).
        for (i, sec) in self.panes.sections.iter().enumerate() {
            if sec.ws.is_none() && sec.closing.is_none() {
                let name = data::mname(sec.machine);
                v.push(("section.close", format!("Close All Panes on {name}"), Icon::X, String::new(), Act::CloseSection(i), String::new()));
            }
        }
        for c in self.board.cards.iter().filter(|c| c.col != crate::board::Col::Settled) {
            v.push(("~", c.q.to_string(), Icon::Bot, String::new(), Act::Open(c.id), format!("agent · {}", c.loop_name)));
        }
        for (i, m) in self.machines.iter().enumerate() {
            v.push(("@", m.name.to_string(), m.icon, String::new(), Act::FocusSection(i), format!("machine · {}", m.sub)));
        }
        if self.is_live() {
            v.retain(|a| !matches!(a.0, "~" | "@" | "machine.add" | "machine.icon" | "machine.focus" |
                "client.config.open" | "loop.delete" | "term.btop" | "pane.open.batch" | "pane.open.state" |
                "client.view.agents" | "client.quick_look" | "client.reconnect_demo" | "board.reset" |
                "panes.reset" | "bench.pan" | "bench.anim" | "section.add" | "client.default_agent" |
                "agent.open" | "agent.open.pick" | "client.terminal_cursor" | "chart.reset"));
        }
        v
    }

    /// (title, placeholder, items) for the open palette.
    pub fn pal_items(&self) -> (Option<String>, String, Vec<PItem>) {
        let Some(p) = &self.palette else { return (None, String::new(), vec![]) };
        let q = p.query.trim().to_string();
        let ok = |s: &str| q.is_empty() || fuzzy(&q, s) >= 0;
        match &p.picker {
            Picker::Root => {
                let (mut qq, mut f): (String, Option<char>) = (q.clone(), None);
                if let Some(c) = q.chars().next().filter(|c| matches!(c, '>' | '@' | '~')) {
                    f = Some(c);
                    qq = q[1..].trim().to_string();
                }
                let mut scored: Vec<(i32, PItem)> = self
                    .acts()
                    .into_iter()
                    .filter(|a| match f {
                        Some('>') => a.0 != "@" && a.0 != "~",
                        Some('@') => a.0 == "@",
                        Some('~') => a.0 == "~",
                        _ => true,
                    })
                    .map(|a| {
                        let sc = if qq.is_empty() { 1 } else { fuzzy(&qq, &a.1) };
                        let (sub, mono) = if self.is_live() { (String::new(), false) } else if a.5.is_empty() { (a.0.to_string(), true) } else { (a.5.clone(), false) };
                        (sc, it(a.2, a.1, sub, mono, a.3, a.4))
                    })
                    .filter(|x| x.0 >= 0)
                    .collect();
                scored.sort_by(|a, b| b.0.cmp(&a.0));
                (None, if self.is_live() { "Search commands and settings" } else { "Search actions, ~agents, @machines, settings" }.into(), scored.into_iter().take(50).map(|x| x.1).collect())
            }
            Picker::NewPane(d) => (
                Some(format!("New pane {}…", if *d == Dir::Row { "to the right" } else { "below" })),
                "Pane type".into(),
                PKINDS
                    .iter()
                    .enumerate()
                    .filter(|(_, k)| ok(k.1) && (!self.is_live() || matches!(k.0, "runs" | "chart" | "health" | "term")))
                    .map(|(i, k)| {
                        let mut x = it(k.2, k.1, k.3, false, if self.is_live() { String::new() } else { format!("pane.open.{}", k.0) }, Act::NewPaneKind(*d, i));
                        if let Err(why) = self.kind_allowed(pkind(i), self.panes.focus) {
                            x.sub = why;
                            x.dis = true;
                        }
                        x
                    })
                    .collect(),
            ),
            Picker::NewPaneMachine(d, k) => {
                let here = self.panes.section_of(self.panes.focus).and_then(|s| self.panes.sections.get(s)).map(|s| s.machine);
                (
                    Some(format!("{} on which machine?", PKINDS[*k].1)),
                    "Machine".into(),
                    self.machines
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| ok(m.name))
                        .map(|(i, m)| it(m.icon, m.name, m.sub, false, if here == Some(i) { "this section" } else { "" }, Act::NewPaneOn(*d, *k, i)))
                        .collect(),
                )
            }
            Picker::Agent => (
                Some("Open which agent?".into()),
                "Agent CLI".into(),
                AGENTS
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| ok(a.1))
                    .map(|(i, a)| {
                        let def = a.0 == self.settings.agent;
                        it(Icon::Bot, a.1, format!("runs {} · {}", a.2, a.5), false, if def { "default" } else { "" }, Act::OpenAgent(Some(i)))
                    })
                    .collect(),
            ),
            Picker::Opt(key) => {
                let (title, opts) = opt_list(key);
                let cur = self.setting_str(key);
                (
                    Some(format!("{title}…")),
                    String::new(),
                    opts.iter()
                        .filter(|o| ok(o.1))
                        .map(|o| it(if o.0 == cur { Icon::Check } else { Icon::Arrow }, o.1, "", false, "", Act::SetOpt(key, o.0)))
                        .collect(),
                )
            }
            Picker::Machine => {
                let mut v = vec![];
                if ok("All machines") {
                    v.push(it(Icon::Grid, "All machines", "", false, "", Act::Machine(0)));
                }
                for (i, m) in self.machines.iter().enumerate().filter(|(_, m)| ok(m.name)) {
                    v.push(it(m.icon, m.name, m.sub, false, "", Act::Machine(i + 1)));
                }
                (Some("Switch to machine…".into()), "Machine".into(), v)
            }
            Picker::AddMachine => {
                let have = |n: &str| self.machines.iter().any(|m| m.name == n);
                let mut v: Vec<PItem> = FOUND
                    .iter()
                    .filter(|f| !have(f.0) && ok(f.0))
                    .map(|f| it(f.2, f.0, f.1, false, "", Act::AddHost(f.0.into(), f.1.into(), f.2, f.3)))
                    .collect();
                if !q.is_empty() && !have(&q) && !FOUND.iter().any(|f| f.0 == q) {
                    v.push(it(Icon::Plus, format!("Connect to {q}"), "Over SSH", false, "", Act::AddHost(q.clone(), "SSH · new host".into(), Icon::Server, true)));
                }
                (Some("Add a machine".into()), "Found on Tailscale and in ~/.ssh/config, or type a host".into(), v)
            }
            Picker::AddIcon(name, sub, sug, gpu) => {
                let mut ic: Vec<(Icon, &str)> = Icon::MACHINE.to_vec();
                ic.sort_by_key(|m| m.0 != *sug);
                (
                    Some(format!("Pick an icon for {name}")),
                    String::new(),
                    ic.into_iter()
                        .filter(|m| ok(m.1))
                        .map(|m| it(m.0, m.1, "", false, if m.0 == *sug { "suggested" } else { "" }, Act::AddMachineWith(name.clone(), sub.clone(), *sug, *gpu, m.0)))
                        .collect(),
                )
            }
            Picker::IconWhich => (
                Some("Change the icon for which machine?".into()),
                String::new(),
                self.machines
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| ok(m.name))
                    .map(|(i, m)| it(m.icon, m.name, m.sub, false, "", Act::Picker(Picker::IconFor(i))))
                    .collect(),
            ),
            Picker::IconFor(k) => {
                let cur = self.machines.get(*k).map(|m| m.icon);
                (
                    Some(format!("Icon for {}", data::mname(*k))),
                    String::new(),
                    Icon::MACHINE
                        .iter()
                        .filter(|m| ok(m.1))
                        .map(|m| it(m.0, m.1, "", false, if Some(m.0) == cur { "current" } else { "" }, Act::SetIcon(*k, m.0)))
                        .collect(),
                )
            }
            Picker::Delete => (
                Some("Delete which session?".into()),
                "Session".into(),
                self.board.cards.iter().filter(|c| ok(c.q)).map(|c| it(Icon::Bot, c.q, c.loop_name, false, "", Act::Delete(c.id))).collect(),
            ),
        }
    }

    pub fn open_palette(&mut self, picker: Picker, query: &str) {
        self.palette = Some(Palette::new(picker, query));
        self.tip = None;
    }

    /// Keys while the palette is open (PAL-08).
    pub fn palette_key(&mut self, key: &str, ch: Option<&str>, m: gpui::Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.pal_items().2.len();
        let cmd = m.control || m.platform;
        let Some(p) = &mut self.palette else { return };
        match key {
            "escape" => self.palette = None,
            "up" => p.sel = p.sel.saturating_sub(1),
            "p" if m.control && !m.shift => p.sel = p.sel.saturating_sub(1),
            "down" => p.sel = (p.sel + 1).min(n.saturating_sub(1)),
            "n" if m.control && !m.shift => p.sel = (p.sel + 1).min(n.saturating_sub(1)),
            "enter" => {
                let sel = p.sel;
                self.pick(sel, window, cx);
                return;
            }
            "backspace" => {
                p.query.pop();
                p.sel = 0;
            }
            "k" if cmd => self.palette = None,
            _ => {
                if !cmd && !m.alt {
                    if let Some(ch) = ch {
                        if !ch.chars().any(|c| c.is_control()) {
                            p.query.push_str(ch);
                            p.sel = 0;
                        }
                    }
                }
            }
        }
        if let Some(p) = &self.palette {
            p.scroll.scroll_to_item(p.sel);
        }
        cx.notify();
    }

    pub fn pick(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.pal_items().2;
        let Some(a) = items.into_iter().nth(i).filter(|x| !x.dis).map(|x| x.act) else { return };
        self.palette = None;
        self.input();
        self.exec(a, window, cx);
    }

    pub fn render_palette(&self, now: Instant, animating: &mut bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette.as_ref()?;
        let t = progress(p.opened, now, T_PAL);
        if t < 1.0 {
            *animating = true;
        }
        let e = ease(t);
        let (title, placeholder, list) = self.pal_items();
        let sel = p.sel.min(list.len().saturating_sub(1));
        let empty = list.is_empty();
        let rows = list.into_iter().enumerate().map(|(i, x)| {
            div()
                .id(SharedString::from(format!("pal-{i}")))
                .min_h(px(36.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .text_color(c(MUTE))
                .when(x.dis, |d| d.opacity(0.45))
                .when(i == sel && !x.dis, |d| d.bg(ca(FG, 0.11)))
                .on_mouse_move(cx.listener(move |s, _, _, cx| {
                    if let Some(p) = &mut s.palette {
                        if p.sel != i {
                            p.sel = i;
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, window, cx| {
                        cx.stop_propagation();
                        s.pick(i, window, cx);
                    }),
                )
                .child(icon(x.icon, 16., c(MUTE)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .child(div().text_color(c(FG)).text_size(px(13.)).child(x.title))
                        .when(!x.sub.is_empty(), |d| {
                            d.child(div().text_size(px(11.5)).when(x.mono, |d| d.font_family(MONO).text_size(px(11.))).whitespace_nowrap().overflow_hidden().text_ellipsis().child(x.sub))
                        }),
                )
                .child(div().font_family(MONO).text_size(px(11.)).child(x.detail))
        });
        let q = p.query.clone();
        let vh = self.viewport.1;
        let w = (self.viewport.0 - 32.0).min(600.0);
        let list_h = 380f32.min(vh * 0.5);
        Some(
            div()
                .id("scrim")
                .absolute()
                .size_full()
                .opacity(t)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        s.palette = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("palette")
                        .absolute()
                        .top(px(vh * 0.14 + 4. * (1. - e)))
                        .left(px((self.viewport.0 - w) / 2.0))
                        .w(px(w))
                        .bg(ca(SIDE, 0.96))
                        .border_1()
                        .border_color(c(LINE))
                        .rounded(px(14.))
                        .shadow(vec![BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: point(px(0.), px(20.)), blur_radius: px(60.), spread_radius: px(0.), inset: false }])
                        .overflow_hidden()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .flex()
                        .flex_col()
                        .children(title.map(|t| div().px(px(16.)).pt(px(12.)).text_size(px(12.)).text_color(c(MUTE)).child(t)))
                        .child(
                            div()
                                .h(px(50.))
                                .px(px(16.))
                                .flex()
                                .items_center()
                                .text_size(px(15.))
                                .border_b_1()
                                .border_color(c(LINE))
                                .child(if q.is_empty() {
                                    div().flex().items_center().child(div().w(px(1.5)).h(px(18.)).bg(c(FOCUS))).child(div().text_color(c(MUTE)).child(placeholder)).into_any_element()
                                } else {
                                    div().flex().items_center().child(q).child(div().w(px(1.5)).h(px(18.)).bg(c(FOCUS))).into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .id("pallist")
                                .max_h(px(list_h))
                                .overflow_y_scroll()
                                .track_scroll(&p.scroll)
                                .p(px(6.))
                                .flex()
                                .flex_col()
                                .children(rows)
                                .when(empty, |d| d.child(div().px(px(36.)).py(px(9.)).text_color(c(FG)).child("No match"))),
                        )
                        .child(
                            div()
                                .h(px(32.))
                                .px(px(14.))
                                .flex()
                                .items_center()
                                .gap(px(14.))
                                .border_t_1()
                                .border_color(c(LINE))
                                .text_size(px(11.5))
                                .text_color(c(MUTE))
                                .child("↑↓ move")
                                .child("↩ run")
                                .child(div().flex_1())
                                .child(if cfg!(target_os = "macos") { "⌘ shortcuts as shown" } else { "Ctrl stands for ⌘ · Alt+1..4 pick machines" }),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Run an action (palette pick, key, menu, button).
    pub fn exec(&mut self, a: Act, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_live() && matches!(a, Act::Agents | Act::QuickLook | Act::OpenAgent(_) | Act::Reconnect |
            Act::ResetPanes | Act::ResetBoard | Act::Picker(Picker::AddMachine) | Act::Btop) {
            return;
        }
        if !matches!(a, Act::Overlay | Act::ResetBoard | Act::PanBench | Act::AnimBench | Act::Picker(_)) {
            self.motion();
        }
        let now = Instant::now();
        let in_panes = self.panes_live();
        match a {
            Act::Picker(Picker::AddMachine) if self.sheet.is_some() => {
                self.close_settings();
                self.open_palette(Picker::AddMachine, "");
            }
            Act::Picker(p) => self.open_palette(p, ""),
            Act::NewPane(d) => self.open_palette(Picker::NewPane(d), ""),
            Act::NewPaneKind(d, k) => {
                let kind = PKINDS[k].0;
                if self.is_live() && self.machines.len() == 1 {
                    self.new_pane_on(d, k, Some(0));
                } else if self.view != ViewKind::Panes || matches!(kind, "batch" | "state" | "chart") {
                    self.new_pane_on(d, k, None);
                } else {
                    self.open_palette(Picker::NewPaneMachine(d, k), "");
                }
            }
            Act::NewPaneOn(d, k, m) => self.new_pane_on(d, k, Some(m)),
            Act::PinRun(p, a, s) => {
                if let Some(p) = self.panes.panes.get_mut(&p) {
                    p.pin = Some((a, s));
                }
                self.panes.sel = (a, s);
            }
            Act::SplitRight | Act::SplitDown | Act::SplitKind(_) if in_panes => {
                let (d, k) = match a {
                    Act::SplitRight => (Dir::Row, Kind::Chart),
                    Act::SplitDown => (Dir::Col, Kind::Term),
                    Act::SplitKind(k) => (Dir::Row, k),
                    _ => unreachable!(),
                };
                if let Some(t) = self.split(d, k) {
                    self.notice_api(Some(Icon::Term), t, Some("pane.split".into()), None, cx);
                }
            }
            Act::ClosePane if in_panes => self.close_focused(cx),
            Act::UndoClose if in_panes => {
                self.panes.undo_close(now);
            }
            Act::Zoom if in_panes => self.panes.toggle_zoom(now),
            Act::Btop if in_panes => {
                let f = self.panes.focus;
                self.toggle_btop(f)
            }
            Act::OpenAgent(a) => self.open_agent(a, cx),
            Act::SetOpt(k, v) => {
                self.set_setting(k, v);
                self.apply_all(true, window);
            }
            Act::Machine(k) => self.pick_machine(k),
            Act::FocusSection(m) => {
                self.leave_session_quiet_if();
                self.set_view(ViewKind::Panes);
                if let Some(i) = self.panes.sections.iter().position(|s| s.ws.is_none() && s.machine == m) {
                    if let Some(f) = self.panes.first_pane(i) {
                        self.panes.set_focus(f, now);
                    }
                }
            }
            Act::AddHost(n, sub, ic, gpu) => self.open_palette(Picker::AddIcon(n, sub, ic, gpu), ""),
            Act::AddMachineWith(n, sub, _sug, gpu, ic) => self.add_machine(&n, &sub, ic, gpu, cx),
            Act::SetIcon(k, ic) => self.set_machine_icon(k, ic, cx),
            Act::ConfigOpen => self.open_settings(Some("config")),
            Act::LuaEdit => self.notice_api(Some(Icon::List), "Would open init.lua in $EDITOR".into(), Some("client.config.open".into()), None, cx),
            Act::LuaCopy => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.lua_text()));
                self.notice_api(None, "Copied init.lua".into(), None, None, cx);
            }
            Act::Delete(id) => {
                self.leave_session_quiet_if();
                self.set_view(ViewKind::Agents);
                self.delete(id, window, cx);
            }
            Act::SetSectionMachine(sec, m) => {
                if self.panes.set_section_machine(sec, m, now) {
                    let ic = self.machines[m].icon;
                    self.notice_api(Some(ic), format!("Section now shows {}", data::mname(m)), Some("section.set_machine".into()), None, cx);
                }
            }
            Act::CloseSection(sec) => {
                if let Err(msg) = self.panes.close_section(sec, now) {
                    self.notice_api(None, msg.into(), None, None, cx);
                }
            }
            Act::AddSection(m) => {
                self.panes.add_machine_section(m, now);
            }
            Act::AddSectionMenu => {
                self.leave_session_quiet_if();
                self.set_view(ViewKind::Panes);
                self.open_menu(crate::shell::MenuKind::AddSection, crate::shell::Anchor::Hit("addsec".into()));
            }
            Act::Panes => {
                self.leave_session_quiet_if();
                self.set_view(ViewKind::Panes);
            }
            Act::Agents => {
                if self.view != ViewKind::Session {
                    self.set_view(ViewKind::Agents)
                }
            }
            Act::QuickLook => self.toggle_quick_look(),
            Act::Settings => self.open_settings(None),
            Act::ThemeSet => self.open_settings(Some("themes")),
            Act::SlowMo => {
                self.settings.slow = !self.settings.slow;
                self.apply_all(false, window);
            }
            Act::Onboarding => self.start_onboarding(),
            Act::Reconnect => self.reconnect_demo(cx),
            Act::Open(id) => {
                if self.view == ViewKind::Session {
                    self.leave_session_quiet();
                    self.view = ViewKind::Agents;
                }
                self.set_view(ViewKind::Agents);
                self.open_session(id, cx);
            }
            Act::Overlay => self.overlay = !self.overlay,
            Act::ResetBoard => {
                self.board = crate::board::Board::new();
                self.notices.clear();
            }
            Act::ResetPanes => self.reset_panes(),
            Act::ResetChart => self.chart.view = crate::chart::View::default(),
            Act::FocusNext => {
                let v = self.panes.visible();
                if let Some(i) = v.iter().position(|p| *p == self.panes.focus) {
                    self.panes.set_focus(v[(i + 1) % v.len()], now);
                }
            }
            Act::PanBench => {
                self.set_view(ViewKind::Panes);
                self.ensure_chart();
                crate::bench::start_pan_only(window, cx);
            }
            Act::AnimBench => {
                self.set_view(ViewKind::Panes);
                crate::bench::start_anim_only(window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// The mockup's `newPanePicker` pick: split the focused pane (or the chosen machine's section).
    fn new_pane_on(&mut self, d: Dir, k: usize, m: Option<usize>) {
        let now = Instant::now();
        if self.panes.visible().is_empty() {
            // Nothing open yet (ADR 0013): the first pane makes its machine's section.
            self.leave_session_quiet_if();
            self.set_view(ViewKind::Panes);
            let agent = (PKINDS[k].0 == "claude").then(|| data::agent_idx(&self.settings.agent));
            let m = m.unwrap_or(self.panes.default_machine());
            self.open_first(pkind(k), m, agent, now);
            return;
        }
        let mut target = self.panes.focus;
        if !self.panes.visible().contains(&target) {
            self.leave_session_quiet_if();
            self.set_view(ViewKind::Panes);
            target = self.panes.visible().first().copied().unwrap_or(target);
        }
        if let (Some(m), ViewKind::Panes) = (m, self.view) {
            if let Some(i) = self.panes.sections.iter().position(|s| s.ws.is_none() && s.machine == m && s.closing.is_none()) {
                if self.panes.section_of(target) != Some(i) {
                    if let Some(f) = self.panes.first_pane(i) {
                        target = f;
                    }
                }
            }
        }
        let agent = (PKINDS[k].0 == "claude").then(|| data::agent_idx(&self.settings.agent));
        self.panes.split_with(target, d, pkind(k), m, agent, now);
    }

    /// The mockup's `openClaude()`: the agent CLI in a terminal beside the focused pane.
    pub fn open_agent(&mut self, a: Option<usize>, cx: &mut Context<Self>) {
        let a = a.unwrap_or_else(|| data::agent_idx(&self.settings.agent));
        let now = Instant::now();
        let mut f = self.panes.focus;
        if !self.panes_live() || !self.panes.visible().contains(&f) {
            self.leave_session_quiet_if();
            self.set_view(ViewKind::Panes);
            f = self.panes.visible().first().copied().unwrap_or(f);
        }
        if self.panes.visible().is_empty() {
            let m = self.panes.default_machine();
            self.open_first(Kind::Term, m, Some(a), now);
        } else {
            self.panes.split_with(f, Dir::Row, Kind::Term, None, Some(a), now);
        }
        let ag = AGENTS[a];
        self.notice_api(Some(Icon::Sparkle), format!("{} opened beside your pane", ag.1), Some(format!("agent.open --cli {}", ag.0)), None, cx);
    }

    /// Machine bar / `machine.focus`: show one machine (or all), leaving a session quietly.
    pub fn pick_machine(&mut self, k: usize) {
        self.leave_session_quiet_if();
        self.focus_machine(k);
    }

    pub fn add_machine(&mut self, name: &str, sub: &str, ic: Icon, gpu: bool, cx: &mut Context<Self>) {
        let m = data::new_machine(name, sub, ic, gpu);
        self.machines.push(m);
        self.net.push((0..240).map(|i| 4.0 + 3.0 * (i as f32 / 7.0).sin()).collect());
        self.runs.push(vec![]);
        data::set_mnames(&self.machines);
        self.notice_api(Some(ic), format!("Added {name} · connected, checks passed"), Some("machine.add".into()), None, cx);
        let k = self.machines.len();
        self.pick_machine(k);
    }

    pub fn set_machine_icon(&mut self, k: usize, ic: Icon, cx: &mut Context<Self>) {
        let Some(m) = self.machines.get_mut(k) else { return };
        m.icon = ic;
        let name = m.name;
        self.notice_api(Some(ic), format!("{name} icon changed"), Some("machine.set_icon".into()), None, cx);
    }
}
