//! Operations shared by commands, hotkeys and the tray menu.
use crate::{clipboard, input, state::AppState};
use clipstack_core::{model::Clip, sensitive};
use std::sync::{atomic::Ordering, Arc};
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

pub fn show_main(app: &AppHandle, view: Option<&str>) {
    let Some(w) = app.get_webview_window("main") else { return };
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
    if let Some(v) = view { let _ = app.emit_to("main", "navigate", v); }
}

pub fn toggle_quick(app: &AppHandle, mode: &str) {
    let Some(w) = app.get_webview_window("quick") else { return };
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
        return;
    }
    app.state::<Arc<AppState>>().previous_window.store(input::foreground(), Ordering::Relaxed);
    // Open on the screen the user is working on, a little above centre.
    if let (Ok(cursor), Ok(size)) = (app.cursor_position(), w.outer_size()) {
        if let Ok(Some(m)) = app.monitor_from_point(cursor.x, cursor.y) {
            let (p, s) = (m.position(), m.size());
            let _ = w.set_position(PhysicalPosition::new(
                p.x + (s.width as i32 - size.width as i32) / 2,
                p.y + (s.height as i32 - size.height as i32) * 2 / 5,
            ));
        }
    }
    let _ = app.emit_to("quick", "quick-open", mode);
    let _ = w.show();
    let _ = w.set_focus();
}

pub fn hide_quick(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("quick") { let _ = w.hide(); }
}

/// Puts a clip on the clipboard and, if asked, pastes it into the app the user came from.
fn deliver(app: &AppHandle, clip: &Clip, paste: bool, from_palette: bool) -> Result<(), String> {
    clipboard::write(clip)?;
    if from_palette { hide_quick(app); }
    if paste {
        if from_palette { input::activate(app.state::<Arc<AppState>>().previous_window.load(Ordering::Relaxed)); }
        thread::sleep(Duration::from_millis(90));
        input::paste();
    }
    Ok(())
}

pub fn copy_entry(app: &AppHandle, id: &str, plain: bool, paste: bool, from_palette: bool) -> Result<(), String> {
    let clip = app.state::<Arc<AppState>>().store.restore(id, plain).map_err(|e| e.to_string())?;
    deliver(app, &clip, paste, from_palette)
}

pub fn copy_snippet(app: &AppHandle, id: &str, paste: bool, from_palette: bool) -> Result<(), String> {
    let text = app.state::<Arc<AppState>>().store.use_snippet(id).map_err(|e| e.to_string())?;
    let concealed = sensitive::detect(&text, true).is_some();
    deliver(app, &Clip { text: Some(text), concealed, ..Clip::default() }, paste, from_palette)?;
    let _ = app.emit("library-changed", ());
    Ok(())
}
