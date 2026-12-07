//! The Agents board (`#vBoard`, BRD-01..26): four columns, 13 sessions, FLIP moves,
//! drag and drop with a placeholder, settled undo, delete with a falling ghost,
//! incoming Needs-you cards, unread dots, the stepping Working dots, the machine filter.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Col {
    Working,
    Needs,
    Review,
    Settled,
}
pub(super) const COLS: [(Col, &str); 4] = [(Col::Working, "Working"), (Col::Needs, "Needs you"), (Col::Review, "Review"), (Col::Settled, "Settled")];

#[derive(Clone)]
pub(super) struct Card {
    pub id: &'static str,
    pub col: Col,
    pub lp: &'static str,
    /// agent id (`AGOF`)
    pub ag: &'static str,
    pub q: &'static str,
    pub machine: &'static str,
    pub state: String,
    pub t: &'static str,
    pub spark: Vec<f32>,
    pub live: bool,
    pub gate: Option<&'static str>,
    pub unread: bool,
    /// a gate button was pressed: Some(true) approve, Some(false) deny
    pub answered: Option<bool>,
}

fn agof(id: &str) -> &'static str {
    match id {
        "mem" | "nan" | "b02" => "claude",
        "gh" => "opencode",
        "exam" | "exam2" => "pi",
        "disk" => "antigravity",
        _ => "codex",
    }
}

#[allow(clippy::too_many_arguments)]
fn card(id: &'static str, col: Col, lp: &'static str, q: &'static str, machine: &'static str, state: &str, t: &'static str, spark: &[f32], gate: Option<&'static str>) -> Card {
    Card { id, col, lp, ag: agof(id), q, machine, state: state.to_string(), t, spark: spark.to_vec(), live: false, gate, unread: false, answered: None }
}

/// The mockup's `SESS` (13 cards).
pub(super) fn initial_cards() -> Vec<Card> {
    use Col::*;
    let mut v = vec![
        card("mem", Working, "mem-carry", "Does carrying memory across episodes improve dream recall?", "cthulhu", "b03 · carry2x ahead", "2m", &[], None),
        card("tok", Working, "tokenizer", "Does a unigram tokenizer beat BPE for the world model?", "rosie", "b01 · 4 of 6 runs done", "9m", &[0.40, 0.41, 0.415, 0.42, 0.418, 0.43, 0.432, 0.44], None),
        card("gh", Needs, "gh-fine-tune", "Which learning-rate schedule fine-tunes best?", "cthulhu", "Cost gate for b04", "14m", &[0.5, 0.52, 0.55, 0.54, 0.57, 0.58], Some("Approve about 100 GPU-h on cthulhu?")),
        card("nan", Needs, "mem-carry", "Why does carry4x-s2 go NaN at 61k?", "cthulhu", "Agent proposes a rerun with gradient clipping", "3h", &[0.5, 0.52, 0.55, 0.6, 0.9, 1.4, 3.0], Some("Rerun carry4x-s2 with clipping at 1.0?")),
        card("oom", Needs, "tokenizer", "tok-unigram-s3 ran out of memory on node05", "rosie", "Crashed at 41k · agent suggests batch 32", "6m", &[0.3, 0.35, 0.42, 0.5, 0.61, 0.8, 1.0], Some("Retry tok-unigram-s3 with batch size 32?")),
        card("exam2", Needs, "dream-recall-v2", "carry2x cleared the bar. Run the exam?", "cthulhu", "Exam uses seeds 13 to 15, about 12 GPU-h", "22m", &[0.2, 0.24, 0.3, 0.34, 0.37, 0.41], Some("Spend about 12 GPU-h on the exam?")),
        card("disk", Needs, "rosie", "/scratch on rosie is 91% full", "rosie", "Agent found 410 GB of old b00 checkpoints", "41m", &[0.6, 0.66, 0.72, 0.8, 0.86, 0.91], Some("Delete 410 GB of b00 checkpoints?")),
        card("exam", Review, "dream-recall-v2", "Exam passed on seeds 13 to 15", "cthulhu", "+0.041 over control", "1d", &[0.2, 0.25, 0.3, 0.33, 0.36, 0.38], None),
        card("b02", Review, "mem-carry", "b02: no clear answer yet", "cthulhu", "Not sure yet · promoted carry2x", "5h", &[0.1, 0.12, 0.11, 0.13, 0.12], None),
        card("s1", Settled, "mem-carry", "b01 verdict reviewed", "cthulhu", "", "2d", &[], None),
        card("s2", Settled, "rosie", "Disk full on rosie fixed", "rosie", "", "3d", &[], None),
        card("s3", Settled, "mem-carry", "b00 smoke test", "cthulhu", "", "4d", &[], None),
    ];
    v[0].live = true;
    v[7].unread = true;
    v
}

/// `INCOMING`: agents keep raising new questions.
pub(super) fn incoming() -> Vec<Card> {
    let mut v = vec![
        card("lr", Col::Needs, "gh-fine-tune", "Loss spiked at step 8k on lr 3e-4", "cthulhu", "Agent wants to lower lr to 1e-4 and resume", "now", &[0.5, 0.46, 0.42, 0.4, 0.9, 0.7], Some("Resume from step 7.5k with lr 1e-4?")),
        card("seeds", Col::Needs, "mem-carry", "b03 is borderline. Add 3 more seeds?", "cthulhu", "carry4x interval still crosses zero", "now", &[0.1, 0.14, 0.12, 0.16, 0.15, 0.17], Some("Add seeds 6 to 8 for both arms (about 9 GPU-h)?")),
        card("quota", Col::Needs, "tokenizer", "rosie fair-share is low this week", "rosie", "Jobs wait about 3 h · cthulhu is free", "now", &[0.9, 0.8, 0.7, 0.55, 0.4, 0.3], Some("Move the last 2 tokenizer runs to cthulhu?")),
        card("nan2", Col::Needs, "dream-recall-v2", "Why did the exam run on seed 14 stall?", "cthulhu", "No progress for 20 min · GPU idle", "now", &[0.3, 0.4, 0.5, 0.5, 0.5, 0.5], Some("Restart seed 14 from its last checkpoint?")),
    ];
    for (c, a) in v.iter_mut().zip(["opencode", "claude", "codex", "pi"]) {
        c.ag = a;
        c.unread = true;
    }
    v
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum AnimKind {
    Slide,
    Moved,
    /// fade and rise in: (dy, scale0)
    Enter(f32, f32),
}

#[derive(Clone, Copy)]
pub(super) struct CardAnim {
    pub target: Rect,
    pub from: Rect,
    pub t0: f64,
    pub dur: f64,
    pub kind: AnimKind,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Xf {
    pub translate: Vec2,
    pub scale: f32,
    pub rot_deg: f32,
    pub shadow: f32,
    pub opacity: f32,
}

impl CardAnim {
    pub fn active(&self, now: f64) -> bool {
        self.dur > 0.0 && now - self.t0 < self.dur
    }
    /// Displayed (untransformed) rect and extra transform.
    pub fn current(&self, now: f64) -> (Rect, Xf) {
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
            AnimKind::Enter(dy, s0) => {
                let mut x = id;
                x.opacity = p.clamp(0.0, 1.0).min(e.clamp(0.0, 1.0));
                x.translate = vec2(0.0, dy * (1.0 - e));
                x.scale = lerp(s0, 1.0, e);
                (self.target, x)
            }
            AnimKind::Moved => {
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

pub(super) struct Ghost {
    pub card: Card,
    pub rect: Rect,
    pub t0: f64,
    pub dir: f32,
    pub rot: f32,
    pub drift: f32,
    pub fall: f32,
}
pub(super) fn ghost_d() -> f64 {
    T_EXPAND() * 2.2
}

impl Ghost {
    fn xf(&self, now: f64) -> Xf {
        let p = (((now - self.t0) / ghost_d().max(1e-6)) as f32).clamp(0.0, 1.0);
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

/// A card being dragged (BRD-15/16).
pub(super) struct DragCard {
    pub id: &'static str,
    pub start: Pos2,
    pub grab: Vec2,
    pub rect: Rect,
    pub dragging: bool,
    /// placeholder: (column, index among that column's visible cards)
    pub ph: Option<(Col, usize)>,
    /// dropped: glide from `rect` to the placeholder, then commit
    pub drop_t0: Option<f64>,
    pub drop_from: Rect,
    pub drop_to: Rect,
}

/// Emit shapes with scale + rotation about `center` and a translation.
/// egui shapes can't rotate, so we tessellate to meshes and rotate vertices.
pub(super) fn emit_xf(ctx: &egui::Context, painter: &Painter, shapes: Vec<Shape>, center: Pos2, xf: &Xf) {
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
pub(super) struct CardGeom {
    pub title: Arc<Galley>,
    pub title_y: f32,
    pub spark: Option<Rect>,
    pub foot_y: f32,
    pub gate: Option<(f32, Arc<Galley>, f32, Rect, Rect)>, // line y, text, text y, approve, deny
    pub h: f32,
}

pub(super) fn card_geom(p: &Painter, c: &Card, x: f32, y: f32, w: f32) -> CardGeom {
    if c.col == Col::Settled {
        // compact: padding 8 10, top row and a 1-line 12.5 px question
        let title = txt_clip(p, c.q, fm(12.5), FG(), w - 20.0, 1, None);
        let title_y = y + 8.0 + 17.0 + 6.0;
        let h = title_y + title.size().y + 8.0 - y;
        return CardGeom { title, title_y, spark: None, foot_y: 0.0, gate: None, h };
    }
    let title = txt_clip(p, c.q, fm(13.5), FG(), w - 24.0, 2, Some(18.0));
    let title_y = y + 12.0 + 17.0 + 6.0;
    let sy = title_y + title.size().y + 8.0;
    let spark = Rect::from_min_size(pos2(x + 12.0, sy), vec2(w - 24.0, 30.0));
    let foot_y = spark.bottom() + 8.0 + 8.0;
    let mut bottom = foot_y + 8.0;
    let gate = c.gate.map(|g| {
        let line_y = bottom + 8.0;
        let text = txt_clip(p, g, f(12.5), FG(), w - 24.0, 2, None);
        let ty = line_y + 8.0;
        let by = ty + text.size().y + 8.0;
        let aw = if c.answered == Some(true) { 92.0 } else { 71.0 };
        let dw = if c.answered == Some(false) { 80.0 } else { 52.0 };
        let ap = Rect::from_min_size(pos2(x + 12.0, by), vec2(aw, 26.0));
        let dn = Rect::from_min_size(pos2(ap.right() + 6.0, by), vec2(dw, 26.0));
        bottom = by + 26.0;
        (line_y, text, ty, ap, dn)
    });
    CardGeom { title, title_y, spark: Some(spark), foot_y, gate, h: bottom + 10.0 - y }
}

#[derive(Default, Clone, Copy)]
pub(super) struct CardHover {
    pub card: f32,
    pub del: bool,
    pub approve: bool,
    pub deny: bool,
}

/// The mockup's `cardHTML`.
#[allow(clippy::too_many_arguments)]
pub(super) fn card_shapes(p: &Painter, c: &Card, r: Rect, hv: &CardHover, live_spark: &[f32], shadow: f32, dot_step: usize, ms: &[crate::model::Machine]) -> Vec<Shape> {
    let mut out = Vec::with_capacity(40);
    let settled = c.col == Col::Settled;
    let g = card_geom(p, c, r.left(), r.top(), r.width());
    if shadow > 0.0 {
        let sh = Shadow { offset: [0, (22.0 * shadow) as i8], blur: (50.0 * shadow) as u8, spread: 0, color: Color32::from_black_alpha((0.35 * shadow * 255.0) as u8) };
        out.push(Shape::Rect(sh.as_shape(r, 12)));
    }
    if hv.card > 0.0 {
        let sh = Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha((0.12 * hv.card * 255.0) as u8) };
        out.push(Shape::Rect(sh.as_shape(r, 12)));
    }
    let ring = mix(LINE(), alpha_over(FG(), 0.22, PANE()), hv.card);
    out.push(Shape::Rect(RectShape::new(r, 12, card_fill(), Stroke::new(1.0, ring), StrokeKind::Inside)));
    if c.unread {
        out.push(Shape::circle_filled(pos2(r.left() + 7.0, r.top() + 18.0), 2.0, OK()));
    }
    let pad = if settled { 10.0 } else { 12.0 };
    let x = r.left() + pad;
    let cy = r.top() + if settled { 8.0 } else { 12.0 } + 8.5;
    // status icon (14 px box)
    match c.col {
        Col::Working => {
            for i in 0..3 {
                let a = if i == dot_step % 3 { 1.0 } else { 0.3 };
                out.push(Shape::circle_filled(pos2(x + 2.5 + i as f32 * 5.0, cy), 1.5, alpha(RUN(), a)));
            }
        }
        Col::Needs => crate::icons::icon(&mut out, if c.gate.is_some() { "shield" } else { "msg" }, pos2(x + 7.0, cy), 14.0, WAIT()),
        Col::Review => crate::icons::icon(&mut out, "done", pos2(x + 7.0, cy), 14.0, OK()),
        Col::Settled => crate::icons::icon(&mut out, "check", pos2(x + 7.0, cy), 14.0, MUTE()),
    }
    let nr = txt(&mut out, p, pos2(x + 21.0, cy), Align2::LEFT_CENTER, c.lp, f(12.0), MUTE());
    if !settled {
        let chip = p.layout_no_wrap(crate::model::agent(c.ag).1.to_string(), f(10.5), MUTE());
        let chip_r = Rect::from_min_size(pos2(nr.right() + 7.0, cy - 8.0), vec2(chip.size().x + 12.0, 16.0));
        if chip_r.right() < r.right() - 40.0 {
            out.push(Shape::Rect(RectShape::filled(chip_r, 5, h(6.0))));
            out.push(Shape::galley(pos2(chip_r.left() + 6.0, cy - chip.size().y / 2.0), chip, MUTE()));
        }
    }
    let rpad = if settled { 10.0 } else { 12.0 };
    if hv.card > 0.5 {
        let xr = Rect::from_center_size(pos2(r.right() - rpad - 6.0, cy), vec2(20.0, 20.0));
        if hv.del {
            out.push(Shape::Rect(RectShape::filled(xr, 6, h(8.0))));
        }
        crate::icons::icon(&mut out, "x", xr.center(), 12.0, if hv.del { BAD() } else { MUTE() });
    } else {
        txt(&mut out, p, pos2(r.right() - rpad, cy), Align2::RIGHT_CENTER, c.t, f(12.0), MUTE());
    }
    out.push(Shape::galley(pos2(x, g.title_y), g.title.clone(), FG()));
    if let Some(sr) = g.spark {
        let scol = match c.col {
            Col::Needs => WAIT(),
            Col::Review => OK(),
            _ => C2(),
        };
        let vals: Vec<f32> = if c.live { live_spark.to_vec() } else { c.spark.clone() };
        spark_shapes(&mut out, sr, &vals, scol, 0.12);
        let mc = alpha(FG(), 0.8);
        let icon = ms.iter().find(|m| m.key == c.machine).map_or("server", |m| m.icon);
        crate::icons::icon(&mut out, icon, pos2(x + 6.0, g.foot_y), 12.0, mc);
        let mr = txt(&mut out, p, pos2(x + 17.0, g.foot_y), Align2::LEFT_CENTER, c.machine, f(12.0), mc);
        let dot = txt(&mut out, p, pos2(mr.right() + 8.0, g.foot_y), Align2::LEFT_CENTER, "·", f(12.0), MUTE());
        let st = txt_clip(p, &c.state, f(12.0), MUTE(), (r.right() - 12.0 - dot.right() - 8.0).max(10.0), 1, None);
        out.push(Shape::galley(pos2(dot.right() + 8.0, g.foot_y - st.size().y / 2.0), st, MUTE()));
    }
    if let Some((ly, text, ty, ap, dn)) = &g.gate {
        out.push(Shape::line_segment([pos2(x, *ly), pos2(r.right() - 12.0, *ly)], Stroke::new(1.0, LINE())));
        out.push(Shape::galley(pos2(x, *ty), text.clone(), FG()));
        let done = |out: &mut Vec<Shape>, b: Rect, label: &str| {
            out.push(Shape::Rect(RectShape::filled(b, 7, OK())));
            icon_check(out, pos2(b.left() + 16.0, b.center().y), BG(), 1.5);
            txt(out, p, pos2(b.left() + 27.0, b.center().y), Align2::LEFT_CENTER, label, fm(12.0), BG());
        };
        match c.answered {
            Some(true) => done(&mut out, *ap, "Approved"),
            _ => {
                let fill = if hv.approve && c.answered.is_none() { mix(WAIT(), FG(), 0.12) } else { WAIT() };
                out.push(Shape::Rect(RectShape::filled(*ap, 7, fill)));
                txt(&mut out, p, ap.center(), Align2::CENTER_CENTER, "Approve", fm(12.0), BG());
            }
        }
        match c.answered {
            Some(false) => done(&mut out, *dn, "Denied"),
            _ => {
                out.push(Shape::Rect(RectShape::new(*dn, 7, if hv.deny && c.answered.is_none() { h(8.0) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                txt(&mut out, p, dn.center(), Align2::CENTER_CENTER, "Deny", fm(12.0), FG());
            }
        }
    }
    out
}

/// fg at `a` over `under` (a CSS color-mix with transparent, flattened).
fn alpha_over(c: Color32, a: f32, under: Color32) -> Color32 {
    mix(under, c, a)
}
/// Card fill: pane, or pane at 70 % for the Glass material (TOK-14).
pub(super) fn card_fill() -> Color32 {
    if crate::settings::is("material", "glass") { alpha(PANE(), 0.70) } else { PANE() }
}

pub(super) struct BoardLayout {
    pub cols: Vec<(Col, Rect)>,
}

impl App {
    /// Cards shown with the machine-bar filter.
    pub(super) fn board_visible(&self, c: &Card) -> bool {
        let mf = self.panes.mfocus;
        mf == 0 || self.panes.ms.get(mf - 1).is_some_and(|m| m.key == c.machine)
    }

    pub(super) fn needs_count(&self) -> usize {
        self.cards.iter().filter(|c| c.col == Col::Needs).count()
    }

    /// `flipBoard`: the next layout pass animates moves (unless motion is Off).
    pub(super) fn flip(&mut self, moved: Option<&'static str>) {
        if !motion_off() {
            self.flip_armed = true;
            self.moved_id = moved;
        }
    }

    pub(super) fn board_filter_changed(&mut self, _now: f64) {
        self.flip(None);
    }

    pub(super) fn reset_board(&mut self) {
        self.cards = initial_cards();
        self.incoming = incoming();
        self.anims.clear();
        self.ghosts.clear();
        self.pending_remove.clear();
        self.pending_answer.clear();
        self.notices.clear();
        self.undo = None;
        self.settled_undo = None;
        self.moved_id = None;
    }

    /// Approve or deny a gate (BRD-12).
    pub(super) fn answer_gate(&mut self, id: &'static str, yes: bool, now: f64) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            if c.answered.is_some() {
                return;
            }
            c.answered = Some(yes);
            self.pending_answer.push((now + T_FAST() + 0.180, id, yes));
        }
    }

    pub(super) fn delete_card(&mut self, id: &'static str, now: f64) {
        if self.ghosts.iter().any(|g| g.card.id == id) {
            return;
        }
        let Some(idx) = self.cards.iter().position(|c| c.id == id) else { return };
        let card = self.cards[idx].clone();
        let screen_h = self.screen.height();
        if motion_off() || !self.card_rects.contains_key(id) {
            self.cards.remove(idx);
            self.anims.remove(id);
        } else {
            let rect = self.card_draw_rect(id).unwrap_or(self.card_rects[id]);
            let r = rnd01(&mut self.rng);
            let dir = if r < 0.5 { -1.0 } else { 1.0 };
            let rot = dir * (10.0 + rnd01(&mut self.rng) * 12.0);
            let drift = dir * (20.0 + rnd01(&mut self.rng) * 50.0);
            let fall = screen_h - rect.top() + 60.0;
            self.ghosts.push(Ghost { card: card.clone(), rect, t0: now, dir, rot, drift, fall });
            self.pending_remove.push((now + ghost_d() * 0.24, id));
        }
        self.undo = Some((card.clone(), idx));
        self.notices.retain(|n| n.undo != Undo::Delete);
        let q: String = card.q.chars().take(36).collect();
        self.notices.push(Notice::new(format!("Deleted “{q}”"), Some("loop.delete".into()), None, now).ttl(5.0).undo(Undo::Delete));
    }

    pub(super) fn undo_delete(&mut self, now: f64) {
        if let Some((card, idx)) = self.undo.take() {
            let id = card.id;
            let i = idx.min(self.cards.len());
            self.cards.insert(i, card);
            self.anims.remove(id);
            self.flip(None);
            if !motion_off() {
                self.anims.insert(id, CardAnim { target: Rect::NOTHING, from: Rect::NOTHING, t0: now, dur: T_EXPAND(), kind: AnimKind::Enter(-48.0, 0.96) });
            }
            self.notices.retain(|n| n.undo != Undo::Delete);
        }
    }

    pub(super) fn undo_settled(&mut self, now: f64) {
        if let Some((id, prev)) = self.settled_undo.take() {
            if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
                c.col = prev;
            }
            self.flip(Some(id));
            self.notices.retain(|n| n.undo != Undo::Settled);
            let _ = now;
        }
    }

    /// The decided Ctrl/⌘+Z: undo the most recent board change that offers Undo.
    pub(super) fn do_undo(&mut self, now: f64) {
        let last = self.notices.iter().rev().find(|n| matches!(n.undo, Undo::Delete | Undo::Settled)).map(|n| n.undo);
        match last {
            Some(Undo::Settled) => self.undo_settled(now),
            Some(Undo::Delete) => self.undo_delete(now),
            _ => {}
        }
    }

    /// Board timers: answered gates move, deleted cards leave, incoming every 14 s,
    /// Working dots every 320 ms, carry4x every 700 ms.
    pub(super) fn board_timers(&mut self, now: f64) {
        let due: Vec<(&'static str, bool)> = self.pending_answer.iter().filter(|(t, _, _)| *t <= now).map(|(_, id, y)| (*id, *y)).collect();
        self.pending_answer.retain(|(t, _, _)| *t > now);
        for (id, yes) in due {
            if let Some(i) = self.cards.iter().position(|c| c.id == id) {
                let mut c = self.cards.remove(i);
                c.gate = None;
                c.answered = None;
                c.col = Col::Working;
                c.state = if yes { "Approved · agent is on it".into() } else { "Denied · agent will propose another plan".into() };
                self.cards.insert(0, c);
                self.flip(Some(id));
                let (t, api) = if yes { ("Approved", "loop.gate.approve") } else { ("Denied", "loop.gate.deny") };
                self.notices.push(Notice::new(t.into(), Some(api.into()), Some("check"), now));
            }
        }
        let rem: Vec<&'static str> = self.pending_remove.iter().filter(|(t, _)| *t <= now).map(|(_, id)| *id).collect();
        self.pending_remove.retain(|(t, _)| *t > now);
        for id in rem {
            self.cards.retain(|c| c.id != id);
            self.anims.remove(id);
            self.flip(None);
        }
        self.ghosts.retain(|g| now - g.t0 < ghost_d());
        // Working dots (LIVE-03)
        if now - self.dot_t >= 0.32 {
            self.dot_t = now;
            self.dot_step += 1;
        }
        // incoming (LIVE-04, BRD-22)
        if self.incoming_t == 0.0 {
            self.incoming_t = now;
        }
        if now - self.incoming_t >= 14.0 && !self.args.selftest_like() {
            self.incoming_t = now;
            let busy = self.drag.is_some() || self.expand.is_some();
            if !self.incoming.is_empty() && self.needs_count() < 4 && !busy {
                let c = self.incoming.remove(0);
                let i = self.cards.iter().position(|x| x.col == Col::Needs).unwrap_or(0);
                let (id, q) = (c.id, c.q);
                self.cards.insert(i, c);
                self.flip(None);
                if !motion_off() {
                    self.anims.insert(id, CardAnim { target: Rect::NOTHING, from: Rect::NOTHING, t0: now, dur: T_EXPAND(), kind: AnimKind::Enter(-28.0, 0.97) });
                }
                self.notices.push(Notice::new(format!("Needs you · {q}"), None, Some("shield"), now).icon_col(WAIT()));
            }
        }
        // carry4x grows (LIVE-01)
        if self.live_t == 0.0 {
            self.live_t = now;
        }
        while now - self.live_t >= 0.7 {
            self.live_t += 0.7;
            let l = chart::len(2);
            if l < chart::N {
                chart::LEN4.store((l + chart::N / 200).min(chart::N), std::sync::atomic::Ordering::Relaxed);
                self.chart_changed = true;
                self.live_steps += 1;
            }
        }
        // the live card's text: every 5 steps (BRD-25)
        let lk = chart::len(2) / (chart::N / 200);
        if self.live_steps % 5 == 0 || lk >= 200 {
            let s = if lk >= 200 { "b03 finished · verdict ready".to_string() } else { format!("b03 · {lk}/200k · carry2x ahead") };
            if let Some(c) = self.cards.iter_mut().find(|c| c.id == "mem")
                && self.panes.ask_state_text.is_none()
            {
                c.state = s;
            }
        }
    }

    /// The live `mem` sparkline: carry2x seed 1, every 10th step, as far as carry4x has run.
    fn live_spark(&self) -> Vec<f32> {
        let lk = chart::len(2) / (chart::N / 200);
        let n = lk.div_ceil(10).max(2);
        let per = chart::N / 200 * 10;
        (0..n).map(|i| self.series.mean(1, 0, i * per, i * per + chart::N / 200)).collect()
    }

    pub(super) fn card_draw_rect(&self, id: &str) -> Option<Rect> {
        self.card_draw.get(id).copied()
    }

    pub(super) fn board_view(&mut self, ui: &egui::Ui, p: &Painter, area: Rect, now: f64, live: bool, vis: f32) {
        let ctx = ui.ctx().clone();
        let narrow = self.screen.width() <= 760.0;
        // columns: three equal plus a 220 px Settled (NAR-01: 4 × max(78vw) scrolled with snap)
        let gap = 10.0;
        let (col_w, settled_w) = if narrow { let w = (self.screen.width() * 0.78).max((area.width() - 3.0 * gap) / 4.0); (w, w) } else { (((area.width() - 3.0 * gap - 220.0) / 3.0).max(60.0), 220.0) };
        let total_w = col_w * 3.0 + settled_w + 3.0 * gap;
        let max_hs = (total_w - area.width()).max(0.0);
        if narrow {
            if live && ctx_hover(ui).is_some_and(|q| area.contains(q)) {
                let d = ctx.input(|i| i.smooth_scroll_delta);
                let dx = if d.x.abs() > 0.0 { d.x } else { 0.0 };
                if dx != 0.0 {
                    self.board_hs.snap((self.board_hs.get(now) - dx).clamp(0.0, max_hs));
                    self.board_hs_t = now;
                }
            }
            // mandatory snap to a column start once scrolling stops
            if now - self.board_hs_t > 0.12 && !self.board_hs.active(now) {
                let cur = self.board_hs.get(now);
                let k = (cur / (col_w + gap)).round();
                let to = (k * (col_w + gap)).clamp(0.0, max_hs);
                if (to - cur).abs() > 0.5 {
                    self.board_hs.set(to, now, T_FAST());
                }
            }
        } else {
            self.board_hs.snap(0.0);
        }
        let hs = self.board_hs.get(now);
        let mut cols: Vec<(Col, Rect)> = vec![];
        let mut x = area.left() - hs;
        for (i, (c, _)) in COLS.iter().enumerate() {
            let w = if i == 3 { settled_w } else { col_w };
            cols.push((*c, Rect::from_min_max(pos2(x, area.top()), pos2(x + w, area.bottom()))));
            x += w + gap;
        }
        let bp = p.with_clip_rect(area.expand2(vec2(10.0, 0.0)).intersect(p.clip_rect()));
        let mut out = vec![];
        let filt_name = if self.panes.mfocus > 0 { Some(self.panes.ms[self.panes.mfocus - 1].key) } else { None };
        for (ci, (col, name)) in COLS.iter().enumerate() {
            let cr = cols[ci].1;
            let hy = cr.top() + 17.0;
            let nr = txt(&mut out, &bp, pos2(cr.left() + 12.0, hy), Align2::LEFT_CENTER, name, fm(12.0), MUTE());
            let n = self.cards.iter().filter(|c| c.col == *col && self.board_visible(c)).count();
            let cnt = txt(&mut out, &bp, pos2(cr.right() - 12.0, hy), Align2::RIGHT_CENTER, &n.to_string(), f(12.0), MUTE());
            out.push(Shape::line_segment([pos2(nr.right() + 8.0, hy), pos2(cnt.left() - 8.0, hy)], Stroke::new(1.0, alpha(LINE(), 0.7))));
        }
        bp.extend(out);

        // ---- layout (content space: no scroll) ----
        let drag_id = self.drag.as_ref().filter(|d| d.dragging).map(|d| d.id);
        let ph = self.drag.as_ref().filter(|d| d.dragging).and_then(|d| d.ph.map(|p| (p.0, p.1, d.rect.height())));
        let mut placed: Vec<(usize, Rect)> = vec![];
        let mut ph_rect: Option<Rect> = None;
        let mut empties: Vec<(Col, Rect)> = vec![];
        let mut col_h: Vec<f32> = vec![];
        for (ci, (col, cr)) in cols.iter().enumerate() {
            let x = cr.left() + 6.0;
            let w = cr.width() - 12.0;
            let top = cr.top() + 34.0 + 2.0;
            let mut y = top;
            let mut k = 0usize;
            let idxs: Vec<usize> = self.cards.iter().enumerate().filter(|(_, c)| c.col == *col && self.board_visible(c) && Some(c.id) != drag_id).map(|(i, _)| i).collect();
            for &i in &idxs {
                if let Some((pc, pi, phh)) = ph
                    && pc == *col
                    && pi == k
                {
                    ph_rect = Some(Rect::from_min_size(pos2(x, y), vec2(w, phh)));
                    y += phh + 8.0;
                }
                let g = card_geom(p, &self.cards[i], x, y, w);
                placed.push((i, Rect::from_min_size(pos2(x, y), vec2(w, g.h))));
                y += g.h + 8.0;
                k += 1;
            }
            if let Some((pc, pi, phh)) = ph
                && pc == *col
                && pi >= k
            {
                ph_rect = Some(Rect::from_min_size(pos2(x, y), vec2(w, phh)));
                y += phh + 8.0;
            }
            if idxs.is_empty() && !(ph.is_some_and(|p| p.0 == *col)) {
                let er = Rect::from_min_size(pos2(x, y), vec2(w, 62.0));
                empties.push((*col, er));
                y += 62.0;
            }
            col_h.push(y - top + 12.0);
            let _ = ci;
        }
        // column scroll
        let hover_pos = ctx_hover(ui);
        for (ci, (_, cr)) in cols.iter().enumerate() {
            let body_h = cr.height() - 36.0;
            let max_s = (col_h[ci] - body_h).max(0.0);
            if live && hover_pos.is_some_and(|q| cr.contains(q)) {
                let wh = ctx.input(|i| i.smooth_scroll_delta.y);
                self.col_scroll[ci] -= wh;
            }
            self.col_scroll[ci] = self.col_scroll[ci].clamp(0.0, max_s);
        }
        let col_index = |c: Col| COLS.iter().position(|x| x.0 == c).unwrap();
        let scrolled = |r: Rect, c: Col, s: &[f32; 4]| r.translate(vec2(0.0, -s[col_index(c)]));

        for &(i, target) in &placed {
            self.card_rects.insert(self.cards[i].id, scrolled(target, self.cards[i].col, &self.col_scroll));
        }
        if let Some(id) = self.pending_open.take() {
            if let Some(&r) = self.card_rects.get(id) {
                self.open_session(id, r, now);
            }
        }
        if let Some(id) = self.pending_delete.take() {
            self.delete_card(id, now);
        }
        // FLIP: animate targets that changed after a mutation
        let armed = std::mem::take(&mut self.flip_armed);
        let moved_id = if armed { self.moved_id.take() } else { None };
        for &(i, target) in &placed {
            let id = self.cards[i].id;
            match self.anims.get_mut(id) {
                None => {
                    let kind = if armed && !self.first_board { AnimKind::Enter(8.0, 0.98) } else { AnimKind::Slide };
                    let dur = if kind == AnimKind::Slide { 0.0 } else { T_EXPAND() * 0.8 };
                    self.anims.insert(id, CardAnim { target, from: target, t0: now, dur, kind });
                }
                Some(a) if matches!(a.kind, AnimKind::Enter(..)) && a.target == Rect::NOTHING => {
                    a.target = target;
                    a.from = target;
                    a.t0 = now;
                }
                Some(a) => {
                    let changed = (a.target.min - target.min).length() > 0.5 || (a.target.height() - target.height()).abs() > 0.5;
                    if changed {
                        if armed || self.drag.as_ref().is_some_and(|d| d.dragging) {
                            let (cur, _) = a.current(now);
                            let is_moved = moved_id == Some(id);
                            *a = CardAnim {
                                target,
                                from: cur,
                                t0: now,
                                dur: if motion_off() { 0.0 } else if is_moved { T_EXPAND() * 1.3 } else if self.drag.is_some() { T_FAST() } else { T_EXPAND() },
                                kind: if is_moved { AnimKind::Moved } else { AnimKind::Slide },
                            };
                        } else {
                            a.target = target;
                            a.from = target;
                            if a.kind == AnimKind::Slide {
                                a.dur = 0.0;
                            }
                        }
                    }
                }
            }
        }
        self.first_board = false;

        // ---- empty states (dashed box, 22 px padding, 12 px mute) ----
        let mut es = vec![];
        for (col, er) in &empties {
            let r = scrolled(*er, *col, &self.col_scroll);
            dashed_rect_shapes(&mut es, r, LINE(), 12.0);
            let t = match (filt_name, col) {
                (Some(m), _) => format!("Nothing on {m}"),
                (None, Col::Needs) => "All clear. Agents ask here when they need you.".into(),
                _ => "Nothing here".into(),
            };
            let g = txt_clip(&bp, &t, f(12.0), MUTE(), r.width() - 16.0, 3, None);
            es.push(Shape::galley(r.center() - g.size() / 2.0, g, MUTE()));
        }
        bp.extend(es);
        // placeholder (BRD-15)
        if let (Some(phr), Some((pc, _, _))) = (ph_rect, ph) {
            let r = scrolled(phr, pc, &self.col_scroll);
            let tcol = self.drag.as_ref().and_then(|d| d.ph.map(|p| p.0));
            let target = tcol == Some(pc);
            let ci = col_index(pc);
            if target {
                let cards_area = Rect::from_min_max(pos2(cols[ci].1.left() + 4.0, cols[ci].1.top() + 34.0), cols[ci].1.max);
                bp.add(RectShape::filled(cards_area, 12, h(4.0)));
                bp.add(RectShape::filled(r, 12, h(4.0)));
            }
            let mut s = vec![];
            dashed_rect_shapes(&mut s, r, alpha(FG(), if target { 0.45 } else { 0.25 }), 12.0);
            bp.extend(s);
        }

        // ---- interaction + paint ----
        let fly = {
            let mut f = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("fly")));
            f.multiply_opacity(vis);
            f
        };
        let live_spark = self.live_spark();
        let (pressed, ppos) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.interact_pos()));
        let mut actions: Vec<(u8, &'static str, Rect)> = vec![];
        let mut bench_targets = (None, None, None, None);
        self.card_draw.clear();
        for &(i, _) in &placed {
            let c = &self.cards[i];
            if self.ghosts.iter().any(|g| g.card.id == c.id) {
                continue;
            }
            if self.expand.as_ref().is_some_and(|e| e.card.id == c.id && e.hides_card(now)) {
                continue;
            }
            let Some(a) = self.anims.get(c.id).copied() else { continue };
            let (rect0, xf) = a.current(now);
            let rect = scrolled(rect0, c.col, &self.col_scroll);
            self.card_draw.insert(c.id, rect);
            let animating = a.active(now);
            let mut hv = CardHover::default();
            let colr = cols[col_index(c.col)].1;
            let in_col = |q: Pos2| q.y > colr.top() + 34.0 && area.contains(q);
            let hovered = live && !animating && self.drag.is_none() && hover_pos.is_some_and(|hp| rect.contains(hp) && in_col(hp));
            hv.card = ctx.animate_bool_with_time(Id::new(("cardhv", c.id)), hovered, 0.14);
            if live && !animating && self.drag.is_none() {
                let xr = Rect::from_center_size(pos2(rect.right() - if c.col == Col::Settled { 16.0 } else { 18.0 }, rect.top() + if c.col == Col::Settled { 16.5 } else { 20.5 }), vec2(20.0, 20.0));
                hv.del = hovered && hover_pos.is_some_and(|q| xr.contains(q));
                if hovered {
                    crate::tip::tip(hover_pos, xr, "Delete");
                }
                let g = card_geom(p, c, rect.left(), rect.top(), rect.width());
                let mut on_button = false;
                if let Some((_, _, _, ap, dn)) = g.gate {
                    hv.approve = hover_pos.is_some_and(|q| ap.contains(q));
                    hv.deny = hover_pos.is_some_and(|q| dn.contains(q));
                    if pressed && ppos.is_some_and(|q| ap.contains(q) && in_col(q)) {
                        actions.push((0, c.id, rect));
                        on_button = true;
                    }
                    if pressed && ppos.is_some_and(|q| dn.contains(q) && in_col(q)) {
                        actions.push((3, c.id, rect));
                        on_button = true;
                    }
                    if c.col == Col::Needs && bench_targets.0.is_none() && c.answered.is_none() {
                        bench_targets.0 = Some(ap.center());
                    }
                }
                if hovered && pressed && ppos.is_some_and(|q| xr.contains(q)) {
                    actions.push((1, c.id, rect));
                    on_button = true;
                }
                if !on_button && pressed && ppos.is_some_and(|q| rect.contains(q) && in_col(q)) {
                    actions.push((4, c.id, rect));
                }
                if c.id == "mem" {
                    bench_targets.3 = Some(pos2(rect.left() + 120.0, rect.top() + 44.0));
                }
                if c.col == Col::Needs && c.id != "gh" && bench_targets.1.is_none() && c.gate.is_some() && c.answered.is_none() {
                    bench_targets.1 = Some(rect.center());
                    bench_targets.2 = Some(xr.center());
                }
            }
            let shapes = card_shapes(p, c, rect, &hv, &live_spark, xf.shadow, self.dot_step, &self.panes.ms);
            let settled_op = if c.col == Col::Settled { lerp(0.75, 1.0, hv.card) } else { 1.0 };
            if animating && !matches!(a.kind, AnimKind::Slide) {
                let mut fp = fly.clone();
                fp.multiply_opacity(xf.opacity * settled_op);
                emit_xf(&ctx, &fp, shapes, rect.center(), &xf);
            } else {
                let mut cp = bp.with_clip_rect(Rect::from_min_max(pos2(colr.left() - 4.0, colr.top() + 34.0), pos2(colr.right() + 4.0, colr.bottom() + 10.0)).intersect(bp.clip_rect()));
                cp.multiply_opacity(settled_op);
                cp.extend(shapes);
            }
        }
        // ---- drag: lifted card, placeholder slot, drop glide ----
        self.drag_tick(ui, p, &cols, &placed, now, live, vis);
        // ghosts (deleted cards falling)
        for g in &self.ghosts {
            let xf = g.xf(now);
            let hv = CardHover::default();
            let shapes = card_shapes(p, &g.card, g.rect, &hv, &live_spark, 0.0, self.dot_step, &self.panes.ms);
            let mut fp = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("ghost")));
            fp.multiply_opacity(xf.opacity * vis);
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
                0 => self.answer_gate(id, true, now),
                3 => self.answer_gate(id, false, now),
                1 => self.delete_card(id, now),
                _ => {
                    let ptr = ppos.unwrap_or(rect.center());
                    self.drag = Some(DragCard { id, start: ptr, grab: ptr - rect.min, rect, dragging: false, ph: None, drop_t0: None, drop_from: rect, drop_to: rect });
                }
            }
        }
        let _ = BoardLayout { cols: vec![] };
    }

    /// Pointer handling for a pressed card: open on release, or drag after 5 px.
    #[allow(clippy::too_many_arguments)]
    fn drag_tick(&mut self, ui: &egui::Ui, p: &Painter, cols: &[(Col, Rect)], placed: &[(usize, Rect)], now: f64, live: bool, vis: f32) {
        let ctx = ui.ctx().clone();
        let Some(d) = &mut self.drag else { return };
        let (down, ptr) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        // dropping: glide to the placeholder, then commit the order
        if let Some(t0) = d.drop_t0 {
            let k = if T_FAST() <= 0.0 { 1.0 } else { (((now - t0) / T_FAST()) as f32).clamp(0.0, 1.0) };
            let e = ease(k);
            let r = Rect::from_min_size(d.drop_from.min + (d.drop_to.min - d.drop_from.min) * e, d.drop_from.size());
            let idx = self.cards.iter().position(|c| c.id == d.id);
            if let Some(i) = idx {
                let c = self.cards[i].clone();
                let rot = 1.2 * (1.0 - e);
                let xf = Xf { translate: Vec2::ZERO, scale: lerp(1.02, 1.0, e), rot_deg: rot, shadow: 0.0, opacity: 1.0 };
                let mut shapes = vec![Shape::Rect(Shadow { offset: [0, 18], blur: 40, spread: 0, color: Color32::from_black_alpha((0.3 * (1.0 - e) * 255.0) as u8) }.as_shape(r, 12))];
                shapes.extend(card_shapes(p, &c, r, &CardHover::default(), &[], 0.0, self.dot_step, &self.panes.ms));
                let mut fp = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("lift")));
                fp.multiply_opacity(vis);
                emit_xf(&ctx, &fp, shapes, r.center(), &xf);
            }
            if k >= 1.0 {
                let d = self.drag.take().unwrap();
                self.commit_drop(d, now);
            }
            return;
        }
        if !d.dragging {
            if !down {
                // a click without a drag opens the session (BRD-18)
                let (id, r) = (d.id, d.rect);
                self.drag = None;
                if live {
                    self.open_session(id, r, now);
                }
                return;
            }
            if let Some(q) = ptr
                && (q - d.start).length() > 5.0
            {
                d.dragging = true;
            } else {
                return;
            }
        }
        let q = ptr.unwrap_or(d.start);
        let r = Rect::from_min_size(q - d.grab, d.rect.size());
        // target column and slot by card midpoints
        let mut ph = None;
        if let Some((col, cr)) = cols.iter().find(|(_, cr)| q.x >= cr.left() && q.x <= cr.right()) {
            let ci = COLS.iter().position(|x| x.0 == *col).unwrap();
            let mids: Vec<f32> = placed.iter().filter(|(i, _)| self.cards[*i].col == *col).map(|(_, r)| r.center().y - self.col_scroll[ci]).collect();
            let k = mids.iter().position(|m| *m > q.y).unwrap_or(mids.len());
            ph = Some((*col, k));
            let _ = cr;
        }
        let d = self.drag.as_mut().unwrap();
        d.ph = ph.or(d.ph);
        if ph.is_none() {
            // outside every column: back to its own column
            d.ph = None;
        }
        // lifted card
        if let Some(i) = self.cards.iter().position(|c| c.id == d.id) {
            let c = self.cards[i].clone();
            let xf = Xf { translate: Vec2::ZERO, scale: 1.02, rot_deg: 1.2, shadow: 0.0, opacity: 1.0 };
            let mut shapes = vec![Shape::Rect(Shadow { offset: [0, 18], blur: 40, spread: 0, color: Color32::from_black_alpha(77) }.as_shape(r, 12))];
            shapes.extend(card_shapes(p, &c, r, &CardHover::default(), &[], 0.0, self.dot_step, &self.panes.ms));
            let mut fp = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("lift")));
            fp.multiply_opacity(vis);
            emit_xf(&ctx, &fp, shapes, r.center(), &xf);
        }
        let d = self.drag.as_mut().unwrap();
        d.rect = r;
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        if !down {
            // drop: glide to the placeholder slot
            let id = d.id;
            let to = self.ph_rect_now(cols, placed).unwrap_or(self.card_rects.get(id).copied().unwrap_or(r));
            let d = self.drag.as_mut().unwrap();
            d.drop_t0 = Some(now);
            d.drop_from = r;
            d.drop_to = to;
        }
    }

    /// Where the placeholder is drawn this frame (screen space).
    fn ph_rect_now(&self, cols: &[(Col, Rect)], placed: &[(usize, Rect)]) -> Option<Rect> {
        let d = self.drag.as_ref()?;
        let (col, k) = d.ph?;
        let ci = COLS.iter().position(|x| x.0 == col)?;
        let cr = cols[ci].1;
        let ys: Vec<Rect> = placed.iter().filter(|(i, _)| self.cards[*i].col == col).map(|(_, r)| *r).collect();
        let y = if k < ys.len() { ys[k].top() - d.rect.height() - 8.0 } else { ys.last().map_or(cr.top() + 36.0, |r| r.bottom() + 8.0) };
        // the layout already reserved the slot; use the slot itself
        let y = if k < ys.len() { ys[k].top() - 8.0 - d.rect.height() } else { y };
        Some(Rect::from_min_size(pos2(cr.left() + 6.0, y - self.col_scroll[ci]), vec2(cr.width() - 12.0, d.rect.height())))
    }

    fn commit_drop(&mut self, d: DragCard, now: f64) {
        let Some(i) = self.cards.iter().position(|c| c.id == d.id) else { return };
        let prev = self.cards[i].col;
        let (to, k) = d.ph.unwrap_or((prev, usize::MAX));
        let mut c = self.cards.remove(i);
        c.col = to;
        // insert before the k-th visible card of the target column
        let vis: Vec<usize> = self.cards.iter().enumerate().filter(|(_, x)| x.col == to && self.board_visible(x)).map(|(j, _)| j).collect();
        let at = if k < vis.len() { vis[k] } else { vis.last().map_or(self.cards.len(), |j| j + 1) };
        let q: String = c.q.chars().take(40).collect();
        let id = c.id;
        self.cards.insert(at.min(self.cards.len()), c);
        // the card lands where it was dropped; snap its anim there
        self.anims.remove(id);
        if to == Col::Settled && prev != Col::Settled {
            self.settled_undo = Some((id, prev));
            self.notices.retain(|n| n.undo != Undo::Settled);
            self.notices.push(Notice::new(format!("Settled “{q}”"), None, None, now).undo(Undo::Settled));
        }
    }

    /// The mockup's `#expander`: pane-coloured box (12 px radius, 1 px line, soft shadow) whose
    /// rect moves on the spring (`expand`). It holds a copy of the card at the card's width;
    /// opening, the copy fades out (`fast`); closing, it fades in from 45 %. After the move the
    /// whole box fades (`fast`).
    pub(super) fn paint_expander(&self, ctx: &egui::Context, now: f64) {
        let Some(e) = &self.expand else { return };
        let age = now - e.t0;
        let k = ease(((age / T_EXPAND().max(1e-6)) as f32).clamp(0.0, 1.0));
        let r = Rect::from_min_max(e.from.min + (e.to.min - e.from.min) * k, e.from.max + (e.to.max - e.from.max) * k);
        let op = if age < T_EXPAND() { 1.0 } else { (1.0 - (age - T_EXPAND()) / T_FAST().max(1e-6)) as f32 }.clamp(0.0, 1.0);
        let clone_op = if e.open { 1.0 - (age / T_FAST().max(1e-6)) as f32 } else { ((age - T_EXPAND() * 0.45) / T_FAST().max(1e-6)) as f32 }.clamp(0.0, 1.0);
        let mut p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("expander")));
        p.multiply_opacity(op);
        p.add(Shadow { offset: [0, 20], blur: 60, spread: 0, color: Color32::from_black_alpha(64) }.as_shape(r, 12));
        p.add(RectShape::new(r, 12, PANE(), Stroke::new(1.0, LINE()), StrokeKind::Inside));
        if clone_op > 0.001 {
            let card_r = if e.open { e.from } else { e.to };
            let mut q = p.with_clip_rect(r.shrink(1.0));
            q.multiply_opacity(clone_op);
            let live = self.live_spark();
            let mut shapes = card_shapes(&q, &e.card, Rect::from_min_size(r.min, card_r.size()), &CardHover::default(), &live, 0.0, self.dot_step, &self.panes.ms);
            // the copy has no background or border of its own (`#expander .card`)
            shapes.retain(|s| !matches!(s, Shape::Rect(rs) if rs.rect == Rect::from_min_size(r.min, card_r.size())));
            q.extend(shapes);
        }
    }
}

/// A dashed rounded rect (the empty-state box, the placeholder).
pub(super) fn dashed_rect_shapes(out: &mut Vec<Shape>, r: Rect, col: Color32, rad: f32) {
    let s = Stroke::new(1.0, col);
    let r = r.shrink(0.5);
    let segs = [
        [pos2(r.left() + rad, r.top()), pos2(r.right() - rad, r.top())],
        [pos2(r.left() + rad, r.bottom()), pos2(r.right() - rad, r.bottom())],
        [pos2(r.left(), r.top() + rad), pos2(r.left(), r.bottom() - rad)],
        [pos2(r.right(), r.top() + rad), pos2(r.right(), r.bottom() - rad)],
    ];
    for sg in segs {
        out.extend(Shape::dashed_line(&sg, s, 3.0, 3.0));
    }
    for (c, a0) in [
        (pos2(r.left() + rad, r.top() + rad), std::f32::consts::PI),
        (pos2(r.right() - rad, r.top() + rad), -std::f32::consts::FRAC_PI_2),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), std::f32::consts::FRAC_PI_2),
    ] {
        let pts: Vec<Pos2> = (0..=6).map(|i| c + vec2((a0 + i as f32 / 6.0 * std::f32::consts::FRAC_PI_2).cos(), (a0 + i as f32 / 6.0 * std::f32::consts::FRAC_PI_2).sin()) * rad).collect();
        out.push(Shape::line(pts, s));
    }
}
