//! The session view (SPEC-v2 §6, "open a run"): clicking a card on the Agents board grows a
//! copy of it into the session area, then the panes stagger in. A tab bar switches between
//! three split trees (Overview / Batch / Runs) with a 20 px slide. Also the State and Batch
//! panes and the Ctrl+Y quick look (a floating Chart).

use super::board;
use super::chart::{ARMS, N, SEEDS};
use super::panes::{A_NEED, M13, T15M, UI};
use super::model::MDE;
use super::theme::*;
use super::tree::{dur, Kind, Pid, CLS_L, CLS_S, WS_QL};
use super::{icons, App, Hit, ViewKind};
use crate::gfx::anim::{ease, lerp, Tween};
use crate::gfx::paint::{alpha, mix, Align, Painter, Rect, Rgba};
use crate::gfx::text::TStyle;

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
        if self.ql_open {
            // PANES.md §3: the focused run pane if there is one, else Chart
            let f = self.sh.try_pane(self.sh.focus).filter(|p| p.kind.is_run() && p.closing.is_none()).map(|p| (p.id, p.kind));
            let id = self.ql_pane();
            self.sh.ql_src = f.map(|x| x.0);
            let kind = f.map(|x| x.1).unwrap_or(Kind::Chart);
            let p = self.sh.pane_mut(id);
            if p.kind != kind {
                p.kind = kind;
                p.class_set = false;
            }
        }
    }

    /// State pane buttons: answer the "Batch cap reached" ask.
    pub fn answer_ask(&mut self, yes: bool) {
        if !self.world.ask {
            return;
        }
        self.world.ask = false;
        self.sh.answered = Some((yes, self.rnow));
        for p in self.sh.panes.iter_mut() {
            p.pop = false;
        }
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
        self.panes_frame();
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
        if self.view == ViewKind::Session {
            self.draw_overlays(p);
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
        self.panes_frame();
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


    // ---------------- State (STA, PANES.md §4) ----------------

    /// State pane. M: the headline ("carry2x is ahead of control by +0.0xx."), a muted
    /// sub-line, and the "Batch cap reached. Continue?" box while the run waits on Owen.
    /// S: a 15 px headline and a "Needs you" chip that opens the ask as a popover.
    /// L: M plus a timeline of the loop's last events, and the ask's full explanation.
    pub fn draw_state(&mut self, p: &mut Painter, id: Pid, body: Rect, cls: u8) {
        let s2 = self.world.stats(1);
        let num = f3(s2.m);
        let need = self.world.ask;
        let len = self.world.len[2];
        let sub = if len < N {
            let left = ((N - len) as f32 / 5000.0 * 0.7).round();
            format!("carry4x is {}% done, about {} min left.", (len as f32 / N as f32 * 100.0).round(), left)
        } else {
            "All arms finished. The verdict is ready to review.".to_string()
        };
        if cls == CLS_S {
            let c = body.pad(14.0, 6.0, 14.0, 10.0);
            let chip_w = if need { p.measure("Needs you", &T12M)[0] + 26.0 } else { 0.0 };
            let tw = (c.w - if need { chip_w + 12.0 } else { 0.0 }).max(40.0);
            let h = headline(p, c.x, c.cy() - 10.0, tw, &num, &T15M, true);
            let _ = h;
            if need {
                let chip = Rect::new(c.r() - chip_w, c.cy() - 12.0, chip_w, 24.0);
                let hit = Hit::Ui(UI, A_NEED, id as u16);
                let hov = self.hover == Some(hit);
                p.rect(chip, 12.0, alpha(WAIT(), if hov { 0.28 } else { 0.18 }));
                p.circle(chip.x + 11.0, chip.cy(), 3.0, WAIT());
                p.text_mid(chip.x + 19.0, chip.cy(), "Needs you", &T12M, FG(), Align::Left);
                self.hits.push((chip, hit));
                if self.sh.pane(id).pop {
                    let o = p.origin;
                    self.sh.pop_req = Some((id, chip.translate(o[0], o[1])));
                }
            }
            return;
        }
        let big = cls == CLS_L;
        let c = body.pad(16.0, 6.0, 16.0, 14.0);
        // M in a narrow pane: the ask box goes under the text instead of beside it
        let stack = need && !big && c.w < 560.0;
        let need_w = if !need { 0.0 } else if stack { c.w.min(320.0) } else { (if big { 380.0f32 } else { 300.0 }).min(c.w * 0.4) };
        let text_w = (c.w - if need && !stack { need_w + 18.0 } else { 0.0 }).clamp(40.0, if big { 620.0 } else { 440.0 });
        let sub_h = p.measure_box(text_w, 2, &sub, &T13)[1];
        let one = p.measure(&format!("carry2x is ahead of control by {}.", num), &T19M)[0] <= text_w;
        let hl_h = if one { 25.0 } else { 50.0 };
        let events = if big { self.state_events() } else { Vec::new() };
        let tl_h = if big { 22.0 + events.len() as f32 * 30.0 } else { 0.0 };
        let block = hl_h + 5.0 + sub_h + tl_h;
        let stack_h = if stack { 14.0 + 73.0 } else { 0.0 };
        let y0 = if big { c.y + ((c.h - block) * 0.5).max(10.0).min(40.0) } else { (c.cy() - (block + stack_h) * 0.5).max(c.y) };
        headline(p, c.x, y0, text_w, &num, &T19M, false);
        p.text_box(c.x, y0 + hl_h + 5.0, text_w, 2, &sub, &T13, MUTE());
        if big {
            // timeline of the loop's last events
            let mut y = y0 + hl_h + 5.0 + sub_h + 22.0;
            let x = c.x + 6.0;
            p.text(c.x, y - 2.0, "LOOP EVENTS", &T11M, MUTE(), Align::Left);
            y += 18.0;
            let n = events.len();
            for (i, (what, when, col)) in events.iter().enumerate() {
                let cy = y + 9.0;
                if i + 1 < n {
                    p.rect(Rect::new(x - 0.5, cy, 1.0, 30.0), 0.0, LINE());
                }
                p.circle(x, cy, 4.0, *col);
                p.text_mid(x + 16.0, cy, what, &T13, FG(), Align::Left);
                p.text_mid(c.x + text_w, cy, when, &M12, MUTE(), Align::Right);
                y += 30.0;
            }
        }
        if need {
            let expl = if big {
                let st4 = self.world.stats(2);
                format!(
                    "b03 has used its batch cap: 2 arms × 5 seeds. carry2x leads control by {} (95% CI {} to {}). carry4x is {} so far. Continue starts b04 with 5 more seeds per arm on cthulhu. Stop here keeps today's verdict and frees the GPU.",
                    f3(s2.m),
                    f3(s2.lo),
                    f3(s2.hi),
                    f3(st4.m)
                )
            } else {
                String::new()
            };
            let ew = need_w - 24.0;
            let eh = if big { p.measure_box(ew, 8, &expl, &T13)[1] + 10.0 } else { 0.0 };
            let bh = 73.0 + eh;
            let r = if stack {
                Rect::new(c.x, y0 + block + 14.0, need_w, bh)
            } else {
                Rect::new(c.r() - need_w, if big { y0.max(c.y) } else { c.cy() - bh * 0.5 }, need_w, bh)
            };
            self.ask_box(p, r, if big { Some(&expl) } else { None });
        }
    }

    /// The "Batch cap reached. Continue?" box with Continue / Stop here (STA-03/04).
    fn ask_box(&mut self, p: &mut Painter, r: Rect, expl: Option<&str>) {
        p.rect_border(r, 12.0, [0.0; 4], 1.0, mix(LINE(), WAIT(), 0.45));
        icons::msg(p, r.x + 12.0, r.y + 12.0, 14.0, WAIT());
        p.text_box(r.x + 34.0, r.y + 10.0, (r.w - 46.0).max(8.0), 1, "Batch cap reached. Continue?", &T13M, FG());
        let mut by = r.y + 10.0 + 18.0 + 9.0;
        if let Some(e) = expl {
            let h = p.text_box(r.x + 12.0, by, r.w - 24.0, 8, e, &T13, MUTE())[1];
            by += h + 10.0;
        }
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

    /// S: the ask as a small popover under the "Needs you" chip.
    pub fn draw_need_pop(&mut self, p: &mut Painter) {
        let Some((_, chip)) = self.sh.pop_req else { return };
        if !self.world.ask {
            return;
        }
        let va = self.view_area;
        let w = 280.0;
        let x = (chip.r() - w).clamp(va.x + 4.0, va.r() - w - 4.0);
        let mut y = chip.b() + 6.0;
        if y + 73.0 > va.b() {
            y = chip.y - 6.0 - 73.0;
        }
        let r = Rect::new(x, y, w, 73.0);
        p.save();
        p.layer(2);
        p.origin = [0.0, 0.0];
        p.clip = None;
        p.shadow(r, 12.0, 8.0, 24.0, [0.0, 0.0, 0.0, 0.25]);
        p.rect(r, 12.0, PANE());
        self.hits.push((r, Hit::QlBox));
        self.ask_box(p, r, None);
        p.restore();
    }

    /// The loop's last events for the L timeline (mock times; Owen's answer when given).
    fn state_events(&self) -> Vec<(String, String, Rgba)> {
        let mut v = vec![
            ("b03 started · 2 arms × 5 seeds".to_string(), "09:12".to_string(), MUTE()),
            ("carry2x crossed the smallest gain worth having".to_string(), "10:47".to_string(), OK()),
            (format!("carry4x at {}%", (self.world.len[2] as f32 / N as f32 * 100.0).round()), "now".to_string(), RUN()),
        ];
        if self.world.ask {
            v.insert(2, ("Batch cap reached · asked Owen".to_string(), "11:58".to_string(), WAIT()));
        } else {
            let yes = self.sh.answered.map(|a| a.0).unwrap_or(true);
            v.insert(2, (format!("Owen answered: {}", if yes { "Continue" } else { "Stop here" }), "just now".to_string(), WAIT()));
        }
        v
    }

    // ---------------- Batch (BAT, PANES.md §4) ----------------

    /// Batch pane. S: one line per arm (name, mean Δ, verdict chip). M: the rows share the
    /// body height (track 30..56 px, dots 7..12 px), a data-driven axis with faint grid lines
    /// through every row, verdict chips with their numbers, and the caption at the bottom.
    /// L: M plus dot tooltips, a seed table and progress / ETA for a running arm.
    pub fn draw_batch(&mut self, p: &mut Painter, id: Pid, body: Rect, cls: u8) {
        let now = self.now;
        let stats = [self.world.stats(1), self.world.stats(2)];
        // seed dots glide when values change (BAT-05, split 160)
        {
            let pn = self.sh.pane_mut(id);
            if pn.dots.len() != 2 * SEEDS {
                pn.dots = stats.iter().flat_map(|s| s.d.iter().map(|&d| Tween::new(d))).collect();
            } else {
                for (k, s) in stats.iter().enumerate() {
                    for (i, &d) in s.d.iter().enumerate() {
                        pn.dots[k * SEEDS + i].set(d, now, dur::SPLIT);
                    }
                }
            }
        }
        let dots: Vec<f32> = self.sh.pane(id).dots.iter().map(|t| t.get(now)).collect();
        let tone = |t: u8| match t {
            0 => OK(),
            1 => RUN(),
            _ => MUTE(),
        };
        if cls == CLS_S {
            let c = body.pad(14.0, 6.0, 14.0, 8.0);
            let rh = 30.0f32.min(c.h / 2.0);
            let y0 = c.cy() - rh;
            for (k, st) in stats.iter().enumerate() {
                let cy = y0 + rh * (k as f32 + 0.5);
                p.text_mid(c.x, cy, ARMS[k + 1], &T13M, FG(), Align::Left);
                let cw = chip(p, c.r(), cy, st.verdict, tone(st.tone), false);
                p.text_mid(c.r() - cw - 12.0, cy, &f3(st.m), &M12, FG(), Align::Right);
            }
            return;
        }
        let big = cls == CLS_L;
        // axis range from the data, in 0.02 steps, always including 0 and the MDE
        let (mut lo, mut hi) = (0.0f32, MDE);
        for st in &stats {
            lo = lo.min(st.lo).min(st.d.iter().cloned().fold(f32::MAX, f32::min));
            hi = hi.max(st.hi).max(st.d.iter().cloned().fold(f32::MIN, f32::max));
        }
        let lo = ((lo - 0.004) / 0.02).floor() * 0.02;
        let hi = ((hi + 0.004) / 0.02).ceil() * 0.02;
        let span = (hi - lo).max(0.02);
        let c = body.pad(16.0, 10.0, 16.0, 12.0);
        let nums: Vec<String> = stats.iter().map(|s| format!("{}  [{}, {}]", f3(s.m), f3(s.lo), f3(s.hi))).collect();
        let nw = nums.iter().map(|s| p.measure(s, &M11)[0]).fold(0.0, f32::max);
        let (name_w, gap) = (72.0, 14.0);
        let verdict_w = nw.max(96.0) + if big { 8.0 } else { 0.0 };
        let tx = c.x + name_w + gap;
        let tw = (c.w - name_w - verdict_w - 2.0 * gap).max(20.0);
        let xm = |v: f32| tx + (v - lo) / (hi - lo) * tw;
        // tick step: at most 6 labels and at least 46 px per label, so they never collide
        let max_n = (tw / 46.0).floor().clamp(2.0, 6.0);
        let tick = [0.02f32, 0.04, 0.08, 0.16, 0.32].into_iter().find(|t| span / t <= max_n).unwrap_or(0.32);
        let cap = "Difference from control, each dot one seed. Dashed line: smallest gain worth having.";
        let cap_h = p.measure_box(tw, 3, cap, &T11)[1];
        let table_h = if big { 24.0 + SEEDS as f32 * 24.0 + 18.0 } else { 0.0 };
        let axis_y = c.y;
        let rows_top = axis_y + 14.0 + 10.0;
        let rows_bot = c.b() - cap_h - 12.0 - table_h;
        // L caps each arm's row; the spare height goes to the seed table rows (24..34 px)
        let avail = rows_bot - rows_top;
        let slot = (avail / 2.0).max(46.0).min(140.0);
        let trh = if big { (24.0 + (avail - 2.0 * slot) / (SEEDS as f32 + 1.0)).clamp(24.0, 36.0) } else { 24.0 };
        let need = if big { 62.0 } else { 44.0 };
        let track_h = (slot - 16.0).clamp(30.0, 56.0).max(30.0);
        let row_h = track_h.max(need);
        let dot_d = lerp(7.0, 12.0, ((track_h - 30.0) / 26.0).clamp(0.0, 1.0));
        // axis labels at the top, faint grid lines down through every row
        let mut ticks = Vec::new();
        let mut v = (lo / tick).ceil() * tick;
        while v <= hi + 1e-5 {
            ticks.push(v);
            v += tick;
        }
        let grid_bot = rows_top + slot * 2.0;
        for (j, v) in ticks.iter().enumerate() {
            let s = if v.abs() < 1e-6 { "0.00".to_string() } else { format!("{}{:.2}", if *v > 0.0 { "+" } else { "-" }, v.abs()) };
            let al = if j == 0 { Align::Left } else if j + 1 == ticks.len() { Align::Right } else { Align::Center };
            p.text(xm(*v), axis_y, &s, &M11, MUTE(), al);
            if v.abs() > 1e-6 {
                p.rect(Rect::new(xm(*v).round(), rows_top, 1.0, grid_bot - rows_top), 0.0, alpha(LINE(), 0.45));
            }
        }
        for (k, st) in stats.iter().enumerate() {
            let sy = rows_top + slot * k as f32;
            let cy = sy + slot * 0.5;
            let ty = cy - track_h * 0.5;
            p.text_mid(c.x, cy, ARMS[k + 1], &T13M, FG(), Align::Left);
            // zero line, dashed MDE line, CI bar, seed dots, mean tick
            p.rect(Rect::new(xm(0.0).round(), ty, 1.0, track_h), 0.0, LINE());
            super::panes::vdash(p, xm(MDE).round(), ty, ty + track_h, C2());
            p.rect(Rect::new(xm(st.lo), cy - 3.0, (xm(st.hi) - xm(st.lo)).max(1.0), 6.0), 3.0, alpha(FG(), 0.16));
            for i in 0..SEEDS {
                let d = dots[k * SEEDS + i];
                let x = xm(d);
                p.circle(x, cy, dot_d * 0.5, alpha(C2(), 0.85));
                if big {
                    self.tip(Rect::new(x - dot_d, cy - dot_d, dot_d * 2.0, dot_d * 2.0), format!("seed {} · {}", i + 1, f3(st.d[i])));
                }
            }
            let mh = 16.0 * track_h / 30.0;
            p.rect(Rect::new(xm(st.m) - 1.5, cy - mh * 0.5, 3.0, mh), 2.0, FG());
            // verdict chip, numbers under it, and (L) progress and ETA while running
            let vy = cy - row_h * 0.5 + if big { 4.0 } else { 6.0 };
            chip(p, c.r(), vy + 11.0, st.verdict, tone(st.tone), true);
            p.text(c.r(), vy + 26.0, &nums[k], &M11, MUTE(), Align::Right);
            if big && st.tone == 1 {
                let len = self.world.len[k + 1];
                let f = len as f32 / N as f32;
                let eta = format!("{:.0} min left", ((N - len) as f32 / 5000.0 * 0.7).round());
                let ew = p.measure(&eta, &T11)[0];
                let by = vy + 46.0;
                let bw = (verdict_w - ew - 10.0).max(30.0);
                p.rect(Rect::new(c.r() - verdict_w, by - 1.5, bw, 3.0), 1.5, H8());
                p.rect(Rect::new(c.r() - verdict_w, by - 1.5, bw * f, 3.0), 1.5, RUN());
                p.text_mid(c.r(), by, &eta, &T11, MUTE(), Align::Right);
            }
        }
        let mut y = grid_bot + 8.0;
        if big {
            y = self.batch_seed_table(p, c.x, y + 6.0, c.w, trh, &stats);
        }
        // caption sits right under the rows (or the L table), so a tall pane has no hole in the middle
        let cap_y = (y + 14.0).min(c.b() - cap_h);
        p.text_box(tx, cap_y, tw, 3, cap, &T11, MUTE());
    }

    /// L: seed, control score, then each arm's score and Δ; best and worst Δ tinted.
    fn batch_seed_table(&mut self, p: &mut Painter, x: f32, y: f32, w: f32, rh: f32, stats: &[super::model::Stats; 2]) -> f32 {
        let heads = ["Seed", "control", "carry2x", "Δ", "carry4x", "Δ"];
        let cw = (w / 6.0).min(170.0);
        let tx = |j: usize| x + cw * (j as f32 + 1.0) - 8.0;
        p.hline(x, x + cw * 6.0, y, LINE());
        for (j, h) in heads.iter().enumerate() {
            if j == 0 {
                p.text_mid(x, y + 12.0, h, &T11M, MUTE(), Align::Left);
            } else {
                p.text_mid(tx(j), y + 12.0, h, &T11M, MUTE(), Align::Right);
            }
        }
        let mut yy = y + 24.0;
        for s in 0..SEEDS {
            let cy = yy + rh * 0.5;
            p.text_mid(x, cy, &format!("{}", s + 1), &M12, MUTE(), Align::Left);
            let ctrl = self.world.series.score(0, s, self.world.len[0]);
            p.text_mid(tx(1), cy, &format!("{:.3}", ctrl), &M12, FG(), Align::Right);
            for (k, st) in stats.iter().enumerate() {
                let a = k + 1;
                let v = self.world.series.score(a, s, self.world.len[a]);
                p.text_mid(tx(2 + 2 * k), cy, &format!("{:.3}", v), &M12, FG(), Align::Right);
                let d = st.d[s];
                let best = st.d.iter().all(|&o| d >= o);
                let worst = st.d.iter().all(|&o| d <= o);
                let cell = Rect::new(tx(3 + 2 * k) - cw + 16.0, cy - 10.0, cw - 8.0, 20.0);
                if best {
                    p.rect(cell, 5.0, alpha(OK(), 0.16));
                } else if worst {
                    p.rect(cell, 5.0, alpha(BAD(), 0.14));
                }
                p.text_mid(tx(3 + 2 * k), cy, &f3(d), &M12, if best { OK() } else if worst { BAD() } else { FG() }, Align::Right);
            }
            yy += rh;
        }
        yy
    }
}

/// "carry2x is ahead of control by +0.0xx." with the number in mono `ok` (STA-01). Wraps
/// onto two lines when it doesn't fit. Returns the height used.
fn headline(p: &mut Painter, x: f32, y: f32, w: f32, num: &str, st: &TStyle, small: bool) -> f32 {
    let mono = if small { &M13 } else { &super::panes::M20 };
    let tail = p.measure(num, mono)[0] + p.measure(".", st)[0];
    let lh = st.line_h;
    let dy = (st.size - mono.size) * 0.55;
    // one line if it fits; otherwise break at a word, never cut a word (STA-01 at S and M)
    let opts: [(&str, &str); 4] = [
        ("", "carry2x is ahead of control by "),
        ("carry2x is ahead of control", "by "),
        ("carry2x is ahead of", "control by "),
        ("carry2x leads", "by "),
    ];
    let pick = opts
        .iter()
        .position(|(l1, l2)| p.measure(l1, st)[0] <= w && p.measure(l2, st)[0] + tail <= w)
        .unwrap_or(3);
    let (l1, l2) = opts[pick];
    let mut y1 = y;
    if !l1.is_empty() {
        p.text(x, y, l1, st, FG(), Align::Left);
        y1 += lh;
    }
    let mut cx = x + p.text(x, y1, l2, st, FG(), Align::Left)[0];
    cx += p.text(cx, y1 + dy, num, mono, OK(), Align::Left)[0];
    p.text(cx, y1, ".", st, FG(), Align::Left);
    y1 - y + lh
}

/// A verdict chip right-aligned at `r`, centred on `cy`. Returns its width.
fn chip(p: &mut Painter, r: f32, cy: f32, text: &str, col: Rgba, filled: bool) -> f32 {
    let w = p.measure(text, &T12M)[0] + 18.0;
    let b = Rect::new(r - w, cy - 11.0, w, 22.0);
    p.rect(b, 11.0, alpha(col, if filled { 0.16 } else { 0.12 }));
    p.text_mid(b.cx(), cy, text, &T12M, col, Align::Center);
    w
}
