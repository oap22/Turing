//! Settings sheet (SET-01..19). Modal: while open it takes all input.
//! Hits use `Hit::Ui(1, a, b)`:
//!   a 0 scrim (closes) · 1 nav page b · 2 segment (b = seg*16 + option) · 3 toggle b
//!   4 theme card (b = slot*1000 + theme index; slot 0 light, 1 dark) · 5 machine icon (b = m*8 + icon)
//!   6 app icon set (0 dynamic, 1 aurora, 2 ember, 3 paper) · 7 button b (see BTN_*)
//!   8 window background · 9 search field (looks only)
//!
//! Everything is laid out in window-local coordinates. At rest the window is drawn straight
//! into layer 5 (with `p.origin` at its top-left); while it animates it is drawn into a sprite
//! so it can scale (.97 -> 1) and slide (6px -> 0).

use super::*;
use crate::gfx::anim::{ease, Tween};
use crate::gfx::paint::{alpha, hex, mix, Align, Painter, Rect};
use crate::gfx::text::{Font, TStyle};
use super::svgicon::{icon, MICONS};
use super::widgets::app_icon;

// ---------------------------------------------------------------- text styles
const S_HEAD: TStyle = TStyle::new(Font::SansMed, 17.0).lh(22.0);
const S_H3: TStyle = TStyle::new(Font::SansMed, 15.0).lh(21.0);
const S_SMALL: TStyle = TStyle::new(Font::Sans, 12.5).lh(21.0);
const S_ACT: TStyle = TStyle::new(Font::SansMed, 13.0).lh(18.0);
const S_B: TStyle = TStyle::new(Font::SansMed, 13.0).lh(18.0);
const S_NAV: TStyle = TStyle::new(Font::SansMed, 13.0).lh(18.0);
const S_SEARCH: TStyle = TStyle::new(Font::Sans, 13.0).lh(18.0);
const S_D: TStyle = TStyle::new(Font::Sans, 12.0).lh(17.0);
const S_DM: TStyle = TStyle::new(Font::Mono, 12.0).lh(17.0);
const S_SEG: TStyle = TStyle::new(Font::SansMed, 12.0).lh(16.0);
const S_BTN: TStyle = TStyle::new(Font::SansMed, 12.0).lh(16.0);
const S_TC: TStyle = TStyle::new(Font::SansMed, 12.5).lh(17.0);
const S_H4: TStyle = TStyle::new(Font::SansMed, 12.5).lh(17.0);
const S_LBL: TStyle = TStyle::new(Font::Sans, 12.5).lh(17.0);
const S_KEY: TStyle = TStyle::new(Font::Sans, 12.5).lh(17.0);
const S_KAPI: TStyle = TStyle::new(Font::Mono, 11.5).lh(17.0);
const S_KK: TStyle = TStyle::new(Font::Mono, 12.0).lh(17.0);
const S_NOTE: TStyle = TStyle::new(Font::Sans, 12.5).lh(18.75);
const S_LUA: TStyle = TStyle::new(Font::Mono, 12.0).lh(19.2);
const S_AA: TStyle = TStyle::new(Font::SansMed, 26.0).lh(28.0);
const S_TL: TStyle = TStyle::new(Font::Mono, 15.0).lh(15.0);

// ---------------------------------------------------------------- tables
/// (key, label, tile icon, gradient top, gradient bottom) — the mockup's PAGES.
const PAGES: [(&str, &str, &str, u32, u32); 9] = [
    ("general", "General", "gear", 0x8e8e93, 0x636366),
    ("machines", "Machines", "globe", 0xa35cf0, 0x6a5cf0),
    ("interface", "Interface", "app", 0x3a3a3c, 0x1c1c1e),
    ("themes", "Themes", "palette", 0xff8a5c, 0xff4fa1),
    ("terminal", "Terminal", "term", 0x2c8a4b, 0x1d5e33),
    ("shortcuts", "Shortcuts", "command", 0x8e8e93, 0x48484a),
    ("agents", "Agents", "bot", 0x5b74f5, 0x3a4fd0),
    ("notifications", "Notifications", "bell", 0xff6b5c, 0xe0453a),
    ("config", "init.lua", "list", 0x3b6fd8, 0x22449a),
];
/// a 10px gap follows these nav rows
const GAP_AFTER: [usize; 3] = [1, 3, 7];

/// (key, name, cmd, status) — AGENTS and AGSTAT.
const AGENTS: [(&str, &str, &str, &str); 5] = [
    ("claude", "Claude Code", "claude", "Skill and MCP tools installed"),
    ("codex", "Codex", "codex", "Skill and MCP tools installed"),
    ("pi", "pi", "pi", "Instructions and the turing CLI"),
    ("opencode", "opencode", "opencode", "AGENTS.md and MCP tools"),
    ("antigravity", "Antigravity", "antigravity", "Not found on this Mac"),
];

/// Every action with a shortcut (PAL-10), then the palette itself: name, API, ⌘ keys, Ctrl keys.
const KEYS: [(&str, &str, &str, &str); 14] = [
    ("New Pane…", "pane.new", "⌘N", "Ctrl+N"),
    ("New Pane Below…", "pane.new.down", "⇧⌘N", "Ctrl+Shift+N"),
    ("Split Right", "pane.split.right", "⌘D", "Ctrl+D"),
    ("Split Down", "pane.split.down", "⇧⌘D", "Ctrl+Shift+D"),
    ("Zoom Pane", "pane.zoom", "⇧⌘↩", "Ctrl+Shift+Enter"),
    ("Close Pane", "pane.close", "⌘W", "Ctrl+W"),
    ("Undo Close", "session.undo_close", "⇧⌘T", "Ctrl+Shift+T"),
    ("Open Default Agent", "agent.open", "⌃⌘C", "Ctrl+Alt+C"),
    ("Switch to Machine…", "machine.focus", "⌃1", "Alt+1"),
    ("Show Panes", "client.view.panes", "⌘1", "Ctrl+1"),
    ("Show Agents", "client.view.agents", "⌘2", "Ctrl+2"),
    ("Quick Look", "client.quick_look", "⌘Y", "Ctrl+Y"),
    ("Settings…", "client.settings", "⌘,", "Ctrl+,"),
    ("Command palette", "client.palette.toggle", "⌘K", "Ctrl+K"),
];

fn rtt(name: &str) -> &'static str {
    match name {
        "cthulhu" => "9 ms",
        "rosie" => "24 ms",
        "nyarlathotep" => "local",
        _ => "—",
    }
}
fn mlua(name: &str) -> String {
    match name {
        "cthulhu" => r#"host = "cthulhu", gpu = true, launch = "ask""#.into(),
        "rosie" => r#"host = "rosie", scheduler = "slurm", launch = "off""#.into(),
        "nyarlathotep" => r#"host = "localhost", launch = "off""#.into(),
        k => format!("host = {}, launch = \"ask\"", q(k)),
    }
}
/// JSON.stringify for a string.
fn q(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

// buttons (a = 7)
const BTN_ADDM: u16 = 0;
const BTN_LUA_EDIT: u16 = 1;
const BTN_LUA_COPY: u16 = 2;
const BTN_IMPORT: u16 = 3;
const BTN_FONT: u16 = 4;
const BTN_TEST: u16 = 5;
// toggles (a = 3): visual only, state lives here (SET-18)
const TOG_LAUNCH: u16 = 0;
const TOG_EXT_LIGHT: u16 = 1;
const TOG_EXT_DARK: u16 = 2;
const TOG_AGENT0: u16 = 10;

const CARD_W: f32 = 176.0;
const CARD_GAP: f32 = 14.0;
const SCROLLER_H: f32 = 12.0 + 100.0 + 8.0 + 17.0 + 6.0;

pub struct Settings {
    pub open: bool,
    pub t: Tween,
    pub page: usize,
    /// body scroll (px) and the last measured content height / viewport height
    pub scroll: f32,
    content_h: f32,
    view_h: f32,
    /// theme scrollers: light, dark
    tscroll: [f32; 2],
    tmax: [f32; 2],
    /// scroller rects in screen coordinates (for the wheel)
    trect: [Rect; 2],
    /// body rect in screen coordinates
    body: Rect,
    /// centre the theme scrollers on their selection at the next draw
    center: bool,
    togs: Vec<(u16, Tween)>,
    /// segments drawn last frame: (pref key, option values)
    segs: Vec<(String, Vec<&'static str>)>,
    // per-frame drawing state
    off: [f32; 2],
    clip: Rect,
    sprite: bool,
}

impl Settings {
    pub fn new() -> Self {
        Settings {
            open: false,
            t: Tween::linear(0.0),
            page: 0,
            scroll: 0.0,
            content_h: 0.0,
            view_h: 0.0,
            tscroll: [0.0; 2],
            tmax: [0.0; 2],
            trect: [Rect::default(); 2],
            body: Rect::default(),
            center: true,
            togs: Vec::new(),
            segs: Vec::new(),
            off: [0.0; 2],
            clip: Rect::default(),
            sprite: false,
        }
    }
    fn tog(&mut self, id: u16) -> &mut Tween {
        if let Some(i) = self.togs.iter().position(|t| t.0 == id) {
            return &mut self.togs[i].1;
        }
        let on = id != TOG_AGENT0 + 4; // all on except Antigravity
        self.togs.push((id, Tween::new(if on { 1.0 } else { 0.0 })));
        &mut self.togs.last_mut().unwrap().1
    }
    fn set_page(&mut self, i: usize) {
        self.page = i.min(PAGES.len() - 1);
        self.scroll = 0.0;
        self.center = true;
    }
}

// ---------------------------------------------------------------- page model
enum Ctl {
    /// pref key, (value, label)
    Seg(String, Vec<(&'static str, String)>),
    Tog(u16),
    Btn(u16, &'static str),
    Note(&'static str),
    /// machine icon grid for machine m
    Icons(usize),
}

enum Item {
    Row { title: String, desc: String, mono: String, icon: Option<&'static str>, ctl: Ctl },
    AppIcons,
    /// theme scroller: dark slot?
    Themes(bool),
    Keys,
}

struct Group {
    title: String,
    small: String,
    act_text: String,
    /// (button id, label, icon)
    act: Vec<(u16, &'static str, Option<&'static str>)>,
    boxes: Vec<Vec<Item>>,
    lua: bool,
}

fn grp(title: &str) -> Group {
    Group { title: title.into(), small: String::new(), act_text: String::new(), act: Vec::new(), boxes: Vec::new(), lua: false }
}
fn row(title: &str, desc: &str, ctl: Ctl) -> Item {
    Item::Row { title: title.into(), desc: desc.into(), mono: String::new(), icon: None, ctl }
}
fn seg(key: &str, opts: &[(&'static str, &str)]) -> Ctl {
    Ctl::Seg(key.into(), opts.iter().map(|(v, l)| (*v, l.to_string())).collect())
}

/// Segmented control layout (wraps): button rects relative to (0,0), total size.
fn seg_layout(p: &mut Painter, labels: &[&str], maxw: f32) -> (Vec<Rect>, f32, f32) {
    let (pad, gap) = (2.0, 2.0);
    let mut out = Vec::new();
    let (mut x, mut y, mut w) = (pad, pad, 0.0f32);
    for l in labels {
        let bw = p.measure(l, &S_SEG)[0] + 20.0;
        if x > pad && x + bw + pad > maxw {
            x = pad;
            y += 24.0 + gap;
        }
        out.push(Rect::new(x, y, bw, 24.0));
        x += bw + gap;
        w = w.max(x - gap + pad);
    }
    (out, w, y + 24.0 + pad)
}

impl App {
    pub fn open_settings(&mut self) {
        if !self.settings.open {
            self.settings.scroll = 0.0;
            self.settings.center = true;
        }
        self.settings.open = true;
        self.settings.t.set(1.0, self.now, dur::FLOAT);
        self.needs_redraw = true;
    }
    /// Open on a page by key ("general" … "config"); used by "Open Config (init.lua)".
    pub fn open_settings_page(&mut self, key: &str) {
        if let Some(i) = PAGES.iter().position(|p| p.0 == key) {
            self.settings.set_page(i);
        }
        self.open_settings();
        self.settings.scroll = 0.0;
        self.settings.center = true;
    }
    pub fn close_settings(&mut self) {
        self.settings.open = false;
        self.settings.t.set(0.0, self.now, dur::FLOAT);
        self.needs_redraw = true;
    }
    pub fn settings_animating(&self) -> bool {
        let now = self.now;
        self.settings.t.active(now) || (self.settings.open && self.settings.togs.iter().any(|t| t.1.active(now)))
    }

    fn s_hov(&self, a: u16, b: u16) -> bool {
        self.hover == Some(Hit::Ui(1, a, b))
    }
    /// Push a hit rect given in window-local coordinates, clipped to the current clip.
    fn s_hit(&mut self, r: Rect, a: u16, b: u16) {
        let r = r.intersect(&self.settings.clip);
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let o = self.settings.off;
        self.hits.push((r.translate(o[0], o[1]), Hit::Ui(1, a, b)));
    }
    fn s_clip(&mut self, p: &mut Painter, r: Rect) {
        p.clip_to(r);
        self.settings.clip = self.settings.clip.intersect(&r);
    }

    /// Window size and whether it is narrow (NAR-03).
    fn s_geom(&self) -> (Rect, bool) {
        let [sw, sh] = self.size;
        let narrow = sw < 760.0;
        let w = (sw - 32.0).min(920.0).max(200.0);
        let h = (sh - 32.0).min(640.0).min(sh * 0.92).max(200.0);
        (Rect::new(((sw - w) * 0.5).round(), ((sh - h) * 0.5).round(), w, h), narrow)
    }

    /// Draw on layer 5 (above notices and onboarding, below the palette).
    pub fn draw_settings(&mut self, p: &mut Painter) {
        let now = self.now;
        let k = self.settings.t.get(now).clamp(0.0, 1.0);
        self.settings.segs.clear();
        if k <= 0.001 && !self.settings.open {
            return;
        }
        // scrim linear; window eased (CSS transition toward the new state)
        let kw = if self.settings.open { ease(k) } else { 1.0 - ease(1.0 - k) };
        let (win, _) = self.s_geom();
        p.save();
        p.layer(5);
        p.clip = None;
        p.origin = [0.0, 0.0];
        p.opacity = 1.0;
        // scrim
        p.rect(Rect::new(0.0, 0.0, self.size[0], self.size[1]), 0.0, [0.0, 0.0, 0.0, 0.22 * k]);
        self.hits.push((Rect::new(0.0, 0.0, self.size[0], self.size[1]), Hit::Ui(1, 0, 0)));
        let dy = 6.0 * (1.0 - kw);
        let scale = 0.97 + 0.03 * kw;
        // shadow 0 30 90 at 45 %
        let sr = Rect::new(win.cx() - win.w * scale * 0.5, win.cy() - win.h * scale * 0.5 + dy, win.w * scale, win.h * scale);
        p.shadow(sr, 16.0, 30.0, 90.0, [0.0, 0.0, 0.0, 0.45 * k]);
        let animating = self.settings.t.active(now) || k < 0.999;
        self.settings.off = [win.x, win.y + dy];
        if animating {
            self.settings.sprite = true;
            let id = p.begin_sprite(win.w, win.h);
            self.s_window(p, win.w, win.h);
            p.end_sprite();
            p.draw_sprite(id, win.cx(), win.cy() + dy, 0.0, scale, k);
        } else {
            self.settings.sprite = false;
            p.origin = [win.x, win.y];
            self.s_window(p, win.w, win.h);
        }
        p.restore();
    }

    /// The window contents in local coordinates (0,0)-(w,h).
    fn s_window(&mut self, p: &mut Painter, w: f32, h: f32) {
        let (_, narrow) = self.s_geom();
        let full = Rect::new(0.0, 0.0, w, h);
        self.settings.clip = full;
        p.clip_to(full);
        p.rect_border(full, 16.0, SIDE(), 1.0, LINE());
        self.s_hit(full, 8, 0);
        let nav_w = if narrow { 0.0 } else { 220.0 };
        if !narrow {
            self.s_nav(p, Rect::new(0.0, 0.0, nav_w, h));
        }
        self.s_body(p, Rect::new(nav_w, 0.0, w - nav_w, h));
        // the 1px window border on top of everything (nav tint and body would cover it)
        p.rect_border(full, 16.0, [0.0; 4], 1.0, LINE());
    }

    // ------------------------------------------------------------ nav (SET-02)
    fn s_nav(&mut self, p: &mut Painter, r: Rect) {
        p.rect(Rect::new(r.x + 1.0, r.y + 1.0, r.w - 1.0, r.h - 2.0), 15.0, alpha(FG(), 0.02));
        p.rect(Rect::new(r.r() - 1.0, r.y + 1.0, 1.0, r.h - 2.0), 0.0, LINE());
        let x = r.x + 10.0;
        let w = r.w - 20.0;
        let mut y = r.y + 14.0;
        // search field (looks only)
        let sr = Rect::new(x, y, w, 32.0);
        p.rect(sr, 9.0, H6());
        icon(p, "search", sr.x + 10.0, sr.cy() - 7.0, 14.0, MUTE());
        p.text_mid(sr.x + 32.0, sr.cy(), "Search Settings", &S_SEARCH, MUTE(), Align::Left);
        self.s_hit(sr, 9, 0);
        y += 32.0 + 10.0 + 2.0;
        for (i, pg) in PAGES.iter().enumerate() {
            let br = Rect::new(x, y, w, 36.0);
            let on = self.settings.page == i;
            if on {
                p.rect(br, 9.0, H11());
            } else if self.s_hov(1, i as u16) {
                p.rect(br, 9.0, H6());
            }
            // 24px gradient tile with a white glyph and an inner top highlight
            let tr = Rect::new(br.x + 8.0, br.cy() - 12.0, 24.0, 24.0);
            p.shadow(tr, 7.0, 1.0, 2.0, [0.0, 0.0, 0.0, 0.25]);
            p.rect_grad(tr, 7.0, hex(pg.3), hex(pg.4), [0.0, 1.0]);
            p.rect_grad(Rect::new(tr.x, tr.y, tr.w, 4.0), 7.0, [1.0, 1.0, 1.0, 0.25], [1.0, 1.0, 1.0, 0.0], [0.0, 1.0]);
            let white = [1.0, 1.0, 1.0, 1.0];
            icon(p, pg.2, tr.x + 5.0, tr.y + 5.0, 14.0, white);
            icon(p, pg.2, tr.x + 5.3, tr.y + 5.0, 14.0, alpha(white, 0.5));
            p.text_mid(tr.r() + 10.0, br.cy(), pg.1, &S_NAV, FG(), Align::Left);
            self.s_hit(br, 1, i as u16);
            y += 36.0 + 2.0;
            if GAP_AFTER.contains(&i) {
                y += 10.0 + 2.0;
            }
        }
    }

    // ------------------------------------------------------------ body (SET-03)
    fn s_groups(&self) -> Vec<Group> {
        let pr = &self.prefs;
        let mac = self.mac;
        let mut out = Vec::new();
        match PAGES[self.settings.page].0 {
            "general" => {
                let mut g = grp("App Icon");
                g.boxes.push(vec![Item::AppIcons, row("Show app icon", "", seg("dock", &[("both", "Dock and menu bar"), ("dock", "Dock only")]))]);
                out.push(g);
                let mut g = grp("Launch");
                g.boxes.push(vec![
                    row("Show window on launch", "", Ctl::Tog(TOG_LAUNCH)),
                    row("Open to", "The view the app starts on", seg("startView", &[("panes", "Panes"), ("board", "Agents")])),
                ]);
                out.push(g);
            }
            "machines" => {
                let mut g = grp("Machines");
                g.act.push((BTN_ADDM, "Add machine…", Some("plus")));
                for (mi, m) in self.world.machs.iter().enumerate() {
                    g.boxes.push(vec![
                        Item::Row {
                            title: m.name.into(),
                            desc: format!("{} · {}", m.sub, rtt(m.name)),
                            mono: String::new(),
                            icon: Some(MICONS[(m.icon as usize).min(7)].0),
                            ctl: seg(&format!("perm_{}", m.name), &[("off", "No access"), ("approve", "Approve each"), ("allowed", "Allowed")]),
                        },
                        row("Icon", "Shown in the machine bar, section headers and cards", Ctl::Icons(mi)),
                    ]);
                }
                out.push(g);
            }
            "interface" => {
                let mut g = grp("Appearance");
                g.boxes.push(vec![
                    row("Appearance", "System follows your Mac", seg("appearance", &[("system", "System"), ("light", "Light"), ("dark", "Dark")])),
                    row("Pane material", "Classic is solid. Glass lets the theme background show through", seg("material", &[("glass", "Glass"), ("classic", "Classic")])),
                    row("Inactive panes", "How much other panes fade", seg("inactive", &[(".5", "Strong"), (".7", "Light"), ("1", "None")])),
                    row(
                        "Machine bar",
                        if mac { "Switch machines from it. ⌃1 to ⌃9 also work" } else { "Switch machines from it. Alt+1 to Alt+9 also work" },
                        seg("mbar", &[("left", "Left"), ("top", "Top"), ("bottom", "Bottom"), ("right", "Right"), ("off", "Off")]),
                    ),
                ]);
                out.push(g);
                let mut g = grp("Motion");
                g.boxes.push(vec![
                    row("Animation style", "Off when Reduce Motion is on", seg("motion", &[("natural", "Natural"), ("snappy", "Snappy"), ("off", "Off")])),
                    row("Focus highlight", "How the active edge moves", seg("focus", &[("glide", "Glide"), ("draw", "Draw"), ("fade", "Fade"), ("instant", "Instant")])),
                    row("Slow motion", "5× slower, for inspecting", seg("slow", &[("false", "Off"), ("true", "On")])),
                ]);
                out.push(g);
            }
            "themes" => {
                let dark_active = self.is_dark();
                for dark in [false, true] {
                    let n = themes().iter().filter(|t| t.dark == dark).count();
                    let mut g = grp(if dark { "Dark Mode" } else { "Light Mode" });
                    if dark == dark_active {
                        g.small = "— Active".into();
                    }
                    g.act_text = format!("{} themes", n);
                    g.boxes.push(vec![
                        Item::Themes(dark),
                        row("Use extended theme palette", "Off uses a standard set of extended colours", Ctl::Tog(if dark { TOG_EXT_DARK } else { TOG_EXT_LIGHT })),
                    ]);
                    out.push(g);
                }
                let mut g = grp("Import Theme");
                g.boxes.push(vec![row("Import a Ghostty or iTerm theme file", "Saved to ~/.config/turing/themes", Ctl::Btn(BTN_IMPORT, "Import"))]);
                out.push(g);
            }
            "terminal" => {
                let mut g = grp("Terminal");
                g.boxes.push(vec![
                    row("Font", "JetBrains Mono 12.5", Ctl::Btn(BTN_FONT, "Change…")),
                    row("Cursor", "Block, no blink (from your Ghostty config)", seg("cursorStyle", &[("block", "Block"), ("bar", "Bar")])),
                    row(
                        "Cursor animation",
                        "The cursor glides to where you type, like Rex and Zed. Trail stretches it as it moves",
                        seg("tcursor", &[("off", "Off"), ("smooth", "Smooth"), ("trail", "Smooth + trail")]),
                    ),
                    row("Renderer", "libghostty-vt with our GPU renderer", Ctl::Note("vt 1.0.2")),
                ]);
                out.push(g);
            }
            "shortcuts" => {
                let mut g = grp("Shortcuts");
                g.boxes.push(vec![Item::Keys]);
                out.push(g);
            }
            "agents" => {
                let mut g = grp("Agents");
                let opts: Vec<(&'static str, &str)> = AGENTS.iter().map(|a| (a.0, a.1)).collect();
                g.boxes.push(vec![row(
                    "Default agent",
                    if mac { "⌃⌘C opens it beside the focused pane, pointed at the loop" } else { "Ctrl+Alt+C opens it beside the focused pane, pointed at the loop" },
                    seg("agent", &opts),
                )]);
                out.push(g);
                let mut g = grp("Agent CLIs");
                g.small = "— each gets the Turing skill and tools".into();
                let mut b: Vec<Item> = AGENTS
                    .iter()
                    .enumerate()
                    .map(|(i, a)| Item::Row { title: a.1.into(), desc: format!(" · {}", a.3), mono: a.2.into(), icon: None, ctl: Ctl::Tog(TOG_AGENT0 + i as u16) })
                    .collect();
                b.push(row("Agents may arrange panes", "They call the same actions you do", seg("agentsView", &[("on", "Allowed"), ("ask", "Ask"), ("off", "Off")])));
                g.boxes.push(b);
                out.push(g);
            }
            "notifications" => {
                let mut g = grp("Notifications");
                g.boxes.push(vec![
                    row("Phone", "Paired over your ntfy server", Ctl::Btn(BTN_TEST, "Send test")),
                    row("Notify me for", "", seg("notify", &[("needs", "Needs you"), ("all", "Everything")])),
                ]);
                out.push(g);
            }
            _ => {
                let mut g = grp("Config file");
                g.small = "— ~/.config/turing/init.lua".into();
                g.act.push((BTN_LUA_EDIT, "Open in editor", None));
                g.act.push((BTN_LUA_COPY, "Copy", None));
                g.lua = true;
                out.push(g);
            }
        }
        let _ = pr;
        out
    }

    fn s_body(&mut self, p: &mut Painter, r: Rect) {
        let o = self.settings.off;
        self.settings.body = r.translate(o[0], o[1]);
        let head_h = 56.0;
        let view = Rect::new(r.x, r.y + head_h, r.w, r.h - head_h);
        self.settings.view_h = view.h;
        let max = (self.settings.content_h - view.h).max(0.0);
        self.settings.scroll = self.settings.scroll.clamp(0.0, max);
        let x = r.x + 26.0;
        let w = r.w - 52.0;
        // header (sticky): drawn outside the scrolled clip, so nothing bleeds into it
        p.text_mid(x, r.y + head_h * 0.5, PAGES[self.settings.page].1, &S_HEAD, FG(), Align::Left);
        p.save();
        let saved = self.settings.clip;
        self.s_clip(p, Rect::new(view.x, view.y, view.w, view.h - 1.0));
        let y0 = view.y - self.settings.scroll;
        let mut y = y0;
        let groups = self.s_groups();
        for g in &groups {
            y = self.s_group(p, g, x, y, w);
        }
        y += 26.0;
        self.settings.content_h = y - y0;
        self.settings.center = false;
        // a thin scroll indicator when the page overflows
        let max = (self.settings.content_h - view.h).max(0.0);
        if max > 1.0 {
            let th = (view.h * view.h / self.settings.content_h).max(28.0);
            let ty = view.y + 2.0 + (view.h - 4.0 - th) * (self.settings.scroll / max);
            p.rect(Rect::new(r.r() - 7.0, ty, 4.0, th), 2.0, alpha(FG(), 0.18));
        }
        self.settings.clip = saved;
        p.restore();
    }

    fn s_group(&mut self, p: &mut Painter, g: &Group, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y + 18.0;
        // h3 title, small note, actions on the right
        let has_btn = !g.act.is_empty();
        let hh = if has_btn { 26.0 } else { 21.0 };
        let cy = y + hh * 0.5;
        let tw = p.text_mid(x, cy, &g.title, &S_H3, FG(), Align::Left)[0];
        if !g.small.is_empty() {
            p.text_mid(x + tw + 8.0, cy + 0.5, &g.small, &S_SMALL, MUTE(), Align::Left);
        }
        let mut rx = x + w;
        if !g.act_text.is_empty() {
            p.text_mid(rx, cy, &g.act_text, &S_ACT, MUTE(), Align::Right);
        }
        for (id, label, ic) in g.act.iter().rev() {
            let bw = self.s_btn_w(p, label, ic.is_some());
            rx -= bw;
            self.s_btn(p, Rect::new(rx, cy - 13.0, bw, 26.0), *id, label, *ic);
            rx -= 5.0;
        }
        y += hh + 10.0;
        if g.lua {
            return self.s_lua(p, x, y, w);
        }
        for (bi, items) in g.boxes.iter().enumerate() {
            if bi > 0 {
                y += 10.0;
            }
            let ix = x + 17.0;
            let iw = w - 34.0;
            // measure, then draw the box under the items
            let mut hs = Vec::with_capacity(items.len());
            for it in items {
                hs.push(self.s_item(p, it, ix, 0.0, iw, true));
            }
            let bh: f32 = hs.iter().sum::<f32>() + 8.0 + 2.0;
            let visible = y + bh >= self.settings.clip.y && y <= self.settings.clip.b();
            if visible {
                p.rect_border(Rect::new(x, y, w, bh), 14.0, H4(), 1.0, LINE());
            }
            let mut iy = y + 5.0;
            for (i, it) in items.iter().enumerate() {
                let h = hs[i];
                if visible && iy + h >= self.settings.clip.y && iy <= self.settings.clip.b() {
                    if i > 0 && matches!(it, Item::Row { .. }) {
                        p.rect(Rect::new(ix, iy, iw, 1.0), 0.0, LINE());
                    }
                    self.s_item(p, it, ix, iy, iw, false);
                }
                iy += h;
            }
            y += bh;
        }
        y
    }

    /// Measure (dry) or draw one box item at (x, y), inner width w. Returns its height.
    fn s_item(&mut self, p: &mut Painter, it: &Item, x: f32, y: f32, w: f32, dry: bool) -> f32 {
        match it {
            Item::Row { title, desc, mono, icon: ic, ctl } => self.s_row(p, title, desc, mono, *ic, ctl, x, y, w, dry),
            Item::AppIcons => self.s_app_icons(p, x, y, w, dry),
            Item::Themes(dark) => {
                if !dry {
                    self.s_themes(p, *dark, x - 16.0, y, w + 32.0);
                }
                SCROLLER_H
            }
            Item::Keys => self.s_keys(p, x, y, w, dry),
        }
    }

    // ------------------------------------------------------------ rows
    fn s_ctl_size(&mut self, p: &mut Painter, ctl: &Ctl, maxw: f32) -> [f32; 2] {
        match ctl {
            Ctl::Seg(_, opts) => {
                let labels: Vec<&str> = opts.iter().map(|o| o.1.as_str()).collect();
                let (_, w, h) = seg_layout(p, &labels, maxw);
                [w, h]
            }
            Ctl::Tog(_) => [38.0, 22.0],
            Ctl::Btn(_, l) => [self.s_btn_w(p, l, false), 26.0],
            Ctl::Note(s) => p.measure(s, &S_D),
            Ctl::Icons(_) => {
                let per = (((maxw + 5.0) / 37.0).floor() as usize).clamp(1, 8);
                let rows = (8 + per - 1) / per;
                [per as f32 * 37.0 - 5.0, rows as f32 * 37.0 - 5.0]
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn s_row(&mut self, p: &mut Painter, title: &str, desc: &str, mono: &str, ic: Option<&str>, ctl: &Ctl, x: f32, y: f32, w: f32, dry: bool) -> f32 {
        let tmin = (w * 0.3).min(170.0);
        let maxc = (w - 16.0 - tmin).max(60.0);
        let cs = self.s_ctl_size(p, ctl, maxc);
        let tw = (w - cs[0] - 16.0).max(40.0);
        let title_w = if ic.is_some() { tw - 26.0 } else { tw };
        let th = p.measure_box(title_w.max(10.0), 2, title, &S_B)[1].max(18.0);
        let dh = if desc.is_empty() && mono.is_empty() {
            0.0
        } else if !mono.is_empty() {
            17.0
        } else {
            p.measure_box(tw, 4, desc, &S_D)[1]
        };
        let text_h = th + dh;
        let inner = text_h.max(cs[1]);
        let h = inner + 24.0;
        if dry {
            return h;
        }
        // text column
        let ty = y + 12.0 + (inner - text_h) * 0.5;
        let mut tx = x;
        if let Some(n) = ic {
            icon(p, n, x, ty + (th - 18.0) * 0.5, 18.0, FG());
            tx += 26.0;
        }
        p.text_box(tx, ty, title_w.max(10.0), 2, title, &S_B, FG());
        if !mono.is_empty() {
            let mw = p.text(x, ty + th, mono, &S_DM, MUTE(), Align::Left)[0];
            p.text_box(x + mw, ty + th, (tw - mw).max(10.0), 1, desc, &S_D, MUTE());
        } else if !desc.is_empty() {
            p.text_box(x, ty + th, tw, 4, desc, &S_D, MUTE());
        }
        // control, right-aligned and centred
        let cx = x + w - cs[0];
        let cy = y + 12.0 + (inner - cs[1]) * 0.5;
        match ctl {
            Ctl::Seg(key, opts) => self.s_seg(p, key, opts, cx, cy, maxc),
            Ctl::Tog(id) => self.s_toggle(p, *id, cx, cy),
            Ctl::Btn(id, l) => self.s_btn(p, Rect::new(cx, cy, cs[0], 26.0), *id, l, None),
            Ctl::Note(s) => {
                p.text(cx, cy, s, &S_D, MUTE(), Align::Left);
            }
            Ctl::Icons(m) => self.s_icon_grid(p, *m, x + w, cy, maxc),
        }
        h
    }

    /// SET-04 segmented control; writes `prefs[key]` on press.
    fn s_seg(&mut self, p: &mut Painter, key: &str, opts: &[(&'static str, String)], x: f32, y: f32, maxw: f32) {
        let labels: Vec<&str> = opts.iter().map(|o| o.1.as_str()).collect();
        let (rs, w, h) = seg_layout(p, &labels, maxw);
        let si = self.settings.segs.len() as u16;
        self.settings.segs.push((key.to_string(), opts.iter().map(|o| o.0).collect()));
        let mut cur = self.prefs.get(key).to_string();
        if key == "agentsView" && cur == "allowed" {
            cur = "on".into();
        }
        p.rect(Rect::new(x, y, w, h), 8.0, H8());
        for (i, r) in rs.iter().enumerate() {
            let b = r.translate(x, y);
            let on = opts[i].0 == cur;
            let hov = self.s_hov(2, si * 16 + i as u16);
            if on {
                p.shadow(b, 6.0, 1.0, 2.0, [0.0, 0.0, 0.0, 0.15]);
                p.rect_border(b, 6.0, PANE(), 1.0, LINE());
            } else if hov {
                p.rect(b, 6.0, H6());
            }
            p.text_mid(b.cx(), b.cy(), &opts[i].1, &S_SEG, if on || hov { FG() } else { MUTE() }, Align::Center);
            self.s_hit(b, 2, si * 16 + i as u16);
        }
    }

    /// SET-05 toggle: 38x22, h11 off, ok on, 18px white knob moving 16px.
    fn s_toggle(&mut self, p: &mut Painter, id: u16, x: f32, y: f32) {
        let now = self.now;
        let t = *self.settings.tog(id);
        let kb = t.get(now).clamp(-0.2, 1.2);
        let kc = if t.to > t.from { t.progress(now) } else { 1.0 - t.progress(now) };
        let kc = if t.dur > 0.0 { kc } else { t.to };
        let r = Rect::new(x, y, 38.0, 22.0);
        p.rect(r, 11.0, mix(H11(), OK(), kc.clamp(0.0, 1.0)));
        let kx = r.x + 2.0 + 9.0 + 16.0 * kb;
        p.shadow(Rect::new(kx - 9.0, r.y + 2.0, 18.0, 18.0), 9.0, 1.0, 3.0, [0.0, 0.0, 0.0, 0.3]);
        p.circle(kx, r.cy(), 9.0, [1.0, 1.0, 1.0, 1.0]);
        self.s_hit(r, 3, id);
    }

    fn s_btn_w(&mut self, p: &mut Painter, label: &str, icon: bool) -> f32 {
        p.measure(label, &S_BTN)[0] + 20.0 + if icon { 20.0 } else { 0.0 }
    }
    /// `.btn`: 26px, radius 7, line border, transparent; hover h8.
    fn s_btn(&mut self, p: &mut Painter, r: Rect, id: u16, label: &str, ic: Option<&str>) {
        let hov = self.s_hov(7, id);
        p.rect_border(r, 7.0, if hov { H8() } else { [0.0; 4] }, 1.0, LINE());
        let mut tx = r.x + 10.0;
        if let Some(n) = ic {
            icon(p, n, tx, r.cy() - 7.0, 14.0, FG());
            tx += 20.0;
        }
        p.text_mid(tx, r.cy(), label, &S_BTN, FG(), Align::Left);
        self.s_hit(r, 7, id);
    }

    /// SET-08 icon grid: eight 32px buttons, right-aligned at `right`, wrapping.
    fn s_icon_grid(&mut self, p: &mut Painter, m: usize, right: f32, y: f32, maxw: f32) {
        let per = (((maxw + 5.0) / 37.0).floor() as usize).clamp(1, 8);
        let cur = self.world.machs[m].icon as usize;
        for (i, (name, _)) in MICONS.iter().enumerate() {
            let row = i / per;
            let col = i % per;
            let in_row = (8 - row * per).min(per);
            let x0 = right - (in_row as f32 * 37.0 - 5.0);
            let b = Rect::new(x0 + col as f32 * 37.0, y + row as f32 * 37.0, 32.0, 32.0);
            let on = cur == i;
            let id = (m * 8 + i) as u16;
            let hov = self.s_hov(5, id);
            if on {
                p.rect_border(b, 9.0, H11(), 1.5, FG());
            } else {
                p.rect_border(b, 9.0, if hov { H6() } else { [0.0; 4] }, 1.0, LINE());
            }
            icon(p, name, b.x + 8.0, b.y + 8.0, 16.0, if on || hov { FG() } else { MUTE() });
            self.s_hit(b, 5, id);
        }
    }

    // ------------------------------------------------------------ General › App Icon (SET-06)
    fn s_app_icons(&mut self, p: &mut Painter, x: f32, y: f32, w: f32, dry: bool) -> f32 {
        let g1w = 3.0 * 64.0 + 2.0 * 10.0 + 24.0;
        let g2w = 3.0 * 88.0 + 2.0 * 10.0;
        let gh = 17.0 + 8.0 + 84.0 + 8.0 + 17.0;
        let wrap = g1w + 18.0 + g2w > w;
        let h = 8.0 + if wrap { gh * 2.0 + 18.0 } else { gh } + 12.0;
        if dry {
            return h;
        }
        let style = self.prefs.get("iconStyle").to_string();
        let y0 = y + 8.0;
        // Dynamic
        p.text(x, y0, "Dynamic", &S_H4, MUTE(), Align::Left);
        let r = Rect::new(x, y0 + 25.0, g1w, 84.0);
        self.s_iset(p, r, style == "dynamic", 0);
        for (i, k) in ["light", "dark", "tinted"].iter().enumerate() {
            let ix = r.x + 12.0 + i as f32 * 74.0;
            p.shadow(Rect::new(ix + 2.0, r.y + 12.0, 60.0, 60.0), 14.0, 6.0, 10.0, [0.0, 0.0, 0.0, 0.3]);
            app_icon(p, ix, r.y + 10.0, 64.0, k);
        }
        let ly = r.b() + 8.0;
        let a = p.measure("Converge", &S_TC)[0];
        let b = p.measure(" · Default", &S_LBL)[0];
        let lx = r.cx() - (a + b) * 0.5;
        p.text(lx, ly, "Converge", &S_TC, FG(), Align::Left);
        p.text(lx + a, ly, " · Default", &S_LBL, MUTE(), Align::Left);
        // Alternates
        let (ax, ay) = if wrap { (x, y0 + gh + 18.0) } else { (x + g1w + 18.0, y0) };
        p.text(ax, ay, "Alternates", &S_H4, MUTE(), Align::Left);
        for (i, k) in ["aurora", "ember", "paper"].iter().enumerate() {
            let r = Rect::new(ax + i as f32 * 98.0, ay + 25.0, 88.0, 84.0);
            self.s_iset(p, r, style == *k, i as u16 + 1);
            p.shadow(Rect::new(r.x + 14.0, r.y + 12.0, 60.0, 60.0), 14.0, 6.0, 10.0, [0.0, 0.0, 0.0, 0.3]);
            app_icon(p, r.x + 12.0, r.y + 10.0, 64.0, k);
            let mut name = k.to_string();
            name[..1].make_ascii_uppercase();
            p.text(r.cx(), r.b() + 8.0, &name, &S_LBL, MUTE(), Align::Center);
        }
        h
    }
    fn s_iset(&mut self, p: &mut Painter, r: Rect, on: bool, id: u16) {
        if on {
            p.rect_border(r.inset(-4.0), 20.0, [0.0; 4], 2.0, FG());
        }
        let a = ANSI();
        p.rect_grad(r, 16.0, mix(SIDE(), a[4], 0.35), mix(SIDE(), a[5], 0.30), [0.5, 0.5]);
        p.rect_border(r, 16.0, [0.0; 4], 1.0, LINE());
        self.s_hit(r, 6, id);
    }

    // ------------------------------------------------------------ Themes (SET-11, SET-12)
    fn s_themes(&mut self, p: &mut Painter, dark: bool, x: f32, y: f32, w: f32) {
        let slot = if dark { "darkTheme" } else { "lightTheme" };
        let si = dark as usize;
        let sel = self.prefs.get(slot).to_string();
        let list: Vec<(usize, &'static Ghostty)> = themes().iter().enumerate().filter(|(_, t)| t.dark == dark).collect();
        let content = 32.0 + list.len() as f32 * (CARD_W + CARD_GAP) - CARD_GAP;
        let maxs = (content - w).max(0.0);
        self.settings.tmax[si] = maxs;
        if self.settings.center {
            if let Some(k) = list.iter().position(|(_, t)| t.name == sel) {
                let cx = 16.0 + k as f32 * (CARD_W + CARD_GAP) + CARD_W * 0.5;
                self.settings.tscroll[si] = cx - w * 0.5;
            }
        }
        self.settings.tscroll[si] = self.settings.tscroll[si].clamp(0.0, maxs);
        let sr = Rect::new(x, y, w, SCROLLER_H);
        let o = self.settings.off;
        self.settings.trect[si] = sr.intersect(&self.settings.clip).translate(o[0], o[1]);
        p.save();
        let saved = self.settings.clip;
        self.s_clip(p, sr);
        let sx = x + 16.0 - self.settings.tscroll[si];
        for (k, (ti, t)) in list.iter().enumerate() {
            let cx = sx + k as f32 * (CARD_W + CARD_GAP);
            if cx + CARD_W + 6.0 < x || cx - 6.0 > x + w {
                continue;
            }
            let id = (si * 1000 + ti) as u16;
            let hov = self.s_hov(4, id);
            let hr = s_theme_card(p, cx, y + 12.0, t, t.name == sel, hov);
            self.s_hit(hr, 4, id);
        }
        self.settings.clip = saved;
        p.restore();
        // edge fade mask (16px) in the box colour. At rest it goes on layer 6 so it covers the
        // names too (text in one layer draws after its shapes).
        let boxc = mix(SIDE(), FG(), 0.04);
        p.save();
        if !self.settings.sprite {
            p.layer(6);
        }
        let ty = y + 2.0;
        let th = SCROLLER_H - 2.0;
        if self.settings.tscroll[si] > 0.5 {
            p.rect_grad(Rect::new(x, ty, 16.0, th), 0.0, boxc, alpha(boxc, 0.0), [1.0, 0.0]);
        }
        if self.settings.tscroll[si] < maxs - 0.5 {
            p.rect_grad(Rect::new(x + w - 16.0, ty, 16.0, th), 0.0, alpha(boxc, 0.0), boxc, [1.0, 0.0]);
        }
        p.restore();
    }

    // ------------------------------------------------------------ Shortcuts (SET-14)
    fn s_keys(&mut self, p: &mut Painter, x: f32, y: f32, w: f32, dry: bool) -> f32 {
        let rh = 35.0;
        let h = KEYS.len() as f32 * rh + 4.0;
        if dry {
            return h;
        }
        let name_w = KEYS.iter().map(|k| p.measure(k.0, &S_KEY)[0]).fold(0.0, f32::max);
        let api_x = x + (name_w + 24.0).max(w * 0.36);
        let mut ry = y + 2.0;
        for (i, k) in KEYS.iter().enumerate() {
            if i > 0 {
                p.rect(Rect::new(x, ry, w, 1.0), 0.0, LINE());
            }
            let cy = ry + rh * 0.5;
            p.text_mid(x, cy, k.0, &S_KEY, FG(), Align::Left);
            p.text_mid(api_x, cy, k.1, &S_KAPI, MUTE(), Align::Left);
            p.text_mid(x + w, cy, if self.mac { k.2 } else { k.3 }, &S_KK, MUTE(), Align::Right);
            ry += rh;
        }
        h
    }

    // ------------------------------------------------------------ init.lua (SET-17)
    /// The config file, generated live from the current settings and machines (`luaText`).
    pub fn lua_text(&self) -> String {
        let s = &self.prefs;
        let or = |k: &str, d: &str| -> String {
            let v = s.get(k);
            if v.is_empty() { d.to_string() } else { v.to_string() }
        };
        let machines: Vec<String> = self
            .world
            .machs
            .iter()
            .map(|m| format!("turing.machine({}, {{ icon = {}, {} }})", q(m.name), q(MICONS[(m.icon as usize).min(7)].0), mlua(m.name)))
            .collect();
        format!(
            r#"-- ~/.config/turing/init.lua
-- Turing reloads this file on save. The app, `turing config set` and agents all edit it.
local turing = require("turing")

turing.setup({{
  appearance = {},
  theme = {{ dark = {}, light = {} }},
  material = {},
  motion = {{ style = {}, focus = {} }},
  inactive_panes = {},
  machine_bar = {},
  terminal = {{ cursor_animation = {}, font = "JetBrains Mono", size = 12.5 }},
  agents = {{ default = {} }},
}})

-- Machines Turing may launch jobs on.
{}

-- Any palette action can be bound to a key.
turing.keymap({{
  ["ctrl+cmd+c"] = "agent.open",
  ["cmd+n"] = "pane.new",
  ["ctrl+1"] = {{ "machine.focus", "all" }},
}})

-- The panes a machine section starts with.
turing.layout("default", turing.col({{ "health", "btop" }}))

-- Hooks run on events, like a needs-you gate.
turing.on("gate.opened", function(ev)
  turing.notify("Needs you: " .. ev.question)
end)"#,
            q(s.get("appearance")),
            q(s.get("darkTheme")),
            q(s.get("lightTheme")),
            q(s.get("material")),
            q(s.get("motion")),
            q(s.get("focus")),
            s.get("inactive"),
            q(&or("mbar", "left")),
            q(s.get("tcursor")),
            q(&or("agent", "claude")),
            machines.join("\n"),
        )
    }

    fn s_lua(&mut self, p: &mut Painter, x: f32, y: f32, w: f32) -> f32 {
        let note = "Settings here, turing config set and agents all edit this one file. Turing reloads it on save, and a bad edit is refused with the line number, so the last good config stays live.";
        let nh = p.text_box(x, y, w, 5, note, &S_NOTE, MUTE())[1];
        let y = y + nh + 12.0;
        let text = self.lua_text();
        let lines: Vec<&str> = text.lines().collect();
        let lh = S_LUA.line_h;
        let h = lines.len() as f32 * lh + 28.0 + 2.0;
        let r = Rect::new(x, y, w, h);
        p.rect_border(r, 12.0, PANE(), 1.0, LINE());
        let cw = p.measure("0000000000", &S_LUA)[0] / 10.0;
        p.save();
        let saved = self.settings.clip;
        self.s_clip(p, r.inset(1.0));
        let a = *ANSI();
        let mut ly = y + 15.0;
        for l in &lines {
            if ly + lh >= self.settings.clip.y && ly <= self.settings.clip.b() {
                for (col, s, kind) in lua_tokens(l) {
                    let c = match kind {
                        1 => MUTE(),
                        2 => a[2],
                        3 => a[5],
                        4 => a[4],
                        5 => a[3],
                        _ => FG(),
                    };
                    p.text(x + 17.0 + col as f32 * cw, ly, &s, &S_LUA, c, Align::Left);
                }
            }
            ly += lh;
        }
        self.settings.clip = saved;
        p.restore();
        y + h
    }

    // ------------------------------------------------------------ input
    /// Pointer down while the sheet is open. Returns true when consumed.
    pub fn settings_down(&mut self, h: Option<Hit>, _pos: [f32; 2]) -> bool {
        if !self.settings.open {
            return false;
        }
        self.needs_redraw = true;
        let Some(Hit::Ui(1, a, b)) = h else {
            // anything that is not the sheet is outside the window
            self.close_settings();
            return true;
        };
        match a {
            0 => self.close_settings(),
            1 => self.settings.set_page(b as usize),
            2 => {
                let (si, oi) = ((b / 16) as usize, (b % 16) as usize);
                if let Some((key, vals)) = self.settings.segs.get(si).cloned() {
                    if let Some(v) = vals.get(oi) {
                        self.set_pref(&key, v);
                    }
                }
            }
            3 => {
                let now = self.now;
                let t = self.settings.tog(b);
                let to = if t.to > 0.5 { 0.0 } else { 1.0 };
                t.set(to, now, dur::FAST);
            }
            4 => {
                let dark = b >= 1000;
                let ti = (b % 1000) as usize;
                if let Some(t) = themes().get(ti) {
                    self.prefs.set(if dark { "darkTheme" } else { "lightTheme" }, t.name);
                    self.set_pref("appearance", if dark { "dark" } else { "light" });
                }
            }
            5 => {
                let (m, ic) = ((b / 8) as usize, (b % 8) as u8);
                if m < self.world.machs.len() {
                    self.set_machine_icon(m, ic);
                }
            }
            6 => {
                let k = ["dynamic", "aurora", "ember", "paper"][(b as usize).min(3)];
                if k != "dynamic" {
                    self.prefs.set("icon", k);
                }
                self.set_pref("iconStyle", k);
            }
            7 => match b {
                BTN_ADDM => {
                    self.close_settings();
                    self.add_machine_flow();
                }
                BTN_LUA_EDIT => self.notice("Would open init.lua in $EDITOR · client.config.open", false, 3.2),
                BTN_LUA_COPY => self.notice("Copied init.lua", false, 3.2),
                _ => {}
            },
            _ => {}
        }
        true
    }
    pub fn settings_key(&mut self, key: K, _cmd: bool, _shift: bool) -> bool {
        if !self.settings.open {
            return false;
        }
        if key == K::Escape {
            self.close_settings();
        }
        true
    }
    /// Headless screenshot hook: `--shot settings-<page>` names (general, machines, interface,
    /// themes, terminal, shortcuts, agents, notifications, lua/config; `-light` / `-dark` force
    /// the appearance, `-scrolled` scrolls the body). phase 0 at t=0, phase 1 at t=0.5; the
    /// frame is captured at t=1.2.
    pub fn settings_shot(&mut self, view: &str, phase: u8) {
        if !view.starts_with("settings") {
            return;
        }
        let rest = view.trim_start_matches("settings").trim_start_matches('-');
        if phase == 0 {
            let mut page = rest.split('-').next().unwrap_or("");
            if page == "lua" {
                page = "config";
            }
            if let Some(i) = PAGES.iter().position(|p| p.0 == page) {
                self.settings.set_page(i);
            }
            for (suffix, v) in [("-light", "light"), ("-dark", "dark")] {
                if view.ends_with(suffix) {
                    self.prefs.set("appearance", v);
                    self.apply_all(false);
                }
            }
            self.open_settings();
        }
        if phase == 1 && view.ends_with("-scrolled") {
            self.settings.scroll = 1e4;
        }
    }
    pub fn settings_wheel(&mut self, pos: [f32; 2], dy: f32) -> bool {
        if !self.settings.open {
            return false;
        }
        self.needs_redraw = true;
        let d = -dy * 40.0;
        // over a theme scroller: scroll it sideways until it reaches an end
        for i in 0..2 {
            if PAGES[self.settings.page].0 == "themes" && self.settings.trect[i].contains(pos) {
                let old = self.settings.tscroll[i];
                let new = (old + d).clamp(0.0, self.settings.tmax[i]);
                if (new - old).abs() > 0.01 {
                    self.settings.tscroll[i] = new;
                    return true;
                }
            }
        }
        if self.settings.body.contains(pos) {
            let max = (self.settings.content_h - self.settings.view_h).max(0.0);
            self.settings.scroll = (self.settings.scroll + d).clamp(0.0, max);
        }
        true
    }
}

/// Theme card (SET-12), the mockup's `.tc`: 176x100 card in the theme's colours, name below.
/// Returns the hit rect (card + name).
fn s_theme_card(p: &mut Painter, x: f32, y: f32, t: &Ghostty, on: bool, hover: bool) -> Rect {
    let lift = if hover { -2.0 } else { 0.0 };
    let r = Rect::new(x, y + lift, CARD_W, 100.0);
    if on {
        p.rect_border(r.inset(-4.0), 18.0, [0.0; 4], 2.0, FG());
    }
    p.rect_border(r, 14.0, t.bg, 1.0, [0.5, 0.5, 0.5, 0.25]);
    // row 1: Aa … ~/ tag, cursor block (right-aligned)
    let r1y = r.y + 12.0;
    let r1h = 28.0;
    p.text_mid(r.x + 14.0, r1y + r1h * 0.5, "Aa", &S_AA, t.fg, Align::Left);
    let cb = Rect::new(r.r() - 14.0 - 11.0, r1y + (r1h - 24.0) * 0.5, 11.0, 24.0);
    p.rect(cb, 3.0, t.cursor);
    let tlw = p.measure("~/", &S_TL)[0] + 14.0;
    let tag = Rect::new(cb.x - 9.0 - tlw, r1y + (r1h - 27.0) * 0.5, tlw, 27.0);
    p.rect(tag, 7.0, mix(t.bg, t.ansi[4], 0.22));
    p.text_mid(tag.cx(), tag.cy(), "~/", &S_TL, t.ansi[4], Align::Center);
    // eight overlapping 17px dots with a 1.5px bg ring
    for i in 0..8 {
        let c = if i == 0 { mix(t.bg, t.fg, 0.18) } else { t.ansi[i] };
        let cx = r.x + 14.0 + 8.5 + i as f32 * 13.0;
        let cy = r.b() - 12.0 - 8.5;
        p.circle(cx, cy, 10.0, t.bg);
        p.circle(cx, cy, 8.5, c);
    }
    let st = if on { &S_TC } else { &S_LBL };
    let name_w = p.measure(t.name, st)[0].min(CARD_W);
    p.text_box(x + (CARD_W - name_w) * 0.5, y + 108.0, CARD_W, 1, t.name, st, if on { FG() } else { MUTE() });
    Rect::new(x - 4.0, y - 4.0, CARD_W + 8.0, 133.0)
}

/// Split one init.lua line into coloured runs (luaHTML): (column, text, kind) with kind
/// 0 plain, 1 comment (mute), 2 string (a2), 3 keyword (a5), 4 `turing` (a4), 5 number (a3).
fn lua_tokens(line: &str) -> Vec<(usize, String, u8)> {
    let c: Vec<char> = line.chars().collect();
    let n = c.len();
    let word = |ch: char| ch.is_alphanumeric() || ch == '_';
    let mut out: Vec<(usize, String, u8)> = Vec::new();
    let mut plain = String::new();
    let mut plain_at = 0;
    let mut i = 0;
    let flush = |out: &mut Vec<(usize, String, u8)>, plain: &mut String, at: usize| {
        if !plain.is_empty() {
            out.push((at, std::mem::take(plain), 0));
        }
    };
    while i < n {
        let ch = c[i];
        let start = i;
        let kind;
        if ch == '-' && i + 1 < n && c[i + 1] == '-' {
            i = n;
            kind = 1;
        } else if ch == '"' {
            i += 1;
            while i < n && c[i] != '"' {
                if c[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(n);
            kind = 2;
        } else if (ch.is_alphabetic() || ch == '_') && (i == 0 || !word(c[i - 1])) {
            while i < n && word(c[i]) {
                i += 1;
            }
            let w: String = c[start..i].iter().collect();
            kind = match w.as_str() {
                "local" | "function" | "end" | "return" | "true" | "false" | "nil" => 3,
                "turing" => 4,
                _ => 0,
            };
        } else if ch.is_ascii_digit() && (i == 0 || !word(c[i - 1])) {
            while i < n && c[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < n && c[i] == '.' && c[i + 1].is_ascii_digit() {
                i += 1;
                while i < n && c[i].is_ascii_digit() {
                    i += 1;
                }
            }
            kind = if i < n && word(c[i]) { 0 } else { 5 };
        } else {
            i += 1;
            kind = 0;
        }
        let s: String = c[start..i].iter().collect();
        if kind == 0 {
            if plain.is_empty() {
                plain_at = start;
            }
            plain.push_str(&s);
        } else {
            flush(&mut out, &mut plain, plain_at);
            out.push((start, s, kind));
        }
    }
    flush(&mut out, &mut plain, plain_at);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(app: &mut App, p: &mut Painter, t: f64) {
        app.update(t);
        p.begin_frame();
        app.build(p);
        p.text.end_frame();
    }
    fn click(app: &mut App, p: &mut Painter, h: Hit, t: f64) {
        let r = app.hit_rect(h).unwrap_or_else(|| panic!("no hit {:?}", h));
        app.input(Input::Down([r.cx(), r.cy()]), t);
        app.input(Input::Up([r.cx(), r.cy()]), t);
        frame(app, p, t + 0.02);
    }

    #[test]
    fn controls_write_prefs() {
        let mut app = App::new([1400.0, 900.0], 1.0);
        let mut p = Painter::new();
        app.open_settings_page("interface");
        let mut t = 0.0;
        for _ in 0..40 {
            frame(&mut app, &mut p, t);
            t += 1.0 / 60.0;
        }
        // Interface › Appearance › Light (seg 0, option 1)
        click(&mut app, &mut p, Hit::Ui(1, 2, 1), t);
        assert_eq!(app.prefs.get("appearance"), "light");
        // Motion › Slow motion › On (seg 6, option 1)
        click(&mut app, &mut p, Hit::Ui(1, 2, 6 * 16 + 1), t + 0.1);
        assert_eq!(app.prefs.get("slow"), "true");
        // nav → Themes, click the second dark card (visible without scrolling)
        click(&mut app, &mut p, Hit::Ui(1, 1, 3), t + 0.2);
        assert_eq!(app.settings.page, 3);
        let dark: Vec<usize> = themes().iter().enumerate().filter(|(_, x)| x.dark).map(|(i, _)| i).collect();
        click(&mut app, &mut p, Hit::Ui(1, 4, (1000 + dark[2]) as u16), t + 0.3);
        assert_eq!(app.prefs.get("darkTheme"), themes()[dark[2]].name);
        assert_eq!(app.prefs.get("appearance"), "dark");
        // Machines › rosie icon → rocket
        click(&mut app, &mut p, Hit::Ui(1, 1, 1), t + 0.4);
        click(&mut app, &mut p, Hit::Ui(1, 5, 8 + 6), t + 0.5);
        assert_eq!(app.world.machs[1].icon, 6);
        assert!(app.lua_text().contains(r#"turing.machine("rosie", { icon = "rocket""#));
        // wheel scrolls the body (init.lua overflows)
        app.open_settings_page("config");
        frame(&mut app, &mut p, t + 0.6);
        frame(&mut app, &mut p, t + 0.62);
        let b = app.settings.body;
        app.input(Input::Wheel([b.cx(), b.cy()], -3.0), t + 0.63);
        assert!(app.settings.scroll > 0.0);
        // a click outside the window closes the sheet; Esc too
        app.input(Input::Down([5.0, 5.0]), t + 0.7);
        assert!(!app.settings.open);
        app.open_settings();
        app.input(Input::Key { key: K::Escape, ctrl: false, alt: false, shift: false, meta: false }, t + 0.8);
        assert!(!app.settings.open);
    }

    #[test]
    fn lua_tokens_colour() {
        let k: Vec<u8> = lua_tokens(r#"  size = 12.5, turing.x("a") -- c"#).iter().map(|x| x.2).collect();
        assert_eq!(k, vec![0, 5, 0, 4, 0, 2, 0, 1]);
    }
}
