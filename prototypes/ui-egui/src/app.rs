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
}

impl Args {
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
                "--ppp" => a.ppp = it.next().and_then(|x| x.parse().ok()).unwrap_or(1.0),
                "--shot-frames" => a.shot_frames = it.next().and_then(|x| x.parse().ok()).unwrap_or(90),
                _ => eprintln!("unknown arg {s}"),
            }
        }
        a
    }
}

// ---------- board data ----------
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Col {
    Working,
    Needs,
}

#[derive(Clone)]
struct Card {
    id: &'static str,
    col: Col,
    lp: &'static str,
    cli: &'static str,
    q: &'static str,
    machine: &'static str,
    state: String,
    t: &'static str,
    spark: Vec<f32>,
    live: bool,
    gate: Option<&'static str>,
    approved: bool,
}

fn initial_cards() -> Vec<Card> {
    let c = |id, col, lp, cli, q, machine, state: &str, t, spark: &[f32], gate| Card {
        id,
        col,
        lp,
        cli,
        q,
        machine,
        state: state.to_string(),
        t,
        spark: spark.to_vec(),
        live: false,
        gate,
        approved: false,
    };
    let mut v = vec![
        c("mem", Col::Working, "mem-carry", "Claude Code", "Does carrying memory across episodes improve dream recall?", "cthulhu", "b03 · carry2x ahead", "2m", &[], None),
        c("tok", Col::Working, "tokenizer", "Codex", "Does a unigram tokenizer beat BPE for the world model?", "rosie", "b01 · 4 of 6 runs done", "9m", &[0.40, 0.41, 0.415, 0.42, 0.418, 0.43, 0.432, 0.44], None),
        c("gh", Col::Needs, "gh-fine-tune", "opencode", "Which learning-rate schedule fine-tunes best?", "cthulhu", "Cost gate for b04", "14m", &[0.5, 0.52, 0.55, 0.54, 0.57, 0.58], Some("Approve about 100 GPU-h on cthulhu?")),
        c("nan", Col::Needs, "mem-carry", "Claude Code", "Why does carry4x-s2 go NaN at 61k?", "cthulhu", "Agent proposes a rerun with gradient clipping", "3h", &[0.5, 0.52, 0.55, 0.6, 0.9, 1.4, 3.0], Some("Rerun carry4x-s2 with clipping at 1.0?")),
        c("oom", Col::Needs, "tokenizer", "Codex", "tok-unigram-s3 ran out of memory on node05", "rosie", "Crashed at 41k · agent suggests batch 32", "6m", &[0.3, 0.35, 0.42, 0.5, 0.61, 0.8, 1.0], Some("Retry tok-unigram-s3 with batch size 32?")),
        c("exam2", Col::Needs, "dream-recall-v2", "pi", "carry2x cleared the bar. Run the exam?", "cthulhu", "Exam uses seeds 13 to 15, about 12 GPU-h", "22m", &[0.2, 0.24, 0.3, 0.34, 0.37, 0.41], Some("Spend about 12 GPU-h on the exam?")),
        c("disk", Col::Needs, "rosie", "Antigravity", "/scratch on rosie is 91% full", "rosie", "Agent found 410 GB of old b00 checkpoints", "41m", &[0.6, 0.66, 0.72, 0.8, 0.86, 0.91], Some("Delete 410 GB of b00 checkpoints?")),
    ];
    v[0].live = true;
    v
}

#[derive(Clone, Copy, PartialEq)]
enum AnimKind {
    Slide,
    Moved,
    Enter,
}

#[derive(Clone, Copy)]
struct CardAnim {
    target: Rect,
    from: Rect,
    t0: f64,
    dur: f64,
    kind: AnimKind,
}

#[derive(Clone, Copy, Default)]
struct Xf {
    translate: Vec2,
    scale: f32,
    rot_deg: f32,
    shadow: f32,
    opacity: f32,
}

impl CardAnim {
    fn active(&self, now: f64) -> bool {
        self.dur > 0.0 && now - self.t0 < self.dur
    }
    /// Displayed (untransformed) rect and extra transform.
    fn current(&self, now: f64) -> (Rect, Xf) {
        let id = Xf { scale: 1.0, opacity: 1.0, ..Default::default() };
        if !self.active(now) {
            return (self.target, id);
        }
        let p = ((now - self.t0) / self.dur) as f32;
        let e = ease(p);
        match self.kind {
            AnimKind::Slide => {
                let min = self.from.min + (self.target.min - self.from.min) * e;
                let hgt = lerp(self.from.height(), self.target.height(), e);
                (Rect::from_min_size(min, vec2(self.target.width(), hgt)), id)
            }
            AnimKind::Enter => {
                let mut x = id;
                x.opacity = e.clamp(0.0, 1.0);
                x.translate = vec2(0.0, -48.0 * (1.0 - e));
                x.scale = 0.96 + 0.04 * e;
                (self.target, x)
            }
            AnimKind::Moved => {
                // keyframes on the eased progress: 0 -> 0.45 (lift) -> 1
                let d = self.from.min - self.target.min;
                let mid = vec2(d.x * 0.45, d.y * 0.45 - 26.0);
                let r = if d.x > 0.0 { 1.5 } else { -1.5 };
                let (off, s, rot, sh) = if e < 0.45 {
                    let k = e / 0.45;
                    (d + (mid - d) * k, lerp(1.0, 1.04, k), lerp(0.0, r, k), k)
                } else {
                    let k = (e - 0.45) / 0.55;
                    (mid * (1.0 - k), lerp(1.04, 1.0, k), lerp(r, 0.0, k), 1.0 - k)
                };
                let hgt = lerp(self.from.height(), self.target.height(), e);
                let rect = Rect::from_min_size(self.target.min + off, vec2(self.target.width(), hgt));
                (rect, Xf { translate: Vec2::ZERO, scale: s, rot_deg: rot, shadow: sh.clamp(0.0, 1.0), opacity: 1.0 })
            }
        }
    }
}

struct Ghost {
    card: Card,
    rect: Rect,
    t0: f64,
    dir: f32,
    rot: f32,
    drift: f32,
    fall: f32,
}
fn ghost_d() -> f64 { T_EXPAND() * 2.2 }

impl Ghost {
    fn xf(&self, now: f64) -> Xf {
        let p = (((now - self.t0) / ghost_d()) as f32).clamp(0.0, 1.0);
        let (tx, ty, s, r) = if p < 0.2 {
            let k = cubic_bezier(0.2, 0.9, 0.3, 1.0, p / 0.2);
            (0.0, -24.0 * k, 1.0 + 0.03 * k, -self.dir * 2.0 * k)
        } else {
            let k = cubic_bezier(0.5, 0.0, 1.0, 0.5, (p - 0.2) / 0.8);
            (self.drift * k, lerp(-24.0, self.fall, k), lerp(1.03, 1.0, k), lerp(-self.dir * 2.0, self.rot, k))
        };
        let op = if p < 0.7 { 1.0 } else { 1.0 - (p - 0.7) / 0.3 };
        Xf { translate: vec2(tx, ty), scale: s, rot_deg: r, shadow: 0.0, opacity: op }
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

struct Notice {
    text: String,
    t0: f64,
    ttl: f64,
    undo: bool,
    /// "Closed X · Undo" for a pane (undo close) rather than a board card
    pane_undo: bool,
    check: bool,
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
const CMDS: &[(&str, &str, &str, Cmd)] = &[
    ("Switch to Panes", "view.panes", "Ctrl 1", Cmd::Panes),
    ("Switch to Agents", "view.agents", "Ctrl 2", Cmd::Agents),
    ("Toggle perf overlay", "perf.overlay", "F12", Cmd::Overlay),
    ("Reset board", "board.reset", "", Cmd::ResetBoard),
    ("Reset chart view", "chart.reset", "Double-click", Cmd::ResetChart),
    ("Focus next pane", "pane.focus.next", "Ctrl →", Cmd::FocusNext),
    ("Run chart pan benchmark", "bench.chart.pan", "", Cmd::PanBench),
    ("Undo delete", "board.undo", "Ctrl Z", Cmd::Undo),
    ("Split right", "pane.split.right", "Ctrl D", Cmd::SplitR),
    ("Split down", "pane.split.down", "Ctrl Shift D", Cmd::SplitD),
    ("Close pane", "pane.close", "Ctrl W", Cmd::Close),
    ("Undo close pane", "pane.undo_close", "Ctrl Shift T", Cmd::UndoClose),
    ("Zoom pane", "pane.zoom", "Ctrl Shift ↵", Cmd::Zoom),
    ("Open btop / back to Health", "pane.morph", "", Cmd::Btop),
    ("Show all machines", "machines.all", "Alt 1", Cmd::Machine(0)),
    ("Focus cthulhu", "machines.focus cthulhu", "Alt 2", Cmd::Machine(1)),
    ("Focus rosie", "machines.focus rosie", "Alt 3", Cmd::Machine(2)),
    ("Focus nyarlathotep", "machines.focus nyarlathotep", "Alt 4", Cmd::Machine(3)),
    ("Reset panes", "panes.reset", "", Cmd::ResetPanes),
    ("Quick look: chart", "chart.quicklook", "Ctrl Y", Cmd::QuickLook),
    ("Session tab: Overview", "session.tab overview", "Ctrl 1", Cmd::Tab(0)),
    ("Session tab: Batch", "session.tab batch", "Ctrl 2", Cmd::Tab(1)),
    ("Session tab: Runs", "session.tab runs", "Ctrl 3", Cmd::Tab(2)),
];

fn fuzzy(q: &str, s: &str) -> Option<i32> {
    let q = q.to_lowercase();
    let s = s.to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    if let Some(i) = s.find(&q) {
        return Some(1000 - i as i32);
    }
    let mut it = s.chars();
    for c in q.chars() {
        it.find(|&x| x == c)?;
    }
    Some(0)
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
    cpu_override: Option<f32>,
    motion_wait: Vec<(Instant, u64)>,
    // board
    cards: Vec<Card>,
    anims: HashMap<&'static str, CardAnim>,
    moved_id: Option<&'static str>,
    ghosts: Vec<Ghost>,
    pending_remove: Vec<(f64, &'static str)>,
    pending_approve: Vec<(f64, &'static str)>,
    notices: Vec<Notice>,
    undo: Option<(Card, usize)>,
    // palette
    pal_open: bool,
    pal_t0: f64,
    pal_q: String,
    pal_sel: usize,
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
            cpu_override: None,
            motion_wait: vec![],
            cards: initial_cards(),
            anims: HashMap::new(),
            moved_id: None,
            ghosts: vec![],
            pending_remove: vec![],
            pending_approve: vec![],
            notices: vec![],
            undo: None,
            pal_open: false,
            pal_t0: 0.0,
            pal_q: String::new(),
            pal_sel: 0,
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
        self.panes.close_menu();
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

    fn reset_board(&mut self) {
        self.cards = initial_cards();
        self.anims.clear();
        self.ghosts.clear();
        self.pending_remove.clear();
        self.pending_approve.clear();
        self.notices.clear();
        self.undo = None;
        self.moved_id = None;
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
                self.notices.retain(|n| !n.pane_undo);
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

    fn do_undo(&mut self, now: f64) {
        if let Some((card, idx)) = self.undo.take() {
            let id = card.id;
            let i = idx.min(self.cards.len());
            self.cards.insert(i, card);
            self.anims.remove(id);
            // Enter animation is set when the layout first sees it
            self.anims.insert(id, CardAnim { target: Rect::NOTHING, from: Rect::NOTHING, t0: now, dur: T_EXPAND(), kind: AnimKind::Enter });
            self.notices.retain(|n| !n.undo);
        }
    }

    fn approve(&mut self, id: &'static str, now: f64) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            if c.approved {
                return;
            }
            c.approved = true;
            self.pending_approve.push((now + T_FAST() + 0.180, id));
        }
    }

    fn delete(&mut self, id: &'static str, rect: Rect, now: f64, screen_h: f32) {
        if self.ghosts.iter().any(|g| g.card.id == id) {
            return;
        }
        let Some(idx) = self.cards.iter().position(|c| c.id == id) else { return };
        let card = self.cards[idx].clone();
        let r = rnd01(&mut self.rng);
        let dir = if r < 0.5 { -1.0 } else { 1.0 };
        let rot = dir * (10.0 + rnd01(&mut self.rng) * 12.0);
        let drift = dir * (20.0 + rnd01(&mut self.rng) * 50.0);
        let fall = screen_h - rect.top() + 60.0;
        self.ghosts.push(Ghost { card: card.clone(), rect, t0: now, dir, rot, drift, fall });
        self.pending_remove.push((now + ghost_d() * 0.24, id));
        self.undo = Some((card.clone(), idx));
        self.notices.retain(|n| !n.undo);
        let q: String = card.q.chars().take(36).collect();
        self.notices.push(Notice { text: format!("Deleted “{q}” · loop.delete"), t0: now, ttl: 5.0, undo: true, pane_undo: false, check: false });
    }

    fn process_timers(&mut self, now: f64) {
        let due: Vec<&'static str> = self.pending_approve.iter().filter(|(t, _)| *t <= now).map(|(_, id)| *id).collect();
        self.pending_approve.retain(|(t, _)| *t > now);
        for id in due {
            if let Some(i) = self.cards.iter().position(|c| c.id == id) {
                let mut c = self.cards.remove(i);
                c.gate = None;
                c.approved = false;
                c.col = Col::Working;
                c.state = "Approved · agent is on it".into();
                self.cards.insert(0, c);
                self.moved_id = Some(id);
                self.notices.push(Notice { text: "Approved · loop.gate.approve".into(), t0: now, ttl: 3.0, undo: false, pane_undo: false, check: true });
            }
        }
        let rem: Vec<&'static str> = self.pending_remove.iter().filter(|(t, _)| *t <= now).map(|(_, id)| *id).collect();
        self.pending_remove.retain(|(t, _)| *t > now);
        for id in rem {
            self.cards.retain(|c| c.id != id);
            self.anims.remove(id);
        }
        self.ghosts.retain(|g| now - g.t0 < ghost_d());
        self.notices.retain(|n| now - n.t0 < n.ttl);
        for r in std::mem::take(&mut self.panes.notices) {
            match r {
                NoticeReq::Text(t) => self.notices.push(Notice { text: t, t0: now, ttl: 3.0, undo: false, pane_undo: false, check: false }),
                NoticeReq::Answered(yes) => {
                    if let Some(c) = self.cards.iter_mut().find(|c| c.id == "mem") {
                        c.state = if yes { "b04 queued · you said continue".into() } else { "Stopped after b03 · you said stop".into() };
                    }
                    let b = if yes { "Continue" } else { "Stop here" };
                    self.notices.push(Notice { text: format!("{b} · loop.escalation.answer"), t0: now, ttl: 3.0, undo: false, pane_undo: false, check: true });
                }
                NoticeReq::Closed(t) => {
                    self.notices.retain(|n| !n.pane_undo);
                    self.notices.push(Notice { text: format!("Closed {t}"), t0: now, ttl: 5.0, undo: false, pane_undo: true, check: false });
                }
            }
        }
        if self.notices.iter().all(|n| !n.undo) {
            // undo window over
            if self.undo.is_some() && !self.notices.iter().any(|n| n.undo) {
                self.undo = None;
            }
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context, now: f64) {
        let events = ctx.input(|i| i.events.clone());
        let mut opened_now = false;
        for e in &events {
            match e {
                Event::Key { key, pressed: true, modifiers, .. } => {
                    let cmd = modifiers.command || modifiers.ctrl;
                    match key {
                        Key::K if cmd => {
                            self.pal_open = !self.pal_open;
                            if self.pal_open {
                                self.pal_t0 = now;
                                self.pal_q.clear();
                                self.pal_sel = 0;
                                opened_now = true;
                            }
                        }
                        Key::F12 => self.overlay = !self.overlay,
                        // in the session view Ctrl+1..3 pick the workspace tab (the mockup's keys)
                        Key::Num1 | Key::Num2 | Key::Num3 if cmd && !modifiers.alt && self.view == V::Session => {
                            self.panes.go_tab(
                                match key {
                                    Key::Num1 => 0,
                                    Key::Num2 => 1,
                                    _ => 2,
                                },
                                now,
                            );
                        }
                        Key::Num1 if cmd && !modifiers.alt => self.set_view(false, now),
                        Key::Num2 if cmd && !modifiers.alt => self.set_view(true, now),
                        Key::OpenBracket | Key::OpenCurlyBracket if cmd && modifiers.shift && !self.pal_open && self.view == V::Session => {
                            let i = self.panes.wcur;
                            if i > 0 {
                                self.panes.go_tab(i - 1, now);
                            }
                        }
                        Key::CloseBracket | Key::CloseCurlyBracket if cmd && modifiers.shift && !self.pal_open && self.view == V::Session => {
                            let i = self.panes.wcur;
                            self.panes.go_tab(i + 1, now);
                        }
                        Key::Y if cmd && !self.pal_open => self.toggle_ql(now),
                        // machine bar: Alt+1..4 (Ctrl+1/2 already switch views; see RESULTS.md)
                        Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4 if modifiers.alt && !cmd && !self.pal_open => {
                            let k = match key {
                                Key::Num1 => 0,
                                Key::Num2 => 1,
                                Key::Num3 => 2,
                                _ => 3,
                            };
                            self.panes.focus_machine(k, now);
                        }
                        Key::Z if cmd => self.do_undo(now),
                        Key::D if cmd && !self.pal_open && self.view != V::Agents => self.panes.split_focused(!modifiers.shift, now),
                        Key::W if cmd && !self.pal_open && self.view != V::Agents => self.panes.close_focused(now),
                        Key::T if cmd && modifiers.shift && !self.pal_open && self.view != V::Agents => self.run_cmd(Cmd::UndoClose, ctx, now),
                        Key::Enter if cmd && modifiers.shift && !self.pal_open && self.view != V::Agents => self.panes.toggle_zoom(now),
                        Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown if cmd && !self.pal_open && self.view != V::Agents => {
                            let (dx, dy) = match key {
                                Key::ArrowLeft => (-1.0, 0.0),
                                Key::ArrowRight => (1.0, 0.0),
                                Key::ArrowUp => (0.0, -1.0),
                                _ => (0.0, 1.0),
                            };
                            self.panes.focus_dir(dx, dy, now);
                        }
                        Key::Escape if self.pal_open => self.pal_open = false,
                        Key::Escape if self.panes.menu_open() => self.panes.close_menu(),
                        Key::Escape if self.ql.to > 0.5 => self.toggle_ql(now),
                        Key::Escape if self.view != V::Agents => {
                            if !self.panes.unzoom(now) && self.view == V::Session {
                                self.close_session(now, true);
                            }
                        }
                        Key::ArrowDown if self.pal_open => self.pal_sel += 1,
                        Key::ArrowUp if self.pal_open => self.pal_sel = self.pal_sel.saturating_sub(1),
                        Key::Backspace if self.pal_open => {
                            self.pal_q.pop();
                            self.pal_sel = 0;
                        }
                        Key::Enter if self.pal_open => {
                            let list = self.pal_list();
                            if let Some(&(_, _, _, c)) = list.get(self.pal_sel.min(list.len().saturating_sub(1))) {
                                self.pal_open = false;
                                self.run_cmd(c, ctx, now);
                            }
                        }
                        _ => {}
                    }
                }
                // skip a stray "k" that some platforms send along with Ctrl+K
                Event::Text(t) if self.pal_open && !(opened_now && t.eq_ignore_ascii_case("k")) => {
                    opened_now = false;
                    self.pal_q.push_str(t);
                    self.pal_sel = 0;
                }
                _ => {}
            }
        }
        let n = self.pal_list().len();
        if n > 0 {
            self.pal_sel = self.pal_sel.min(n - 1);
        }
    }

    fn pal_list(&self) -> Vec<(&'static str, &'static str, &'static str, Cmd)> {
        let (agents_only, q) = match self.pal_q.strip_prefix('~') {
            Some(r) => (true, r.trim_start()),
            None => (false, self.pal_q.as_str()),
        };
        let mut all: Vec<(&'static str, &'static str, &'static str, Cmd)> = if agents_only { vec![] } else { CMDS.to_vec() };
        // the mockup's `~` items: each open run, by its question
        all.extend(self.cards.iter().map(|c| (c.q, c.lp, "~", Cmd::Open(c.id))));
        let mut v: Vec<(i32, usize)> = all.iter().enumerate().filter_map(|(i, c)| fuzzy(q, c.0).or_else(|| fuzzy(q, c.1).filter(|_| matches!(c.3, Cmd::Open(_)))).map(|s| (s, i))).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v.into_iter().map(|(_, i)| all[i]).collect()
    }
}

fn rnd01(s: &mut u64) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    (*s >> 40) as f32 / (1u64 << 24) as f32
}

// ---------- painting helpers ----------
/// Emit shapes with scale + rotation about `center` and a translation.
/// egui shapes can't rotate, so we tessellate to meshes and rotate vertices.
fn emit_xf(ctx: &egui::Context, painter: &Painter, shapes: Vec<Shape>, center: Pos2, xf: &Xf) {
    if xf.rot_deg.abs() < 1e-3 && (xf.scale - 1.0).abs() < 1e-4 {
        for mut s in shapes {
            s.translate(xf.translate);
            painter.add(s);
        }
        return;
    }
    let clipped: Vec<ClippedShape> = shapes.into_iter().map(|shape| ClippedShape { clip_rect: Rect::EVERYTHING, shape, transform_after_tessellation: TSTransform::IDENTITY }).collect();
    let prims = ctx.tessellate(clipped, ctx.pixels_per_point());
    let rot = Rot2::from_angle(xf.rot_deg.to_radians());
    for p in prims {
        if let Primitive::Mesh(mut m) = p.primitive {
            for v in &mut m.vertices {
                let d = v.pos - center;
                v.pos = center + xf.translate + rot * (d * xf.scale);
            }
            painter.add(Shape::mesh(m));
        }
    }
}

// ---------- card geometry ----------
struct CardGeom {
    title: Arc<Galley>,
    title_y: f32,
    spark: Rect,
    foot_y: f32,
    gate: Option<(f32, Arc<Galley>, f32, Rect, Rect)>, // line y, text, text y, approve, deny
    h: f32,
}

fn card_geom(p: &Painter, c: &Card, x: f32, y: f32, w: f32) -> CardGeom {
    let title = txt_clip(p, c.q, fm(13.5), FG(), w - 24.0, 2, Some(18.0));
    let title_y = y + 12.0 + 16.0 + 6.0;
    let sy = title_y + title.size().y + 8.0;
    let spark = Rect::from_min_size(pos2(x + 12.0, sy), vec2(w - 24.0, 30.0));
    let foot_y = spark.bottom() + 8.0 + 8.0;
    let mut bottom = foot_y + 8.0;
    let gate = c.gate.map(|g| {
        let line_y = bottom + 8.0;
        let text = txt_clip(p, g, f(12.5), FG(), w - 24.0, 1, None);
        let ty = line_y + 9.0;
        let by = ty + text.size().y + 8.0;
        let aw = if c.approved { 90.0 } else { 71.0 };
        let ap = Rect::from_min_size(pos2(x + 12.0, by), vec2(aw, 26.0));
        let dn = Rect::from_min_size(pos2(ap.right() + 6.0, by), vec2(52.0, 26.0));
        bottom = by + 26.0;
        (line_y, text, ty, ap, dn)
    });
    CardGeom { title, title_y, spark, foot_y, gate, h: bottom + 10.0 - y }
}

struct CardHover {
    card: bool,
    del: bool,
    approve: bool,
    deny: bool,
}

fn card_shapes(p: &Painter, c: &Card, r: Rect, hv: &CardHover, gpu_hist: &VecDeque<f32>, shadow: f32) -> Vec<Shape> {
    let mut out = Vec::with_capacity(32);
    let g = card_geom(p, c, r.left(), r.top(), r.width());
    if shadow > 0.0 {
        let sh = Shadow { offset: [0, (22.0 * shadow) as i8], blur: (50.0 * shadow) as u8, spread: 0, color: Color32::from_black_alpha((0.35 * shadow * 255.0) as u8) };
        out.push(Shape::Rect(sh.as_shape(r, 12)));
    }
    out.push(Shape::Rect(RectShape::new(r, 12, PANE(), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
    let x = r.left();
    let cy = r.top() + 20.0;
    match c.col {
        Col::Working => {
            for i in 0..3 {
                out.push(Shape::circle_filled(pos2(x + 15.0 + i as f32 * 3.6, cy), 1.25, if i == 0 { FG() } else { MUTE() }));
            }
        }
        Col::Needs => icon_shield(&mut out, pos2(x + 19.0, cy), MUTE()),
    }
    let nr = txt(&mut out, p, pos2(x + 33.0, cy), Align2::LEFT_CENTER, c.lp, f(12.0), MUTE());
    let chip = p.layout_no_wrap(c.cli.to_string(), f(10.5), MUTE());
    let chip_r = Rect::from_min_size(pos2(nr.right() + 7.0, cy - 8.0), vec2(chip.size().x + 12.0, 16.0));
    out.push(Shape::Rect(RectShape::filled(chip_r, 5, h(6.0))));
    out.push(Shape::galley(pos2(chip_r.left() + 6.0, cy - chip.size().y / 2.0), chip, MUTE()));
    if hv.card {
        let xr = Rect::from_center_size(pos2(r.right() - 18.0, cy), vec2(20.0, 20.0));
        if hv.del {
            out.push(Shape::Rect(RectShape::filled(xr, 6, h(8.0))));
        }
        let col = if hv.del { BAD() } else { MUTE() };
        let s = Stroke::new(1.3, col);
        out.push(Shape::line_segment([xr.center() + vec2(-3.5, -3.5), xr.center() + vec2(3.5, 3.5)], s));
        out.push(Shape::line_segment([xr.center() + vec2(3.5, -3.5), xr.center() + vec2(-3.5, 3.5)], s));
    } else {
        txt(&mut out, p, pos2(r.right() - 12.0, cy), Align2::RIGHT_CENTER, c.t, f(12.0), MUTE());
    }
    out.push(Shape::galley(pos2(x + 12.0, g.title_y), g.title.clone(), FG()));
    let (scol, live): (Color32, Vec<f32>) = match c.col {
        Col::Working => (C2(), if c.live { gpu_hist.iter().copied().collect::<Vec<f32>>() } else { c.spark.clone() }),
        Col::Needs => (WAIT(), c.spark.clone()),
    };
    spark_shapes(&mut out, g.spark, &live, scol, 0.10);
    let mc = alpha(FG(), 0.8);
    if c.machine == "rosie" {
        icon_cloud(&mut out, pos2(x + 17.5, g.foot_y), mc);
    } else {
        icon_server(&mut out, pos2(x + 17.5, g.foot_y), mc);
    }
    let mr = txt(&mut out, p, pos2(x + 29.0, g.foot_y), Align2::LEFT_CENTER, c.machine, f(12.0), mc);
    let dot = txt(&mut out, p, pos2(mr.right() + 8.0, g.foot_y), Align2::LEFT_CENTER, "·", f(12.0), MUTE());
    let st = txt_clip(p, &c.state, f(12.0), MUTE(), (r.right() - 12.0 - dot.right() - 8.0).max(10.0), 1, None);
    out.push(Shape::galley(pos2(dot.right() + 8.0, g.foot_y - st.size().y / 2.0), st, MUTE()));
    if let Some((ly, text, ty, ap, dn)) = &g.gate {
        out.push(Shape::line_segment([pos2(x + 12.0, *ly), pos2(r.right() - 12.0, *ly)], Stroke::new(1.0, LINE())));
        out.push(Shape::galley(pos2(x + 12.0, *ty), text.clone(), FG()));
        if c.approved {
            out.push(Shape::Rect(RectShape::filled(*ap, 7, OK())));
            icon_check(&mut out, pos2(ap.left() + 16.0, ap.center().y), BG(), 1.5);
            txt(&mut out, p, pos2(ap.left() + 27.0, ap.center().y), Align2::LEFT_CENTER, "Approved", fm(12.0), BG());
        } else {
            let fill = if hv.approve { Color32::from_rgb(0x9b, 0xb4, 0xc0) } else { WAIT() };
            out.push(Shape::Rect(RectShape::filled(*ap, 7, fill)));
            txt(&mut out, p, ap.center(), Align2::CENTER_CENTER, "Approve", fm(12.0), BG());
        }
        out.push(Shape::Rect(RectShape::new(*dn, 7, if hv.deny { h(6.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
        txt(&mut out, p, dn.center(), Align2::CENTER_CENTER, "Deny", fm(12.0), FG());
    }
    out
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
        self.expand_tick(now);
        self.scene_tick(now);
        let term_ok = !self.pal_open && self.view != V::Agents && !self.panes.menu_open() && self.ql.to < 0.5;
        self.handle_keys(&ctx, now);
        if term_ok && !self.pal_open {
            let ev = ctx.input(|i| i.events.clone());
            self.panes.term_input(&ev, now);
        }

        let screen = ctx.content_rect();
        self.screen = screen;
        let live = !self.pal_open;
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
        let area = Rect::from_min_max(pos2(88.0, 46.0), pos2(screen.right() - 10.0, screen.bottom() - 10.0));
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
        self.paint_notices(ui, now);
        self.palette(ui, now);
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
            || !self.pending_approve.is_empty()
            || !self.pending_remove.is_empty()
            || (self.pal_open && now - self.pal_t0 < T_PAL() + 0.05)
            || self.overlay
            || theming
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
        match sc.as_str() {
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
    pub fn take_scene_ptr(&mut self) -> Option<Pos2> {
        self.scene_ptr.take()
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
                "palette_top": self.pal_list().first().map(|c| c.0),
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
        let needs = self.cards.iter().filter(|c| c.col == Col::Needs).count();
        let bc = pos2(ar.right() + 13.0, b2.center().y);
        out.push(Shape::circle_filled(bc, 8.0, MUTE()));
        txt(&mut out, p, bc, Align2::CENTER_CENTER, &needs.to_string(), mono(10.5), BG());
        // crumb: "› loop" in the session view (opacity `fast`, 6 px slide)
        let ck = self.crumb.get(now).clamp(0.0, 1.0);
        if ck > 0.001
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
        // search pill + settings
        let pill = Rect::from_min_size(pos2(screen.right() - 108.0, 9.0), vec2(56.0, 28.0));
        out.push(Shape::Rect(RectShape::filled(pill, 8, h(6.0))));
        out.push(Shape::circle_stroke(pill.left_center() + vec2(16.0, -1.0), 4.5, Stroke::new(1.2, MUTE())));
        out.push(Shape::line_segment([pill.left_center() + vec2(19.3, 2.3), pill.left_center() + vec2(22.0, 5.0)], Stroke::new(1.2, MUTE())));
        txt(&mut out, p, pill.left_center() + vec2(28.0, 0.0), Align2::LEFT_CENTER, "^K", mono(11.0), MUTE());
        let gear = pos2(screen.right() - 28.0, 23.0);
        out.push(Shape::circle_stroke(gear, 6.0, Stroke::new(1.2, MUTE())));
        out.push(Shape::circle_stroke(gear, 2.2, Stroke::new(1.2, MUTE())));
        p.extend(out);
        if live {
            if ui.interact(b1, Id::new("seg1"), Sense::click()).clicked() {
                self.set_view(false, now);
            }
            if ui.interact(b2, Id::new("seg2"), Sense::click()).clicked() {
                self.set_view(true, now);
            }
            if ui.interact(pill, Id::new("pill"), Sense::click()).clicked() {
                self.pal_open = true;
                self.pal_t0 = now;
                self.pal_q.clear();
                self.pal_sel = 0;
            }
        }
    }

    fn board_view(&mut self, ui: &egui::Ui, p: &Painter, area: Rect, now: f64, live: bool, mix: f32) {
        let ctx = ui.ctx().clone();
        let cols = [(Col::Working, "Working", area.left() + 6.0), (Col::Needs, "Needs you", area.left() + 380.0)];
        let w = 352.0;
        let mut out = vec![];
        for (col, name, x) in cols {
            let hy = 62.0;
            let nr = txt(&mut out, p, pos2(x + 6.0, hy), Align2::LEFT_CENTER, name, fm(13.0), MUTE());
            let n = self.cards.iter().filter(|c| c.col == col).count();
            let cr = txt(&mut out, p, pos2(x + w - 10.0, hy), Align2::RIGHT_CENTER, &n.to_string(), mono(11.5), MUTE());
            out.push(Shape::line_segment([pos2(nr.right() + 10.0, hy), pos2(cr.left() - 10.0, hy)], Stroke::new(1.0, LINE())));
        }
        p.extend(out);

        // layout pass: targets, start FLIP tweens on change
        let mut placed: Vec<(usize, Rect)> = vec![];
        for (col, _, x) in cols {
            let mut y = 82.0;
            for (i, c) in self.cards.iter().enumerate().filter(|(_, c)| c.col == col) {
                let g = card_geom(p, c, x, y, w);
                let target = Rect::from_min_size(pos2(x, y), vec2(w, g.h));
                placed.push((i, target));
                y += g.h + 8.0;
            }
        }
        for &(i, target) in &placed {
            self.card_rects.insert(self.cards[i].id, target);
        }
        if let Some(id) = self.pending_open.take() {
            if let Some(&r) = self.card_rects.get(id) {
                self.open_session(id, r, now);
            }
        }
        for &(i, target) in &placed {
            let id = self.cards[i].id;
            match self.anims.get_mut(id) {
                None => {
                    self.anims.insert(id, CardAnim { target, from: target, t0: now, dur: 0.0, kind: AnimKind::Slide });
                }
                Some(a) if a.kind == AnimKind::Enter && a.target == Rect::NOTHING => {
                    a.target = target;
                    a.from = target;
                    a.t0 = now;
                }
                Some(a) => {
                    let moved = (a.target.min - target.min).length() > 0.5 || (a.target.height() - target.height()).abs() > 0.5;
                    if moved {
                        let (cur, _) = a.current(now);
                        let is_moved = self.moved_id == Some(id);
                        *a = CardAnim {
                            target,
                            from: cur,
                            t0: now,
                            dur: if is_moved { T_EXPAND() * 1.3 } else { T_EXPAND() },
                            kind: if is_moved { AnimKind::Moved } else { AnimKind::Slide },
                        };
                        if is_moved {
                            self.moved_id = None;
                        }
                    }
                }
            }
        }

        // interaction + paint
        let fly = {
            let mut f = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("fly")));
            f.multiply_opacity(mix);
            f
        };
        let hover_pos = ctx_hover(ui);
        let screen_h = ctx.content_rect().height();
        let mut actions: Vec<(u8, &'static str, Rect)> = vec![];
        let mut bench_targets = (None, None, None, None);
        for &(i, _) in &placed {
            let c = &self.cards[i];
            if self.ghosts.iter().any(|g| g.card.id == c.id) {
                continue; // the ghost is flying; keep the slot until it's removed
            }
            if self.expand.as_ref().is_some_and(|e| e.card.id == c.id && e.hides_card(now)) {
                continue; // the expander copy is in flight
            }
            let a = self.anims[c.id];
            let (rect, xf) = a.current(now);
            let animating = a.active(now);
            let mut hv = CardHover { card: false, del: false, approve: false, deny: false };
            if live && !animating {
                // a click on the card (not on its buttons, which sit above it) opens the run
                let resp = ui.interact(rect, Id::new(("card", c.id)), Sense::click());
                hv.card = resp.hovered() || hover_pos.is_some_and(|hp| rect.contains(hp));
                if resp.clicked() {
                    actions.push((2, c.id, rect));
                }
                if c.id == "mem" {
                    bench_targets.3 = Some(pos2(rect.left() + 120.0, rect.top() + 44.0));
                }
                let g = card_geom(p, c, rect.left(), rect.top(), rect.width());
                let xr = Rect::from_center_size(pos2(rect.right() - 18.0, rect.top() + 20.0), vec2(20.0, 20.0));
                if hv.card {
                    let xresp = ui.interact(xr, Id::new(("del", c.id)), Sense::click());
                    hv.del = xresp.hovered();
                    if xresp.clicked() {
                        actions.push((1, c.id, rect));
                    }
                }
                if let Some((_, _, _, ap, dn)) = g.gate {
                    let ar = ui.interact(ap, Id::new(("ap", c.id)), Sense::click());
                    hv.approve = ar.hovered();
                    if ar.clicked() {
                        actions.push((0, c.id, rect));
                    }
                    let dr = ui.interact(dn, Id::new(("dn", c.id)), Sense::click());
                    hv.deny = dr.hovered();
                    if c.col == Col::Needs && bench_targets.0.is_none() && !c.approved {
                        bench_targets.0 = Some(ap.center());
                    }
                }
                if c.col == Col::Needs && c.id != "gh" && bench_targets.1.is_none() && c.gate.is_some() && !c.approved {
                    bench_targets.1 = Some(rect.center());
                    bench_targets.2 = Some(xr.center());
                }
            }
            let shapes = card_shapes(p, c, rect, &hv, &self.panes.ms[0].m[0].hist, xf.shadow);
            let center = rect.center();
            if animating && a.kind != AnimKind::Slide {
                let mut fp = fly.clone();
                fp.multiply_opacity(xf.opacity);
                emit_xf(&ctx, &fp, shapes, center, &xf);
            } else {
                p.extend(shapes);
            }
        }
        // ghosts (deleted cards falling)
        for g in &self.ghosts {
            let xf = g.xf(now);
            let hv = CardHover { card: false, del: false, approve: false, deny: false };
            let shapes = card_shapes(p, &g.card, g.rect, &hv, &self.panes.ms[0].m[0].hist, 0.0);
            let mut fp = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("ghost")));
            fp.multiply_opacity(xf.opacity * mix);
            emit_xf(&ctx, &fp, shapes, g.rect.center(), &xf);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((sh, _)) = &self.bench {
            let mut t = sh.targets.lock().unwrap();
            if bench_targets.0.is_some() {
                t.approve = bench_targets.0;
            }
            if bench_targets.1.is_some() {
                t.del_card = bench_targets.1;
                t.del_x = bench_targets.2;
            }
            if bench_targets.3.is_some() {
                t.open_card = bench_targets.3;
            }
        }
        let _ = &bench_targets;
        for (kind, id, rect) in actions {
            match kind {
                0 => self.approve(id, now),
                1 => self.delete(id, rect, now, screen_h),
                _ => self.open_session(id, rect, now),
            }
        }
    }

    /// The mockup's `#expander`: pane-coloured box (12 px radius, 1 px line, soft shadow) whose
    /// rect moves on the spring (`expand`). It holds a copy of the card at the card's width;
    /// opening, the copy fades out (`fast`); closing, it fades in from 45 %. After the move the
    /// whole box fades (`fast`).
    fn paint_expander(&self, ctx: &egui::Context, now: f64) {
        let Some(e) = &self.expand else { return };
        let age = now - e.t0;
        let k = ease(((age / T_EXPAND()) as f32).clamp(0.0, 1.0));
        let r = Rect::from_min_max(e.from.min + (e.to.min - e.from.min) * k, e.from.max + (e.to.max - e.from.max) * k);
        let op = if age < T_EXPAND() { 1.0 } else { (1.0 - (age - T_EXPAND()) / T_FAST()) as f32 }.clamp(0.0, 1.0);
        let clone_op = if e.open { 1.0 - (age / T_FAST()) as f32 } else { ((age - T_EXPAND() * 0.45) / T_FAST()) as f32 }.clamp(0.0, 1.0);
        let mut p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("expander")));
        p.multiply_opacity(op);
        p.add(Shadow { offset: [0, 20], blur: 60, spread: 0, color: Color32::from_black_alpha(64) }.as_shape(r, 12));
        p.add(RectShape::new(r, 12, PANE(), Stroke::new(1.0, LINE()), StrokeKind::Inside));
        if clone_op > 0.001 {
            let card_r = if e.open { e.from } else { e.to };
            let hv = CardHover { card: false, del: false, approve: false, deny: false };
            let mut q = p.with_clip_rect(r.shrink(1.0));
            q.multiply_opacity(clone_op);
            // the copy has no background or border of its own (`#expander .card`)
            let mut shapes = card_shapes(&q, &e.card, Rect::from_min_size(r.min, card_r.size()), &hv, &self.panes.ms[0].m[0].hist, 0.0);
            let _ = shapes.remove(0);
            q.extend(shapes);
        }
    }

    fn paint_notices(&mut self, ui: &egui::Ui, now: f64) {
        let ctx = ui.ctx().clone();
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("notices")));
        let screen = ctx.content_rect();
        let mut y = screen.bottom() - 16.0;
        let mut undo_click = false;
        let mut pane_undo_click = false;
        for n in self.notices.iter().rev() {
            let age = now - n.t0;
            let a_in = ease((age / 0.2) as f32);
            let a_out = (((n.ttl - age) / T_FAST()) as f32).clamp(0.0, 1.0);
            let op = a_in.min(1.0).min(a_out);
            let g = p.layout_no_wrap(n.text.clone(), f(12.5), FG());
            let extra = if n.undo || n.pane_undo { 62.0 } else { 0.0 } + if n.check { 20.0 } else { 0.0 };
            let r = Rect::from_min_size(pos2(16.0, y - 40.0 + 4.0 * (1.0 - a_out)), vec2(g.size().x + 24.0 + extra, 40.0));
            let mut pp = p.clone();
            pp.multiply_opacity(op);
            pp.add(Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(64) }.as_shape(r, 12));
            pp.add(RectShape::new(r, 12, SIDE(), Stroke::new(1.0, LINE()), StrokeKind::Inside));
            let mut tx = r.left() + 12.0;
            if n.check {
                let mut o = vec![];
                icon_check(&mut o, pos2(tx + 6.0, r.center().y), OK(), 1.4);
                pp.extend(o);
                tx += 20.0;
            }
            pp.galley(pos2(tx, r.center().y - g.size().y / 2.0), g.clone(), FG());
            if n.undo || n.pane_undo {
                let br = Rect::from_min_size(pos2(r.right() - 62.0, r.center().y - 13.0), vec2(54.0, 26.0));
                pp.add(RectShape::new(br, 7, Color32::TRANSPARENT, Stroke::new(1.0, LINE()), StrokeKind::Inside));
                pp.text(br.center(), Align2::CENTER_CENTER, "Undo", fm(12.0), FG());
                let clicked = ctx.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|q| br.contains(q)));
                if clicked {
                    if n.pane_undo {
                        pane_undo_click = true;
                    } else {
                        undo_click = true;
                    }
                }
            }
            y -= 48.0;
        }
        if undo_click {
            self.do_undo(now);
        }
        if pane_undo_click {
            self.panes.undo_close(now);
            self.notices.retain(|n| !n.pane_undo);
        }
    }

    fn palette(&mut self, ui: &egui::Ui, now: f64) {
        if !self.pal_open {
            return;
        }
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let age = now - self.pal_t0;
        let k = ((age / T_PAL()) as f32).clamp(0.0, 1.0);
        let rise = 4.0 * (1.0 - ease(k));
        let mut p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("palette")));
        p.multiply_opacity(k);
        let list = self.pal_list();
        let row_h = 49.0;
        let rows = list.len().min(8) as f32;
        let w = 600.0f32.min(screen.width() - 32.0);
        let hgt = 48.0 + 12.0 + rows.max(1.0) * row_h + 33.0;
        let r = Rect::from_min_size(pos2(screen.center().x - w / 2.0, 126.0 + rise), vec2(w, hgt));
        p.add(Shadow { offset: [0, 20], blur: 60, spread: 0, color: Color32::from_black_alpha(90) }.as_shape(r, 14));
        p.add(RectShape::new(r, 14, alpha(SIDE(), 0.96), Stroke::new(1.0, LINE()), StrokeKind::Inside));
        let iy = r.top() + 24.0;
        if self.pal_q.is_empty() {
            p.text(pos2(r.left() + 14.0, iy), Align2::LEFT_CENTER, "Search actions, ~agents, @machines, settings", f(15.0), MUTE());
        } else {
            let tr = p.text(pos2(r.left() + 14.0, iy), Align2::LEFT_CENTER, &self.pal_q, f(15.0), FG());
            if (now * 2.0) as i64 % 2 == 0 {
                p.rect_filled(Rect::from_min_size(pos2(tr.right() + 1.0, iy - 9.0), vec2(1.5, 18.0)), 0, FOCUS());
            }
        }
        p.line_segment([pos2(r.left(), r.top() + 48.0), pos2(r.right(), r.top() + 48.0)], Stroke::new(1.0, LINE()));
        let mut click: Option<usize> = None;
        let (clicked, ipos) = ctx.input(|i| (i.pointer.primary_clicked(), i.pointer.interact_pos()));
        let hover = ctx_hover(ui);
        for (i, (title, id, sc, _)) in list.iter().take(8).enumerate() {
            let rr = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 54.0 + i as f32 * row_h), vec2(w - 12.0, row_h - 1.0));
            if hover.is_some_and(|q| rr.contains(q)) && ctx.input(|i| i.pointer.delta().length() > 0.0) {
                self.pal_sel = i;
            }
            if i == self.pal_sel {
                p.rect_filled(rr, 8, h(8.0));
            }
            if clicked && ipos.is_some_and(|q| rr.contains(q)) {
                click = Some(i);
            }
            let ic = pos2(rr.left() + 18.0, rr.center().y);
            p.circle_stroke(ic, 5.0, Stroke::new(1.1, MUTE()));
            p.text(pos2(rr.left() + 36.0, rr.top() + 15.0), Align2::LEFT_CENTER, title, f(13.0), FG());
            let sub = if matches!(list[i].3, Cmd::Open(_)) { format!("agent · {id}") } else { id.to_string() };
            p.text(pos2(rr.left() + 36.0, rr.top() + 33.0), Align2::LEFT_CENTER, sub, mono(11.0), MUTE());
            if !sc.is_empty() {
                p.text(pos2(rr.right() - 10.0, rr.center().y), Align2::RIGHT_CENTER, sc, mono(11.0), MUTE());
            }
        }
        if list.is_empty() {
            p.text(pos2(r.left() + 20.0, r.top() + 54.0 + row_h / 2.0), Align2::LEFT_CENTER, "No matching actions", f(13.0), MUTE());
        }
        let fy = r.bottom() - 16.0;
        p.line_segment([pos2(r.left(), r.bottom() - 33.0), pos2(r.right(), r.bottom() - 33.0)], Stroke::new(1.0, LINE()));
        p.text(pos2(r.left() + 14.0, fy), Align2::LEFT_CENTER, "↑↓ move   ↵ run   esc close", f(11.5), MUTE());
        if let Some(res) = &self.pan_result {
            p.text(pos2(r.right() - 14.0, fy), Align2::RIGHT_CENTER, res, mono(10.0), MUTE());
        }
        if let Some(i) = click {
            let c = list[i].3;
            self.pal_open = false;
            self.run_cmd(c, &ctx, now);
        } else if clicked && ipos.is_some_and(|q| !r.contains(q)) && age > 0.05 {
            self.pal_open = false;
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
