//! Menus (`.menu`, `openMenu`, NTC-05/06): the section chip menu, the add-section
//! menu and the machine-bar + menu. side fill, line border, radius 12, padding 5,
//! 18 px icons, title, optional sub and status dot, separators; opens from
//! opacity 0, −4 px and scale .98 over `fast`.

use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum MAct {
    /// switch section `si` to machine `m`
    SetMachine(usize, usize),
    /// add a [Health, Terminal] section for machine `m`
    AddSection(usize),
    /// focus machine `m` (the machine-bar + menu)
    Focus(usize),
    AddMachine,
    ChangeIcon(usize),
}

pub(super) struct MItem {
    pub icon: &'static str,
    pub title: String,
    pub sub: String,
    pub dot: bool,
    pub sep: bool,
    pub act: MAct,
}

pub(super) struct Menu {
    pub anchor: Rect,
    pub items: Vec<MItem>,
    pub t0: f64,
    /// which section's chip opened it (for the chip's hover fill)
    pub chip: Option<usize>,
}

impl App {
    /// The mockup's `machineItems`: every machine, then "Add machine…" (and "Change icon…").
    pub(super) fn machine_items(&self, act: impl Fn(usize) -> MAct, icon_for: Option<usize>) -> Vec<MItem> {
        let mut v: Vec<MItem> = self.panes.ms.iter().enumerate().map(|(i, m)| MItem { icon: m.icon, title: m.key.to_string(), sub: m.sub.to_string(), dot: true, sep: false, act: act(i) }).collect();
        v.push(MItem { icon: "plus", title: "Add machine…".into(), sub: "SSH or Tailscale, with launch permission".into(), dot: false, sep: true, act: MAct::AddMachine });
        if let Some(m) = icon_for {
            v.push(MItem { icon: "palette", title: "Change icon…".into(), sub: format!("For {}", self.panes.ms[m].key), dot: false, sep: false, act: MAct::ChangeIcon(m) });
        }
        v
    }

    pub(super) fn open_menu(&mut self, anchor: Rect, items: Vec<MItem>, chip: Option<usize>, now: f64) {
        self.menu = Some(Menu { anchor, items, t0: now, chip });
        self.panes.chip_open = chip;
    }
    pub(super) fn close_menu(&mut self) {
        self.menu = None;
        self.panes.chip_open = None;
    }

    pub(super) fn paint_menu(&mut self, ctx: &egui::Context, now: f64) {
        let Some(m) = &self.menu else { return };
        let k = (((now - m.t0) / T_FAST().max(1e-6)) as f32).clamp(0.0, 1.0);
        let e = ease(k);
        let scr = ctx.content_rect();
        let row_h = |it: &MItem| if it.sub.is_empty() { 34.0 } else { 44.0 };
        let hgt: f32 = 10.0 + m.items.iter().map(|it| row_h(it) + if it.sep { 11.0 } else { 0.0 }).sum::<f32>();
        let w = 250.0f32.max(
            m.items
                .iter()
                .map(|it| {
                    let g = ctx.fonts_mut(|fo| fo.layout_no_wrap(it.sub.clone(), f(11.5), FG()));
                    g.size().x + 60.0
                })
                .fold(0.0, f32::max)
                .min(340.0),
        );
        let a = m.anchor;
        // placement (NTC-06)
        let (mut x, mut y);
        if a.height() > 160.0 || (a.width() < 90.0 && (a.left() < 120.0 || a.right() > scr.right() - 120.0)) {
            // beside the anchor, vertically centred
            x = if a.center().x > scr.center().x { a.left() - 6.0 - w } else { a.right() + 6.0 };
            y = a.center().y - hgt / 2.0;
            if a.height() <= 160.0 {
                y = a.top().min(scr.bottom() - 8.0 - hgt);
            }
        } else {
            x = a.left();
            y = a.bottom() + 6.0;
            if y + hgt > scr.bottom() - 8.0 {
                y = a.top() - 6.0 - hgt;
            }
        }
        x = x.clamp(scr.left() + 8.0, (scr.right() - 8.0 - w).max(scr.left() + 8.0));
        y = y.clamp(scr.top() + 8.0, (scr.bottom() - 8.0 - hgt).max(scr.top() + 8.0));
        let r0 = Rect::from_min_size(pos2(x, y), vec2(w, hgt));
        // from scale .98 about the top left and -4 px
        let s = lerp(0.98, 1.0, e);
        let r = Rect::from_min_size(r0.min + vec2(0.0, -4.0 * (1.0 - e)), r0.size() * s);
        let mut p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("menu")));
        p.multiply_opacity(k);
        p.add(Shadow { offset: [0, 16], blur: 44, spread: 0, color: Color32::from_black_alpha(77) }.as_shape(r, 12));
        p.add(RectShape::new(r, 12, alpha(SIDE(), 0.97), Stroke::new(1.0, LINE()), StrokeKind::Inside));
        let (pressed, ipos, hover) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.interact_pos(), i.pointer.hover_pos()));
        let mut pick = None;
        let mut yy = r.top() + 5.0;
        let mut shapes = vec![];
        for (i, it) in m.items.iter().enumerate() {
            if it.sep {
                shapes.push(Shape::line_segment([pos2(r.left() + 5.0, yy + 5.0), pos2(r.right() - 5.0, yy + 5.0)], Stroke::new(1.0, LINE())));
                yy += 11.0;
            }
            let rh = row_h(it) * s;
            let rr = Rect::from_min_size(pos2(r.left() + 5.0, yy), vec2(r.width() - 10.0, rh));
            if hover.is_some_and(|q| rr.contains(q)) {
                shapes.push(Shape::Rect(RectShape::filled(rr, 8.0, h(8.0))));
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            crate::icons::icon(&mut shapes, it.icon, pos2(rr.left() + 18.0, rr.center().y), 18.0, FG());
            if it.sub.is_empty() {
                txt(&mut shapes, &p, pos2(rr.left() + 38.0, rr.center().y), Align2::LEFT_CENTER, &it.title, f(13.0), FG());
            } else {
                txt(&mut shapes, &p, pos2(rr.left() + 38.0, rr.top() + 14.0), Align2::LEFT_CENTER, &it.title, f(13.0), FG());
                txt(&mut shapes, &p, pos2(rr.left() + 38.0, rr.top() + 31.0), Align2::LEFT_CENTER, &it.sub, f(11.5), MUTE());
            }
            if it.dot {
                shapes.push(Shape::circle_filled(pos2(rr.right() - 14.0, rr.center().y), 3.5, OK()));
            }
            if pressed && ipos.is_some_and(|q| rr.contains(q)) {
                pick = Some(i);
            }
            yy += rh;
        }
        p.extend(shapes);
        if let Some(i) = pick {
            let act = m.items[i].act;
            self.close_menu();
            self.menu_act(act, now);
        } else if pressed && ipos.is_some_and(|q| !r.contains(q) && !a.contains(q)) && now - m.t0 > 0.02 {
            self.close_menu();
        }
    }

    fn menu_act(&mut self, a: MAct, now: f64) {
        match a {
            MAct::SetMachine(si, m) => self.panes.set_machine(si, m, now),
            MAct::AddSection(m) => self.panes.add_section(m, now),
            MAct::Focus(m) => self.focus_machine(m + 1, now),
            MAct::AddMachine => self.open_picker(palette::Mode::AddMachine, now),
            MAct::ChangeIcon(m) => self.open_picker(palette::Mode::IconFor(m), now),
        }
    }
}
