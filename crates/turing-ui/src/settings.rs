//! The mockup's settings object `S` (shell.html l.420), persisted like `localStorage['turing-mock-4']`:
//! a JSON file in the user's config folder natively, real localStorage on the web.
//! Shots and benches start from the defaults and never save.

use serde_json::{Value, json};
use std::cell::Cell;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub appearance: String, // system | light | dark
    pub dark_theme: String,
    pub light_theme: String,
    pub material: String, // classic | glass
    pub motion: String,   // natural | snappy | off
    pub slow: bool,
    pub focus: String,  // glide | draw | fade | instant
    pub inactive: f32,  // .5 | .7 | 1
    pub icon: String,   // aurora | ember | paper (alternate sets)
    pub icon_style: String, // dynamic | alt
    pub tcursor: String, // smooth | trail | off
    pub onboarded: bool,
    pub mbar: String, // left | right | top | bottom | off
    pub agent: String,
    pub extended: bool,
    /// settings with no effect in the mockup, kept so their controls highlight (SET-18)
    pub extra: serde_json::Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: "system".into(),
            dark_theme: "Kanagawa Dragon".into(),
            light_theme: "Kanagawa Lotus".into(),
            material: "classic".into(),
            motion: "natural".into(),
            slow: false,
            focus: "glide".into(),
            inactive: 0.5,
            icon: "aurora".into(),
            icon_style: "dynamic".into(),
            tcursor: "smooth".into(),
            onboarded: false,
            mbar: "left".into(),
            agent: "claude".into(),
            extended: true,
            extra: Default::default(),
        }
    }
}

thread_local! {
    static SAVE_ON: Cell<bool> = const { Cell::new(false) };
}
/// Turn persistence on (the real app); shots and benches leave it off.
pub fn enable_persistence() {
    SAVE_ON.with(|c| c.set(true));
}

impl Settings {
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "appearance": self.appearance, "darkTheme": self.dark_theme, "lightTheme": self.light_theme,
            "material": self.material, "motion": self.motion, "slow": self.slow, "focus": self.focus,
            "inactive": self.inactive, "icon": self.icon, "iconStyle": self.icon_style, "tcursor": self.tcursor,
            "onboarded": self.onboarded, "mbar": self.mbar, "agent": self.agent, "extended": self.extended,
        });
        if let Value::Object(m) = &mut v {
            for (k, x) in &self.extra {
                m.insert(k.clone(), x.clone());
            }
        }
        v
    }
    pub fn from_json(v: &Value) -> Self {
        let mut s = Self::default();
        let st = |k: &str, d: &mut String| {
            if let Some(x) = v.get(k).and_then(|x| x.as_str()) {
                *d = x.to_string();
            }
        };
        st("appearance", &mut s.appearance);
        st("darkTheme", &mut s.dark_theme);
        st("lightTheme", &mut s.light_theme);
        st("material", &mut s.material);
        st("motion", &mut s.motion);
        st("focus", &mut s.focus);
        st("icon", &mut s.icon);
        st("iconStyle", &mut s.icon_style);
        st("tcursor", &mut s.tcursor);
        st("mbar", &mut s.mbar);
        st("agent", &mut s.agent);
        if let Some(b) = v.get("slow").and_then(|x| x.as_bool()) {
            s.slow = b;
        }
        if let Some(b) = v.get("onboarded").and_then(|x| x.as_bool()) {
            s.onboarded = b;
        }
        if let Some(b) = v.get("extended").and_then(|x| x.as_bool()) {
            s.extended = b;
        }
        if let Some(f) = v.get("inactive").and_then(|x| x.as_f64()) {
            s.inactive = f as f32;
        }
        if let Value::Object(m) = v {
            const KNOWN: [&str; 15] = [
                "appearance", "darkTheme", "lightTheme", "material", "motion", "slow", "focus", "inactive", "icon", "iconStyle",
                "tcursor", "onboarded", "mbar", "agent", "extended",
            ];
            for (k, x) in m {
                if !KNOWN.contains(&k.as_str()) {
                    s.extra.insert(k.clone(), x.clone());
                }
            }
        }
        s
    }
    /// A no-effect setting's value (SET-18), e.g. `get_extra("startView", "panes")`.
    pub fn get_extra(&self, k: &str, d: &str) -> String {
        self.extra.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string()
    }
    pub fn set_extra(&mut self, k: &str, v: &str) {
        self.extra.insert(k.into(), Value::String(v.into()));
    }

    /// The panes open when the app was last closed (ADR 0013 decision 1). A broken value counts as none.
    pub fn layout(&self) -> Option<crate::panes::Layout> {
        self.extra.get("layout").and_then(|v| serde_json::from_value(v.clone()).ok())
    }
    pub fn set_layout(&mut self, l: &crate::panes::Layout) {
        if let Ok(v) = serde_json::to_value(l) {
            self.extra.insert("layout".into(), v);
        }
    }

    pub fn load() -> Self {
        read_raw().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map(|v| Self::from_json(&v)).unwrap_or_default()
    }
    pub fn save(&self) {
        if SAVE_ON.with(|c| c.get()) {
            write_raw(&self.to_json().to_string());
        }
    }
}

const KEY: &str = "turing-mock-4";

#[cfg(not(target_family = "wasm"))]
fn path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(std::path::PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(base.join("turing").join(format!("{KEY}.json")))
}
#[cfg(not(target_family = "wasm"))]
fn read_raw() -> Option<String> {
    std::fs::read_to_string(path()?).ok()
}
#[cfg(not(target_family = "wasm"))]
fn write_raw(s: &str) {
    if let Some(p) = path() {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).ok();
        }
        std::fs::write(p, s).ok();
    }
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
export function ls_get(k){ try { return localStorage.getItem(k); } catch(e) { return null; } }
export function ls_set(k,v){ try { localStorage.setItem(k,v); } catch(e) {} }
export function sys_dark(){ try { return matchMedia('(prefers-color-scheme: dark)').matches; } catch(e) { return true; } }
export function reduced_motion(){ try { return matchMedia('(prefers-reduced-motion: reduce)').matches; } catch(e) { return false; } }
")]
extern "C" {
    fn ls_get(k: &str) -> Option<String>;
    fn ls_set(k: &str, v: &str);
    fn sys_dark() -> bool;
    fn reduced_motion() -> bool;
}
#[cfg(target_family = "wasm")]
fn read_raw() -> Option<String> {
    ls_get(KEY)
}
#[cfg(target_family = "wasm")]
fn write_raw(s: &str) {
    ls_set(KEY, s)
}
/// The browser's `prefers-reduced-motion` (MOT-07). Native GPUI does not expose it.
pub fn os_reduced_motion() -> bool {
    #[cfg(target_family = "wasm")]
    {
        reduced_motion()
    }
    #[cfg(target_os = "windows")]
    {
        // SPI_GETCLIENTAREAANIMATION: Settings › Accessibility › Animation effects
        unsafe extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, pv: *mut core::ffi::c_void, win_ini: u32) -> i32;
        }
        let mut on: i32 = 1;
        let ok = unsafe { SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut core::ffi::c_void, 0) };
        ok != 0 && on == 0
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        // GNOME: Settings › Accessibility › Reduce animation
        std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "false")
    }
    #[cfg(not(any(target_family = "wasm", target_os = "windows", target_os = "linux", target_os = "freebsd")))]
    {
        false
    }
}
/// The browser's `prefers-color-scheme` on the web; natively the caller uses GPUI's window appearance.
pub fn web_sys_dark() -> Option<bool> {
    #[cfg(target_family = "wasm")]
    {
        Some(sys_dark())
    }
    #[cfg(not(target_family = "wasm"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::{Kind, Layout, SectionLayout, Tree};

    #[test]
    fn the_last_layout_survives_a_save_and_load() {
        let l = Layout { sections: vec![SectionLayout { machine: "cthulhu".into(), grow: 1.0, tree: Tree::Pane(Kind::Runs) }] };
        let mut s = Settings::default();
        assert_eq!(s.layout(), None);
        s.set_layout(&l);
        let back = Settings::from_json(&serde_json::from_str(&s.to_json().to_string()).unwrap());
        assert_eq!(back.layout(), Some(l));
    }

    #[test]
    fn a_broken_saved_layout_is_ignored() {
        let back = Settings::from_json(&serde_json::json!({"layout": {"sections": 3}}));
        assert_eq!(back.layout(), None);
    }
}
