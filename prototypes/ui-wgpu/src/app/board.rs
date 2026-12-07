//! Agents board: cards, FLIP-style moves (approve), bounce-and-fall delete, undo.

use super::theme::*;
use super::{icons, App, Hit};
use crate::gfx::anim::{bezier, ease, lerp, Tween};
use crate::gfx::paint::{alpha, Align, Painter, Rect, Rgba};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Col {
    Working,
    Needs,
    Review,
    Settled,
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
    pub rect: Rect,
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
}

pub struct Board {
    pub cards: Vec<Card>,
    pub ghosts: Vec<Ghost>,
    pub undo: Option<(Card, usize)>,
    pub scroll: f32,
    pub max_scroll: f32,
    /// a card whose copy is flying to/from the session view: its slot stays empty
    pub hidden: Option<u32>,
    rng: u64,
}

pub const D_EXPAND: f64 = 0.48;
const D_LIFT: f64 = D_EXPAND * 1.3;
const D_FALL: f64 = D_EXPAND * 2.2;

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
        decided: None,
        deleting: None,
        ax: Tween::new(0.0),
        ay: Tween::new(0.0),
        ah: Tween::new(0.0),
        placed: false,
        lift_from: None,
        lift: None,
        enter: None,
        rect: Rect::default(),
    }
}

impl Board {
    pub fn new() -> Self {
        use Col::*;
        let mut cards = vec![
            card(1, Working, "mem-carry", "Claude Code", "Does carrying memory across episodes improve dream recall?", "cthulhu", "b03 · carry2x ahead", "2m", &[0.30, 0.34, 0.37, 0.40, 0.41, 0.43, 0.44, 0.44, 0.45], None),
            card(2, Working, "tokenizer", "Codex", "Does a unigram tokenizer beat BPE for the world model?", "rosie", "b01 · 4 of 6 runs done", "9m", &[0.40, 0.41, 0.415, 0.42, 0.418, 0.43, 0.432, 0.44], None),
            card(3, Needs, "gh-fine-tune", "opencode", "Which learning-rate schedule fine-tunes best?", "cthulhu", "Cost gate for b04", "14m", &[0.5, 0.52, 0.55, 0.54, 0.57, 0.58], Some("Approve about 100 GPU-h on cthulhu?")),
            card(4, Needs, "mem-carry", "Claude Code", "Why does carry4x-s2 go NaN at 61k?", "cthulhu", "Agent proposes a rerun with gradient clipping", "3h", &[0.5, 0.52, 0.55, 0.6, 0.9, 1.4, 3.0], Some("Rerun carry4x-s2 with clipping at 1.0?")),
            card(5, Needs, "tokenizer", "Codex", "tok-unigram-s3 ran out of memory on node05", "rosie", "Crashed at 41k · agent suggests batch 32", "6m", &[0.3, 0.35, 0.42, 0.5, 0.61, 0.8, 1.0], Some("Retry tok-unigram-s3 with batch size 32?")),
            card(6, Needs, "dream-recall-v2", "pi", "carry2x cleared the bar. Run the exam?", "cthulhu", "Exam uses seeds 13 to 15, about 12 GPU-h", "22m", &[0.2, 0.24, 0.3, 0.34, 0.37, 0.41], Some("Spend about 12 GPU-h on the exam?")),
            card(7, Needs, "rosie", "Antigravity", "/scratch on rosie is 91% full", "rosie", "Agent found 410 GB of old b00 checkpoints", "41m", &[0.6, 0.66, 0.72, 0.8, 0.86, 0.91], Some("Delete 410 GB of b00 checkpoints?")),
            card(8, Review, "dream-recall-v2", "pi", "Exam passed on seeds 13 to 15", "cthulhu", "+0.041 over control", "1d", &[0.2, 0.25, 0.3, 0.33, 0.36, 0.38], None),
            card(9, Review, "mem-carry", "Claude Code", "b02: no clear answer yet", "cthulhu", "Not sure yet · promoted carry2x", "5h", &[0.1, 0.12, 0.11, 0.13, 0.12], None),
            card(10, Settled, "mem-carry", "", "b01 verdict reviewed", "cthulhu", "", "2d", &[], None),
            card(11, Settled, "rosie", "", "Disk full on rosie fixed", "rosie", "", "3d", &[], None),
            card(12, Settled, "mem-carry", "", "b00 smoke test", "cthulhu", "", "4d", &[], None),
        ];
        cards[7].unread = true;
        Board { cards, ghosts: Vec::new(), undo: None, scroll: 0.0, max_scroll: 0.0, hidden: None, rng: 0x1234_5678_9abc_def1 }
    }

    pub fn needs_count(&self) -> usize {
        self.cards.iter().filter(|c| c.col == Col::Needs && c.deleting.is_none()).count()
    }

    pub fn scroll_by(&mut self, d: f32) {
        self.scroll = (self.scroll + d).clamp(0.0, self.max_scroll.max(0.0));
    }

    pub fn animating(&self, now: f64) -> bool {
        !self.ghosts.is_empty()
            || self.cards.iter().any(|c| {
                c.ax.active(now) || c.ay.active(now) || c.ah.active(now) || c.lift.is_some() || c.lift_from.is_some() || c.enter.is_some() || c.decided.is_some() || c.deleting.is_some()
            })
    }

    fn rand(&mut self) -> f32 {
        let v = super::chart::xorshift(&mut self.rng);
        (v >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn approve(&mut self, id: u32, now: f64) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            if c.decided.is_none() && c.gate.is_some() {
                c.decided = Some((now, true));
            }
        }
    }
    pub fn deny(&mut self, id: u32, now: f64) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            if c.decided.is_none() && c.gate.is_some() {
                c.decided = Some((now, false));
            }
        }
    }
    /// Starts the bounce-and-fall; returns the card's question for the notice.
    pub fn delete(&mut self, id: u32, now: f64, win_h: f32) -> Option<String> {
        let mut dir = if self.rand() < 0.5 { -1.0 } else { 1.0 };
        let r1 = self.rand();
        let r2 = self.rand();
        let c = self.cards.iter_mut().find(|c| c.id == id && c.deleting.is_none())?;
        c.deleting = Some(now);
        let rect = c.rect;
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
    pub fn undo(&mut self, now: f64) -> bool {
        if let Some((mut c, idx)) = self.undo.take() {
            c.deleting = None;
            c.placed = false;
            c.enter = Some(now);
            c.lift = None;
            c.lift_from = None;
            let i = idx.min(self.cards.len());
            self.cards.insert(i, c);
            true
        } else {
            false
        }
    }

    pub fn update(&mut self, now: f64) -> Vec<Event> {
        let mut ev = Vec::new();
        // approve/deny: after the button morph, the card glides to the top of Working
        let mut moved: Option<usize> = None;
        for (i, c) in self.cards.iter_mut().enumerate() {
            if let Some((t, yes)) = c.decided {
                if now >= t + 0.16 + 0.18 {
                    c.decided = None;
                    c.gate = None;
                    c.col = Col::Working;
                    c.state = if yes { "Approved · agent is on it".into() } else { "Denied · agent will propose another plan".into() };
                    c.lift_from = Some(Rect::new(c.ax.get(now), c.ay.get(now), c.rect.w, c.ah.get(now)));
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
            let c = self.cards.remove(i);
            self.undo = Some((c, i));
        }
        self.ghosts.retain(|g| now < g.start + D_FALL);
        for c in &mut self.cards {
            if let Some(t) = c.enter {
                if now >= t + D_EXPAND {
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
    // top row: status icon, loop, agent chip, age (or × on hover)
    let cy = y + 8.0;
    match c.col {
        Col::Working => icons::dots(p, x, cy, dot_step / 4, MUTE()),
        Col::Needs => icons::shield(p, x, cy - 6.0, 12.0, MUTE()),
        Col::Review => icons::circle_check(p, x, cy - 6.0, 12.0, MUTE()),
        Col::Settled => icons::check(p, x, cy - 6.0, 12.0, MUTE()),
    }
    let mut tx = x + 21.0;
    let nw = p.text_mid(tx, cy, c.loop_name, &T12, MUTE(), Align::Left)[0];
    tx += nw + 7.0;
    if !c.agent.is_empty() {
        let aw = p.measure(c.agent, &T11)[0];
        let chip = Rect::new(tx, cy - 8.0, aw + 12.0, 16.0);
        p.rect_border(chip, 4.0, H4(), 1.0, alpha(LINE(), 0.9));
        p.text_mid(chip.x + 6.0, cy, c.agent, &T11, MUTE(), Align::Left);
    }
    if hovered && c.decided.is_none() {
        let xr = Rect::new(r.r() - px - 16.0, cy - 9.0, 18.0, 18.0);
        let del_hover = hover == Some(Hit::Delete(c.id));
        if del_hover {
            p.rect(xr, 5.0, H8());
        }
        icons::cross(p, xr.cx(), xr.cy(), 11.0, if del_hover { FG() } else { MUTE() });
        if let Some(h) = hits.as_ref() {
            let _ = h;
        }
    } else {
        p.text_mid(r.r() - px, cy, c.t, &T12, MUTE(), Align::Right);
    }
    y += 16.0;
    if settled {
        y += 2.0;
        p.text_box(x, y, iw, 1, &c.q, &T125, FG());
        if let Some(h) = hits {
            h.push((r, Hit::Card(c.id)));
            if hovered {
                h.push((Rect::new(r.r() - px - 16.0, cy - 9.0, 18.0, 18.0), Hit::Delete(c.id)));
            }
        }
        p.restore();
        return;
    }
    y += 6.0;
    let qh = p.text_box(x, y, iw, 2, &c.q, &T135M, FG())[1];
    y += qh + 8.0;
    // sparkline with area fill
    let sc = spark_color(c);
    if c.spark.len() > 1 {
        let mn = c.spark.iter().cloned().fold(f32::INFINITY, f32::min);
        let mx = c.spark.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let rng = (mx - mn).max(1e-6);
        let n = c.spark.len() - 1;
        let pts: Vec<[f32; 2]> = c.spark.iter().enumerate().map(|(i, v)| [x + iw * i as f32 / n as f32, y + 28.0 - (v - mn) / rng * 24.0]).collect();
        p.area(&pts, y + 30.0, alpha(sc, 0.16), alpha(sc, 0.03));
        p.polyline(&pts, 1.3, alpha(sc, 0.9));
    }
    y += 30.0 + 8.0;
    // footer: machine · state
    let fcy = y + 8.0;
    let mc = alpha(FG(), 0.8);
    if c.machine == "rosie" {
        icons::cloud(p, x - 1.0, fcy - 7.0, 13.0, mc);
    } else {
        icons::server(p, x, fcy - 6.0, 11.0, mc);
    }
    let mw = p.text_mid(x + 17.0, fcy, c.machine, &T12, mc, Align::Left)[0];
    let dx = x + 17.0 + mw + 8.0;
    p.text_mid(dx, fcy, "·", &T12, MUTE(), Align::Left);
    let sx = dx + 12.0;
    p.text_box(sx, fcy - 8.0, (r.r() - px - sx).max(10.0), 1, &c.state, &T12, MUTE());
    y += 16.0;
    let mut hit_list: Vec<(Rect, Hit)> = vec![(r, Hit::Card(c.id))];
    if hovered && c.decided.is_none() {
        hit_list.push((Rect::new(r.r() - px - 16.0, cy - 9.0, 18.0, 18.0), Hit::Delete(c.id)));
    }
    if let Some(g) = &c.gate {
        y += 8.0;
        p.hline(x, r.r() - px, y, LINE());
        y += 9.0;
        p.text(x, y, g, &T125, FG(), Align::Left);
        y += 17.0 + 8.0;
        let decided = c.decided;
        let morph = decided.map(|(t, _)| ease((((now - t) / 0.16) as f32).clamp(0.0, 1.0))).unwrap_or(0.0);
        // Approve
        let aw = p.measure("Approve", &T12M)[0] + 22.0;
        let dw_ = p.measure("Approved", &T12M)[0] + 22.0 + 16.0;
        let is_yes = decided.map(|d| d.1).unwrap_or(true);
        let bw = if decided.is_some() && is_yes { lerp(aw, dw_, morph) } else { aw };
        let ab = Rect::new(x, y, bw, 26.0);
        let ahov = hover == Some(Hit::Approve(c.id)) && decided.is_none();
        let base = if ahov { crate::gfx::paint::mix(WAIT(), FG(), 0.15) } else { WAIT() };
        let fill = if decided.is_some() && is_yes { crate::gfx::paint::mix(WAIT(), OK(), morph) } else if decided.is_some() { alpha(WAIT(), 0.4) } else { base };
        p.rect(ab, 7.0, fill);
        if decided.is_some() && is_yes {
            p.save();
            p.opacity *= morph;
            icons::check(p, ab.x + 10.0, ab.cy() - 6.0, 12.0, BG());
            p.restore();
            p.text_mid(ab.x + 11.0 + 16.0 * morph, ab.cy(), "Approved", &T12M, BG(), Align::Left);
        } else {
            p.text_mid(ab.cx(), ab.cy(), "Approve", &T12M, BG(), Align::Center);
        }
        // Deny
        let dlabel = if decided.map(|d| !d.1).unwrap_or(false) { "Denied" } else { "Deny" };
        let dw = p.measure(dlabel, &T12M)[0] + 22.0;
        let db = Rect::new(ab.r() + 6.0, y, dw, 26.0);
        let dhov = hover == Some(Hit::Deny(c.id)) && decided.is_none();
        p.rect_border(db, 7.0, if dhov { H8() } else { [0.0; 4] }, 1.0, LINE());
        p.text_mid(db.cx(), db.cy(), dlabel, &T12M, if decided.is_some() { MUTE() } else { FG() }, Align::Center);
        if decided.is_none() {
            hit_list.push((ab, Hit::Approve(c.id)));
            hit_list.push((db, Hit::Deny(c.id)));
        }
    }
    if let Some(h) = hits {
        h.extend(hit_list);
    }
    p.restore();
}

/// Draw a card into an offscreen sprite and composite it with a transform.
fn sprite_card(p: &mut Painter, c: &Card, r: Rect, dot_step: usize, now: f64, dx: f32, dy: f32, rot: f32, scale: f32, a: f32, shadow: f32) {
    const M: f32 = 3.0;
    let id = p.begin_sprite(r.w + 2.0 * M, r.h + 2.0 * M);
    draw_card(p, c, Rect::new(M, M, r.w, r.h), None, dot_step, now, None);
    p.end_sprite();
    let cx = r.cx() + dx;
    let cy = r.cy() + dy;
    if shadow > 0.0 {
        let sr = Rect::new(cx - r.w * 0.5 * scale, cy - r.h * 0.5 * scale, r.w * scale, r.h * scale);
        p.shadow(sr, 12.0, shadow * 22.0, shadow * 50.0 * 0.5 + 0.5, [0.0, 0.0, 0.0, shadow * 0.35 * a]);
    }
    p.draw_sprite(id, cx, cy, rot, scale, a);
}

impl App {
    pub fn draw_board(&mut self, p: &mut Painter, area: Rect) {
        let now = self.now;
        let narrow = self.narrow;
        let bx = area.x + 10.0;
        let bw = area.w - 20.0;
        let cols = [Col::Working, Col::Needs, Col::Review, Col::Settled];
        let names = ["Working", "Needs you", "Review", "Settled"];
        // column rects
        let mut crs = [Rect::default(); 4];
        if narrow {
            // stacked; y filled in below
            for cr in &mut crs {
                *cr = Rect::new(bx, 0.0, bw, 0.0);
            }
        } else {
            let cw = (bw - 220.0 - 30.0) / 3.0;
            for (i, cr) in crs.iter_mut().enumerate() {
                let x = bx + i as f32 * (cw + 10.0);
                *cr = Rect::new(x, area.y, if i == 3 { 220.0 } else { cw }, area.h - 10.0);
            }
        }
        self.hits.push((area, Hit::BoardBg));
        let scroll = self.board.scroll;
        let mut sy = area.y - scroll;
        let mut content_bottom: f32 = 0.0;
        // layout pass: targets
        let mut targets: Vec<(usize, Rect)> = Vec::new();
        for (ci, col) in cols.iter().enumerate() {
            let cr = if narrow { Rect::new(crs[ci].x, sy, crs[ci].w, 0.0) } else { crs[ci].translate(0.0, -scroll) };
            let mut y = cr.y + 38.0;
            let cardw = cr.w - 12.0;
            let mut count = 0;
            for (i, c) in self.board.cards.iter().enumerate() {
                if c.col != *col {
                    continue;
                }
                count += 1;
                let h = card_height(p, c, cardw);
                targets.push((i, Rect::new(cr.x + 6.0, y, cardw, h)));
                y += h + 8.0;
            }
            // header
            let hy = cr.y + 17.0;
            p.text_mid(cr.x + 12.0, hy, names[ci], &T12M, MUTE(), Align::Left);
            let nw = p.measure(names[ci], &T12M)[0];
            let cnt = count.to_string();
            let cw_ = p.measure(&cnt, &T12)[0];
            p.save();
            p.opacity *= 0.7;
            p.hline(cr.x + 12.0 + nw + 8.0, cr.r() - 12.0 - cw_ - 8.0, hy, LINE());
            p.restore();
            p.text_mid(cr.r() - 12.0, hy, &cnt, &T12, MUTE(), Align::Right);
            if count == 0 {
                let msg = if *col == Col::Needs { "All clear. Agents ask here when they need you." } else { "Nothing here" };
                p.text_mid(cr.cx(), cr.y + 38.0 + 30.0, msg, &T12, alpha(MUTE(), 0.7), Align::Center);
                y += 60.0;
            }
            content_bottom = content_bottom.max(y + scroll);
            if narrow {
                sy = y + 6.0;
            }
        }
        self.board.max_scroll = (content_bottom - (area.b() - 10.0)).max(0.0);
        // apply targets to tweens
        for (i, t) in &targets {
            let c = &mut self.board.cards[*i];
            c.rect = *t;
            if !c.placed {
                c.ax.snap(t.x);
                c.ay.snap(t.y);
                c.ah.snap(t.h);
                c.placed = true;
            } else if let Some(from) = c.lift_from.take() {
                c.ax.snap(t.x);
                c.ay.snap(t.y);
                c.ah.from = from.h;
                c.ah.to = t.h;
                c.ah.start = now;
                c.ah.dur = D_LIFT as f32;
                c.lift = Some((now, from.x - t.x, from.y - t.y));
            } else {
                // scroll moves everything at once; layout changes glide
                let jump_y = (c.ay.to - t.y).abs() > 0.01 && c.ay.active(now);
                let _ = jump_y;
                c.ax.set(t.x, now, D_EXPAND as f32);
                c.ay.set(t.y, now, D_EXPAND as f32);
                c.ah.set(t.h, now, D_EXPAND as f32);
            }
        }
        // draw pass
        let clip = Rect::new(area.x, area.y, area.w, area.h);
        p.save();
        p.clip_to(clip);
        let hover = if self.palette.open { None } else { self.hover };
        let dot = self.dot_step;
        let mut lifted: Vec<(usize, Rect)> = Vec::new();
        for (i, _) in &targets {
            let c = &self.board.cards[*i];
            let r = Rect::new(c.ax.get(now), c.ay.get(now), c.rect.w, c.ah.get(now));
            if c.deleting.is_some() || self.board.hidden == Some(c.id) {
                continue;
            }
            if c.lift.is_some() || c.enter.is_some() {
                lifted.push((*i, r));
                continue;
            }
            if r.b() < area.y || r.y > area.b() {
                continue;
            }
            draw_card(p, c, r, hover, dot, now, Some(&mut self.hits));
        }
        p.restore();
        // moving cards: lifted above the others (layer 1), drawn via sprites so they can tilt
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
                sprite_card(p, c, r, dot, now, tx, ty, rot.to_radians(), s, 1.0, sh);
            } else if let Some(t0) = c.enter {
                let e = ease(((now - t0) / D_EXPAND) as f32);
                sprite_card(p, c, r, dot, now, 0.0, lerp(-48.0, 0.0, e), 0.0, lerp(0.96, 1.0, e), e.min(1.0), 0.0);
            }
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
                let u = bezier(0.5, 0.0, 1.0, 0.5, (t - 0.2) / 0.8);
                (lerp(0.0, g.drift, u), lerp(-24.0, g.fall, u), lerp(1.03, 1.0, u), lerp(-g.dir * 2.0, g.rot, u))
            };
            let a = if t < 0.7 { 1.0 } else { 1.0 - (t - 0.7) / 0.3 };
            sprite_card(p, &g.card, g.rect, dot, now, tx, ty, rot.to_radians(), s, a.max(0.0), 0.0);
        }
        p.restore();
    }
}

/// Card height for a given width (the session expander's copy is drawn at the card's size).
pub(super) fn height_of(p: &mut Painter, c: &Card, w: f32) -> f32 {
    card_height(p, c, w)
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
                // a click without a drag opens the run; a drag still scrolls the board
                self.press_card = Some(id);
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
        if let Some(super::Drag::Board { last }) = &mut self.drag {
            let dy = p[1] - last[1];
            *last = p;
            self.board.scroll_by(-dy);
        }
    }
    /// Pointer up (always called; check your own state).
    pub fn board_up(&mut self, p: [f32; 2]) {
        if let Some(id) = self.press_card.take() {
            let d = ((p[0] - self.down_at[0]).powi(2) + (p[1] - self.down_at[1]).powi(2)).sqrt();
            if d < 5.0 && self.view == super::ViewKind::Agents {
                self.open_session(id);
            }
        }
    }
    /// Events from `Board::update`.
    pub fn board_events(&mut self, evs: Vec<Event>) {
        for ev in evs {
            match ev {
                Event::Approved(yes) => {
                    let s = if yes { "Approved · loop.gate.approve" } else { "Denied · loop.gate.deny" };
                    self.notice(s, false, 2.6);
                }
            }
        }
    }
}
