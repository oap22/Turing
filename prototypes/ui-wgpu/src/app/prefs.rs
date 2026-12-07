//! Settings (the mockup's `S`), saved on every change (GEN-07). Values are strings keyed like
//! the mockup, so every settings segment can just write `S[key]` (SET-18).
//! Native: a small key=value file in the config dir. Web: localStorage "turing-mock-4".

use std::collections::BTreeMap;

pub const DEFAULTS: &[(&str, &str)] = &[
    ("appearance", "system"),
    ("darkTheme", "Kanagawa Dragon"),
    ("lightTheme", "Kanagawa Lotus"),
    ("material", "classic"),
    ("motion", "natural"),
    ("slow", "false"),
    ("focus", "glide"),
    ("inactive", ".5"),
    ("icon", "aurora"),
    ("iconStyle", "dynamic"),
    ("tcursor", "smooth"),
    ("onboarded", "false"),
    ("mbar", "left"),
    ("agent", "claude"),
    // settings that only store their value in the mockup
    ("dock", "both"),
    ("startView", "panes"),
    ("cursorStyle", "block"),
    ("agentsView", "allowed"),
    ("notify", "needs"),
];

pub struct Prefs {
    pub map: BTreeMap<String, String>,
    /// don't touch disk (headless shots and the bench must be reproducible)
    pub ephemeral: bool,
}

impl Prefs {
    pub fn new(ephemeral: bool) -> Self {
        let mut map: BTreeMap<String, String> = DEFAULTS.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        if !ephemeral {
            if let Some(txt) = load_raw() {
                for line in txt.lines() {
                    if let Some((k, v)) = line.split_once('=') {
                        map.insert(k.trim().to_string(), v.trim().to_string());
                    }
                }
            }
        }
        Prefs { map, ephemeral }
    }
    pub fn get(&self, k: &str) -> &str {
        self.map.get(k).map(|s| s.as_str()).unwrap_or("")
    }
    pub fn is(&self, k: &str, v: &str) -> bool {
        self.get(k) == v
    }
    pub fn flag(&self, k: &str) -> bool {
        self.get(k) == "true"
    }
    pub fn set(&mut self, k: &str, v: &str) {
        self.map.insert(k.to_string(), v.to_string());
        self.save();
    }
    pub fn save(&self) {
        if self.ephemeral {
            return;
        }
        let mut s = String::new();
        for (k, v) in &self.map {
            s.push_str(k);
            s.push('=');
            s.push_str(v);
            s.push('\n');
        }
        save_raw(&s);
    }
    /// The animation multiplier (`mult()`): Natural 1, Snappy 0.7, Off 0, slow motion x5.
    pub fn mult(&self) -> f64 {
        let base = match self.get("motion") {
            "off" => 0.0,
            "snappy" => 0.7,
            _ => 1.0,
        };
        base * if self.flag("slow") { 5.0 } else { 1.0 }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(base.join("turing-ui-wgpu").join("settings.txt"))
}
#[cfg(not(target_arch = "wasm32"))]
fn load_raw() -> Option<String> {
    std::fs::read_to_string(path()?).ok()
}
#[cfg(not(target_arch = "wasm32"))]
fn save_raw(s: &str) {
    if let Some(p) = path() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, s);
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
#[cfg(target_arch = "wasm32")]
fn load_raw() -> Option<String> {
    storage()?.get_item("turing-mock-4").ok()?
}
#[cfg(target_arch = "wasm32")]
fn save_raw(s: &str) {
    if let Some(st) = storage() {
        let _ = st.set_item("turing-mock-4", s);
    }
}
