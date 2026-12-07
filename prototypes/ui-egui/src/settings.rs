//! The mockup's settings object `S` (shell.html l.420 to 422): one flat map of
//! string values, saved on every change. Natively it is a JSON file in the
//! config dir; on the web it is localStorage key `turing-mock-4`, like the mockup.

use std::collections::BTreeMap;
use std::sync::Mutex;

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
];

static S: Mutex<Option<BTreeMap<String, String>>> = Mutex::new(None);
/// Set for screenshots, the bench and the selftest: never read or write the file.
static EPHEMERAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_ephemeral(on: bool) {
    EPHEMERAL.store(on, std::sync::atomic::Ordering::Relaxed);
}
fn ephemeral() -> bool {
    EPHEMERAL.load(std::sync::atomic::Ordering::Relaxed)
}

fn with<R>(f: impl FnOnce(&mut BTreeMap<String, String>) -> R) -> R {
    let mut g = S.lock().unwrap();
    if g.is_none() {
        let mut m: BTreeMap<String, String> = DEFAULTS.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        if !ephemeral() {
            if let Some(txt) = load_raw() {
                if let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(&txt) {
                    for (k, v) in o {
                        let s = match v {
                            serde_json::Value::String(s) => s,
                            serde_json::Value::Bool(b) => b.to_string(),
                            serde_json::Value::Number(n) => n.to_string(),
                            _ => continue,
                        };
                        m.insert(k, s);
                    }
                }
            }
        }
        *g = Some(m);
    }
    f(g.as_mut().unwrap())
}

pub fn get(k: &str) -> String {
    with(|m| m.get(k).cloned().unwrap_or_default())
}
pub fn is(k: &str, v: &str) -> bool {
    with(|m| m.get(k).map(|x| x == v).unwrap_or(false))
}
pub fn flag(k: &str) -> bool {
    is(k, "true")
}
/// Write one key and save (the mockup's `S[key]=v; applyAll()`).
pub fn set(k: &str, v: &str) {
    with(|m| {
        m.insert(k.to_string(), v.to_string());
    });
    save();
}
/// Reset to defaults (tests and screenshots).
pub fn reset(overrides: &[(&str, &str)]) {
    with(|m| {
        m.clear();
        for (k, v) in DEFAULTS.iter().chain(overrides.iter()) {
            m.insert(k.to_string(), v.to_string());
        }
    });
}

pub fn save() {
    if ephemeral() {
        return;
    }
    let txt = with(|m| {
        let o: serde_json::Map<String, serde_json::Value> = m
            .iter()
            .map(|(k, v)| {
                let j = match v.as_str() {
                    "true" => serde_json::Value::Bool(true),
                    "false" => serde_json::Value::Bool(false),
                    _ => serde_json::Value::String(v.clone()),
                };
                (k.clone(), j)
            })
            .collect();
        serde_json::Value::Object(o).to_string()
    });
    save_raw(&txt);
}

#[cfg(not(target_arch = "wasm32"))]
fn path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(base.join("turing-egui").join("turing-mock-4.json"))
}
#[cfg(not(target_arch = "wasm32"))]
fn load_raw() -> Option<String> {
    std::fs::read_to_string(path()?).ok()
}
#[cfg(not(target_arch = "wasm32"))]
fn save_raw(s: &str) {
    if let Some(p) = path() {
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let _ = std::fs::write(p, s);
    }
}
#[cfg(target_arch = "wasm32")]
fn load_raw() -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item("turing-mock-4").ok()?
}
#[cfg(target_arch = "wasm32")]
fn save_raw(s: &str) {
    if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = st.set_item("turing-mock-4", s);
    }
}
