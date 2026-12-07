//! Onboarding (ONB-01..16). Filled in below.
use super::*;

pub(super) struct Onb {
    pub step: usize,
}

impl App {
    pub(super) fn start_onb(&mut self, now: f64) {
        let _ = now;
        self.onb = Some(Onb { step: 0 });
    }
    pub(super) fn onb_next(&mut self, _now: f64) {}
    pub(super) fn onb_back(&mut self, _now: f64) {}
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
    pub(super) fn onb_ui(&mut self, _ui: &egui::Ui, _now: f64) {}
}
