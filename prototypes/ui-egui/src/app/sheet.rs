//! The settings window (SET-01..19). Filled in below.
use super::*;

#[derive(Default)]
pub(super) struct Sheet {
    pub open: bool,
    pub t0: f64,
    pub out: Option<f64>,
    pub page: &'static str,
    pub scroll: f32,
}

impl App {
    pub(super) fn settings_open(&self) -> bool {
        self.sheet.open
    }
    pub(super) fn open_settings(&mut self, page: Option<&'static str>, now: f64) {
        if let Some(p) = page {
            self.sheet.page = p;
        }
        if self.sheet.page.is_empty() {
            self.sheet.page = "general";
        }
        self.sheet.open = true;
        self.sheet.t0 = now;
        self.sheet.out = None;
    }
    pub(super) fn close_settings(&mut self, now: f64) {
        if self.sheet.open {
            self.sheet.open = false;
            self.sheet.out = Some(now);
        }
    }
    /// `applyAll`: re-derive the theme, motion and everything else from the settings.
    pub(super) fn apply_all(&mut self, animate: bool, now: f64) {
        crate::anim::set_mode(&crate::settings::get("motion"));
        crate::theme::apply(animate && !motion_off(), now);
        self.panes.settings_changed(now);
    }
    pub(super) fn sheet_ui(&mut self, _ui: &egui::Ui, _now: f64) {}
}
