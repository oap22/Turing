//! Ctrl/⌘K command palette: fade + 4 px rise, substring/subsequence filter, arrows + Enter.

use super::theme::*;
use super::{App, Hit};
use crate::gfx::anim::{ease, lerp};
use crate::gfx::paint::{alpha, Align, Painter, Rect};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ActionId {
    Panes,
    Agents,
    Perf,
    ResetBoard,
    ResetChart,
    FocusNext,
    PanBench,
    SplitRight,
    SplitDown,
    Close,
    UndoClose,
    Zoom,
    Btop,
    Machine(usize),
    QuickLook,
    /// open an agent session (a `~` item)
    Open(u32),
}

pub struct Action {
    pub title: &'static str,
    pub sub: &'static str,
    pub keys: &'static str,
    pub id: ActionId,
}

pub const ACTIONS: &[Action] = &[
    Action { title: "Switch to Panes", sub: "view.panes", keys: "Ctrl 1", id: ActionId::Panes },
    Action { title: "Switch to Agents", sub: "view.agents", keys: "Ctrl 2", id: ActionId::Agents },
    Action { title: "Toggle perf overlay", sub: "debug.perf", keys: "F12", id: ActionId::Perf },
    Action { title: "Reset board", sub: "board.reset", keys: "", id: ActionId::ResetBoard },
    Action { title: "Reset chart view", sub: "chart.reset", keys: "dbl-click", id: ActionId::ResetChart },
    Action { title: "Focus next pane", sub: "pane.focus.next", keys: "Ctrl →", id: ActionId::FocusNext },
    Action { title: "Run chart pan benchmark", sub: "debug.bench.pan", keys: "", id: ActionId::PanBench },
    Action { title: "Split Right", sub: "pane.split_right", keys: "Ctrl D", id: ActionId::SplitRight },
    Action { title: "Split Down", sub: "pane.split_down", keys: "Ctrl ⇧ D", id: ActionId::SplitDown },
    Action { title: "Close Pane", sub: "pane.close", keys: "Ctrl W", id: ActionId::Close },
    Action { title: "Undo Close", sub: "session.undo_close", keys: "Ctrl ⇧ T", id: ActionId::UndoClose },
    Action { title: "Zoom Pane", sub: "pane.zoom", keys: "Ctrl ⇧ ↩", id: ActionId::Zoom },
    Action { title: "Toggle btop / Health", sub: "pane.btop", keys: "", id: ActionId::Btop },
    Action { title: "All machines", sub: "machine.focus all", keys: "Alt 1", id: ActionId::Machine(0) },
    Action { title: "Focus cthulhu", sub: "machine.focus cthulhu", keys: "Alt 2", id: ActionId::Machine(1) },
    Action { title: "Focus rosie", sub: "machine.focus rosie", keys: "Alt 3", id: ActionId::Machine(2) },
    Action { title: "Focus nyarlathotep", sub: "machine.focus nyarlathotep", keys: "Alt 4", id: ActionId::Machine(3) },
    Action { title: "Quick Look", sub: "client.quick_look", keys: "Ctrl Y", id: ActionId::QuickLook },
];

pub struct Palette {
    pub open: bool,
    pub t_open: f64,
    pub t_close: f64,
    pub query: String,
    pub sel: usize,
    /// `~` items: (question, "agent · loop", card id), filled when the palette opens
    pub extra: Vec<(String, String, u32)>,
}

/// Score a query against a title: substring beats subsequence; None = no match.
fn score(q: &str, title: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(0);
    }
    let t = title.to_lowercase();
    let q = q.to_lowercase();
    if let Some(i) = t.find(&q) {
        return Some(1000 - i as i32);
    }
    let mut it = t.chars();
    let mut gaps = 0;
    for qc in q.chars() {
        let mut found = false;
        for tc in it.by_ref() {
            if tc == qc {
                found = true;
                break;
            }
            gaps += 1;
        }
        if !found {
            return None;
        }
    }
    Some(500 - gaps)
}

impl Palette {
    pub fn new() -> Self {
        Palette { open: false, t_open: -10.0, t_close: -10.0, query: String::new(), sel: 0, extra: Vec::new() }
    }
    pub fn open(&mut self, now: f64) {
        self.open = true;
        self.t_open = now;
        self.query.clear();
        self.sel = 0;
    }
    pub fn close(&mut self, now: f64) {
        if self.open {
            self.open = false;
            self.t_close = now;
        }
    }
    pub fn animating(&self, now: f64) -> bool {
        now - self.t_open < 0.12 || now - self.t_close < 0.12
    }
    /// Indices: < ACTIONS.len() are actions, the rest are `~` agent items.
    /// A query starting with `~` lists only agents.
    pub fn items(&self) -> Vec<usize> {
        let (agents_only, q) = match self.query.strip_prefix('~') {
            Some(r) => (true, r.trim_start()),
            None => (false, self.query.as_str()),
        };
        let n = ACTIONS.len();
        let mut v: Vec<(i32, usize)> = if agents_only { Vec::new() } else { ACTIONS.iter().enumerate().filter_map(|(i, a)| score(q, a.title).map(|s| (s, i))).collect() };
        v.extend(self.extra.iter().enumerate().filter_map(|(j, e)| score(q, &e.0).map(|s| (s - 1, n + j))));
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v.into_iter().map(|x| x.1).collect()
    }
    /// (title, sub, keys, id) of an item index.
    pub fn entry(&self, i: usize) -> (String, String, &'static str, ActionId) {
        if i < ACTIONS.len() {
            let a = &ACTIONS[i];
            (a.title.to_string(), a.sub.to_string(), a.keys, a.id)
        } else {
            let e = &self.extra[i - ACTIONS.len()];
            (e.0.clone(), e.1.clone(), "", ActionId::Open(e.2))
        }
    }
    pub fn move_sel(&mut self, d: i32) {
        let n = self.items().len() as i32;
        if n > 0 {
            self.sel = (((self.sel as i32 + d) % n + n) % n) as usize;
        }
    }
    pub fn selected_action(&self) -> Option<ActionId> {
        self.items().get(self.sel).map(|&i| self.entry(i).3)
    }
}

impl App {
    pub fn draw_palette(&mut self, p: &mut Painter) {
        let now = self.now;
        let pal = &self.palette;
        let (a, rise) = if pal.open {
            let t = (((now - pal.t_open) / 0.1) as f32).clamp(0.0, 1.0);
            (t, 1.0 - ease(t))
        } else {
            let t = (((now - pal.t_close) / 0.1) as f32).clamp(0.0, 1.0);
            (1.0 - t, 0.0)
        };
        if a <= 0.0 {
            return;
        }
        let [w, h] = self.size;
        p.save();
        p.layer(6);
        p.opacity = a;
        if pal.open {
            self.hits.push((Rect::new(0.0, 0.0, w, h), Hit::Scrim));
        }
        let bw = (w - 32.0).min(600.0);
        let items = pal.items();
        let rows = items.len().max(1) as f32;
        let row_h = 49.0;
        let list_h = (rows * row_h).min((h * 0.5).min(380.0)) + 12.0;
        let bh = 47.0 + list_h + 33.0;
        let by = (h * 0.14).max(56.0) + rise * 4.0;
        let s = lerp(0.995, 1.0, 1.0 - rise);
        let bxw = bw * s;
        let r = Rect::new((w - bxw) * 0.5, by, bxw, bh * s);
        p.shadow(r, 14.0, 20.0, 60.0, [0.0, 0.0, 0.0, 0.35]);
        p.rect_border(r, 14.0, alpha(SIDE(), 0.96), 1.0, LINE());
        if pal.open {
            self.hits.push((r, Hit::PalBox));
        }
        // input
        let ix = r.x + 14.0;
        let icy = r.y + 23.5;
        if pal.query.is_empty() {
            p.text_mid(ix, icy, "Search actions, ~agents, @machines, settings", &T15, alpha(MUTE(), 0.8), Align::Left);
        }
        let qw = if pal.query.is_empty() { 0.0 } else { p.text_mid(ix, icy, &pal.query, &T15, FG(), Align::Left)[0] };
        if pal.open && ((now - pal.t_open) * 2.0) as i64 % 2 == 0 {
            p.rect(Rect::new(ix + qw + 1.0, icy - 9.0, 1.5, 18.0), 0.0, FOCUS());
        }
        p.hline(r.x, r.r(), r.y + 47.0, LINE());
        // list
        let lr = Rect::new(r.x + 6.0, r.y + 47.0 + 6.0, r.w - 12.0, list_h - 12.0);
        p.save();
        p.clip_to(lr);
        if items.is_empty() {
            p.text_mid(lr.cx(), lr.y + 24.0, "No matching actions", &T13, MUTE(), Align::Center);
        }
        for (k, &i) in items.iter().enumerate() {
            let (title, sub, keys, aid) = pal.entry(i);
            let rr = Rect::new(lr.x, lr.y + k as f32 * row_h, lr.w, row_h);
            let sel = k == pal.sel;
            let hov = self.hover == Some(Hit::PalRow(k));
            if sel {
                p.rect(rr, 8.0, H11());
            } else if hov {
                p.rect(rr, 8.0, H6());
            }
            // icon: a small glyph per action
            let icx = rr.x + 18.0;
            let icy2 = rr.cy();
            match aid {
                ActionId::Panes => super::icons::grid(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::Agents => super::icons::shield(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::Perf => super::icons::gauge(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::ResetBoard => super::icons::list(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::ResetChart | ActionId::PanBench => super::icons::chart_icon(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::FocusNext => super::icons::plus(p, icx, icy2, 12.0, MUTE()),
                ActionId::SplitRight => super::icons::cols(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::SplitDown => super::icons::rows(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::Close => super::icons::cross(p, icx, icy2, 12.0, MUTE()),
                ActionId::UndoClose => super::icons::list(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::Zoom => super::icons::maxi(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::Btop => super::icons::term(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::Machine(_) => super::icons::server(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::QuickLook => super::icons::chart_icon(p, icx - 6.0, icy2 - 6.0, 12.0, MUTE()),
                ActionId::Open(_) => {
                    p.text_mid(icx, icy2, "~", &M12, MUTE(), Align::Center);
                }
            }
            p.text_box(rr.x + 36.0, rr.y + 7.0, (rr.w - 36.0 - 80.0).max(10.0), 1, &title, &T13, FG());
            p.text(rr.x + 36.0, rr.y + 26.0, &sub, &M11, MUTE(), Align::Left);
            if !keys.is_empty() {
                p.text_mid(rr.r() - 10.0, rr.cy(), keys, &M11, MUTE(), Align::Right);
            }
            if pal.open {
                self.hits.push((rr.intersect(&lr), Hit::PalRow(k)));
            }
        }
        p.restore();
        // footer
        let fy = r.b() - 33.0;
        p.hline(r.x, r.r(), fy, LINE());
        let fcy = fy + 16.5;
        let mw = p.text_mid(r.x + 14.0, fcy, "↑↓ move", &T11, MUTE(), Align::Left)[0];
        p.text_mid(r.x + 14.0 + mw + 14.0, fcy, "↩ run", &T11, MUTE(), Align::Left);
        p.text_mid(r.r() - 14.0, fcy, "Esc to close", &T11, MUTE(), Align::Right);
        p.restore();
    }
}

impl super::App {
    /// Open the palette pre-filled with a prefix ("~" for Mod+P, "" for Mod+Shift+P).
    pub fn open_palette_prefix(&mut self, prefix: &str) {
        self.open_palette();
        self.palette.query = prefix.to_string();
    }
    /// Mod+N / Mod+Shift+N: the new-pane kind picker (PAL-12).
    pub fn new_pane_picker(&mut self, below: bool) {
        let _ = below;
        self.open_palette();
    }
}
