//! Theme tokens, durations and small painting helpers shared by all views.

use egui::epaint::{RectShape};
use egui::text::LayoutJob;
use egui::{Align2, Color32, FontFamily, FontId, Galley, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextFormat, pos2, vec2};
use std::sync::Arc;

// ---------- runtime theme (the mockup's `derive()`, shell.html l.415) ----------
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pal {
    pub bg: Color32,
    pub pane: Color32,
    pub side: Color32,
    pub fg: Color32,
    pub line: Color32,
    pub mute: Color32,
    pub focus: Color32,
    pub ok: Color32,
    pub run: Color32,
    pub bad: Color32,
    pub wait: Color32,
    pub c1: Color32,
    pub c2: Color32,
    pub c3: Color32,
    pub cursor: Color32,
    pub dark: bool,
    pub ansi: [Color32; 16],
    pub arm: [Color32; 2],
}

pub struct Theme {
    pub name: &'static str,
    pub family: &'static str,
    pub dark: bool,
    pub bg: Color32,
    pub fg: Color32,
    pub cursor: Color32,
    pub selbg: Color32,
    pub ansi: [Color32; 16],
}

pub fn hex(h: &str) -> Color32 {
    let h = h.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    Color32::from_rgb(v(0), v(2), v(4))
}

pub fn themes() -> &'static [Theme] {
    static T: std::sync::OnceLock<Vec<Theme>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        crate::themes_raw::RAW
            .iter()
            .map(|r| Theme {
                name: r.0,
                family: r.1,
                dark: r.2,
                bg: hex(r.3),
                fg: hex(r.4),
                cursor: hex(r.5),
                selbg: hex(r.6),
                ansi: std::array::from_fn(|i| hex(&r.7[i * 6..i * 6 + 6])),
            })
            .collect()
    })
}
pub fn theme_by_name(n: &str) -> &'static Theme {
    themes().iter().find(|t| t.name == n).unwrap_or(&themes()[1])
}

fn lum(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
/// Mix `c` toward `fg` in 5 % steps until it reaches `ratio` against `bg`.
pub fn ensure(c: Color32, bg: Color32, fg: Color32, ratio: f32) -> Color32 {
    let (mut t, mut o) = (0.0f32, c);
    while contrast(o, bg) < ratio && t < 1.0 {
        t += 0.05;
        o = mix(c, fg, t);
    }
    o
}
pub fn derive(th: &Theme) -> Pal {
    let d = th.dark;
    let (bg, fg) = (th.bg, th.fg);
    let pane = if d { mix(bg, fg, 0.035) } else { mix(bg, Color32::WHITE, 0.55) };
    let a = th.ansi;
    Pal {
        bg: mix(bg, Color32::BLACK, if d { 0.4 } else { 0.07 }),
        pane,
        side: mix(bg, Color32::BLACK, if d { 0.3 } else { 0.045 }),
        fg,
        line: mix(pane, fg, if d { 0.1 } else { 0.13 }),
        mute: ensure(mix(fg, bg, 0.42), pane, fg, 4.5),
        focus: ensure(th.cursor, pane, fg, 3.0),
        ok: ensure(a[2], pane, fg, 3.0),
        run: ensure(a[3], pane, fg, 3.0),
        bad: ensure(a[1], pane, fg, 3.0),
        wait: ensure(a[4], pane, fg, 3.0),
        c1: ensure(mix(fg, bg, 0.45), pane, fg, 2.2),
        c2: ensure(a[5], pane, fg, 3.0),
        c3: ensure(a[6], pane, fg, 3.0),
        cursor: th.cursor,
        dark: d,
        ansi: a,
        // SPEC-v2 chart colours, kept readable on light panes
        arm: [ensure(hex("#7fb4ca"), pane, fg, 3.0), ensure(hex("#e6c384"), pane, fg, 3.0)],
    }
}
fn lerp_pal(a: &Pal, b: &Pal, t: f32) -> Pal {
    let m = |x: Color32, y: Color32| mix(x, y, t);
    Pal {
        bg: m(a.bg, b.bg),
        pane: m(a.pane, b.pane),
        side: m(a.side, b.side),
        fg: m(a.fg, b.fg),
        line: m(a.line, b.line),
        mute: m(a.mute, b.mute),
        focus: m(a.focus, b.focus),
        ok: m(a.ok, b.ok),
        run: m(a.run, b.run),
        bad: m(a.bad, b.bad),
        wait: m(a.wait, b.wait),
        c1: m(a.c1, b.c1),
        c2: m(a.c2, b.c2),
        c3: m(a.c3, b.c3),
        cursor: m(a.cursor, b.cursor),
        dark: if t < 0.5 { a.dark } else { b.dark },
        ansi: std::array::from_fn(|i| m(a.ansi[i], b.ansi[i])),
        arm: std::array::from_fn(|i| m(a.arm[i], b.arm[i])),
    }
}

struct ThemeState {
    from: Pal,
    to: Pal,
    t0: f64,
    dur: f64,
    cur: Pal,
    sys_dark: bool,
}
thread_local! {
    static TS: std::cell::RefCell<Option<ThemeState>> = const { std::cell::RefCell::new(None) };
    static CUR: std::cell::Cell<Option<Pal>> = const { std::cell::Cell::new(None) };
}
/// The theme the settings ask for (`curTheme()`).
pub fn cur_theme(sys_dark: bool) -> &'static Theme {
    let ap = crate::settings::get("appearance");
    let dark = ap == "dark" || (ap == "system" && sys_dark);
    theme_by_name(&crate::settings::get(if dark { "darkTheme" } else { "lightTheme" }))
}
/// Re-derive from the settings (`applyAll`). `animate` crossfades over `theme` 200 linear.
pub fn apply(animate: bool, now: f64) {
    TS.with(|ts| {
        let mut ts = ts.borrow_mut();
        let sys = ts.as_ref().map(|s| s.sys_dark).unwrap_or(true);
        let to = derive(cur_theme(sys));
        let cur = ts.as_ref().map(|s| s.cur).unwrap_or(to);
        let dur = if animate { dur("theme") } else { 0.0 };
        *ts = Some(ThemeState { from: cur, to, t0: now, dur, cur: if dur > 0.0 { cur } else { to }, sys_dark: sys });
        CUR.with(|c| c.set(Some(if dur > 0.0 { cur } else { to })));
    });
}
/// Report the system's light/dark preference; re-applies when it changes.
pub fn set_system_dark(dark: bool, now: f64) {
    let changed = TS.with(|ts| {
        let mut ts = ts.borrow_mut();
        match ts.as_mut() {
            Some(s) if s.sys_dark != dark => {
                s.sys_dark = dark;
                true
            }
            None => {
                *ts = Some(ThemeState { from: derive(cur_theme(dark)), to: derive(cur_theme(dark)), t0: now, dur: 0.0, cur: derive(cur_theme(dark)), sys_dark: dark });
                true
            }
            _ => false,
        }
    });
    if changed {
        apply(crate::settings::is("appearance", "system"), now);
    }
}
/// Advance the crossfade. Returns true while it runs.
pub fn tick(now: f64) -> bool {
    TS.with(|ts| {
        let mut ts = ts.borrow_mut();
        if ts.is_none() {
            let p = derive(cur_theme(true));
            *ts = Some(ThemeState { from: p, to: p, t0: now, dur: 0.0, cur: p, sys_dark: true });
        }
        let s = ts.as_mut().unwrap();
        let k = if s.dur <= 0.0 { 1.0 } else { ((now - s.t0) / s.dur).clamp(0.0, 1.0) as f32 };
        s.cur = if k >= 1.0 { s.to } else { lerp_pal(&s.from, &s.to, k) };
        CUR.with(|c| c.set(Some(s.cur)));
        k < 1.0
    })
}
#[inline]
pub fn pal() -> Pal {
    CUR.with(|c| match c.get() {
        Some(p) => p,
        None => {
            let p = derive(theme_by_name("Kanagawa Dragon"));
            c.set(Some(p));
            p
        }
    })
}

#[allow(non_snake_case)] pub fn BG() -> Color32 { pal().bg }
#[allow(non_snake_case)] pub fn SIDE() -> Color32 { pal().side }
#[allow(non_snake_case)] pub fn PANE() -> Color32 { pal().pane }
#[allow(non_snake_case)] pub fn LINE() -> Color32 { pal().line }
#[allow(non_snake_case)] pub fn FG() -> Color32 { pal().fg }
#[allow(non_snake_case)] pub fn MUTE() -> Color32 { pal().mute }
#[allow(non_snake_case)] pub fn FOCUS() -> Color32 { pal().focus }
#[allow(non_snake_case)] pub fn OK() -> Color32 { pal().ok }
#[allow(non_snake_case)] pub fn RUN() -> Color32 { pal().run }
#[allow(non_snake_case)] pub fn BAD() -> Color32 { pal().bad }
#[allow(non_snake_case)] pub fn WAIT() -> Color32 { pal().wait }
#[allow(non_snake_case)] pub fn C1() -> Color32 { pal().c1 }
#[allow(non_snake_case)] pub fn C2() -> Color32 { pal().c2 }
#[allow(non_snake_case)] pub fn C3() -> Color32 { pal().c3 }
#[allow(non_snake_case)] pub fn CURSOR() -> Color32 { pal().cursor }
#[allow(non_snake_case)] pub fn ANSI() -> [Color32; 16] { pal().ansi }
#[allow(non_snake_case)] pub fn ARM_COL() -> [Color32; 2] { pal().arm }
pub fn dark() -> bool { pal().dark }

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0).round() as u8)
}
pub fn h(p: f32) -> Color32 {
    alpha(FG(), p / 100.0)
}

pub fn f(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn fm(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("med".into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}


// ---------- motion (the mockup's `BASE`, `mult()`, `dur()`, l.427 to 429) ----------
pub const BASE: &[(&str, f64)] = &[
    ("split", 160.0), ("close", 130.0), ("zoom", 180.0), ("focus", 120.0), ("tab", 140.0), ("float", 130.0),
    ("pal", 100.0), ("act", 200.0), ("theme", 200.0), ("fast", 160.0), ("view", 220.0), ("expand", 480.0),
    ("onb", 520.0), ("out", 200.0), ("in", 520.0), ("morph", 420.0), ("draw", 440.0), ("stag", 55.0),
];
/// Off 0, Snappy 0.7, Natural 1, and Slow motion ×5 on top.
pub fn mult() -> f64 {
    let m = crate::settings::get("motion");
    if m == "off" {
        return 0.0;
    }
    (if m == "snappy" { 0.7 } else { 1.0 }) * if crate::settings::flag("slow") { 5.0 } else { 1.0 }
}
/// A `BASE` duration in seconds, times `mult()`.
pub fn dur(k: &str) -> f64 {
    BASE.iter().find(|b| b.0 == k).map(|b| b.1).unwrap_or(160.0) / 1000.0 * mult()
}
#[allow(non_snake_case)] pub fn T_SPLIT() -> f64 { dur("split") }
#[allow(non_snake_case)] pub fn T_CLOSE() -> f64 { dur("close") }
#[allow(non_snake_case)] pub fn T_ZOOM() -> f64 { dur("zoom") }
#[allow(non_snake_case)] pub fn T_FOCUS() -> f64 { dur("focus") }
#[allow(non_snake_case)] pub fn T_FAST() -> f64 { dur("fast") }
#[allow(non_snake_case)] pub fn T_PAL() -> f64 { dur("pal") }
#[allow(non_snake_case)] pub fn T_VIEW() -> f64 { dur("view") }
#[allow(non_snake_case)] pub fn T_EXPAND() -> f64 { dur("expand") }
#[allow(non_snake_case)] pub fn T_IN() -> f64 { dur("in") }
#[allow(non_snake_case)] pub fn T_STAG() -> f64 { dur("stag") }
#[allow(non_snake_case)] pub fn T_TAB() -> f64 { dur("tab") }
#[allow(non_snake_case)] pub fn T_FLOAT() -> f64 { dur("float") }
#[allow(non_snake_case)] pub fn T_ACT() -> f64 { dur("act") }
pub fn motion_off() -> bool { mult() == 0.0 }

/// Mix two colours like CSS color-mix: t = share of `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// The mockup's `lvl()`: warning metrics go ok/run/bad by fraction, the rest use c3.
pub fn lvl(f: f32, name: &str) -> Color32 {
    let warn = ["Memory", "Temp", "Power", "Disk"].iter().any(|w| name.contains(w));
    if !warn {
        C3()
    } else if f < 0.7 {
        OK()
    } else if f < 0.9 {
        RUN()
    } else {
        BAD()
    }
}

pub fn fill_rect(out: &mut Vec<Shape>, r: Rect, rad: f32, c: Color32) {
    out.push(Shape::Rect(RectShape::filled(r, rad, c)));
}

// ---------- small icons (hand-drawn; the mockup's icon set is not ported) ----------
pub fn icon_laptop(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c - vec2(0.0, 1.0), vec2(10.0, 7.0)), 1.2, s, StrokeKind::Middle)));
    out.push(Shape::line_segment([c + vec2(-6.5, 4.2), c + vec2(6.5, 4.2)], s));
}
pub fn icon_machine(out: &mut Vec<Shape>, icon: crate::model::Icon, c: Pos2, col: Color32) {
    match icon {
        crate::model::Icon::Server => icon_server(out, c, col),
        crate::model::Icon::Cloud => icon_cloud(out, c, col),
        crate::model::Icon::Laptop => icon_laptop(out, c, col),
    }
}
pub fn icon_grid(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
        out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c + vec2(dx, dy), vec2(5.0, 5.0)), 1.2, Stroke::new(1.1, col), StrokeKind::Middle)));
    }
}
pub fn icon_gauge(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let pts: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
            c + vec2(0.0, 2.0) + vec2(a.cos(), a.sin()) * 5.5
        })
        .collect();
    out.push(Shape::line(pts, Stroke::new(1.1, col)));
    out.push(Shape::line_segment([c + vec2(0.0, 2.0), c + vec2(2.8, -1.2)], Stroke::new(1.1, col)));
}
pub fn icon_list(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    for dy in [-3.5, 0.0, 3.5] {
        out.push(Shape::line_segment([c + vec2(-5.5, dy), c + vec2(-4.5, dy)], Stroke::new(1.1, col)));
        out.push(Shape::line_segment([c + vec2(-2.5, dy), c + vec2(5.5, dy)], Stroke::new(1.1, col)));
    }
}
pub fn icon_chart(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    out.push(Shape::line(vec![c + vec2(-6.0, 4.0), c + vec2(-2.0, -1.0), c + vec2(1.0, 2.0), c + vec2(6.0, -4.0)], Stroke::new(1.1, col)));
}
pub fn icon_term(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::line(vec![c + vec2(-5.5, -3.5), c + vec2(-2.0, 0.0), c + vec2(-5.5, 3.5)], s));
    out.push(Shape::line_segment([c + vec2(0.0, 4.0), c + vec2(5.5, 4.0)], s));
}
pub fn icon_cols(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c, vec2(11.0, 10.0)), 1.5, s, StrokeKind::Middle)));
    out.push(Shape::line_segment([c + vec2(0.0, -5.0), c + vec2(0.0, 5.0)], s));
}
pub fn icon_rows(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c, vec2(11.0, 10.0)), 1.5, s, StrokeKind::Middle)));
    out.push(Shape::line_segment([c + vec2(-5.5, 0.0), c + vec2(5.5, 0.0)], s));
}
pub fn icon_max(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::line(vec![c + vec2(1.0, -5.0), c + vec2(5.0, -5.0), c + vec2(5.0, -1.0)], s));
    out.push(Shape::line(vec![c + vec2(-1.0, 5.0), c + vec2(-5.0, 5.0), c + vec2(-5.0, 1.0)], s));
}
pub fn icon_x(out: &mut Vec<Shape>, c: Pos2, col: Color32, r: f32) {
    let s = Stroke::new(1.2, col);
    out.push(Shape::line_segment([c + vec2(-r, -r), c + vec2(r, r)], s));
    out.push(Shape::line_segment([c + vec2(r, -r), c + vec2(-r, r)], s));
}
pub fn icon_plus(out: &mut Vec<Shape>, c: Pos2, col: Color32, r: f32) {
    let s = Stroke::new(1.2, col);
    out.push(Shape::line_segment([c - vec2(r, 0.0), c + vec2(r, 0.0)], s));
    out.push(Shape::line_segment([c - vec2(0.0, r), c + vec2(0.0, r)], s));
}
pub fn icon_chev(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    out.push(Shape::line(vec![c + vec2(-3.0, -1.5), c + vec2(0.0, 1.5), c + vec2(3.0, -1.5)], Stroke::new(1.1, col)));
}

// ---------- painting helpers ----------
pub fn txt(out: &mut Vec<Shape>, p: &Painter, pos: Pos2, anchor: Align2, s: &str, font: FontId, col: Color32) -> Rect {
    let g = p.layout_no_wrap(s.to_string(), font, col);
    let r = anchor.anchor_size(pos, g.size());
    out.push(Shape::galley(r.min, g, col));
    r
}

pub fn txt_clip(p: &Painter, s: &str, font: FontId, col: Color32, width: f32, rows: usize, line_h: Option<f32>) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(s.to_string(), TextFormat { font_id: font, color: col, line_height: line_h, ..Default::default() });
    job.wrap.max_width = width;
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('…');
    if rows == 1 {
        job.wrap.break_anywhere = true;
    }
    p.layout_job(job)
}

pub fn spark_shapes(out: &mut Vec<Shape>, r: Rect, vals: &[f32], col: Color32, fill_a: f32) {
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

pub fn icon_server(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c - vec2(0.0, 2.6), vec2(11.0, 4.6)), 1.2, s, StrokeKind::Middle)));
    out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c + vec2(0.0, 2.6), vec2(11.0, 4.6)), 1.2, s, StrokeKind::Middle)));
}
pub fn icon_cloud(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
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
pub fn icon_shield(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let p = |x: f32, y: f32| c + vec2(x, y);
    out.push(Shape::closed_line(vec![p(0.0, -6.0), p(5.0, -4.0), p(5.0, 0.5), p(0.0, 6.0), p(-5.0, 0.5), p(-5.0, -4.0)], Stroke::new(1.1, col)));
}
pub fn icon_check(out: &mut Vec<Shape>, c: Pos2, col: Color32, w: f32) {
    out.push(Shape::line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.2, 2.8), c + vec2(4.0, -3.0)], Stroke::new(w, col)));
}
pub fn ring(out: &mut Vec<Shape>, c: Pos2, r: f32, frac: f32, col: Color32, track: Color32, w: f32) {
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

pub fn icon_pulse(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    let p = |x: f32, y: f32| c + vec2(x, y);
    out.push(Shape::line(vec![p(-6.0, 0.0), p(-3.0, 0.0), p(-1.5, -4.5), p(1.5, 4.5), p(3.0, 0.0), p(6.0, 0.0)], Stroke::new(1.2, col)));
}
pub fn icon_chev_left(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    out.push(Shape::line(vec![c + vec2(2.0, -4.5), c + vec2(-2.5, 0.0), c + vec2(2.0, 4.5)], Stroke::new(1.3, col)));
}
pub fn icon_chev_right(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    out.push(Shape::line(vec![c + vec2(-1.5, -3.5), c + vec2(2.0, 0.0), c + vec2(-1.5, 3.5)], Stroke::new(1.2, col)));
}
/// A 14 px grid icon (the session's Batch tab and the Batch pane title).
pub fn icon_grid_s(out: &mut Vec<Shape>, c: Pos2, col: Color32) {
    for (dx, dy) in [(-2.8, -2.8), (2.8, -2.8), (-2.8, 2.8), (2.8, 2.8)] {
        out.push(Shape::Rect(RectShape::stroke(Rect::from_center_size(c + vec2(dx, dy), vec2(4.0, 4.0)), 1.0, Stroke::new(1.1, col), StrokeKind::Middle)));
    }
}
