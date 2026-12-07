//! Agents board (BRD-01..26): four columns of cards, FLIP moves (approve, filter, undo),
//! drag and drop with a placeholder, bounce-and-fall delete, incoming questions, the live
//! `mem` card, and undo for delete and settle.

use super::theme::*;
use super::{svgicon, App, Hit};
use crate::gfx::anim::{bezier, ease, lerp, Tween};
use crate::gfx::paint::{alpha, Align, Painter, Rect, Rgba};
use crate::gfx::text::{Font, TStyle};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Col {
    Working,
    Needs,
    Review,
    Settled,
}

const COLS: [Col; 4] = [Col::Working, Col::Needs, Col::Review, Col::Settled];
const NAMES: [&str; 4] = ["Working", "Needs you", "Review", "Settled"];

fn col_index(c: Col) -> usize {
    COLS.iter().position(|x| *x == c).unwrap_or(0)
}

#[derive(Clone)]
pub struct Card {
    pub id: u32,
    pub col: Col,
    pub loop_name: &'static str,
    pub agent: &'static str,
    pub q: String,
    pub machine: &'static str,
    pub state: String,
    pub t: &'static str,
    pub spark: Vec<f32>,
    pub gate: Option<String>,
    pub unread: bool,
    /// machine icon name (MICONS), synced from the world every frame
    pub micon: &'static str,
    // runtime
    pub decided: Option<(f64, bool)>,
    pub deleting: Option<f64>,
    pub ax: Tween,
    pub ay: Tween,
    pub ah: Tween,
    pub placed: bool,
    pub lift_from: Option<Rect>,
    pub lift: Option<(f64, f32, f32)>,
    pub enter: Option<f64>,
    /// enter style: 0 cardin (6px, act), 1 undo drop-in (-48px, .96), 2 incoming (-28px, .97,
    /// blur 4), 3 FLIP new card (8px, .98, expand x .8)
    pub enter_k: u8,
    pub rect: Rect,
    /// (column, scroll) its tweens were laid out with, so scrolling never glides
    sc: (usize, f32),
}

pub struct Ghost {
    pub card: Card,
    pub rect: Rect,
    pub start: f64,
    pub dir: f32,
    pub rot: f32,
    pub drift: f32,
    pub fall: f32,
}

pub enum Event {
    Approved(bool),
    /// a card was dropped into Settled from another column: first 40 chars of its question
    Settled(String),
}

pub enum UndoAct {
    /// card and its old index in `cards`
    Delete(Card, usize),
    /// card id, the column and index it came from
    Settle { id: u32, prev: Col, idx: usize },
}

/// A pressed card; it lifts after 5px of movement (BRD-15).
pub struct CardDrag {
    pub id: u32,
    pub start: [f32; 2],
    pub on: bool,
    pub pos: [f32; 2],
    grab: [f32; 2],
    pub w: f32,
    pub h: f32,
    pub src: Col,
    src_slot: usize,
    /// column the placeholder is in, and its slot among that column's cards
    pub target: Col,
    pub slot: usize,
    /// pointer is over `target` (highlight)
    pub over: bool,
}

/// After a drop the card glides to the placeholder over fast 160 (BRD-16).
pub struct Glide {
    pub id: u32,
    from: [f32; 2],
    w: f32,
    h: f32,
    start: f64,
    to: Col,
    slot: usize,
    prev: Col,
}

pub struct Board {
    pub cards: Vec<Card>,
    pub ghosts: Vec<Ghost>,
    pub undo: Option<UndoAct>,
    /// whole-board scroll (narrow, stacked layout)
    pub scroll: f32,
    pub max_scroll: f32,
    /// per-column scroll (wide layout: each column scrolls, BRD-03)
    pub cscroll: [f32; 4],
    cmax: [f32; 4],
    /// a card whose copy is flying to/from the session view: its slot stays empty
    pub hidden: Option<u32>,
    /// machine-bar filter (BRD-24): index into `world.machs`
    pub filter: Option<usize>,
    last_filter: Option<usize>,
    filter_name: Option<&'static str>,
    pub drag: Option<CardDrag>,
    pub glide: Option<Glide>,
    /// next layout snaps instead of gliding (the mockup's renderBoard(true))
    pub quiet: bool,
    /// motion Off (MOT-06): no FLIP, no fall, no drop-in
    pub motion_off: bool,
    pub col_rects: [Rect; 4],
    board_rect: Rect,
    ph_rect: Option<Rect>,
    narrow: bool,
    hover_col: Option<usize>,
    shown_once: bool,
    /// INCOMING queue (BRD-22) and the next 14 s tick (real time)
    pub incoming: Vec<Card>,
    pub next_in: f64,
    live_init: bool,
    live_len: usize,
    rng: u64,
}

pub const D_EXPAND: f64 = 0.48;
const D_FAST: f64 = 0.16;
const D_ACT: f64 = 0.2;
const D_LIFT: f64 = D_EXPAND * 1.3;
const D_FALL: f64 = D_EXPAND * 2.2;
const INCOMING_EVERY: f64 = 14.0;
/// one mockup step = 5000 of ours; the mockup's N is 200
const STEP: usize = 5000;
const LIVE_N: usize = 200;
const T105: TStyle = TStyle::new(Font::Sans, 10.5).lh(14.0);

fn enter_dur(k: u8) -> f64 {
    match k {
        0 => D_ACT,
        3 => D_EXPAND * 0.8,
        _ => D_EXPAND,
    }
}

#[allow(clippy::too_many_arguments)]
fn card(id: u32, col: Col, loop_name: &'static str, agent: &'static str, q: &str, machine: &'static str, state: &str, t: &'static str, spark: &[f32], gate: Option<&str>) -> Card {
    Card {
        id,
        col,
        loop_name,
        agent,
        q: q.into(),
        machine,
        state: state.into(),
        t,
        spark: spark.to_vec(),
        gate: gate.map(|s| s.into()),
        unread: false,
        micon: if machine == "rosie" { "cloud" } else { "server" },
        decided: None,
        deleting: None,
        ax: Tween::new(0.0),
        ay: Tween::new(0.0),
        ah: Tween::new(0.0),
        placed: false,
        lift_from: None,
        lift: None,
        enter: None,
        enter_k: 0,
        rect: Rect::default(),
        sc: (9, 0.0),
    }
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

impl Board {
    pub fn new() -> Self {
        use Col::*;
        // SESS with AGOF (BRD-26): mem, nan, b02 Claude Code; gh opencode; exam, exam2 pi;
        // disk Antigravity; everything else Codex.
        let mut cards = vec![
            card(1, Working, "mem-carry", "Claude Code", "Does carrying memory across episodes improve dream recall?", "cthulhu", "b03 · carry2x ahead", "2m", &[], None),
            card(2, Working, "tokenizer", "Codex", "Does a unigram tokenizer beat BPE for the world model?", "rosie", "b01 · 4 of 6 runs done", "9m", &[0.40, 0.41, 0.415, 0.42, 0.418, 0.43, 0.432, 0.44], None),
            card(3, Needs, "gh-fine-tune", "opencode", "Which learning-rate schedule fine-tunes best?", "cthulhu", "Cost gate for b04", "14m", &[0.5, 0.52, 0.55, 0.54, 0.57, 0.58], Some("Approve about 100 GPU-h on cthulhu?")),
            card(4, Needs, "mem-carry", "Claude Code", "Why does carry4x-s2 go NaN at 61k?", "cthulhu", "Agent proposes a rerun with gradient clipping", "3h", &[0.5, 0.52, 0.55, 0.6, 0.9, 1.4, 3.0], Some("Rerun carry4x-s2 with clipping at 1.0?")),
            card(5, Needs, "tokenizer", "Codex", "tok-unigram-s3 ran out of memory on node05", "rosie", "Crashed at 41k · agent suggests batch 32", "6m", &[0.3, 0.35, 0.42, 0.5, 0.61, 0.8, 1.0], Some("Retry tok-unigram-s3 with batch size 32?")),
            card(6, Needs, "dream-recall-v2", "pi", "carry2x cleared the bar. Run the exam?", "cthulhu", "Exam uses seeds 13 to 15, about 12 GPU-h", "22m", &[0.2, 0.24, 0.3, 0.34, 0.37, 0.41], Some("Spend about 12 GPU-h on the exam?")),
            card(7, Needs, "rosie", "Antigravity", "/scratch on rosie is 91% full", "rosie", "Agent found 410 GB of old b00 checkpoints", "41m", &[0.6, 0.66, 0.72, 0.8, 0.86, 0.91], Some("Delete 410 GB of b00 checkpoints?")),
            card(8, Review, "dream-recall-v2", "pi", "Exam passed on seeds 13 to 15", "cthulhu", "+0.041 over control", "1d", &[0.2, 0.25, 0.3, 0.33, 0.36, 0.38], None),
            card(9, Review, "mem-carry", "Claude Code", "b02: no clear answer yet", "cthulhu", "Not sure yet · promoted carry2x", "5h", &[0.1, 0.12, 0.11, 0.13, 0.12], None),
            card(10, Settled, "mem-carry", "Codex", "b01 verdict reviewed", "cthulhu", "", "2d", &[], None),
            card(11, Settled, "rosie", "Codex", "Disk full on rosie fixed", "rosie", "", "3d", &[], None),
            card(12, Settled, "mem-carry", "Codex", "b00 smoke test", "cthulhu", "", "4d", &[], None),
        ];
        cards[7].unread = true;
        let incoming = vec![
            card(101, Needs, "gh-fine-tune", "opencode", "Loss spiked at step 8k on lr 3e-4", "cthulhu", "Agent wants to lower lr to 1e-4 and resume", "now", &[0.5, 0.46, 0.42, 0.4, 0.9, 0.7], Some("Resume from step 7.5k with lr 1e-4?")),
            card(102, Needs, "mem-carry", "Claude Code", "b03 is borderline. Add 3 more seeds?", "cthulhu", "carry4x interval still crosses zero", "now", &[0.1, 0.14, 0.12, 0.16, 0.15, 0.17], Some("Add seeds 6 to 8 for both arms (about 9 GPU-h)?")),
            card(103, Needs, "tokenizer", "Codex", "rosie fair-share is low this week", "rosie", "Jobs wait about 3 h · cthulhu is free", "now", &[0.9, 0.8, 0.7, 0.55, 0.4, 0.3], Some("Move the last 2 tokenizer runs to cthulhu?")),
            card(104, Needs, "dream-recall-v2", "pi", "Why did the exam run on seed 14 stall?", "cthulhu", "No progress for 20 min · GPU idle", "now", &[0.3, 0.4, 0.5, 0.5, 0.5, 0.5], Some("Restart seed 14 from its last checkpoint?")),
        ];
        Board {
            cards,
            ghosts: Vec::new(),
            undo: None,
            scroll: 0.0,
            max_scroll: 0.0,
            cscroll: [0.0; 4],
            cmax: [0.0; 4],
            hidden: None,
            filter: None,
            last_filter: None,
            filter_name: None,
            drag: None,
            glide: None,
            quiet: false,
            motion_off: false,
            col_rects: [Rect::default(); 4],
            board_rect: Rect::default(),
            ph_rect: None,
            narrow: false,
            hover_col: None,
            shown_once: false,
            incoming,
            next_in: -1.0,
            live_init: false,
            live_len: 0,
            rng: 0x1234_5678_9abc_def1,
        }
    }

    /// Needs-you count for the Agents badge (TOP-04). Decided cards drop out at once (BRD-13).
    pub fn needs_count(&self) -> usize {
        self.cards.iter().filter(|c| c.col == Col::Needs && c.deleting.is_none() && c.decided.is_none()).count()
    }

    /// Label for the board's undo button: delete has plain "Undo", settle shows the key (BRD-17).
    pub fn undo_label(&self, mac: bool) -> &'static str {
        match self.undo {
            Some(UndoAct::Settle { .. }) => {
                if mac {
                    "Undo  ⌘Z"
                } else {
                    "Undo  Ctrl Z"
                }
            }
            _ => "Undo",
        }
    }

    /// When the board next needs a frame without input (the 14 s incoming tick, real time).
    pub fn next_wake(&self) -> f64 {
        if self.next_in < 0.0 || self.incoming.is_empty() {
            f64::INFINITY
        } else {
            self.next_in
        }
    }

    fn visible(&self, c: &Card) -> bool {
        self.filter_name.map(|m| c.machine == m).unwrap_or(true)
    }

    /// Wheel: scrolls the column under the pointer (wide) or the whole board (narrow).
    pub fn scroll_by(&mut self, d: f32) {
        match (self.narrow, self.hover_col) {
            (false, Some(ci)) => self.cscroll[ci] = (self.cscroll[ci] + d).clamp(0.0, self.cmax[ci].max(0.0)),
            _ => self.scroll = (self.scroll + d).clamp(0.0, self.max_scroll.max(0.0)),
        }
    }

    pub fn animating(&self, now: f64) -> bool {
        !self.ghosts.is_empty()
            || self.drag.as_ref().map(|d| d.on).unwrap_or(false)
            || self.glide.is_some()
            || self.cards.iter().any(|c| {
                c.ax.active(now) || c.ay.active(now) || c.ah.active(now) || c.lift.is_some() || c.lift_from.is_some() || c.enter.is_some() || c.decided.is_some() || c.deleting.is_some()
            })
    }

    fn rand(&mut self) -> f32 {
        let v = super::chart::xorshift(&mut self.rng);
        (v >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn approve(&mut self, id: u32, now: f64) {
        self.decide(id, now, true);
    }
    pub fn deny(&mut self, id: u32, now: f64) {
        self.decide(id, now, false);
    }
    fn decide(&mut self, id: u32, now: f64, yes: bool) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            if c.decided.is_none() && c.gate.is_some() && c.deleting.is_none() {
                c.decided = Some((now, yes));
            }
        }
    }

    /// Starts the bounce-and-fall (BRD-19); returns the first 36 chars of the question for the
    /// notice. With motion Off the card is removed at once (MOT-06, BRD-20).
    pub fn delete(&mut self, id: u32, now: f64, win_h: f32) -> Option<String> {
        if self.motion_off {
            let i = self.cards.iter().position(|c| c.id == id && c.deleting.is_none())?;
            let mut c = self.cards.remove(i);
            let q: String = c.q.chars().take(36).collect();
            c.placed = false;
            self.undo = Some(UndoAct::Delete(c, i));
            return Some(q);
        }
        let mut dir = if self.rand() < 0.5 { -1.0 } else { 1.0 };
        let r1 = self.rand();
        let r2 = self.rand();
        let c = self.cards.iter_mut().find(|c| c.id == id && c.deleting.is_none())?;
        c.deleting = Some(now);
        let rect = Rect::new(c.ax.get(now), c.ay.get(now), c.rect.w, c.ah.get(now));
        if rect.w <= 0.0 {
            dir = 1.0;
        }
        let q: String = c.q.chars().take(36).collect();
        let ghost = Ghost {
            card: c.clone(),
            rect,
            start: now,
            dir,
            rot: dir * (10.0 + r1 * 12.0),
            drift: dir * (20.0 + r2 * 50.0),
            fall: win_h - rect.y + 60.0,
        };
        self.ghosts.push(ghost);
        Some(q)
    }

    /// Undo the last delete (re-insert with a drop-in) or settle (FLIP back). BRD-17, BRD-20.
    pub fn undo(&mut self, now: f64) -> bool {
        match self.undo.take() {
            Some(UndoAct::Delete(mut c, idx)) => {
                c.deleting = None;
                c.placed = false;
                c.enter = if self.motion_off { None } else { Some(now) };
                c.enter_k = 1;
                c.lift = None;
                c.lift_from = None;
                let i = idx.min(self.cards.len());
                self.cards.insert(i, c);
                true
            }
            Some(UndoAct::Settle { id, prev, idx }) => {
                let Some(pos) = self.cards.iter().position(|c| c.id == id && c.deleting.is_none()) else { return false };
                let mut c = self.cards.remove(pos);
                c.col = prev;
                if !self.motion_off && c.placed {
                    c.lift_from = Some(Rect::new(c.ax.get(now), c.ay.get(now), c.rect.w, c.ah.get(now)));
                }
                let i = idx.min(self.cards.len());
                self.cards.insert(i, c);
                true
            }
            None => false,
        }
    }

    /// Put the dropped card into its new column and slot; quiet re-render (BRD-16).
    fn commit_glide(&mut self, ev: &mut Vec<Event>) {
        let Some(g) = self.glide.take() else { return };
        let Some(pos) = self.cards.iter().position(|c| c.id == g.id) else { return };
        let mut c = self.cards.remove(pos);
        c.col = g.to;
        let q40: String = c.q.chars().take(40).collect();
        let idxs: Vec<usize> = self.cards.iter().enumerate().filter(|(_, x)| x.col == g.to && self.visible(x)).map(|(i, _)| i).collect();
        let ins = if g.slot < idxs.len() {
            idxs[g.slot]
        } else if let Some(&l) = idxs.last() {
            l + 1
        } else {
            pos.min(self.cards.len())
        };
        self.cards.insert(ins, c);
        self.quiet = true;
        if g.to == Col::Settled && g.prev != Col::Settled {
            self.undo = Some(UndoAct::Settle { id: g.id, prev: g.prev, idx: pos });
            ev.push(Event::Settled(q40));
        }
    }

    pub fn update(&mut self, now: f64) -> Vec<Event> {
        let mut ev = Vec::new();
        // approve/deny: after fast + 180 ms the card FLIPs to the top of Working (BRD-12)
        let mut moved: Option<usize> = None;
        for (i, c) in self.cards.iter_mut().enumerate() {
            if let Some((t, yes)) = c.decided {
                if now >= t + D_FAST + 0.18 {
                    c.decided = None;
                    c.gate = None;
                    c.col = Col::Working;
                    c.state = if yes { "Approved · agent is on it".into() } else { "Denied · agent will propose another plan".into() };
                    if c.placed {
                        c.lift_from = Some(Rect::new(c.ax.get(now), c.ay.get(now), c.rect.w, c.ah.get(now)));
                    }
                    ev.push(Event::Approved(yes));
                    moved = Some(i);
                    break;
                }
            }
        }
        if let Some(i) = moved {
            let c = self.cards.remove(i);
            self.cards.insert(0, c);
        }
        // delete: the card leaves the layout a quarter into the fall so the gap closes
        if let Some(i) = self.cards.iter().position(|c| c.deleting.map(|t| now >= t + D_FALL * 0.24).unwrap_or(false)) {
            let mut c = self.cards.remove(i);
            c.placed = false;
            self.undo = Some(UndoAct::Delete(c, i));
        }
        self.ghosts.retain(|g| now < g.start + D_FALL);
        if self.glide.as_ref().map(|g| now >= g.start + D_FAST + 0.01).unwrap_or(false) {
            self.commit_glide(&mut ev);
        }
        for c in &mut self.cards {
            if let Some(t) = c.enter {
                if now >= t + enter_dur(c.enter_k) {
                    c.enter = None;
                }
            }
            if let Some((t, _, _)) = c.lift {
                if now >= t + D_LIFT {
                    c.lift = None;
                }
            }
        }
        ev
    }
}

// ---------------- drawing ----------------

fn card_height(p: &mut Painter, c: &Card, w: f32) -> f32 {
    if c.col == Col::Settled {
        return 8.0 + 16.0 + 2.0 + 17.0 + 8.0;
    }
    let qh = p.measure_box(w - 24.0, 2, &c.q, &T135M)[1];
    let mut h = 12.0 + 16.0 + 6.0 + qh + 8.0 + 30.0 + 8.0 + 16.0 + 10.0;
    if c.gate.is_some() {
        h += 8.0 + 9.0 + 17.0 + 8.0 + 26.0;
    }
    h
}

fn spark_color(c: &Card) -> Rgba {
    match c.col {
        Col::Needs => WAIT(),
        Col::Review => OK(),
        _ => C2(),
    }
}

/// Dashed rounded rect, 1px (the mockup's `border:1px dashed`).
fn dashed_rrect(p: &mut Painter, r: Rect, rad: f32, c: Rgba) {
    use std::f32::consts::PI;
    let (dash, gap) = (4.0, 3.0);
    let mut seg = |a: [f32; 2], b: [f32; 2]| {
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        if len <= 0.0 {
            return;
        }
        let n = ((len + gap) / (dash + gap)).floor().max(1.0);
        let step = len / n;
        let (ux, uy) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
        let d = (step - gap).max(1.0);
        let mut s = (step - d) * 0.5;
        while s < len - 0.1 {
            let e = (s + d).min(len);
            p.line([a[0] + ux * s, a[1] + uy * s], [a[0] + ux * e, a[1] + uy * e], 1.0, c);
            s += step;
        }
    };
    let h = 0.5;
    seg([r.x + rad, r.y + h], [r.r() - rad, r.y + h]);
    seg([r.r() - h, r.y + rad], [r.r() - h, r.b() - rad]);
    seg([r.r() - rad, r.b() - h], [r.x + rad, r.b() - h]);
    seg([r.x + h, r.b() - rad], [r.x + h, r.y + rad]);
    let ra = rad - h;
    let sw = PI * 0.25;
    for (cx, cy, a0) in [(r.x + rad, r.y + rad, PI * 1.5), (r.r() - rad, r.y + rad, 0.0), (r.r() - rad, r.b() - rad, PI * 0.5), (r.x + rad, r.b() - rad, PI)] {
        p.arc(cx, cy, ra, 1.0, a0 + sw * 0.5, sw, c);
    }
}

/// Working status: three 3px dots, one lit, stepping every 320 ms (LIVE-03).
fn dots(p: &mut Painter, x: f32, cy: f32, step: usize, c: Rgba) {
    for i in 0..3 {
        let a = if i == step % 3 { 1.0 } else { 0.3 };
        p.circle(x + 2.0 + i as f32 * 5.0, cy, 1.5, [c[0], c[1], c[2], c[3] * a]);
    }
}

/// Draw one card at r. `hits` is Some for the live (interactive) copy.
pub(super) fn draw_card(p: &mut Painter, c: &Card, r: Rect, hover: Option<Hit>, dot_step: usize, now: f64, hits: Option<&mut Vec<(Rect, Hit)>>) {
    let hovered = matches!(hover, Some(Hit::Card(i)) | Some(Hit::Approve(i)) | Some(Hit::Deny(i)) | Some(Hit::Delete(i)) if i == c.id);
    let settled = c.col == Col::Settled;
    p.save();
    if settled && !hovered {
        p.opacity *= 0.75;
    }
    if hovered {
        p.shadow(r, 12.0, 6.0, 20.0, [0.0, 0.0, 0.0, 0.12]);
    }
    let border = if hovered { alpha(FG(), 0.22) } else { LINE() };
    p.rect_border(r, 12.0, PANE(), 1.0, border);
    if c.unread {
        p.circle(r.x + 7.0, r.y + 18.0, 2.0, OK());
    }
    let (px, py) = if settled { (10.0, 8.0) } else { (12.0, 12.0) };
    let x = r.x + px;
    let mut y = r.y + py;
    let iw = r.w - 2.0 * px;
    // top row: status icon, loop, agent chip, time (or × on hover)
    let cy = y + 8.0;
    match c.col {
        Col::Working => dots(p, x, cy, dot_step, RUN()),
        Col::Needs => svgicon::icon(p, if c.gate.is_some() { "shield" } else { "msg" }, x, cy - 7.0, 14.0, WAIT()),
        Col::Review => svgicon::icon(p, "done", x, cy - 7.0, 14.0, OK()),
        Col::Settled => svgicon::icon(p, "check", x, cy - 7.0, 14.0, MUTE()),
    }
    let mut tx = x + 14.0 + 7.0;
    let nw = p.text_mid(tx, cy, c.loop_name, &T12, MUTE(), Align::Left)[0];
    tx += nw + 7.0;
    if !settled && !c.agent.is_empty() {
        let aw = p.measure(c.agent, &T105)[0];
        let chip = Rect::new(tx, cy - 8.0, aw + 12.0, 16.0);
        p.rect(chip, 5.0, H6());
        p.text_mid(chip.x + 6.0, cy, c.agent, &T105, MUTE(), Align::Left);
    }
    let del = Rect::new(r.r() - px + 4.0 - 20.0, cy - 10.0, 20.0, 20.0);
    let show_del = hovered && c.decided.is_none();
    if show_del {
        let del_hover = hover == Some(Hit::Delete(c.id));
        if del_hover {
            p.rect(del, 6.0, H8());
        }
        svgicon::icon(p, "x", del.cx() - 6.0, del.cy() - 6.0, 12.0, if del_hover { BAD() } else { MUTE() });
    } else {
        p.text_mid(r.r() - px, cy, c.t, &T12, MUTE(), Align::Right);
    }
    y += 16.0;
    let mut hit_list: Vec<(Rect, Hit)> = vec![(r, Hit::Card(c.id))];
    if show_del {
        hit_list.push((del, Hit::Delete(c.id)));
    }
    if settled {
        y += 2.0;
        p.text_box(x, y, iw, 1, &c.q, &T125, FG());
        if let Some(h) = hits {
            h.extend(hit_list);
        }
        p.restore();
        return;
    }
    y += 6.0;
    let qh = p.text_box(x, y, iw, 2, &c.q, &T135M, FG())[1];
    y += qh + 8.0;
    // sparkline, 30px, 12 % fill (BRD-07)
    let sc = spark_color(c);
    if c.spark.len() > 1 {
        let mn = c.spark.iter().cloned().fold(f32::INFINITY, f32::min);
        let mx = c.spark.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let rng = if mx - mn > 0.0 { mx - mn } else { 1.0 };
        let n = c.spark.len() - 1;
        let pts: Vec<[f32; 2]> = c.spark.iter().enumerate().map(|(i, v)| [x + iw * i as f32 / n as f32, y + 28.0 - (v - mn) / rng * 26.0]).collect();
        p.area(&pts, y + 30.0, alpha(sc, 0.12), alpha(sc, 0.12));
        p.polyline(&pts, 1.5, sc);
    }
    y += 30.0 + 8.0;
    // footer: machine icon and name · state (BRD-08)
    let fcy = y + 8.0;
    let mc = alpha(FG(), 0.8);
    svgicon::icon(p, c.micon, x, fcy - 6.0, 12.0, mc);
    let mw = p.text_mid(x + 17.0, fcy, c.machine, &T12, mc, Align::Left)[0];
    let dx = x + 17.0 + mw + 8.0;
    let dw = p.text_mid(dx, fcy, "·", &T12, MUTE(), Align::Left)[0];
    let sx = dx + dw + 8.0;
    p.text_box(sx, fcy - 8.0, (r.r() - px - sx).max(10.0), 1, &c.state, &T12, MUTE());
    y += 16.0;
    // gate box (BRD-09, BRD-12)
    if let Some(g) = &c.gate {
        y += 8.0;
        p.hline(x, r.r() - px, y, LINE());
        y += 9.0;
        p.text(x, y, g, &T125, FG(), Align::Left);
        y += 17.0 + 8.0;
        let decided = c.decided;
        let k = decided.map(|(t, _)| ease((((now - t) / D_FAST) as f32).clamp(0.0, 1.0))).unwrap_or(0.0);
        let mut bx = x;
        for (yes, label, done) in [(true, "Approve", "Approved"), (false, "Deny", "Denied")] {
            let is_done = decided.map(|d| d.1 == yes).unwrap_or(false);
            let text = if is_done { done } else { label };
            let tw = p.measure(text, &T12M)[0];
            let bw = tw + 22.0 + if is_done { 18.0 } else { 0.0 };
            let b = Rect::new(bx, y, bw, 26.0);
            let h = if yes { Hit::Approve(c.id) } else { Hit::Deny(c.id) };
            let hov = hover == Some(h) && decided.is_none();
            if is_done {
                let base = if yes { WAIT() } else { [0.0; 4] };
                let f = crate::gfx::paint::mix(base, OK(), k);
                p.rect_border(b, 7.0, f, 1.0, crate::gfx::paint::mix(if yes { WAIT() } else { LINE() }, OK(), k));
                svgicon::icon(p, "check", b.x + 11.0, b.cy() - 6.0, 12.0, BG());
                p.text_mid(b.x + 11.0 + 18.0, b.cy(), text, &T12M, BG(), Align::Left);
            } else if yes {
                let f = if hov { crate::gfx::paint::mix(WAIT(), FG(), 0.15) } else { WAIT() };
                p.rect_border(b, 7.0, f, 1.0, f);
                p.text_mid(b.cx(), b.cy(), text, &T12M, BG(), Align::Center);
            } else {
                p.rect_border(b, 7.0, if hov { H8() } else { [0.0; 4] }, 1.0, LINE());
                p.text_mid(b.cx(), b.cy(), text, &T12M, FG(), Align::Center);
            }
            if decided.is_none() {
                hit_list.push((b, h));
            }
            bx = b.r() + 6.0;
        }
    }
    if let Some(h) = hits {
        h.extend(hit_list);
    }
    p.restore();
}

/// Draw a card into an offscreen sprite and composite it with a transform.
#[allow(clippy::too_many_arguments)]
fn sprite_card(p: &mut Painter, c: &Card, r: Rect, dot_step: usize, now: f64, dx: f32, dy: f32, rot: f32, scale: f32, a: f32, blur: f32, shadow: (f32, f32, f32)) {
    const M: f32 = 3.0;
    let id = p.begin_sprite(r.w + 2.0 * M, r.h + 2.0 * M);
    draw_card(p, c, Rect::new(M, M, r.w, r.h), None, dot_step, now, None);
    p.end_sprite();
    let cx = r.cx() + dx;
    let cy = r.cy() + dy;
    let (sdy, sblur, sa) = shadow;
    if sa > 0.0 {
        let sr = Rect::new(cx - r.w * 0.5 * scale, cy - r.h * 0.5 * scale, r.w * scale, r.h * scale);
        p.shadow(sr, 12.0, sdy, sblur, [0.0, 0.0, 0.0, sa * a]);
    }
    p.draw_sprite_blur(id, cx, cy, rot, scale, a, blur);
}

enum Item {
    Card(usize),
    Ph,
    Empty,
}

impl App {
    pub fn draw_board(&mut self, p: &mut Painter, area: Rect) {
        let now = self.now;
        let narrow = self.narrow;
        let motion_off = self.board.motion_off;
        // sync machine icons and the filter's machine name
        let micons: Vec<(&'static str, &'static str)> = self.world.machs.iter().map(|m| (m.name, svgicon::MICONS[m.icon as usize % svgicon::MICONS.len()].0)).collect();
        for c in &mut self.board.cards {
            if let Some((_, ic)) = micons.iter().find(|(n, _)| *n == c.machine) {
                c.micon = ic;
            }
        }
        if !self.board.live_init {
            self.board_live_init();
        }
        self.board.filter_name = self.board.filter.and_then(|k| self.world.machs.get(k)).map(|m| m.name);
        self.board.last_filter = self.board.filter;
        let bx = area.x + 10.0;
        let bw = area.w - 20.0;
        let mut crs = [Rect::default(); 4];
        if !narrow {
            let cw = (bw - 220.0 - 30.0) / 3.0;
            for (i, cr) in crs.iter_mut().enumerate() {
                let x = bx + i as f32 * (cw + 10.0);
                *cr = Rect::new(x, area.y, if i == 3 { 220.0 } else { cw }, area.h - 10.0);
            }
        }
        self.board.narrow = narrow;
        self.board.board_rect = Rect::new(bx, area.y, bw, area.h - 10.0);
        self.hits.push((area, Hit::BoardBg));
        // drag state: which card is out of the flow, where the placeholder sits
        let (out_id, ph) = if let Some(d) = self.board.drag.as_ref().filter(|d| d.on) {
            (Some(d.id), Some((d.target, d.slot, d.h, d.over)))
        } else if let Some(g) = &self.board.glide {
            (Some(g.id), Some((g.to, g.slot, g.h, false)))
        } else {
            (None, None)
        };
        let snap_all = self.board.quiet || motion_off || out_id.is_some();
        let quiet = self.board.quiet || motion_off;
        let gscroll = self.board.scroll;
        let mut sy = area.y - gscroll;
        let mut content_bottom: f32 = 0.0;
        // layout pass
        let mut targets: Vec<(usize, Rect, usize)> = Vec::new();
        let mut empties: Vec<(Rect, usize)> = Vec::new();
        let mut ph_rect: Option<(Rect, bool)> = None;
        let mut col_areas = [Rect::default(); 4];
        let mut in_layout = vec![false; self.board.cards.len()];
        for (ci, col) in COLS.iter().enumerate() {
            let s = if narrow { gscroll } else { self.board.cscroll[ci] };
            let cr = if narrow { Rect::new(bx, sy, bw, 0.0) } else { crs[ci] };
            let mut items: Vec<Item> = Vec::new();
            let mut count = 0;
            for (i, c) in self.board.cards.iter().enumerate() {
                if c.col != *col || !self.board.visible(c) {
                    continue;
                }
                count += 1;
                if Some(c.id) == out_id {
                    continue;
                }
                items.push(Item::Card(i));
            }
            if let Some((pc, slot, _, _)) = ph {
                if pc == *col {
                    let at = slot.min(items.len());
                    items.insert(at, Item::Ph);
                }
            }
            if items.is_empty() {
                items.push(Item::Empty);
            }
            let cards_top = cr.y + 34.0;
            let mut y = cards_top + 2.0 - if narrow { 0.0 } else { s };
            let cardw = cr.w - 12.0;
            let y_start = y;
            for it in &items {
                let h = match it {
                    Item::Card(i) => {
                        let h = card_height(p, &self.board.cards[*i], cardw);
                        targets.push((*i, Rect::new(cr.x + 6.0, y, cardw, h), ci));
                        in_layout[*i] = true;
                        h
                    }
                    Item::Ph => {
                        let (_, _, h, over) = ph.unwrap();
                        ph_rect = Some((Rect::new(cr.x + 6.0, y, cardw, h), over));
                        h
                    }
                    Item::Empty => {
                        empties.push((Rect::new(cr.x + 6.0, y, cardw, 60.0), ci));
                        60.0
                    }
                };
                y += h + 8.0;
            }
            let content_h = (y - 8.0 - y_start) + 2.0 + 12.0;
            // header: name, 70 % rule, count (BRD-02)
            let hy = cr.y + 17.0;
            p.text_mid(cr.x + 12.0, hy, NAMES[ci], &T12M, MUTE(), Align::Left);
            let nw = p.measure(NAMES[ci], &T12M)[0];
            let cnt = count.to_string();
            let cw_ = p.measure(&cnt, &T12)[0];
            p.save();
            p.opacity *= 0.7;
            p.hline(cr.x + 12.0 + nw + 8.0, cr.r() - 12.0 - cw_ - 8.0, hy, LINE());
            p.restore();
            p.text_mid(cr.r() - 12.0, hy, &cnt, &T12, MUTE(), Align::Right);
            if narrow {
                let colr = Rect::new(cr.x, cr.y, cr.w, 34.0 + content_h);
                self.board.col_rects[ci] = colr;
                col_areas[ci] = Rect::new(cr.x + 4.0, cards_top, cr.w - 8.0, content_h);
                sy = colr.b() + 6.0;
                content_bottom = content_bottom.max(sy + gscroll);
            } else {
                self.board.col_rects[ci] = cr;
                col_areas[ci] = Rect::new(cr.x + 4.0, cards_top, cr.w - 8.0, cr.b() - cards_top);
                self.board.cmax[ci] = (content_h - (cr.b() - cards_top)).max(0.0);
                self.board.cscroll[ci] = self.board.cscroll[ci].min(self.board.cmax[ci]);
            }
        }
        self.board.max_scroll = if narrow { (content_bottom - (area.b() - 10.0)).max(0.0) } else { 0.0 };
        self.board.hover_col = if narrow { None } else { (0..4).find(|&i| self.board.col_rects[i].contains(self.mouse)) };
        self.board.ph_rect = ph_rect.map(|x| x.0);
        // cards that left the layout (filtered out, deleted) enter again when they come back;
        // the dragged card keeps its place
        for (i, c) in self.board.cards.iter_mut().enumerate() {
            if !in_layout[i] && Some(c.id) != out_id {
                c.placed = false;
            }
        }
        // apply targets to tweens (FLIP: layout changes glide over expand, BRD-14)
        let first = !self.board.shown_once;
        for (i, t, ci) in &targets {
            let s = if narrow { gscroll } else { self.board.cscroll[*ci] };
            let c = &mut self.board.cards[*i];
            if c.placed && c.sc.0 == *ci && !narrow {
                let d = s - c.sc.1;
                if d != 0.0 {
                    c.ay.from -= d;
                    c.ay.to -= d;
                }
            }
            c.sc = (*ci, s);
            c.rect = *t;
            if !c.placed {
                c.ax.snap(t.x);
                c.ay.snap(t.y);
                c.ah.snap(t.h);
                c.placed = true;
                if c.enter.is_none() && !quiet {
                    c.enter = Some(now);
                    c.enter_k = if first { 0 } else { 3 };
                }
                if motion_off {
                    c.enter = None;
                }
            } else if let Some(from) = c.lift_from.take() {
                c.ax.snap(t.x);
                c.ay.snap(t.y);
                if motion_off {
                    c.ah.snap(t.h);
                } else {
                    c.ah = Tween { from: from.h, to: t.h, start: now, dur: D_LIFT as f32, linear: false };
                    c.lift = Some((now, from.x - t.x, from.y - t.y));
                }
            } else if snap_all {
                c.ax.snap(t.x);
                c.ay.snap(t.y);
                c.ah.snap(t.h);
            } else {
                c.ax.set(t.x, now, D_EXPAND as f32);
                c.ay.set(t.y, now, D_EXPAND as f32);
                c.ah.set(t.h, now, D_EXPAND as f32);
            }
        }
        self.board.shown_once = true;
        self.board.quiet = false;
        // draw pass, column by column (each column clips its cards)
        let hover = if self.palette.open || out_id.is_some() { None } else { self.hover };
        let dot = self.dot_step;
        let mut lifted: Vec<(usize, Rect)> = Vec::new();
        let filt = self.board.filter_name;
        for ci in 0..4 {
            let ca = col_areas[ci];
            p.save();
            p.clip_to(if narrow { Rect::new(area.x, area.y, area.w, area.h) } else { Rect::new(ca.x - 4.0, ca.y, ca.w + 8.0, ca.h) });
            // drop target highlight (BRD-15)
            let target_here = ph_rect.map(|(_, over)| over).unwrap_or(false) && ph.map(|x| col_index(x.0) == ci).unwrap_or(false);
            if target_here {
                p.rect(ca, 12.0, H4());
            }
            if let Some((r, over)) = ph_rect {
                if ph.map(|x| col_index(x.0) == ci).unwrap_or(false) {
                    if over {
                        p.rect(r, 12.0, H4());
                    }
                    dashed_rrect(p, r, 12.0, alpha(FG(), if over { 0.45 } else { 0.25 }));
                }
            }
            for (r, ei) in &empties {
                if *ei != ci {
                    continue;
                }
                dashed_rrect(p, *r, 12.0, LINE());
                let msg = match (filt, COLS[ci]) {
                    (Some(m), _) => format!("Nothing on {}", m),
                    (None, Col::Needs) => "All clear. Agents ask here when they need you.".to_string(),
                    _ => "Nothing here".to_string(),
                };
                p.text_mid(r.cx(), r.cy(), &msg, &T12, MUTE(), Align::Center);
            }
            for (i, _, tci) in &targets {
                if *tci != ci {
                    continue;
                }
                let c = &self.board.cards[*i];
                let r = Rect::new(c.ax.get(now), c.ay.get(now), c.rect.w, c.ah.get(now));
                if c.deleting.is_some() || self.board.hidden == Some(c.id) {
                    continue;
                }
                if c.lift.is_some() || (c.enter.is_some() && (c.enter_k == 1 || c.enter_k == 2)) {
                    lifted.push((*i, r));
                    continue;
                }
                if r.b() < area.y || r.y > area.b() {
                    continue;
                }
                if let (Some(t0), k) = (c.enter, c.enter_k) {
                    // cardin (6px) or FLIP new card (8px)
                    let e = ease(((now - t0) / enter_dur(k)) as f32);
                    let dy = if k == 0 { 6.0 } else { 8.0 };
                    p.save();
                    p.opacity *= e;
                    draw_card(p, c, r.translate(0.0, dy * (1.0 - e)), hover, dot, now, Some(&mut self.hits));
                    p.restore();
                    continue;
                }
                draw_card(p, c, r, hover, dot, now, Some(&mut self.hits));
                if hover == Some(Hit::Delete(c.id)) {
                    if let Some(dr) = self.hits.iter().rev().find(|(_, h)| *h == Hit::Delete(c.id)).map(|x| x.0) {
                        self.tips.push((dr, "Delete".into()));
                    }
                }
            }
            p.restore();
        }
        // moving cards above the others (layer 1), via sprites so they can tilt
        p.save();
        p.layer(1);
        for (i, r) in lifted {
            let c = &self.board.cards[i];
            if let Some((t0, dx, dy)) = c.lift {
                let e = ease(((now - t0) / D_LIFT) as f32);
                let sgn = if dx > 0.0 { 1.0 } else { -1.0 };
                let (tx, ty, s, rot, sh) = if e < 0.45 {
                    let k = e / 0.45;
                    (lerp(dx, dx * 0.45, k), lerp(dy, dy * 0.45 - 26.0, k), lerp(1.0, 1.04, k), lerp(0.0, sgn * 1.5, k), k)
                } else {
                    let k = (e - 0.45) / 0.55;
                    (lerp(dx * 0.45, 0.0, k), lerp(dy * 0.45 - 26.0, 0.0, k), lerp(1.04, 1.0, k), lerp(sgn * 1.5, 0.0, k), 1.0 - k)
                };
                sprite_card(p, c, r, dot, now, tx, ty, rot.to_radians(), s, 1.0, 0.0, (22.0 * sh, 50.0 * sh + 0.5, 0.35 * sh));
            } else if let Some(t0) = c.enter {
                let e = ease(((now - t0) / D_EXPAND) as f32);
                if c.enter_k == 2 {
                    sprite_card(p, c, r, dot, now, 0.0, lerp(-28.0, 0.0, e), 0.0, lerp(0.97, 1.0, e), e.clamp(0.0, 1.0), 4.0 * (1.0 - e).max(0.0), (0.0, 0.0, 0.0));
                } else {
                    sprite_card(p, c, r, dot, now, 0.0, lerp(-48.0, 0.0, e), 0.0, lerp(0.96, 1.0, e), e.clamp(0.0, 1.0), 0.0, (0.0, 0.0, 0.0));
                }
            }
        }
        // the dragged card follows the pointer; after the drop it glides to the placeholder
        let lift_card = |b: &Board| -> Option<(usize, Rect, f32)> {
            if let Some(d) = b.drag.as_ref().filter(|d| d.on) {
                let i = b.cards.iter().position(|c| c.id == d.id)?;
                return Some((i, Rect::new(d.pos[0] - d.grab[0], d.pos[1] - d.grab[1], d.w, d.h), 0.0));
            }
            if let Some(g) = &b.glide {
                let i = b.cards.iter().position(|c| c.id == g.id)?;
                let to = b.ph_rect.unwrap_or(Rect::new(g.from[0], g.from[1], g.w, g.h));
                let k = ease((((now - g.start) / D_FAST) as f32).clamp(0.0, 1.0));
                return Some((i, Rect::new(lerp(g.from[0], to.x, k), lerp(g.from[1], to.y, k), g.w, g.h), k));
            }
            None
        };
        if let Some((i, r, k)) = lift_card(&self.board) {
            let c = self.board.cards[i].clone();
            let rot = lerp(1.2, 0.0, k);
            let s = lerp(1.02, 1.0, k);
            sprite_card(p, &c, r, dot, now, 0.0, 0.0, rot.to_radians(), s, 1.0, 0.0, (18.0, 40.0, 0.3 * (1.0 - k)));
        }
        p.restore();
        // falling ghosts: above everything except overlays
        p.save();
        p.layer(2);
        for g in &self.board.ghosts {
            let t = ((now - g.start) / D_FALL) as f32;
            let (tx, ty, s, rot) = if t < 0.2 {
                let u = bezier(0.2, 0.9, 0.3, 1.0, t / 0.2);
                (0.0, lerp(0.0, -24.0, u), lerp(1.0, 1.03, u), lerp(0.0, -g.dir * 2.0, u))
            } else {
                let u = bezier(0.5, 0.0, 1.0, 0.5, ((t - 0.2) / 0.8).min(1.0));
                (lerp(0.0, g.drift, u), lerp(-24.0, g.fall, u), lerp(1.03, 1.0, u), lerp(-g.dir * 2.0, g.rot, u))
            };
            let a = if t < 0.7 { 1.0 } else { 1.0 - (t - 0.7) / 0.3 };
            sprite_card(p, &g.card, g.rect, dot, now, tx, ty, rot.to_radians(), s, a.max(0.0), 0.0, (0.0, 0.0, 0.0));
        }
        p.restore();
    }
}

/// Card height for a given width (the session expander's copy is drawn at the card's size).
pub(super) fn height_of(p: &mut Painter, c: &Card, w: f32) -> f32 {
    card_height(p, c, w)
}

/// The live `mem` card's spark: carry2x seed 1, every 10th mockup step, up to carry4x's length.
fn live_spark(w: &super::model::World, l: usize) -> Vec<f32> {
    (0..LIVE_N).step_by(10).take(l.div_ceil(10)).map(|i| w.series.mean(1, 0, i * STEP, (i + 1) * STEP)).collect()
}

impl App {
    /// Board pointer-down. Returns true when it handled the hit.
    pub fn board_down(&mut self, h: Option<Hit>, p: [f32; 2]) -> bool {
        match h {
            Some(Hit::Approve(id)) => self.board.approve(id, self.now),
            Some(Hit::Deny(id)) => self.board.deny(id, self.now),
            Some(Hit::Delete(id)) => {
                if let Some(name) = self.board.delete(id, self.now, self.size[1]) {
                    self.notice(format!("Deleted “{}” · loop.delete", name), true, 5.0);
                }
            }
            Some(Hit::Undo(super::UndoKind::Board)) => {
                if self.board.undo(self.now) {
                    self.notices.retain(|n| n.undo != Some(super::UndoKind::Board));
                }
            }
            Some(Hit::Card(id)) => {
                // a click opens the session; 5px of movement lifts the card (BRD-15, BRD-18)
                if self.board.glide.is_some() {
                    return true;
                }
                self.press_card = None;
                let (src, w, hh) = match self.board.cards.iter().find(|c| c.id == id) {
                    Some(c) => (c.col, c.rect.w, c.ah.get(self.now)),
                    None => return true,
                };
                self.board.drag = Some(CardDrag { id, start: p, on: false, pos: p, grab: [0.0; 2], w, h: hh, src, src_slot: 0, target: src, slot: 0, over: false });
                self.drag = Some(super::Drag::Board { last: p });
            }
            Some(Hit::BoardBg) => {
                self.drag = Some(super::Drag::Board { last: p });
            }
            _ => return false,
        }
        true
    }

    /// Pointer move while a board drag is active.
    pub fn board_move(&mut self, p: [f32; 2]) {
        let now = self.now;
        if self.board.drag.is_some() {
            let b = &mut self.board;
            let d = b.drag.as_ref().unwrap();
            if !d.on {
                if ((p[0] - d.start[0]).powi(2) + (p[1] - d.start[1]).powi(2)).sqrt() <= 5.0 {
                    return;
                }
                let id = d.id;
                let Some(c) = b.cards.iter().find(|c| c.id == id && c.deleting.is_none() && c.decided.is_none()) else {
                    b.drag = None;
                    return;
                };
                let r = Rect::new(c.ax.get(now), c.ay.get(now), c.rect.w, c.ah.get(now));
                let src = c.col;
                let src_slot = b.cards.iter().filter(|x| x.col == src && b.visible(x)).position(|x| x.id == id).unwrap_or(0);
                let d = b.drag.as_mut().unwrap();
                d.on = true;
                d.grab = [d.start[0] - r.x, d.start[1] - r.y];
                d.w = r.w;
                d.h = r.h;
                d.src = src;
                d.src_slot = src_slot;
                d.target = src;
                d.slot = src_slot;
            }
            let id = b.drag.as_ref().unwrap().id;
            let ci = (0..4).find(|&i| b.col_rects[i].contains(p));
            let slot = ci.map(|ci| {
                let col = COLS[ci];
                b.cards.iter().filter(|x| x.col == col && x.id != id && b.visible(x)).position(|x| x.rect.y + x.rect.h * 0.5 > p[1]).unwrap_or_else(|| b.cards.iter().filter(|x| x.col == col && x.id != id && b.visible(x)).count())
            });
            let inside = b.board_rect.contains(p);
            let d = b.drag.as_mut().unwrap();
            d.pos = p;
            d.over = ci.is_some();
            match (ci, slot) {
                (Some(ci), Some(s)) => {
                    d.target = COLS[ci];
                    d.slot = s;
                }
                // between columns: keep the last slot; off the board: back home (BRD-16)
                _ if !inside => {
                    d.target = d.src;
                    d.slot = d.src_slot;
                }
                _ => {}
            }
            return;
        }
        if let Some(super::Drag::Board { last }) = &mut self.drag {
            let dy = p[1] - last[1];
            *last = p;
            self.board.scroll_by(-dy);
        }
    }

    /// Pointer up (always called; check your own state).
    pub fn board_up(&mut self, p: [f32; 2]) {
        let _ = p;
        self.press_card = None;
        let Some(d) = self.board.drag.take() else { return };
        if !d.on {
            if self.view == super::ViewKind::Agents {
                self.open_session(d.id);
            }
            return;
        }
        self.board.glide = Some(Glide {
            id: d.id,
            from: [d.pos[0] - d.grab[0], d.pos[1] - d.grab[1]],
            w: d.w,
            h: d.h,
            start: self.now,
            to: d.target,
            slot: d.slot,
            prev: d.src,
        });
        if self.board.motion_off {
            let mut ev = Vec::new();
            self.board.commit_glide(&mut ev);
            self.board_events(ev);
        }
    }

    /// Mod+Z: undo the last settle (or delete). Returns true when something was undone.
    pub fn board_undo_key(&mut self) -> bool {
        if self.board.undo(self.now) {
            self.notices.retain(|n| n.undo != Some(super::UndoKind::Board));
            true
        } else {
            false
        }
    }

    /// Per-frame board timers: motion mode, the 14 s incoming questions, the live mem card.
    pub fn board_tick(&mut self) {
        self.board.motion_off = self.prefs.mult() <= 0.0;
        // a drag that lost its pointer (view switch) puts the card back
        if self.board.drag.is_some() && !matches!(self.drag, Some(super::Drag::Board { .. })) {
            self.board.drag = None;
            self.board.quiet = true;
        }
        if self.board.next_in < 0.0 {
            self.board.next_in = self.rnow + INCOMING_EVERY;
        }
        if self.rnow >= self.board.next_in {
            self.board.next_in += INCOMING_EVERY;
            if self.rnow - self.board.next_in > INCOMING_EVERY {
                self.board.next_in = self.rnow + INCOMING_EVERY;
            }
            self.board_incoming();
        }
        // live mem card (BRD-07, BRD-25)
        let l = self.world.len[2] / STEP;
        if !self.board.live_init {
            self.board_live_init();
        } else if l != self.board.live_len && (l % 5 == 0 || l >= LIVE_N) && self.view == super::ViewKind::Agents && self.exp.is_none() && self.board.drag.is_none() && self.board.glide.is_none() {
            self.board.live_len = l;
            let sp = live_spark(&self.world, l);
            if let Some(c) = self.board.cards.iter_mut().find(|c| c.id == 1) {
                c.spark = sp;
                c.state = if l < LIVE_N { format!("b03 · {}/200k · carry2x ahead", l) } else { "b03 finished · verdict ready".into() };
            }
        }
    }

    fn board_live_init(&mut self) {
        let l = self.world.len[2] / STEP;
        self.board.live_init = true;
        self.board.live_len = l;
        let sp = live_spark(&self.world, l);
        if let Some(c) = self.board.cards.iter_mut().find(|c| c.id == 1) {
            c.spark = sp;
        }
    }

    /// Insert the next INCOMING card at the top of Needs you (BRD-22). Skipped when Needs you
    /// already has 4, a card is lifted, or the session is expanding.
    pub fn board_incoming(&mut self) -> bool {
        let b = &self.board;
        if b.incoming.is_empty() || b.cards.iter().filter(|c| c.col == Col::Needs).count() >= 4 || b.drag.as_ref().map(|d| d.on).unwrap_or(false) || b.glide.is_some() || self.exp.is_some() {
            return false;
        }
        let mut c = self.board.incoming.remove(0);
        c.unread = true;
        if !self.board.motion_off {
            c.enter = Some(self.now);
            c.enter_k = 2;
        }
        let q = c.q.clone();
        let i = self.board.cards.iter().position(|x| x.col == Col::Needs).unwrap_or(0);
        self.board.cards.insert(i, c);
        self.notice(format!("Needs you · {}", q), false, 3.2);
        true
    }

    /// Events from `Board::update`.
    pub fn board_events(&mut self, evs: Vec<Event>) {
        for ev in evs {
            match ev {
                Event::Approved(yes) => {
                    let s = if yes { "Approved · loop.gate.approve" } else { "Denied · loop.gate.deny" };
                    self.notice(s, false, 3.2);
                }
                Event::Settled(q) => {
                    self.notice(format!("Settled “{}”", q), true, 3.2);
                }
            }
        }
    }

    /// Headless screenshots: board-drag, board-settle, board-filter, board-filter-empty,
    /// board-empty, board-incoming, board-delete-off. Phase 0 at t=0, phase 1 at t=0.5.
    pub fn board_shot(&mut self, view: &str, phase: u8) {
        if !view.starts_with("board") {
            return;
        }
        let t = self.now;
        if phase == 0 {
            self.set_view(super::ViewKind::Agents);
            match view {
                "board-filter" => self.board.filter = Some(1),
                "board-filter-empty" => self.board.filter = Some(2),
                "board-empty" => self.board.cards.retain(|c| c.col != Col::Needs),
                "board-incoming" => {
                    let ids: Vec<u32> = self.board.cards.iter().filter(|c| c.col == Col::Needs).take(2).map(|c| c.id).collect();
                    self.board.cards.retain(|c| !ids.contains(&c.id));
                }
                "board-delete-off" => self.set_pref("motion", "off"),
                _ => {}
            }
            return;
        }
        let card_rect = |a: &App, id: u32| a.hit_rect(Hit::Card(id));
        match view {
            "board-drag" | "board-settle" => {
                let Some(r) = card_rect(self, 4) else { return };
                let s = [r.x + 40.0, r.y + 20.0];
                let to = if view == "board-drag" { [self.board.col_rects[2].x + 60.0, self.board.col_rects[2].y + 200.0] } else { [self.board.col_rects[3].x + 60.0, self.board.col_rects[3].y + 60.0] };
                self.input(super::Input::Down(s), t);
                self.input(super::Input::Move([s[0] + 8.0, s[1] + 4.0]), t);
                self.input(super::Input::Move(to), t);
                if view == "board-settle" {
                    self.input(super::Input::Up(to), t);
                }
            }
            "board-incoming" => {
                self.board_incoming();
            }
            "board-delete-off" => {
                self.board_tick();
                if let Some(r) = card_rect(self, 4) {
                    self.input(super::Input::Move([r.x + 40.0, r.y + 20.0]), t);
                }
                if let Some(name) = self.board.delete(4, t, self.size[1]) {
                    self.notice(format!("Deleted “{}” · loop.delete", name), true, 5.0);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Input, ViewKind};
    use super::*;

    fn frame(app: &mut App, p: &mut Painter, t: f64) {
        app.update(t);
        app.board_tick();
        p.begin_frame();
        app.build(p);
        p.text.end_frame();
    }
    fn run(app: &mut App, p: &mut Painter, t: &mut f64, secs: f64) {
        let end = *t + secs;
        while *t < end {
            *t += 1.0 / 60.0;
            frame(app, p, *t);
        }
    }
    fn setup() -> (App, Painter, f64) {
        let mut app = App::new([1400.0, 900.0], 1.0);
        let mut p = Painter::new();
        app.set_view(ViewKind::Agents);
        let mut t = 0.0;
        frame(&mut app, &mut p, t);
        run(&mut app, &mut p, &mut t, 0.6);
        (app, p, t)
    }
    fn col_of(app: &App, id: u32) -> Col {
        app.board.cards.iter().find(|c| c.id == id).unwrap().col
    }
    fn drag(app: &mut App, p: &mut Painter, t: &mut f64, id: u32, to: [f32; 2]) {
        let r = app.hit_rect(Hit::Card(id)).expect("card hit");
        let s = [r.x + 30.0, r.y + 20.0];
        app.input(Input::Down(s), *t);
        for k in 1..=10 {
            let f = k as f32 / 10.0;
            app.input(Input::Move([s[0] + (to[0] - s[0]) * f, s[1] + (to[1] - s[1]) * f]), *t);
            run(app, p, t, 1.0 / 60.0);
        }
        assert!(app.board.drag.as_ref().map(|d| d.on).unwrap_or(false), "card lifted");
        app.input(Input::Up(to), *t);
        run(app, p, t, 0.4);
    }

    #[test]
    fn drag_to_settled_and_undo() {
        let (mut app, mut p, mut t) = setup();
        let st = app.board.col_rects[3];
        drag(&mut app, &mut p, &mut t, 4, [st.x + 50.0, st.y + 50.0]);
        assert_eq!(col_of(&app, 4), Col::Settled);
        // dropped at the top of Settled
        let first = app.board.cards.iter().find(|c| c.col == Col::Settled).unwrap().id;
        assert_eq!(first, 4);
        assert!(app.notices.iter().any(|n| n.text.starts_with("Settled “Why does carry4x-s2")));
        assert_eq!(app.board.undo_label(true), "Undo  ⌘Z");
        assert!(app.board_undo_key());
        assert_eq!(col_of(&app, 4), Col::Needs);
        assert!(!app.notices.iter().any(|n| n.text.starts_with("Settled")));
        run(&mut app, &mut p, &mut t, 1.0);
        assert!(!app.board.animating(app.now));
    }

    #[test]
    fn drag_between_columns_and_click() {
        let (mut app, mut p, mut t) = setup();
        let rv = app.board.col_rects[2];
        drag(&mut app, &mut p, &mut t, 2, [rv.x + 50.0, rv.b() - 40.0]);
        assert_eq!(col_of(&app, 2), Col::Review);
        assert!(app.notices.is_empty(), "no notice for non-settle drops");
        // off the board: back home
        let r = app.hit_rect(Hit::Card(8)).unwrap();
        let s = [r.x + 30.0, r.y + 20.0];
        app.input(Input::Down(s), t);
        app.input(Input::Move([s[0], s[1] + 30.0]), t);
        app.input(Input::Move([s[0], 2.0]), t);
        app.input(Input::Up([s[0], 2.0]), t);
        run(&mut app, &mut p, &mut t, 0.4);
        assert_eq!(col_of(&app, 8), Col::Review);
        // a click without a drag opens the session
        let r = app.hit_rect(Hit::Card(9)).unwrap();
        app.input(Input::Down([r.cx(), r.y + 20.0]), t);
        app.input(Input::Up([r.cx() + 2.0, r.y + 20.0]), t);
        assert_eq!(app.view, ViewKind::Session);
    }

    #[test]
    fn approve_delete_undo() {
        let (mut app, mut p, mut t) = setup();
        let n0 = app.board.needs_count();
        let r = app.hit_rect(Hit::Approve(3)).unwrap();
        app.input(Input::Down([r.cx(), r.cy()]), t);
        app.input(Input::Up([r.cx(), r.cy()]), t);
        assert_eq!(app.board.needs_count(), n0 - 1, "badge drops at once");
        run(&mut app, &mut p, &mut t, 0.5);
        assert_eq!(app.board.cards[0].id, 3);
        assert_eq!(col_of(&app, 3), Col::Working);
        assert!(app.notices.iter().any(|n| n.text == "Approved · loop.gate.approve"));
        run(&mut app, &mut p, &mut t, 1.0);
        // delete: hover shows ×, press it
        let r = app.hit_rect(Hit::Card(8)).unwrap();
        app.input(Input::Move([r.cx(), r.y + 20.0]), t);
        frame(&mut app, &mut p, t);
        let d = app.hit_rect(Hit::Delete(8)).expect("delete button on hover");
        app.input(Input::Down([d.cx(), d.cy()]), t);
        app.input(Input::Up([d.cx(), d.cy()]), t);
        assert!(app.notices.iter().any(|n| n.text.starts_with("Deleted “Exam passed")));
        run(&mut app, &mut p, &mut t, 1.2);
        assert!(!app.board.cards.iter().any(|c| c.id == 8));
        assert_eq!(app.board.undo_label(false), "Undo");
        let u = app.hit_rect(Hit::Undo(super::super::UndoKind::Board)).unwrap();
        app.input(Input::Down([u.cx(), u.cy()]), t);
        app.input(Input::Up([u.cx(), u.cy()]), t);
        assert_eq!(col_of(&app, 8), Col::Review);
    }

    #[test]
    fn motion_off_delete_is_instant() {
        let (mut app, mut p, mut t) = setup();
        app.set_pref("motion", "off");
        frame(&mut app, &mut p, t);
        let q = app.board.delete(5, app.now, 900.0);
        assert!(q.is_some());
        assert!(!app.board.cards.iter().any(|c| c.id == 5));
        assert!(app.board.ghosts.is_empty());
        assert!(app.board.undo(app.now));
        assert!(app.board.cards.iter().find(|c| c.id == 5).unwrap().enter.is_none());
        run(&mut app, &mut p, &mut t, 0.1);
    }

    #[test]
    fn incoming_after_14s() {
        let (mut app, mut p, mut t) = setup();
        // Needs you has 5: nothing comes
        run(&mut app, &mut p, &mut t, 14.5);
        assert!(!app.board.cards.iter().any(|c| c.id == 101));
        app.board.approve(3, app.now);
        app.board.approve(4, app.now);
        run(&mut app, &mut p, &mut t, 14.0);
        let c = app.board.cards.iter().find(|c| c.id == 101).expect("incoming card");
        assert_eq!(c.col, Col::Needs);
        assert!(c.unread);
        assert_eq!(app.board.cards.iter().position(|c| c.col == Col::Needs).map(|i| app.board.cards[i].id), Some(101));
        assert!(app.notices.iter().any(|n| n.text.starts_with("Needs you · Loss spiked")));
    }

    #[test]
    fn filter_and_live_card() {
        let (mut app, mut p, mut t) = setup();
        app.board.filter = Some(1);
        run(&mut app, &mut p, &mut t, 0.1);
        assert!(app.hit_rect(Hit::Card(2)).is_some());
        assert!(app.hit_rect(Hit::Card(1)).is_none());
        app.board.filter = None;
        run(&mut app, &mut p, &mut t, 0.7);
        assert!(app.hit_rect(Hit::Card(1)).is_some());
        let s = app.board.cards.iter().find(|c| c.id == 1).unwrap().spark.len();
        assert_eq!(s, 15);
        run(&mut app, &mut p, &mut t, 4.0);
        let c = app.board.cards.iter().find(|c| c.id == 1).unwrap();
        assert!(c.state.starts_with("b03 · 155/200k"), "{}", c.state);
    }
}
