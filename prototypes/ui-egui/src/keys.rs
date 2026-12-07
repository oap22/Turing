//! Key labels. The mockup writes Mac keys (⌘ ⇧ ⌃ ↩). On macOS we show them as
//! written. On Windows, Linux and the web (non-Mac) Mod is Ctrl, the machine keys
//! ⌃1..⌃9 become Alt+1..9, and ⌃⌘C (open the default agent) becomes Ctrl+Alt+C.

use std::sync::atomic::{AtomicBool, Ordering};

static MAC: AtomicBool = AtomicBool::new(cfg!(target_os = "macos"));

pub fn set_mac(m: bool) {
    MAC.store(m, Ordering::Relaxed);
}
pub fn mac() -> bool {
    MAC.load(Ordering::Relaxed)
}

/// Translate a mockup key label for this platform.
pub fn show(k: &str) -> String {
    if mac() || k.is_empty() {
        return k.to_string();
    }
    let mut parts: Vec<String> = vec![];
    let has_cmd = k.contains('⌘');
    let ctrl = k.contains('⌃');
    let rest: String = k.chars().filter(|c| !"⌘⇧⌃⌥".contains(*c)).collect();
    let digit = rest.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty();
    if ctrl && !has_cmd && (digit || rest == "N") {
        parts.push("Alt".into());
    } else if ctrl && has_cmd {
        parts.push("Ctrl".into());
        parts.push("Alt".into());
    } else if has_cmd || ctrl {
        parts.push("Ctrl".into());
    }
    if k.contains('⌥') {
        parts.push("Alt".into());
    }
    if k.contains('⇧') {
        parts.push("Shift".into());
    }
    let rest = match rest.as_str() {
        "↩" => "Enter".to_string(),
        r => r.to_string(),
    };
    parts.push(rest);
    parts.join("+")
}

/// The palette footer hint (PAL-05): the real modifier on this platform.
pub fn hint() -> &'static str {
    if mac() { "⌘ is Command · ⌃ is Control" } else { "Ctrl where the Mac app uses ⌘ · Alt+1..9 picks machines" }
}
