//! PANES.md: size classes (S / M / L with a 24 px dead band and a `fast` crossfade), the
//! tiny view, run-pane scope (linked to the section's Runs pane, pinned, or an empty
//! state), where each kind may open, and the per-size layouts of Batch, Runs, Health
//! and State. Chart's S and L live in view_chart.rs, btop's in btop.rs.

use crate::chart::{self, ARMS, len, N, SEEDS};
use crate::data;
use crate::motion::{T_FAST, progress};
use crate::panes::{Kind, PaneId};
use crate::shell::{BKey, Shell};
use crate::theme::*;
use crate::view_session::{MDE, stats};
use crate::widgets::{rec, ring, sparkline};
use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, relative};
use web_time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sz {
    S,
    M,
    L,
}

/// PANES.md §1.2 with the dead band: a class is entered at the threshold and left 24 px past it.
/// `sw` is the S width: 360 from PANES.md, but 200 for Runs and Chart, whose mockup size is
/// about 235 px wide (PANES.md also says M is the mockup and nothing is removed from it).
pub fn classify(prev: Option<Sz>, w: f32, h: f32, sw: f32) -> Sz {
    const B: f32 = 24.;
    let s_in = w < sw || h < 220.;
    let s_out = w >= sw + B && h >= 220. + B;
    let l_in = w >= 900. && h >= 520.;
    let l_out = w < 900. - B || h < 520. - B;
    let fresh = || if s_in { Sz::S } else if l_in { Sz::L } else { Sz::M };
    match prev {
        Some(Sz::S) if !s_out => Sz::S,
        Some(Sz::L) if !l_out => Sz::L,
        Some(Sz::M) => {
            if s_in {
                Sz::S
            } else if l_in {
                Sz::L
            } else {
                Sz::M
            }
        }
        _ => fresh(),
    }
}

pub struct SzState {
    pub cur: Sz,
    pub prev: Sz,
    pub at: Instant,
}

/// Where a run pane gets its run (PANES.md §2).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RunSrc {
    Session,
    /// follows the section's Runs pane
    Linked((usize, usize)),
    Pinned((usize, usize)),
    /// no Runs pane here and nothing pinned: "Pick a run ▾"
    Pick(usize),
    /// the section's machine has no runs
    NoRuns(usize),
}
impl RunSrc {
    pub fn run(self, sel: (usize, usize)) -> Option<(usize, usize)> {
        match self {
            RunSrc::Session => Some(sel),
            RunSrc::Linked(r) | RunSrc::Pinned(r) => Some(r),
            _ => None,
        }
    }
}

pub fn is_run_kind(k: Kind) -> bool {
    matches!(k, Kind::Chart | Kind::Batch | Kind::State)
}

fn mono(s: impl Into<SharedString>, size: f32, col: u32) -> gpui::Div {
    div().font_family(MONO).text_size(px(size)).text_color(c(col)).font_features(tnum()).whitespace_nowrap().child(s.into())
}
fn sgn(v: f32) -> String {
    format!("{}{:.3}", if v >= 0.0 { "+" } else { "−" }, v.abs())
}

impl Shell {
    /// The pane's class from its body size, and the outgoing class with the crossfade's progress.
    pub fn pane_class(&self, id: PaneId, w: f32, h: f32, now: Instant) -> (Sz, Option<(Sz, f32)>) {
        let sw = match self.panes.panes.get(&id).map(|p| p.kind) {
            Some(Kind::Runs | Kind::Chart) => 200.,
            _ => 360.,
        };
        let mut m = self.szs.borrow_mut();
        let e = m.entry(id).or_insert_with(|| {
            let s = classify(None, w, h, sw);
            SzState { cur: s, prev: s, at: now - std::time::Duration::from_secs(5) }
        });
        let n = classify(Some(e.cur), w, h, sw);
        if n != e.cur {
            e.prev = e.cur;
            e.cur = n;
            e.at = now;
        }
        let p = progress(e.at, now, T_FAST);
        if p < 1.0 {
            self.sz_anim.set(true);
            (e.cur, Some((e.prev, p)))
        } else {
            (e.cur, None)
        }
    }

    /// Is `kind` allowed in the place of `pane` (PANES.md §3)? Err carries the reason.
    pub fn kind_allowed(&self, kind: Kind, pane: PaneId) -> Result<(), String> {
        let Some(sec) = self.panes.section_of(pane) else {
            // No panes open (ADR 0013): the pane opens a new section, so any kind fits.
            if self.panes.visible().is_empty() {
                return Ok(());
            }
            // quick look: run panes only
            return if is_run_kind(kind) { Ok(()) } else { Err("Quick look shows run panes only".into()) };
        };
        let s = &self.panes.sections[sec];
        if s.ws.is_some() || !is_run_kind(kind) {
            return Ok(());
        }
        if !self.is_live() && self.runs[s.machine].is_empty() {
            return Err(format!("{} has no runs", data::mname(s.machine)));
        }
        Ok(())
    }

    pub fn run_src(&self, id: PaneId) -> RunSrc {
        // quick look: the focused run pane's run (pinned on open), else the selected run
        let Some(sec) = self.panes.section_of(id) else { return RunSrc::Linked(self.panes.panes.get(&id).and_then(|p| p.pin).unwrap_or(self.panes.sel)) };
        let s = &self.panes.sections[sec];
        if s.ws.is_some() {
            return RunSrc::Session;
        }
        if self.runs[s.machine].is_empty() {
            return RunSrc::NoRuns(s.machine);
        }
        let mut ids = vec![];
        crate::panes::Panes::leaves(&s.root, &mut ids);
        if ids.iter().any(|p| self.panes.panes.get(p).is_some_and(|p| p.kind == Kind::Runs && p.closing.is_none())) {
            return RunSrc::Linked(self.panes.sel);
        }
        match self.panes.panes.get(&id).and_then(|p| p.pin) {
            Some(r) => RunSrc::Pinned(r),
            None => RunSrc::Pick(s.machine),
        }
    }

    /// Run-pane title with the link (PANES.md §2): `carry2x-s1` or `carry2x-s1 · pinned`.
    pub fn run_title(&self, id: PaneId, kind: Kind) -> Option<String> {
        if !is_run_kind(kind) {
            return None;
        }
        // Live: the Chart names its run in its own header ("eval score · <run>").
        if self.is_live() && kind == Kind::Chart {
            return Some("Chart".into());
        }
        let src = self.run_src(id);
        let base = match (kind, src.run(self.panes.sel)) {
            (Kind::Chart, Some(r)) => format!("{}-s{}", ARMS[r.0.max(1)], r.1 + 1),
            (Kind::Chart, None) => "Chart".into(),
            (k, _) => crate::panes::title(k, self.panes.sel),
        };
        Some(if matches!(src, RunSrc::Pinned(_)) { format!("{base} · pinned") } else { base })
    }

    /// PANES.md §1.5: centred mute empty state with one action.
    pub fn empty_state(&self, id: PaneId, src: RunSrc, cx: &mut Context<Self>) -> AnyElement {
        let base = div().absolute().size_full().p(px(16.)).flex().flex_col().gap(px(10.)).items_center().justify_center().text_color(c(MUTE));
        match src {
            RunSrc::NoRuns(m) => base.child(format!("No runs on {}", data::mname(m))).into_any_element(),
            _ => {
                let key = format!("pick-{id}");
                let k2 = key.clone();
                base.child("This pane has no run yet")
                    .child(
                        div()
                            .id(SharedString::from(key.clone()))
                            .h(px(28.))
                            .px(px(12.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(c(LINE))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_color(c(FG))
                            .cursor_pointer()
                            .hover(|s| s.bg(ca(FG, 0.06)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, _, _, cx| {
                                    cx.stop_propagation();
                                    s.input();
                                    s.open_menu(crate::shell::MenuKind::PickRun(id), crate::shell::Anchor::Hit(k2.clone()));
                                    cx.notify();
                                }),
                            )
                            .child("Pick a run")
                            .child(icon(Icon::Chev, 12., c(MUTE)))
                            .child(rec(&self.hits, key)),
                    )
                    .into_any_element()
            }
        }
    }

    /// PANES.md §1.4: under 200 × 120 only the title bar and one key number.
    pub fn render_tiny(&self, id: PaneId) -> AnyElement {
        let p = &self.panes.panes[&id];
        let m = &self.machines[p.machine];
        let src = self.run_src(id);
        let (num, label): (String, String) = match p.kind {
            Kind::Health | Kind::Btop | Kind::Term => (m.short(), m.m[0].name.to_string()),
            Kind::Runs => (self.runs[p.machine].len().to_string(), "runs".into()),
            _ if matches!(src, RunSrc::NoRuns(_) | RunSrc::Pick(_)) => ("—".into(), "no run".into()),
            Kind::Chart => {
                let a = src.run(self.panes.sel).map(|r| r.0.max(1)).unwrap_or(1);
                (sgn(stats(&self.series, a).m), format!("Δ {}", ARMS[a]))
            }
            Kind::Batch => (sgn(stats(&self.series, 1).m), "best Δ".into()),
            Kind::State => (if self.board.cards.iter().any(|c| c.id == "mc" && c.ask) { "!".into() } else { "ok".into() }, "state".into()),
        };
        div()
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(mono(num, 18., FG).font_weight(FontWeight::MEDIUM))
            .child(div().text_size(px(11.)).text_color(c(MUTE)).whitespace_nowrap().child(label))
            .into_any_element()
    }

    // ------------------------------------------------------------------ Batch

    /// Batch at S / M / L (PANES.md §4). M and L fill the body: rows share its height,
    /// tracks grow 30 → 56 px, dots 7 → 12 px, the axis comes from the data.
    pub fn render_batch_sz(&self, sz: Sz, w: f32, h: f32, cx: &mut Context<Self>) -> AnyElement {
        let arms: Vec<usize> = (1..ARMS.len()).collect();
        let st: Vec<_> = arms.iter().map(|a| stats(&self.series, *a)).collect();
        let chip = |s: &crate::view_session::Stats| {
            div()
                .h(px(22.))
                .px(px(8.))
                .rounded(px(11.))
                .bg(ca(s.verdict.1, 0.14))
                .text_color(c(s.verdict.1))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .flex()
                .items_center()
                .whitespace_nowrap()
                .child(s.verdict.0)
        };
        if sz == Sz::S {
            return div()
                .absolute()
                .size_full()
                .px(px(12.))
                .py(px(8.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(10.))
                .children(arms.iter().zip(&st).map(|(a, s)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().flex_1().min_w(px(0.)).font_weight(FontWeight::MEDIUM).whitespace_nowrap().overflow_hidden().text_ellipsis().child(ARMS[*a]))
                        .child(mono(sgn(s.m), 12.5, FG))
                        .child(chip(s))
                }))
                .into_any_element();
        }
        // data-driven range, rounded out to 0.02, always including 0 and the MDE
        let mut lo = 0.0f32.min(MDE);
        let mut hi = MDE;
        for s in &st {
            for d in s.d {
                lo = lo.min(d);
                hi = hi.max(d);
            }
            lo = lo.min(s.lo);
            hi = hi.max(s.hi);
        }
        let lo = ((lo - 0.004) / 0.02).floor() * 0.02;
        let hi = ((hi + 0.004) / 0.02).ceil() * 0.02;
        let span = (hi - lo).max(0.02);
        let n_t = (span / 0.02).round() as usize;
        let tstep = if n_t > 7 { 0.04 } else { 0.02 };
        let mut ticks = vec![];
        let mut t = (lo / tstep).ceil() * tstep;
        while t <= hi + 1e-4 {
            ticks.push(t);
            t += tstep;
        }
        let fx = |v: f32| ((v - lo) / span).clamp(0.0, 1.0);
        let large = sz == Sz::L;
        let table_h = if large { 30. + 22. * SEEDS as f32 } else { 0. };
        let caption_h = 34.;
        let rows_h = (h - 26. - caption_h - table_h - 24.).max(60.);
        let row_h = rows_h / arms.len() as f32;
        let track = ((row_h - 28.) * 0.6).clamp(30., 56.);
        let dot = 7. + (track - 30.) / 26. * 5.;
        let name_w = if w > 700. { 110. } else { 76. };
        let right_w = if large { 250. } else if w > 560. { 190. } else { 150. };
        let grid_x = |v: f32| relative(fx(v));
        // the plot column: axis labels at the top, grid lines through every row
        let mut axis = div().relative().h(px(16.)).flex_1().min_w(px(0.));
        // label every tick that has room (about 56 px apart), the grid line goes through anyway
        let plot_w = (w - 32. - name_w - right_w - 28.).max(40.);
        let every = ((56. / (plot_w / ticks.len().max(1) as f32)).ceil() as usize).max(1);
        for (i, v) in ticks.iter().enumerate() {
            if i % every != 0 && v.abs() > 1e-4 {
                continue;
            }
            let label = if v.abs() < 1e-4 { "0".to_string() } else { format!("{}{:.2}", if *v > 0.0 { "+" } else { "−" }, v.abs()) };
            let l = div().absolute().top_0().whitespace_nowrap().child(mono(label, 11., MUTE));
            axis = axis.child(if fx(*v) < 0.05 {
                l.left_0()
            } else if fx(*v) > 0.95 {
                l.right_0()
            } else {
                div().absolute().top_0().left(grid_x(*v)).child(div().absolute().left(px(-30.)).w(px(60.)).flex().justify_center().child(l))
            });
        }
        let mut plot = div().relative().flex_1().min_w(px(0.)).flex().flex_col();
        for v in &ticks {
            let zero = v.abs() < 1e-4;
            plot = plot.child(div().absolute().top_0().bottom_0().left(grid_x(*v)).w(px(1.)).bg(if zero { c(LINE) } else { ca(LINE, 0.45) }));
        }
        plot = plot.child(div().absolute().top_0().bottom_0().left(grid_x(MDE)).w(px(1.)).border_l_1().border_dashed().border_color(c(C2)));
        let mut names = div().w(px(name_w)).flex_none().flex().flex_col();
        let mut rights = div().w(px(right_w)).flex_none().flex().flex_col();
        let hover = self.batch_hover;
        for (k, (a, s)) in arms.iter().zip(&st).enumerate() {
            let a = *a;
            names = names.child(div().flex_1().flex().items_center().font_weight(FontWeight::MEDIUM).whitespace_nowrap().overflow_hidden().text_ellipsis().child(ARMS[a]));
            let mut tr = div()
                .relative()
                .h(px(track))
                .child(
                    div()
                        .absolute()
                        .top(px(track / 2. - track * 0.1))
                        .h(px(track * 0.2))
                        .left(grid_x(s.lo))
                        .w(relative((fx(s.hi) - fx(s.lo)).max(0.0)))
                        .rounded(px(track * 0.1))
                        .bg(ca(FG, 0.16)),
                );
            for (i, d) in s.d.iter().enumerate() {
                let on = hover == Some((a, i));
                let d = {
                    let now = web_time::Instant::now();
                    let mut m = self.bdots.borrow_mut();
                    let an = m.entry((0, a, i)).or_insert_with(|| crate::motion::Anim::new(*d));
                    if an.target() != *d {
                        an.to(*d, now, crate::motion::T_SPLIT, crate::motion::Ease::Spring);
                    }
                    if an.active(now) {
                        self.sz_anim.set(true);
                    }
                    &an.get(now)
                };
                let key = format!("bdot-{a}-{i}");
                tr = tr.child(
                    div()
                        .id(SharedString::from(key))
                        .absolute()
                        .top(px(track / 2. - dot / 2.))
                        .left(grid_x(*d))
                        .ml(px(-dot / 2.))
                        .size(px(dot))
                        .rounded(px(dot / 2.))
                        .bg(ca(C2, if on { 1.0 } else { 0.85 }))
                        .when(on, |e| e.border_2().border_color(c(FG)))
                        .when(large, |e| {
                            e.on_hover(cx.listener(move |s, hov: &bool, _, cx| {
                                let v = if *hov { Some((a, i)) } else if s.batch_hover == Some((a, i)) { None } else { s.batch_hover };
                                if v != s.batch_hover {
                                    s.batch_hover = v;
                                    cx.notify();
                                }
                            }))
                        }),
                );
                if on {
                    tr = tr.child(
                        div()
                            .absolute()
                            .top(px(track / 2. - dot / 2. - 30.))
                            .left(grid_x(*d))
                            .ml(px(-55.))
                            .w(px(110.))
                            .flex()
                            .justify_center()
                            .child(div().px(px(8.)).py(px(3.)).rounded(px(6.)).bg(c(FG)).text_color(c(BG)).text_size(px(11.5)).font_family(MONO).whitespace_nowrap().child(format!("seed {} · {}", i + 1, sgn(*d)))),
                    );
                }
            }
            tr = tr.child(div().absolute().top(px(track * 0.2)).h(px(track * 0.6)).left(grid_x(s.m)).ml(px(-1.5)).w(px(3.)).rounded(px(2.)).bg(c(FG)));
            plot = plot.child(div().flex_1().flex().flex_col().justify_center().child(tr)).when(k + 1 < arms.len(), |p| p);
            let running = len(a) < N;
            let nums = div().mt(px(4.)).child(mono(format!("{}  [{}, {}]", sgn(s.m), sgn(s.lo), sgn(s.hi)), 11., MUTE));
            let mut rv = div().flex().flex_col().items_end().child(div().flex().items_center().gap(px(8.)).child(chip(s)));
            if large && running {
                let f = len(a) as f32 / N as f32;
                let eta = ((N - len(a)) as f32 / N as f32 * 200.0 * 0.7).round();
                rv = div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().w(px(60.)).h(px(4.)).rounded(px(2.)).bg(ca(FG, 0.08)).child(div().h_full().w(relative(f)).rounded(px(2.)).bg(c(RUN))))
                            .child(mono(format!("{:.0}% · ~{eta} min", f * 100.), 11., MUTE))
                            .child(chip(s)),
                    );
            }
            rights = rights.child(div().flex_1().flex().flex_col().justify_center().items_end().child(rv.child(nums)));
        }
        let body = div()
            .flex()
            .gap(px(14.))
            .flex_1()
            .min_h(px(0.))
            .child(names)
            .child(plot)
            .child(rights);
        let head = div().flex().gap(px(14.)).child(div().w(px(name_w)).flex_none()).child(axis).child(div().w(px(right_w)).flex_none());
        let caption = div()
            .flex()
            .gap(px(14.))
            .child(div().w(px(name_w)).flex_none())
            .child(div().flex_1().min_w(px(0.)).text_size(px(11.)).line_height(px(16.)).text_color(c(MUTE)).child("Difference from control, each dot one seed. Dashed line: smallest gain worth having."))
            .child(div().w(px(right_w)).flex_none());
        let mut col = div().absolute().size_full().pt(px(8.)).px(px(16.)).pb(px(10.)).flex().flex_col().gap(px(6.)).child(head).child(body);
        if large {
            // seed table: seed, control score, then each arm's score and Δ; best and worst Δ tinted
            let mut all: Vec<f32> = st.iter().flat_map(|s| s.d).collect();
            all.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let (worst, best) = (all[0], all[all.len() - 1]);
            let cell = |s: String, wd: f32, col: u32, bg: Option<u32>| {
                div().w(px(wd)).h(px(22.)).px(px(6.)).flex().items_center().justify_end().rounded(px(5.)).when_some(bg, |d, b| d.bg(ca(b, 0.16))).child(mono(s, 11.5, col))
            };
            let mut hdr = div().flex().h(px(24.)).items_center().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTE));
            hdr = hdr.child(div().w(px(60.)).child("SEED")).child(div().w(px(90.)).flex().justify_end().px(px(6.)).child("CONTROL"));
            for a in &arms {
                hdr = hdr.child(div().w(px(90.)).flex().justify_end().px(px(6.)).child(ARMS[*a].to_uppercase())).child(div().w(px(80.)).flex().justify_end().px(px(6.)).child("Δ"));
            }
            let mut tbl = div().flex().flex_col().pt(px(6.)).border_t_1().border_color(c(LINE)).child(hdr);
            for i in 0..SEEDS {
                let mut r = div().flex().items_center().child(div().w(px(60.)).child(mono(format!("s{}", i + 1), 11.5, MUTE))).child(cell(format!("{:.3}", self.series.score(0, i)), 90., FG, None));
                for (k, a) in arms.iter().enumerate() {
                    let d = st[k].d[i];
                    let tint = if d == best { Some(OK) } else if d == worst { Some(BAD) } else { None };
                    r = r.child(cell(format!("{:.3}", self.series.score(*a, i)), 90., FG, None)).child(cell(sgn(d), 80., if tint.is_some() { FG } else { MUTE }, tint));
                }
                tbl = tbl.child(r);
            }
            col = col.child(tbl);
        }
        col.child(caption).into_any_element()
    }

    // ------------------------------------------------------------------ Runs

    /// Runs at S (dot, name, value) and L (a table grouped by arm, sortable).
    pub fn render_runs_sz(&self, id: PaneId, machine: usize, sz: Sz, cx: &mut Context<Self>) -> AnyElement {
        let rows = &self.runs[machine];
        let sel = self.panes.sel;
        let pick = |arm: Option<(usize, usize)>| {
            move |s: &mut Shell, _: &gpui::MouseDownEvent, _: &mut gpui::Window, cx: &mut Context<Shell>| {
                if let Some((a, seed)) = arm {
                    s.input();
                    if a != 0 {
                        s.panes.sel.0 = a;
                    }
                    s.panes.sel.1 = seed;
                    cx.notify();
                }
            }
        };
        if sz == Sz::S {
            let items = rows.iter().enumerate().map(|(i, r)| {
                div()
                    .id(SharedString::from(format!("rr-{id}-{i}")))
                    .flex_none()
                    .h(px(26.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .hover(|s| s.bg(ca(FG, 0.06)))
                    .when(r.arm == Some(sel), |d| d.bg(ca(FG, 0.11)))
                    .on_mouse_down(MouseButton::Left, cx.listener(pick(r.arm)))
                    .child(div().size(px(7.)).rounded(px(4.)).bg(c(r.status)))
                    .child(div().flex_1().min_w(px(0.)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(r.name.clone()))
                    .child(mono(format!("{:.3}", r.value), 12., MUTE))
            });
            return div().id(SharedString::from(format!("runs-{id}"))).absolute().size_full().overflow_y_scroll().px(px(6.)).py(px(2.)).flex().flex_col().children(items).into_any_element();
        }
        // L: grouped by arm, a header per group with the arm's mean, sortable columns
        let split = |n: &str| -> (String, String) {
            match n.rsplit_once("-s") {
                Some((a, s)) if s.chars().all(|c| c.is_ascii_digit()) => (a.to_string(), s.to_string()),
                _ => (n.to_string(), "—".into()),
            }
        };
        let mut groups: Vec<(String, Vec<usize>)> = vec![];
        for (i, r) in rows.iter().enumerate() {
            let (a, _) = split(&r.name);
            match groups.iter_mut().find(|g| g.0 == a) {
                Some(g) => g.1.push(i),
                None => groups.push((a, vec![i])),
            }
        }
        let (col, desc) = self.runs_sort;
        let delta = |i: usize| -> Option<f32> {
            let r = &rows[i];
            r.arm.filter(|a| a.0 != 0).map(|(a, s)| self.series.score(a, s) - self.series.score(0, s))
        };
        for g in &mut groups {
            g.1.sort_by(|a, b| {
                let o = match col {
                    1 => rows[*a].name.cmp(&rows[*b].name),
                    2 => rows[*a].value.partial_cmp(&rows[*b].value).unwrap(),
                    3 => delta(*a).unwrap_or(f32::MIN).partial_cmp(&delta(*b).unwrap_or(f32::MIN)).unwrap(),
                    _ => std::cmp::Ordering::Equal,
                };
                if desc { o.reverse() } else { o }
            });
        }
        const CW: [f32; 9] = [22., 0., 90., 50., 110., 90., 66., 76., 70.];
        let heads = ["", "NAME", "ARM", "SEED", "STEP", "PROGRESS", "VALUE", "Δ CTRL", "ETA"];
        let mut hdr = div().flex_none().h(px(28.)).px(px(8.)).flex().items_center().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTE)).border_b_1().border_color(c(LINE));
        for (k, h) in heads.iter().enumerate() {
            let sort_col = match k {
                1 => 1,
                6 => 2,
                7 => 3,
                _ => 0,
            };
            let mut cell = div().id(SharedString::from(format!("rh-{id}-{k}"))).flex().items_center().gap(px(4.)).when(k == 1, |d| d.flex_1().min_w(px(0.))).when(k != 1, |d| d.w(px(CW[k])).flex_none()).when(k >= 6, |d| d.justify_end()).child(*h);
            if sort_col > 0 {
                cell = cell
                    .cursor_pointer()
                    .hover(|s| s.text_color(c(FG)))
                    .when(col == sort_col, |d| d.text_color(c(FG)).child(if desc { "↓" } else { "↑" }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            s.input();
                            s.runs_sort = if s.runs_sort.0 == sort_col { (sort_col, !s.runs_sort.1) } else { (sort_col, true) };
                            cx.notify();
                        }),
                    );
            }
            hdr = hdr.child(cell);
        }
        let mut list = div().id(SharedString::from(format!("runs-{id}"))).flex_1().min_h(px(0.)).overflow_y_scroll().track_scroll(&self.runs_scroll).flex().flex_col().px(px(2.));
        for (g, idx) in &groups {
            let mean = idx.iter().map(|i| rows[*i].value).sum::<f32>() / idx.len() as f32;
            list = list.child(
                div()
                    .flex_none()
                    .h(px(28.))
                    .mt(px(4.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(MUTE))
                    .child(g.to_uppercase())
                    .child(div().flex_1().h(px(1.)).bg(c(LINE)))
                    .child(mono(format!("mean {mean:.3}"), 11.5, FG)),
            );
            for i in idx {
                let r = &rows[*i];
                let (a, sd) = split(&r.name);
                let total = if machine == 0 { N } else { 200_000 };
                let step = (r.progress * total as f32) as f64;
                let d = delta(*i);
                let eta = if r.progress >= 1.0 { "done".to_string() } else { format!("~{:.0} min", (1.0 - r.progress) * 140.) };
                let is_sel = r.arm == Some(sel);
                list = list.child(
                    div()
                        .id(SharedString::from(format!("rr-{id}-{i}")))
                        .flex_none()
                        .h(px(30.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .hover(|s| s.bg(ca(FG, 0.06)))
                        .when(is_sel, |d| d.bg(ca(FG, 0.11)))
                        .on_mouse_down(MouseButton::Left, cx.listener(pick(r.arm)))
                        .child(div().w(px(CW[0])).flex_none().child(div().size(px(7.)).rounded(px(4.)).bg(c(r.status))))
                        .child(div().flex_1().min_w(px(0.)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(r.name.clone()))
                        .child(div().w(px(CW[2])).flex_none().text_color(c(MUTE)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(a))
                        .child(div().w(px(CW[3])).flex_none().child(mono(sd, 12., MUTE)))
                        .child(div().w(px(CW[4])).flex_none().child(mono(format!("{} / {}", chart::fmt_count(step), chart::fmt_count(total as f64)), 12., MUTE)))
                        .child(div().w(px(CW[5])).flex_none().pr(px(14.)).child(div().h(px(3.)).rounded(px(2.)).bg(ca(FG, 0.08)).child(div().h_full().w(relative(r.progress)).bg(ca(FG, 0.55)))))
                        .child(div().w(px(CW[6])).flex_none().flex().justify_end().child(mono(format!("{:.3}", r.value), 12., FG)))
                        .child(div().w(px(CW[7])).flex_none().flex().justify_end().child(mono(d.map(sgn).unwrap_or("—".into()), 12., d.map(|d| if d > 0.0 { OK } else { MUTE }).unwrap_or(MUTE))))
                        .child(div().w(px(CW[8])).flex_none().flex().justify_end().child(mono(eta, 12., MUTE))),
                );
            }
        }
        div().absolute().size_full().px(px(6.)).pb(px(6.)).flex().flex_col().child(hdr).child(list).into_any_element()
    }

    // ------------------------------------------------------------------ Health

    /// Health at S: the ring plus one line per other metric.
    pub fn render_health_s(&self, machine: usize, h: f32) -> AnyElement {
        let m = &self.machines[machine];
        let h0 = &m.m[0];
        let hf = (h0.val / h0.max).min(1.0);
        let d = (h - 24.).clamp(56., 84.);
        div()
            .absolute()
            .size_full()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(14.))
            .child(
                div()
                    .relative()
                    .size(px(d))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(div().absolute().top_0().left_0().child(ring(hf, data::lvl(hf, h0.name), LINE, d)))
                    .child(mono(format!("{}{}", h0.val, if h0.unit == "%" { "%" } else { "" }), 15., FG).font_weight(FontWeight::SEMIBOLD))
                    .child(div().text_size(px(10.)).text_color(c(MUTE)).child(h0.name)),
            )
            .child(div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(6.)).children(m.m.iter().skip(1).map(|x| {
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.))
                    .child(div().flex_1().min_w(px(0.)).text_size(px(12.)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(x.name))
                    .child(mono(format!("{}", x.val), 13., FG))
                    .child(div().text_size(px(10.5)).text_color(c(MUTE)).child(x.unit))
            })))
            .into_any_element()
    }

    /// Health at L: a bigger ring, wide sparklines with min/max, up to 8 top jobs with memory, disk and uptime.
    pub fn render_health_l(&self, machine: usize, h: f32) -> AnyElement {
        let m = &self.machines[machine];
        let h0 = &m.m[0];
        let hf = (h0.val / h0.max).min(1.0);
        // sizes follow the body so the pane stays full: taller sparklines and ring as it grows
        let jobs_h = 40. + 28. * m.procs.len().min(8) as f32;
        let spark_h = ((h - 60. - jobs_h - 40. - m.m.len() as f32 * 40.) / m.m.len() as f32 - 14.).clamp(36., 130.);
        let ring_d = (h * 0.32).clamp(150., 260.);
        // L also charts the ring's own metric over time
        let rows = (0..m.m.len()).map(|i| {
            let x = &m.m[i];
            let f = (x.val / x.max).min(1.0);
            let hist: Vec<f32> = m.hist[i].iter().copied().collect();
            let (mn, mx) = hist.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            div()
                                .w(px(210.))
                                .flex_none()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(13.5)).font_weight(FontWeight::MEDIUM).child(x.name))
                                .child(div().text_size(px(12.)).text_color(c(MUTE)).whitespace_nowrap().overflow_hidden().text_ellipsis().child((x.detail)(x.val))),
                        )
                        .child(div().relative().flex_1().min_w(px(80.)).h(px(spark_h)).child(sparkline(hist.clone(), C3, 1.5).size_full()))
                        .child(
                            div()
                                .w(px(92.))
                                .flex_none()
                                .flex()
                                .flex_col()
                                .items_end()
                                .child(mono(format!("max {mx:.0}"), 10.5, MUTE))
                                .child(mono(format!("min {mn:.0}"), 10.5, MUTE))
                                .child(div().text_size(px(10.)).text_color(c(MUTE)).child("last 30 min")),
                        )
                        .child(div().w(px(84.)).flex_none().flex().justify_end().items_baseline().child(mono(format!("{}", x.val), 18., FG).font_weight(FontWeight::MEDIUM)).child(div().ml(px(2.)).text_size(px(11.)).text_color(c(MUTE)).child(x.unit))),
                )
                .child(div().h(px(3.)).w_full().rounded(px(2.)).bg(ca(FG, 0.06)).child(div().h_full().w(relative(f)).rounded(px(2.)).bg(c(data::lvl(f, x.name)))))
        });
        let cpu = h0.name.contains("CPU");
        let jobs = m.procs.iter().take(8).map(|(n, wh, p)| {
            let mem = m.mt as f32 * p / 100. * 0.45;
            div()
                .h(px(28.))
                .flex()
                .items_center()
                .gap(px(12.))
                .text_size(px(12.5))
                .child(div().size(px(7.)).rounded(px(4.)).bg(c(if *p > 5.0 { RUN } else { OK })))
                .child(div().w(px(200.)).font_family(MONO).whitespace_nowrap().overflow_hidden().text_ellipsis().child(*n))
                .child(div().flex_1().min_w(px(0.)).text_color(c(MUTE)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(*wh))
                .child(div().w(px(90.)).flex().justify_end().child(mono(format!("{mem:.1} GB"), 12., MUTE)))
                .child(div().w(px(120.)).h(px(4.)).rounded(px(2.)).bg(ca(FG, 0.06)).child(div().h_full().w(relative(p / 100.0)).rounded(px(2.)).bg(c(C3))))
                .child(div().w(px(48.)).flex().justify_end().child(mono(format!("{p}%"), 12., MUTE)))
        });
        let colhead = |t: &'static str| div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTE)).child(t);
        div()
            .absolute()
            .size_full()
            .px(px(22.))
            .pt(px(10.))
            .pb(px(10.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(30.))
                    .child(
                        div()
                            .relative()
                            .size(px(ring_d))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .child(div().absolute().top_0().left_0().child(ring(hf, data::lvl(hf, h0.name), LINE, ring_d)))
                            .child(div().flex().items_baseline().child(mono(format!("{}", h0.val), ring_d * 0.25, FG).font_weight(FontWeight::SEMIBOLD)).child(div().ml(px(2.)).text_size(px(15.)).text_color(c(MUTE)).child(h0.unit)))
                            .child(div().mt(px(4.)).text_size(px(13.)).text_color(c(MUTE)).child(h0.name)),
                    )
                    .child(div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(14.)).children(rows)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .mb(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(colhead(if cpu { "TOP JOBS · SHARE OF CPU" } else { "TOP JOBS · SHARE OF GPU" }))
                            .child(div().flex_1().h(px(1.)).bg(c(LINE)))
                            .child(colhead("MEMORY")),
                    )
                    .children(jobs),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.5))
                    .text_color(c(MUTE))
                    .whitespace_nowrap()
                    .child(div().size(px(7.)).rounded(px(4.)).bg(c(OK)))
                    .child(format!("Healthy · {}", m.jobs))
                    .child(div().text_color(c(LINE)).child("·"))
                    .child(format!("disk {:.0}% used", m.disk))
                    .child(div().text_color(c(LINE)).child("·"))
                    .child(format!("up {}", m.up))
                    .child(div().flex_1())
                    .child(mono(format!("{} · {}", h0.name, (h0.detail)(h0.val)), 12., MUTE)),
            )
            .into_any_element()
    }

    // ------------------------------------------------------------------ State

    /// State at S: the headline at 15 px and a "Needs you" chip that opens the ask as a popover.
    pub fn render_state_s(&self, id: PaneId, cx: &mut Context<Self>) -> AnyElement {
        let s2 = stats(&self.series, 1);
        let ask = self.board.cards.iter().any(|c| c.id == "mc" && c.ask);
        let open = self.state_pop == Some(id) && ask;
        let mut el = div()
            .absolute()
            .size_full()
            .px(px(12.))
            .py(px(8.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(8.))
            .child(div().text_size(px(15.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(format!("carry2x is ahead of control by {}.", crate::view_session::f3(s2.m))));
        if ask {
            let key = format!("needs-{id}");
            el = el.child(
                div().flex().child(
                    div()
                        .id(SharedString::from(key.clone()))
                        .h(px(22.))
                        .px(px(9.))
                        .rounded(px(11.))
                        .bg(ca(WAIT, 0.16))
                        .text_color(c(WAIT))
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.input();
                                s.state_pop = if s.state_pop == Some(id) { None } else { Some(id) };
                                cx.notify();
                            }),
                        )
                        .child(icon(Icon::Msg, 12., c(WAIT)))
                        .child("Needs you")
                        .child(rec(&self.hits, key)),
                ),
            );
        }
        if open {
            el = el.child(
                div()
                    .absolute()
                    .left(px(10.))
                    .right(px(10.))
                    .bottom(px(6.))
                    .p(px(10.))
                    .rounded(px(10.))
                    .bg(c(PANE))
                    .border_1()
                    .border_color(mix(LINE, WAIT, 0.45))
                    .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.35), offset: gpui::point(px(0.), px(6.)), blur_radius: px(18.), spread_radius: px(0.), inset: false }])
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().font_weight(FontWeight::MEDIUM).child("Batch cap reached. Continue?"))
                    .child(self.ask_buttons(cx)),
            );
        }
        el.into_any_element()
    }

    pub fn ask_buttons(&self, cx: &mut Context<Self>) -> gpui::Div {
        let btn = |key: &'static str, label: &'static str, blue: bool, cx: &mut Context<Self>| {
            div()
                .id(key)
                .relative()
                .h(px(26.))
                .px(px(10.))
                .rounded(px(7.))
                .border_1()
                .flex()
                .items_center()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .when(blue, |d| d.bg(c(WAIT)).border_color(c(WAIT)).text_color(c(BG)))
                .when(!blue, |d| d.border_color(c(LINE)).hover(|s| s.bg(ca(FG, 0.06))))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, _, cx| {
                    s.input();
                    s.state_pop = None;
                    s.answer_ask(blue, cx);
                }))
                .child(label)
                .child(rec(&self.hits, key.to_string()))
        };
        div().flex().gap(px(6.)).child(btn("ask-continue", "Continue", true, cx)).child(btn("ask-stop", "Stop here", false, cx))
    }

    /// State at L: the M layout plus a timeline of the loop's last events and the ask's full text.
    pub fn render_state_l(&self, cx: &mut Context<Self>) -> AnyElement {
        let ask = self.board.cards.iter().any(|c| c.id == "mc" && c.ask);
        let ev: Vec<(&str, &str, u32)> = {
            let mut v = vec![
                ("09:12", "Batch b03 started: control, carry2x, carry4x × 5 seeds", MUTE),
                ("10:40", "control and carry2x finished 1M steps", OK),
                ("10:41", "carry2x: Better than control (CI above 0)", OK),
                ("11:05", "carry4x at 75 %", RUN),
            ];
            if ask {
                v.push(("11:06", "Gate reached: batch cap of 15 runs. Waiting for Owen", WAIT));
            } else {
                v.push(("11:06", "Gate reached: batch cap of 15 runs", WAIT));
                v.push(("11:08", "Owen answered", OK));
            }
            v
        };
        // the M headline, larger, without M's ask box (the full ask is on the right)
        let s2 = stats(&self.series, 1);
        let head = "carry2x is ahead of control by ".to_string();
        let num = crate::view_session::f3(s2.m);
        let hl = gpui::StyledText::new(format!("{head}{num}.")).with_highlights(vec![(head.len()..head.len() + num.len(), gpui::HighlightStyle { color: Some(c(OK)), ..Default::default() })]);
        let top = div()
            .px(px(20.))
            .pt(px(18.))
            .pb(px(18.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_size(px(26.)).line_height(px(32.)).font_weight(FontWeight::MEDIUM).child(hl))
            .child(div().text_size(px(14.)).text_color(c(MUTE)).child(format!("carry4x is {}% done, about {} min left.", len(2) * 100 / N, ((N - len(2)) as f32 / N as f32 * 200.0 * 0.7).round())));
        let arms_prog = div()
            .mt(px(22.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().mb(px(6.)).flex().items_center().gap(px(10.)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTE)).child("ARMS").child(div().flex_1().h(px(1.)).bg(c(LINE))))
            .children((0..ARMS.len()).map(|a| {
                let f = len(a) as f32 / N as f32;
                div()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(div().w(px(90.)).text_size(px(13.5)).font_weight(FontWeight::MEDIUM).child(ARMS[a]))
                    .child(div().flex_1().h(px(6.)).rounded(px(3.)).bg(ca(FG, 0.08)).child(div().h_full().w(relative(f)).rounded(px(3.)).bg(c(if f < 1.0 { RUN } else { OK }))))
                    .child(mono(format!("{:.0}% · {} seeds", f * 100., SEEDS), 12., MUTE).w(px(120.)).flex().justify_end())
            }));
        let timeline = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().mb(px(6.)).flex().items_center().gap(px(10.)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTE)).child("LOOP EVENTS").child(div().flex_1().h(px(1.)).bg(c(LINE))))
            .children(ev.into_iter().map(|(t, s, col)| {
                div()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(mono(t, 12.5, MUTE).w(px(48.)))
                    .child(div().size(px(9.)).rounded(px(5.)).bg(c(col)))
                    .child(div().text_size(px(14.)).child(s))
            }));
        let explain = ask.then(|| {
            div()
                .w(px(380.))
                .flex_none()
                .p(px(16.))
                .rounded(px(12.))
                .border_1()
                .border_color(mix(LINE, WAIT, 0.45))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().flex().items_center().gap(px(8.)).font_weight(FontWeight::MEDIUM).child(icon(Icon::Msg, 16., c(WAIT))).child("Batch cap reached. Continue?"))
                .child(div().text_size(px(12.5)).line_height(px(18.)).text_color(c(MUTE)).child(
                    "This loop may run 15 runs per batch without asking. b03 used all 15. carry2x already beats control; carry4x needs about 50 more minutes to decide. Continue lets it finish carry4x and start b04 with 5 more seeds. Stop here keeps b03's verdict and frees cthulhu.",
                ))
                .child(self.ask_buttons(cx))
        });
        div()
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .child(top)
            .child(div().flex_1().min_h(px(0.)).px(px(20.)).pb(px(14.)).flex().items_start().gap(px(28.)).child(div().flex_1().min_w(px(0.)).child(timeline).child(arms_prog)).children(explain))
            .into_any_element()
    }

    /// The body of a pane at one class.
    pub fn render_kind_at(&self, id: PaneId, focused: bool, sz: Sz, w: f32, h: f32, cx: &mut Context<Self>) -> AnyElement {
        let p = &self.panes.panes[&id];
        #[cfg(not(target_family = "wasm"))]
        if let Some(live) = &self.live {
            match p.kind {
                Kind::Health => {
                    let model = &live.read(cx).model;
                    let mut d = div().p(px(16.)).flex().flex_col().gap(px(12.));
                    let Some(sys) = &model.sys else { return d.child("Waiting for a system sample").into_any_element() };
                    for (name, value, unit) in [("GPU",sys.gpu_util,"%"), ("CPU",sys.cpu_pct,"%"), ("Memory",sys.ram_used_gb," GB"),
                        ("GPU temperature",sys.gpu_temp_c," °C"), ("Power",sys.gpu_power_w," W"), ("Free disk",sys.disk_free_gb," GB")] {
                        if let Some(v) = value {
                            d = d.child(div().flex().justify_between().child(name).child(div().font_family(MONO).child(format!("{v:.1}{unit}"))));
                        }
                    }
                    return d.into_any_element();
                }
                #[cfg(target_os = "macos")]
                Kind::Term if self.terminal.is_some() => return self.terminal.as_ref().unwrap().view(focused,w,h,cx),
                Kind::Chart | Kind::Runs => {}
                _ => return div().p(px(16.)).child("Unavailable in this workspace").into_any_element(),
            }
        }
        #[cfg(not(target_family = "wasm"))]
        if p.kind == Kind::Chart && self.is_live() {
            return self.render_chart_live(id, p.machine, cx);
        }
        let src = self.run_src(id);
        if is_run_kind(p.kind) && matches!(src, RunSrc::NoRuns(_) | RunSrc::Pick(_)) {
            return self.empty_state(id, src, cx);
        }
        match (p.kind, sz) {
            (Kind::Health, Sz::S) => self.render_health_s(p.machine, h),
            (Kind::Health, Sz::L) => self.render_health_l(p.machine, h),
            (Kind::Health, _) => self.render_health(p.machine, w).into_any_element(),
            (Kind::Runs, _) if self.is_live() => self.render_runs_live(id, p.machine, cx),
            (Kind::Runs, Sz::M) => self.render_runs(id, p.machine, cx),
            (Kind::Runs, _) if self.runs[p.machine].is_empty() => self.render_runs(id, p.machine, cx),
            (Kind::Runs, _) => self.render_runs_sz(id, p.machine, sz, cx),
            (Kind::Chart, _) => self.render_chart(id, sz, src.run(self.panes.sel).unwrap_or(self.panes.sel), cx).into_any_element(),
            (Kind::Btop, _) => self.render_btop(p.machine, w, h, sz),
            (Kind::Term, _) => self.render_term(id, focused, h),
            (Kind::State, Sz::S) => self.render_state_s(id, cx),
            (Kind::State, Sz::L) => self.render_state_l(cx),
            (Kind::State, _) => self.render_state(cx),
            (Kind::Batch, _) => self.render_batch_sz(sz, w, h, cx),
        }
    }

    /// PANES.md §1: the pane body at its class, crossfading over `fast` when the class changes.
    pub(crate) fn render_kind(&self, id: PaneId, focused: bool, cx: &mut Context<Self>) -> AnyElement {
        let body = self.bounds.borrow().get(&BKey::Body(id)).copied();
        let Some(b) = body else { return self.render_kind_at(id, focused, Sz::M, 400., 300., cx) };
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        if !self.is_live() && (w < 200. || h < 120. - 32.) && self.panes.panes[&id].kind != Kind::Term {
            return self.render_tiny(id);
        }
        let now = Instant::now();
        let (sz, fade) = self.pane_class(id, w, h, now);
        match fade {
            None => self.render_kind_at(id, focused, sz, w, h, cx),
            Some((old, p)) => div()
                .absolute()
                .size_full()
                .child(div().id(SharedString::from(format!("szo-{id}"))).absolute().size_full().opacity(1. - p).child(self.render_kind_at(id, focused, old, w, h, cx)))
                .child(div().id(SharedString::from(format!("szn-{id}"))).absolute().size_full().opacity(p).child(self.render_kind_at(id, focused, sz, w, h, cx)))
                .into_any_element(),
        }
    }
}
