//! Onboarding (ONB-01..16). Modal: while shown it takes all input and hides the app.
//! Hits use `Hit::Ui(2, a, b)`.
//!
//! Timeline (all on the animation clock `now`, like the mockup's `dur()`):
//! - enter: item i (the mockup's `[data-r]` elements, in order) goes from opacity 0,
//!   translateY 14, blur 8 to rest over IN, starting at `enter_t0 + i * STAG`.
//! - go(d): items leave (opacity 0, translateY -10, blur 6 over OUT, delay i * STAG * 0.4);
//!   after OUT + n * STAG * 0.4 the next step fills, its items enter and the shell height
//!   morphs from the old height to the new one over MORPH.
//! - finish: items leave, then after OUT the overlay fades and blurs out over ONB and the app
//!   un-hides (`app_hidden` goes 1 -> 0).
//! Blur is real: an animating item is drawn into a sprite and composited with a gaussian.

use super::svgicon::icon;
use super::theme::*;
use super::tree::dur;
use super::widgets::{app_icon, segment, segment_w, theme_card};
use super::*;
use crate::gfx::anim::{bezier, lerp, Tween};
use crate::gfx::paint::{alpha, hex, mix, Align, Painter, Rect};
use crate::gfx::text::{Font, TStyle};

// ---- type (`.ocard h1`, `.lead`, `.cta .btn`, `.ocardm`)
const H1: TStyle = TStyle::new(Font::SansMed, 32.0).lh(35.84);
const LEAD: TStyle = TStyle::new(Font::Sans, 15.0).lh(22.5);
const LEAD2: TStyle = TStyle::new(Font::Sans, 13.5).lh(20.25);
const BTN: TStyle = TStyle::new(Font::SansMed, 13.5).lh(18.0);
const MT: TStyle = TStyle::new(Font::SansMed, 13.0).lh(18.2);
const MS: TStyle = TStyle::new(Font::Sans, 12.0).lh(16.8);
const BACK: TStyle = TStyle::new(Font::Sans, 13.0).lh(18.2);
const FOUND: TStyle = TStyle::new(Font::Sans, 12.5).lh(17.5);
const KBD: TStyle = TStyle::new(Font::Mono, 11.0).lh(14.0);

const N_STEPS: usize = 5;
const CTA: [&str; N_STEPS] = ["Get started", "Continue", "Continue", "Continue", "Open Turing"];
const MACHS: [(&str, &str, &str); 3] = [
    ("server", "cthulhu", "This machine · RTX Spark"),
    ("cloud", "rosie", "Slurm cluster · over SSH"),
    ("laptop", "nyarlathotep", "MacBook · over Tailscale"),
];
const MODES: [&str; 3] = ["Off", "Ask", "Allowed"];
const MCHK: [&str; 3] = ["Connected", "GPU", "Python env"];
const AGENTS: [&str; 5] = ["Claude Code", "Codex", "pi", "opencode", "Antigravity"];
const APPEAR: [(&str, &str); 3] = [("system", "System"), ("light", "Light"), ("dark", "Dark")];

// hit codes: Hit::Ui(2, a, b)
const H_BLOCK: u16 = 0;
const H_SKIPALL: u16 = 1;
const H_BACK: u16 = 2;
const H_NEXT: u16 = 3;
const H_SKIP: u16 = 4;
const H_APPEAR: u16 = 5;
const H_THEME: u16 = 6;
const H_MSEG: u16 = 7;
const H_INST: u16 = 8;

/// Sprite margin around an animating item (room for the blur and the drop shadows).
const PAD: f32 = 64.0;

/// One `[data-r]` element of a step.
#[derive(Clone, Copy)]
enum It {
    Icon,
    H1(&'static str),
    Lead(&'static str),
    Seg,
    Scroller,
    Mach(usize),
    Found,
    Qr,
    Skill,
    Lead2,
    Cta,
}

fn step_items(step: usize) -> Vec<It> {
    match step {
        0 => vec![
            It::Icon,
            It::H1("Welcome to Turing"),
            It::Lead("Your research loops, judged fairly, on every machine you own. It asks you only when it matters."),
            It::Cta,
        ],
        1 => vec![It::H1("Choose a look"), It::Lead("Every Ghostty theme, by name. Click one to try it."), It::Seg, It::Scroller, It::Cta],
        2 => vec![
            It::H1("Which machines can it use?"),
            It::Lead("Turing launches jobs only where you allow it."),
            It::Mach(0),
            It::Mach(1),
            It::Mach(2),
            It::Found,
            It::Cta,
        ],
        3 => vec![It::H1("Answer from your phone"), It::Lead("Scan to pair. Questions arrive with buttons, so one tap approves a batch."), It::Qr, It::Cta],
        _ => vec![
            It::H1("Let agents drive it"),
            It::Lead("Claude Code, Codex, pi, opencode and Antigravity get the Turing skill and tools, so they can run loops and pull data the same way you do."),
            It::Skill,
            It::Lead2,
            It::Cta,
        ],
    }
}

pub struct Onb {
    pub shown: bool,
    /// 1 = onboarding fully visible, 0 = app fully visible (onb 520, linear)
    pub t: Tween,
    pub step: usize,
    /// when the current step's items started entering
    enter_t0: f64,
    /// items leaving: (start, item count)
    out: Option<(f64, usize)>,
    /// the step to fill once `out` is done
    next: Option<usize>,
    /// finishOnb was called at this time (the overlay fades after OUT)
    fin_at: Option<f64>,
    /// shell height morph: (start, from height)
    morph: Option<(f64, f32)>,
    last_h: f32,
    dot_w: [Tween; N_STEPS],
    dot_a: [Tween; N_STEPS],
    /// step 3: machine mode 0 off, 1 ask, 2 allowed; check-sequence start time
    mode: [u8; 3],
    chk: [Option<f64>; 3],
    /// step 5: Install pressed at
    inst: Option<f64>,
    /// step 2: theme scroller
    scroll: Tween,
    /// recenter the scroller on the selected card (true = animate)
    center: Option<bool>,
    sc_rect: Rect,
    sc_max: f32,
    /// headless shots: run go(d) at a time (d = 9 finishes)
    auto: Option<(f64, i32)>,
    /// where hits of the item being drawn really are (sprite / translate offset)
    hit_off: [f32; 2],
}

impl Onb {
    pub fn new() -> Self {
        Onb {
            shown: false,
            t: Tween::linear(0.0),
            step: 0,
            enter_t0: 0.0,
            out: None,
            next: None,
            fin_at: None,
            morph: None,
            last_h: 0.0,
            dot_w: [Tween::new(6.0); N_STEPS],
            dot_a: [Tween::new(0.2); N_STEPS],
            mode: [1, 0, 0],
            chk: [None; 3],
            inst: None,
            scroll: Tween::new(0.0),
            center: None,
            sc_rect: Rect::default(),
            sc_max: 0.0,
            auto: None,
            hit_off: [0.0; 2],
        }
    }
}

/// checkSeq interval: max(220, in * 0.8) ms
fn chk_iv() -> f64 {
    (0.22f64).max(dur::IN as f64 * 0.8)
}

fn qr_dots() -> &'static [(u8, u8)] {
    static D: std::sync::OnceLock<Vec<(u8, u8)>> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        let mut s: u64 = 11;
        let mut out = Vec::new();
        for y in 0..25u8 {
            for x in 0..25u8 {
                let in_f = (x < 8 && y < 8) || (x > 16 && y < 8) || (x < 8 && y > 16);
                let in_c = x > 8 && x < 16 && y > 8 && y < 16;
                if !in_f && !in_c {
                    s = s * 16807 % 2147483647;
                    if s as f64 / 2147483647.0 > 0.5 {
                        out.push((x, y));
                    }
                }
            }
        }
        out
    })
}

/// Greedy word wrap.
fn wrap(p: &mut Painter, s: &str, st: &TStyle, maxw: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in s.split(' ') {
        let cand = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
        if !cur.is_empty() && p.measure(&cand, st)[0] > maxw {
            lines.push(std::mem::replace(&mut cur, w.to_string()));
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The `.lead` with an inline `.kbd` on step 5, as wrapped lines of (text, is_kbd) runs.
fn lead2_lines(p: &mut Painter, maxw: f32) -> Vec<Vec<(String, bool, f32)>> {
    let words: Vec<(&str, bool)> = "Press ⌃⌘C anywhere to open your default agent beside your work.".split(' ').map(|w| (w, w == "⌃⌘C")).collect();
    let sp = p.measure("x x", &LEAD2)[0] - p.measure("xx", &LEAD2)[0];
    let mut lines: Vec<Vec<(String, bool, f32)>> = vec![Vec::new()];
    let mut lw = 0.0;
    for (w, k) in words {
        let ww = p.measure(w, if k { &KBD } else { &LEAD2 })[0];
        let add = if lw > 0.0 { sp + ww } else { ww };
        if lw > 0.0 && lw + add > maxw {
            lines.push(Vec::new());
            lw = 0.0;
        }
        let add = if lw > 0.0 { sp + ww } else { ww };
        lines.last_mut().unwrap().push((w.to_string(), k, if lw > 0.0 { sp } else { 0.0 }));
        lw += add;
    }
    lines
}

/// `.chk` row layout: (x, y) of each span relative to the row, plus the row height.
/// `done[i]` = that span shows the 12 px check instead of the 10 px spinner.
fn chk_layout(p: &mut Painter, labels: &[&str], done: &[bool], w: f32) -> (Vec<[f32; 2]>, f32) {
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    for (i, l) in labels.iter().enumerate() {
        let iw = if done[i] { 12.0 } else { 10.0 } + 5.0 + p.measure(l, &MS)[0];
        if x > 0.0 && x + iw > w {
            x = 0.0;
            y += MS.line_h + 4.0;
        }
        out.push([x, y]);
        x += iw + 14.0;
    }
    (out, y + MS.line_h)
}

impl App {
    pub fn start_onb(&mut self) {
        if self.palette.open {
            self.palette.close(self.now);
        }
        self.palette.open = false;
        if self.settings.open {
            self.close_settings();
        }
        let o = &mut self.onb;
        o.shown = true;
        o.step = 0;
        o.out = None;
        o.next = None;
        o.fin_at = None;
        o.morph = None;
        o.auto = None;
        o.t.set(1.0, self.now, dur::ONB);
        self.onb_fill(true);
    }

    /// finishOnb: save, items leave (out), then the overlay fades and the app un-hides.
    pub fn finish_onb(&mut self) {
        if !self.onb.shown || self.onb.fin_at.is_some() {
            return;
        }
        self.prefs.set("onboarded", "true");
        let now = self.now;
        let n = step_items(self.onb.step).len();
        let o = &mut self.onb;
        if o.out.is_none() {
            o.out = Some((now, n));
        }
        o.next = None;
        o.fin_at = Some(now);
    }

    pub fn onb_animating(&self) -> bool {
        self.onb.t.active(self.now) || self.onb.out.is_some()
    }

    /// How hidden the app is (0 visible .. 1 hidden): opacity 1-k, scale 1-.015k, blur 6k.
    pub fn app_hidden(&self) -> f32 {
        self.onb.t.get(self.now).clamp(0.0, 1.0)
    }

    /// fillStep + renderDots: reset the step's state and start its enter stagger.
    fn onb_fill(&mut self, snap_dots: bool) {
        let now = self.now;
        let o = &mut self.onb;
        o.enter_t0 = now;
        for i in 0..N_STEPS {
            let (w, a) = if i == o.step { (20.0, 0.7) } else if i < o.step { (6.0, 0.45) } else { (6.0, 0.2) };
            if snap_dots {
                o.dot_w[i].snap(w);
                o.dot_a[i].snap(a);
            } else {
                o.dot_w[i].set(w, now, dur::IN);
                o.dot_a[i].set(a, now, dur::IN);
            }
        }
        o.mode = [1, 0, 0];
        // Cthulhu's checks start by themselves after `in`
        o.chk = [Some(now + dur::IN as f64), None, None];
        o.inst = None;
        o.center = Some(false);
    }

    /// go(d): next / previous step, or finish after the last.
    fn onb_go(&mut self, d: i32) {
        if !self.onb.shown || self.onb.out.is_some() {
            return; // busy
        }
        let n = self.onb.step as i32 + d;
        if n >= N_STEPS as i32 {
            self.finish_onb();
            return;
        }
        if n < 0 {
            return;
        }
        let cnt = step_items(self.onb.step).len();
        self.onb.out = Some((self.now, cnt));
        self.onb.next = Some(n as usize);
    }

    /// Advance the step machine (called every frame from draw_onb).
    fn onb_tick(&mut self) {
        let now = self.now;
        if let Some((at, d)) = self.onb.auto {
            if now >= at {
                self.onb.auto = None;
                if d == 9 { self.finish_onb() } else { self.onb_go(d) }
            }
        }
        if let Some(f) = self.onb.fin_at {
            if self.onb.shown && now >= f + dur::OUT as f64 {
                self.onb.shown = false;
                self.onb.t.set(0.0, now, dur::ONB);
            }
            return;
        }
        if let (Some((t0, n)), Some(next)) = (self.onb.out, self.onb.next) {
            if now >= t0 + dur::OUT as f64 + n as f64 * dur::STAG * 0.4 {
                let h0 = self.onb.last_h;
                self.onb.step = next;
                self.onb.out = None;
                self.onb.next = None;
                self.onb.morph = Some((now, h0));
                self.onb_fill(false);
            }
        }
    }

    /// Item i's (opacity, translateY, blur) from the enter and exit staggers.
    fn onb_fx(&self, i: usize) -> (f32, f32, f32) {
        let now = self.now;
        let o = &self.onb;
        let pin = (((now - o.enter_t0 - i as f64 * dur::STAG) / dur::IN as f64) as f32).clamp(0.0, 1.0);
        let e = ease(pin);
        let (mut op, mut dy, mut bl) = (e.clamp(0.0, 1.0), 14.0 * (1.0 - e), 8.0 * (1.0 - pin));
        if let Some((t0, _)) = o.out {
            let po = (((now - t0 - i as f64 * dur::STAG * 0.4) / dur::OUT as f64) as f32).clamp(0.0, 1.0);
            let eo = ease(po);
            op *= (1.0 - eo).clamp(0.0, 1.0);
            dy = lerp(dy, -10.0, eo);
            bl = lerp(bl, 6.0, po);
        }
        (op, dy, bl)
    }

    fn onb_hv(&self, a: u16, b: u16) -> bool {
        self.onb.shown && self.hover == Some(Hit::Ui(2, a, b))
    }
    fn onb_hit(&mut self, r: Rect, a: u16, b: u16) {
        if self.onb.shown {
            let o = self.onb.hit_off;
            self.hits.push((r.translate(o[0], o[1]), Hit::Ui(2, a, b)));
        }
    }

    // ---------------------------------------------------------------- layout

    /// (margin-top, height, margin-bottom) of an item in a column `w` wide.
    fn onb_box(&mut self, p: &mut Painter, it: It, w: f32) -> (f32, f32, f32) {
        match it {
            It::Icon => (0.0, 120.0, 0.0),
            It::H1(s) => (20.0, wrap(p, s, &H1, w).len() as f32 * H1.line_h, 10.0),
            It::Lead(s) => (0.0, wrap(p, s, &LEAD, w.min(430.0)).len() as f32 * LEAD.line_h, 26.0),
            It::Seg => (0.0, 30.0, 0.0),
            It::Scroller => (0.0, 159.0, 0.0),
            It::Mach(m) => (if m > 0 { 10.0 } else { 0.0 }, self.mach_h(p, m, w), 0.0),
            It::Found => (14.0, FOUND.line_h, 0.0),
            It::Qr => (0.0, 170.0, 0.0),
            It::Skill => (0.0, self.skill_h(p, w), 0.0),
            It::Lead2 => (18.0, lead2_lines(p, w.min(430.0)).len() as f32 * LEAD2.line_h, 26.0),
            It::Cta => (28.0, 36.0, 0.0),
        }
    }

    fn mach_done(&self, m: usize) -> [bool; 3] {
        let mut d = [false; 3];
        if let Some(s) = self.onb.chk[m] {
            for (j, x) in d.iter_mut().enumerate() {
                *x = self.now >= s + (j + 1) as f64 * chk_iv();
            }
        }
        d
    }
    fn inst_done(&self) -> [bool; 5] {
        let mut d = [false; 5];
        if let Some(s) = self.onb.inst {
            for (j, x) in d.iter_mut().enumerate() {
                *x = self.now >= s + (j + 1) as f64 * chk_iv();
            }
        }
        d
    }

    /// `.ocardm` geometry: card width, inner column-2 x offset and width (col 2..3 span).
    fn mach_h(&mut self, p: &mut Painter, m: usize, w: f32) -> f32 {
        let cw = w.min(520.0);
        let base = 26.0 + MT.line_h + 3.0 + MS.line_h;
        if self.onb.mode[m] == 0 {
            return base;
        }
        let done = self.mach_done(m);
        let (_, h) = chk_layout(p, &MCHK, &done, cw - 30.0 - 46.0);
        base + 3.0 + 6.0 + h
    }
    fn skill_h(&mut self, p: &mut Painter, w: f32) -> f32 {
        let cw = w.min(440.0);
        let base = 26.0 + MT.line_h + 3.0 + 26.0;
        if self.onb.inst.is_none() {
            return base;
        }
        let done = self.inst_done();
        let (_, h) = chk_layout(p, &AGENTS, &done, cw - 30.0 - 46.0);
        base + 3.0 + 6.0 + h
    }

    // ---------------------------------------------------------------- drawing

    /// Draw on layer 4.
    pub fn draw_onb(&mut self, p: &mut Painter) {
        self.onb_tick();
        let now = self.now;
        let k = self.onb.t.get(now).clamp(0.0, 1.0);
        if !self.onb.shown && k <= 0.001 {
            return;
        }
        let [ww, wh] = self.size;
        p.save();
        p.layer(4);
        p.clip = None;
        // full-window backdrop (the mockup's #wall behind a hidden #app)
        p.rect(Rect::new(0.0, 0.0, ww, wh), 0.0, alpha(BG(), k));
        self.onb.hit_off = [0.0; 2];
        self.onb_hit(Rect::new(0.0, 0.0, ww, wh), H_BLOCK, 0);
        // #onb fades (opacity linear) and blurs 8px while it comes and goes
        p.opacity *= k;
        let ob = 8.0 * (1.0 - k);

        // dots + Skip (blurred as one strip while the overlay fades)
        if ob > 0.25 {
            let sp = p.begin_sprite(ww, 64.0);
            self.onb_chrome(p, ww);
            p.end_sprite();
            p.draw_sprite_blur(sp, ww * 0.5, 32.0, 0.0, 1.0, 1.0, ob);
        } else {
            self.onb_chrome(p, ww);
        }

        // ---- the shell: items stacked in a column, centred, max 760
        let w = (ww - 32.0).min(760.0);
        let x0 = (ww - w) * 0.5;
        let its = step_items(self.onb.step);
        let mut boxes = Vec::with_capacity(its.len());
        let mut y = 8.0; // .ocard padding
        for it in &its {
            let (mt, h, mb) = self.onb_box(p, *it, w);
            y += mt;
            boxes.push((y, h));
            y += h + mb;
        }
        let content_h = y + 8.0;
        let shell_h = match self.onb.morph {
            Some((t0, h0)) => {
                let pr = ((now - t0) / dur::MORPH as f64) as f32;
                if pr >= 1.0 {
                    self.onb.morph = None;
                    content_h
                } else {
                    lerp(h0, content_h, ease(pr.max(0.0)))
                }
            }
            None => content_h,
        };
        self.onb.last_h = shell_h;
        let top = ((wh - shell_h) * 0.5).max(24.0);

        for (i, it) in its.iter().enumerate() {
            let (op, dy, bl) = self.onb_fx(i);
            if op <= 0.004 {
                continue;
            }
            let r = Rect::new(x0, top + boxes[i].0, w, boxes[i].1);
            let blur = (bl * bl + ob * ob).sqrt();
            if blur > 0.3 {
                let sp = p.begin_sprite(w + 2.0 * PAD, r.h + 2.0 * PAD);
                self.onb.hit_off = [r.x - PAD, r.y + dy - PAD];
                self.onb_item(p, *it, Rect::new(PAD, PAD, w, r.h));
                p.end_sprite();
                p.draw_sprite_blur(sp, r.cx(), r.cy() + dy, 0.0, 1.0, op, blur);
            } else {
                p.save();
                p.opacity *= op;
                p.origin[1] += dy;
                self.onb.hit_off = [0.0, dy];
                self.onb_item(p, *it, r);
                p.restore();
            }
        }
        self.onb.hit_off = [0.0; 2];
        p.restore();
    }

    /// Progress dots (top centre) and the top-right Skip.
    fn onb_chrome(&mut self, p: &mut Painter, ww: f32) {
        let now = self.now;
        let ws: Vec<f32> = self.onb.dot_w.iter().map(|t| t.get(now)).collect();
        let total: f32 = ws.iter().sum::<f32>() + 6.0 * (N_STEPS - 1) as f32;
        let mut x = ww * 0.5 - total * 0.5;
        for (i, dw) in ws.iter().enumerate() {
            let a = self.onb.dot_a[i].get(now).clamp(0.0, 1.0);
            p.rect(Rect::new(x, 22.0, *dw, 6.0), 3.0, alpha(FG(), a));
            x += dw + 6.0;
        }
        let tw = p.measure("Skip", &T12)[0];
        let r = Rect::new(ww - 20.0 - tw - 16.0, 16.0, tw + 16.0, MS.line_h + 12.0);
        let hv = self.onb_hv(H_SKIPALL, 0);
        if hv {
            p.rect(r, 7.0, H8());
        }
        p.text_mid(r.cx(), r.cy(), "Skip", &T12, if hv { FG() } else { MUTE() }, Align::Center);
        self.onb_hit(r, H_SKIPALL, 0);
    }

    fn onb_item(&mut self, p: &mut Painter, it: It, r: Rect) {
        match it {
            It::Icon => {
                // @keyframes float: translateY 0 -> -4 -> 0 over 6 s, ease-in-out each half
                let ph = (self.rnow % 6.0 / 6.0) as f32;
                let f = if ph < 0.5 { bezier(0.42, 0.0, 0.58, 1.0, ph * 2.0) } else { 1.0 - bezier(0.42, 0.0, 0.58, 1.0, (ph - 0.5) * 2.0) };
                let ir = Rect::new(r.cx() - 60.0, r.y - 4.0 * f, 120.0, 120.0);
                p.shadow(ir, 26.9, 18.0, 30.0, [0.0, 0.0, 0.0, 0.35]);
                let kind = if th().dark > 0.5 { "dark" } else { "light" };
                app_icon(p, ir.x, ir.y, 120.0, kind);
            }
            It::H1(s) => {
                for (i, l) in wrap(p, s, &H1, r.w).iter().enumerate() {
                    p.text(r.cx(), r.y + i as f32 * H1.line_h, l, &H1, FG(), Align::Center);
                }
            }
            It::Lead(s) => {
                for (i, l) in wrap(p, s, &LEAD, r.w.min(430.0)).iter().enumerate() {
                    p.text(r.cx(), r.y + i as f32 * LEAD.line_h, l, &LEAD, MUTE(), Align::Center);
                }
            }
            It::Lead2 => {
                let lines = lead2_lines(p, r.w.min(430.0));
                for (i, line) in lines.iter().enumerate() {
                    let lw: f32 = line.iter().map(|(s, k, sp)| sp + p.measure(s, if *k { &KBD } else { &LEAD2 })[0]).sum();
                    let mut x = r.cx() - lw * 0.5;
                    let y = r.y + i as f32 * LEAD2.line_h;
                    for (s, k, sp) in line {
                        x += sp;
                        let st = if *k { &KBD } else { &LEAD2 };
                        let dy = if *k { (LEAD2.line_h - KBD.line_h) * 0.5 + 1.0 } else { 0.0 };
                        let tw = p.text(x, y + dy, s, st, MUTE(), Align::Left)[0];
                        x += tw;
                    }
                }
            }
            It::Seg => {
                let labels: Vec<&str> = APPEAR.iter().map(|a| a.1).collect();
                let sw = segment_w(p, &labels);
                let on = APPEAR.iter().position(|a| self.prefs.is("appearance", a.0)).unwrap_or(0);
                let hv = (0..3).find(|&i| self.onb_hv(H_APPEAR, i as u16));
                let rs = segment(p, r.cx() - sw * 0.5, r.y + 1.0, &labels, on, hv);
                for (i, b) in rs.into_iter().enumerate() {
                    self.onb_hit(b, H_APPEAR, i as u16);
                }
            }
            It::Scroller => self.onb_scroller(p, r),
            It::Mach(m) => self.onb_mach(p, m, r),
            It::Found => {
                let tx = "Found 38 runs in ~/research-results";
                let tw = p.measure(tx, &FOUND)[0];
                let x = r.cx() - (14.0 + 8.0 + tw) * 0.5;
                icon(p, "check", x, r.cy() - 7.0, 14.0, MUTE());
                p.text_mid(x + 22.0, r.cy(), tx, &FOUND, MUTE(), Align::Left);
            }
            It::Qr => self.onb_qr(p, r),
            It::Skill => self.onb_skill(p, r),
            It::Cta => self.onb_cta(p, r),
        }
    }

    /// The CTA row: Back (not on step 1), the primary button, Skip on steps 4 and 5.
    fn onb_cta(&mut self, p: &mut Painter, r: Rect) {
        let step = self.onb.step;
        let back = step > 0;
        let skip = step == 3 || step == 4;
        let tb = p.measure("Back", &BACK)[0] + 16.0;
        let ts = p.measure("Skip", &BACK)[0] + 16.0;
        let tp = p.measure(CTA[step], &BTN)[0] + 40.0;
        let total = tp + if back { tb + 14.0 } else { 0.0 } + if skip { ts + 14.0 } else { 0.0 };
        let mut x = r.cx() - total * 0.5;
        let cy = r.y + 18.0;
        let text_btn = |s: &mut Self, p: &mut Painter, x: f32, w: f32, label: &str, a: u16| {
            let b = Rect::new(x, cy - 17.1, w, 34.2);
            let hv = s.onb_hv(a, 0);
            p.text_mid(b.cx(), cy, label, &BACK, if hv { FG() } else { MUTE() }, Align::Center);
            s.onb_hit(b, a, 0);
        };
        if back {
            text_btn(self, p, x, tb, "Back", H_BACK);
            x += tb + 14.0;
        }
        let b = Rect::new(x, r.y, tp, 36.0);
        p.rect(b, 11.0, FG());
        p.text_mid(b.cx(), b.cy(), CTA[step], &BTN, BG(), Align::Center);
        self.onb_hit(b, H_NEXT, 0);
        x += tp + 14.0;
        if skip {
            text_btn(self, p, x, ts, "Skip", H_SKIP);
        }
    }

    /// Step 2's theme-card scroller (`.oscroll` > `.tscroll`): every theme of the active mode.
    fn onb_scroller(&mut self, p: &mut Painter, r: Rect) {
        let dark = self.is_dark();
        let slot = if dark { "darkTheme" } else { "lightTheme" };
        let sel = self.prefs.get(slot).to_string();
        let list: Vec<usize> = themes().iter().enumerate().filter(|(_, t)| t.dark == dark).map(|(i, _)| i).collect();
        let vw = (self.size[0] * 0.94).min(760.0) + 32.0; // .tscroll margin 0 -16px
        let sx = r.cx() - vw * 0.5;
        let sc = Rect::new(sx, r.y + 14.0, vw, 145.0);
        let content = 32.0 + list.len() as f32 * 190.0 - 14.0;
        let max = (content - vw).max(0.0);
        self.onb.sc_rect = sc.translate(self.onb.hit_off[0], self.onb.hit_off[1]);
        self.onb.sc_max = max;
        if let Some(anim) = self.onb.center.take() {
            let idx = list.iter().position(|&i| themes()[i].name == sel).unwrap_or(0);
            let target = (16.0 + idx as f32 * 190.0 + 88.0 - vw * 0.5).clamp(0.0, max);
            if anim {
                self.onb.scroll.set(target, self.now, dur::MORPH);
            } else {
                self.onb.scroll.snap(target);
            }
        }
        let off = self.onb.scroll.get(self.now).clamp(0.0, max);
        p.save();
        p.clip_to(Rect::new(sc.x, sc.y, sc.w, sc.h));
        for (n, &ti) in list.iter().enumerate() {
            let x = sx + 16.0 + n as f32 * 190.0 - off;
            if x > sx + vw || x + 176.0 < sx {
                continue;
            }
            let t = &themes()[ti];
            let hv = self.onb_hv(H_THEME, ti as u16);
            let hr = theme_card(p, x, r.y + 26.0, t, t.name == sel, hv);
            let hr = hr.intersect(&sc);
            if hr.w > 0.0 {
                self.onb_hit(hr, H_THEME, ti as u16);
            }
        }
        // mask-image: fade 16px at both ends. Text draws after shapes within a layer, so the
        // mask goes one layer up (5, the settings layer, closed while onboarding shows) to
        // cover the card text too. Inside an enter/exit sprite it stays on the sprite layer.
        if p.cur == 4 {
            p.layer(5);
        }
        let bg = BG();
        p.rect_grad(Rect::new(sx, sc.y, 16.0, sc.h), 0.0, bg, alpha(bg, 0.0), [1.0, 0.0]);
        p.rect_grad(Rect::new(sx + vw - 16.0, sc.y, 16.0, sc.h), 0.0, alpha(bg, 0.0), bg, [1.0, 0.0]);
        p.restore();
    }

    /// One `.chk` row: spinners that turn into drawn ok checks one after another.
    #[allow(clippy::too_many_arguments)]
    fn onb_chk(&mut self, p: &mut Painter, x: f32, y: f32, w: f32, labels: &[&str], start: f64, done: &[bool]) {
        let (pos, _) = chk_layout(p, labels, done, w);
        for (j, l) in labels.iter().enumerate() {
            let [px, py] = [x + pos[j][0], y + pos[j][1]];
            let cy = py + MS.line_h * 0.5;
            let t_ok = start + (j + 1) as f64 * chk_iv();
            if done[j] {
                let el = (self.now - t_ok) as f32;
                let c = mix(MUTE(), OK(), (el / dur::FAST).clamp(0.0, 1.0));
                // the drawn check: M20 6 9 17l-5-5 with dasharray 24, offset 24 -> 0
                let len = 24.0 * ease((el / dur::IN).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                let k = 0.5;
                let q = |v: [f32; 2]| [px + v[0] * k, cy - 6.0 + v[1] * k];
                let (a, b, c2) = ([20.0, 6.0], [9.0, 17.0], [4.0, 12.0]);
                let l1 = 15.556f32;
                let lw = 1.1;
                if len > 0.0 {
                    let f = (len / l1).min(1.0);
                    p.line(q(a), q([lerp(a[0], b[0], f), lerp(a[1], b[1], f)]), lw, c);
                }
                if len > l1 {
                    let f = ((len - l1) / 7.071).min(1.0);
                    p.line(q(b), q([lerp(b[0], c2[0], f), lerp(b[1], c2[1], f)]), lw, c);
                }
                p.text_mid(px + 17.0, cy, l, &MS, c, Align::Left);
            } else {
                // .sp: 10px ring, 1.5px, right quarter transparent, 0.8 s spin
                let rot = ((self.rnow / 0.8).fract() as f32) * std::f32::consts::TAU;
                p.arc(px + 5.0, cy, 4.25, 1.5, rot + std::f32::consts::PI * 0.75, std::f32::consts::PI * 1.5, MUTE());
                p.text_mid(px + 15.0, cy, l, &MS, MUTE(), Align::Left);
            }
        }
    }

    /// `.ocardm` frame + icon tile + name/sub; returns (inner x, inner y, inner w) of the card.
    #[allow(clippy::too_many_arguments)]
    fn onb_card_head(&mut self, p: &mut Painter, c: Rect, ic: &str, name: &str, sub: &str, rows_h: f32, sub_dy: f32, col3: f32) -> (f32, f32, f32) {
        p.rect_border(c, 14.0, H4(), 1.0, LINE());
        let (ix, iy, iw) = (c.x + 15.0, c.y + 13.0, c.w - 30.0);
        let mi = Rect::new(ix, iy + (rows_h - 34.0) * 0.5, 34.0, 34.0);
        p.rect(mi, 9.0, H8());
        icon(p, ic, mi.cx() - 8.0, mi.cy() - 8.0, 16.0, FG());
        // column 2 is minmax(0, 1fr): ellipsize instead of running under column 3
        let c2 = (iw - 46.0 - 12.0 - col3).max(20.0);
        p.text_box(ix + 46.0, iy, c2, 1, name, &MT, FG());
        p.text_box(ix + 46.0, iy + MT.line_h + 3.0 + sub_dy, c2, 1, sub, &MS, MUTE());
        (ix, iy, iw)
    }

    fn onb_mach(&mut self, p: &mut Painter, m: usize, r: Rect) {
        let cw = r.w.min(520.0);
        let c = Rect::new(r.cx() - cw * 0.5, r.y, cw, r.h);
        let (ic, name, sub) = MACHS[m];
        let rows_h = MT.line_h + 3.0 + MS.line_h;
        let sw = segment_w(p, &MODES);
        let (ix, iy, iw) = self.onb_card_head(p, c, ic, name, sub, rows_h, 0.0, sw);
        let hv = (0..3).find(|&v| self.onb_hv(H_MSEG, (m * 3 + v) as u16));
        let rs = segment(p, ix + iw - sw, iy + (rows_h - 28.0) * 0.5, &MODES, self.onb.mode[m] as usize, hv);
        for (v, b) in rs.into_iter().enumerate() {
            self.onb_hit(b, H_MSEG, (m * 3 + v) as u16);
        }
        if self.onb.mode[m] != 0 {
            let start = self.onb.chk[m].unwrap_or(f64::INFINITY);
            let done = self.mach_done(m);
            self.onb_chk(p, ix + 46.0, iy + rows_h + 3.0 + 6.0, iw - 46.0, &MCHK, start, &done);
        }
    }

    fn onb_skill(&mut self, p: &mut Painter, r: Rect) {
        let cw = r.w.min(440.0);
        let c = Rect::new(r.cx() - cw * 0.5, r.y, cw, r.h);
        let rows_h = MT.line_h + 3.0 + 26.0;
        let done = self.inst_done();
        let label = match self.onb.inst {
            None => "Install",
            Some(_) if done[4] => "Installed",
            Some(_) => "Installing…",
        };
        let bw = p.measure(label, &T12M)[0] + 22.0;
        let (ix, iy, iw) = self.onb_card_head(p, c, "bot", "Turing skill", "For every agent CLI it finds", rows_h, (26.0 - MS.line_h) * 0.5, bw);
        let b = Rect::new(ix + iw - bw, iy + MT.line_h + 3.0, bw, 26.0);
        let hv = self.onb_hv(H_INST, 0);
        p.rect_border(b, 7.0, if hv { H8() } else { [0.0; 4] }, 1.0, LINE());
        p.text_mid(b.cx(), b.cy(), label, &T12M, FG(), Align::Center);
        if self.onb.inst.is_none() {
            self.onb_hit(b, H_INST, 0);
        }
        if let Some(s) = self.onb.inst {
            self.onb_chk(p, ix + 46.0, iy + rows_h + 3.0 + 6.0, iw - 46.0, &AGENTS, s, &done);
        }
    }

    /// The seeded fake QR (seed 11, 25x25, three finder squares, the aurora icon in the middle).
    fn onb_qr(&mut self, p: &mut Painter, r: Rect) {
        let b = Rect::new(r.cx() - 85.0, r.y, 170.0, 170.0);
        p.shadow(b, 18.0, 14.0, 34.0, [0.0, 0.0, 0.0, 0.22]);
        p.rect(b, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let ink = hex(0x111111);
        let c = 6.4 * 144.0 / 160.0; // one module in px
        let (ox, oy) = (b.x + 13.0, b.y + 13.0);
        for &(x, y) in qr_dots() {
            p.circle(ox + x as f32 * c + c * 0.5, oy + y as f32 * c + c * 0.5, c * 0.42, ink);
        }
        for (fx, fy) in [(0.0, 0.0), (18.0, 0.0), (0.0, 18.0)] {
            p.rect_border(Rect::new(ox + fx * c, oy + fy * c, 7.0 * c, 7.0 * c), 2.6 * c, [0.0; 4], c, ink);
            p.rect(Rect::new(ox + (fx + 2.0) * c, oy + (fy + 2.0) * c, 3.0 * c, 3.0 * c), c, ink);
        }
        app_icon(p, ox + 9.4 * c, oy + 9.4 * c, 6.2 * c, "aurora");
    }

    // ---------------------------------------------------------------- input

    /// Headless screenshot hook: `--shot onb-…` names. phase 0 at t=0, phase 1 at t=0.5;
    /// the frame is captured at t=1.2.
    /// onb-1..onb-5: that step; onb-3 also turns rosie to Allowed at 0.5 (replayed checks);
    /// onb-3-done / onb-5-done: all checks finished; onb-5: Install pressed at 0.5;
    /// onb-2-light: Appearance Light at 0.5; onb-2-pick: Catppuccin Mocha picked at 0.5;
    /// onb-2-mid: step 1 -> 2 transition (go at 0.8); onb-finish-mid: finish at 0.8.
    pub fn onb_shot(&mut self, view: &str, phase: u8) {
        if !view.starts_with("onb") {
            return;
        }
        let step = view.strip_prefix("onb-").and_then(|s| s.chars().next()).and_then(|c| c.to_digit(10)).map(|d| d as usize);
        if phase == 0 {
            self.start_onb();
            if let Some(n) = step.filter(|&n| (2..=N_STEPS).contains(&n)).filter(|_| view != "onb-2-mid") {
                self.onb.step = n - 1;
                self.onb_fill(true);
            }
            return;
        }
        let now = self.now;
        match view {
            "onb-2-mid" => self.onb.auto = Some((now + 0.3, 1)),
            "onb-finish-mid" => self.onb.auto = Some((now + 0.3, 9)),
            "onb-3" => {
                self.onb_down(Some(Hit::Ui(2, H_MSEG, 5)), [0.0; 2]);
            }
            "onb-3-done" => {
                self.onb.mode = [1, 2, 0];
                self.onb.chk = [Some(now - 5.0), Some(now - 5.0), None];
            }
            "onb-2-light" => {
                self.onb_down(Some(Hit::Ui(2, H_APPEAR, 1)), [0.0; 2]);
            }
            "onb-2-pick" => {
                if let Some(i) = themes().iter().position(|t| t.name == "Catppuccin Mocha") {
                    self.onb_down(Some(Hit::Ui(2, H_THEME, i as u16)), [0.0; 2]);
                }
            }
            "onb-5" => self.onb.inst = Some(now),
            "onb-5-done" => self.onb.inst = Some(now - 5.0),
            _ => {}
        }
    }

    /// Pointer down while onboarding shows (actions fire on pointerdown). True = consumed.
    pub fn onb_down(&mut self, h: Option<Hit>, _pos: [f32; 2]) -> bool {
        if !self.onb.shown {
            return false;
        }
        let Some(Hit::Ui(2, a, b)) = h else { return true };
        let now = self.now;
        match a {
            H_SKIPALL => self.finish_onb(),
            H_BACK => self.onb_go(-1),
            H_NEXT | H_SKIP => self.onb_go(1),
            H_APPEAR => {
                if let Some((v, _)) = APPEAR.get(b as usize) {
                    self.set_pref("appearance", v);
                    self.onb.center = Some(false);
                }
            }
            H_THEME => {
                if let Some(t) = themes().get(b as usize) {
                    let slot = if self.is_dark() { "darkTheme" } else { "lightTheme" };
                    self.set_pref(slot, t.name);
                    self.onb.center = Some(true);
                }
            }
            H_MSEG => {
                let (m, v) = ((b / 3) as usize, (b % 3) as u8);
                if m < 3 {
                    if v == 0 {
                        self.onb.chk[m] = None;
                    } else if self.onb.mode[m] == 0 {
                        self.onb.chk[m] = Some(now); // switching back replays the checks
                    }
                    self.onb.mode[m] = v;
                }
            }
            H_INST => {
                if self.onb.inst.is_none() {
                    self.onb.inst = Some(now);
                }
            }
            _ => {}
        }
        true
    }

    /// Wheel over the step-2 theme scroller. True while onboarding shows (blocks the app).
    /// Needs the one-line hook in `on_wheel` (see the module report).
    pub fn onb_wheel(&mut self, p: [f32; 2], dy: f32) -> bool {
        if !self.onb.shown {
            return false;
        }
        if self.onb.step == 1 && self.onb.sc_rect.contains(p) {
            let cur = self.onb.scroll.get(self.now);
            self.onb.scroll.snap((cur - dy * 40.0).clamp(0.0, self.onb.sc_max));
        }
        true
    }

    /// Enter = next, Esc = back; every other key is blocked while onboarding shows.
    pub fn onb_key(&mut self, key: K) -> bool {
        if !self.onb.shown {
            return false;
        }
        match key {
            K::Enter => self.onb_go(1),
            K::Escape => self.onb_go(-1),
            _ => {}
        }
        true
    }
}
