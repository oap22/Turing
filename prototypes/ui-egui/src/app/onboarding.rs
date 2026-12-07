//! Onboarding (ONB-01..16): five steps, one thing at a time. Items enter with a
//! stagger (opacity, 14 px rise; `in` 520, `stag` 55) and leave with a faster one
//! (−10 px, `out` 200, stag × .4). The shell height morphs between steps. The app
//! behind is hidden (opacity 0, scale .985) and comes back on finish.
//! Also the reconnect demo (RCN-01).

use super::sheet::theme_card;
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    In(f64),
    /// leaving towards step n (or finishing when n == 5)
    Out(f64, usize),
    /// finished: the onboarding fades out
    Gone(f64),
}

pub(super) struct Onb {
    pub step: usize,
    phase: Phase,
    /// shell height morph: from, to, t0
    hm: (f32, f32, f64),
    perms: [&'static str; 3],
    /// per machine: when its check sequence started (None = hidden)
    checks: [Option<f64>; 3],
    install: Option<f64>,
    tscroll: Option<f32>,
    n_items: usize,
}

#[derive(Clone, Copy)]
enum It {
    Icon,
    H1(&'static str),
    Lead(&'static str),
    Seg,
    Themes,
    Mach(usize),
    Found,
    Qr,
    Skill,
    KeyLine,
    Cta,
}

const MACHS: [(&str, &str, &str, &str); 3] = [
    ("server", "cthulhu", "This machine · RTX Spark", "approve"),
    ("cloud", "rosie", "Slurm cluster · over SSH", "off"),
    ("laptop", "nyarlathotep", "MacBook · over Tailscale", "off"),
];
const CTA: [&str; 5] = ["Get started", "Continue", "Continue", "Continue", "Open Turing"];

fn items(step: usize) -> Vec<It> {
    let mut v = match step {
        0 => vec![It::Icon, It::H1("Welcome to Turing"), It::Lead("Your research loops, judged fairly, on every machine you own. It asks you only when it matters.")],
        1 => vec![It::H1("Choose a look"), It::Lead("Every Ghostty theme, by name. Click one to try it."), It::Seg, It::Themes],
        2 => vec![It::H1("Which machines can it use?"), It::Lead("Turing launches jobs only where you allow it."), It::Mach(0), It::Mach(1), It::Mach(2), It::Found],
        3 => vec![It::H1("Answer from your phone"), It::Lead("Scan to pair. Questions arrive with buttons, so one tap approves a batch."), It::Qr],
        _ => vec![
            It::H1("Let agents drive it"),
            It::Lead("Claude Code, Codex, pi, opencode and Antigravity get the Turing skill and tools, so they can run loops and pull data the same way you do."),
            It::Skill,
            It::KeyLine,
        ],
    };
    v.push(It::Cta);
    v
}

fn check_gap() -> f64 {
    (T_IN() * 0.8).max(0.22)
}

/// The mockup's `qr()`: seeded dots, three rounded finder squares, the aurora icon in the middle.
fn qr_svg() -> String {
    let mut s: u64 = 11;
    let mut r = || {
        s = s * 16807 % 2147483647;
        s as f64 / 2147483647.0
    };
    let (n, c) = (25, 6.4f64);
    let mut parts = String::new();
    for y in 0..n {
        for x in 0..n {
            let in_f = (x < 8 && y < 8) || (x > 16 && y < 8) || (x < 8 && y > 16);
            let in_c = x > 8 && x < 16 && y > 8 && y < 16;
            if !in_f && !in_c && r() > 0.5 {
                parts += &format!(r##"<circle cx="{}" cy="{}" r="{}" fill="#111"/>"##, x as f64 * c + c / 2.0, y as f64 * c + c / 2.0, c * 0.42);
            }
        }
    }
    for (x, y) in [(0.0, 0.0), (18.0, 0.0), (0.0, 18.0)] {
        parts += &format!(
            r##"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="none" stroke="#111" stroke-width="{c}"/><rect x="{}" y="{}" width="{}" height="{}" rx="{c}" fill="#111"/>"##,
            x * c + c / 2.0,
            y * c + c / 2.0,
            6.0 * c,
            6.0 * c,
            2.1 * c,
            (x + 2.0) * c,
            (y + 2.0) * c,
            3.0 * c,
            3.0 * c
        );
    }
    let ic = crate::appicon::svg("aurora");
    let inner = ic.split_once('>').map(|x| x.1).unwrap_or("").trim_end_matches("</svg>");
    let w = n as f64 * c;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {w}" width="{w}" height="{w}">{parts}<g transform="translate({} {}) scale({})">{inner}</g></svg>"##,
        9.4 * c,
        9.4 * c,
        6.2 * c / 100.0
    )
}

/// Draw a check mark (Lucide `check`: M20 6 9 17l-5-5) at `c`, `size` px, `k` of its length drawn.
fn check_mark(out: &mut Vec<Shape>, c: Pos2, size: f32, k: f32, col: Color32) {
    let s = size / 24.0;
    let o = c - vec2(12.0 * s, 12.0 * s);
    let pts = [pos2(4.0, 12.0), pos2(9.0, 17.0), pos2(20.0, 6.0)].map(|p| o + p.to_vec2() * s);
    let l1 = pts[0].distance(pts[1]);
    let l2 = pts[1].distance(pts[2]);
    let mut left = k.clamp(0.0, 1.0) * (l1 + l2);
    let st = Stroke::new(1.5 * s.max(0.6), col);
    let a = left.min(l1);
    out.push(Shape::line_segment([pts[0], pts[0] + (pts[1] - pts[0]) * (a / l1)], st));
    left -= a;
    if left > 0.0 {
        out.push(Shape::line_segment([pts[1], pts[1] + (pts[2] - pts[1]) * (left / l2)], st));
    }
}
/// `.sp`: a 10 px ring with its right quarter missing, spinning every 0.8 s.
fn spinner(out: &mut Vec<Shape>, c: Pos2, now: f64, col: Color32) {
    let rot = (now / 0.8).fract() as f32 * std::f32::consts::TAU;
    let pts: Vec<Pos2> = (0..=18).map(|i| {
        let a = rot + std::f32::consts::FRAC_PI_4 + i as f32 / 18.0 * std::f32::consts::PI * 1.5;
        c + vec2(a.cos(), a.sin()) * 4.25
    }).collect();
    out.push(Shape::line(pts, Stroke::new(1.5, col)));
}

impl App {
    pub(super) fn start_onb(&mut self, now: f64) {
        self.close_pal(now);
        self.close_settings(now);
        self.close_menu();
        self.onb = Some(Onb { step: 0, phase: Phase::In(now), hm: (0.0, 0.0, -10.0), perms: ["approve", "off", "off"], checks: [None; 3], install: None, tscroll: None, n_items: 0 });
        self.onb_app.set(0.0, now, dur("onb"));
    }
    pub(super) fn onb_next(&mut self, now: f64) {
        self.onb_go(1, now);
    }
    pub(super) fn onb_back(&mut self, now: f64) {
        self.onb_go(-1, now);
    }
    fn onb_go(&mut self, d: i32, now: f64) {
        let Some(o) = self.onb.as_mut() else { return };
        if !matches!(o.phase, Phase::In(_)) {
            return; // busy
        }
        let n = o.step as i32 + d;
        if n < 0 {
            return;
        }
        if n as usize >= 5 {
            self.finish_onb(now);
            return;
        }
        o.phase = Phase::Out(now, n as usize);
    }
    /// `finishOnb`: items leave, then the onboarding fades and the app un-hides.
    pub(super) fn finish_onb(&mut self, now: f64) {
        crate::settings::set("onboarded", "true");
        if let Some(o) = self.onb.as_mut() {
            match o.phase {
                Phase::Gone(_) => {}
                Phase::Out(_, 5) => {}
                _ => o.phase = Phase::Out(now, 5),
            }
        }
    }
    pub(super) fn onb_animating(&self) -> bool {
        self.onb.is_some()
    }

    /// The app behind the onboarding: 1 = shown.
    pub(super) fn onb_app_k(&self, now: f64) -> f32 {
        self.onb_app.get(now).clamp(0.0, 1.0)
    }

    pub(super) fn onb_ui(&mut self, ui: &egui::Ui, now: f64) {
        let ctx = ui.ctx().clone();
        let scr = ctx.content_rect();
        // the app behind: hidden (opacity 0, approximated by the wall colour on top)
        let ak = self.onb_app_k(now);
        let layer = LayerId::new(Order::Foreground, Id::new("onboarding"));
        if ak < 0.999 {
            ctx.move_to_top(layer);
            ctx.layer_painter(layer).rect_filled(scr, 0, alpha(BG(), 1.0 - ak));
        }
        let Some(mut o) = self.onb.take() else { return };
        // phase transitions
        match o.phase {
            Phase::Out(t0, n) => {
                let wait = if n == 5 { dur("out") } else { dur("out") + o.n_items as f64 * T_STAG() * 0.4 };
                if now - t0 >= wait {
                    if n == 5 {
                        o.phase = Phase::Gone(now);
                        self.onb_app.set(1.0, now, dur("onb"));
                        self.panes.ring_jump = true;
                    } else {
                        let h0 = o.hm.1;
                        o.step = n;
                        o.phase = Phase::In(now);
                        o.hm = (h0, h0, now);
                        o.tscroll = None;
                        o.install = None;
                        o.checks = [None; 3];
                        o.perms = ["approve", "off", "off"];
                    }
                }
            }
            Phase::Gone(t0) => {
                if now - t0 > dur("onb") + 0.02 {
                    return; // done: drop it
                }
            }
            Phase::In(_) => {}
        }
        // cthulhu's checks start automatically after `in`
        if o.step == 2
            && let Phase::In(t0) = o.phase
            && o.checks[0].is_none()
            && o.perms[0] != "off"
            && now - t0 >= T_IN()
        {
            o.checks[0] = Some(now);
        }
        ctx.move_to_top(layer);
        let mut p = ctx.layer_painter(layer);
        let gone_k = match o.phase {
            Phase::Gone(t0) => (1.0 - (now - t0) / dur("onb").max(1e-6)).clamp(0.0, 1.0) as f32,
            _ => 1.0,
        };
        if gone_k <= 0.0 {
            return;
        }
        p.multiply_opacity(gone_k);
        let live = matches!(o.phase, Phase::In(_));
        let hover = ctx.pointer_hover_pos();
        let press = if live && ctx.input(|i| i.pointer.primary_pressed()) { ctx.input(|i| i.pointer.press_origin()) } else { None };
        let hit = |r: Rect| press.is_some_and(|q| r.contains(q));
        let mut acts: Vec<u8> = vec![]; // 1 next, 2 back, 3 skip-all, 4 install
        // dots
        let mut top = vec![];
        let d_in = T_IN().max(1e-6);
        let tin = match o.phase {
            Phase::In(t0) => ((now - t0) / d_in).clamp(0.0, 1.0) as f32,
            _ => 1.0,
        };
        let mut x = scr.center().x - (4.0 * 6.0 + 4.0 * 6.0 + 20.0) / 2.0;
        for i in 0..5 {
            let on = i == o.step;
            let (w, op) = if on { (lerp(6.0, 20.0, ease(tin)), 0.7) } else if i < o.step { (6.0, 0.45) } else { (6.0, 0.2) };
            let r = Rect::from_min_size(pos2(x, scr.top() + 22.0), vec2(w, 6.0));
            top.push(Shape::Rect(RectShape::filled(r, 3, alpha(FG(), op))));
            x += w + 6.0;
        }
        // Skip (top right)
        let sk_g = p.layout_no_wrap("Skip".into(), f(12.0), MUTE());
        let sk = Rect::from_min_size(pos2(scr.right() - 20.0 - sk_g.size().x - 16.0, scr.top() + 16.0), sk_g.size() + vec2(16.0, 12.0));
        let skh = hover.is_some_and(|q| sk.contains(q));
        if skh {
            top.push(Shape::Rect(RectShape::filled(sk, 7, h(8.0))));
        }
        top.push(Shape::galley(sk.min + vec2(8.0, 6.0), sk_g, if skh { FG() } else { MUTE() }));
        if hit(sk) {
            acts.push(3);
        }
        p.extend(top);

        // items
        let its = items(o.step);
        o.n_items = its.len();
        let w = scr.width().min(760.0 + 32.0) - 32.0;
        let cx = scr.center().x;
        let heights: Vec<f32> = its.iter().map(|it| self.onb_item_h(&p, &o, *it, w)).collect();
        let total: f32 = heights.iter().sum();
        if o.hm.2 < 0.0 {
            o.hm = (total, total, now);
        }
        if (o.hm.1 - total).abs() > 0.5 {
            let cur = lerp(o.hm.0, o.hm.1, ease(((now - o.hm.2) / dur("morph").max(1e-6)).clamp(0.0, 1.0) as f32));
            o.hm = (cur, total, now);
        }
        let sh = lerp(o.hm.0, o.hm.1, ease(((now - o.hm.2) / dur("morph").max(1e-6)).clamp(0.0, 1.0) as f32));
        let shell = Rect::from_center_size(scr.center(), vec2(w, sh));
        let mut y = shell.top() + (sh - total) / 2.0;
        let clip = shell.expand2(vec2(40.0, 30.0));
        for (i, (it, hh)) in its.iter().zip(heights.iter()).enumerate() {
            let (op, dy) = match o.phase {
                Phase::In(t0) => {
                    let k = ((now - t0 - i as f64 * T_STAG()) / d_in).clamp(0.0, 1.0) as f32;
                    (k.min(1.0), 14.0 * (1.0 - ease(k)))
                }
                Phase::Out(t0, _) => {
                    let k = ((now - t0 - i as f64 * T_STAG() * 0.4) / dur("out").max(1e-6)).clamp(0.0, 1.0) as f32;
                    (1.0 - k, -10.0 * ease(k))
                }
                Phase::Gone(_) => (0.0, -10.0),
            };
            let r = Rect::from_min_size(pos2(cx - w / 2.0, y), vec2(w, *hh));
            y += hh;
            if op <= 0.001 {
                continue;
            }
            let mut out = vec![];
            self.onb_item(&mut out, &p, &mut o, *it, r, now, hover, press, &mut acts);
            let mut ip = p.with_clip_rect(clip);
            ip.multiply_opacity(op);
            for s in out.iter_mut() {
                s.translate(vec2(0.0, dy));
            }
            ip.extend(out);
        }
        let mut theme_changed = false;
        for a in acts {
            match a {
                1 => {
                    self.onb = Some(o);
                    self.onb_next(now);
                    o = self.onb.take().unwrap();
                }
                2 => {
                    self.onb = Some(o);
                    self.onb_back(now);
                    o = self.onb.take().unwrap();
                }
                3 => {
                    self.onb = Some(o);
                    self.finish_onb(now);
                    o = self.onb.take().unwrap();
                }
                5 => theme_changed = true,
                _ => {}
            }
        }
        if theme_changed {
            self.apply_all(true, now);
        }
        self.onb = Some(o);
    }

    fn onb_item_h(&self, p: &Painter, o: &Onb, it: It, w: f32) -> f32 {
        match it {
            It::Icon => 120.0,
            It::H1(_) => 20.0 + 36.0 + 10.0,
            It::Lead(t) => p.layout(t.to_string(), f(15.0), MUTE(), w.min(430.0)).size().y + 26.0,
            It::Seg => 28.0,
            It::Themes => 14.0 + 12.0 + 100.0 + 8.0 + 16.0 + 8.0,
            It::Mach(i) => 62.0 + if o.checks[i].is_some() || (i == 0 && o.perms[0] != "off") { 22.0 } else { 0.0 } + 10.0,
            It::Found => 14.0 + 18.0,
            It::Qr => 170.0,
            It::Skill => 62.0 + if o.install.is_some() { 22.0 } else { 0.0 },
            It::KeyLine => 18.0 + 22.0,
            It::Cta => 28.0 + 36.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn onb_item(&mut self, out: &mut Vec<Shape>, p: &Painter, o: &mut Onb, it: It, r: Rect, now: f64, hover: Option<Pos2>, press: Option<Pos2>, acts: &mut Vec<u8>) {
        let hit = |q: Rect| press.is_some_and(|x| q.contains(x));
        let hov = |q: Rect| hover.is_some_and(|x| q.contains(x));
        let cx = r.center().x;
        match it {
            It::Icon => {
                // floats ±4 px on a 6 s ease-in-out loop
                let ph = (now / 6.0).fract() as f32;
                let fy = -4.0 * (0.5 - 0.5 * (ph * std::f32::consts::TAU).cos());
                let ir = Rect::from_center_size(pos2(cx, r.center().y + fy), vec2(120.0, 120.0));
                let sh = Shadow { offset: [0, 18], blur: 30, spread: 0, color: Color32::from_black_alpha(89) };
                out.push(Shape::Rect(sh.as_shape(ir.shrink(8.0), 26)));
                let kind = if dark() { "dark" } else { "light" };
                crate::appicon::draw(out, kind, ir, 1.0, false);
            }
            It::H1(t) => {
                txt(out, p, pos2(cx, r.top() + 20.0), Align2::CENTER_TOP, t, fm(32.0), FG());
            }
            It::Lead(t) => {
                let g = p.layout(t.to_string(), f(15.0), MUTE(), r.width().min(430.0));
                let gw = g.size().x;
                // centre each line: egui galleys are left-aligned, so lay out with centre alignment
                let mut job = egui::text::LayoutJob::simple(t.to_string(), f(15.0), MUTE(), r.width().min(430.0));
                job.halign = egui::Align::Center;
                let g2 = p.layout_job(job);
                let _ = gw;
                out.push(Shape::galley(pos2(cx, r.top()), g2, MUTE()));
            }
            It::Seg => {
                let opts = [("system", "System"), ("light", "Light"), ("dark", "Dark")];
                let cur = crate::settings::get("appearance");
                let ws: Vec<f32> = opts.iter().map(|o| p.layout_no_wrap(o.1.into(), fm(12.0), FG()).size().x + 20.0).collect();
                let tw = ws.iter().sum::<f32>() + 2.0 * (ws.len() as f32 + 1.0);
                let tr = Rect::from_center_size(pos2(cx, r.center().y), vec2(tw, 28.0));
                out.push(Shape::Rect(RectShape::filled(tr, 8, h(8.0))));
                let mut x = tr.left() + 2.0;
                for (i, (v, l)) in opts.iter().enumerate() {
                    let b = Rect::from_min_size(pos2(x, tr.top() + 2.0), vec2(ws[i], 24.0));
                    if cur == *v {
                        out.push(Shape::Rect(RectShape::new(b, 6, PANE(), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                    }
                    txt(out, p, b.center(), Align2::CENTER_CENTER, l, fm(12.0), if cur == *v || hov(b) { FG() } else { MUTE() });
                    if hit(b) {
                        crate::settings::set("appearance", v);
                        o.tscroll = None;
                        acts.push(5);
                    }
                    x += ws[i] + 2.0;
                }
            }
            It::Themes => {
                let dk = crate::theme::active_dark();
                let slot = if dk { "darkTheme" } else { "lightTheme" };
                let list: Vec<&'static crate::theme::Theme> = crate::theme::themes().iter().filter(|t| t.dark == dk).collect();
                let cur = crate::settings::get(slot);
                let area = Rect::from_min_max(pos2(r.left(), r.top() + 14.0), pos2(r.right(), r.bottom() - 8.0)).intersect(Rect::from_center_size(r.center(), vec2(r.width().min(self.screen.width() * 0.94), r.height())));
                let total = 32.0 + list.len() as f32 * 190.0 - 14.0;
                let maxs = (total - area.width()).max(0.0);
                let sel = list.iter().position(|t| t.name == cur).unwrap_or(0);
                let mut off = o.tscroll.unwrap_or((16.0 + sel as f32 * 190.0 + 88.0 - area.width() / 2.0).clamp(0.0, maxs));
                if hov(area) {
                    let d = self.screen_scroll;
                    off = (off - if d.x != 0.0 { d.x } else { d.y }).clamp(0.0, maxs);
                }
                o.tscroll = Some(off);
                let mut cs = vec![];
                for (i, t) in list.iter().enumerate() {
                    let x = area.left() + 16.0 + i as f32 * 190.0 - off;
                    if x + 176.0 < area.left() - 20.0 || x > area.right() + 20.0 {
                        continue;
                    }
                    let r0 = Rect::from_min_size(pos2(x, area.top() + 12.0), vec2(176.0, 100.0));
                    let lift = if hov(r0) { -2.0 } else { 0.0 };
                    let on = t.name == cur;
                    theme_card(&mut cs, p, r0.translate(vec2(0.0, lift)), t, on);
                    txt(&mut cs, p, pos2(r0.center().x, r0.bottom() + 8.0), Align2::CENTER_TOP, t.name, if on { fm(12.5) } else { f(12.5) }, if on { FG() } else { MUTE() });
                    if hit(Rect::from_min_size(r0.min, vec2(176.0, 124.0))) && area.contains(press.unwrap()) {
                        crate::settings::set(slot, t.name);
                        acts.push(5);
                    }
                }
                // edge fades (the mask)
                let fade = |out: &mut Vec<Shape>, rr: Rect, left: bool| {
                    let mut m = egui::Mesh::default();
                    let (a, b) = if left { (BG(), Color32::TRANSPARENT) } else { (Color32::TRANSPARENT, BG()) };
                    m.colored_vertex(rr.left_top(), a);
                    m.colored_vertex(rr.right_top(), b);
                    m.colored_vertex(rr.right_bottom(), b);
                    m.colored_vertex(rr.left_bottom(), a);
                    m.add_triangle(0, 1, 2);
                    m.add_triangle(0, 2, 3);
                    out.push(Shape::mesh(m));
                };
                fade(&mut cs, Rect::from_min_size(area.min, vec2(16.0, area.height())), true);
                fade(&mut cs, Rect::from_min_size(pos2(area.right() - 16.0, area.top()), vec2(16.0, area.height())), false);
                // clip to the scroller
                for s in cs {
                    let bb = s.visual_bounding_rect();
                    if bb.intersects(area.expand(2.0)) {
                        out.push(s);
                    }
                }
                // hard clip at the edges: cover with bg outside the area
                out.push(Shape::Rect(RectShape::filled(Rect::from_min_max(pos2(r.left() - 400.0, area.top()), pos2(area.left(), area.bottom())), 0, BG())));
                out.push(Shape::Rect(RectShape::filled(Rect::from_min_max(pos2(area.right(), area.top()), pos2(r.right() + 400.0, area.bottom())), 0, BG())));
            }
            It::Mach(i) => {
                let (ic, name, sub, _) = MACHS[i];
                let cw = r.width().min(520.0);
                let cr = Rect::from_min_size(pos2(cx - cw / 2.0, r.top()), vec2(cw, r.height() - 10.0));
                out.push(Shape::Rect(RectShape::new(cr, 14, h(4.0), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                let mi = Rect::from_min_size(pos2(cr.left() + 14.0, cr.top() + 14.0), vec2(34.0, 34.0));
                out.push(Shape::Rect(RectShape::filled(mi, 9, h(8.0))));
                crate::icons::icon(out, ic, mi.center(), 16.0, FG());
                txt(out, p, pos2(mi.right() + 12.0, mi.top() + 1.0), Align2::LEFT_TOP, name, fm(13.0), FG());
                txt(out, p, pos2(mi.right() + 12.0, mi.bottom() - 1.0), Align2::LEFT_BOTTOM, sub, f(12.0), MUTE());
                // segment Off / Ask / Allowed
                let opts = [("off", "Off"), ("approve", "Ask"), ("allowed", "Allowed")];
                let ws: Vec<f32> = opts.iter().map(|o| p.layout_no_wrap(o.1.into(), fm(12.0), FG()).size().x + 20.0).collect();
                let tw = ws.iter().sum::<f32>() + 8.0;
                let tr = Rect::from_min_size(pos2(cr.right() - 14.0 - tw, mi.center().y - 14.0), vec2(tw, 28.0));
                out.push(Shape::Rect(RectShape::filled(tr, 8, h(8.0))));
                let mut x = tr.left() + 2.0;
                for (j, (v, l)) in opts.iter().enumerate() {
                    let b = Rect::from_min_size(pos2(x, tr.top() + 2.0), vec2(ws[j], 24.0));
                    let on = o.perms[i] == *v;
                    if on {
                        out.push(Shape::Rect(RectShape::new(b, 6, PANE(), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                    }
                    txt(out, p, b.center(), Align2::CENTER_CENTER, l, fm(12.0), if on || hov(b) { FG() } else { MUTE() });
                    if hit(b) {
                        let was_off = o.perms[i] == "off";
                        o.perms[i] = v;
                        if *v == "off" {
                            o.checks[i] = None;
                        } else if was_off || o.checks[i].is_none() {
                            o.checks[i] = Some(now);
                        }
                    }
                    x += ws[j] + 2.0;
                }
                // checks
                let shown = o.perms[i] != "off";
                if shown {
                    let mut x = mi.right() + 12.0;
                    let y = mi.bottom() + 6.0 + 9.0;
                    for (j, l) in ["Connected", "GPU", "Python env"].iter().enumerate() {
                        let done_at = o.checks[i].map(|t| t + (j + 1) as f64 * check_gap());
                        let done = done_at.is_some_and(|t| now >= t);
                        let ck = done_at.map(|t| ((now - t) / T_FAST().max(1e-6)).clamp(0.0, 1.0) as f32).unwrap_or(0.0);
                        let col = mix(MUTE(), OK(), if done { ck } else { 0.0 });
                        if done {
                            let dk = ((now - done_at.unwrap()) / T_IN().max(1e-6)).clamp(0.0, 1.0) as f32;
                            check_mark(out, pos2(x + 6.0, y), 12.0, ease(dk), col);
                        } else {
                            spinner(out, pos2(x + 5.0, y), now, col);
                        }
                        let tr = txt(out, p, pos2(x + 15.0, y), Align2::LEFT_CENTER, l, f(12.0), col);
                        x = tr.right() + 14.0;
                    }
                }
            }
            It::Found => {
                let g = p.layout_no_wrap("Found 38 runs in ~/research-results".into(), f(12.5), MUTE());
                let tw = g.size().x + 22.0;
                let x0 = cx - tw / 2.0;
                let y = r.top() + 14.0 + 9.0;
                crate::icons::icon(out, "check", pos2(x0 + 7.0, y), 14.0, MUTE());
                out.push(Shape::galley(pos2(x0 + 22.0, y - g.size().y / 2.0), g, MUTE()));
            }
            It::Qr => {
                let qr = Rect::from_center_size(pos2(cx, r.center().y), vec2(170.0, 170.0));
                out.push(Shape::Rect(Shadow { offset: [0, 14], blur: 34, spread: 0, color: Color32::from_black_alpha(56) }.as_shape(qr, 18)));
                out.push(Shape::Rect(RectShape::filled(qr, 18, Color32::WHITE)));
                thread_local! { static QR: String = qr_svg(); }
                QR.with(|s| crate::icons::svg(out, "onb-qr", s, qr.shrink(13.0), 1.0));
            }
            It::Skill => {
                let cw = r.width().min(440.0);
                let cr = Rect::from_min_size(pos2(cx - cw / 2.0, r.top()), vec2(cw, r.height()));
                out.push(Shape::Rect(RectShape::new(cr, 14, h(4.0), Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                let mi = Rect::from_min_size(pos2(cr.left() + 14.0, cr.top() + 14.0), vec2(34.0, 34.0));
                out.push(Shape::Rect(RectShape::filled(mi, 9, h(8.0))));
                crate::icons::icon(out, "bot", mi.center(), 16.0, FG());
                txt(out, p, pos2(mi.right() + 12.0, mi.top() + 1.0), Align2::LEFT_TOP, "Turing skill", fm(13.0), FG());
                txt(out, p, pos2(mi.right() + 12.0, mi.bottom() - 1.0), Align2::LEFT_BOTTOM, "For every agent CLI it finds", f(12.0), MUTE());
                let n = model::AGENTS.len();
                let all_done = o.install.is_some_and(|t| now >= t + n as f64 * check_gap());
                let label = match o.install {
                    None => "Install",
                    Some(_) if all_done => "Installed",
                    Some(_) => "Installing…",
                };
                let g = p.layout_no_wrap(label.into(), fm(12.0), FG());
                let br = Rect::from_min_size(pos2(cr.right() - 14.0 - g.size().x - 20.0, mi.center().y - 13.0), vec2(g.size().x + 20.0, 26.0));
                let enabled = o.install.is_none();
                if enabled && hov(br) {
                    out.push(Shape::Rect(RectShape::filled(br, 7, h(8.0))));
                }
                out.push(Shape::Rect(RectShape::stroke(br, 7, Stroke::new(1.0, LINE()), StrokeKind::Inside)));
                out.push(Shape::galley(br.center() - g.size() / 2.0, g, if enabled { FG() } else { MUTE() }));
                if enabled && hit(br) {
                    o.install = Some(now);
                }
                if let Some(t0) = o.install {
                    let mut x = mi.right() + 12.0;
                    let y = mi.bottom() + 6.0 + 9.0;
                    for (j, a) in model::AGENTS.iter().enumerate() {
                        let done_at = t0 + (j + 1) as f64 * check_gap();
                        let done = now >= done_at;
                        let col = if done { mix(MUTE(), OK(), ((now - done_at) / T_FAST().max(1e-6)).clamp(0.0, 1.0) as f32) } else { MUTE() };
                        if done {
                            check_mark(out, pos2(x + 6.0, y), 12.0, ease(((now - done_at) / T_IN().max(1e-6)).clamp(0.0, 1.0) as f32), col);
                        } else {
                            spinner(out, pos2(x + 5.0, y), now, col);
                        }
                        let tr = txt(out, p, pos2(x + 15.0, y), Align2::LEFT_CENTER, a.1, f(12.0), col);
                        x = tr.right() + 14.0;
                        if x > cr.right() - 60.0 {
                            break;
                        }
                    }
                }
            }
            It::KeyLine => {
                let a = "Press ";
                let k = crate::keys::show("⌃⌘C");
                let b = " anywhere to open your default agent beside your work.";
                let ga = p.layout_no_wrap(a.into(), f(13.5), MUTE());
                let gk = p.layout_no_wrap(k, mono(11.0), FG());
                let gb = p.layout_no_wrap(b.into(), f(13.5), MUTE());
                let tw = ga.size().x + gk.size().x + gb.size().x;
                let mut x = cx - tw / 2.0;
                let y = r.top() + 18.0 + 10.0;
                let (wa, wk) = (ga.size().x, gk.size().x);
                out.push(Shape::galley(pos2(x, y - ga.size().y / 2.0), ga, MUTE()));
                x += wa;
                out.push(Shape::galley(pos2(x, y - gk.size().y / 2.0), gk, FG()));
                x += wk;
                out.push(Shape::galley(pos2(x, y - gb.size().y / 2.0), gb, MUTE()));
            }
            It::Cta => {
                let y = r.top() + 28.0;
                let pri = CTA[o.step];
                let gp = p.layout_no_wrap(pri.into(), fm(13.5), BG());
                let pw = gp.size().x + 40.0;
                let back = o.step > 0;
                let skip = o.step == 3 || o.step == 4;
                let gbk = p.layout_no_wrap("Back".into(), f(13.0), MUTE());
                let gsk = p.layout_no_wrap("Skip".into(), f(13.0), MUTE());
                let bw = gbk.size().x + 16.0;
                let sw = gsk.size().x + 16.0;
                let total = pw + if back { bw + 14.0 } else { 0.0 } + if skip { sw + 14.0 } else { 0.0 };
                let mut x = cx - total / 2.0;
                if back {
                    let br = Rect::from_min_size(pos2(x, y), vec2(bw, 36.0));
                    out.push(Shape::galley(br.center() - gbk.size() / 2.0, gbk, if hov(br) { FG() } else { MUTE() }));
                    if hit(br) {
                        acts.push(2);
                    }
                    x += bw + 14.0;
                }
                let pr = Rect::from_min_size(pos2(x, y), vec2(pw, 36.0));
                let pressed = hov(pr) && self.ptr_down;
                let pr_d = if pressed { Rect::from_center_size(pr.center(), pr.size() * 0.97) } else { pr };
                out.push(Shape::Rect(RectShape::filled(pr_d, 11, FG())));
                out.push(Shape::galley(pr.center() - gp.size() / 2.0, gp, BG()));
                if hit(pr) {
                    acts.push(1);
                }
                x += pw + 14.0;
                if skip {
                    let sr = Rect::from_min_size(pos2(x, y), vec2(sw, 36.0));
                    out.push(Shape::galley(sr.center() - gsk.size() / 2.0, gsk, if hov(sr) { FG() } else { MUTE() }));
                    if hit(sr) {
                        acts.push(1);
                    }
                }
            }
        }
    }

    /// `reconnectDemo`: the app goes "ghost" (pill on, views at 45 % and desaturated)
    /// for 2.6 s, then "Reconnected · replayed 42 events".
    pub(super) fn reconnect_demo(&mut self, now: f64) {
        self.ghost = Some(now);
    }
    /// 0..1 strength of the ghost state (fades over `fast` like the CSS transition).
    pub(super) fn ghost_k(&self, now: f64) -> f32 {
        let Some(t0) = self.ghost else { return 0.0 };
        let d = T_FAST().max(1e-6);
        let t = now - t0;
        if t < 2.6 { ((t / d) as f32).clamp(0.0, 1.0) } else { (1.0 - ((t - 2.6) / d) as f32).clamp(0.0, 1.0) }
    }
    pub(super) fn ghost_tick(&mut self, now: f64) {
        if let Some(t0) = self.ghost {
            if now - t0 >= 2.6 && !self.ghost_noted {
                self.ghost_noted = true;
                self.note("Reconnected · replayed 42 events".into(), None, None, now);
            }
            if now - t0 > 2.6 + T_FAST() + 0.02 {
                self.ghost = None;
                self.ghost_noted = false;
            }
        }
    }
}
