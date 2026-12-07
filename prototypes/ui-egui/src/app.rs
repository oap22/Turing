//! The slice: top bar, machine bar, Panes view (Health + 10M chart),
//! Agents board (approve FLIP, delete bounce-and-fall, undo), Ctrl+K palette,
//! F12 perf overlay. Everything is painted by hand with egui's Painter so it
//! can follow the mockup; egui widgets are only used for hit testing.

use crate::anim::{Tween, cubic_bezier, ease, lerp};
use crate::chart::{self, Series};
use egui::emath::{Rot2, TSTransform};
use egui::epaint::{ClippedShape, Primitive, RectShape, Shadow};
use egui::text::LayoutJob;
use egui::{
    Align2, Color32, CornerRadius, Event, FontFamily, FontId, Galley, Id, Key, LayerId, Mesh, Order, Painter, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, TextFormat, Vec2, pos2, vec2,
};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use web_time::Instant;

// ---------- theme (Kanagawa Dragon, from the mockup's computed CSS) ----------
const BG: Color32 = Color32::from_rgb(0x0e, 0x0d, 0x0d);
const SIDE: Color32 = Color32::from_rgb(0x11, 0x0f, 0x0f);
const PANE: Color32 = Color32::from_rgb(0x1e, 0x1c, 0x1c);
const LINE: Color32 = Color32::from_rgb(0x2f, 0x2d, 0x2d);
const FG: Color32 = Color32::from_rgb(0xc5, 0xc9, 0xc5);
const MUTE: Color32 = Color32::from_rgb(0x83, 0x86, 0x83);
const FOCUS: Color32 = Color32::from_rgb(0xc8, 0xc0, 0x93);
const OK: Color32 = Color32::from_rgb(0x8a, 0x9a, 0x7b);
const RUN: Color32 = Color32::from_rgb(0xc4, 0xb2, 0x8a);
const BAD: Color32 = Color32::from_rgb(0xc4, 0x74, 0x6e);
const WAIT: Color32 = Color32::from_rgb(0x8b, 0xa4, 0xb0);
const SERIES: [Color32; 6] = [
    Color32::from_rgb(0x8b, 0xa4, 0xb0),
    Color32::from_rgb(0xc4, 0xb2, 0x8a),
    Color32::from_rgb(0xa2, 0x92, 0xa3),
    Color32::from_rgb(0x8e, 0xa4, 0xa2),
    Color32::from_rgb(0x8a, 0x9a, 0x7b),
    Color32::from_rgb(0xc4, 0x74, 0x6e),
];

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0).round() as u8)
}
fn h(p: f32) -> Color32 {
    alpha(FG, p / 100.0)
}

fn f(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
fn fm(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("med".into()))
}
fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

// mockup durations (ms -> s)
const T_FAST: f64 = 0.160;
const T_FOCUS: f64 = 0.120;
const T_PAL: f64 = 0.100;
const T_VIEW: f64 = 0.220;
const T_EXPAND: f64 = 0.480;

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
}

impl Args {
    pub fn parse(v: Vec<String>) -> Self {
        let mut a = Args { renderer: "glow".into(), shot_frames: 90, ..Default::default() };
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
const GHOST_D: f64 = T_EXPAND * 2.2;

impl Ghost {
    fn xf(&self, now: f64) -> Xf {
        let p = (((now - self.t0) / GHOST_D) as f32).clamp(0.0, 1.0);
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

struct Notice {
    text: String,
    t0: f64,
    ttl: f64,
    undo: bool,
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
}
const CMDS: &[(&str, &str, &str, Cmd)] = &[
    ("Switch to Panes", "view.panes", "Ctrl 1", Cmd::Panes),
    ("Switch to Agents", "view.agents", "Ctrl 2", Cmd::Agents),
    ("Toggle perf overlay", "perf.overlay", "F12", Cmd::Overlay),
    ("Reset board", "board.reset", "", Cmd::ResetBoard),
    ("Reset chart view", "chart.reset", "Double-click", Cmd::ResetChart),
    ("Focus next pane", "pane.focus.next", "Ctrl Alt →", Cmd::FocusNext),
    ("Run chart pan benchmark", "bench.chart.pan", "", Cmd::PanBench),
    ("Undo delete", "board.undo", "Ctrl Z", Cmd::Undo),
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
    agents: bool,
    view_mix: Tween,
    seg: (Tween, Tween),
    focus: usize,
    focus_op: [Tween; 2],
    // health
    rng: u64,
    last_tick: f64,
    vals: [f32; 4], // gpu %, mem GB, temp C, power W
    hist: [VecDeque<f32>; 4],
    // chart
    series: Series,
    cview: chart::View,
    scratch: chart::Scratch,
    chart_changed: bool,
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
        println!("renderer backend: {backend}");
        println!("adapter: {adapter}");
        let t = Instant::now();
        let series = Series::generate(chart::N);
        let load_ms = t.elapsed().as_secs_f64() * 1000.0;
        println!("generated {} points + LOD pyramid in {:.0} ms", chart::N, load_ms);

        let mut hist: [VecDeque<f32>; 4] = Default::default();
        let vals = [77.0, 60.0, 68.0, 86.0];
        let mut rng = 0x1234_5678_9abc_def1u64;
        for (i, hq) in hist.iter_mut().enumerate() {
            let mut v = vals[i];
            for _ in 0..120 {
                v = walk(&mut rng, v, i);
                hq.push_back(v);
            }
        }
        let agents = args.agents;
        let overlay = args.overlay;
        let mut app = Self {
            agents,
            view_mix: Tween { spring: false, ..Tween::fixed(if agents { 1.0 } else { 0.0 }) },
            seg: (Tween::fixed(0.0), Tween::fixed(0.0)),
            focus: 0,
            focus_op: [Tween { spring: false, ..Tween::fixed(1.0) }, Tween { spring: false, ..Tween::fixed(0.5) }],
            rng,
            last_tick: 0.0,
            vals,
            hist,
            series,
            cview: chart::View::full(),
            scratch: Default::default(),
            chart_changed: false,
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

    fn set_view(&mut self, agents: bool, now: f64) {
        if self.agents == agents {
            return;
        }
        self.agents = agents;
        self.view_mix.set(if agents { 1.0 } else { 0.0 }, now, T_VIEW);
    }

    fn set_focus(&mut self, i: usize, now: f64) {
        self.focus = i;
        for k in 0..2 {
            self.focus_op[k].set(if k == i { 1.0 } else { 0.5 }, now, T_FOCUS);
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
                self.cview = chart::View::full();
                self.chart_changed = true;
            }
            Cmd::FocusNext => {
                self.set_view(false, now);
                let n = (self.focus + 1) % 2;
                self.set_focus(n, now);
            }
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
            self.anims.insert(id, CardAnim { target: Rect::NOTHING, from: Rect::NOTHING, t0: now, dur: T_EXPAND, kind: AnimKind::Enter });
            self.notices.retain(|n| !n.undo);
        }
    }

    fn approve(&mut self, id: &'static str, now: f64) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            if c.approved {
                return;
            }
            c.approved = true;
            self.pending_approve.push((now + T_FAST + 0.180, id));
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
        self.pending_remove.push((now + GHOST_D * 0.24, id));
        self.undo = Some((card.clone(), idx));
        self.notices.retain(|n| !n.undo);
        let q: String = card.q.chars().take(36).collect();
        self.notices.push(Notice { text: format!("Deleted “{q}” · loop.delete"), t0: now, ttl: 5.0, undo: true, check: false });
    }

    fn tick_data(&mut self, now: f64) {
        if self.last_tick == 0.0 {
            self.last_tick = now;
        }
        let mut n = 0;
        while now - self.last_tick >= 0.1 && n < 5 {
            self.last_tick += 0.1;
            n += 1;
            for i in 0..4 {
                let v = walk(&mut self.rng, self.vals[i], i);
                self.vals[i] = v;
                self.hist[i].push_back(v);
                if self.hist[i].len() > 120 {
                    self.hist[i].pop_front();
                }
            }
        }
        if now - self.last_tick > 1.0 {
            self.last_tick = now;
        }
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
                self.notices.push(Notice { text: "Approved · loop.gate.approve".into(), t0: now, ttl: 3.0, undo: false, check: true });
            }
        }
        let rem: Vec<&'static str> = self.pending_remove.iter().filter(|(t, _)| *t <= now).map(|(_, id)| *id).collect();
        self.pending_remove.retain(|(t, _)| *t > now);
        for id in rem {
            self.cards.retain(|c| c.id != id);
            self.anims.remove(id);
        }
        self.ghosts.retain(|g| now - g.t0 < GHOST_D);
        self.notices.retain(|n| now - n.t0 < n.ttl);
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
                        Key::Num1 if cmd => self.set_view(false, now),
                        Key::Num2 if cmd => self.set_view(true, now),
                        Key::Z if cmd => self.do_undo(now),
                        Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown if cmd && modifiers.alt => {
                            if !self.agents {
                                let n = match key {
                                    Key::ArrowLeft | Key::ArrowUp => 0,
                                    _ => 1,
                                };
                                self.set_focus(n, now);
                            }
                        }
                        Key::Escape if self.pal_open => self.pal_open = false,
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
        let mut v: Vec<(i32, usize)> = CMDS.iter().enumerate().filter_map(|(i, c)| fuzzy(&self.pal_q, c.0).map(|s| (s, i))).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v.into_iter().map(|(_, i)| CMDS[i]).collect()
    }
}

fn rnd01(s: &mut u64) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    (*s >> 40) as f32 / (1u64 << 24) as f32
}

fn walk(rng: &mut u64, v: f32, i: usize) -> f32 {
    let (lo, hi, step) = [(55.0, 96.0, 2.0), (52.0, 66.0, 0.4), (60.0, 76.0, 0.35), (70.0, 98.0, 1.5)][i];
    let r = rnd01(rng) * 2.0 - 1.0;
    let mid = (lo + hi) * 0.5;
    (v + r * step + (mid - v) * 0.02).clamp(lo, hi)
}

// ---------- painting helpers ----------
fn txt(out: &mut Vec<Shape>, p: &Painter, pos: Pos2, anchor: Align2, s: &str, font: FontId, col: Color32) -> Rect {
    let g = p.layout_no_wrap(s.to_string(), font, col);
    let r = anchor.anchor_size(pos, g.size());
    out.push(Shape::galley(r.min, g, col));
    r
}

fn txt_clip(p: &Painter, s: &str, font: FontId, col: Color32, width: f32, rows: usize, line_h: Option<f32>) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(s.to_string(), TextFormat { font_id: font, color: col, line_height: line_h, ..Default::default() });
    job.wrap.max_width = width;
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('…');
    if rows == 1 {
        job.wrap.break_anywhere = true;
    }
    p.layout_job(job)
}

fn spark_shapes(out: &mut Vec<Shape>, r: Rect, vals: &[f32], col: Color32, fill_a: f32) {
    if vals.len() < 2 {
        return;
    }
    let (lo, hi) = vals.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = (hi - lo).max(1e-6);
    let n = vals.len();
    let pts: Vec<Pos2> = vals
        .iter()
        .enumerate()
        .map(|(i, &v)| pos2(r.left() + r.width() * i as f32 / (n - 1) as f32, r.bottom() - 2.0 - (v - lo) / span * (r.height() - 4.0)))
        .collect();
    let mut m = Mesh::default();
    let fc = alpha(col, fill_a);
    for (i, p) in pts.iter().enumerate() {
        m.colored_vertex(*p, fc);
        m.colored_vertex(pos2(p.x, r.bottom()), fc);
        if i > 0 {
            let b = (i as u32) * 2;
            m.add_triangle(b - 2, b - 1, b);
            m.add_triangle(b - 1, b + 1, b);
        }
    }
    out.push(Shape::mesh(m));
    out.push(Shape::line(pts, Stroke::new(1.25, alpha(col, 0.85))));
}

fn icon_server(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c - vec2(0.0, 2.6), vec2(11.0, 4.6)), 1.2, s, StrokeKind::Middle)));
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c + vec2(0.0, 2.6), vec2(11.0, 4.6)), 1.2, s, StrokeKind::Middle)));
}
fn icon_cloud(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    let pts: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 24.0);
            c + vec2(-5.5 * a.cos(), 2.5 - 5.0 * a.sin())
        })
        .collect();
    out.push(Shape::line(pts, s));
    out.push(Shape::line_segment([c + vec2(-5.5, 2.5), c + vec2(5.5, 2.5)], s));
}
fn icon_shield(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let p = |x: f32, y: f32| c + vec2(x, y);
    out.push(Shape::closed_line(vec![p(0.0, -6.0), p(5.0, -4.0), p(5.0, 0.5), p(0.0, 6.0), p(-5.0, 0.5), p(-5.0, -4.0)], Stroke::new(1.1, col)));
}
fn icon_check(out: &mut Vec<Shape>, c: Pos2, col: Color32, w: f32) {
    out.push(Shape::line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.2, 2.8), c + vec2(4.0, -3.0)], Stroke::new(w, col)));
}
fn ring(out: &mut Vec<Shape>, c: Pos2, r: f32, frac: f32, col: Color32, track: Color32, w: f32) {
    out.push(Shape::circle_stroke(c, r, Stroke::new(w, track)));
    let n = 96;
    let pts: Vec<Pos2> = (0..=((n as f32 * frac) as usize).max(1))
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (i as f32 / n as f32).min(frac);
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    out.push(Shape::line(pts, Stroke::new(w, col)));
}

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
    let title = txt_clip(p, c.q, fm(13.5), FG, w - 24.0, 2, Some(18.0));
    let title_y = y + 12.0 + 16.0 + 6.0;
    let sy = title_y + title.size().y + 8.0;
    let spark = Rect::from_min_size(pos2(x + 12.0, sy), vec2(w - 24.0, 30.0));
    let foot_y = spark.bottom() + 8.0 + 8.0;
    let mut bottom = foot_y + 8.0;
    let gate = c.gate.map(|g| {
        let line_y = bottom + 8.0;
        let text = txt_clip(p, g, f(12.5), FG, w - 24.0, 1, None);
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
    out.push(Shape::Rect(RectShape::new(r, 12, PANE, Stroke::new(1.0, LINE), StrokeKind::Inside)));
    let x = r.left();
    let cy = r.top() + 20.0;
    match c.col {
        Col::Working => {
            for i in 0..3 {
                out.push(Shape::circle_filled(pos2(x + 15.0 + i as f32 * 3.6, cy), 1.25, if i == 0 { FG } else { MUTE }));
            }
        }
        Col::Needs => icon_shield(&mut out, pos2(x + 19.0, cy), MUTE),
    }
    let nr = txt(&mut out, p, pos2(x + 33.0, cy), Align2::LEFT_CENTER, c.lp, f(12.0), MUTE);
    let chip = p.layout_no_wrap(c.cli.to_string(), f(10.5), MUTE);
    let chip_r = Rect::from_min_size(pos2(nr.right() + 7.0, cy - 8.0), vec2(chip.size().x + 12.0, 16.0));
    out.push(Shape::Rect(RectShape::filled(chip_r, 5, h(6.0))));
    out.push(Shape::galley(pos2(chip_r.left() + 6.0, cy - chip.size().y / 2.0), chip, MUTE));
    if hv.card {
        let xr = Rect::from_center_size(pos2(r.right() - 18.0, cy), vec2(20.0, 20.0));
        if hv.del {
            out.push(Shape::Rect(RectShape::filled(xr, 6, h(8.0))));
        }
        let col = if hv.del { BAD } else { MUTE };
        let s = Stroke::new(1.3, col);
        out.push(Shape::line_segment([xr.center() + vec2(-3.5, -3.5), xr.center() + vec2(3.5, 3.5)], s));
        out.push(Shape::line_segment([xr.center() + vec2(3.5, -3.5), xr.center() + vec2(-3.5, 3.5)], s));
    } else {
        txt(&mut out, p, pos2(r.right() - 12.0, cy), Align2::RIGHT_CENTER, c.t, f(12.0), MUTE);
    }
    out.push(Shape::galley(pos2(x + 12.0, g.title_y), g.title.clone(), FG));
    let (scol, live): (Color32, Vec<f32>) = match c.col {
        Col::Working => (SERIES[2], if c.live { gpu_hist.iter().copied().collect::<Vec<f32>>().chunks(6).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect() } else { c.spark.clone() }),
        Col::Needs => (SERIES[0], c.spark.clone()),
    };
    spark_shapes(&mut out, g.spark, &live, scol, 0.10);
    let mc = alpha(FG, 0.8);
    if c.machine == "rosie" {
        icon_cloud(&mut out, pos2(x + 17.5, g.foot_y), mc);
    } else {
        icon_server(&mut out, pos2(x + 17.5, g.foot_y), mc);
    }
    let mr = txt(&mut out, p, pos2(x + 29.0, g.foot_y), Align2::LEFT_CENTER, c.machine, f(12.0), mc);
    let dot = txt(&mut out, p, pos2(mr.right() + 8.0, g.foot_y), Align2::LEFT_CENTER, "·", f(12.0), MUTE);
    let st = txt_clip(p, &c.state, f(12.0), MUTE, (r.right() - 12.0 - dot.right() - 8.0).max(10.0), 1, None);
    out.push(Shape::galley(pos2(dot.right() + 8.0, g.foot_y - st.size().y / 2.0), st, MUTE));
    if let Some((ly, text, ty, ap, dn)) = &g.gate {
        out.push(Shape::line_segment([pos2(x + 12.0, *ly), pos2(r.right() - 12.0, *ly)], Stroke::new(1.0, LINE)));
        out.push(Shape::galley(pos2(x + 12.0, *ty), text.clone(), FG));
        if c.approved {
            out.push(Shape::Rect(RectShape::filled(*ap, 7, OK)));
            icon_check(&mut out, pos2(ap.left() + 16.0, ap.center().y), BG, 1.5);
            txt(&mut out, p, pos2(ap.left() + 27.0, ap.center().y), Align2::LEFT_CENTER, "Approved", fm(12.0), BG);
        } else {
            let fill = if hv.approve { Color32::from_rgb(0x9b, 0xb4, 0xc0) } else { WAIT };
            out.push(Shape::Rect(RectShape::filled(*ap, 7, fill)));
            txt(&mut out, p, ap.center(), Align2::CENTER_CENTER, "Approve", fm(12.0), BG);
        }
        out.push(Shape::Rect(RectShape::new(*dn, 7, if hv.deny { h(6.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE), StrokeKind::Inside)));
        txt(&mut out, p, dn.center(), Align2::CENTER_CENTER, "Deny", fm(12.0), FG);
    }
    out
}

// ---------- the frame ----------
impl eframe::App for App {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(BG).to_array()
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
                let needs_change = matches!(e, Event::PointerMoved(_) | Event::MouseWheel { .. }) && phase == 2;
                self.pending.push((t, needs_change));
                raw.events.push(e);
            }
        }
        if self.frames.len() > 200_000 {
            self.frames.drain(..100_000);
        }
        self.frames.push(crate::FrameRecT { start, cpu_ms: f64::NAN, phase, reflected: vec![] });
        if real {
            self.real_input_frame.push(self.frames.len() - 1);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Self::now(&ctx);
        self.frame_no += 1;
        // previous frame's CPU time (eframe reports it one frame late)
        if let Some(cpu) = frame.info().cpu_usage {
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
        self.tick_data(now);
        self.process_timers(now);
        self.handle_keys(&ctx, now);

        let screen = ctx.content_rect();
        let live = !self.pal_open;
        let painter = ui.painter().clone();
        painter.rect_filled(screen, 0, BG);

        self.top_bar(ui, &painter, screen, now, live);
        self.machine_bar(ui, &painter, screen);

        let mix = self.view_mix.get(now);
        let area = Rect::from_min_max(pos2(88.0, 46.0), pos2(screen.right() - 10.0, screen.bottom() - 10.0));
        if mix < 0.999 {
            let mut p = painter.clone();
            p.multiply_opacity(1.0 - mix);
            self.panes_view(ui, &p, area, now, live && !self.agents);
        }
        if mix > 0.001 {
            let mut p = painter.clone();
            p.multiply_opacity(mix);
            self.board_view(ui, &p, area, now, live && self.agents, mix);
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

        self.bench_tick(&ctx);
        self.screenshot_tick(&ctx);

        // repaint policy: on demand, continuous while anything moves
        let animating = self.view_mix.active(now)
            || self.seg.0.active(now)
            || self.focus_op.iter().any(|t| t.active(now))
            || self.anims.values().any(|a| a.active(now))
            || !self.ghosts.is_empty()
            || !self.pending_approve.is_empty()
            || !self.pending_remove.is_empty()
            || (self.pal_open && now - self.pal_t0 < T_PAL + 0.05)
            || self.overlay
            || self.bench_active()
            || self.args.screenshot.is_some();
        if animating {
            ctx.request_repaint();
        } else {
            let next = (self.last_tick + 0.1 - now).max(0.0);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(next));
        }
    }
}

impl App {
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
            let platform = if cfg!(windows) {
                "windows-arm64"
            } else if std::env::var("WSL_DISTRO_NAME").is_ok() {
                "linux-wslg"
            } else {
                "linux"
            };
            let idle = *sh.idle_rss_mb.lock().unwrap();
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
                "chart_view": [self.cview.x0, self.cview.x1],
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
        let (tx, tw) = if self.agents { (b2.left(), b2.width()) } else { (b1.left(), b1.width()) };
        if self.seg.0.dur == 0.0 && self.seg.0.to == 0.0 {
            self.seg = (Tween::fixed(tx), Tween::fixed(tw));
        }
        self.seg.0.set(tx, now, T_FAST);
        self.seg.1.set(tw, now, T_FAST);
        let thumb = Rect::from_min_size(pos2(self.seg.0.get(now), b1.top()), vec2(self.seg.1.get(now), 26.0));
        out.push(Shape::Rect(RectShape::new(thumb, 7, PANE, Stroke::new(1.0, LINE), StrokeKind::Inside)));
        txt(&mut out, p, b1.center(), Align2::CENTER_CENTER, "Panes", fm(13.0), if self.agents { MUTE } else { FG });
        let ar = txt(&mut out, p, pos2(b2.left() + 12.0, b2.center().y), Align2::LEFT_CENTER, "Agents", fm(13.0), if self.agents { FG } else { MUTE });
        let needs = self.cards.iter().filter(|c| c.col == Col::Needs).count();
        let bc = pos2(ar.right() + 13.0, b2.center().y);
        out.push(Shape::circle_filled(bc, 8.0, MUTE));
        txt(&mut out, p, bc, Align2::CENTER_CENTER, &needs.to_string(), mono(10.5), BG);
        // search pill + settings
        let pill = Rect::from_min_size(pos2(screen.right() - 108.0, 9.0), vec2(56.0, 28.0));
        out.push(Shape::Rect(RectShape::filled(pill, 8, h(6.0))));
        out.push(Shape::circle_stroke(pill.left_center() + vec2(16.0, -1.0), 4.5, Stroke::new(1.2, MUTE)));
        out.push(Shape::line_segment([pill.left_center() + vec2(19.3, 2.3), pill.left_center() + vec2(22.0, 5.0)], Stroke::new(1.2, MUTE)));
        txt(&mut out, p, pill.left_center() + vec2(28.0, 0.0), Align2::LEFT_CENTER, "^K", mono(11.0), MUTE);
        let gear = pos2(screen.right() - 28.0, 23.0);
        out.push(Shape::circle_stroke(gear, 6.0, Stroke::new(1.2, MUTE)));
        out.push(Shape::circle_stroke(gear, 2.2, Stroke::new(1.2, MUTE)));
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

    fn machine_bar(&mut self, _ui: &egui::Ui, p: &Painter, screen: Rect) {
        let mut out = vec![];
        let all = Rect::from_min_size(pos2(14.0, 50.0), vec2(60.0, 62.0));
        out.push(Shape::Rect(RectShape::filled(all, 10, h(6.0))));
        let c = pos2(44.0, 74.0);
        for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
            out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c + vec2(dx, dy), vec2(5.0, 5.0)), 1.2, Stroke::new(1.1, FG), StrokeKind::Middle)));
        }
        txt(&mut out, p, pos2(44.0, 91.0), Align2::CENTER_CENTER, "All", f(11.0), FG);
        out.push(Shape::line_segment([pos2(24.0, 120.0), pos2(64.0, 120.0)], Stroke::new(1.0, LINE)));
        icon_server(&mut out, pos2(44.0, 141.0), MUTE);
        out.push(Shape::circle_filled(pos2(62.0, 135.0), 2.5, OK));
        txt(&mut out, p, pos2(44.0, 158.0), Align2::CENTER_CENTER, "cthulhu", f(11.0), FG);
        txt(&mut out, p, pos2(44.0, 175.0), Align2::CENTER_CENTER, &format!("{:.0}%", self.vals[0]), mono(10.5), MUTE);
        let plus = pos2(44.0, screen.bottom() - 34.0);
        out.push(Shape::line_segment([plus - vec2(5.5, 0.0), plus + vec2(5.5, 0.0)], Stroke::new(1.2, MUTE)));
        out.push(Shape::line_segment([plus - vec2(0.0, 5.5), plus + vec2(0.0, 5.5)], Stroke::new(1.2, MUTE)));
        p.extend(out);
    }

    fn pane_frame(&self, p: &Painter, r: Rect, i: usize, now: f64) -> Painter {
        let mut pp = p.clone();
        pp.multiply_opacity(self.focus_op[i].get(now));
        pp.add(RectShape::new(r, 12, PANE, Stroke::new(1.0, LINE), StrokeKind::Inside));
        // focus edge, 1.5 px on the outer edge, fades with focus
        let fo = ((self.focus_op[i].get(now) - 0.5) * 2.0).clamp(0.0, 1.0);
        if fo > 0.0 {
            p.add(RectShape::stroke(r, 12, Stroke::new(1.5, alpha(FOCUS, fo)), StrokeKind::Outside));
        }
        pp
    }

    fn panes_view(&mut self, ui: &egui::Ui, p: &Painter, area: Rect, now: f64, live: bool) {
        let mut out = vec![];
        // section header
        let hy = 62.0;
        icon_server(&mut out, pos2(area.left() + 19.0, hy), FG);
        let nr = txt(&mut out, p, pos2(area.left() + 36.0, hy), Align2::LEFT_CENTER, "cthulhu", fm(13.0), FG);
        out.push(Shape::circle_filled(pos2(nr.right() + 9.0, hy), 3.0, OK));
        let ch = pos2(nr.right() + 24.0, hy);
        out.push(Shape::line(vec![ch + vec2(-3.0, -1.5), ch + vec2(0.0, 1.5), ch + vec2(3.0, -1.5)], Stroke::new(1.1, MUTE)));
        txt(&mut out, p, pos2(nr.right() + 42.0, hy), Align2::LEFT_CENTER, &format!("GPU {:.0}%", self.vals[0]), mono(12.0), MUTE);
        p.extend(out);

        let top = area.top() + 34.0;
        let hr = Rect::from_min_max(pos2(area.left(), top), pos2(area.left() + 480.0, area.bottom()));
        let cr = Rect::from_min_max(pos2(hr.right() + 10.0, top), pos2(area.right(), area.bottom()));

        if live {
            let r = ui.interact(hr, Id::new("health"), Sense::click());
            if r.clicked() {
                self.set_focus(0, now);
            }
        }
        let hp = self.pane_frame(p, hr, 0, now);
        self.health(&hp, hr);

        // chart interaction
        let plot = Rect::from_min_max(pos2(cr.left() + 56.0, cr.top() + 44.0), pos2(cr.right() - 18.0, cr.bottom() - 34.0));
        if live {
            let resp = ui.interact(cr, Id::new("chart"), Sense::click_and_drag());
            if resp.clicked() || resp.drag_started() {
                self.set_focus(1, now);
            }
            let before = self.cview;
            if resp.dragged() {
                let d = resp.drag_delta();
                if d.x != 0.0 {
                    self.cview.pan_px(d.x, plot.width());
                }
            }
            if resp.double_clicked() {
                self.cview = chart::View::full();
            }
            // wheel: read raw events so zoom applies in the same frame (no smoothing)
            if let Some(hp) = ctx_hover(ui)
                && cr.contains(hp)
            {
                let wheel: f32 = ui.ctx().input(|i| {
                    i.events
                        .iter()
                        .map(|e| match e {
                            Event::MouseWheel { delta, unit, .. } => {
                                let k = match unit {
                                    egui::MouseWheelUnit::Line => 40.0,
                                    egui::MouseWheelUnit::Page => 400.0,
                                    _ => 1.0,
                                };
                                delta.y * k
                            }
                            _ => 0.0,
                        })
                        .sum()
                });
                if wheel != 0.0 {
                    let frac = ((hp.x - plot.left()) / plot.width()).clamp(0.0, 1.0) as f64;
                    self.cview.zoom_about((-wheel as f64 * 0.003).exp(), frac);
                }
            }
            if self.cview != before {
                self.chart_changed = true;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some((sh, _)) = &self.bench {
                sh.targets.lock().unwrap().chart = Some(plot.center());
            }
        }
        let cp = self.pane_frame(p, cr, 1, now);
        let mut out = vec![];
        let hy = cr.top() + 15.0;
        // header: tiny chart icon + title
        out.push(Shape::line(vec![pos2(cr.left() + 13.0, hy + 4.0), pos2(cr.left() + 17.0, hy - 1.0), pos2(cr.left() + 20.0, hy + 2.0), pos2(cr.left() + 25.0, hy - 4.0)], Stroke::new(1.1, MUTE)));
        txt(&mut out, &cp, pos2(cr.left() + 33.0, hy), Align2::LEFT_CENTER, "Chart", f(13.0), FG);
        let span = self.cview.x1 - self.cview.x0;
        txt(
            &mut out,
            &cp,
            pos2(cr.right() - 14.0, hy),
            Align2::RIGHT_CENTER,
            &format!("loss · 10,000,000 points · showing {}", commas(span.min(chart::N as f64))),
            mono(11.0),
            MUTE,
        );
        cp.extend(out);
        let style = chart::Style { line: SERIES[0], grid: LINE, text: MUTE, font: mono(10.5) };
        let ppp = ui.ctx().pixels_per_point();
        chart::paint(&cp, &self.series, self.cview, plot, ppp, &style, &mut self.scratch);
    }

    fn health(&self, p: &Painter, r: Rect) {
        let mut out = vec![];
        let hy = r.top() + 15.0;
        // gauge icon
        let gc = pos2(r.left() + 19.0, hy + 1.5);
        let pts: Vec<Pos2> = (0..=16).map(|i| {
            let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
            gc + vec2(a.cos(), a.sin()) * 5.5
        }).collect();
        out.push(Shape::line(pts, Stroke::new(1.1, MUTE)));
        out.push(Shape::line_segment([gc, gc + vec2(3.0, -3.0)], Stroke::new(1.1, MUTE)));
        txt(&mut out, p, pos2(r.left() + 33.0, hy), Align2::LEFT_CENTER, "Health", f(13.0), FG);

        let rc = pos2(r.left() + 67.0, r.top() + 128.0);
        ring(&mut out, rc, 45.0, self.vals[0] / 100.0, FOCUS, LINE, 4.0);
        let num = p.layout_no_wrap(format!("{:.0}", self.vals[0]), fm(28.0), FG);
        let pct = p.layout_no_wrap("%".into(), fm(13.0), MUTE);
        let tw = num.size().x + pct.size().x + 1.0;
        let nx = rc.x - tw / 2.0;
        let ny = rc.y - 8.0 - num.size().y / 2.0;
        let nsz = num.size();
        out.push(Shape::galley(pos2(nx, ny), num, FG));
        out.push(Shape::galley(pos2(nx + nsz.x + 1.0, ny + nsz.y - pct.size().y - 4.0), pct, MUTE));
        txt(&mut out, p, pos2(rc.x, rc.y + 15.0), Align2::CENTER_CENTER, "GPU", f(12.0), MUTE);

        let mem = self.vals[1];
        let rows: [(&str, String, String, &str, f32, usize); 3] = [
            ("Memory", format!("{:.0} % of 128 GB unified", mem / 128.0 * 100.0), format!("{mem:.0}"), "GB", mem / 128.0, 1),
            ("Temp", "Peak 74 °C today".into(), format!("{:.0}", self.vals[2]), "°C", self.vals[2] / 100.0, 2),
            ("Power", format!("{:.0} W under the 100 W cap", 100.0 - self.vals[3]), format!("{:.0}", self.vals[3]), "W", self.vals[3] / 100.0, 3),
        ];
        let x0 = r.left() + 138.0;
        let xr = r.right() - 13.0;
        for (k, (label, detail, val, unit, frac, hi)) in rows.iter().enumerate() {
            let y = r.top() + 56.0 + k as f32 * 50.5;
            txt(&mut out, p, pos2(x0, y), Align2::LEFT_TOP, label, f(13.0), FG);
            let d = txt_clip(p, detail, f(12.0), MUTE, 140.0, 1, None);
            out.push(Shape::galley(pos2(x0, y + 16.0), d, MUTE));
            let sp = Rect::from_min_size(pos2(r.left() + 289.0, y - 2.0), vec2(96.0, 26.0));
            let v: Vec<f32> = self.hist[*hi].iter().copied().collect();
            spark_shapes(&mut out, sp, &v, MUTE, 0.10);
            let u = p.layout_no_wrap(unit.to_string(), f(11.0), MUTE);
            let uw = u.size().x;
            out.push(Shape::galley(pos2(xr - uw, y + 6.0), u, MUTE));
            txt(&mut out, p, pos2(xr - uw - 3.0, y + 12.0), Align2::RIGHT_CENTER, val, mono(15.0), FG);
            let my = y + 36.0;
            out.push(Shape::Rect(RectShape::filled(Rect::from_min_max(pos2(x0, my), pos2(xr, my + 2.0)), 1, LINE)));
            out.push(Shape::Rect(RectShape::filled(Rect::from_min_max(pos2(x0, my), pos2(x0 + (xr - x0) * frac.clamp(0.0, 1.0), my + 2.0)), 1, alpha(RUN, 0.75))));
        }
        // top jobs (static, as in the mockup)
        let ty = r.top() + 220.0;
        let lr = txt(&mut out, p, pos2(r.left() + 14.0, ty), Align2::LEFT_CENTER, "TOP JOBS · SHARE OF GPU", fm(11.0), MUTE);
        out.push(Shape::line_segment([pos2(lr.right() + 10.0, ty), pos2(xr, ty)], Stroke::new(1.0, LINE)));
        for (k, (n, w, s)) in [("carry4x-s3", "train.py", 0.41), ("carry4x-s5", "train.py", 0.37), ("turingd", "Turing daemon", 0.01)].iter().enumerate() {
            let y = ty + 24.0 + k as f32 * 24.0;
            out.push(Shape::circle_filled(pos2(r.left() + 18.0, y), 2.8, RUN));
            txt(&mut out, p, pos2(r.left() + 32.0, y), Align2::LEFT_CENTER, n, mono(12.0), FG);
            txt(&mut out, p, pos2(r.left() + 196.0, y), Align2::LEFT_CENTER, w, f(12.0), MUTE);
            let br = Rect::from_min_size(pos2(r.left() + 361.0, y - 1.0), vec2(55.0, 2.0));
            out.push(Shape::Rect(RectShape::filled(br, 1, LINE)));
            out.push(Shape::Rect(RectShape::filled(Rect::from_min_size(br.min, vec2(55.0 * (*s as f32), 2.0)), 1, MUTE)));
            txt(&mut out, p, pos2(xr, y), Align2::RIGHT_CENTER, &format!("{:.0}%", s * 100.0), mono(11.0), MUTE);
        }
        let fy = r.bottom() - 16.0;
        out.push(Shape::circle_filled(pos2(r.left() + 17.0, fy), 2.8, OK));
        txt(&mut out, p, pos2(r.left() + 28.0, fy), Align2::LEFT_CENTER, "Healthy · 15 runs · up 12 days", f(12.0), MUTE);
        txt(&mut out, p, pos2(xr, fy), Align2::RIGHT_CENTER, "GPU · RTX Spark", mono(11.0), MUTE);
        p.extend(out);
    }

    fn board_view(&mut self, ui: &egui::Ui, p: &Painter, area: Rect, now: f64, live: bool, mix: f32) {
        let ctx = ui.ctx().clone();
        let cols = [(Col::Working, "Working", area.left() + 6.0), (Col::Needs, "Needs you", area.left() + 380.0)];
        let w = 352.0;
        let mut out = vec![];
        for (col, name, x) in cols {
            let hy = 62.0;
            let nr = txt(&mut out, p, pos2(x + 6.0, hy), Align2::LEFT_CENTER, name, fm(13.0), MUTE);
            let n = self.cards.iter().filter(|c| c.col == col).count();
            let cr = txt(&mut out, p, pos2(x + w - 10.0, hy), Align2::RIGHT_CENTER, &n.to_string(), mono(11.5), MUTE);
            out.push(Shape::line_segment([pos2(nr.right() + 10.0, hy), pos2(cr.left() - 10.0, hy)], Stroke::new(1.0, LINE)));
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
                            dur: if is_moved { T_EXPAND * 1.3 } else { T_EXPAND },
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
        let mut bench_targets = (None, None, None);
        for &(i, _) in &placed {
            let c = &self.cards[i];
            if self.ghosts.iter().any(|g| g.card.id == c.id) {
                continue; // the ghost is flying; keep the slot until it's removed
            }
            let a = self.anims[c.id];
            let (rect, xf) = a.current(now);
            let animating = a.active(now);
            let mut hv = CardHover { card: false, del: false, approve: false, deny: false };
            if live && !animating {
                let resp = ui.interact(rect, Id::new(("card", c.id)), Sense::hover());
                hv.card = resp.hovered() || hover_pos.is_some_and(|hp| rect.contains(hp));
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
            let shapes = card_shapes(p, c, rect, &hv, &self.hist[0], xf.shadow);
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
            let shapes = card_shapes(p, &g.card, g.rect, &hv, &self.hist[0], 0.0);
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
        }
        let _ = &bench_targets;
        for (kind, id, rect) in actions {
            if kind == 0 {
                self.approve(id, now);
            } else {
                self.delete(id, rect, now, screen_h);
            }
        }
    }

    fn paint_notices(&mut self, ui: &egui::Ui, now: f64) {
        let ctx = ui.ctx().clone();
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("notices")));
        let screen = ctx.content_rect();
        let mut y = screen.bottom() - 16.0;
        let mut undo_click = false;
        for n in self.notices.iter().rev() {
            let age = now - n.t0;
            let a_in = ease((age / 0.2) as f32);
            let a_out = (((n.ttl - age) / T_FAST) as f32).clamp(0.0, 1.0);
            let op = a_in.min(1.0).min(a_out);
            let g = p.layout_no_wrap(n.text.clone(), f(12.5), FG);
            let extra = if n.undo { 62.0 } else { 0.0 } + if n.check { 20.0 } else { 0.0 };
            let r = Rect::from_min_size(pos2(16.0, y - 40.0 + 4.0 * (1.0 - a_out)), vec2(g.size().x + 24.0 + extra, 40.0));
            let mut pp = p.clone();
            pp.multiply_opacity(op);
            pp.add(Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(64) }.as_shape(r, 12));
            pp.add(RectShape::new(r, 12, SIDE, Stroke::new(1.0, LINE), StrokeKind::Inside));
            let mut tx = r.left() + 12.0;
            if n.check {
                let mut o = vec![];
                icon_check(&mut o, pos2(tx + 6.0, r.center().y), OK, 1.4);
                pp.extend(o);
                tx += 20.0;
            }
            pp.galley(pos2(tx, r.center().y - g.size().y / 2.0), g.clone(), FG);
            if n.undo {
                let br = Rect::from_min_size(pos2(r.right() - 62.0, r.center().y - 13.0), vec2(54.0, 26.0));
                pp.add(RectShape::new(br, 7, Color32::TRANSPARENT, Stroke::new(1.0, LINE), StrokeKind::Inside));
                pp.text(br.center(), Align2::CENTER_CENTER, "Undo", fm(12.0), FG);
                let clicked = ctx.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|q| br.contains(q)));
                if clicked {
                    undo_click = true;
                }
            }
            y -= 48.0;
        }
        if undo_click {
            self.do_undo(now);
        }
    }

    fn palette(&mut self, ui: &egui::Ui, now: f64) {
        if !self.pal_open {
            return;
        }
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let age = now - self.pal_t0;
        let k = ((age / T_PAL) as f32).clamp(0.0, 1.0);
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
        p.add(RectShape::new(r, 14, alpha(SIDE, 0.96), Stroke::new(1.0, LINE), StrokeKind::Inside));
        let iy = r.top() + 24.0;
        if self.pal_q.is_empty() {
            p.text(pos2(r.left() + 14.0, iy), Align2::LEFT_CENTER, "Search actions, ~agents, @machines, settings", f(15.0), MUTE);
        } else {
            let tr = p.text(pos2(r.left() + 14.0, iy), Align2::LEFT_CENTER, &self.pal_q, f(15.0), FG);
            if (now * 2.0) as i64 % 2 == 0 {
                p.rect_filled(Rect::from_min_size(pos2(tr.right() + 1.0, iy - 9.0), vec2(1.5, 18.0)), 0, FOCUS);
            }
        }
        p.line_segment([pos2(r.left(), r.top() + 48.0), pos2(r.right(), r.top() + 48.0)], Stroke::new(1.0, LINE));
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
            p.circle_stroke(ic, 5.0, Stroke::new(1.1, MUTE));
            p.text(pos2(rr.left() + 36.0, rr.top() + 15.0), Align2::LEFT_CENTER, title, f(13.0), FG);
            p.text(pos2(rr.left() + 36.0, rr.top() + 33.0), Align2::LEFT_CENTER, id, mono(11.0), MUTE);
            if !sc.is_empty() {
                p.text(pos2(rr.right() - 10.0, rr.center().y), Align2::RIGHT_CENTER, sc, mono(11.0), MUTE);
            }
        }
        if list.is_empty() {
            p.text(pos2(r.left() + 20.0, r.top() + 54.0 + row_h / 2.0), Align2::LEFT_CENTER, "No matching actions", f(13.0), MUTE);
        }
        let fy = r.bottom() - 16.0;
        p.line_segment([pos2(r.left(), r.bottom() - 33.0), pos2(r.right(), r.bottom() - 33.0)], Stroke::new(1.0, LINE));
        p.text(pos2(r.left() + 14.0, fy), Align2::LEFT_CENTER, "↑↓ move   ↵ run   esc close", f(11.5), MUTE);
        if let Some(res) = &self.pan_result {
            p.text(pos2(r.right() - 14.0, fy), Align2::RIGHT_CENTER, res, mono(10.0), MUTE);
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
            format!("chart  10M pts · LOD min/max per px column"),
        ];
        let w = 380.0;
        let r = Rect::from_min_size(pos2(screen.right() - w - 12.0, 52.0), vec2(w, 14.0 + lines.len() as f32 * 16.0));
        p.add(RectShape::new(r, 10, alpha(SIDE, 0.94), Stroke::new(1.0, LINE), StrokeKind::Inside));
        for (i, s) in lines.iter().enumerate() {
            p.text(pos2(r.left() + 10.0, r.top() + 8.0 + i as f32 * 16.0), Align2::LEFT_TOP, s, mono(11.0), if i == 0 { FG } else { MUTE });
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

fn commas(v: f64) -> String {
    let s = format!("{:.0}", v.max(0.0));
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
