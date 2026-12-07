//! First-run onboarding (the mockup's `#onb`, `STEPS`, `startOnb`, `finishOnb`).

use crate::shell::Shell;
use gpui::{Context, Window};
use web_time::Instant;

pub struct Onb {
    pub step: usize,
    pub start: Instant,
}

impl Shell {
    pub fn start_onboarding(&mut self) {
        self.palette = None;
        self.sheet = None;
        self.onb = Some(Onb { step: 0, start: Instant::now() });
    }
    pub fn onb_key(&mut self, key: &str, _window: &mut Window, cx: &mut Context<Self>) {
        if key == "escape" {
            self.onb = None;
        }
        cx.notify();
    }
}

impl Shell {
    pub fn render_onboarding(&mut self, _now: Instant, _animating: &mut bool, _window: &mut Window, _cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        None
    }
}
