//! Panes view: machine sections side by side, each with a header and a split tree.
//!
//! The tree is laid out by GPUI's flexbox: every node is a flex item with
//! `flex-basis: 0` and an animated `flex-grow`, as in the mockup. What GPUI
//! cannot do is animate a *rect*: zoom needs the pane's slot rect, so every
//! pane records its bounds during prepaint (`rec`) and the zoomed pane is drawn
//! absolutely on top of its area, from last frame's slot rect to the area rect.

use crate::motion::lerp;
use crate::panes::{Kind, Node, NodeT, PaneId};
use crate::shell::{BKey, DvDrag, Shell};
use crate::theme::*;
use crate::widgets::rec;
use gpui::{AnyElement, Bounds, Context, FontWeight, MouseButton, MouseDownEvent, Pixels, SharedString, div, prelude::*, px};
use web_time::Instant;

pub fn find_node(n: &mut Node, id: u32) -> Option<&mut Node> {
    if n.id == id {
        return Some(n);
    }
    if let NodeT::Split { kids, .. } = &mut n.t {
        for k in kids {
            if let Some(x) = find_node(k, id) {
                return Some(x);
            }
        }
    }
    None
}

/// Per-frame values needed while walking one section's tree.
pub(crate) struct Ctx {
    now: Instant,
    sec: usize,
    zoom_pane: Option<PaneId>,
    others: f32,
    /// the quick look's pane: not in any tree, so no tools and no focus change
    float: bool,
}

impl Shell {
    pub(crate) fn render_panes(&self, now: Instant, _animating: &mut bool, cx: &mut Context<Self>) -> impl IntoElement {
        // NAR-02: ≤ 760 px wide, each section is at least 86vw and the row scrolls sideways
        let narrow = self.viewport.0 <= 760.;
        // Same test as the open-a-pane routing, so the button shows exactly when it is needed.
        if self.panes.visible().is_empty() {
            #[cfg(target_os = "macos")]
            if self.is_live() { return self.launcher(cx); }
            return self.render_no_panes(cx).into_any_element();
        }
        let mut row = div().size_full().flex().flex_row().gap(px(10.));
        if narrow {
            row = row.ml(px(-self.sec_sx));
        }
        for i in 0..self.panes.sections.len() {
            if self.panes.sections[i].ws.is_none() {
                let sec = self.render_section(i, now, cx);
                row = row.child(if narrow { div().flex_none().w(px(self.viewport.0 * 0.86)).h_full().flex().child(sec).into_any_element() } else { sec });
            }
        }
        let row = if narrow {
            let n = self.panes.sections.iter().filter(|s| s.ws.is_none()).count() as f32;
            let max = (n * (self.viewport.0 * 0.86 + 10.) + 36. - self.viewport.0 + 20.).max(0.);
            row.on_scroll_wheel(cx.listener(move |s, ev: &gpui::ScrollWheelEvent, _, cx| {
                let d = ev.delta.pixel_delta(px(18.));
                // horizontal wheel, or shift + vertical wheel
                let dx = if f32::from(d.x).abs() > 0.0 { f32::from(d.x) } else if ev.modifiers.shift { f32::from(d.y) } else { 0.0 };
                if dx != 0.0 {
                    s.sec_sx = (s.sec_sx - dx).clamp(0.0, max);
                    cx.notify();
                }
            }))
        } else {
            row
        };
        let add = div()
            .id("addsec")
            .group("ib")
            .flex_none()
            .w(px(36.))
            .mt(px(34.))
            .rounded(px(12.))
            .border_1()
            .border_dashed()
            .border_color(c(LINE))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(ca(FG, 0.06)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.input();
                    s.open_menu(crate::shell::MenuKind::AddSection, crate::shell::Anchor::Hit("addsec".into()));
                    cx.notify();
                }),
            )
            .child(icon(Icon::Plus, 16., c(MUTE)).group_hover("ib", |s| s.text_color(c(FG))))
            .child(rec(&self.hits, "addsec".to_string()));
        let row = row.when(!self.is_live(), |d| d.child(self.tipped(add, "addsec", "Add a machine section", None, cx)));
        div().size_full().overflow_hidden().child(row).into_any_element()
    }

    /// ADR 0013 decision 1: nothing opens by default. One button and its key.
    fn render_no_panes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let btn = div()
            .id("openpane")
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(14.))
            .py(px(8.))
            .rounded(px(10.))
            .border_1()
            .border_color(c(LINE))
            .bg(c(PANE))
            .text_color(c(FG))
            .text_size(px(13.))
            .cursor_pointer()
            .hover(|s| s.bg(ca(FG, 0.06)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.input();
                    s.open_palette(crate::palette::Picker::NewPane(crate::panes::Dir::Row), "");
                    cx.notify();
                }),
            )
            .child(icon(Icon::Plus, 14., c(FG)))
            .child("Open a pane")
            .child(div().font_family(MONO).text_color(c(MUTE)).child(crate::palette::keys("⌘N")))
            .child(rec(&self.hits, "openpane".to_string()));
        div().size_full().flex().flex_col().gap(px(18.)).items_center().justify_center()
            .child(gpui::img(crate::appicon::app_icon("dark", 104)).size(px(52.)))
            .child(btn)
            .child(div().text_size(px(12.)).text_color(c(MUTE)).child("Runs, charts, health or terminal"))
    }

    fn render_section(&self, i: usize, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let (_, status) = self.connection_label(cx);
        let s = &self.panes.sections[i];
        let m = &self.machines[s.machine];
        let hide = s.hide.get(now).clamp(0.0, 1.0);
        let sid = s.id;
        let head = div()
            .h(px(34.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(4.))
            .whitespace_nowrap()
            .overflow_hidden()
            .child(
                div()
                    .id(SharedString::from(format!("chip-{sid}")))
                    .relative()
                    .h(px(28.))
                    .pl(px(8.))
                    .pr(px(10.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .font_weight(FontWeight::MEDIUM)
                    .hover(|s| s.bg(ca(FG, 0.08)))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            s.open_menu(crate::shell::MenuKind::Section(i), crate::shell::Anchor::Hit(format!("chip-{sid}")));
                            cx.notify();
                        }),
                    )
                    .child(icon(m.icon, 16., c(FG)))
                    .child(m.name)
                    .child(div().size(px(13.)).rounded(px(7.)).bg(ca(status, 0.18)).flex().items_center().justify_center().child(div().size(px(7.)).rounded(px(4.)).bg(c(status))))
                    .child(icon(Icon::Chev, 12., c(MUTE)))
                    .child(rec(&self.bounds, BKey::Chip(sid)))
                    .child(rec(&self.hits, format!("chip-{sid}"))),
            )
            .child(div().font_family(MONO).text_size(px(12.)).text_color(c(MUTE)).font_features(tnum()).child(if self.is_live() { String::new() } else { m.head() }))
            .child(div().flex_1())
            .child({
                // SEC-04: + and × on section hover (opacity 90 ms)
                let act = |key: String, ic: Icon, cx: &mut Context<Self>| {
                    let k2 = key.clone();
                    div()
                        .id(SharedString::from(key.clone()))
                        .size(px(26.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(ca(FG, 0.08)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.motion();
                                let now = Instant::now();
                                if k2.starts_with("sadd") {
                                    if let Some(p) = s.panes.first_pane(i) {
                                        s.panes.split(p, crate::panes::Dir::Row, Kind::Term, now);
                                    }
                                } else if let Err(e) = s.panes.close_section(i, now) {
                                    s.notify_text(e.to_string(), None, std::time::Duration::from_millis(2600), cx);
                                }
                                cx.notify();
                            }),
                        )
                        .child(icon(ic, 14., c(MUTE)).group_hover("ib", |s| s.text_color(c(FG))))
                        .child(rec(&self.hits, key))
                };
                let a = self.tipped(act(format!("sadd-{sid}"), Icon::Plus, cx), &format!("sadd-{sid}"), "Add pane", Some(crate::palette::keys("⌘D")), cx);
                let b = self.tipped(act(format!("sclose-{sid}"), Icon::X, cx), &format!("sclose-{sid}"), format!("Close all panes on {}", crate::data::mname(s.machine)), None, cx);
                div().flex().gap(px(2.)).opacity(0.).group_hover(SharedString::from(format!("sec{sid}")), |s| s.opacity(1.)).child(a).child(b)
            });
        let area = self.render_area(i, now, cx);
        div()
            .group(SharedString::from(format!("sec{sid}")))
            .flex()
            .flex_col()
            .flex_basis(px(0.))
            .flex_grow((s.grow * (1.0 - hide)).max(0.0001))
            .flex_shrink_1()
            .min_w(px(0.))
            .mr(px(-10. * hide))
            .opacity(1.0 - hide)
            .overflow_hidden()
            .when(!self.is_live(), |d| d.child(head))
            .child(area)
            .into_any_element()
    }

    /// One split tree's area (a machine section's, or a session tab's), with the zoomed pane on top.
    pub(crate) fn render_area(&self, i: usize, now: Instant, cx: &mut Context<Self>) -> gpui::Div {
        let s = &self.panes.sections[i];
        let sid = s.id;
        let zoom = self.panes.zoom.as_ref().filter(|z| self.panes.section_of(z.pane) == Some(i));
        let x = Ctx { now, sec: i, zoom_pane: zoom.map(|z| z.pane), others: zoom.map(|z| z.others.get(now)).unwrap_or(1.0), float: false };
        let mut area = div()
            .flex_1()
            .min_h(px(0.))
            .relative()
            .flex()
            .opacity(s.area_op.get(now))
            .child(rec(&self.bounds, BKey::Area(sid)))
            .child(self.render_node(&s.root, &x, true, cx));
        if let Some(z) = zoom {
            let b = self.bounds.borrow();
            let (slot, ar) = (b.get(&BKey::Slot(z.pane)).copied(), b.get(&BKey::Area(sid)).copied());
            drop(b);
            if let Some(ar) = ar {
                let slot = slot.unwrap_or(ar);
                let t = z.rect.get(now);
                let rel = |v: Pixels, o: Pixels| f32::from(v - o);
                let (x0, y0) = (rel(slot.origin.x, ar.origin.x), rel(slot.origin.y, ar.origin.y));
                let (w0, h0) = (f32::from(slot.size.width), f32::from(slot.size.height));
                let (w1, h1) = (f32::from(ar.size.width), f32::from(ar.size.height));
                let pane = self
                    .render_pane(z.pane, &x, cx)
                    .absolute()
                    .left(px(lerp(x0, 0.0, t)))
                    .top(px(lerp(y0, 0.0, t)))
                    .w(px(lerp(w0, w1, t)))
                    .h(px(lerp(h0, h1, t)))
                    .child(rec(&self.bounds, BKey::Zoomed(z.pane)));
                area = area.child(pane);
            }
        }
        area
    }

    /// The quick look's pane (not in any tree).
    pub(crate) fn render_float_pane(&self, id: PaneId, now: Instant, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let x = Ctx { now, sec: usize::MAX, zoom_pane: None, others: 1.0, float: true };
        self.render_pane(id, &x, cx)
    }

    fn render_node(&self, n: &Node, x: &Ctx, root: bool, cx: &mut Context<Self>) -> AnyElement {
        let g = if root { 1.0 } else { n.grow.get(x.now).max(0.0001) };
        match &n.t {
            NodeT::Leaf(p) => {
                let el = if x.zoom_pane == Some(*p) {
                    // the slot stays in the tree (empty) while the pane flies above
                    div().into_any_element()
                } else {
                    self.render_pane(*p, x, cx).into_any_element()
                };
                div()
                    .flex()
                    .flex_basis(px(0.))
                    .flex_grow(g)
                    .flex_shrink_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .child(el)
                    .child(rec(&self.bounds, BKey::Node(n.id)))
                    .child(rec(&self.bounds, BKey::Slot(*p)))
                    .relative()
                    .into_any_element()
            }
            NodeT::Split { dir, kids, dv } => {
                let row = *dir == crate::panes::Dir::Row;
                let dvw = dv.get(x.now).max(0.0);
                let (sec, nid) = (x.sec, n.id);
                let (k0, k1) = (kids[0].id, kids[1].id);
                let gname = SharedString::from(format!("dv{nid}"));
                let divider = div()
                    .id(SharedString::from(format!("dv-{nid}")))
                    .flex_none()
                    .when(row, |d| d.w(px(dvw)).cursor_col_resize())
                    .when(!row, |d| d.h(px(dvw)).cursor_row_resize())
                    .flex()
                    .items_center()
                    .justify_center()
                    .group(gname.clone())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let b = s.bounds.borrow();
                            let (Some(a), Some(bb)) = (b.get(&BKey::Node(k0)).copied(), b.get(&BKey::Node(k1)).copied()) else { return };
                            drop(b);
                            let sz = |r: Bounds<Pixels>| if row { f32::from(r.size.width) } else { f32::from(r.size.height) };
                            let sum = s.panes.sections.get_mut(sec).and_then(|sc| find_node(&mut sc.root, nid)).map(|n| match &n.t {
                                NodeT::Split { kids, .. } => kids[0].grow.target() + kids[1].grow.target(),
                                _ => 2.0,
                            });
                            s.dv_drag = Some(DvDrag {
                                sec,
                                node: nid,
                                row,
                                start: if row { f32::from(ev.position.x) } else { f32::from(ev.position.y) },
                                sa: sz(a),
                                tot: sz(a) + sz(bb),
                                sum: sum.unwrap_or(2.0),
                            });
                            s.input();
                        }),
                    )
                    .child(
                        div()
                            .when(row, |d| d.w(px(2.)).h(px(28.)))
                            .when(!row, |d| d.h(px(2.)).w(px(28.)))
                            .rounded(px(1.))
                            .group_hover(gname, |s| s.bg(c(LINE))),
                    );
                div()
                    .relative()
                    .flex()
                    .when(row, |d| d.flex_row())
                    .when(!row, |d| d.flex_col())
                    .flex_basis(px(0.))
                    .flex_grow(g)
                    .flex_shrink_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .overflow_hidden()
                    .child(self.render_node(&kids[0], x, false, cx))
                    .child(divider)
                    .child(self.render_node(&kids[1], x, false, cx))
                    .child(rec(&self.bounds, BKey::Node(n.id)))
                    .into_any_element()
            }
        }
    }

    fn render_pane(&self, id: PaneId, x: &Ctx, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let now = x.now;
        let p = &self.panes.panes[&id];
        let f = p.focus.get(now).clamp(0.0, 1.0);
        let st = p.stag.get(now);
        let others = if x.zoom_pane.is_some() && x.zoom_pane != Some(id) { x.others } else { 1.0 };
        let op = (p.fade.get(now) * st.clamp(0.0, 1.0) * others).clamp(0.0, 1.0);
        // Fake the 0.97 close scale: GPUI has no transforms on divs, so shrink the box with margins.
        let slot = self.bounds.borrow().get(&BKey::Slot(id)).copied();
        let sc = p.scale.get(now);
        let (mx, my) = slot.map(|b| (f32::from(b.size.width) * (1.0 - sc) / 2.0, f32::from(b.size.height) * (1.0 - sc) / 2.0)).unwrap_or((0.0, 0.0));
        let dim = lerp(self.settings.inactive, 1.0, f);
        let gname = SharedString::from(format!("pane{id}"));
        let title = self.run_title(id, p.kind).unwrap_or_else(|| crate::panes::pane_title(p, self.panes.sel));
        #[cfg(target_os = "macos")]
        let title = match (&self.terminal, p.kind) {
            (Some(session), Kind::Term) => session.title().into(),
            _ => title,
        };
        let kind_icon = match p.kind {
            Kind::Health => Icon::Gauge,
            Kind::Btop | Kind::Term => Icon::Term,
            Kind::Runs => Icon::List,
            Kind::Chart => Icon::Chart,
            Kind::State => Icon::Pulse,
            Kind::Batch => Icon::Grid,
        };
        let tool = |key: &'static str, ic: Icon, cx: &mut Context<Self>| {
            let el = div()
                .id(SharedString::from(format!("{key}-{id}")))
                .relative()
                .w(px(24.))
                .h(px(22.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(c(MUTE))
                .hover(|s| s.bg(ca(FG, 0.08)).text_color(c(FG)))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, _, cx| {
                    s.motion();
                    s.panes.set_focus(id, Instant::now());
                    let now = Instant::now();
                    match key {
                        "btop" | "health" => s.toggle_btop(id),
                        "sr" => {
                            let k = if s.panes.panes.get(&id).is_some_and(|p| p.kind == Kind::Health) { Kind::Runs } else { Kind::Chart };
                            if let Some(t) = s.split_pane(id, crate::panes::Dir::Row, k) {
                                s.notice_api(Some(Icon::Term), t, Some("pane.split".into()), None, cx);
                            }
                        }
                        "sd" => {
                            s.panes.split(id, crate::panes::Dir::Col, Kind::Term, now);
                        }
                        "z" => s.panes.toggle_zoom(now),
                        "c" => s.close(id, cx),
                        _ => {}
                    }
                    cx.notify();
                }))
                .child(icon(ic, 14., ca(MUTE, 1.0)).group_hover("ib", |s| s.text_color(c(FG))))
                .child(rec(&self.hits, format!("{key}-{id}")));
            let (t, k) = match key {
                "btop" => ("Open btop on this machine", None),
                "health" => ("Back to Health", None),
                "sr" => ("Split right", Some("⌘D")),
                "sd" => ("Split down", Some("⇧⌘D")),
                "z" => ("Zoom", Some("⇧⌘↩")),
                _ => ("Close", Some("⌘W")),
            };
            self.tipped(el, &format!("{key}-{id}"), t, k.map(crate::palette::keys), cx)
        };
        // absolute, so hidden tools never take the title's width (a tiny pane keeps its title)
        let mut tools = div().absolute().right(px(6.)).top(px(5.)).pl(px(6.)).rounded(px(7.)).bg(mix(BG, PANE, 0.7 + 0.3 * f)).flex().gap(px(1.)).opacity(0.).group_hover(gname.clone(), |s| s.opacity(1.));
        match p.kind {
            Kind::Health if !self.is_live() => tools = tools.child(tool("btop", Icon::Term, cx)),
            Kind::Btop => tools = tools.child(tool("health", Icon::Gauge, cx)),
            _ => {}
        }
        if !x.float {
            tools = tools.child(tool("sr", Icon::Cols, cx)).child(tool("sd", Icon::Rows, cx)).child(tool("z", Icon::Max, cx)).child(tool("c", Icon::X, cx));
        }
        let bar = div()
            .relative()
            .h(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .opacity(dim)
            .text_color(mix(MUTE, FG, f))
            .child(icon(kind_icon, 14., mix(MUTE, FG, f)))
            .child(div().overflow_hidden().text_ellipsis().child(title))
            .child(tools);
        let body = div()
            .flex_1()
            .min_h(px(0.))
            .relative()
            .overflow_hidden()
            .opacity(dim * p.body.get(now).clamp(0.0, 1.0))
            .child(rec(&self.bounds, BKey::Body(id)))
            .child(self.render_kind(id, f > 0.5, cx));
        div()
            .id(SharedString::from(format!("pane-{id}")))
            .group(gname)
            .relative()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .mx(px(mx))
            .my(px(my))
            .top(px(10. * (1.0 - st)))
            .opacity(op)
            .rounded(px(7.))
            .bg(glass_a(mix(BG, PANE, 0.7 + 0.3 * f), 0.68))
            .border_1()
            .border_color(c(LINE))
            .overflow_hidden()
            .when(glass(), |d| d.child(div().absolute().top_0().left_0().right_0().h(px(1.)).bg(ca(FG, 0.08))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _: &MouseDownEvent, _, cx| {
                    if s.panes.focus != id && s.panes.section_of(id).is_some() {
                        s.motion();
                        s.panes.set_focus(id, Instant::now());
                        cx.notify();
                    }
                }),
            )
            .child(bar)
            .child(body)
    }
}
