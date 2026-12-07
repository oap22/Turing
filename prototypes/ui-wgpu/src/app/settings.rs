//! Settings sheet (SET-01..19). Modal: while open it takes all input.
//! Hits use `Hit::Ui(1, a, b)`.

use super::*;
use crate::gfx::anim::Tween;
use crate::gfx::paint::Painter;

pub struct Settings {
    pub open: bool,
    pub t: Tween,
    pub page: usize,
}

impl Settings {
    pub fn new() -> Self {
        Settings { open: false, t: Tween::linear(0.0), page: 0 }
    }
}

impl App {
    pub fn open_settings(&mut self) {
        self.settings.open = true;
        self.settings.t.set(1.0, self.now, dur::FLOAT);
    }
    pub fn close_settings(&mut self) {
        self.settings.open = false;
        self.settings.t.set(0.0, self.now, dur::FLOAT);
    }
    pub fn settings_animating(&self) -> bool {
        self.settings.t.active(self.now)
    }
    /// Draw on layer 5 (above notices and onboarding, below the palette).
    pub fn draw_settings(&mut self, _p: &mut Painter) {}
    /// Pointer down while the sheet is open. Returns true when consumed.
    pub fn settings_down(&mut self, _h: Option<Hit>, _pos: [f32; 2]) -> bool {
        if !self.settings.open {
            return false;
        }
        true
    }
    pub fn settings_key(&mut self, key: K, _cmd: bool, _shift: bool) -> bool {
        if !self.settings.open {
            return false;
        }
        if key == K::Escape {
            self.close_settings();
        }
        true
    }
    /// Headless screenshot hook: `--shot settings-…` names. phase 0 at t=0, phase 1 at t=0.5;
    /// the frame is captured at t=1.2.
    pub fn settings_shot(&mut self, view: &str, phase: u8) {
        if view.starts_with("settings") && phase == 0 {
            self.open_settings();
        }
    }
    pub fn settings_wheel(&mut self, _p: [f32; 2], _dy: f32) -> bool {
        self.settings.open
    }
}
