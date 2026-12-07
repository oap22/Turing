//! Command palette and pickers (PAL-01..15): one panel, a list of items, fuzzy filter,
//! `>` `@` `~` prefixes, keys, hover, scroll. The items and what they do live in actions.rs.

use super::theme::*;
use super::tree::{dur, Kind};
use super::{App, Hit, K};
use crate::gfx::anim::{ease, lerp};
use crate::gfx::paint::{alpha, Align, Painter, Rect};

pub use super::actions::ActionId;

/// A new-pane picker kind: a pane kind, or an agent (a terminal running an agent CLI).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PK {
    K(Kind),
    Agent,
}

/// One palette row (the mockup's `{icon, title, sub, detail}`).
#[derive(Clone, Debug)]
pub struct Item {
    /// svgicon name
    pub icon: &'static str,
    pub title: String,
    pub sub: String,
    /// sub in mono (API names)
    pub mono: bool,
    /// right column: shortcut, "current", "suggested", "this section"…
    pub detail: String,
    /// root filter tag: b'>' action, b'@' machine, b'~' agent session, 0 picker option
    pub tag: u8,
    /// not allowed here: dimmed, can't be picked, the reason shows on the right
    pub dim: Option<String>,
    pub act: ActionId,
}

impl Default for Item {
    fn default() -> Self {
        Item { icon: "arrow", title: String::new(), sub: String::new(), mono: false, detail: String::new(), tag: 0, dim: None, act: ActionId::Panes }
    }
}

pub struct Palette {
    pub open: bool,
    pub t_open: f64,
    pub t_close: f64,
    pub query: String,
    pub sel: usize,
    /// `~` items set by `App::open_palette` (kept for the old entry point)
    pub extra: Vec<(String, String, u32)>,
    /// picker title (None for the root palette)
    pub title: Option<String>,
    pub placeholder: String,
    /// root palette: prefixes, sorting by score, cap 50
    pub root: bool,
    /// every item before filtering
    pub all: Vec<Item>,
    /// add-machine picker: a typed unknown host adds "Connect to <q>"
    pub add_host: bool,
    /// machine names already added (add-machine picker)
    pub taken: Vec<String>,
    /// add-machine: host waiting for its icon (name, sub, gpu)
    pub pending: Option<(String, String, bool)>,
    pub scroll: f32,
    seen_sel: usize,
    last_mouse: [f32; 2],
}

/// The mockup's `fuzzy`: in-order characters, +3 for a consecutive match, +1 otherwise.
/// -1 = no match.
pub fn fuzzy(q: &str, s: &str) -> i32 {
    let q = q.to_lowercase();
    let s: Vec<char> = s.to_lowercase().chars().collect();
    let (mut i, mut sc, mut last) = (0usize, 0i32, -2i64);
    for ch in q.chars() {
        let Some(j) = s[i.min(s.len())..].iter().position(|&c| c == ch).map(|j| j + i) else { return -1 };
        sc += if j as i64 == last + 1 { 3 } else { 1 };
        last = j as i64;
        i = j + 1;
    }
    sc
}

impl Palette {
    pub fn new() -> Self {
        Palette {
            open: false,
            t_open: -10.0,
            t_close: -10.0,
            query: String::new(),
            sel: 0,
            extra: Vec::new(),
            title: None,
            placeholder: "Search actions, ~agents, @machines, settings".into(),
            root: true,
            all: Vec::new(),
            add_host: false,
            taken: Vec::new(),
            pending: None,
            scroll: 0.0,
            seen_sel: usize::MAX,
            last_mouse: [-1.0; 2],
        }
    }
    /// Open the root palette. Its items are filled by the App on the next frame (or now,
    /// through `App::open_root`).
    pub fn open(&mut self, now: f64) {
        self.show(now);
        self.title = None;
        self.placeholder = "Search actions, ~agents, @machines, settings".into();
        self.root = true;
        self.all.clear();
    }
    fn show(&mut self, now: f64) {
        // a picker that opens from a picker swaps in place (the mockup closes and reopens in
        // one task, so the panel never animates)
        if !self.open && now - self.t_close < 1e-9 {
            self.t_open = now - 1.0;
        } else if !self.open {
            self.t_open = now;
        }
        self.open = true;
        self.query.clear();
        self.sel = 0;
        self.scroll = 0.0;
        self.seen_sel = usize::MAX;
        self.add_host = false;
        self.taken.clear();
    }
    pub fn close(&mut self, now: f64) {
        if self.open {
            self.open = false;
            self.t_close = now;
        }
    }
    pub fn animating(&self, now: f64) -> bool {
        let d = dur::PAL as f64 + 0.02;
        now - self.t_open < d || now - self.t_close < d
    }

    /// Root items when the App hasn't filled them yet (old `palette.open` callers).
    fn fallback_root(&self) -> Vec<Item> {
        let mut v: Vec<Item> = super::actions::ACTS
            .iter()
            .map(|a| Item { icon: a.icon, title: a.title.into(), sub: a.api.into(), mono: true, detail: a.pc.into(), tag: b'>', dim: None, act: a.id })
            .collect();
        v.extend(self.extra.iter().map(|e| Item { icon: "bot", title: e.0.clone(), sub: e.1.clone(), tag: b'~', act: ActionId::Open(e.2), ..Item::default() }));
        v
    }

    /// The filtered list (`P.items(q)`).
    pub fn items(&self) -> Vec<Item> {
        let q = self.query.trim();
        if self.root {
            let fb;
            let all = if self.all.is_empty() {
                fb = self.fallback_root();
                &fb
            } else {
                &self.all
            };
            let (tags, q): (&[u8], &str) = match q.chars().next() {
                Some('>') => (b">", q[1..].trim()),
                Some('@') => (b"@", q[1..].trim()),
                Some('~') => (b"~", q[1..].trim()),
                _ => (b">@~", q),
            };
            let mut v: Vec<(i32, &Item)> = all.iter().filter(|it| tags.contains(&it.tag)).map(|it| (if q.is_empty() { 1 } else { fuzzy(q, &it.title) }, it)).filter(|x| x.0 >= 0).collect();
            v.sort_by(|a, b| b.0.cmp(&a.0));
            return v.into_iter().take(50).map(|x| x.1.clone()).collect();
        }
        let mut v: Vec<Item> = self.all.iter().filter(|it| q.is_empty() || fuzzy(q, &it.title) >= 0).cloned().collect();
        if self.add_host && !q.is_empty() && !self.taken.iter().any(|t| t == q) && !super::actions::FOUND.iter().any(|f| f.0 == q) {
            v.push(Item { icon: "plus", title: format!("Connect to {}", q), sub: "Over SSH".into(), act: ActionId::AddTyped, ..Item::default() });
        }
        v
    }
    pub fn move_sel(&mut self, d: i32) {
        let n = self.items().len() as i32;
        self.sel = (self.sel as i32 + d).clamp(0, (n - 1).max(0)) as usize;
    }
    /// The selected item's action; None when empty or dimmed.
    pub fn selected_action(&self) -> Option<ActionId> {
        self.items().get(self.sel).filter(|it| it.dim.is_none()).map(|it| it.act)
    }
}

/// Row height: two lines with a sub, one without (7 px padding top and bottom).
fn row_h(it: &Item) -> f32 {
    if it.sub.is_empty() { 32.0 } else { 48.0 }
}

impl App {
    /// Open a picker (or the root list) with these items (`openPicker`).
    pub fn pal_open(&mut self, title: Option<String>, placeholder: &str, items: Vec<Item>, root: bool) {
        self.menu = None;
        let now = self.now;
        self.palette.show(now);
        self.palette.title = title;
        self.palette.placeholder = placeholder.to_string();
        self.palette.root = root;
        self.palette.all = items;
        self.needs_redraw = true;
    }

    /// Run the selected item (Enter, click).
    pub fn palette_run(&mut self) {
        if let Some(a) = self.palette.selected_action() {
            self.palette.close(self.now);
            self.run_action(a);
        }
    }

    /// Keys while the palette is open (PAL-08, KEY rows). `ctrl` is the physical Control key,
    /// `cmd` the platform Mod. Always consumes the key.
    pub fn palette_key(&mut self, key: K, ctrl: bool, cmd: bool) -> bool {
        let lower = match key {
            K::Char(c) => K::Char(c.to_ascii_lowercase()),
            k => k,
        };
        match key {
            K::Escape => self.palette.close(self.now),
            K::Up => self.palette.move_sel(-1),
            K::Down | K::Tab => self.palette.move_sel(1),
            _ if ctrl && lower == K::Char('p') => self.palette.move_sel(-1),
            _ if ctrl && lower == K::Char('n') => self.palette.move_sel(1),
            K::Enter => self.palette_run(),
            K::Backspace => {
                self.palette.query.pop();
                self.palette.sel = 0;
            }
            K::Char(c) if !ctrl && !cmd => {
                self.palette.query.push(c);
                self.palette.sel = 0;
            }
            _ => {}
        }
        true
    }

    /// Wheel over the open palette scrolls the list.
    pub fn palette_wheel(&mut self, dy: f32) -> bool {
        if !self.palette.open {
            return false;
        }
        self.palette.scroll = (self.palette.scroll - dy * 40.0).max(0.0);
        true
    }

    /// Open the palette pre-filled with a prefix ("~" for Mod+P, "" for Mod+Shift+P).
    pub fn open_palette_prefix(&mut self, prefix: &str) {
        self.open_root(prefix);
    }

    /// Headless screenshot hook (`--shot pal-…`): phase 0 at t=0, phase 1 at t=0.5, capture
    /// at t=1.2. Names: pal, pal-search, pal-at, pal-tilde, pal-nomatch, pal-newpane,
    /// pal-newpane-machine, pal-add, pal-add-typed, pal-add-icon, pal-added, pal-icon,
    /// pal-appearance, pal-agent.
    pub fn palette_shot(&mut self, view: &str, phase: u8) {
        if !view.starts_with("pal") || view == "palette" {
            return;
        }
        let typ = |app: &mut App, s: &str| {
            for c in s.chars() {
                app.palette_key(K::Char(c), false, false);
            }
        };
        match (view, phase) {
            ("pal", 0) | ("pal-search", 0) | ("pal-nomatch", 0) => self.open_root(""),
            ("pal-search", 1) => typ(self, "split"),
            ("pal-nomatch", 1) => typ(self, "zzqx"),
            ("pal-at", 0) => self.open_root("@"),
            ("pal-tilde", 0) => self.open_root("~"),
            ("pal-newpane", 0) | ("pal-newpane-machine", 0) => self.new_pane_picker(false),
            ("pal-newpane-machine", 1) => self.run_action(ActionId::NewKind(PK::K(Kind::Term), false)),
            ("pal-add", 0) | ("pal-add-typed", 0) | ("pal-add-icon", 0) => self.add_machine_flow(),
            ("pal-add-typed", 1) => typ(self, "shoggoth"),
            ("pal-add-icon", 1) => {
                self.palette.close(self.now);
                self.run_action(ActionId::AddHost(0));
            }
            ("pal-added", 0) => {
                self.add_machine("yog-sothoth", "Tailscale · RTX 4090 desktop", 2, true);
            }
            ("pal-icon", 0) => self.pick_machine_icon(Some(1)),
            ("pal-appearance", 0) => self.run_action(ActionId::Appearance),
            ("pal-agent", 0) => self.run_action(ActionId::AgentPick),
            _ => {}
        }
    }

    pub fn draw_palette(&mut self, p: &mut Painter) {
        let now = self.now;
        if self.palette.open && self.palette.root && self.palette.all.is_empty() {
            self.palette.all = self.root_items();
        }
        // pal 100: scrim linear, panel ease (translateY 4 → 0, scale .995 → 1)
        let pd = dur::PAL as f64;
        let (a, rise) = if self.palette.open {
            let t = (((now - self.palette.t_open) / pd) as f32).clamp(0.0, 1.0);
            (t, 1.0 - ease(t))
        } else {
            let t = (((now - self.palette.t_close) / pd) as f32).clamp(0.0, 1.0);
            (1.0 - t, ease(t))
        };
        if a <= 0.0 {
            return;
        }
        // hovering an item selects it (only when the pointer actually moved)
        if self.palette.open && self.mouse != self.palette.last_mouse {
            self.palette.last_mouse = self.mouse;
            if let Some(Hit::PalRow(k)) = self.hover {
                self.palette.sel = k;
                self.palette.seen_sel = k; // don't scroll on hover
            }
        }
        let items = self.palette.items();
        if self.palette.sel >= items.len() {
            self.palette.sel = items.len().saturating_sub(1);
        }
        let open = self.palette.open;
        let [w, h] = self.size;
        p.save();
        p.layer(6);
        p.opacity = a;
        if open {
            self.hits.push((Rect::new(0.0, 0.0, w, h), Hit::Scrim));
        }
        let bw = (w - 32.0).min(600.0);
        // heights
        let title_h = if self.palette.title.is_some() { 26.0 } else { 0.0 };
        let input_h = 46.0;
        let content: f32 = if items.is_empty() { 32.0 } else { items.iter().map(row_h).sum() };
        let list_max = 380.0f32.min(h * 0.5);
        let list_h = content.min(list_max - 12.0) + 12.0;
        let foot_h = 31.0;
        let bh = title_h + input_h + 1.0 + list_h + 1.0 + foot_h;
        let by = h * 0.14 + rise * 4.0;
        let s = lerp(1.0, 0.995, rise);
        let r = Rect::new((w - bw * s) * 0.5, by + bh * (1.0 - s) * 0.5, bw * s, bh * s);
        p.shadow(r, 14.0, 20.0, 60.0, [0.0, 0.0, 0.0, 0.35]);
        p.rect_border(r, 14.0, alpha(SIDE(), 0.96), 1.0, LINE());
        if open {
            self.hits.push((r, Hit::PalBox));
        }
        // title (12 px mute)
        if let Some(t) = &self.palette.title {
            p.text(r.x + 14.0, r.y + 10.0, t, &T12, MUTE(), Align::Left);
        }
        // input
        let ix = r.x + 14.0;
        let icy = r.y + title_h + input_h * 0.5;
        if self.palette.query.is_empty() {
            let ph = self.palette.placeholder.clone();
            p.text_mid(ix, icy, &ph, &T15, alpha(MUTE(), 0.8), Align::Left);
        }
        let qw = if self.palette.query.is_empty() { 0.0 } else { p.text_mid(ix, icy, &self.palette.query.clone(), &T15, FG(), Align::Left)[0] };
        if open && ((now - self.palette.t_open) * 2.0) as i64 % 2 == 0 {
            p.rect(Rect::new(ix + qw + 1.0, icy - 9.0, 1.5, 18.0), 0.0, FOCUS());
        }
        let ly = r.y + title_h + input_h;
        p.hline(r.x, r.r(), ly, LINE());
        // list (padding 6)
        let lr = Rect::new(r.x + 6.0, ly + 1.0 + 6.0, r.w - 12.0, list_h - 12.0);
        // keep the selection in view (only when it changed)
        if self.palette.sel != self.palette.seen_sel && !items.is_empty() {
            self.palette.seen_sel = self.palette.sel;
            let top: f32 = items[..self.palette.sel].iter().map(row_h).sum();
            let bot = top + row_h(&items[self.palette.sel]);
            if top < self.palette.scroll {
                self.palette.scroll = top;
            } else if bot > self.palette.scroll + lr.h {
                self.palette.scroll = bot - lr.h;
            }
        }
        self.palette.scroll = self.palette.scroll.clamp(0.0, (content - lr.h).max(0.0));
        let scroll = self.palette.scroll;
        p.save();
        p.clip_to(lr);
        if items.is_empty() {
            p.text_mid(lr.x + 36.0, lr.y + 16.0, "No match", &T13, FG(), Align::Left);
        }
        let mut y = lr.y - scroll;
        for (k, it) in items.iter().enumerate() {
            let rh = row_h(it);
            let rr = Rect::new(lr.x, y, lr.w, rh);
            y += rh;
            if rr.b() < lr.y || rr.y > lr.b() {
                continue;
            }
            let sel = k == self.palette.sel;
            if sel {
                p.rect(rr, 8.0, H11());
            }
            p.save();
            if it.dim.is_some() {
                p.opacity *= 0.45;
            }
            // 16 px icon, gap 10, title / sub, detail on the right spanning both rows
            super::svgicon::icon(p, it.icon, rr.x + 10.0, rr.cy() - 8.0, 16.0, MUTE());
            let detail = it.dim.as_deref().unwrap_or(&it.detail);
            let dw = if detail.is_empty() { 0.0 } else { p.text_mid(rr.r() - 10.0, rr.cy(), detail, &M11, MUTE(), Align::Right)[0] + 12.0 };
            let tx = rr.x + 36.0;
            let tw = (rr.r() - 10.0 - dw - tx).max(10.0);
            if it.sub.is_empty() {
                p.text_box(tx, rr.cy() - 9.0, tw, 1, &it.title, &T13, FG());
            } else {
                p.text_box(tx, rr.y + 7.0, tw, 1, &it.title, &T13, FG());
                let st = if it.mono { &M11 } else { &T115 };
                p.text_box(tx, rr.y + 26.0, tw, 1, &it.sub, st, MUTE());
            }
            p.restore();
            if open {
                self.hits.push((rr.intersect(&lr), Hit::PalRow(k)));
            }
        }
        p.restore();
        // footer: real platform hints (PAL-05)
        let fy = r.b() - foot_h;
        p.hline(r.x, r.r(), fy, LINE());
        let fcy = fy + foot_h * 0.5;
        let mw = p.text_mid(r.x + 14.0, fcy, "↑↓ move", &T115, MUTE(), Align::Left)[0];
        p.text_mid(r.x + 14.0 + mw + 14.0, fcy, "↩ run", &T115, MUTE(), Align::Left);
        let hint = if self.mac { "Esc close · ⌘K toggles · ⌘P agents" } else { "Esc close · Ctrl+K toggles · Ctrl+P agents" };
        p.text_mid(r.r() - 14.0, fcy, hint, &T115, MUTE(), Align::Right);
        p.restore();
    }
}
