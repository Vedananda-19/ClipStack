use crate::{actions, state::{AppState, HotkeyStatus}};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Taken by the system, or so common that capturing them everywhere would break other apps.
const RESERVED: &[&str] = &[
    "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Ctrl+Y", "Ctrl+A", "Ctrl+S", "Ctrl+F", "Ctrl+P", "Ctrl+N", "Ctrl+T", "Ctrl+W",
    "Alt+Tab", "Alt+F4", "Alt+Escape", "Alt+Space", "Ctrl+Escape", "Ctrl+Shift+Escape", "Ctrl+Alt+Delete",
    "Super+L", "Super+D", "Super+E", "Super+R", "Super+V", "Super+Tab", "Super+C", "Super+X", "Super+Q", "Super+Space",
];

pub fn check(hotkey: &str) -> Result<Shortcut, String> {
    let s: Shortcut = hotkey.parse().map_err(|_| "That key combination is not supported.".to_string())?;
    if !s.mods.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER) {
        return Err("Include Ctrl, Alt or the Windows key.".into());
    }
    if RESERVED.iter().any(|r| r.parse::<Shortcut>().is_ok_and(|r| r == s)) {
        return Err("The system or most apps already use this combination.".into());
    }
    Ok(s)
}

/// Releases every shortcut and registers the current ones again.
pub fn apply(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>().inner().clone();
    let s = state.settings();
    let mut wanted = vec![("history".to_string(), s.hotkey_history), ("quick".into(), s.hotkey_quick), ("snippets".into(), s.hotkey_snippets)];
    wanted.extend(state.store.snippets().unwrap_or_default().into_iter().map(|s| (format!("snippet:{}", s.id), s.shortcut)));
    wanted.retain(|(_, h)| !h.is_empty());

    let _ = app.global_shortcut().unregister_all();
    let mut used: Vec<Shortcut> = Vec::new();
    let status: Vec<HotkeyStatus> = wanted.into_iter().map(|(action, hotkey)| {
        let result = check(&hotkey).and_then(|shortcut| {
            if used.contains(&shortcut) { return Err("Another ClipStack shortcut already uses this.".into()); }
            used.push(shortcut);
            let act = action.clone();
            app.global_shortcut().on_shortcut(shortcut, move |app, _, event| {
                if event.state == ShortcutState::Pressed { run(app, &act); }
            }).map_err(|_| "Another app is using this shortcut. Choose a different one.".to_string())
        });
        HotkeyStatus { action, hotkey, error: result.err() }
    }).collect();
    *state.hotkeys.lock().unwrap() = status.clone();
    let _ = app.emit("hotkeys-changed", status);
}

fn run(app: &AppHandle, action: &str) {
    match action {
        "history" => actions::show_main(app, Some("history")),
        "quick" | "snippets" => actions::toggle_quick(app, action),
        other => if let Some(id) = other.strip_prefix("snippet:") {
            let (app, id) = (app.clone(), id.to_string());
            std::thread::spawn(move || if let Err(e) = actions::copy_snippet(&app, &id, true, false) { log::warn!("{e}") });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn default_shortcuts_are_valid_and_system_ones_are_not() {
        for ok in ["Ctrl+Shift+V", "Ctrl+Shift+Space", "Ctrl+Alt+1", "Alt+Semicolon"] { assert!(check(ok).is_ok(), "{ok}"); }
        for bad in ["Ctrl+C", "Alt+Tab", "Super+L", "V", "Shift+A", "nonsense"] { assert!(check(bad).is_err(), "{bad}"); }
    }
}
