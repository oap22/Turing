//! Agents board: cards, layout, and the FLIP / bounce-and-fall motion.
//!
//! GPUI has no "animate layout changes" and no general element transforms
//! (scale/rotate exist only for SVG/sprite primitives). So the board is laid
//! out by hand (absolute positions we compute), and FLIP is done the classic
//! way: before a change we record each card's on-screen rect, after the change
//! we compute the new rects, and each moved card is drawn at
//! `new + (old - new) * (1 - ease(t))` until it settles.

use crate::motion::{T_EXPAND, T_FAST, cubic_bezier, ease, lerp, progress};
use std::collections::HashMap;
use std::time::Duration;
use web_time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Col {
    Working,
    Needs,
    Review,
    Settled,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub id: &'static str,
    pub col: Col,
    pub loop_name: &'static str,
    pub agent: &'static str,
    pub age: &'static str,
    pub q: &'static str,
    pub machine: &'static str,
    pub cloud: bool,
    pub state: String,
    pub gate: Option<&'static str>,
    pub spark: Vec<f32>,
    /// Approve / Deny clicked: Some(true) approved, Some(false) denied (buttons disabled)
    pub answered: Option<bool>,
    pub approved: bool,
    /// the run is waiting on Owen ("Batch cap reached. Continue?" in the State pane)
    pub ask: bool,
    /// BRD-10: a 4 px ok dot until the session opens
    pub unread: bool,
    /// BRD-07: the mem card's spark is carry2x seed 1, live
    pub live: bool,
}

/// The mockup's `AGENTS[ag].n` for the `AGOF` table (BRD-26).
fn agent_of(id: &str) -> &'static str {
    match id {
        "mc" | "nan" | "b02" => "Claude Code",
        "gh" => "opencode",
        "exam" | "ex" => "pi",
        "disk" => "Antigravity",
        _ => "Codex",
    }
}

#[allow(clippy::too_many_arguments)]
fn card(id: &'static str, col: Col, loop_name: &'static str, age: &'static str, q: &'static str, machine: &'static str, state: &str, gate: Option<&'static str>, spark: &[f32]) -> Card {
    Card {
        id,
        col,
        loop_name,
        agent: agent_of(id),
        age,
        q,
        machine,
        cloud: machine == "rosie",
        state: state.to_string(),
        gate,
        spark: spark.to_vec(),
        answered: None,
        approved: false,
        ask: id == "mc",
        unread: false,
        live: id == "mc",
    }
}

/// The mockup's `SESS` (13 cards). Ids `mc`, `tk` and `ex` are the mockup's `mem`, `tok` and `exam2`.
pub fn initial_cards() -> Vec<Card> {
    use Col::*;
    let mut v = vec![
        card("mc", Working, "mem-carry", "2m", "Does carrying memory across episodes improve dream recall?", "cthulhu", "b03 · carry2x ahead", None, &[]),
        card("tk", Working, "tokenizer", "9m", "Does a unigram tokenizer beat BPE for the world model?", "rosie", "b01 · 4 of 6 runs done", None, &[0.40, 0.41, 0.415, 0.42, 0.418, 0.43, 0.432, 0.44]),
        card("gh", Needs, "gh-fine-tune", "14m", "Which learning-rate schedule fine-tunes best?", "cthulhu", "Cost gate for b04", Some("Approve about 100 GPU-h on cthulhu?"), &[0.5, 0.52, 0.55, 0.54, 0.57, 0.58]),
        card("nan", Needs, "mem-carry", "3h", "Why does carry4x-s2 go NaN at 61k?", "cthulhu", "Agent proposes a rerun with gradient clipping", Some("Rerun carry4x-s2 with clipping at 1.0?"), &[0.5, 0.52, 0.55, 0.6, 0.9, 1.4, 3.0]),
        card("oom", Needs, "tokenizer", "6m", "tok-unigram-s3 ran out of memory on node05", "rosie", "Crashed at 41k · agent suggests batch 32", Some("Retry tok-unigram-s3 with batch size 32?"), &[0.3, 0.35, 0.42, 0.5, 0.61, 0.8, 1.0]),
        card("ex", Needs, "dream-recall-v2", "22m", "carry2x cleared the bar. Run the exam?", "cthulhu", "Exam uses seeds 13 to 15, about 12 GPU-h", Some("Spend about 12 GPU-h on the exam?"), &[0.2, 0.24, 0.3, 0.34, 0.37, 0.41]),
        card("disk", Needs, "rosie", "41m", "/scratch on rosie is 91% full", "rosie", "Agent found 410 GB of old b00 checkpoints", Some("Delete 410 GB of b00 checkpoints?"), &[0.6, 0.66, 0.72, 0.8, 0.86, 0.91]),
        card("exam", Review, "dream-recall-v2", "1d", "Exam passed on seeds 13 to 15", "cthulhu", "+0.041 over control", None, &[0.2, 0.25, 0.3, 0.33, 0.36, 0.38]),
        card("b02", Review, "mem-carry", "5h", "b02: no clear answer yet", "cthulhu", "Not sure yet · promoted carry2x", None, &[0.1, 0.12, 0.11, 0.13, 0.12]),
        card("s1", Settled, "mem-carry", "2d", "b01 verdict reviewed", "cthulhu", "", None, &[]),
        card("s2", Settled, "rosie", "3d", "Disk full on rosie fixed", "rosie", "", None, &[]),
        card("s3", Settled, "mem-carry", "4d", "b00 smoke test", "cthulhu", "", None, &[]),
    ];
    v[7].unread = true;
    v
}

/// The mockup's `INCOMING` (BRD-22): four questions that arrive every 14 s.
pub fn incoming() -> Vec<Card> {
    use Col::Needs;
    let mut v = vec![
        card("lr", Needs, "gh-fine-tune", "now", "Loss spiked at step 8k on lr 3e-4", "cthulhu", "Agent wants to lower lr to 1e-4 and resume", Some("Resume from step 7.5k with lr 1e-4?"), &[0.5, 0.46, 0.42, 0.4, 0.9, 0.7]),
        card("seeds", Needs, "mem-carry", "now", "b03 is borderline. Add 3 more seeds?", "cthulhu", "carry4x interval still crosses zero", Some("Add seeds 6 to 8 for both arms (about 9 GPU-h)?"), &[0.1, 0.14, 0.12, 0.16, 0.15, 0.17]),
        card("quota", Needs, "tokenizer", "now", "rosie fair-share is low this week", "rosie", "Jobs wait about 3 h · cthulhu is free", Some("Move the last 2 tokenizer runs to cthulhu?"), &[0.9, 0.8, 0.7, 0.55, 0.4, 0.3]),
        card("nan2", Needs, "dream-recall-v2", "now", "Why did the exam run on seed 14 stall?", "cthulhu", "No progress for 20 min · GPU idle", Some("Restart seed 14 from its last checkpoint?"), &[0.3, 0.4, 0.5, 0.5, 0.5, 0.5]),
    ];
    let ag = ["opencode", "Claude Code", "Codex", "pi"];
    for (c, a) in v.iter_mut().zip(ag) {
        c.agent = a;
        c.unread = true;
    }
    v
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const GAP: f32 = 8.0;
pub const PAD_X: f32 = 12.0;
/// BRD-01: three equal columns plus a 220 px Settled column, gap 10; header 34.
pub const SETTLED_W: f32 = 220.0;
pub const COL_GAP: f32 = 10.0;
pub const HEAD: f32 = 34.0;
pub const COLS: [Col; 4] = [Col::Working, Col::Needs, Col::Review, Col::Settled];
pub const COL_NAMES: [&str; 4] = ["Working", "Needs you", "Review", "Settled"];

/// Card height from its content. `q_lines` is measured with the real font.
pub fn card_height(q_lines: u32, gate: bool, col: Col) -> f32 {
    if col == Col::Settled {
        // BRD-11: compact, top row plus a 1-line question
        return 8.0 + 20.0 + 4.0 + 18.0 + 8.0;
    }
    let base = 12.0 + 20.0 + 4.0 + 18.0 * q_lines as f32 + 6.0 + 30.0 + 6.0 + 18.0 + 10.0;
    if gate { base + 68.0 } else { base }
}

/// A card being dragged (BRD-15).
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub id: &'static str,
    /// pointer offset inside the card
    pub grab: (f32, f32),
    pub pos: (f32, f32),
    pub w: f32,
    pub h: f32,
    pub target: Option<Col>,
    /// placeholder index among the target column's other cards
    pub slot: usize,
}

#[derive(Clone, Copy, Debug)]
pub enum AnimKind {
    /// Other cards sliding to their new slot (480 ms spring).
    Slide,
    /// A dropped card gliding to its placeholder (fast 160).
    Glide,
    /// A card that wasn't there before: from translateY(8) scale .98 over expand x .8.
    New,
    /// An incoming question: from translateY(-28) scale .97 (blur is not possible) over expand.
    Incoming,
    /// The approved card: lift, glide, settle (624 ms spring, keyframes at 0/.45/1).
    Lift,
    /// Undo: drop back in from 48 px above.
    DropIn,
}

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    pub kind: AnimKind,
    pub start: Instant,
    pub from: Rect,
}

impl Anim {
    pub fn dur(&self) -> Duration {
        match self.kind {
            AnimKind::Lift => T_EXPAND.mul_f32(1.3),
            AnimKind::Glide => T_FAST,
            AnimKind::New => T_EXPAND.mul_f32(0.8),
            _ => T_EXPAND,
        }
    }
}

/// What to draw for a card this frame.
#[derive(Clone, Copy, Debug)]
pub struct Visual {
    pub r: Rect,
    pub opacity: f32,
    /// 0..1, how "lifted" (shadow strength)
    pub lift: f32,
}

pub fn visual(target: Rect, anim: Option<&Anim>, now: Instant) -> (Visual, bool) {
    let Some(a) = anim else {
        return (Visual { r: target, opacity: 1.0, lift: 0.0 }, false);
    };
    let p = progress(a.start, now, a.dur());
    if crate::motion::motion_off() {
        return (Visual { r: target, opacity: 1.0, lift: 0.0 }, true);
    }
    let done = p >= 1.0;
    let e = ease(p);
    let dx = a.from.x - target.x;
    let dy = a.from.y - target.y;
    let v = match a.kind {
        AnimKind::Glide => Visual {
            r: Rect { x: target.x + dx * (1.0 - e), y: target.y + dy * (1.0 - e), w: lerp(a.from.w, target.w, e), h: lerp(a.from.h, target.h, e) },
            opacity: 1.0,
            lift: 1.0 - e,
        },
        AnimKind::New | AnimKind::Incoming => {
            let (ty, s0) = if matches!(a.kind, AnimKind::New) { (8.0, 0.98) } else { (-28.0, 0.97) };
            let s = lerp(s0, 1.0, e);
            let (w, h) = (target.w * s, target.h * s);
            Visual {
                r: Rect { x: target.x + (target.w - w) / 2.0, y: target.y + ty * (1.0 - e) + (target.h - h) / 2.0, w, h },
                opacity: e.clamp(0.0, 1.0),
                lift: 0.0,
            }
        }
        AnimKind::Slide => Visual {
            r: Rect { x: target.x + dx * (1.0 - e), y: target.y + dy * (1.0 - e), w: target.w, h: lerp(a.from.h, target.h, e) },
            opacity: 1.0,
            lift: 0.0,
        },
        AnimKind::Lift => {
            // WAAPI semantics: the spring eases overall progress, keyframes are linear in between.
            let (ox, oy, s, l) = if e < 0.45 {
                let k = e / 0.45;
                (lerp(dx, dx * 0.45, k), lerp(dy, dy * 0.45 - 26.0, k), lerp(1.0, 1.04, k), k)
            } else {
                let k = (e - 0.45) / 0.55;
                (lerp(dx * 0.45, 0.0, k), lerp(dy * 0.45 - 26.0, 0.0, k), lerp(1.04, 1.0, k), 1.0 - k)
            };
            let h = lerp(a.from.h, target.h, e);
            // No element scale in GPUI: grow the box about its centre instead.
            let (w2, h2) = (target.w * s, h * s);
            Visual {
                r: Rect { x: target.x + ox - (w2 - target.w) / 2.0, y: target.y + oy - (h2 - h) / 2.0, w: w2, h: h2 },
                opacity: 1.0,
                lift: l.clamp(0.0, 1.0),
            }
        }
        AnimKind::DropIn => Visual {
            r: Rect { x: target.x, y: target.y - 48.0 * (1.0 - e), w: target.w, h: target.h },
            opacity: e.clamp(0.0, 1.0),
            lift: 0.0,
        },
    };
    (v, done)
}

/// A deleted card falling off the window.
#[derive(Clone, Debug)]
pub struct Ghost {
    pub card: Card,
    pub q_lines: u32,
    pub from: Rect,
    pub start: Instant,
    pub dir: f32,
    pub rot_deg: f32,
    pub drift: f32,
    pub fall: f32,
}

impl Ghost {
    pub fn dur() -> Duration {
        T_EXPAND.mul_f32(2.2)
    }
    /// (rect, opacity, done). Keyframes from shell.html deleteCard():
    /// 0 -> 20 %: up 24 px, scale 1.03 (ease cubic-bezier(.2,.9,.3,1));
    /// 20 -> 100 %: fall + drift (ease cubic-bezier(.5,0,1,.5), i.e. gravity);
    /// opacity 1 until 70 %, then linear to 0. Rotation is not possible (see RESULTS.md).
    pub fn at(&self, now: Instant) -> (Rect, f32, bool) {
        let p = progress(self.start, now, Self::dur());
        let (tx, ty, s) = if p < 0.2 {
            let k = cubic_bezier(0.2, 0.9, 0.3, 1.0, p / 0.2);
            (0.0, -24.0 * k, 1.0 + 0.03 * k)
        } else {
            let k = cubic_bezier(0.5, 0.0, 1.0, 0.5, (p - 0.2) / 0.8);
            (self.drift * k, lerp(-24.0, self.fall, k), lerp(1.03, 1.0, k))
        };
        let op = if p < 0.7 { 1.0 } else { 1.0 - (p - 0.7) / 0.3 };
        let (w, h) = (self.from.w * s, self.from.h * s);
        (
            Rect { x: self.from.x + tx - (w - self.from.w) / 2.0, y: self.from.y + ty - (h - self.from.h) / 2.0, w, h },
            op.clamp(0.0, 1.0),
            p >= 1.0,
        )
    }
}

pub struct Board {
    pub cards: Vec<Card>,
    pub anims: HashMap<&'static str, Anim>,
    pub ghosts: Vec<Ghost>,
    pub q_lines: HashMap<&'static str, u32>,
    /// the column width the question lines were measured for
    pub q_w: f32,
    /// NAR-01: ≤ 760 px wide, the 4 columns are 78vw each and scroll sideways (snap to a column)
    pub narrow: bool,
    pub vw: f32,
    /// current horizontal scroll (px) and its snap animation
    pub sx: f32,
    pub sx_anim: crate::motion::Anim,
    pub wheel: f32,
    /// BRD-03: each column scrolls on its own (px)
    pub cy: [f32; 4],
    pub hovered: Option<&'static str>,
    /// board area in window coordinates (set every frame)
    pub ox: f32,
    pub oy: f32,
    pub w: f32,
    pub h: f32,
    /// machine-bar filter (BRD-24): only cards on this machine
    pub filter: Option<&'static str>,
    pub drag: Option<Drag>,
    /// pointer down on a card: (id, x, y); a drag starts after 5 px (BRD-15)
    pub press: Option<(&'static str, f32, f32)>,
    /// cards fade in on entering the board (BRD-04)
    pub enter_at: Instant,
    /// Working dots step every 320 ms (BRD-05)
    pub dot_step: usize,
    pub incoming: Vec<Card>,
}

impl Board {
    pub fn new() -> Self {
        Self {
            cards: initial_cards(),
            anims: HashMap::new(),
            ghosts: vec![],
            q_lines: HashMap::new(),
            q_w: 0.0,
            narrow: false,
            vw: 0.0,
            sx: 0.0,
            sx_anim: crate::motion::Anim::new(0.0),
            wheel: 0.0,
            cy: [0.0; 4],
            hovered: None,
            ox: 98.0,
            oy: 46.0,
            w: 1332.0,
            h: 844.0,
            filter: None,
            drag: None,
            press: None,
            enter_at: Instant::now() - Duration::from_secs(5),
            dot_step: 0,
            incoming: incoming(),
        }
    }

    pub fn lines(&self, id: &str) -> u32 {
        *self.q_lines.get(id).unwrap_or(&1)
    }

    pub fn col_w(&self, k: usize) -> f32 {
        if self.narrow {
            return (self.vw * 0.78).max(120.0);
        }
        if k == 3 { SETTLED_W } else { ((self.w - SETTLED_W - 3.0 * COL_GAP) / 3.0).max(120.0) }
    }
    pub fn col_x(&self, k: usize) -> f32 {
        self.ox - self.sx + (0..k).map(|i| self.col_w(i) + COL_GAP).sum::<f32>()
    }
    pub fn col_at(&self, x: f32, y: f32) -> Option<Col> {
        if y < self.oy || y > self.oy + self.h {
            return None;
        }
        (0..4).find(|k| x >= self.col_x(*k) && x <= self.col_x(*k) + self.col_w(*k)).map(|k| COLS[k])
    }
    pub fn shown(&self, c: &Card) -> bool {
        self.filter.is_none_or(|m| c.machine == m)
    }

    /// Target rects for every shown card in the current order, plus the drag placeholder.
    pub fn layout_full(&self) -> (Vec<(usize, Rect)>, Option<Rect>) {
        let mut y = [0.0; 4];
        for k in 0..4 {
            y[k] = self.oy + HEAD - self.cy[k];
        }
        let mut n = [0usize; 4];
        let mut out = Vec::with_capacity(self.cards.len());
        let mut ph = None;
        let drag = self.drag;
        let place_ph = |k: usize, y: &mut [f32; 4], ph: &mut Option<Rect>, d: &Drag| {
            *ph = Some(Rect { x: self.col_x(k), y: y[k], w: self.col_w(k), h: d.h });
            y[k] += d.h + GAP;
        };
        for (i, c) in self.cards.iter().enumerate() {
            if !self.shown(c) {
                continue;
            }
            if drag.is_some_and(|d| d.id == c.id) {
                continue;
            }
            let k = COLS.iter().position(|x| *x == c.col).unwrap();
            if let Some(d) = drag {
                if ph.is_none() && d.target == Some(c.col) && n[k] == d.slot {
                    place_ph(k, &mut y, &mut ph, &d);
                }
            }
            let h = card_height(self.lines(c.id), c.gate.is_some(), c.col);
            out.push((i, Rect { x: self.col_x(k), y: y[k], w: self.col_w(k), h }));
            y[k] += h + GAP;
            n[k] += 1;
        }
        if let Some(d) = drag {
            if ph.is_none() {
                let col = d.target.unwrap_or_else(|| self.cards.iter().find(|c| c.id == d.id).map(|c| c.col).unwrap_or(Col::Working));
                let k = COLS.iter().position(|x| *x == col).unwrap();
                place_ph(k, &mut y, &mut ph, &d);
            }
        }
        (out, ph)
    }
    pub fn layout(&self) -> Vec<(usize, Rect)> {
        self.layout_full().0
    }

    pub fn visuals(&self, now: Instant) -> HashMap<&'static str, Rect> {
        self.layout()
            .into_iter()
            .map(|(i, t)| {
                let id = self.cards[i].id;
                (id, visual(t, self.anims.get(id), now).0.r)
            })
            .collect()
    }

    /// FLIP: run `mutate`, then animate every card from where it was drawn to its new slot.
    pub fn flip(&mut self, now: Instant, moved: Option<&'static str>, mutate: impl FnOnce(&mut Self)) {
        let before = self.visuals(now);
        mutate(self);
        let after: HashMap<&'static str, Rect> = self.layout().into_iter().map(|(i, r)| (self.cards[i].id, r)).collect();
        for (id, r1) in after {
            let Some(r0) = before.get(id).copied() else {
                self.anims.insert(id, Anim { kind: AnimKind::New, start: now, from: r1 });
                continue;
            };
            if Some(id) == moved {
                self.anims.insert(id, Anim { kind: AnimKind::Lift, start: now, from: r0 });
            } else if (r0.x - r1.x).abs() > 0.5 || (r0.y - r1.y).abs() > 0.5 || (r0.h - r1.h).abs() > 0.5 {
                self.anims.insert(id, Anim { kind: AnimKind::Slide, start: now, from: r0 });
            }
        }
    }

    pub fn gc(&mut self, now: Instant) -> bool {
        let layout: HashMap<&'static str, Rect> = self.layout().into_iter().map(|(i, r)| (self.cards[i].id, r)).collect();
        self.anims.retain(|id, a| layout.get(id).map(|t| !visual(*t, Some(a), now).1).unwrap_or(false));
        self.ghosts.retain(|g| !g.at(now).2);
        !self.anims.is_empty() || !self.ghosts.is_empty()
    }

    pub fn needs_count(&self) -> usize {
        self.cards.iter().filter(|c| c.col == Col::Needs).count()
    }

    /// Drop the dragged card at its placeholder (BRD-16). Returns (id, previous column, new column).
    pub fn drop_drag(&mut self, now: Instant) -> Option<(&'static str, Col, Col)> {
        let d = self.drag?;
        let (_, ph) = self.layout_full();
        let from = Rect { x: d.pos.0 - d.grab.0, y: d.pos.1 - d.grab.1, w: d.w * 1.02, h: d.h };
        let i = self.cards.iter().position(|c| c.id == d.id)?;
        let prev = self.cards[i].col;
        let to = d.target.unwrap_or(prev);
        let mut c = self.cards.remove(i);
        c.col = to;
        // insert before the slot-th shown card of the target column
        let mut seen = 0;
        let mut at = self.cards.len();
        for (j, x) in self.cards.iter().enumerate() {
            if x.col == to && self.filter.is_none_or(|m| x.machine == m) {
                if seen == if d.target.is_some() { d.slot } else { usize::MAX } {
                    at = j;
                    break;
                }
                seen += 1;
            }
        }
        if d.target.is_none() {
            at = i.min(self.cards.len());
        }
        self.cards.insert(at, c);
        self.drag = None;
        let _ = ph;
        self.anims.insert(d.id, Anim { kind: AnimKind::Glide, start: now, from });
        Some((d.id, prev, to))
    }
}

/// Deterministic pseudo-random for tilt/drift (we can't rotate anyway, drift we can).
pub fn rand01(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}

impl Board {
    /// BRD-03: scroll column `k` by `d` px; false when it fits (nothing to scroll).
    pub fn scroll_col(&mut self, k: usize, d: f32) -> bool {
        let col = COLS[k];
        let hs: Vec<f32> = self.cards.iter().filter(|c| c.col == col && self.shown(c)).map(|c| card_height(self.lines(c.id), c.gate.is_some(), c.col)).collect();
        let content = hs.iter().sum::<f32>() + GAP * hs.len().saturating_sub(1) as f32;
        let max = (content - (self.h - HEAD) + 10.0).max(0.0);
        if max <= 0.0 {
            self.cy[k] = 0.0;
            return false;
        }
        self.cy[k] = (self.cy[k] + d).clamp(0.0, max);
        true
    }
    /// NAR-01: wheel or trackpad moves one column at a time (mandatory snap to a column start).
    pub fn wheel_by(&mut self, d: f32, now: std::time::Instant) -> bool {
        if !self.narrow {
            return false;
        }
        self.wheel += d;
        if self.wheel.abs() < 40.0 {
            return false;
        }
        let step = self.col_w(0) + COL_GAP;
        let page = (self.sx_anim.target() / step).round() + self.wheel.signum();
        self.wheel = 0.0;
        let max = (4.0 * step - COL_GAP - self.w).max(0.0);
        let t = (page * step).clamp(0.0, max);
        self.sx_anim.to(t, now, crate::motion::T_SPLIT, crate::motion::Ease::Spring);
        true
    }
}
