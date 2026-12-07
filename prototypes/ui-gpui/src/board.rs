//! Agents board: cards, layout, and the FLIP / bounce-and-fall motion.
//!
//! GPUI has no "animate layout changes" and no general element transforms
//! (scale/rotate exist only for SVG/sprite primitives). So the board is laid
//! out by hand (absolute positions we compute), and FLIP is done the classic
//! way: before a change we record each card's on-screen rect, after the change
//! we compute the new rects, and each moved card is drawn at
//! `new + (old - new) * (1 - ease(t))` until it settles.

use crate::motion::{T_EXPAND, cubic_bezier, ease, lerp, progress};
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
    pub approved: bool,
    /// the run is waiting on Owen ("Batch cap reached. Continue?" in the State pane)
    pub ask: bool,
}

pub fn initial_cards() -> Vec<Card> {
    let c = |id, col, loop_name, agent, age, q, machine, cloud, state: &str, gate, spark: &[f32]| Card {
        id,
        col,
        loop_name,
        agent,
        age,
        q,
        machine,
        cloud,
        state: state.to_string(),
        gate,
        spark: spark.to_vec(),
        approved: false,
        ask: id == "mc",
    };
    vec![
        c("mc", Col::Working, "mem-carry", "Claude Code", "2m", "Does carrying memory across episodes improve dream recall?", "cthulhu", false, "b03 · carry2x ahead", None, &[0.1, 0.3, 0.45, 0.55, 0.6, 0.62, 0.7, 0.72, 0.74]),
        c("tk", Col::Working, "tokenizer", "Codex", "9m", "Does a unigram tokenizer beat BPE for the world model?", "rosie", true, "b01 · 4 of 6 runs done", None, &[0.1, 0.3, 0.38, 0.45, 0.44, 0.6, 0.62, 0.8]),
        c("gh", Col::Needs, "gh-fine-tune", "opencode", "14m", "Which learning-rate schedule fine-tunes best?", "cthulhu", false, "Cost gate for b04", Some("Approve about 100 GPU-h on cthulhu?"), &[0.1, 0.25, 0.3, 0.55, 0.5, 0.75, 0.82, 0.85]),
        c("nan", Col::Needs, "mem-carry", "Claude Code", "3h", "Why does carry4x-s2 go NaN at 61k?", "cthulhu", false, "Agent proposes a rerun with gradient clipping", Some("Rerun carry4x-s2 with clipping at 1.0?"), &[0.05, 0.06, 0.08, 0.1, 0.14, 0.2, 0.3, 0.55, 0.9]),
        c("oom", Col::Needs, "tokenizer", "Codex", "6m", "tok-unigram-s3 ran out of memory on node05", "rosie", true, "Crashed at 41k · agent suggests batch 32", Some("Retry tok-unigram-s3 with batch size 32?"), &[0.1, 0.15, 0.2, 0.3, 0.42, 0.6, 0.85]),
        c("ex", Col::Needs, "dream-recall-v2", "pi", "22m", "carry2x cleared the bar. Run the exam?", "cthulhu", false, "Exam uses seeds 13 to 15, about 12 GPU-h", Some("Spend about 12 GPU-h on the exam?"), &[0.1, 0.25, 0.35, 0.55, 0.62, 0.7, 0.75, 0.8]),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

// Geometry, measured from prototypes/reference/03-board.png (1440x900).
pub const COL_X: [f32; 2] = [94.0, 468.0];
pub const COL_W: f32 = 351.0;
pub const TOP: f32 = 82.0;
pub const GAP: f32 = 8.0;
pub const PAD_X: f32 = 12.0;
pub const Q_W: f32 = COL_W - 2.0 * PAD_X;

/// Card height from its content. `q_lines` is measured with the real font.
pub fn card_height(q_lines: u32, gate: bool) -> f32 {
    let base = 12.0 + 20.0 + 4.0 + 18.0 * q_lines as f32 + 6.0 + 30.0 + 6.0 + 18.0 + 10.0;
    if gate { base + 68.0 } else { base }
}

#[derive(Clone, Copy, Debug)]
pub enum AnimKind {
    /// Other cards sliding to their new slot (480 ms spring).
    Slide,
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
    let done = p >= 1.0;
    let e = ease(p);
    let dx = a.from.x - target.x;
    let dy = a.from.y - target.y;
    let v = match a.kind {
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
    pub hovered: Option<&'static str>,
}

impl Board {
    pub fn new() -> Self {
        Self { cards: initial_cards(), anims: HashMap::new(), ghosts: vec![], q_lines: HashMap::new(), hovered: None }
    }

    pub fn lines(&self, id: &str) -> u32 {
        *self.q_lines.get(id).unwrap_or(&1)
    }

    /// Target rects for every card in the current order.
    pub fn layout(&self) -> Vec<(usize, Rect)> {
        let mut y = [TOP, TOP];
        let mut out = Vec::with_capacity(self.cards.len());
        for (i, c) in self.cards.iter().enumerate() {
            let k = if c.col == Col::Working { 0 } else { 1 };
            let h = card_height(self.lines(c.id), c.gate.is_some());
            out.push((i, Rect { x: COL_X[k], y: y[k], w: COL_W, h }));
            y[k] += h + GAP;
        }
        out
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
            let Some(r0) = before.get(id).copied() else { continue };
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
}

/// Deterministic pseudo-random for tilt/drift (we can't rotate anyway, drift we can).
pub fn rand01(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}
