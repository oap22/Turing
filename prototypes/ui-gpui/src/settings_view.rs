//! The settings sheet (the mockup's `.sheet` / `renderSettings`) and `applyAll`.

use crate::motion::{T_THEME, motion_off};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{ScrollHandle, Window};
use web_time::Instant;

pub struct Sheet {
    pub page: &'static str,
    pub opened: Instant,
    pub closing: Option<Instant>,
    pub scroll: ScrollHandle,
    pub themes: [ScrollHandle; 2],
}

impl Shell {
    /// Is the dark theme in use? (System follows the OS: GPUI's window appearance, or the
    /// browser's prefers-color-scheme on the web.)
    pub fn is_dark(&self, window: &Window) -> bool {
        match self.settings.appearance.as_str() {
            "dark" => true,
            "light" => false,
            _ => crate::settings::web_sys_dark().unwrap_or_else(|| {
                matches!(window.appearance(), gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark)
            }),
        }
    }

    /// The mockup's `applyAll(animate)`: theme tokens (with the crossfade), motion, save.
    pub fn apply_all(&mut self, animate: bool, window: &Window) {
        crate::motion::set_style(&self.settings.motion, self.settings.slow);
        let dark = self.is_dark(window);
        let name = if dark { self.settings.dark_theme.clone() } else { self.settings.light_theme.clone() };
        let pal = derive(&theme(&name));
        let fade = (animate && !motion_off()).then(|| crate::motion::dur(T_THEME));
        set_palette(pal, fade);
        self.cursor_jump = true;
        self.settings.save();
    }

    pub fn setting_str(&self, key: &str) -> String {
        let s = &self.settings;
        match key {
            "appearance" => s.appearance.clone(),
            "material" => s.material.clone(),
            "motion" => s.motion.clone(),
            "tcursor" => s.tcursor.clone(),
            "mbar" => s.mbar.clone(),
            "agent" => s.agent.clone(),
            "focus" => s.focus.clone(),
            "slow" => if s.slow { "on" } else { "off" }.into(),
            "inactive" => format!("{}", s.inactive),
            "iconStyle" => s.icon_style.clone(),
            "icon" => s.icon.clone(),
            k => s.get_extra(k, ""),
        }
    }
    pub fn set_setting(&mut self, key: &str, v: &str) {
        let s = &mut self.settings;
        match key {
            "appearance" => s.appearance = v.into(),
            "material" => s.material = v.into(),
            "motion" => s.motion = v.into(),
            "tcursor" => s.tcursor = v.into(),
            "mbar" => s.mbar = v.into(),
            "agent" => s.agent = v.into(),
            "focus" => s.focus = v.into(),
            "slow" => s.slow = v == "on",
            "inactive" => s.inactive = v.parse().unwrap_or(0.5),
            "iconStyle" => s.icon_style = v.into(),
            "icon" => s.icon = v.into(),
            k => s.set_extra(k, v),
        }
    }

    pub fn open_settings(&mut self, page: Option<&'static str>) {
        self.palette = None;
        self.menu = None;
        self.sheet = Some(Sheet {
            page: page.unwrap_or("general"),
            opened: Instant::now(),
            closing: None,
            scroll: ScrollHandle::new(),
            themes: [ScrollHandle::new(), ScrollHandle::new()],
        });
    }
    pub fn close_settings(&mut self) {
        if let Some(s) = &mut self.sheet {
            if s.closing.is_none() {
                s.closing = Some(Instant::now());
            }
        }
    }
}
