//! The session view (SPEC-v2 §6, "open a run"): clicking a card on the Agents board grows a
//! copy of it into the session area, then the panes stagger in. A tab bar switches between
//! three split trees (Overview / Batch / Runs) with a 20 px slide. Also the State and Batch
//! panes and the Ctrl+Y quick look (a floating Chart).

use super::board;
use super::chart::{ARMS, N};
use super::model::MDE;
use super::theme::*;
use super::tree::{dur, Pid, WS_QL};
use super::{icons, App, Hit, ViewKind};
use crate::gfx::anim::{ease, lerp, Tween};
use crate::gfx::paint::{alpha, mix, Align, Painter, Rect};

pub const TABS: [&str; 3] = ["Overview", "Batch", "Runs"];
pub const WBAR: f32 = 38.0;

/// The card's copy in flight between the board and the session area.
pub struct Expander {
    pub card: u32,
    pub start: f64,
    pub closing: bool,
    /// where the copy starts when opening (the card's rect)
    pub from: Rect,
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::new(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.w, b.w, t), lerp(a.h, b.h, t))
}

fn f3(v: f32) -> String {
    format!("{}{:.3}", if v >= 0.0 { "+" } else { "−" }, v.abs())
}

impl App {
    fn card_rect(&self, id: u32) -> Option<Rect> {
        let c = self.board.cards.iter().find(|c| c.id == id && c.deleting.is_none())?;
        let now = self.now;
        Some(Rect::new(c.ax.get(now), c.ay.get(now), c.rect.w, c.ah.get(now)))
    }

    /// Open a run from its card: the copy grows (expand 480), the panes stagger in at 55 %.
    pub fn open_session(&mut self, id: u32) {
        if self.exp.is_some() || self.view == ViewKind::Session {
            return;
        }
        let Some(from) = self.card_rect(id) else { return };
        let now = self.now;
        if let Some(c) = self.board.cards.iter_mut().find(|c| c.id == id) {
            c.unread = false;
        }
        self.sess_card = Some(id);
        self.exp = Some(Expander { card: id, start: now, closing: false, from });
        self.board.hidden = Some(id);
        self.set_view(ViewKind::Session);
        let t0 = now + dur::EXPAND as f64 * 0.55;
        for (i, p) in self.sh.visible_panes().into_iter().enumerate() {
            self.sh.pane_mut(p).stag = Some(t0 + i as f64 * dur::STAG);
        }
    }

    /// Back to the board: the session rect shrinks into the card's current rect.
    pub fn close_session(&mut self) {
        if self.view != ViewKind::Session || self.exp.is_some() {
            return;
        }
        self.sh.unzoom_now();
        self.set_view(ViewKind::Agents);
        if let Some(id) = self.sess_card {
            if self.card_rect(id).is_some() {
                self.exp = Some(Expander { card: id, start: self.now, closing: true, from: self.view_area });
                self.board.hidden = Some(id);
            }
        }
    }

    pub fn go_tab(&mut self, i: usize) {
        if self.view != ViewKind::Session || i == self.wcur || i >= TABS.len() {
            return;
        }
        self.wprev = self.wcur;
        self.wcur = i;
        self.wtab = Tween { from: 0.0, to: 1.0, start: self.now, dur: dur::TAB, linear: true };
        self.sh.switch_ctx(i as u8 + 1);
    }

    pub fn toggle_ql(&mut self) {
        self.ql_open = !self.ql_open;
        self.ql.set(if self.ql_open { 1.0 } else { 0.0 }, self.now, dur::FLOAT);
    }

    /// State pane buttons: answer the "Batch cap reached" ask.
    pub fn answer_ask(&mut self, yes: bool) {
        if !self.world.ask {
            return;
        }
        self.world.ask = false;
        if let Some(c) = self.board.cards.iter_mut().find(|c| c.id == 1) {
            c.state = if yes { "b04 queued · carry2x ahead".into() } else { "Stopped after b03".into() };
        }
        self.notice(format!("{} · loop.escalation.answer", if yes { "Continue" } else { "Stop here" }), false, 2.6);
    }

    pub fn update_session(&mut self, now: f64) {
        if let Some(e) = &self.exp {
            let t = (now - e.start) as f32;
            if t >= dur::EXPAND {
                self.board.hidden = None;
            }
            if t >= dur::EXPAND + dur::FAST {
                self.exp = None;
            }
        }
        if let Some(id) = self.pending_open {
            if self.view == ViewKind::Agents && self.board.cards.iter().any(|c| c.id == id && c.placed) {
                self.pending_open = None;
                self.open_session(id);
            } else if self.view != ViewKind::Agents {
                self.pending_open = None;
            }
        }
    }

    // ---------------- drawing ----------------

    pub fn draw_session(&mut self, p: &mut Painter, area: Rect) {
        let now = self.now;
        // tab bar: back, then the three tabs
        let bar = Rect::new(area.x, area.y, area.w, WBAR);
        let cy = bar.cy() - 2.0;
        let back = Rect::new(bar.x + 2.0, cy - 14.0, 28.0, 28.0);
        if self.hover == Some(Hit::WBack) {
            p.rect(back, 8.0, H8());
        }
        icons::chev_side(p, back.cx(), back.cy(), 16.0, true, if self.hover == Some(Hit::WBack) { FG() } else { MUTE() });
        self.hits.push((back, Hit::WBack));
        let mut x = back.r() + 4.0;
        for (i, name) in TABS.iter().enumerate() {
            let lw = p.measure(name, &T13M)[0];
            let r = Rect::new(x, cy - 14.0, 11.0 + 14.0 + 7.0 + lw + 11.0, 28.0);
            let on = i == self.wcur;
            let hov = self.hover == Some(Hit::WTab(i));
            if on {
                p.rect(r, 8.0, H11());
            } else if hov {
                p.rect(r, 8.0, H8());
            }
            let c = if on || hov { FG() } else { MUTE() };
            let (ix, iy) = (r.x + 11.0, r.cy() - 7.0);
            match i {
                0 => icons::pulse(p, ix, iy, 14.0, c),
                1 => icons::grid(p, ix, iy, 14.0, c),
                _ => icons::list(p, ix, iy, 14.0, c),
            }
            p.text_mid(r.x + 32.0, r.cy(), name, &T13M, c, Align::Left);
            self.hits.push((r, Hit::WTab(i)));
            x = r.r() + 4.0;
        }
        // stage: the old tab slides 20 px out and fades, the new one slides in (tab 140)
        let stage = Rect::new(area.x, area.y + WBAR, area.w, area.h - WBAR);
        let div0 = self.sh.dividers.len();
        let tt = self.wtab.get(now).clamp(0.0, 1.0);
        let switching = self.wtab.active(now) && self.wprev != self.wcur;
        let d = if self.wcur > self.wprev { 1.0 } else { -1.0 };
        if switching {
            let h0 = self.hits.len();
            p.save();
            p.opacity *= 1.0 - tt;
            p.origin[0] -= 20.0 * d * ease(tt);
            self.draw_tab(p, self.wprev, stage, false);
            p.restore();
            self.hits.truncate(h0);
            self.sh.dividers.truncate(div0);
        }
        p.save();
        if switching {
            p.opacity *= tt;
            p.origin[0] += 20.0 * d * (1.0 - ease(tt));
        }
        self.draw_tab(p, self.wcur, stage, true);
        p.restore();
        self.draw_divider_handles(p, div0);
        if let Some(z) = self.sh.zoom {
            if self.sh.sections[self.sh.pane(z).sec].ws == self.wcur as u8 + 1 {
                let zt = self.sh.zoom_t.get(now);
                self.draw_zoomed(p, z, zt);
            }
        }
    }

    fn draw_tab(&mut self, p: &mut Painter, i: usize, stage: Rect, live: bool) {
        let si = self.sh.ws_section(i as u8 + 1);
        self.sh.sections[si].area = stage;
        let zf = self.sh.zoom_fade.get(self.now);
        let z = self.sh.zoom;
        self.draw_section_body(p, si, z, zf, live);
    }

    /// The breadcrumb next to the view switcher: "› loop".
    pub fn draw_crumb(&mut self, p: &mut Painter, x: f32, cy: f32) {
        if self.view != ViewKind::Session || self.narrow {
            return;
        }
        let Some(c) = self.sess_card.and_then(|id| self.board.cards.iter().find(|c| c.id == id)) else { return };
        let name = c.loop_name;
        let t = if self.view_fade.active(self.now) { ((self.now - self.view_fade.start) / dur::FAST as f64).clamp(0.0, 1.0) as f32 } else { 1.0 };
        p.save();
        p.opacity *= t;
        let x = x - 6.0 * (1.0 - ease(t));
        icons::chev_side(p, x + 6.0, cy, 12.0, false, MUTE());
        p.text_mid(x + 16.0, cy, name, &T13M, FG(), Align::Left);
        p.restore();
    }

    /// The card's copy: grows from the card to the session area (or back), contents fading.
    pub fn draw_expander(&mut self, p: &mut Painter) {
        let Some(e) = &self.exp else { return };
        let now = self.now;
        let (id, closing, from, start) = (e.card, e.closing, e.from, e.start);
        let Some(card_r) = self.card_rect(id) else { return };
        let t = (now - start) as f32;
        let k = ease((t / dur::EXPAND).clamp(0.0, 1.0));
        let (a, b) = if closing { (from, card_r) } else { (from, self.view_area) };
        let r = lerp_rect(a, b, k);
        let op = if t > dur::EXPAND { 1.0 - (t - dur::EXPAND) / dur::FAST } else { 1.0 };
        let clone_op = if closing { ((t - 0.45 * dur::EXPAND) / dur::FAST).clamp(0.0, 1.0) } else { 1.0 - (t / dur::FAST).clamp(0.0, 1.0) };
        if op <= 0.0 {
            return;
        }
        p.save();
        p.layer(2);
        p.opacity *= op;
        p.shadow(r, 12.0, 20.0, 60.0, [0.0, 0.0, 0.0, 0.25]);
        p.rect_border(r, 12.0, PANE(), 1.0, LINE());
        if clone_op > 0.0 {
            if let Some(c) = self.board.cards.iter().find(|c| c.id == id) {
                let c = c.clone();
                let h = board::height_of(p, &c, card_r.w);
                p.save();
                p.clip_to(r);
                p.opacity *= clone_op;
                board::draw_card(p, &c, Rect::new(r.x, r.y, card_r.w, h), None, self.dot_step, now, None);
                p.restore();
            }
        }
        p.restore();
    }

    pub fn ql_pane(&self) -> Pid {
        self.sh.first_pane(self.sh.sections[self.sh.ws_section(WS_QL)].root)
    }

    /// Quick look: a floating Chart over the middle of the window (inset 10 % / 12 %),
    /// scaling from 0.96 and fading (float 130).
    pub fn draw_ql(&mut self, p: &mut Painter) {
        let now = self.now;
        let v = self.ql.get(now).clamp(0.0, 1.0);
        if v <= 0.002 {
            return;
        }
        let [w, h] = self.size;
        let r = Rect::new(w * 0.12, h * 0.10, w * 0.76, h * 0.80);
        let id = self.ql_pane();
        self.sh.pane_mut(id).rect = r;
        self.sh.pane_mut(id).focus_f.snap(1.0);
        p.save();
        p.layer(2);
        if self.ql.active(now) {
            // text can't be scaled in place: draw into a sprite, scale that
            let s = lerp(0.96, 1.0, ease(v));
            let sr = Rect::new(r.cx() - r.w * s * 0.5, r.cy() - r.h * s * 0.5, r.w * s, r.h * s);
            p.shadow(sr, 12.0, 20.0, 60.0, [0.0, 0.0, 0.0, 0.35 * v]);
            let m = 4.0;
            let h0 = self.hits.len();
            let sp = p.begin_sprite(r.w + 2.0 * m, r.h + 2.0 * m);
            self.draw_pane(p, id, Rect::new(m, m, r.w, r.h), false);
            p.end_sprite();
            self.hits.truncate(h0);
            p.draw_sprite_blur(sp, r.cx(), r.cy(), 0.0, s, v, 0.0);
        } else {
            p.shadow(r, 12.0, 20.0, 60.0, [0.0, 0.0, 0.0, 0.35]);
            self.hits.push((r, Hit::QlBox));
            let h0 = self.hits.len();
            self.draw_pane(p, id, r, true);
            // no split/close tools on the floating pane
            let mut k = h0;
            while k < self.hits.len() {
                if matches!(self.hits[k].1, Hit::Tool(..)) {
                    self.hits.remove(k);
                } else {
                    k += 1;
                }
            }
        }
        p.restore();
    }

    /// State pane: the headline ("carry2x is ahead of control by +0.0xx"), a muted sub-line,
    /// and the "Batch cap reached. Continue?" box while the run waits on Owen.
    pub fn draw_state(&mut self, p: &mut Painter, body: Rect) {
        let s2 = self.world.stats(1);
        let c = body.pad(16.0, 6.0, 16.0, 14.0);
        let need = self.world.ask;
        let need_w = if need { 300.0f32.min(c.w * 0.4) } else { 0.0 };
        let text_w = (c.w - if need { need_w + 18.0 } else { 0.0 }).clamp(40.0, 440.0);
        let num = f3(s2.m);
        let a = "carry2x is ahead of control by ";
        let full = p.measure(a, &T19M)[0] + p.measure(&num, &T19M)[0] + p.measure(".", &T19M)[0];
        let one = full <= text_w;
        let hl_h = if one { 25.0 } else { 50.0 };
        let len = self.world.len[2];
        let sub = if len < N {
            let left = ((N - len) as f32 / 5000.0 * 0.7).round();
            format!("carry4x is {}% done, about {} min left.", (len as f32 / N as f32 * 100.0).round(), left)
        } else {
            "All arms finished. The verdict is ready to review.".to_string()
        };
        let sub_h = p.measure_box(text_w, 2, &sub, &T13)[1];
        let y0 = c.cy() - (hl_h + 5.0 + sub_h) * 0.5;
        // no rich-text spans: each coloured piece is placed by hand
        let (mut x, y1) = if one {
            (c.x + p.text(c.x, y0, a, &T19M, FG(), Align::Left)[0], y0)
        } else {
            p.text_box(c.x, y0, text_w, 1, "carry2x is ahead of control", &T19M, FG());
            (c.x + p.text(c.x, y0 + 25.0, "by ", &T19M, FG(), Align::Left)[0], y0 + 25.0)
        };
        x += p.text(x, y1, &num, &T19M, OK(), Align::Left)[0];
        p.text(x, y1, ".", &T19M, FG(), Align::Left);
        p.text_box(c.x, y0 + hl_h + 5.0, text_w, 2, &sub, &T13, MUTE());
        if need {
            let r = Rect::new(c.r() - need_w, c.cy() - 36.5, need_w, 73.0);
            p.rect_border(r, 12.0, [0.0; 4], 1.0, mix(LINE(), WAIT(), 0.45));
            icons::msg(p, r.x + 12.0, r.y + 12.0, 14.0, WAIT());
            p.text_box(r.x + 34.0, r.y + 10.0, (r.w - 46.0).max(8.0), 1, "Batch cap reached. Continue?", &T13M, FG());
            let by = r.y + 10.0 + 18.0 + 9.0;
            let cw = p.measure("Continue", &T12M)[0] + 22.0;
            let cb = Rect::new(r.x + 12.0, by, cw, 26.0);
            let ch = self.hover == Some(Hit::StateAnswer(true));
            p.rect(cb, 7.0, if ch { mix(WAIT(), FG(), 0.15) } else { WAIT() });
            p.text_mid(cb.cx(), cb.cy(), "Continue", &T12M, BG(), Align::Center);
            let sw = p.measure("Stop here", &T12M)[0] + 22.0;
            let sb = Rect::new(cb.r() + 6.0, by, sw, 26.0);
            let sh = self.hover == Some(Hit::StateAnswer(false));
            p.rect_border(sb, 7.0, if sh { H8() } else { [0.0; 4] }, 1.0, LINE());
            p.text_mid(sb.cx(), sb.cy(), "Stop here", &T12M, FG(), Align::Center);
            self.hits.push((cb, Hit::StateAnswer(true)));
            self.hits.push((sb, Hit::StateAnswer(false)));
        }
    }

    /// Batch pane: per arm, a track from -0.04 to +0.08 with zero line, dashed MDE line,
    /// CI bar, seed dots, mean tick and a verdict.
    pub fn draw_batch(&mut self, p: &mut Painter, body: Rect) {
        let (lo, hi) = (-0.04f32, 0.08f32);
        let c = body.pad(16.0, 8.0, 16.0, 12.0);
        let (name_w, verdict_w, gap) = (72.0, 96.0, 14.0);
        let tx = c.x + name_w + gap;
        let tw = (c.w - name_w - verdict_w - 2.0 * gap).max(20.0);
        let xm = |v: f32| tx + (v - lo) / (hi - lo) * tw;
        let cap = "Difference from control, each dot one seed. Dashed line: smallest gain worth having.";
        let cap_h = p.measure_box(tw, 3, cap, &T11)[1];
        let total = 14.0 + 16.0 + 30.0 + 16.0 + 30.0 + 16.0 + cap_h;
        let mut y = c.y + ((c.h - total) * 0.5).max(0.0);
        let ticks = [-0.04f32, 0.0, 0.04, 0.08];
        for (j, v) in ticks.iter().enumerate() {
            let s = format!("{}{:.2}", if *v > 0.0 { "+" } else { "" }, v);
            let al = match j {
                0 => Align::Left,
                3 => Align::Right,
                _ => Align::Center,
            };
            p.text(xm(*v), y, &s, &M11, MUTE(), al);
        }
        y += 14.0 + 16.0;
        for a in 1..3 {
            let st = self.world.stats(a);
            let cy = y + 15.0;
            p.text_mid(c.x, cy, ARMS[a], &T13M, FG(), Align::Left);
            p.rect(Rect::new(xm(0.0), y, 1.0, 30.0), 0.0, LINE());
            let mut yy = y;
            while yy < y + 30.0 {
                p.rect(Rect::new(xm(MDE), yy, 1.0, 3.0f32.min(y + 30.0 - yy)), 0.0, C2());
                yy += 6.0;
            }
            p.rect(Rect::new(xm(st.lo), cy - 3.0, (xm(st.hi) - xm(st.lo)).max(1.0), 6.0), 3.0, alpha(FG(), 0.16));
            for d in st.d {
                p.circle(xm(d), cy, 3.5, alpha(C2(), 0.85));
            }
            p.rect(Rect::new(xm(st.m) - 1.5, cy - 8.0, 3.0, 16.0), 2.0, FG());
            let col = match st.tone {
                0 => OK(),
                1 => RUN(),
                _ => MUTE(),
            };
            p.text_mid(c.r(), cy, st.verdict, &T12M, col, Align::Right);
            y += 30.0 + 16.0;
        }
        p.text_box(tx, y, tw, 3, cap, &T11, MUTE());
    }
}
