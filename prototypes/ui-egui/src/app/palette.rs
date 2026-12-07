//! The palette and its pickers (`openRoot`, `openPicker`, `pickFrom`, `ACTS`).
//! One action registry; the palette shows the API names. Prefixes: `>` actions,
//! `@` machines, `~` agent sessions. Fuzzy: in order, +3 for a consecutive hit, +1 otherwise.

use super::*;
use crate::model::{AGENTS, FOUND, MICONS, PKINDS};

/// (API name, title, icon, Mac keys)
pub(super) const ACTS: &[(&str, &str, &str, &str)] = &[
    ("pane.new", "New Pane…", "plus", "⌘N"),
    ("pane.new.down", "New Pane Below…", "rows", "⇧⌘N"),
    ("pane.split.right", "Split Right", "cols", "⌘D"),
    ("pane.split.down", "Split Down", "rows", "⇧⌘D"),
    ("pane.zoom", "Zoom Pane", "max", "⇧⌘↩"),
    ("pane.close", "Close Pane", "x", "⌘W"),
    ("session.undo_close", "Undo Close", "undo", "⇧⌘T"),
    ("agent.open", "Open Default Agent", "sparkle", "⌃⌘C"),
    ("agent.open.pick", "Open Agent…", "bot", ""),
    ("client.default_agent", "Change Default Agent…", "bot", ""),
    ("machine.focus", "Switch to Machine…", "server", "⌃1"),
    ("client.machine_bar", "Move Machine Bar…", "cols", ""),
    ("machine.add", "Add Machine…", "plus", ""),
    ("machine.icon", "Change Machine Icon…", "palette", ""),
    ("client.config.open", "Open Config (init.lua)", "list", ""),
    ("loop.delete", "Delete Agent Session…", "x", ""),
    ("term.open", "New Terminal", "term", ""),
    ("term.btop", "Open btop", "gauge", ""),
    ("pane.open.health", "Open Health Pane", "gauge", ""),
    ("pane.open.runs", "Open Runs Pane", "list", ""),
    ("pane.open.chart", "Open Chart Pane", "chart", ""),
    ("pane.open.batch", "Open Batch b03 Pane", "grid", ""),
    ("pane.open.state", "Open State Pane", "pulse", ""),
    ("section.add", "Add Machine Section…", "server", ""),
    ("client.view.panes", "Show Panes", "cols", "⌘1"),
    ("client.view.agents", "Show Agents", "grid", "⌘2"),
    ("client.quick_look", "Quick Look", "eye", "⌘Y"),
    ("client.settings", "Settings…", "gear", "⌘,"),
    ("theme.set", "Change Theme…", "palette", ""),
    ("client.appearance", "Change Appearance…", "palette", ""),
    ("client.material", "Change Pane Material…", "eye", ""),
    ("client.motion", "Change Animation Style…", "sparkle", ""),
    ("client.terminal_cursor", "Change Terminal Cursor Animation…", "term", ""),
    ("client.slowmo", "Toggle Slow Motion (5×)", "clock", ""),
    ("client.onboarding", "Replay Onboarding…", "flask", ""),
    ("client.reconnect_demo", "Simulate Lost Connection", "alert", ""),
    // prototype extras (not in the mockup): kept from v2 for the benches
    ("perf.overlay", "Toggle Perf Overlay", "gauge", "F12"),
    ("bench.chart.pan", "Run Chart Pan Benchmark", "chart", ""),
];

#[derive(Clone, Debug)]
pub(super) enum Pk {
    Act(&'static str),
    Open(&'static str),
    Machine(usize),
    All,
    Val(&'static str, &'static str),
    Kind(&'static str),
    KindOn(usize),
    Agent(&'static str),
    Found(&'static str, String, &'static str, bool),
    Icon(&'static str),
    Del(&'static str),
}

#[derive(Clone, Debug)]
pub(super) enum Mode {
    Root,
    /// `pickFrom`: title, settings key, options
    Choose(&'static str, &'static str, Vec<(&'static str, &'static str)>),
    /// the new pane picker; true = to the right
    NewPane(bool),
    /// second step: (right?, kind)
    NewPaneOn(bool, &'static str),
    OpenAgent,
    SwitchMachine,
    AddMachine,
    /// pick an icon for a host being added: (host, sub, suggested icon, gpu)
    AddIcon(String, String, &'static str, bool),
    IconWhich,
    IconFor(usize),
    Delete,
}

#[derive(Clone)]
pub(super) struct Item {
    pub icon: &'static str,
    pub title: String,
    pub sub: String,
    pub sub_mono: bool,
    pub detail: String,
    pub pk: Pk,
    /// not allowed here (PANES.md §3): shown dimmed, with the reason as the subtitle
    pub dim: bool,
}

/// The mockup's `fuzzy`: -1 (None) when a character is missing.
pub(super) fn fuzzy(q: &str, s: &str) -> Option<i32> {
    let q = q.to_lowercase();
    let s: Vec<char> = s.to_lowercase().chars().collect();
    let (mut i, mut sc, mut last) = (0usize, 0i32, -2i64);
    for ch in q.chars() {
        let j = (i..s.len()).find(|&j| s[j] == ch)?;
        sc += if j as i64 == last + 1 { 3 } else { 1 };
        last = j as i64;
        i = j + 1;
    }
    Some(sc)
}
pub(super) fn kind_of(k: &str) -> Kind {
    match k {
        "health" => Kind::Health,
        "btop" => Kind::Btop,
        "runs" => Kind::Runs,
        "chart" => Kind::Chart,
        "batch" => Kind::Batch,
        "state" => Kind::State,
        _ => Kind::Term,
    }
}
fn ok(q: &str, s: &str) -> bool {
    q.is_empty() || fuzzy(q, s).is_some()
}

impl App {
    pub(super) fn open_picker(&mut self, mode: Mode, now: f64) {
        self.pal_mode = mode;
        self.pal_open = true;
        self.pal_t0 = now;
        self.pal_q.clear();
        self.pal_sel = 0;
        self.pal_scroll = 0.0;
        self.pal_out = None;
    }
    pub(super) fn open_root(&mut self, prefix: &str, now: f64) {
        self.open_picker(Mode::Root, now);
        self.pal_q = prefix.to_string();
    }
    pub(super) fn close_pal(&mut self, now: f64) {
        if self.pal_open {
            self.pal_open = false;
            self.pal_out = Some(now);
        }
    }

    fn pal_title(&self) -> (Option<String>, &'static str) {
        match &self.pal_mode {
            Mode::Root => (None, "Search actions, ~agents, @machines, settings"),
            Mode::Choose(t, _, _) => (Some(format!("{t}…")), ""),
            Mode::NewPane(r) => (Some(if *r { "New pane to the right…" } else { "New pane below…" }.into()), "Pane type"),
            Mode::NewPaneOn(_, k) => (Some(format!("{} on which machine?", PKINDS.iter().find(|x| x.0 == *k).map_or("Pane", |x| x.1))), "Machine"),
            Mode::OpenAgent => (Some("Open which agent?".into()), "Agent CLI"),
            Mode::SwitchMachine => (Some("Switch to machine…".into()), "Machine"),
            Mode::AddMachine => (Some("Add a machine".into()), "Found on Tailscale and in ~/.ssh/config, or type a host"),
            Mode::AddIcon(h, ..) => (Some(format!("Pick an icon for {h}")), ""),
            Mode::IconWhich => (Some("Change the icon for which machine?".into()), ""),
            Mode::IconFor(m) => (Some(format!("Icon for {}", self.panes.ms[*m].key)), ""),
            Mode::Delete => (Some("Delete which session?".into()), "Session"),
        }
    }

    pub(super) fn pal_items(&self) -> Vec<Item> {
        let q = self.pal_q.trim();
        let it = |icon: &'static str, title: String, sub: String, detail: String, pk: Pk| Item { icon, title, sub, sub_mono: false, detail, pk, dim: false };
        let ms = &self.panes.ms;
        match &self.pal_mode {
            Mode::Root => {
                let (filt, q) = match q.chars().next() {
                    Some(c @ ('>' | '@' | '~')) => (Some(c), q[1..].trim()),
                    _ => (None, q),
                };
                let mut all: Vec<Item> = vec![];
                if filt.is_none() || filt == Some('>') {
                    for a in ACTS {
                        let title = if a.0 == "pane.open.chart" { format!("Open {} Pane", self.panes.chart_title()) } else { a.1.to_string() };
                        all.push(Item { icon: a.2, title, sub: a.0.into(), sub_mono: true, detail: crate::keys::show(a.3), pk: Pk::Act(a.0), dim: false });
                    }
                }
                if filt.is_none() || filt == Some('~') {
                    for c in self.cards.iter().filter(|c| c.col != Col::Settled) {
                        all.push(it("bot", c.q.to_string(), format!("agent · {}", c.lp), String::new(), Pk::Open(c.id)));
                    }
                }
                if filt.is_none() || filt == Some('@') {
                    for (i, m) in ms.iter().enumerate() {
                        all.push(it(m.icon, m.key.to_string(), format!("machine · {}", m.sub), String::new(), Pk::Machine(i)));
                    }
                }
                let mut v: Vec<(i32, usize)> = all.iter().enumerate().filter_map(|(i, x)| if q.is_empty() { Some((1, i)) } else { fuzzy(q, &x.title).map(|s| (s, i)) }).collect();
                v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                v.into_iter().take(50).map(|(_, i)| all[i].clone()).collect()
            }
            Mode::Choose(_, key, opts) => {
                let cur = crate::settings::get(key);
                opts.iter().filter(|o| ok(q, o.1)).map(|o| it(if cur == o.0 { "check" } else { "arrow" }, o.1.into(), String::new(), String::new(), Pk::Val(key, o.0))).collect()
            }
            Mode::NewPane(_) => {
                // the 8 kinds; ones not allowed in the target section are dimmed, with the reason
                let si = self.panes.target_section();
                PKINDS
                    .iter()
                    .filter(|k| ok(q, k.1))
                    .map(|k| {
                        let why = self.panes.allowed_in(kind_of(k.0), si).err();
                        Item { icon: k.2, title: k.1.into(), sub: why.clone().unwrap_or_else(|| k.3.into()), sub_mono: false, detail: format!("pane.open.{}", k.0), pk: Pk::Kind(k.0), dim: why.is_some() }
                    })
                    .collect()
            }
            Mode::NewPaneOn(..) => {
                let fm = self.panes.focused_section_machine();
                ms.iter().enumerate().filter(|(_, m)| ok(q, m.key)).map(|(i, m)| it(m.icon, m.key.into(), m.sub.into(), if fm == Some(i) { "this section".into() } else { String::new() }, Pk::KindOn(i))).collect()
            }
            Mode::OpenAgent => {
                let def = crate::settings::get("agent");
                AGENTS.iter().filter(|a| ok(q, a.1)).map(|a| it("bot", a.1.into(), format!("runs {} · {}", a.2, a.5), if def == a.0 { "default".into() } else { String::new() }, Pk::Agent(a.0))).collect()
            }
            Mode::SwitchMachine => {
                let mut v = vec![];
                if ok(q, "All machines") {
                    v.push(it("grid", "All machines".into(), String::new(), String::new(), Pk::All));
                }
                v.extend(ms.iter().enumerate().filter(|(_, m)| ok(q, m.key)).map(|(i, m)| it(m.icon, m.key.into(), m.sub.into(), String::new(), Pk::Machine(i))));
                v
            }
            Mode::AddMachine => {
                let have = |k: &str| ms.iter().any(|m| m.key == k);
                let mut v: Vec<Item> = FOUND.iter().filter(|x| !have(x.0) && ok(q, x.0)).map(|x| it(x.2, x.0.into(), x.1.into(), String::new(), Pk::Found(x.0, x.1.into(), x.2, x.3 == "gpu"))).collect();
                if !q.is_empty() && !have(q) && !FOUND.iter().any(|x| x.0 == q) {
                    let host: &'static str = Box::leak(q.to_string().into_boxed_str());
                    v.push(it("plus", format!("Connect to {q}"), "Over SSH".into(), String::new(), Pk::Found(host, "SSH · new host".into(), "server", true)));
                }
                v
            }
            Mode::AddIcon(_, _, sugg, _) => {
                let mut ic: Vec<(&str, &str)> = MICONS.to_vec();
                ic.sort_by_key(|m| m.0 != *sugg);
                ic.into_iter().filter(|m| ok(q, m.1)).map(|m| it(m.0, m.1.into(), String::new(), if m.0 == *sugg { "suggested".into() } else { String::new() }, Pk::Icon(m.0))).collect()
            }
            Mode::IconWhich => ms.iter().enumerate().filter(|(_, m)| ok(q, m.key)).map(|(i, m)| it(m.icon, m.key.into(), m.sub.into(), String::new(), Pk::Machine(i))).collect(),
            Mode::IconFor(k) => MICONS.iter().filter(|m| ok(q, m.1)).map(|m| it(m.0, m.1.into(), String::new(), if ms[*k].icon == m.0 { "current".into() } else { String::new() }, Pk::Icon(m.0))).collect(),
            Mode::Delete => self.cards.iter().filter(|c| ok(q, c.q)).map(|c| it("bot", c.q.into(), c.lp.into(), String::new(), Pk::Del(c.id))).collect(),
        }
    }

    /// Run the picked item (the mockup's `pick` → `onPick`).
    pub(super) fn pal_pick(&mut self, item: Item, ctx: &egui::Context, now: f64) {
        if item.dim {
            return;
        }
        let mode = self.pal_mode.clone();
        self.close_pal(now);
        match (mode, item.pk) {
            (_, Pk::Act(id)) => self.run_act(id, ctx, now),
            (_, Pk::Open(id)) => self.run_cmd(Cmd::Open(id), ctx, now),
            (Mode::Root, Pk::Machine(i)) => {
                // `@machine`: Panes, focus that machine's section
                if self.view == V::Session {
                    self.close_session(now, false);
                } else {
                    self.set_view(false, now);
                }
                self.panes.focus_section_of(i, now);
            }
            (Mode::SwitchMachine, Pk::Machine(i)) => self.focus_machine(i + 1, now),
            (_, Pk::All) => self.focus_machine(0, now),
            (_, Pk::Val(key, v)) => {
                crate::settings::set(key, v);
                self.apply_all(true, now);
            }
            (Mode::NewPane(row), Pk::Kind(k)) => {
                if self.view != V::Panes || matches!(k, "batch" | "state" | "chart") {
                    self.new_pane(row, k, None, now);
                } else {
                    self.open_picker(Mode::NewPaneOn(row, k), now);
                }
            }
            (Mode::NewPaneOn(row, k), Pk::KindOn(m)) => self.new_pane(row, k, Some(m), now),
            (_, Pk::Agent(a)) => self.open_agent(Some(a), now),
            (_, Pk::Found(h, sub, sugg, gpu)) => self.open_picker(Mode::AddIcon(h.into(), sub, sugg, gpu), now),
            (Mode::AddIcon(h, sub, _, gpu), Pk::Icon(ic)) => self.add_machine(&h, &sub, ic, gpu, now),
            (Mode::IconWhich, Pk::Machine(i)) => self.open_picker(Mode::IconFor(i), now),
            (Mode::IconFor(m), Pk::Icon(ic)) => self.set_machine_icon(m, ic, now),
            (_, Pk::Del(id)) => {
                if self.view == V::Session {
                    self.close_session(now, true);
                } else {
                    self.set_view(true, now);
                }
                self.pending_delete = Some(id);
            }
            _ => {}
        }
    }

    /// The `newPanePicker` result: split the focused pane (Panes view: in that machine's section).
    pub(super) fn new_pane(&mut self, row: bool, k: &'static str, m: Option<usize>, now: f64) {
        if self.view == V::Agents {
            self.set_view(false, now);
        }
        let kind = kind_of(k);
        let agent = if k == "claude" { Some(model::agent(&crate::settings::get("agent")).0) } else { None };
        self.panes.new_pane_in(row, kind, m, agent, now);
    }

    pub(super) fn open_agent(&mut self, id: Option<&'static str>, now: f64) {
        let id = id.unwrap_or_else(|| model::agent(&crate::settings::get("agent")).0);
        if self.view == V::Agents {
            self.set_view(false, now);
        }
        self.panes.new_pane_in(true, Kind::Term, None, Some(id), now);
        let a = model::agent(id);
        self.note(format!("{} opened beside your pane", a.1), Some(format!("agent.open --cli {id}")), Some("sparkle"), now);
    }

    pub(super) fn add_machine(&mut self, host: &str, sub: &str, icon: &'static str, gpu: bool, now: f64) {
        let m = model::new_machine(host, sub, icon, gpu);
        let k = m.key;
        self.panes.ms.push(m);
        self.note(format!("Added {k} · connected, checks passed"), Some("machine.add".into()), Some(icon), now);
        let i = self.panes.ms.len();
        self.focus_machine(i, now);
    }

    pub(super) fn set_machine_icon(&mut self, m: usize, ic: &'static str, now: f64) {
        self.panes.ms[m].icon = ic;
        let k = self.panes.ms[m].key;
        self.note(format!("{k} icon changed"), Some("machine.set_icon".into()), Some(ic), now);
    }

    /// The mockup's `focusMachine` (0 = All): closes a session quietly, filters the board.
    pub(super) fn focus_machine(&mut self, k: usize, now: f64) {
        if self.view == V::Session {
            self.close_session(now, false);
        }
        self.panes.focus_machine(k, now);
        self.board_filter_changed(now);
    }

    pub(super) fn run_act(&mut self, id: &str, ctx: &egui::Context, now: f64) {
        let choose = |t: &'static str, k: &'static str, o: &[(&'static str, &'static str)]| Mode::Choose(t, k, o.to_vec());
        match id {
            "pane.new" => self.open_picker(Mode::NewPane(true), now),
            "pane.new.down" => self.open_picker(Mode::NewPane(false), now),
            "pane.split.right" => self.panes.split_kind(true, Kind::Chart, now),
            "pane.split.down" => self.panes.split_kind(false, Kind::Term, now),
            "pane.zoom" => self.panes.toggle_zoom(now),
            "pane.close" => self.panes.close_focused(now),
            "session.undo_close" => self.run_cmd(Cmd::UndoClose, ctx, now),
            "agent.open" => self.open_agent(None, now),
            "agent.open.pick" => self.open_picker(Mode::OpenAgent, now),
            "client.default_agent" => {
                let o: Vec<(&'static str, &'static str)> = AGENTS.iter().map(|a| (a.0, a.1)).collect();
                self.open_picker(Mode::Choose("Default agent", "agent", o), now)
            }
            "machine.focus" => self.open_picker(Mode::SwitchMachine, now),
            "client.machine_bar" => self.open_picker(choose("Machine bar", "mbar", &[("left", "Left"), ("top", "Top"), ("bottom", "Bottom"), ("right", "Right"), ("off", "Hidden")]), now),
            "machine.add" => self.open_picker(Mode::AddMachine, now),
            "machine.icon" => self.open_picker(Mode::IconWhich, now),
            "client.config.open" => self.open_settings(Some("config"), now),
            "loop.delete" => self.open_picker(Mode::Delete, now),
            "term.open" => self.panes.split_kind(true, Kind::Term, now),
            "term.btop" => self.panes.split_kind(true, Kind::Btop, now),
            "pane.open.health" => self.panes.split_kind(true, Kind::Health, now),
            "pane.open.runs" => self.panes.split_kind(true, Kind::Runs, now),
            "pane.open.chart" => self.panes.split_kind(true, Kind::Chart, now),
            "pane.open.batch" => self.panes.split_kind(true, Kind::Batch, now),
            "pane.open.state" => self.panes.split_kind(true, Kind::State, now),
            "section.add" => {
                if self.view != V::Panes {
                    self.set_view(false, now);
                }
                let r = self.panes.addsec_rect;
                let items = self.machine_items(MAct::AddSection, None);
                self.open_menu(r, items, None, now);
            }
            "client.view.panes" => self.set_view(false, now),
            "client.view.agents" => {
                if self.view != V::Session {
                    self.set_view(true, now)
                }
            }
            "client.quick_look" => self.toggle_ql(now),
            "client.settings" => self.open_settings(None, now),
            "theme.set" => self.open_settings(Some("themes"), now),
            "client.appearance" => self.open_picker(choose("Appearance", "appearance", &[("system", "System"), ("light", "Light"), ("dark", "Dark")]), now),
            "client.material" => self.open_picker(choose("Pane material", "material", &[("glass", "Glass"), ("classic", "Classic")]), now),
            "client.motion" => self.open_picker(choose("Animation style", "motion", &[("natural", "Natural"), ("snappy", "Snappy"), ("off", "Off")]), now),
            "client.terminal_cursor" => self.open_picker(choose("Terminal cursor animation", "tcursor", &[("smooth", "Smooth"), ("trail", "Smooth + trail"), ("off", "Off")]), now),
            "client.slowmo" => {
                let v = !crate::settings::flag("slow");
                crate::settings::set("slow", if v { "true" } else { "false" });
                self.apply_all(false, now);
            }
            "client.onboarding" => self.start_onb(now),
            "client.reconnect_demo" => self.reconnect_demo(now),
            "perf.overlay" => self.overlay = !self.overlay,
            "bench.chart.pan" => self.run_cmd(Cmd::PanBench, ctx, now),
            _ => {}
        }
    }

    /// The scrim and panel (PAL-01..08).
    pub(super) fn palette(&mut self, ui: &egui::Ui, now: f64) {
        let ctx = ui.ctx().clone();
        let (k, closing) = if self.pal_open {
            ((((now - self.pal_t0) / T_PAL().max(1e-6)) as f32).clamp(0.0, 1.0), false)
        } else if let Some(t) = self.pal_out {
            let k = 1.0 - (((now - t) / T_PAL().max(1e-6)) as f32).clamp(0.0, 1.0);
            if k <= 0.0 {
                self.pal_out = None;
                return;
            }
            (k, true)
        } else {
            return;
        };
        let screen = ctx.content_rect();
        let mut p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("palette")));
        p.multiply_opacity(k);
        // scrim (transparent, catches clicks)
        let (pressed, ipos, hover, moved) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.interact_pos(), i.pointer.hover_pos(), i.pointer.delta().length() > 0.0));
        let list = if closing { self.pal_last.clone() } else { self.pal_items() };
        if !closing {
            self.pal_last = list.clone();
        }
        let (title, ph) = self.pal_title();
        let w = 600.0f32.min(screen.width() - 32.0);
        let row_h = |it: &Item| if it.sub.is_empty() { 32.0 } else { 46.0 };
        let list_h_full: f32 = list.iter().map(row_h).sum::<f32>().max(32.0) + 12.0;
        let list_max = 380.0f32.min(screen.height() * 0.5);
        let list_h = list_h_full.min(list_max);
        let title_h = if title.is_some() { 24.0 } else { 0.0 };
        let input_h = 48.0;
        let foot_h = 33.0;
        let hgt = title_h + input_h + list_h + foot_h;
        let e = ease(k);
        let top = screen.top() + screen.height() * 0.14;
        let r0 = Rect::from_min_size(pos2(screen.center().x - w / 2.0, top), vec2(w, hgt));
        let s = lerp(0.995, 1.0, e);
        let r = Rect::from_center_size(r0.center() + vec2(0.0, 4.0 * (1.0 - e)), r0.size() * s);
        p.add(Shadow { offset: [0, 20], blur: 60, spread: 0, color: Color32::from_black_alpha(90) }.as_shape(r, 14));
        p.add(RectShape::new(r, 14, alpha(SIDE(), 0.96), Stroke::new(1.0, LINE()), StrokeKind::Inside));
        let mut y = r.top();
        if let Some(t) = &title {
            p.text(pos2(r.left() + 14.0, y + 10.0 + 7.0), Align2::LEFT_CENTER, t, f(12.0), MUTE());
            y += title_h;
        }
        let iy = y + input_h / 2.0;
        if self.pal_q.is_empty() {
            p.text(pos2(r.left() + 14.0, iy), Align2::LEFT_CENTER, ph, f(15.0), MUTE());
            if !closing && ((now - self.pal_t0) * 2.0) as i64 % 2 == 0 {
                p.rect_filled(Rect::from_min_size(pos2(r.left() + 14.0, iy - 9.0), vec2(1.5, 18.0)), 0, FG());
            }
        } else {
            let tr = p.text(pos2(r.left() + 14.0, iy), Align2::LEFT_CENTER, &self.pal_q, f(15.0), FG());
            if !closing && ((now - self.pal_t0) * 2.0) as i64 % 2 == 0 {
                p.rect_filled(Rect::from_min_size(pos2(tr.right() + 1.0, iy - 9.0), vec2(1.5, 18.0)), 0, FG());
            }
        }
        y += input_h;
        p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, LINE()));
        let lr = Rect::from_min_max(pos2(r.left(), y), pos2(r.right(), y + list_h));
        // keep the selection in view
        let sel_top: f32 = list.iter().take(self.pal_sel).map(row_h).sum();
        let sel_h = list.get(self.pal_sel).map(row_h).unwrap_or(32.0);
        if self.pal_ensure {
            if sel_top < self.pal_scroll {
                self.pal_scroll = sel_top;
            } else if sel_top + sel_h > self.pal_scroll + list_h - 12.0 {
                self.pal_scroll = sel_top + sel_h - (list_h - 12.0);
            }
            self.pal_ensure = false;
        }
        if hover.is_some_and(|q| lr.contains(q)) {
            let wh = ctx.input(|i| i.smooth_scroll_delta.y);
            self.pal_scroll -= wh;
        }
        self.pal_scroll = self.pal_scroll.clamp(0.0, (list_h_full - list_h).max(0.0));
        let lp = p.with_clip_rect(lr.shrink2(vec2(0.0, 1.0)));
        let mut click = None;
        let mut yy = lr.top() + 6.0 - self.pal_scroll;
        let mut shapes = vec![];
        for (i, it) in list.iter().enumerate() {
            let rh = row_h(it);
            let rr = Rect::from_min_size(pos2(r.left() + 6.0, yy), vec2(w - 12.0, rh));
            yy += rh;
            if rr.bottom() < lr.top() || rr.top() > lr.bottom() {
                continue;
            }
            let vis = rr.intersect(lr);
            if !closing && moved && hover.is_some_and(|q| vis.contains(q)) {
                self.pal_sel = i;
            }
            if i == self.pal_sel {
                shapes.push(Shape::Rect(RectShape::filled(rr, 8, h(11.0))));
            }
            if !closing && pressed && ipos.is_some_and(|q| vis.contains(q)) {
                click = Some(i);
            }
            let ia = if it.dim { 0.45 } else { 1.0 };
            crate::icons::icon(&mut shapes, it.icon, pos2(rr.left() + 18.0, rr.center().y), 16.0, alpha(MUTE(), ia));
            let tw = (rr.width() - 46.0 - if it.detail.is_empty() { 0.0 } else { 110.0 }).max(40.0);
            let tg = txt_clip(&p, &it.title, f(13.0), if it.dim { alpha(FG(), 0.4) } else { FG() }, tw, 1, None);
            let ty = if it.sub.is_empty() { rr.center().y } else { rr.top() + 15.0 };
            shapes.push(Shape::galley(pos2(rr.left() + 36.0, ty - tg.size().y / 2.0), tg, FG()));
            if !it.sub.is_empty() {
                let sg = txt_clip(&p, &it.sub, if it.sub_mono { mono(11.0) } else { f(11.5) }, if it.dim { WAIT() } else { MUTE() }, tw, 1, None);
                shapes.push(Shape::galley(pos2(rr.left() + 36.0, rr.top() + 32.0 - sg.size().y / 2.0), sg, MUTE()));
            }
            if !it.detail.is_empty() {
                txt(&mut shapes, &p, pos2(rr.right() - 10.0, rr.center().y), Align2::RIGHT_CENTER, &it.detail, mono(11.0), MUTE());
            }
        }
        if list.is_empty() {
            txt(&mut shapes, &p, pos2(r.left() + 42.0, lr.top() + 6.0 + 16.0), Align2::LEFT_CENTER, "No match", f(13.0), FG());
        }
        lp.extend(shapes);
        let fy = r.bottom() - foot_h / 2.0;
        p.line_segment([pos2(r.left(), r.bottom() - foot_h), pos2(r.right(), r.bottom() - foot_h)], Stroke::new(1.0, LINE()));
        let a = p.text(pos2(r.left() + 14.0, fy), Align2::LEFT_CENTER, "↑↓ move", f(11.5), MUTE());
        p.text(pos2(a.right() + 14.0, fy), Align2::LEFT_CENTER, "↩ run", f(11.5), MUTE());
        let hint = self.pan_result.clone().unwrap_or_else(|| crate::keys::hint().to_string());
        p.text(pos2(r.right() - 14.0, fy), Align2::RIGHT_CENTER, hint, f(11.5), MUTE());
        if let Some(i) = click {
            let item = list[i].clone();
            self.pal_pick(item, &ctx, now);
        } else if !closing && pressed && ipos.is_some_and(|q| !r.contains(q)) && now - self.pal_t0 > 0.05 {
            self.close_pal(now);
        }
    }

    /// Palette keys (PAL-08). Returns true if the event was used.
    pub(super) fn pal_key(&mut self, key: Key, m: &egui::Modifiers, ctx: &egui::Context, now: f64) -> bool {
        let n = self.pal_items().len();
        match key {
            Key::Escape => self.close_pal(now),
            Key::ArrowDown => {
                self.pal_sel = (self.pal_sel + 1).min(n.saturating_sub(1));
                self.pal_ensure = true;
            }
            Key::N if m.ctrl => {
                self.pal_sel = (self.pal_sel + 1).min(n.saturating_sub(1));
                self.pal_ensure = true;
            }
            Key::ArrowUp => {
                self.pal_sel = self.pal_sel.saturating_sub(1);
                self.pal_ensure = true;
            }
            Key::P if m.ctrl => {
                self.pal_sel = self.pal_sel.saturating_sub(1);
                self.pal_ensure = true;
            }
            Key::Backspace => {
                self.pal_q.pop();
                self.pal_sel = 0;
                self.pal_scroll = 0.0;
            }
            Key::Enter => {
                let list = self.pal_items();
                if let Some(it) = list.get(self.pal_sel.min(list.len().saturating_sub(1))).cloned() {
                    self.pal_pick(it, ctx, now);
                }
            }
            _ => return false,
        }
        true
    }
}
