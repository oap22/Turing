//! The slice: top bar, machine bar, Panes view (Health + 10M chart),
//! Agents board (approve FLIP, delete bounce-and-fall, undo), Ctrl+K palette,
//! F12 perf overlay. Everything is painted by hand with egui's Painter so it
//! can follow the mockup; egui widgets are only used for hit testing.

use crate::anim::{Tween, cubic_bezier, ease, lerp};
use crate::chart::{self, Series};
use crate::panes::{NoticeReq, Panes};
use crate::theme::*;
use egui::emath::{Rot2, TSTransform};
use egui::epaint::{ClippedShape, Primitive, RectShape, Shadow};
use egui::{
    Align2, Color32, CornerRadius, Event, FontFamily, Galley, Id, Key, LayerId, Order, Painter, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use web_time::Instant;

mod board;
mod menu;
mod palette;
mod sheet;
mod onboarding;
use board::*;
use menu::*;
use crate::model;
use crate::panes::Kind;


pub fn install_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions};
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Inter-Regular.ttf"))));
    fonts.font_data.insert("inter-med".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Inter-Medium.ttf"))));
    fonts.font_data.insert("jbm".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"))));
    // keep egui's bundled fonts as fallbacks for symbols (arrows, check, x)
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut prop = vec!["inter".to_string()];
    prop.extend(fallback.iter().cloned());
    let mut med = vec!["inter-med".to_string()];
    med.extend(fallback.iter().cloned());
    let mut mo = vec!["jbm".to_string()];
    mo.extend(fallback.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(FontFamily::Name("med".into()), med);
    fonts.families.insert(FontFamily::Monospace, mo);
    ctx.set_fonts(fonts);
}

// ---------- args ----------
#[derive(Clone, Default, Debug)]
pub struct Args {
    pub bench: Option<String>,
    pub screenshot: Option<String>,
    pub agents: bool,
    pub palette: bool,
    pub overlay: bool,
    pub no_vsync: bool,
    pub renderer: String,
    pub shot_frames: u64,
    pub shot_at: Option<f64>,
    pub scene: Option<String>,
    pub offscreen: bool,
    pub selftest: bool,
    pub headless: bool,
    pub ppp: f32,
    pub set: Vec<String>,
    /// `--size WxH` for offscreen screenshots (default 1440x900)
    pub size: Option<(f32, f32)>,
}

impl Args {
    /// Runs that must be deterministic (no incoming cards).
    pub fn selftest_like(&self) -> bool {
        self.selftest || self.bench.is_some() || self.headless
    }
    pub fn parse(v: Vec<String>) -> Self {
        let mut a = Args { renderer: "glow".into(), shot_frames: 90, ppp: 1.0, ..Default::default() };
        let mut it = v.into_iter().skip(1);
        while let Some(s) = it.next() {
            match s.as_str() {
                "--bench" => a.bench = it.next(),
                "--screenshot" => a.screenshot = it.next(),
                "--agents" => a.agents = true,
                "--palette" => a.palette = true,
                "--overlay" => a.overlay = true,
                "--no-vsync" => a.no_vsync = true,
                "--renderer" => a.renderer = it.next().unwrap_or_else(|| "glow".into()),
                "--shot-at" => a.shot_at = it.next().and_then(|x| x.parse().ok()),
                "--scene" => a.scene = it.next(),
                "--offscreen" => a.offscreen = true,
                "--selftest" => a.selftest = true,
                "--headless-bench" => {
                    a.headless = true;
                    a.bench = it.next();
                }
                "--set" => a.set.extend(it.next()),
                "--size" => {
                    a.size = it.next().and_then(|x| {
                        let (w, h) = x.split_once('x')?;
                        Some((w.parse().ok()?, h.parse().ok()?))
                    })
                }
                "--ppp" => a.ppp = it.next().and_then(|x| x.parse().ok()).unwrap_or(1.0),
                "--shot-frames" => a.shot_frames = it.next().and_then(|x| x.parse().ok()).unwrap_or(90),
                _ => eprintln!("unknown arg {s}"),
            }
        }
        a
    }
}

/// The three views: the mockup's #vPanes, #vBoard and #vSession.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum V {
    Panes = 0,
    Agents = 1,
    Session = 2,
}

/// The mockup's `#expander`: a copy of the card that grows from the card's rect to the
/// session area (open), or shrinks from the session area into the card (close).
struct Expand {
    card: Card,
    from: Rect,
    to: Rect,
    t0: f64,
    open: bool,
    /// open: the session view has been turned on (at 55 %)
    switched: bool,
}

impl Expand {
    /// Copy, then fade (`fast`) after the move ends.
    fn done(&self, now: f64) -> bool {
        now - self.t0 > T_EXPAND() + T_FAST()
    }
    /// The card's own slot stays empty while the copy is in flight.
    fn hides_card(&self, now: f64) -> bool {
        if self.open { !self.done(now) } else { now - self.t0 < T_EXPAND() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Undo {
    None,
    /// a deleted card ("Undo")
    Delete,
    /// a closed pane ("Undo ⇧⌘T")
    Pane,
    /// a card dropped into Settled ("Undo ⌘Z")
    Settled,
}

/// A notice (NTC-01/02): text, an optional API name in mono at 70 %, an optional icon.
struct Notice {
    text: String,
    api: Option<String>,
    icon: Option<&'static str>,
    icon_col: Option<Color32>,
    t0: f64,
    ttl: f64,
    undo: Undo,
}
impl Notice {
    fn new(text: String, api: Option<String>, icon: Option<&'static str>, now: f64) -> Self {
        Notice { text, api, icon, icon_col: None, t0: now, ttl: 3.2, undo: Undo::None }
    }
    fn ttl(mut self, t: f64) -> Self {
        self.ttl = t;
        self
    }
    fn undo(mut self, u: Undo) -> Self {
        self.undo = u;
        self
    }
    fn icon_col(mut self, c: Color32) -> Self {
        self.icon_col = Some(c);
        self
    }
}

// ---------- palette ----------
#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    Panes,
    Agents,
    Overlay,
    ResetBoard,
    ResetChart,
    FocusNext,
    PanBench,
    Undo,
    SplitR,
    SplitD,
    Close,
    UndoClose,
    Zoom,
    Btop,
    Machine(usize),
    ResetPanes,
    /// v2.1: open a run's session view from the palette (the mockup's `~` items)
    Open(&'static str),
    QuickLook,
    Tab(usize),
}
// ---------- app ----------
pub struct App {
    args: Args,
    view: V,
    /// per view: opacity (linear, `view`) and scale progress .985 -> 1 (spring, `view`)
    vop: [Tween; 3],
    vsc: [Tween; 3],
    seg: (Tween, Tween),
    // v2.1: open a run
    expand: Option<Expand>,
    open_card: Option<&'static str>,
    card_rects: HashMap<&'static str, Rect>,
    pending_open: Option<&'static str>,
    crumb: Tween,
    /// quick look: opacity (linear, `float`) and scale .96 -> 1 (spring, `float`)
    ql: Tween,
    ql_sc: Tween,
    screen: Rect,
    rng: u64,
    // panes view (sections, split trees, pane kinds)
    panes: Panes,
    series: Series,
    chart_changed: bool,
    // bench: anim phase bookkeeping
    frame_inputs: Vec<Instant>,
    scene_step: u32,
    scene_ptr: Option<Pos2>,
    scene_click: bool,
    cpu_override: Option<f32>,
    motion_wait: Vec<(Instant, u64)>,
    // board
    cards: Vec<Card>,
    anims: HashMap<&'static str, CardAnim>,
    moved_id: Option<&'static str>,
    ghosts: Vec<Ghost>,
    pending_remove: Vec<(f64, &'static str)>,
    pending_answer: Vec<(f64, &'static str, bool)>,
    notices: Vec<Notice>,
    undo: Option<(Card, usize)>,
    settled_undo: Option<(&'static str, Col)>,
    incoming: Vec<Card>,
    flip_armed: bool,
    first_board: bool,
    card_draw: HashMap<&'static str, Rect>,
    drag: Option<DragCard>,
    col_scroll: [f32; 4],
    board_hs: Tween,
    board_hs_t: f64,
    dot_t: f64,
    dot_step: usize,
    incoming_t: f64,
    live_t: f64,
    live_steps: u64,
    pending_delete: Option<&'static str>,
    // palette and pickers
    pal_open: bool,
    pal_t0: f64,
    pal_q: String,
    pal_sel: usize,
    pal_mode: palette::Mode,
    pal_scroll: f32,
    pal_out: Option<f64>,
    pal_last: Vec<palette::Item>,
    pal_ensure: bool,
    menu: Option<Menu>,
    keys_used: bool,
    // settings sheet, onboarding, reconnect demo, window focus
    sheet: sheet::Sheet,
    onb: Option<onboarding::Onb>,
    onb_app: Tween,
    ghost: Option<f64>,
    screen_scroll: Vec2,
    ptr_down: bool,
    ghost_noted: bool,
    win_focus: Tween,
    // perf
    overlay: bool,
    backend: String,
    adapter: String,
    rss: f64,
    rss_t: f64,
    frame_hist: VecDeque<(f64, f64)>, // (time, cpu ms)
    lat_hist: VecDeque<f64>,
    frames: Vec<crate::FrameRecT>,
    pending: Vec<(Instant, bool)>, // injected input time, needs chart change
    real_input_frame: Vec<usize>,
    frame_no: u64,
    shot_state: u8,
    shot_flag: Arc<std::sync::atomic::AtomicBool>,
    #[cfg(not(target_arch = "wasm32"))]
    bench: Option<(Arc<crate::bench::Shared>, bool)>, // (shared, pan_only)
    pan_result: Option<String>,
    load_ms: f64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Args) -> Self {
        install_fonts(&cc.egui_ctx);
        if args.screenshot.is_some() || args.selftest || args.bench.is_some() || args.headless || args.offscreen || args.scene.is_some() {
            crate::settings::set_ephemeral(true);
            let mut ov: Vec<(&str, &str)> = vec![("onboarded", "true"), ("appearance", "dark")];
            for kv in &args.set {
                if let Some((k, v)) = kv.split_once('=') {
                    ov.push((k, v));
                }
            }
            crate::settings::reset(&ov);
        }
        crate::anim::set_mode(&crate::settings::get("motion"));
        crate::theme::apply(false, 0.0);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let (mut backend, mut adapter) = ("unknown".to_string(), "unknown".to_string());
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(gl) = &cc.gl {
            use eframe::glow::HasContext;
            unsafe {
                adapter = format!("{} ({})", gl.get_parameter_string(eframe::glow::RENDERER), gl.get_parameter_string(eframe::glow::VERSION));
            }
            backend = if adapter.contains("D3D12") { "gl/d3d12".into() } else { "gl".into() };
        }
        #[cfg(target_arch = "wasm32")]
        if cc.gl.is_some() {
            backend = "webgl (glow)".into();
            adapter = "browser".into();
        }
        if let Some(rs) = &cc.wgpu_render_state {
            let info = rs.adapter.get_info();
            backend = format!("wgpu-{:?}", info.backend).to_lowercase();
            if info.name.contains("D3D12") || info.driver_info.contains("D3D12") {
                backend.push_str("/d3d12");
            }
            adapter = format!("{} ({} {})", info.name, info.driver, info.driver_info);
        }
        if args.headless {
            backend = "none (headless: ui + tessellation, no GPU)".into();
            adapter = "none".into();
        }
        println!("renderer backend: {backend}");
        println!("adapter: {adapter}");
        let t = Instant::now();
        let series = Series::generate();
        let load_ms = t.elapsed().as_secs_f64() * 1000.0;
        println!("generated {} points (3 arms x 5 seeds x 1M, prefix sums) in {:.0} ms", 3 * chart::SEEDS * chart::N, load_ms);
        let rng = 0x1234_5678_9abc_def1u64;
        let view = if args.agents { V::Agents } else { V::Panes };
        let overlay = args.overlay;
        let on = |i: usize| if view as usize == i { 1.0 } else { 0.0 };
        let mut app = Self {
            view,
            vop: [Tween::lin(on(0)), Tween::lin(on(1)), Tween::lin(on(2))],
            vsc: [Tween::fixed(on(0)), Tween::fixed(on(1)), Tween::fixed(on(2))],
            seg: (Tween::fixed(0.0), Tween::fixed(0.0)),
            expand: None,
            open_card: None,
            card_rects: HashMap::new(),
            pending_open: None,
            crumb: Tween::css(0.0),
            ql: Tween::lin(0.0),
            ql_sc: Tween::fixed(0.0),
            screen: Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0)),
            rng,
            panes: Panes::new(),
            series,
            chart_changed: false,
            frame_inputs: vec![],
            scene_step: 0,
            scene_ptr: None,
            scene_click: false,
            cpu_override: None,
            motion_wait: vec![],
            cards: initial_cards(),
            anims: HashMap::new(),
            moved_id: None,
            ghosts: vec![],
            pending_remove: vec![],
            pending_answer: vec![],
            notices: vec![],
            undo: None,
            settled_undo: None,
            incoming: incoming(),
            flip_armed: false,
            first_board: true,
            card_draw: HashMap::new(),
            drag: None,
            col_scroll: [0.0; 4],
            board_hs: Tween::fixed(0.0),
            board_hs_t: 0.0,
            dot_t: 0.0,
            dot_step: 0,
            incoming_t: 0.0,
            live_t: 0.0,
            live_steps: 0,
            pending_delete: None,
            pal_open: false,
            pal_t0: 0.0,
            pal_q: String::new(),
            pal_sel: 0,
            pal_mode: palette::Mode::Root,
            pal_scroll: 0.0,
            pal_out: None,
            pal_last: vec![],
            pal_ensure: false,
            menu: None,
            keys_used: false,
            sheet: sheet::Sheet::default(),
            onb: None,
            onb_app: Tween::css(1.0),
            ghost: None,
            screen_scroll: Vec2::ZERO,
            ptr_down: false,
            ghost_noted: false,
            win_focus: Tween::lin(1.0),
            overlay,
            backend,
            adapter,
            rss: 0.0,
            rss_t: -1.0,
            frame_hist: VecDeque::new(),
            lat_hist: VecDeque::new(),
            frames: Vec::new(),
            pending: vec![],
            real_input_frame: vec![],
            frame_no: 0,
            shot_state: 0,
            shot_flag: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            bench: None,
            pan_result: None,
            load_ms,
            args,
        };
        #[cfg(not(target_arch = "wasm32"))]
        if app.args.bench.is_some() {
            app.bench = Some((crate::bench::spawn(cc.egui_ctx.clone(), false), false));
        }
        if app.args.palette {
            app.pal_open = true;
        }
        if !crate::settings::flag("onboarded") {
            app.start_onb(0.0);
        }
        // the machine-bar insets start where the saved position puts them
        app.panes.settings_changed(0.0);
        for t in app.panes.inset.iter_mut() {
            let v = t.to;
            t.snap(v);
        }
        app
    }

    fn now(ctx: &egui::Context) -> f64 {
        ctx.input(|i| i.time)
    }

    /// Ctrl+1 / Ctrl+2 and the segmented control: Panes or Agents. From the session view,
    /// Agents is the reverse card expand and Panes leaves without it (the mockup's `closeSession(true)`).
    fn set_view(&mut self, agents: bool, now: f64) {
        if self.expand.is_some() {
            return;
        }
        if self.view == V::Session {
            self.close_session(now, agents);
            return;
        }
        self.switch_view(if agents { V::Agents } else { V::Panes }, now);
    }

    /// Crossfade to view `v` (each view: opacity linear and scale .985 <-> 1, `view`).
    fn switch_view(&mut self, v: V, now: f64) {
        if self.view == v {
            return;
        }
        self.view = v;
        for i in 0..3 {
            let on = if i == v as usize { 1.0 } else { 0.0 };
            self.vop[i].set(on, now, T_VIEW());
            self.vsc[i].set(on, now, T_VIEW());
        }
        self.crumb.set(if v == V::Session { 1.0 } else { 0.0 }, now, T_FAST());
        self.close_menu();
        if v != V::Session && self.panes.sess {
            self.panes.close_session(now);
        }
        if v == V::Panes {
            self.panes.stagger(now);
        }
        self.panes.anim_started = true;
    }

    /// The mockup's `openSession`: a copy of the card grows to the session area (`expand`,
    /// spring) while its contents fade (`fast`); at 55 % the session view turns on and its
    /// panes stagger in; then the copy fades (`fast`).
    fn open_session(&mut self, id: &'static str, card: Rect, now: f64) {
        if self.expand.is_some() || self.view == V::Session {
            return;
        }
        let Some(c) = self.cards.iter().find(|c| c.id == id).cloned() else { return };
        self.open_card = Some(id);
        // the board turns off right away
        self.vop[1].set(0.0, now, T_VIEW());
        self.vsc[1].set(0.0, now, T_VIEW());
        self.expand = Some(Expand { card: c, from: card, to: self.session_target(), t0: now, open: true, switched: false });
        self.panes.anim_started = true;
    }

    /// The mockup's `closeSession`: to the board, the session rect shrinks into the card's
    /// current rect, then the card reappears. `to_board = false` just leaves (no animation).
    fn close_session(&mut self, now: f64, to_board: bool) {
        if self.view != V::Session || self.expand.is_some() {
            return;
        }
        let id = self.open_card.take();
        if !to_board {
            self.switch_view(V::Panes, now);
            return;
        }
        self.switch_view(V::Agents, now);
        let Some(id) = id else { return };
        let (Some(c), Some(r)) = (self.cards.iter().find(|c| c.id == id).cloned(), self.card_rects.get(id).copied()) else { return };
        self.expand = Some(Expand { card: c, from: self.session_target(), to: r, t0: now, open: false, switched: true });
    }

    /// Where the expander lands: the session view box, inset like the mockup (left/right 10, bottom 10).
    fn session_target(&self) -> Rect {
        Rect::from_min_max(pos2(10.0, 46.0), pos2(self.screen.right() - 10.0, self.screen.bottom() - 10.0))
    }

    fn toggle_ql(&mut self, now: f64) {
        let on = self.ql.to < 0.5;
        if on {
            self.panes.ql_prepare();
        }
        self.ql.set(if on { 1.0 } else { 0.0 }, now, T_FLOAT());
        self.ql_sc.set(if on { 1.0 } else { 0.0 }, now, T_FLOAT());
        self.panes.anim_started = true;
    }

    fn expand_tick(&mut self, now: f64) {
        let Some(e) = &mut self.expand else { return };
        if e.open && !e.switched && now - e.t0 >= T_EXPAND() * 0.55 {
            e.switched = true;
            self.switch_view(V::Session, now);
            self.panes.open_session(now);
            self.panes.stagger(now);
        }
        if self.expand.as_ref().is_some_and(|e| e.done(now)) {
            self.expand = None;
        }
    }

    fn run_cmd(&mut self, c: Cmd, ctx: &egui::Context, now: f64) {
        match c {
            Cmd::Panes => self.set_view(false, now),
            Cmd::Agents => self.set_view(true, now),
            Cmd::Overlay => self.overlay = !self.overlay,
            Cmd::ResetBoard => self.reset_board(),
            Cmd::ResetChart => {
                for p in self.panes.panes.values_mut() {
                    p.cview = chart::View::default();
                }
                self.chart_changed = true;
            }
            Cmd::FocusNext => {
                self.set_view(false, now);
                let order = self.panes.leaves_in_order();
                if let Some(i) = order.iter().position(|&p| p == self.panes.focus) {
                    self.panes.set_focus(order[(i + 1) % order.len()], now);
                }
            }
            Cmd::SplitR => self.panes.split_focused(true, now),
            Cmd::SplitD => self.panes.split_focused(false, now),
            Cmd::Close => self.panes.close_focused(now),
            Cmd::UndoClose => {
                self.panes.undo_close(now);
                self.notices.retain(|n| n.undo != Undo::Pane);
            }
            Cmd::Zoom => self.panes.toggle_zoom(now),
            Cmd::Btop => {
                let f = self.panes.focus;
                self.panes.morph(f, now);
            }
            Cmd::Machine(k) => self.panes.focus_machine(k, now),
            Cmd::ResetPanes => {
                if self.view == V::Session {
                    self.close_session(now, false);
                }
                self.panes.reset();
            }
            Cmd::Open(id) => {
                // like the mockup: show the board, then open the card once it is laid out
                if self.view == V::Session {
                    if self.open_card == Some(id) {
                        return;
                    }
                    self.close_session(now, true);
                } else {
                    self.set_view(true, now);
                }
                self.pending_open = Some(id);
            }
            Cmd::QuickLook => self.toggle_ql(now),
            Cmd::Tab(i) => self.panes.go_tab(i, now),
            Cmd::PanBench => {
                #[cfg(not(target_arch = "wasm32"))]
                if self.bench.is_none() {
                    self.set_view(false, now);
                    self.frames.clear();
                    self.bench = Some((crate::bench::spawn(ctx.clone(), true), true));
                    self.pan_result = Some("running…".into());
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = ctx;
                    self.pan_result = Some("not available on web (needs a thread)".into());
                }
            }
            Cmd::Undo => self.do_undo(now),
        }
    }

    pub(super) fn note(&mut self, text: String, api: Option<String>, icon: Option<&'static str>, now: f64) {
        self.notices.push(Notice::new(text, api, icon, now));
    }

    fn process_timers(&mut self, now: f64) {
        self.board_timers(now);
        self.notices.retain(|n| now - n.t0 < n.ttl);
        for r in std::mem::take(&mut self.panes.notices) {
            match r {
                NoticeReq::Text(t) => self.notices.push(Notice::new(t, None, None, now)),
                NoticeReq::Note(t, api, icon) => self.notices.push(Notice::new(t, api, icon, now)),
                NoticeReq::Answered(yes) => {
                    if let Some(c) = self.cards.iter_mut().find(|c| c.id == "mem") {
                        c.state = if yes { "b04 queued · you said continue".into() } else { "Stopped after b03 · you said stop".into() };
                    }
                    self.panes.ask_state_text = Some(yes);
                    let b = if yes { "Continue" } else { "Stop here" };
                    self.notices.push(Notice::new(b.into(), Some("loop.escalation.answer".into()), Some("check"), now));
                }
                NoticeReq::Closed(t) => {
                    self.notices.retain(|n| n.undo != Undo::Pane);
                    self.notices.push(Notice::new(format!("Closed {t}"), None, None, now).ttl(5.0).undo(Undo::Pane));
                }
            }
        }
        if self.undo.is_some() && !self.notices.iter().any(|n| n.undo == Undo::Delete) {
            self.undo = None;
        }
        if self.settled_undo.is_some() && !self.notices.iter().any(|n| n.undo == Undo::Settled) {
            self.settled_undo = None;
        }
    }

    /// The key map (KEY-01). Mod is ⌘ on macOS and Ctrl elsewhere. Machines are ⌃1..9 on
    /// macOS and Alt+1..9 elsewhere; the default agent is ⌃⌘C on macOS and Ctrl+Alt+C elsewhere.
    fn handle_keys(&mut self, ctx: &egui::Context, now: f64) {
        let events = ctx.input(|i| i.events.clone());
        let mac = crate::keys::mac();
        let mut opened_now = false;
        self.keys_used = false;
        for e in &events {
            match e {
                Event::Key { key, pressed: true, modifiers: m, .. } => {
                    let md = m.command; // ⌘ on Mac, Ctrl elsewhere
                    let real_ctrl = if mac { m.ctrl } else { false };
                    let machine_mod = if mac { m.ctrl && !m.mac_cmd && !m.alt && !m.shift } else { m.alt && !m.ctrl && !m.shift };
                    let agent_mod = if mac { m.ctrl && m.mac_cmd } else { m.ctrl && m.alt };
                    let _ = real_ctrl;
                    // onboarding blocks everything else (ONB-14)
                    if self.onb.is_some() {
                        match key {
                            Key::Enter => self.onb_next(now),
                            Key::Escape => self.onb_back(now),
                            _ => {}
                        }
                        self.keys_used = true;
                        continue;
                    }
                    if self.pal_open {
                        if md && matches!(key, Key::K) {
                            self.close_pal(now);
                        } else {
                            self.pal_key(*key, m, ctx, now);
                        }
                        self.keys_used = true;
                        continue;
                    }
                    if *key == Key::Escape && self.settings_open() {
                        self.close_settings(now);
                        self.keys_used = true;
                        continue;
                    }
                    let num = match key {
                        Key::Num1 => Some(0),
                        Key::Num2 => Some(1),
                        Key::Num3 => Some(2),
                        Key::Num4 => Some(3),
                        Key::Num5 => Some(4),
                        Key::Num6 => Some(5),
                        Key::Num7 => Some(6),
                        Key::Num8 => Some(7),
                        Key::Num9 => Some(8),
                        _ => None,
                    };
                    let mut used = true;
                    match key {
                        Key::C if agent_mod => self.open_agent(None, now),
                        _ if machine_mod && num.is_some() => {
                            let k = num.unwrap();
                            if k <= self.panes.ms.len() {
                                self.focus_machine(k, now);
                            }
                        }
                        Key::K if md => {
                            self.open_root("", now);
                            opened_now = true;
                        }
                        Key::P if md => {
                            self.open_root(if m.shift { "" } else { "~" }, now);
                            opened_now = true;
                        }
                        Key::N if md => {
                            self.open_picker(palette::Mode::NewPane(!m.shift), now);
                            opened_now = true;
                        }
                        Key::Comma if md => self.open_settings(None, now),
                        Key::F12 => self.overlay = !self.overlay,
                        _ if md && !m.alt && num.is_some_and(|k| k < 3) && self.view == V::Session => self.panes.go_tab(num.unwrap(), now),
                        Key::Num1 if md && !m.alt => self.set_view(false, now),
                        Key::Num2 if md && !m.alt => self.set_view(true, now),
                        Key::OpenBracket | Key::OpenCurlyBracket if md && m.shift && self.view == V::Session => {
                            let i = self.panes.wcur;
                            if i > 0 {
                                self.panes.go_tab(i - 1, now);
                            }
                        }
                        Key::CloseBracket | Key::CloseCurlyBracket if md && m.shift && self.view == V::Session => {
                            let i = self.panes.wcur;
                            self.panes.go_tab(i + 1, now);
                        }
                        Key::Y if md => self.toggle_ql(now),
                        Key::Z if md => self.do_undo(now),
                        Key::D if md && self.view != V::Agents => self.panes.split_kind(!m.shift, if m.shift { Kind::Term } else { Kind::Chart }, now),
                        Key::W if md && self.view != V::Agents => self.panes.close_focused(now),
                        Key::T if md && m.shift && self.view != V::Agents => self.run_cmd(Cmd::UndoClose, ctx, now),
                        Key::Enter if md && m.shift && self.view != V::Agents => self.panes.toggle_zoom(now),
                        Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown if md && self.view != V::Agents => {
                            let (dx, dy) = match key {
                                Key::ArrowLeft => (-1.0, 0.0),
                                Key::ArrowRight => (1.0, 0.0),
                                Key::ArrowUp => (0.0, -1.0),
                                _ => (0.0, 1.0),
                            };
                            self.panes.focus_dir(dx, dy, now);
                        }
                        Key::Escape if self.menu.is_some() => self.close_menu(),
                        Key::Escape if self.ql.to > 0.5 => self.toggle_ql(now),
                        Key::Escape if self.view != V::Agents => {
                            if !self.panes.unzoom(now) && self.view == V::Session {
                                self.close_session(now, true);
                            }
                        }
                        // chart scrub (CHT-09): not while a terminal has focus
                        Key::Comma | Key::Period if !md && !self.panes.focused_is_term() && self.view != V::Agents => {
                            let d = if *key == Key::Comma { -1 } else { 1 } * if m.shift { 10 } else { 1 };
                            self.panes.scrub(d, now);
                        }
                        _ => used = false,
                    }
                    self.keys_used |= used && (md || machine_mod || agent_mod || *key == Key::Escape);
                }
                // skip a stray letter that some platforms send along with the shortcut
                Event::Text(t) if self.pal_open && !(opened_now && t.chars().count() == 1 && t.chars().all(|c| "kKpPnN".contains(c))) => {
                    opened_now = false;
                    self.pal_q.push_str(t);
                    self.pal_sel = 0;
                    self.pal_scroll = 0.0;
                }
                _ => {}
            }
        }
        let n = self.pal_items().len();
        if n > 0 {
            self.pal_sel = self.pal_sel.min(n - 1);
        }
    }

}

fn rnd01(s: &mut u64) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    (*s >> 40) as f32 / (1u64 << 24) as f32
}

// ---------- the frame ----------
impl eframe::App for App {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(BG()).to_array()
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        let start = Instant::now();
        let real = raw.events.iter().any(|e| {
            matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::Key { .. } | Event::Text(_) | Event::MouseWheel { .. })
        });
        #[allow(unused_mut)]
        let mut phase = 0u8;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((sh, pan_only)) = &self.bench {
            phase = sh.phase.load(std::sync::atomic::Ordering::SeqCst);
            if *pan_only && phase == 0 {
                phase = 9; // before the pan starts
            }
            let mut q = sh.queue.lock().unwrap();
            while let Some((t, e)) = q.pop_front() {
                if phase >= 6 && phase != 9 {
                    // anim script: key and button presses start animations
                    // (button releases too: pane tools act on click = release)
                    if matches!(e, Event::Key { pressed: true, .. } | Event::PointerButton { .. }) {
                        self.frame_inputs.push(t);
                    }
                } else {
                    let needs_change = matches!(e, Event::PointerMoved(_) | Event::MouseWheel { .. }) && phase == 2;
                    self.pending.push((t, needs_change));
                }
                raw.events.push(e);
            }
        }
        self.scene_inject(raw);
        if self.frames.len() > 200_000 {
            self.frames.drain(..100_000);
        }
        self.frames.push(crate::FrameRecT { start, cpu_ms: f64::NAN, phase, reflected: vec![], anim: false, motion: vec![] });
        if real {
            self.real_input_frame.push(self.frames.len() - 1);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        crate::icons::set_ctx(&ctx);
        let now = Self::now(&ctx);
        self.frame_no += 1;
        if let Some(sys) = ctx.input(|i| i.raw.system_theme) {
            crate::theme::set_system_dark(sys == egui::Theme::Dark, now);
        }
        let theming = crate::theme::tick(now);
        // previous frame's CPU time (eframe reports it one frame late)
        if let Some(cpu) = frame.info().cpu_usage.or(self.cpu_override.take()) {
            let n = self.frames.len();
            if n >= 2 {
                let fr = &mut self.frames[n - 2];
                fr.cpu_ms = cpu as f64 * 1000.0;
                self.frame_hist.push_back((now, fr.cpu_ms));
                let present = fr.start + std::time::Duration::from_secs_f64(cpu as f64);
                // real-input latency, measured from the frame start that consumed it
                let idx = n - 2;
                if self.real_input_frame.contains(&idx) {
                    self.lat_hist.push_back(present.duration_since(fr.start).as_secs_f64() * 1000.0);
                }
                for &t in &fr.reflected {
                    self.lat_hist.push_back(present.saturating_duration_since(t).as_secs_f64() * 1000.0);
                }
                self.real_input_frame.retain(|&i| i > idx);
            }
        }
        while self.frame_hist.front().is_some_and(|(t, _)| now - t > 2.0) {
            self.frame_hist.pop_front();
        }
        while self.lat_hist.len() > 200 {
            self.lat_hist.pop_front();
        }
        if now - self.rss_t > 0.5 {
            self.rss_t = now;
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.rss = crate::bench::rss_mb();
            }
        }
        self.chart_changed = false;
        self.panes.chart_changed = false;
        self.panes.anim_started = false;
        self.panes.tick(now);
        self.process_timers(now);
        self.ghost_tick(now);
        self.expand_tick(now);
        crate::keys::set_mac(ctx.os() == egui::os::OperatingSystem::Mac);
        let win_focused = ctx.input(|i| i.focused);
        self.screen_scroll = ctx.input(|i| i.smooth_scroll_delta);
        self.ptr_down = ctx.input(|i| i.pointer.primary_down());
        if let Some(r) = self.panes.menu_req.take() {
            match r {
                crate::panes::MenuReq::Chip(si, rect) => {
                    if self.menu.as_ref().is_some_and(|m| m.chip == Some(si)) {
                        self.close_menu();
                    } else {
                        let cur = self.panes.secs_machine(si);
                        let items = self.machine_items(|m| MAct::SetMachine(si, m), Some(cur));
                        self.open_menu(rect, items, Some(si), now);
                    }
                }
                crate::panes::MenuReq::AddSec(rect) => {
                    if self.menu.as_ref().is_some_and(|m| m.chip.is_none() && m.anchor == rect) {
                        self.close_menu();
                    } else {
                        let items = self.machine_items(MAct::AddSection, None);
                        self.open_menu(rect, items, None, now);
                    }
                }
                crate::panes::MenuReq::MbarAdd(rect) => {
                    if self.menu.as_ref().is_some_and(|m| m.chip.is_none() && m.anchor == rect) {
                        self.close_menu();
                    } else {
                        let items = self.machine_items(MAct::Focus, None);
                        self.open_menu(rect, items, None, now);
                    }
                }
            }
        }
        self.scene_tick(now);
        let term_ok = !self.pal_open && self.view != V::Agents && self.menu.is_none() && self.ql.to < 0.5;
        self.handle_keys(&ctx, now);
        if term_ok && !self.pal_open {
            let ev = ctx.input(|i| i.events.clone());
            self.panes.term_input(&ev, now);
        }

        let screen = ctx.content_rect();
        self.screen = screen;
        let live = !self.pal_open && !self.settings_open() && self.onb.is_none();
        let painter = ui.painter().clone();
        painter.rect_filled(screen, 0, BG());

        self.top_bar(ui, &painter, screen, now, live);
        {
            // the machine bar fades out in the session view (`#views.insess .mbar`)
            let mut mp = painter.clone();
            mp.multiply_opacity(1.0 - self.vop[2].get(now).clamp(0.0, 1.0));
            self.panes.mbar(ui, &mp, screen, now, live && self.view != V::Session && self.expand.is_none());
        }

        // views: opacity crossfades linearly, scale .985 <-> 1 on the spring (the mockup's .view)
        // insets follow the machine-bar position and animate when it moves (MBR-03)
        let ins: [f32; 4] = std::array::from_fn(|i| self.panes.inset[i].get(now));
        let area = Rect::from_min_max(pos2(ins[0].max(10.0), 46.0 + ins[2]), pos2(screen.right() - ins[1].max(10.0), screen.bottom() - ins[3].max(10.0)));
        let sess_view = Rect::from_min_max(pos2(0.0, 46.0), screen.max);
        let scale_about = |r: Rect, s: f32| {
            let c = r.center();
            TSTransform::new(vec2(c.x * (1.0 - s), c.y * (1.0 - s)), s)
        };
        // quick look: a floating Chart at inset 10 % / 12 %
        let ql_rect = Rect::from_min_max(
            pos2(screen.left() + screen.width() * 0.12, screen.top() + screen.height() * 0.10),
            pos2(screen.right() - screen.width() * 0.12, screen.bottom() - screen.height() * 0.10),
        );
        let ql_op = self.ql.get(now).clamp(0.0, 1.0);
        self.panes.block = if self.ql.to > 0.5 { Some(ql_rect) } else { None };
        self.panes.begin_frame();
        self.panes.ring_hidden = self.expand.is_some() || self.onb.is_some();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((sh, _)) = &self.bench {
            let t = self.panes.targets;
            let mut bt = sh.targets.lock().unwrap();
            if t.chart.is_some() {
                bt.chart = t.chart;
            }
            if t.runs_title.is_some() {
                bt.runs_title = t.runs_title;
            }
            if t.health_title.is_some() {
                bt.health_title = t.health_title;
                bt.health_tool = t.health_tool;
            }
        }
        let idle = self.expand.is_none();
        let ops: [f32; 3] = std::array::from_fn(|i| self.vop[i].get(now).clamp(0.0, 1.0));
        let scs: [f32; 3] = std::array::from_fn(|i| lerp(0.985, 1.0, self.vsc[i].get(now)));
        let op = |i: usize| ops[i];
        let sc = |i: usize| scs[i];
        if op(0) > 0.001 {
            let layer = LayerId::new(Order::Middle, Id::new("panes-view"));
            ctx.set_transform_layer(layer, scale_about(area, sc(0)));
            let mut p = ctx.layer_painter(layer);
            p.multiply_opacity(op(0));
            self.panes.ui(ui, &p, area, now, live && idle && self.view == V::Panes, &self.series);
        }
        if op(1) > 0.001 || self.pending_open.is_some() || self.expand.as_ref().is_some_and(|e| !e.open) {
            let layer = LayerId::new(Order::Middle, Id::new("board-view"));
            ctx.set_transform_layer(layer, scale_about(area, sc(1)));
            let mut p = ctx.layer_painter(layer);
            p.multiply_opacity(op(1));
            let o = op(1);
            self.board_view(ui, &p, area, now, live && idle && self.view == V::Agents, o);
        }
        if op(2) > 0.001 {
            let layer = LayerId::new(Order::Middle, Id::new("session-view"));
            ctx.set_transform_layer(layer, scale_about(sess_view, sc(2)));
            let mut p = ctx.layer_painter(layer);
            p.multiply_opacity(op(2));
            let back = self.panes.ui_session(ui, &p, sess_view, now, live && idle && self.view == V::Session, &self.series);
            if back {
                self.close_session(now, true);
            }
        }
        self.paint_expander(&ctx, now);
        if ql_op > 0.001 {
            let layer = LayerId::new(Order::Foreground, Id::new("quick-look"));
            ctx.set_transform_layer(layer, scale_about(ql_rect, lerp(0.96, 1.0, self.ql_sc.get(now))));
            let mut p = ctx.layer_painter(layer);
            p.multiply_opacity(ql_op);
            self.panes.ui_float(ui, &p, ql_rect, now, live && self.ql.to > 0.5, &self.series);
        }
        if self.panes.chart_changed {
            self.chart_changed = true;
        }
        // reconnect demo: the views dim to 45 % (desaturation: see CHECKLIST-STATUS)
        let gk = self.ghost_k(now);
        if gk > 0.001 {
            let veil = Rect::from_min_max(pos2(screen.left(), 46.0), screen.max);
            ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("ghost"))).rect_filled(veil, 0, alpha(BG(), 0.55 * gk));
        }
        self.paint_menu(&ctx, now);
        self.sheet_ui(ui, now);
        self.paint_notices(ui, now);
        self.palette(ui, now);
        self.onb_ui(ui, now);
        // window blurred: a subtle dim (Owen's decision; the mockup's .blurred rule is empty)
        self.win_focus.set(if win_focused || self.args.selftest_like() { 1.0 } else { 0.0 }, now, T_FAST());
        let bk = 1.0 - self.win_focus.get(now).clamp(0.0, 1.0);
        if bk > 0.001 {
            ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("blur-dim"))).rect_filled(screen, 0, alpha(BG(), 0.18 * bk));
        }
        if let Some(_w) = crate::tip::paint(&ctx, now) {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        if self.overlay {
            self.perf_overlay(&ctx);
        }

        // input-to-frame bookkeeping
        if !self.pending.is_empty() {
            let chart_changed = self.chart_changed;
            let mut keep = vec![];
            let fr = self.frames.last_mut().unwrap();
            for (t, needs) in self.pending.drain(..) {
                if !needs || chart_changed {
                    fr.reflected.push(t);
                } else {
                    keep.push((t, needs));
                }
            }
            self.pending = keep;
        }

        // anim bench: which frames animate, and input -> first visible motion
        let view_anim = self.vop.iter().chain(self.vsc.iter()).any(|t| t.active(now)) || self.expand.is_some() || self.ql.active(now) || self.ql_sc.active(now) || self.crumb.active(now);
        let pane_anim = self.panes.animating(now) || view_anim;
        if let Some(fr) = self.frames.last_mut() {
            fr.anim = pane_anim;
        }
        if self.panes.anim_started {
            for t in self.frame_inputs.drain(..) {
                self.motion_wait.push((t, self.frame_no));
            }
        } else {
            self.frame_inputs.clear(); // input that started nothing (not counted)
        }
        let view_moved = self.vop.iter().any(|t| t.moved(now)) || self.expand.as_ref().is_some_and(|e| now > e.t0) || self.ql.moved(now);
        if !self.motion_wait.is_empty() && (self.panes.moved(now) || view_moved) {
            let fno = self.frame_no;
            let fr = self.frames.last_mut().unwrap();
            self.motion_wait.retain(|(t, f)| {
                if *f < fno {
                    fr.motion.push(*t);
                    false
                } else {
                    true
                }
            });
        }

        self.bench_tick(&ctx);
        self.screenshot_tick(&ctx);

        // repaint policy: on demand, continuous while anything moves
        let animating = view_anim
            || self.seg.0.active(now)
            || pane_anim
            || self.anims.values().any(|a| a.active(now))
            || !self.ghosts.is_empty()
            || !self.pending_answer.is_empty()
            || !self.pending_remove.is_empty()
            || (self.pal_open && now - self.pal_t0 < T_PAL() + 0.05)
            || self.overlay
            || theming
            || self.onb.is_some()
            || self.sheet_animating(now)
            || self.ghost.is_some()
            || self.onb_app.active(now)
            || self.bench_active()
            || self.args.screenshot.is_some();
        if animating {
            ctx.request_repaint();
        } else {
            // next data drift is at most 1 s away
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(1.0));
        }
    }
}

impl App {
    /// `--scene NAME` sets up a state for a screenshot, through the same calls the keys use.
    /// Times are seconds of app time; pair with `--shot-at`.
    fn scene_tick(&mut self, now: f64) {
        let Some(sc) = self.args.scene.clone() else { return };
        let step = |app: &mut Self, k: u32| -> bool {
            let due = now >= 1.0 + k as f64 * 0.6;
            let done = app.scene_step > k;
            if due && !done {
                app.scene_step = k + 1;
                true
            } else {
                false
            }
        };
        if let Some(pg) = sc.strip_prefix("settings-") {
            if step(self, 0) {
                let pg: &'static str = Box::leak(pg.to_string().into_boxed_str());
                self.open_settings(Some(pg), now);
            }
            return;
        }
        if let Some(n) = sc.strip_prefix("onb-").and_then(|x| x.parse::<u32>().ok()) {
            if self.onb.is_none() && self.scene_step == 0 {
                self.start_onb(now);
                self.scene_step = 100;
            }
            let k = self.scene_step.saturating_sub(100);
            if k < n && now >= 1.0 + k as f64 * 0.9 {
                self.scene_step += 1;
                self.onb_next(now);
            }
            return;
        }
        if let Some(rest) = sc.strip_prefix("pal-") {
            if step(self, 0) {
                match rest {
                    "root" => self.open_root("", now),
                    "new" => self.open_picker(palette::Mode::NewPane(true), now),
                    "agents" => self.open_root("~", now),
                    "machines" => self.open_root("@", now),
                    "add" => self.open_picker(palette::Mode::AddMachine, now),
                    _ => self.open_root("", now),
                }
            }
            return;
        }
        // PANES.md shots: size-<kind>-<s|m|l>. S = split beside a pane in the all-machines
        // Panes view; M = cthulhu focused (Health, Runs) or the session tab as laid out; L = zoomed.
        if let Some(rest) = sc.strip_prefix("size-") {
            use crate::panes::Kind as K;
            let (kn, c) = rest.split_once('-').unwrap_or((rest, "m"));
            let kind = match kn {
                "health" => K::Health,
                "runs" => K::Runs,
                "chart" => K::Chart,
                "batch" => K::Batch,
                "btop" => K::Btop,
                _ => K::State,
            };
            let find = |app: &Self, k: K| app.panes.leaves_in_order().into_iter().find(|p| app.panes.panes[p].kind == k && app.panes.visible(*p));
            let machine_kind = matches!(kind, K::Health | K::Runs | K::Btop);
            if c == "s" {
                if step(self, 0) {
                    if kind == K::Btop {
                        self.panes.focus_machine(0, now);
                    }
                    let base = if kind == K::Runs { K::Runs } else if kind == K::Btop { K::Btop } else { K::Health };
                    if let Some(b) = find(self, base) {
                        self.panes.set_focus(b, now);
                        let nk = if machine_kind { K::Term } else { kind };
                        self.panes.split(b, true, nk, now);
                    }
                }
                return;
            }
            if machine_kind {
                if step(self, 0) {
                    self.panes.focus_machine(if kind == K::Btop { 2 } else { 1 }, now);
                }
                if step(self, 1) {
                    if let Some(b) = find(self, kind) {
                        self.panes.set_focus(b, now);
                        if c == "l" {
                            self.panes.toggle_zoom(now);
                        }
                    }
                }
                return;
            }
            if step(self, 0) {
                self.set_view(true, now);
            }
            if step(self, 1) {
                self.pending_open = Some("mem");
            }
            if step(self, 2) && kind == K::Batch {
                self.panes.go_tab(1, now);
            }
            if step(self, 3) {
                if let Some(b) = find(self, kind) {
                    self.panes.set_focus(b, now);
                    if c == "l" {
                        self.panes.toggle_zoom(now);
                    }
                }
            }
            if step(self, 4) && kind == K::Batch && c == "l" {
                // hover a dot so the L tooltip shows
                self.scene_ptr = self.panes.batch_dot;
            }
            return;
        }
        // PANES.md §2/§3: a run pane in a section with no Runs pane, the picker dimming, and a
        // section switched to a machine with no runs.
        match sc.as_str() {
            "link-pick" => {
                if step(self, 0) {
                    use crate::panes::Kind as K;
                    if let Some(b) = self.panes.leaves_in_order().into_iter().find(|p| self.panes.panes[p].kind == K::Btop) {
                        self.panes.set_focus(b, now);
                        self.panes.split(b, false, K::Chart, now);
                    }
                }
                if step(self, 1)
                    && let Some(c) = self.panes.targets.pick
                {
                    self.scene_ptr = Some(c);
                    self.scene_click = true;
                }
                return;
            }
            "link-noruns" => {
                if step(self, 0) {
                    use crate::panes::Kind as K;
                    if let Some(b) = self.panes.leaves_in_order().into_iter().find(|p| self.panes.panes[p].kind == K::Health) {
                        self.panes.set_focus(b, now);
                        self.panes.split(b, true, K::Chart, now);
                    }
                }
                if step(self, 1) {
                    self.panes.set_machine(0, 2, now);
                }
                return;
            }
            "sec-hover" => {
                if step(self, 0) {
                    self.scene_ptr = Some(pos2(300.0, 62.0));
                }
                if step(self, 1) {
                    self.scene_ptr = self.panes.targets.sec_add;
                }
                return;
            }
            "ring-draw" | "ring-glide" => {
                if step(self, 0) {
                    self.panes.focus_dir(0.0, 1.0, now);
                }
                return;
            }
            "mbar-tip" => {
                if step(self, 0) {
                    self.scene_ptr = self.panes.mbar_rects.get(1).map(|r| r.center());
                }
                return;
            }
            "tool-tip" => {
                if step(self, 0) {
                    self.scene_ptr = self.panes.targets.health_title.map(|p| p + vec2(0.0, 120.0));
                }
                if step(self, 1) {
                    self.scene_ptr = self.panes.targets.health_tool;
                }
                return;
            }
            "newpane-dim" => {
                if step(self, 0) {
                    use crate::panes::Kind as K;
                    if let Some(t) = self.panes.leaves_in_order().into_iter().find(|p| self.panes.panes[p].kind == K::Term) {
                        self.panes.set_focus(t, now);
                    }
                }
                if step(self, 1) {
                    self.open_picker(palette::Mode::NewPane(true), now);
                }
                return;
            }
            "split-fallback" => {
                if step(self, 0) {
                    use crate::panes::Kind as K;
                    if let Some(t) = self.panes.leaves_in_order().into_iter().find(|p| self.panes.panes[p].kind == K::Term) {
                        self.panes.set_focus(t, now);
                    }
                }
                if step(self, 1) {
                    self.panes.split_kind(true, crate::panes::Kind::Chart, now);
                }
                return;
            }
            _ => {}
        }
        match sc.as_str() {
            "reconnect" => {
                if step(self, 0) {
                    self.reconnect_demo(now);
                }
            }
            "menu-chip" => {
                if step(self, 0) {
                    let r = Rect::from_min_size(pos2(100.0, 50.0), vec2(120.0, 26.0));
                    let items = self.machine_items(|m| MAct::SetMachine(0, m), Some(0));
                    self.open_menu(r, items, Some(0), now);
                }
            }
            "zoomed" => {
                if step(self, 0) {
                    self.panes.toggle_zoom(now);
                }
            }
            "split-mid" => {
                // the split starts at t = 1.0; shoot about 80 ms in (half of `split` 160)
                if step(self, 0) {
                    self.panes.split_focused(true, now);
                }
            }
            "machine-focus" => {
                if step(self, 0) {
                    self.panes.focus_machine(1, now);
                }
            }
            "btop" => {
                if step(self, 0) {
                    self.panes.focus_machine(2, now);
                }
                if step(self, 1) {
                    let order = self.panes.leaves_in_order();
                    if let Some(&b) = order.iter().find(|p| self.panes.panes[p].kind == crate::panes::Kind::Btop) {
                        self.panes.set_focus(b, now);
                        self.panes.toggle_zoom(now);
                    }
                }
            }
            "chart-hover" => {
                if step(self, 0) {
                    let order = self.panes.leaves_in_order();
                    if let Some(&r) = order.iter().find(|p| self.panes.panes[p].kind == crate::panes::Kind::Runs) {
                        self.panes.set_focus(r, now);
                        self.panes.split_focused(true, now);
                    }
                }
                if step(self, 1) {
                    self.panes.toggle_zoom(now);
                }
                if step(self, 2) {
                    // hover two thirds of the way along the plot (a real PointerMoved event)
                    if let Some(c) = self.panes.targets.chart {
                        self.scene_ptr = Some(c + vec2(c.x * 0.25, 0.0));
                    }
                }
            }
            "agents" => {
                if step(self, 0) {
                    self.set_view(true, now);
                }
            }
            // v2.1: the board at t = 1.0, the mem-carry card opens at 1.6 (expand 480 ms)
            "session-overview" | "session-batch" | "session-open-mid" | "session-quicklook" => {
                if step(self, 0) {
                    self.set_view(true, now);
                }
                if step(self, 1) {
                    self.pending_open = Some("mem");
                }
                if sc == "session-batch" && step(self, 2) {
                    self.panes.go_tab(1, now);
                }
                if sc == "session-quicklook" && step(self, 2) {
                    self.toggle_ql(now);
                }
            }
            "quicklook" => {
                if step(self, 0) {
                    self.toggle_ql(now);
                }
            }
            _ => {}
        }
    }

    #[allow(dead_code)]
    pub fn set_cpu_override(&mut self, v: Option<f32>) {
        self.cpu_override = v;
    }
    #[allow(dead_code)]
    pub fn debug_state(&self) -> String {
        let mut s = self.panes.debug_state(self.view == V::Agents);
        if self.view == V::Session {
            s = format!("SESSION tab={} ql={} ask={} | {s}", crate::panes::WTABS[self.panes.wcur], self.ql.to > 0.5, self.panes.ask);
        } else if self.ql.to > 0.5 {
            s = format!("ql=true | {s}");
        }
        s
    }
    #[allow(dead_code)]
    pub fn targets(&self) -> crate::panes::Targets {
        self.panes.targets
    }
    #[allow(dead_code)]
    pub fn debug_term_target(&self) -> Option<Pos2> {
        let id = self.panes.leaves_in_order().into_iter().find(|p| self.panes.panes[p].kind == crate::panes::Kind::Term)?;
        self.panes.rects.get(&id).map(|r| r.center())
    }
    #[allow(dead_code)]
    pub fn debug_open_target(&self) -> Option<Pos2> {
        self.card_rects.get("mem").map(|r| pos2(r.left() + 120.0, r.top() + 44.0))
    }
    #[allow(dead_code)]
    pub fn debug_pane_center(&self, kind: &str, machine: usize) -> Option<Pos2> {
        let id = self.panes.leaves_in_order().into_iter().find(|p| {
            let q = &self.panes.panes[p];
            format!("{:?}", q.kind) == kind && q.machine == machine && q.closing.is_none()
        })?;
        self.panes.rects.get(&id).map(|r| r.center())
    }
    #[allow(dead_code)]
    pub fn debug_last_notice(&self) -> Option<String> {
        self.notices.last().map(|n| n.text.clone())
    }
    #[allow(dead_code)]
    pub fn debug_links(&self) -> String {
        self.panes.debug_links()
    }
    #[allow(dead_code)]
    pub fn debug_runs_row(&self, i: usize) -> Option<Pos2> {
        self.panes.debug_runs_row(i)
    }
    #[allow(dead_code)]
    pub fn debug_set_machine(&mut self, si: usize, m: usize) {
        let now = self.panes.last_t;
        self.panes.set_machine(si, m, now);
    }
    #[allow(dead_code)]
    pub fn take_scene_ptr(&mut self) -> Option<Pos2> {
        self.scene_ptr.take()
    }
    #[allow(dead_code)]
    pub fn take_scene_click(&mut self) -> bool {
        std::mem::take(&mut self.scene_click)
    }

    fn scene_inject(&mut self, raw: &mut egui::RawInput) {
        if let Some(p) = self.scene_ptr.take() {
            raw.events.push(Event::PointerMoved(p));
        }
    }

    fn bench_active(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.bench.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    fn bench_tick(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some((sh, pan_only)) = self.bench.clone() else { return };
            if !sh.done.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            // wait one more frame so the last frame's cpu time is known
            let n = self.frames.len();
            if n < 2 || self.frames[n - 2].cpu_ms.is_nan() || self.frames[n - 2].phase != 5 {
                return;
            }
            let s = crate::bench::summarize(&self.frames);
            if pan_only {
                let msg = format!(
                    "pan p50 {:.2} p99 {:.2} ms · interval p50 {:.1} · input→frame p50 {:.1} p99 {:.1} ms (n={})",
                    s.pan_p50, s.pan_p99, s.int_p50, s.lat_p50, s.lat_p99, s.lat_n
                );
                println!("{msg}");
                self.pan_result = Some(msg);
                self.bench = None;
                return;
            }
            let platform = if self.args.headless {
                "linux-headless (no window, no GPU: egui CPU work only)"
            } else if cfg!(windows) {
                "windows-arm64"
            } else if std::env::var("WSL_DISTRO_NAME").is_ok() {
                "linux-wslg"
            } else {
                "linux"
            };
            let idle = *sh.idle_rss_mb.lock().unwrap();
            // refresh interval: the pan phase's median present interval (it repaints every vsync)
            let an = crate::bench::summarize_anim(&self.frames, if s.int_p50 > 0.0 { s.int_p50 } else { 1000.0 / 60.0 });
            let ppp = ctx.pixels_per_point();
            let sz = ctx.content_rect().size();
            let j = serde_json::json!({
                "stack": "egui",
                "platform": platform,
                "backend": self.backend,
                "adapter": self.adapter,
                "renderer": self.args.renderer,
                "vsync": !self.args.no_vsync,
                "window": [sz.x * ppp, sz.y * ppp],
                "frame_ms": {"pan_p50": r3(s.pan_p50), "pan_p99": r3(s.pan_p99), "all_p50": r3(s.all_p50), "all_p99": r3(s.all_p99)},
                "interval_ms": {"pan_p50": r3(s.int_p50), "pan_p99": r3(s.int_p99)},
                "input_to_frame_ms": {"p50": r3(s.lat_p50), "p99": r3(s.lat_p99), "n": s.lat_n},
                "idle_rss_mb": r3(idle),
                "frames": s.frames,
                "data_gen_ms": r3(self.load_ms),
                "board_after": {
                    "working": self.cards.iter().filter(|c| c.col == Col::Working).map(|c| c.id).collect::<Vec<_>>(),
                    "needs": self.cards.iter().filter(|c| c.col == Col::Needs).map(|c| c.id).collect::<Vec<_>>(),
                },
                "palette_query": self.pal_q,
                "palette_top": self.pal_items().first().map(|c| c.title.clone()),
                "anim": {
                    "frames": an.frames,
                    "frame_ms_p50": r3(an.p50),
                    "frame_ms_p99": r3(an.p99),
                    "dropped": an.dropped,
                    "refresh_ms_est": r3(an.refresh_ms),
                    "input_to_first_motion_ms_p50": r3(an.lat_p50),
                    "input_to_first_motion_ms_p99": r3(an.lat_p99),
                    "input_to_first_motion_n": an.lat_n,
                    "passes": 2,
                },
                "loc": crate::bench::loc(),
                "loc_added_v2": crate::bench::loc() as i64 - crate::bench::LOC_V1 as i64,
                "chart_view": self.panes.panes.values().find(|p| p.kind == crate::panes::Kind::Chart).map(|p| [p.cview.x0, p.cview.x1]),
            });
            let out = self.args.bench.clone().unwrap();
            std::fs::write(&out, serde_json::to_string_pretty(&j).unwrap()).expect("write bench json");
            println!("{}", serde_json::to_string(&j).unwrap());
            self.bench = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn screenshot_tick(&mut self, ctx: &egui::Context) {
        let Some(path) = self.args.screenshot.clone() else { return };
        match self.shot_state {
            0 if match self.args.shot_at {
                Some(t) => ctx.input(|i| i.time) >= t,
                None => self.frame_no >= self.args.shot_frames,
            } => {
                self.shot_state = 1;
                let flag = self.shot_flag.clone();
                let ctx2 = ctx.clone();
                ctx.request_screenshot(move |img| {
                    save_png(&path, &img);
                    println!("screenshot written to {path} ({}x{})", img.size()[0], img.size()[1]);
                    flag.store(true, std::sync::atomic::Ordering::SeqCst);
                    ctx2.request_repaint();
                });
            }
            1 if self.shot_flag.load(std::sync::atomic::Ordering::SeqCst) => {
                self.shot_state = 2;
                if self.args.bench.is_none() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            _ => {}
        }
    }

    fn top_bar(&mut self, ui: &egui::Ui, p: &Painter, screen: Rect, now: f64, live: bool) {
        let mut out = vec![];
        let seg = Rect::from_min_size(pos2(14.0, 8.0), vec2(158.0, 30.0));
        out.push(Shape::Rect(RectShape::filled(seg, 9, h(6.0))));
        let b1 = Rect::from_min_size(seg.min + vec2(2.0, 2.0), vec2(64.0, 26.0));
        let b2 = Rect::from_min_max(pos2(b1.right() + 2.0, b1.top()), pos2(seg.right() - 2.0, b1.bottom()));
        let agents = self.view != V::Panes; // the session view keeps "Agents" lit, like the mockup
        let (tx, tw) = if agents { (b2.left(), b2.width()) } else { (b1.left(), b1.width()) };
        if self.seg.0.dur == 0.0 && self.seg.0.to == 0.0 {
            self.seg = (Tween::fixed(tx), Tween::fixed(tw));
        }
        self.seg.0.set(tx, now, T_FAST());
        self.seg.1.set(tw, now, T_FAST());
        let thumb = Rect::from_min_size(pos2(self.seg.0.get(now), b1.top()), vec2(self.seg.1.get(now), 26.0));
        out.push(Shape::Rect(RectShape::new(thumb, 7, PANE(), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
        txt(&mut out, p, b1.center(), Align2::CENTER_CENTER, "Panes", fm(13.0), if agents { MUTE() } else { FG() });
        let ar = txt(&mut out, p, pos2(b2.left() + 12.0, b2.center().y), Align2::LEFT_CENTER, "Agents", fm(13.0), if agents { FG() } else { MUTE() });
        // needs badge: wait-blue, hidden at 0 (`.badge`)
        let needs = self.needs_count();
        if needs > 0 {
            let lab = needs.to_string();
            let bw = (16.0f32).max(10.0 + 6.5 * lab.len() as f32);
            let br = Rect::from_center_size(pos2(ar.right() + 7.0 + bw / 2.0, b2.center().y), vec2(bw, 16.0));
            out.push(Shape::Rect(RectShape::filled(br, 8, WAIT())));
            txt(&mut out, p, br.center(), Align2::CENTER_CENTER, &lab, fm(10.5), BG());
        }
        // crumb: "› loop" in the session view (opacity `fast`, 6 px slide)
        let ck = self.crumb.get(now).clamp(0.0, 1.0);
        // NAR-04: the crumb is hidden on narrow windows
        if ck > 0.001
            && screen.width() > 760.0
            && let Some(c) = self.open_card.or(self.expand.as_ref().map(|e| e.card.id)).and_then(|id| self.cards.iter().find(|c| c.id == id))
        {
            let mut cp = vec![];
            let x = seg.right() + 12.0 - 6.0 * (1.0 - ck);
            icon_chev_right(&mut cp, pos2(x + 4.0, seg.center().y), MUTE());
            txt(&mut cp, p, pos2(x + 14.0, seg.center().y), Align2::LEFT_CENTER, c.lp, fm(13.0), FG());
            let mut q = p.clone();
            q.multiply_opacity(ck);
            q.extend(cp);
        }
        // reconnect pill, palette button, settings (`.pill`, `.kbtn`, `.ib`)
        let hover = ui.ctx().pointer_hover_pos().filter(|_| live);
        let gear_r = Rect::from_center_size(pos2(screen.right() - 12.0 - 15.0, 23.0), vec2(30.0, 30.0));
        let kl = crate::keys::show("⌘K");
        let kw = 10.0 + 14.0 + 8.0 + kl.chars().count() as f32 * 6.6 + 10.0;
        let kb = Rect::from_min_size(pos2(gear_r.left() - 10.0 - kw, 9.0), vec2(kw, 28.0));
        let kh = hover.is_some_and(|q| kb.contains(q)) || self.pal_open;
        out.push(Shape::Rect(RectShape::filled(kb, 8, h(if kh { 8.0 } else { 6.0 }))));
        let kc = if kh { FG() } else { MUTE() };
        crate::icons::icon(&mut out, "search", pos2(kb.left() + 17.0, kb.center().y), 14.0, kc);
        txt(&mut out, p, pos2(kb.left() + 32.0, kb.center().y), Align2::LEFT_CENTER, &kl, mono(11.0), alpha(kc, 0.65));
        let gh = hover.is_some_and(|q| gear_r.contains(q)) || self.settings_open();
        if gh {
            out.push(Shape::Rect(RectShape::filled(gear_r, 8, h(8.0))));
        }
        crate::icons::icon(&mut out, "gear", gear_r.center(), 18.0, if gh { FG() } else { MUTE() });
        // "Reconnecting…" pill (only during the reconnect demo)
        let gk = self.ghost_k(now);
        if gk > 0.001 {
            let lab = "Reconnecting…";
            let w = 20.0 + lab.chars().count() as f32 * 6.3;
            let pr = Rect::from_min_size(pos2(kb.left() - 10.0 - w, 11.0), vec2(w, 24.0));
            let mut pp = vec![Shape::Rect(RectShape::filled(pr, 12, h(6.0)))];
            txt(&mut pp, p, pr.center(), Align2::CENTER_CENTER, lab, f(12.0), MUTE());
            let mut q = p.clone();
            q.multiply_opacity(gk);
            q.extend(pp);
        }
        p.extend(out);
        if live {
            crate::tip::tip(hover, gear_r, &format!("Settings|{}", crate::keys::show("⌘,")));
            crate::tip::tip(hover, kb, &format!("Command palette|{}", kl));
            crate::tip::tip(hover, b1, &format!("Panes|{}", crate::keys::show("⌘1")));
            crate::tip::tip(hover, b2, &format!("Agents|{}", crate::keys::show("⌘2")));
            let pd = |id: &str| ui.interact(Rect::NOTHING, Id::new(id), Sense::hover());
            let _ = pd;
            let pressed = ui.ctx().input(|i| i.pointer.primary_pressed());
            let at = |r: Rect| pressed && hover.is_some_and(|q| r.contains(q));
            if at(b1) {
                self.set_view(false, now);
            }
            if at(b2) {
                self.set_view(true, now);
            }
            if at(kb) {
                if self.pal_open { self.close_pal(now) } else { self.open_root("", now) }
            }
            if at(gear_r) {
                if self.settings_open() { self.close_settings(now) } else { self.open_settings(None, now) }
            }
        }
    }

    /// Notices (NTC-01): bottom-left stack, newest at the bottom; in with cardin (`act`),
    /// out by fading and moving 4 px down (`fast`).
    fn paint_notices(&mut self, ui: &egui::Ui, now: f64) {
        let ctx = ui.ctx().clone();
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("notices")));
        let screen = ctx.content_rect();
        let mut y = screen.bottom() - 16.0;
        let mut clicked: Option<Undo> = None;
        let (pressed, ipos, hover) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.interact_pos(), i.pointer.hover_pos()));
        for n in self.notices.iter().rev() {
            let age = now - n.t0;
            let a_in = if T_ACT() <= 0.0 { 1.0 } else { ease((age / T_ACT()) as f32) };
            let a_out = if T_FAST() <= 0.0 { 1.0 } else { (((n.ttl - age) / T_FAST()) as f32).clamp(0.0, 1.0) };
            let op = (age / T_ACT().max(1e-6)).clamp(0.0, 1.0) as f32;
            let op = op.min(a_out);
            let mut job = egui::text::LayoutJob::default();
            job.append(&n.text, 0.0, egui::TextFormat { font_id: f(12.5), color: FG(), ..Default::default() });
            if let Some(api) = &n.api {
                job.append(" · ", 0.0, egui::TextFormat { font_id: f(12.5), color: FG(), ..Default::default() });
                job.append(api, 0.0, egui::TextFormat { font_id: mono(12.0), color: alpha(FG(), 0.7), ..Default::default() });
            }
            let g = p.layout_job(job);
            let btn = match n.undo {
                Undo::None => None,
                Undo::Delete => Some(("Undo".to_string(), None)),
                Undo::Pane => Some(("Undo".to_string(), Some(crate::keys::show("⇧⌘T")))),
                Undo::Settled => Some(("Undo".to_string(), Some(crate::keys::show("⌘Z")))),
            };
            let bw = btn.as_ref().map_or(0.0, |(_, k)| 20.0 + 30.0 + k.as_ref().map_or(0.0, |k| k.chars().count() as f32 * 6.6 + 6.0));
            let iw = if n.icon.is_some() { 22.0 } else { 0.0 };
            let hgt = (g.size().y + 14.0).max(if btn.is_some() { 40.0 } else { 0.0 });
            let w = 12.0 + iw + g.size().x + if btn.is_some() { 10.0 + bw } else { 0.0 } + 8.0;
            let dy = 6.0 * (1.0 - a_in) + 4.0 * (1.0 - a_out);
            let r = Rect::from_min_size(pos2(16.0, y - hgt + dy), vec2(w, hgt));
            let mut pp = p.clone();
            pp.multiply_opacity(op);
            pp.add(Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(64) }.as_shape(r, 12));
            pp.add(RectShape::new(r, 12, SIDE(), Stroke::new(1.0, LINE()), StrokeKind::Inside));
            let mut tx = r.left() + 12.0;
            if let Some(ic) = n.icon {
                let mut o = vec![];
                let col = n.icon_col.unwrap_or(if ic == "check" { OK() } else { FG() });
                crate::icons::icon(&mut o, ic, pos2(tx + 7.0, r.center().y), 14.0, col);
                pp.extend(o);
                tx += iw;
            }
            pp.galley(pos2(tx, r.center().y - g.size().y / 2.0), g.clone(), FG());
            if let Some((label, k)) = btn {
                let br = Rect::from_min_size(pos2(r.right() - 8.0 - bw, r.center().y - 13.0), vec2(bw, 26.0));
                let hv = hover.is_some_and(|q| br.contains(q));
                pp.add(RectShape::new(br, 7, if hv { h(8.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE()), StrokeKind::Inside));
                let lr = pp.text(pos2(br.left() + 10.0, br.center().y), Align2::LEFT_CENTER, label, fm(12.0), FG());
                if let Some(k) = k {
                    pp.text(pos2(lr.right() + 6.0, br.center().y), Align2::LEFT_CENTER, k, mono(11.0), alpha(FG(), 0.65));
                }
                if pressed && ipos.is_some_and(|q| br.contains(q)) {
                    clicked = Some(n.undo);
                }
            }
            y -= hgt + 8.0;
        }
        match clicked {
            Some(Undo::Delete) => self.undo_delete(now),
            Some(Undo::Settled) => self.undo_settled(now),
            Some(Undo::Pane) => {
                self.panes.undo_close(now);
                self.notices.retain(|n| n.undo != Undo::Pane);
            }
            _ => {}
        }
    }

    fn perf_overlay(&self, ctx: &egui::Context) {
        let p = ctx.layer_painter(LayerId::new(Order::Debug, Id::new("perf")));
        let screen = ctx.content_rect();
        let mut v: Vec<f64> = self.frame_hist.iter().map(|x| x.1).collect();
        let last = v.last().copied().unwrap_or(0.0);
        let now = ctx.input(|i| i.time);
        let fps = self.frame_hist.iter().filter(|x| now - x.0 <= 1.0).count();
        let p50 = crate::bench::pct(&mut v, 0.5);
        let p99 = crate::bench::pct(&mut v, 0.99);
        let mut l: Vec<f64> = self.lat_hist.iter().copied().collect();
        let llast = l.last().copied().unwrap_or(0.0);
        let l50 = crate::bench::pct(&mut l, 0.5);
        let lines = [
            format!("egui 0.38 · {} · {}", self.args.renderer, self.backend),
            trunc(&self.adapter, 52),
            format!("frame  last {last:5.2}  p50 {p50:5.2}  p99 {p99:5.2} ms"),
            format!("fps    {fps:3}  (continuous repaint while open)"),
            format!("input→frame  last {llast:5.1}  p50 {l50:5.1} ms"),
            format!("rss    {:.1} MB", self.rss),
            format!("chart  10M pts shown · prefix sums, per-px seed means"),
        ];
        let w = 380.0;
        let r = Rect::from_min_size(pos2(screen.right() - w - 12.0, 52.0), vec2(w, 14.0 + lines.len() as f32 * 16.0));
        p.add(RectShape::new(r, 10, alpha(SIDE(), 0.94), Stroke::new(1.0, LINE()), StrokeKind::Inside));
        for (i, s) in lines.iter().enumerate() {
            p.text(pos2(r.left() + 10.0, r.top() + 8.0 + i as f32 * 16.0), Align2::LEFT_TOP, s, mono(11.0), if i == 0 { FG() } else { MUTE() });
        }
    }
}

fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n - 1).collect::<String>() + "…" }
}

fn ctx_hover(ui: &egui::Ui) -> Option<Pos2> {
    ui.ctx().input(|i| i.pointer.hover_pos())
}

#[allow(dead_code)]
fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[allow(unused_variables)]
fn save_png(path: &str, img: &egui::ColorImage) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let file = std::fs::File::create(path).expect("create png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.size()[0] as u32, img.size()[1] as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        let bytes: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
        w.write_image_data(&bytes).unwrap();
    }
}

#[allow(dead_code)]
fn unused() -> CornerRadius {
    CornerRadius::ZERO
}
