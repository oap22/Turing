//! Onboarding (ONB-01..16). Modal: while shown it takes all input and hides the app.
//! Hits use `Hit::Ui(2, a, b)`.

use super::*;
use crate::gfx::anim::Tween;
use crate::gfx::paint::Painter;

pub struct Onb {
    pub shown: bool,
    /// 1 = onboarding fully visible, 0 = app fully visible (onb 520)
    pub t: Tween,
    pub step: usize,
}

impl Onb {
    pub fn new() -> Self {
        Onb { shown: false, t: Tween::linear(0.0), step: 0 }
    }
}

impl App {
    pub fn start_onb(&mut self) {
        self.palette.open = false;
        self.settings.open = false;
        self.onb.shown = true;
        self.onb.step = 0;
        self.onb.t.set(1.0, self.now, dur::ONB);
    }
    pub fn finish_onb(&mut self) {
        self.onb.shown = false;
        self.onb.t.set(0.0, self.now, dur::ONB);
        self.prefs.set("onboarded", "1");
    }
    pub fn onb_animating(&self) -> bool {
        self.onb.t.active(self.now)
    }
    /// How hidden the app is (0 visible .. 1 hidden): opacity 1-k, scale 1-.015k, blur 6k.
    pub fn app_hidden(&self) -> f32 {
        self.onb.t.get(self.now).clamp(0.0, 1.0)
    }
    /// Draw on layer 4.
    pub fn draw_onb(&mut self, _p: &mut Painter) {}
    /// Headless screenshot hook: `--shot onb-…` names. phase 0 at t=0, phase 1 at t=0.5;
    /// the frame is captured at t=1.2.
    pub fn onb_shot(&mut self, view: &str, phase: u8) {
        if view.starts_with("onb") && phase == 0 {
            self.start_onb();
        }
    }
    pub fn onb_down(&mut self, _h: Option<Hit>, _pos: [f32; 2]) -> bool {
        self.onb.shown
    }
    pub fn onb_key(&mut self, key: K) -> bool {
        if !self.onb.shown {
            return false;
        }
        if key == K::Enter {
            self.finish_onb();
        }
        true
    }
}
