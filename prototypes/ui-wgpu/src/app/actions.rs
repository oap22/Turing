//! The action registry (PAL-10, the mockup's `ACTS`) and the flows the palette opens:
//! `pickFrom` pickers, the new-pane picker (PAL-12/13), add machine (ADD-01..04),
//! change icon (ADD-05), agent pickers (TRM-09/10) and delete session (BRD-21).

use super::palette::{Item, PK};
use super::svgicon::MICONS;
use super::tree::{self, Dir, Kind};
use super::{bench, board::Board, chart, App, Hit, Menu, MenuFor, UndoKind, ViewKind};
use crate::gfx::paint::Rect;

/// Everything a palette row can do. Registry actions first, then picker results.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ActionId {
    // ---- registry (PAL-10)
    PaneNew,
    PaneNewDown,
    SplitRight,
    SplitDown,
    Zoom,
    Close,
    UndoClose,
    AgentOpen,
    AgentPick,
    DefaultAgent,
    MachinePick,
    MachineBar,
    MachineAdd,
    MachineIcon,
    ConfigOpen,
    LoopDelete,
    TermOpen,
    TermBtop,
    PaneOpen(Kind),
    SectionAdd,
    Panes,
    Agents,
    QuickLook,
    Settings,
    ThemeSet,
    Appearance,
    Material,
    Motion,
    TermCursor,
    SlowMo,
    Onboarding,
    ReconnectDemo,
    // ---- prototype extras (debug)
    Perf,
    PanBench,
    ResetBoard,
    ResetChart,
    FocusNext,
    Btop,
    // ---- dynamic root items
    /// `~` item: open an agent session
    Open(u32),
    /// `@` item: switch to Panes and focus that machine's section (PAL-15)
    AtMachine(usize),
    // ---- picker results
    /// focus_machine(k): 0 = all, i + 1 = machine i
    Machine(usize),
    SetPref(&'static str, &'static str),
    OpenAgentCli(&'static str),
    NewKind(PK, bool),
    NewKindOn(PK, bool, usize),
    /// a FOUND host (index)
    AddHost(usize),
    /// "Connect to <query>"
    AddTyped,
    /// the icon for the pending host
    AddWithIcon(u8),
    IconWhich(usize),
    SetIcon(usize, u8),
    Delete(u32),
}

/// One registry row: API name, title, icon, shortcut (macOS glyphs, then Ctrl style).
pub struct Act {
    pub api: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub mac: &'static str,
    pub pc: &'static str,
    pub id: ActionId,
}

const fn a(api: &'static str, title: &'static str, icon: &'static str, mac: &'static str, pc: &'static str, id: ActionId) -> Act {
    Act { api, title, icon, mac, pc, id }
}

/// How many of ACTS are the mockup's (the rest are prototype debug actions).
pub const MOCK_ACTS: usize = 36;

/// The mockup's ACTS, in order (the `~` and `@` items are added when the palette opens).
pub const ACTS: &[Act] = &[
    a("pane.new", "New Pane…", "plus", "⌘N", "Ctrl+N", ActionId::PaneNew),
    a("pane.new.down", "New Pane Below…", "rows", "⇧⌘N", "Ctrl+Shift+N", ActionId::PaneNewDown),
    a("pane.split.right", "Split Right", "cols", "⌘D", "Ctrl+D", ActionId::SplitRight),
    a("pane.split.down", "Split Down", "rows", "⇧⌘D", "Ctrl+Shift+D", ActionId::SplitDown),
    a("pane.zoom", "Zoom Pane", "max", "⇧⌘↩", "Ctrl+Shift+Enter", ActionId::Zoom),
    a("pane.close", "Close Pane", "x", "⌘W", "Ctrl+W", ActionId::Close),
    a("session.undo_close", "Undo Close", "undo", "⇧⌘T", "Ctrl+Shift+T", ActionId::UndoClose),
    a("agent.open", "Open Default Agent", "sparkle", "⌃⌘C", "Ctrl+Alt+C", ActionId::AgentOpen),
    a("agent.open.pick", "Open Agent…", "bot", "", "", ActionId::AgentPick),
    a("client.default_agent", "Change Default Agent…", "bot", "", "", ActionId::DefaultAgent),
    a("machine.focus", "Switch to Machine…", "server", "⌃1", "Alt+1", ActionId::MachinePick),
    a("client.machine_bar", "Move Machine Bar…", "cols", "", "", ActionId::MachineBar),
    a("machine.add", "Add Machine…", "plus", "", "", ActionId::MachineAdd),
    a("machine.icon", "Change Machine Icon…", "palette", "", "", ActionId::MachineIcon),
    a("client.config.open", "Open Config (init.lua)", "list", "", "", ActionId::ConfigOpen),
    a("loop.delete", "Delete Agent Session…", "x", "", "", ActionId::LoopDelete),
    a("term.open", "New Terminal", "term", "", "", ActionId::TermOpen),
    a("term.btop", "Open btop", "gauge", "", "", ActionId::TermBtop),
    a("pane.open.health", "Open Health Pane", "gauge", "", "", ActionId::PaneOpen(Kind::Health)),
    a("pane.open.runs", "Open Runs Pane", "list", "", "", ActionId::PaneOpen(Kind::Runs)),
    // the title is replaced by the current chart title when the palette opens
    a("pane.open.chart", "Open Chart Pane", "chart", "", "", ActionId::PaneOpen(Kind::Chart)),
    a("pane.open.batch", "Open Batch b03 Pane", "grid", "", "", ActionId::PaneOpen(Kind::Batch)),
    a("pane.open.state", "Open State Pane", "pulse", "", "", ActionId::PaneOpen(Kind::State)),
    a("section.add", "Add Machine Section…", "server", "", "", ActionId::SectionAdd),
    a("client.view.panes", "Show Panes", "cols", "⌘1", "Ctrl+1", ActionId::Panes),
    a("client.view.agents", "Show Agents", "grid", "⌘2", "Ctrl+2", ActionId::Agents),
    a("client.quick_look", "Quick Look", "eye", "⌘Y", "Ctrl+Y", ActionId::QuickLook),
    a("client.settings", "Settings…", "gear", "⌘,", "Ctrl+,", ActionId::Settings),
    a("theme.set", "Change Theme…", "palette", "", "", ActionId::ThemeSet),
    a("client.appearance", "Change Appearance…", "palette", "", "", ActionId::Appearance),
    a("client.material", "Change Pane Material…", "eye", "", "", ActionId::Material),
    a("client.motion", "Change Animation Style…", "sparkle", "", "", ActionId::Motion),
    a("client.terminal_cursor", "Change Terminal Cursor Animation…", "term", "", "", ActionId::TermCursor),
    a("client.slowmo", "Toggle Slow Motion (5×)", "clock", "", "", ActionId::SlowMo),
    a("client.onboarding", "Replay Onboarding…", "flask", "", "", ActionId::Onboarding),
    a("client.reconnect_demo", "Simulate Lost Connection", "alert", "", "", ActionId::ReconnectDemo),
    // prototype debug actions (not in the mockup)
    a("debug.perf", "Toggle Perf Overlay", "gauge", "F12", "F12", ActionId::Perf),
    a("debug.bench.pan", "Run Chart Pan Benchmark", "chart", "", "", ActionId::PanBench),
    a("board.reset", "Reset Board", "list", "", "", ActionId::ResetBoard),
    a("chart.reset", "Reset Chart View", "chart", "", "", ActionId::ResetChart),
    a("pane.focus.next", "Focus Next Pane", "arrow", "", "", ActionId::FocusNext),
    a("pane.btop", "Toggle btop / Health", "term", "", "", ActionId::Btop),
];

/// The mockup's AGENTS + AGSTAT: key, name, command, status.
pub const AGENTS: [(&str, &str, &str, &str); 5] = [
    ("claude", "Claude Code", "claude", "Skill and MCP tools installed"),
    ("codex", "Codex", "codex", "Skill and MCP tools installed"),
    ("pi", "pi", "pi", "Instructions and the turing CLI"),
    ("opencode", "opencode", "opencode", "AGENTS.md and MCP tools"),
    ("antigravity", "Antigravity", "antigravity", "Not found on this Mac"),
];

/// The mockup's PKINDS: kind, title, icon, description, API suffix.
pub const PKINDS: [(PK, &str, &str, &str, &str); 8] = [
    (PK::K(Kind::Health), "Health", "gauge", "GPU, memory, temperature and power at a glance", "health"),
    (PK::K(Kind::Btop), "btop", "term", "Runs btop on the machine in a terminal", "btop"),
    (PK::K(Kind::Term), "Terminal", "term", "A shell on the machine", "term"),
    (PK::Agent, "Agent", "sparkle", "Claude Code, Codex, pi, opencode or Antigravity, pointed at the loop", "claude"),
    (PK::K(Kind::Runs), "Runs", "list", "Runs on the machine, with progress", "runs"),
    (PK::K(Kind::Chart), "Chart", "chart", "The linked run against control", "chart"),
    (PK::K(Kind::Batch), "Batch", "grid", "Each arm against control, one dot per seed", "batch"),
    (PK::K(Kind::State), "State", "pulse", "What is happening, in one sentence", "state"),
];

/// The mockup's FOUND: host, "source · what", suggested icon, gpu?
pub const FOUND: [(&str, &str, u8, bool); 3] = [
    ("yog-sothoth", "Tailscale · RTX 4090 desktop", 2, true),
    ("lambda-h100", "~/.ssh/config · 1× H100", 4, true),
    ("pi5", "Tailscale · Raspberry Pi 5", 5, false),
];

/// `pickFrom` option lists: pref key, title, options (value, label).
pub const PICK_APPEARANCE: (&str, &str, &[(&str, &str)]) = ("appearance", "Appearance", &[("system", "System"), ("light", "Light"), ("dark", "Dark")]);
pub const PICK_MATERIAL: (&str, &str, &[(&str, &str)]) = ("material", "Pane material", &[("glass", "Glass"), ("classic", "Classic")]);
pub const PICK_MOTION: (&str, &str, &[(&str, &str)]) = ("motion", "Animation style", &[("natural", "Natural"), ("snappy", "Snappy"), ("off", "Off")]);
pub const PICK_TCURSOR: (&str, &str, &[(&str, &str)]) = ("tcursor", "Terminal cursor animation", &[("smooth", "Smooth"), ("trail", "Smooth + trail"), ("off", "Off")]);
pub const PICK_MBAR: (&str, &str, &[(&str, &str)]) = ("mbar", "Machine bar", &[("left", "Left"), ("top", "Top"), ("bottom", "Bottom"), ("right", "Right"), ("off", "Hidden")]);

fn micon(i: u8) -> &'static str {
    MICONS.get(i as usize).map(|m| m.0).unwrap_or("server")
}

impl App {
    /// Shortcut label for the current platform.
    pub fn act_keys(&self, a: &Act) -> &'static str {
        if self.mac { a.mac } else { a.pc }
    }

    /// The root list (`openRoot`): the registry, then `~` sessions, then `@` machines.
    pub fn root_items(&self) -> Vec<Item> {
        let act = |a: &Act| {
                let title = if a.id == ActionId::PaneOpen(Kind::Chart) {
                    format!("Open {}-s{} Pane", chart::ARMS[self.world.arm.min(2)], self.world.seed + 1)
                } else {
                    a.title.to_string()
                };
            Item { icon: a.icon, title, sub: a.api.to_string(), mono: true, detail: self.act_keys(a).to_string(), tag: b'>', dim: None, act: a.id }
        };
        let mut v: Vec<Item> = ACTS[..MOCK_ACTS].iter().map(&act).collect();
        for c in self.board.cards.iter().filter(|c| c.col != super::board::Col::Settled && c.deleting.is_none()) {
            v.push(Item { icon: "bot", title: c.q.clone(), sub: format!("agent · {}", c.loop_name), mono: false, detail: String::new(), tag: b'~', dim: None, act: ActionId::Open(c.id) });
        }
        for (i, m) in self.world.machs.iter().enumerate() {
            v.push(Item { icon: micon(m.icon), title: m.name.to_string(), sub: format!("machine · {}", m.sub), mono: false, detail: String::new(), tag: b'@', dim: None, act: ActionId::AtMachine(i) });
        }
        // prototype debug actions last, so the 50 cap never hides `~` or `@` items
        v.extend(ACTS[MOCK_ACTS..].iter().map(&act));
        v
    }

    /// Open the root palette (PAL-02), optionally pre-filled ("~", "@", ">").
    pub fn open_root(&mut self, prefix: &str) {
        let items = self.root_items();
        self.pal_open(None, "Search actions, ~agents, @machines, settings", items, true);
        self.palette.query = prefix.to_string();
    }

    /// `pickFrom`: title + "…", check on the current value, arrows on the others (PAL-11).
    pub fn pick_from(&mut self, p: (&'static str, &'static str, &'static [(&'static str, &'static str)])) {
        let (key, title, opts) = p;
        let cur = self.prefs.get(key).to_string();
        let items = opts
            .iter()
            .map(|&(v, l)| Item { icon: if v == cur { "check" } else { "arrow" }, title: l.to_string(), act: ActionId::SetPref(key, v), ..Item::default() })
            .collect();
        self.pal_open(Some(format!("{}…", title)), "", items, false);
    }

    /// Machine rows for pickers: icon, name, sub.
    fn machine_items(&self, f: impl Fn(usize) -> ActionId) -> Vec<Item> {
        self.world.machs.iter().enumerate().map(|(i, m)| Item { icon: micon(m.icon), title: m.name.to_string(), sub: m.sub.to_string(), act: f(i), ..Item::default() }).collect()
    }

    /// The section a new pane would land in: the focused pane's, or the first Panes section.
    fn target_section(&self) -> usize {
        if self.view != ViewKind::Agents {
            if let Some(p) = self.sh.try_pane(self.sh.focus) {
                if p.closing.is_none() && self.sh.section_visible(p.sec) {
                    return p.sec;
                }
            }
        }
        self.sh.sections.iter().position(|s| s.ws == tree::WS_PANES && s.op.to > 0.5).or_else(|| self.sh.sections.iter().position(|s| s.ws == tree::WS_PANES)).unwrap_or(0)
    }

    fn pk_kind(pk: PK) -> Kind {
        match pk {
            PK::K(k) => k,
            PK::Agent => Kind::Term,
        }
    }

    /// Mod+N / Mod+Shift+N: the new-pane kind picker (PAL-12). Kinds not allowed in the
    /// target section are dimmed with the reason (PANES.md).
    pub fn new_pane_picker(&mut self, below: bool) {
        let sec = self.target_section();
        let items = PKINDS
            .iter()
            .map(|&(pk, title, icon, desc, api)| Item {
                icon,
                title: title.to_string(),
                sub: desc.to_string(),
                detail: format!("pane.open.{}", api),
                dim: self.sh.kind_allowed(Self::pk_kind(pk), sec).err().map(|s| s.to_string()),
                act: ActionId::NewKind(pk, below),
                ..Item::default()
            })
            .collect();
        let title = if below { "New pane below…" } else { "New pane to the right…" };
        self.pal_open(Some(title.into()), "Pane type", items, false);
    }

    /// Second step (PAL-13): "<Kind> on which machine?".
    fn pane_machine_picker(&mut self, pk: PK, below: bool) {
        let here = self.sh.try_pane(self.sh.focus).map(|p| self.sh.sections[p.sec].machine);
        let kind = Self::pk_kind(pk);
        let mut items = self.machine_items(|m| ActionId::NewKindOn(pk, below, m));
        for (m, it) in items.iter_mut().enumerate() {
            if here == Some(m) {
                it.detail = "this section".into();
            }
            if let Some(si) = self.sh.sections.iter().position(|s| s.ws == tree::WS_PANES && s.machine == m) {
                it.dim = self.sh.kind_allowed(kind, si).err().map(|s| s.to_string());
            }
        }
        let title = PKINDS.iter().find(|x| x.0 == pk).map(|x| x.1).unwrap_or("Pane");
        self.pal_open(Some(format!("{} on which machine?", title)), "Machine", items, false);
    }

    /// Create the picked pane (the mockup's `pick(m)` in newPanePicker).
    fn new_pane_on(&mut self, pk: PK, below: bool, m: Option<usize>) {
        let focus_visible = self.view != ViewKind::Agents && self.sh.try_pane(self.sh.focus).map(|p| p.closing.is_none() && self.sh.section_visible(p.sec)).unwrap_or(false);
        if !focus_visible {
            self.set_view(ViewKind::Panes);
            if let Some(&p) = self.sh.visible_panes().first() {
                self.sh.set_focus(p, self.now);
            }
        }
        match pk {
            PK::K(k) => self.new_pane(k, m, below),
            PK::Agent => {
                // the agent opens beside a pane of the chosen machine's section
                if let Some(m) = m {
                    let in_m = self.sh.try_pane(self.sh.focus).map(|p| self.sh.sections[p.sec].machine == m).unwrap_or(false);
                    if !in_m {
                        if let Some(si) = self.sh.sections.iter().position(|s| s.ws == tree::WS_PANES && s.machine == m) {
                            let fp = self.sh.first_pane(self.sh.sections[si].root);
                            self.sh.set_focus(fp, self.now);
                        }
                    }
                }
                self.open_agent(None);
            }
        }
    }

    /// The add-machine flow (ADD-01..04): host picker, then icon picker. Entry point for
    /// the palette, menus and Settings › Machines.
    pub fn add_machine_flow(&mut self) {
        let taken: Vec<String> = self.world.machs.iter().map(|m| m.name.to_string()).collect();
        let items = FOUND
            .iter()
            .enumerate()
            .filter(|(_, f)| !taken.iter().any(|t| t == f.0))
            .map(|(i, f)| Item { icon: micon(f.2), title: f.0.to_string(), sub: f.1.to_string(), act: ActionId::AddHost(i), ..Item::default() })
            .collect();
        self.pal_open(Some("Add a machine".into()), "Found on Tailscale and in ~/.ssh/config, or type a host", items, false);
        self.palette.add_host = true;
        self.palette.taken = taken;
    }

    /// Second step (ADD-03): "Pick an icon for <host>", the suggested icon first.
    fn add_icon_picker(&mut self, name: String, sub: String, icon: u8, gpu: bool) {
        let mut order: Vec<u8> = (0..MICONS.len() as u8).collect();
        order.sort_by_key(|&i| i != icon);
        let items = order
            .into_iter()
            .map(|i| Item { icon: MICONS[i as usize].0, title: MICONS[i as usize].1.to_string(), detail: if i == icon { "suggested".into() } else { String::new() }, act: ActionId::AddWithIcon(i), ..Item::default() })
            .collect();
        self.pal_open(Some(format!("Pick an icon for {}", name)), "", items, false);
        self.palette.pending = Some((name, sub, gpu));
    }

    /// ADD-04: create the machine, notice, focus it (a [Health, btop] section appears).
    pub fn add_machine(&mut self, name: &str, sub: &str, icon: u8, gpu: bool) -> usize {
        let i = self.world.add_machine(name, sub, icon, gpu);
        self.notice(format!("Added {} · connected, checks passed · machine.add", name), false, 3.2);
        self.content_seq += 1;
        self.focus_machine(i + 1);
        i
    }

    /// Change-icon flow (ADD-05). `None` asks which machine first.
    pub fn pick_machine_icon(&mut self, m: Option<usize>) {
        match m {
            None => {
                let items = self.machine_items(ActionId::IconWhich);
                self.pal_open(Some("Change the icon for which machine?".into()), "", items, false);
            }
            Some(m) if m < self.world.machs.len() => {
                let cur = self.world.machs[m].icon;
                let items = MICONS
                    .iter()
                    .enumerate()
                    .map(|(i, &(id, l))| Item { icon: id, title: l.to_string(), detail: if i as u8 == cur { "current".into() } else { String::new() }, act: ActionId::SetIcon(m, i as u8), ..Item::default() })
                    .collect();
                let name = self.world.machs[m].name;
                self.pal_open(Some(format!("Icon for {}", name)), "", items, false);
            }
            _ => {}
        }
    }

    /// "Open which agent?" (TRM-09).
    fn open_agent_picker(&mut self) {
        let def = self.prefs.get("agent").to_string();
        let items = AGENTS
            .iter()
            .map(|&(k, n, cmd, st)| Item { icon: "bot", title: n.to_string(), sub: format!("runs {} · {}", cmd, st), detail: if k == def { "default".into() } else { String::new() }, act: ActionId::OpenAgentCli(k), ..Item::default() })
            .collect();
        self.pal_open(Some("Open which agent?".into()), "Agent CLI", items, false);
    }

    /// "Delete which session?" (BRD-21).
    fn delete_session_picker(&mut self) {
        let items = self
            .board
            .cards
            .iter()
            .filter(|c| c.deleting.is_none())
            .map(|c| Item { icon: "bot", title: c.q.clone(), sub: c.loop_name.to_string(), act: ActionId::Delete(c.id), ..Item::default() })
            .collect();
        self.pal_open(Some("Delete which session?".into()), "Session", items, false);
    }

    /// "Switch to machine…" (PAL-14).
    fn switch_machine_picker(&mut self) {
        let mut items = vec![Item { icon: "grid", title: "All machines".into(), act: ActionId::Machine(0), ..Item::default() }];
        items.extend(self.machine_items(|i| ActionId::Machine(i + 1)));
        self.pal_open(Some("Switch to machine…".into()), "Machine", items, false);
    }

    pub fn run_action(&mut self, a: ActionId) {
        match a {
            ActionId::PaneNew => self.new_pane_picker(false),
            ActionId::PaneNewDown => self.new_pane_picker(true),
            ActionId::SplitRight => self.pane_split(Dir::Row),
            ActionId::SplitDown => self.pane_split(Dir::Col),
            ActionId::Zoom => self.sh.toggle_zoom(self.now),
            ActionId::Close => self.pane_close(self.sh.focus),
            ActionId::UndoClose => self.undo_close(),
            ActionId::AgentOpen => self.open_agent(None),
            ActionId::AgentPick => self.open_agent_picker(),
            ActionId::DefaultAgent => {
                let opts: &'static [(&'static str, &'static str)] = &[("claude", "Claude Code"), ("codex", "Codex"), ("pi", "pi"), ("opencode", "opencode"), ("antigravity", "Antigravity")];
                self.pick_from(("agent", "Default agent", opts));
            }
            ActionId::MachinePick => self.switch_machine_picker(),
            ActionId::MachineBar => self.pick_from(PICK_MBAR),
            ActionId::MachineAdd => self.add_machine_flow(),
            ActionId::MachineIcon => self.pick_machine_icon(None),
            ActionId::ConfigOpen => self.open_settings_page("config"),
            ActionId::LoopDelete => self.delete_session_picker(),
            ActionId::TermOpen => self.new_pane(Kind::Term, None, false),
            ActionId::TermBtop => self.new_pane(Kind::Btop, None, false),
            ActionId::PaneOpen(k) => self.new_pane(k, None, false),
            ActionId::SectionAdd => {
                if self.view == ViewKind::Session {
                    self.close_session();
                }
                self.set_view(ViewKind::Panes);
                let a = match self.hit_rect(Hit::AddSec) {
                    Some(r) => Rect::new(r.x, r.cy() - 14.0, r.w, 28.0),
                    None => Rect::new(self.view_area.r() - 40.0, self.view_area.y, 28.0, 28.0),
                };
                self.menu = Some(Menu { anchor: a, for_: MenuFor::AddSection, t_open: self.now });
            }
            ActionId::Panes => {
                if self.view == ViewKind::Session {
                    self.close_session();
                }
                self.set_view(ViewKind::Panes)
            }
            ActionId::Agents => {
                if self.view != ViewKind::Session {
                    self.set_view(ViewKind::Agents)
                }
            }
            ActionId::QuickLook => self.toggle_ql(),
            ActionId::Settings => self.open_settings(),
            ActionId::ThemeSet => self.open_settings_page("themes"),
            ActionId::Appearance => self.pick_from(PICK_APPEARANCE),
            ActionId::Material => self.pick_from(PICK_MATERIAL),
            ActionId::Motion => self.pick_from(PICK_MOTION),
            ActionId::TermCursor => self.pick_from(PICK_TCURSOR),
            ActionId::SlowMo => {
                let v = if self.prefs.flag("slow") { "false" } else { "true" };
                self.set_pref("slow", v);
            }
            ActionId::Onboarding => self.start_onb(),
            ActionId::ReconnectDemo => self.reconnect_demo(),
            ActionId::Perf => self.toggle_perf(),
            ActionId::ResetBoard => {
                self.board = Board::new();
                self.notices.retain(|n| n.undo != Some(UndoKind::Board));
                self.notice("Board reset", false, 2.0);
            }
            ActionId::ResetChart => {
                self.set_view(ViewKind::Panes);
                for p in self.sh.panes.iter_mut().filter(|p| p.kind == Kind::Chart) {
                    p.chart.view = chart::View::default();
                }
            }
            ActionId::FocusNext => {
                self.set_view(ViewKind::Panes);
                let v = self.sh.visible_panes();
                if let Some(i) = v.iter().position(|&x| x == self.sh.focus) {
                    self.sh.set_focus(v[(i + 1) % v.len()], self.now);
                }
            }
            ActionId::PanBench => {
                self.set_view(ViewKind::Panes);
                self.ensure_chart();
                self.bench = Some(bench::Script::pan_only(self.now));
                if !self.show_perf {
                    self.toggle_perf();
                }
            }
            ActionId::Btop => {
                let f = self.sh.focus;
                match self.sh.try_pane(f).map(|p| p.kind) {
                    Some(Kind::Health) => self.sh.morph(f, Kind::Btop, self.now),
                    Some(Kind::Btop) => self.sh.morph(f, Kind::Health, self.now),
                    _ => self.notice("Focus a Health or btop pane first", false, 2.0),
                }
            }
            ActionId::Open(id) => {
                if self.view == ViewKind::Session {
                    self.sh.unzoom_now();
                }
                self.set_view(ViewKind::Agents);
                self.pending_open = Some(id);
            }
            ActionId::AtMachine(m) => {
                if self.view == ViewKind::Session {
                    self.close_session();
                }
                self.set_view(ViewKind::Panes);
                let sec = self.sh.sections.iter().position(|s| s.ws == tree::WS_PANES && s.machine == m);
                match sec {
                    Some(si) if self.sh.section_visible(si) => {
                        let fp = self.sh.first_pane(self.sh.sections[si].root);
                        self.sh.set_focus(fp, self.now);
                    }
                    // hidden by the machine filter, or no section yet: focus the machine
                    _ => self.focus_machine(m + 1),
                }
            }
            ActionId::Machine(k) => self.focus_machine(k),
            ActionId::SetPref(k, v) => self.set_pref(k, v),
            ActionId::OpenAgentCli(k) => self.open_agent(Some(k)),
            ActionId::NewKind(pk, below) => {
                let run_pane = matches!(pk, PK::K(Kind::Batch) | PK::K(Kind::State) | PK::K(Kind::Chart));
                if self.view != ViewKind::Panes || run_pane {
                    self.new_pane_on(pk, below, None);
                } else {
                    self.pane_machine_picker(pk, below);
                }
            }
            ActionId::NewKindOn(pk, below, m) => self.new_pane_on(pk, below, Some(m)),
            ActionId::AddHost(i) => {
                let f = FOUND[i];
                self.add_icon_picker(f.0.to_string(), f.1.to_string(), f.2, f.3);
            }
            ActionId::AddTyped => {
                let q = self.palette.query.trim().to_string();
                if !q.is_empty() {
                    self.add_icon_picker(q, "SSH · new host".into(), 0, true);
                }
            }
            ActionId::AddWithIcon(ic) => {
                if let Some((name, sub, gpu)) = self.palette.pending.take() {
                    self.add_machine(&name, &sub, ic, gpu);
                }
            }
            ActionId::IconWhich(m) => self.pick_machine_icon(Some(m)),
            ActionId::SetIcon(m, ic) => self.set_machine_icon(m, ic),
            ActionId::Delete(id) => {
                if self.view == ViewKind::Session {
                    self.close_session();
                }
                self.set_view(ViewKind::Agents);
                if let Some(name) = self.board.delete(id, self.now, self.size[1]) {
                    self.notice(format!("Deleted “{}” · loop.delete", name), true, 5.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::palette::fuzzy;
    use crate::app::{Input, K};
    use crate::gfx::paint::Painter;

    fn frame(app: &mut App, p: &mut Painter, t: f64) {
        app.update(t);
        p.begin_frame();
        app.build(p);
        p.text.end_frame();
    }
    fn typ(app: &mut App, s: &str) {
        for c in s.chars() {
            app.palette_key(K::Char(c), false, false);
        }
    }
    fn titles(app: &App) -> Vec<String> {
        app.palette.items().into_iter().map(|i| i.title).collect()
    }

    #[test]
    fn fuzzy_scores_like_the_mockup() {
        assert_eq!(fuzzy("spl", "Split Right"), 7); // 1 + 3 + 3
        assert_eq!(fuzzy("sr", "Split Right"), 2);
        assert_eq!(fuzzy("xyz", "Split Right"), -1);
        assert_eq!(fuzzy("", "x"), 0);
    }

    #[test]
    fn registry_has_every_pal10_action() {
        assert_eq!(ACTS[MOCK_ACTS - 1].api, "client.reconnect_demo");
        let apis = [
            "pane.new", "pane.new.down", "pane.split.right", "pane.split.down", "pane.zoom", "pane.close", "session.undo_close", "agent.open", "agent.open.pick",
            "client.default_agent", "machine.focus", "client.machine_bar", "machine.add", "machine.icon", "client.config.open", "loop.delete", "term.open", "term.btop",
            "pane.open.health", "pane.open.runs", "pane.open.chart", "pane.open.batch", "pane.open.state", "section.add", "client.view.panes", "client.view.agents",
            "client.quick_look", "client.settings", "theme.set", "client.appearance", "client.material", "client.motion", "client.terminal_cursor", "client.slowmo",
            "client.onboarding", "client.reconnect_demo",
        ];
        for a in apis {
            let act = ACTS.iter().find(|x| x.api == a).unwrap_or_else(|| panic!("missing {}", a));
            assert!(crate::app::svgicon::has(act.icon), "icon {} for {}", act.icon, a);
        }
    }

    #[test]
    fn palette_prefixes_filter_and_keys_move() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        app.mac = false;
        app.open_root("");
        let all = app.palette.items();
        assert!(all.iter().any(|i| i.tag == b'@') && all.iter().any(|i| i.tag == b'~'));
        let split = all.iter().find(|i| i.sub == "pane.split.right").unwrap();
        assert_eq!(split.detail, "Ctrl+D");
        typ(&mut app, "@");
        assert!(app.palette.items().iter().all(|i| i.tag == b'@'));
        assert_eq!(app.palette.items().len(), 3);
        app.palette_key(K::Backspace, false, false);
        typ(&mut app, "~");
        assert!(app.palette.items().iter().all(|i| i.tag == b'~'));
        app.palette.query = ">splr".into();
        assert_eq!(titles(&app)[0], "Split Right");
        app.palette.query = "zzqx".into();
        assert!(app.palette.items().is_empty());
        // ⌃N / ⌃P / arrows clamp
        app.palette.query.clear();
        app.palette_key(K::Char('n'), true, true);
        app.palette_key(K::Char('n'), true, true);
        assert_eq!(app.palette.sel, 2);
        app.palette_key(K::Char('p'), true, true);
        app.palette_key(K::Up, false, false);
        app.palette_key(K::Up, false, false);
        assert_eq!(app.palette.sel, 0);
        assert!(app.palette.query.is_empty(), "⌃N must not type");
        app.palette_key(K::Escape, false, false);
        assert!(!app.palette.open);
    }

    #[test]
    fn pick_from_marks_current_and_applies() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        app.run_action(ActionId::Appearance);
        assert_eq!(app.palette.title.as_deref(), Some("Appearance…"));
        let it = app.palette.items();
        assert_eq!(it[0].icon, "check"); // system is the default
        assert_eq!(it[1].icon, "arrow");
        typ(&mut app, "dar");
        app.palette_key(K::Enter, false, false);
        assert_eq!(app.prefs.get("appearance"), "dark");
        assert!(!app.palette.open);
        app.run_action(ActionId::DefaultAgent);
        typ(&mut app, "codex");
        app.palette_key(K::Enter, false, false);
        assert_eq!(app.prefs.get("agent"), "codex");
        app.run_action(ActionId::AgentPick);
        let it = app.palette.items();
        assert_eq!(it[1].detail, "default");
        assert_eq!(it[0].sub, "runs claude · Skill and MCP tools installed");
    }

    #[test]
    fn add_machine_flow_creates_and_focuses() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        let mut p = Painter::new();
        frame(&mut app, &mut p, 0.0);
        app.open_root("");
        typ(&mut app, "add machine");
        assert_eq!(titles(&app)[0], "Add Machine…");
        app.palette_key(K::Enter, false, false);
        assert!(app.palette.open);
        assert_eq!(app.palette.title.as_deref(), Some("Add a machine"));
        assert_eq!(titles(&app), vec!["yog-sothoth", "lambda-h100", "pi5"]);
        typ(&mut app, "shoggoth");
        assert_eq!(titles(&app), vec!["Connect to shoggoth"]);
        app.palette_key(K::Enter, false, false);
        assert_eq!(app.palette.title.as_deref(), Some("Pick an icon for shoggoth"));
        let it = app.palette.items();
        assert_eq!((it[0].title.as_str(), it[0].detail.as_str()), ("Server", "suggested"));
        assert_eq!(it.len(), 8);
        app.palette_key(K::Down, false, false);
        app.palette_key(K::Enter, false, false);
        assert_eq!(app.world.machs.len(), 4);
        let m = &app.world.machs[3];
        assert_eq!((m.name, m.sub, m.icon, m.jobs, m.up), ("shoggoth", "new host", 1, "no runs yet", "just now"));
        assert_eq!(m.m[0].val, 12.0);
        assert_eq!(m.detail(0), "Idle, ready for jobs");
        assert_eq!(app.mfocus, 4);
        assert!(app.sh.sections.iter().any(|s| s.ws == tree::WS_PANES && s.machine == 3));
        assert!(app.notices.iter().any(|x| x.text == "Added shoggoth · connected, checks passed · machine.add"));
        // a found CPU host
        app.add_machine_flow();
        assert_eq!(titles(&app), vec!["yog-sothoth", "lambda-h100", "pi5"]);
        typ(&mut app, "pi5");
        assert_eq!(titles(&app), vec!["pi5"]); // no "Connect to" for a found host
        app.palette_key(K::Enter, false, false);
        assert_eq!(titles(&app)[0], "Container or small board");
        app.palette_key(K::Enter, false, false);
        let m = &app.world.machs[4];
        assert_eq!((m.name, m.sub, m.m[0].name, m.detail(3).as_str()), ("pi5", "Raspberry Pi 5", "CPU", "64 GB SD card"));
        // the added machines tick and draw
        for t in 1..30 {
            frame(&mut app, &mut p, t as f64 * 0.1);
        }
    }

    #[test]
    fn change_icon_flow() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        app.open_root("");
        typ(&mut app, "change machine icon");
        app.palette_run();
        assert_eq!(app.palette.title.as_deref(), Some("Change the icon for which machine?"));
        typ(&mut app, "rosie");
        app.palette_run();
        assert_eq!(app.palette.title.as_deref(), Some("Icon for rosie"));
        let it = app.palette.items();
        assert_eq!(it[4].detail, "current");
        typ(&mut app, "rock");
        app.palette_run();
        assert_eq!(app.world.machs[1].icon, 6);
        assert!(app.notices.iter().any(|x| x.text == "rosie icon changed · machine.set_icon"));
    }

    #[test]
    fn new_pane_picker_two_steps() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        let mut p = Painter::new();
        frame(&mut app, &mut p, 0.0);
        app.new_pane_picker(true);
        assert_eq!(app.palette.title.as_deref(), Some("New pane below…"));
        assert_eq!(app.palette.placeholder, "Pane type");
        let it = app.palette.items();
        assert_eq!(it.len(), 8);
        assert_eq!(it[3].title, "Agent");
        assert_eq!(it[3].detail, "pane.open.claude");
        typ(&mut app, "term");
        app.palette_run();
        assert_eq!(app.palette.title.as_deref(), Some("Terminal on which machine?"));
        let it = app.palette.items();
        assert_eq!(it.len(), 3);
        assert!(it.iter().any(|i| i.detail == "this section"));
        // a run pane skips the machine step
        app.new_pane_picker(false);
        typ(&mut app, "batch");
        app.palette_run();
        assert!(!app.palette.open);
        for t in 1..20 {
            frame(&mut app, &mut p, t as f64 * 0.05);
        }
    }

    #[test]
    fn dimmed_items_cannot_be_picked() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        app.pal_open(Some("t".into()), "", vec![Item { title: "x".into(), dim: Some("nyarlathotep has no runs".into()), ..Item::default() }], false);
        assert_eq!(app.palette.selected_action(), None);
        app.palette_key(K::Enter, false, false);
        assert!(app.palette.open);
    }

    #[test]
    fn switch_machine_and_at_items() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        app.run_action(ActionId::MachinePick);
        assert_eq!(titles(&app), vec!["All machines", "cthulhu", "rosie", "nyarlathotep"]);
        typ(&mut app, "rosie");
        app.palette_run();
        assert_eq!(app.mfocus, 2);
        app.set_view(ViewKind::Agents);
        app.open_root("@nyar");
        app.palette_run();
        assert_eq!(app.view, ViewKind::Panes);
        let f = app.sh.focus;
        assert_eq!(app.sh.sections[app.sh.pane(f).sec].machine, 2);
    }

    #[test]
    fn delete_session_picker_deletes() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        let n = app.board.cards.iter().filter(|c| c.deleting.is_none()).count();
        app.run_action(ActionId::LoopDelete);
        assert_eq!(app.palette.title.as_deref(), Some("Delete which session?"));
        assert_eq!(app.palette.items().len(), n);
        app.palette_run();
        assert_eq!(app.view, ViewKind::Agents);
        assert!(app.board.cards.iter().any(|c| c.deleting.is_some()));
        assert!(app.notices.iter().any(|x| x.text.starts_with("Deleted “") && x.text.ends_with("” · loop.delete")));
    }

    #[test]
    fn click_and_old_entry_point_work() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        let mut p = Painter::new();
        app.open_palette();
        frame(&mut app, &mut p, 0.5);
        assert!(app.palette.items().iter().any(|i| i.tag == b'@'));
        let r = app.hit_rect(Hit::PalRow(2)).expect("row 2");
        app.input(Input::Move([r.cx(), r.cy()]), 0.55);
        frame(&mut app, &mut p, 0.6);
        assert_eq!(app.palette.sel, 2);
        app.input(Input::Down([r.cx(), r.cy()]), 0.6);
        assert!(!app.palette.open); // ran Split Right
    }
}
