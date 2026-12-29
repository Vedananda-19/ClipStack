mod actions;
mod clipboard;
mod commands;
#[cfg(windows)]
mod expander;
mod hotkeys;
mod input;
mod secrets;
mod state;
mod sync_worker;

use clipstack_core::{clock::now_ms, model::Ingest, store::Store};
use state::{AppState, SyncStatus};
use std::sync::{atomic::AtomicIsize, mpsc, Arc, Mutex, RwLock};
use std::{path::PathBuf, thread, time::Duration};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{http, AppHandle, Emitter, Manager, WebviewWindowBuilder, WindowEvent, Wry};

struct PauseItem(CheckMenuItem<Wry>);

pub(crate) fn tray_refresh(app: &AppHandle, paused: bool) {
    if let Some(p) = app.try_state::<PauseItem>() { let _ = p.0.set_checked(paused); }
}

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("clipstack_lib=info,warn")).init();
    // Runs a second, fully separate copy. Used to test two devices on one computer.
    let test_dir = std::env::var_os("CLIPSTACK_DATA_DIR").map(PathBuf::from);

    let mut builder = tauri::Builder::default();
    if test_dir.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| actions::show_main(app, None)));
    }
    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("clip", |ctx, request| {
            // clip://localhost/thumb/<hash> or clip://localhost/image/<hash>
            let mut parts = request.uri().path().trim_start_matches('/').splitn(2, '/');
            let (size, hash) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let state = ctx.app_handle().state::<Arc<AppState>>();
            let (status, body) = state.store.image_bytes(hash, size == "thumb").map_or((404, Vec::new()), |b| (200, b));
            http::Response::builder().status(status).header("Content-Type", "image/png")
                .header("Cache-Control", "private, max-age=31536000, immutable").body(body).unwrap()
        })
        .setup(move |app| {
            let profile = test_dir.as_ref().map(|d| format!("-test-{}", d.file_name().unwrap_or_default().to_string_lossy())).unwrap_or_default();
            let dir = match test_dir { Some(d) => d, None => app.path().app_local_data_dir()? };
            std::fs::create_dir_all(&dir)?;
            let (key, key_in_file) = secrets::device_key(&dir, &profile)?;
            let store = Store::open(&dir, &key)?;
            let settings = store.settings()?;
            let session = secrets::load_session(&profile);
            if let Some(keys) = session.as_ref().and_then(|s| s.keys().ok()) { store.set_account(Some(keys)); }
            let (sync_wake, wake) = mpsc::channel();
            let state = Arc::new(AppState {
                store, profile, key_in_file,
                settings: RwLock::new(settings.clone()),
                sync_status: Mutex::new(SyncStatus { state: if session.is_some() { "idle" } else { "signedOut" }.into(), ..SyncStatus::default() }),
                session: Mutex::new(session),
                sync_running: Mutex::new(()),
                sync_wake,
                hotkeys: Mutex::default(),
                previous_window: AtomicIsize::new(0),
            });
            app.manage(state.clone());
            let handle = app.handle().clone();
            // Not created by Tauri itself (`create: false`): a page that loads before the state
            // above exists gets errors for its first requests and stays blank.
            for w in &app.config().app.windows { open_window(&handle, w)?; }
            build_tray(&handle, settings.paused)?;
            hotkeys::apply(&handle);
            #[cfg(windows)]
            expander::refresh(&state);
            start_capture(handle.clone(), state.clone());
            start_cleanup(handle.clone(), state.clone());
            sync_worker::start(handle.clone(), state, wake);
            if !std::env::args().any(|a| a == "--hidden") { actions::show_main(&handle, None); }
            Ok(())
        })
        .on_window_event(|w, event| match event {
            // Capture continues in the background. Quit is in the tray menu.
            WindowEvent::CloseRequested { api, .. } => { api.prevent_close(); let _ = w.hide(); }
            WindowEvent::Focused(false) if w.label() == "quick" => { let _ = w.hide(); }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_entries, commands::count_entries, commands::get_entry, commands::stats, commands::copy_entry, commands::copy_text,
            commands::delete_entries, commands::pin_entries, commands::collect_entries, commands::sync_entries, commands::clear_history,
            commands::list_snippets, commands::save_snippet, commands::delete_snippet, commands::copy_snippet,
            commands::list_collections, commands::save_collection, commands::delete_collection,
            commands::get_settings, commands::save_settings, commands::hotkey_status, commands::suspend_hotkeys, commands::key_in_file,
            commands::sync_status, commands::sync_now, commands::sync_sign_in, commands::sync_sign_out, commands::sync_delete_account, commands::sync_change_password,
            commands::sync_devices, commands::sync_revoke, commands::sync_existing,
            commands::hide_quick, commands::show_main, commands::open_link, commands::reveal_file,
        ])
        .run(tauri::generate_context!())
        .expect("ClipStack could not start");
}

/// Retries for a few seconds, because WebView2 answers "the requested resource is in use"
/// while an older web process still holds its folder.
fn open_window(app: &AppHandle, config: &tauri::utils::config::WindowConfig) -> tauri::Result<()> {
    let mut tries = 0;
    loop {
        match WebviewWindowBuilder::from_config(app, config)?.build() {
            Ok(_) => return Ok(()),
            Err(e) if tries < 20 => {
                log::warn!("window {}: {e}", config.label);
                tries += 1;
                thread::sleep(Duration::from_millis(300));
            }
            Err(e) => return Err(e),
        }
    }
}

fn start_capture(app: AppHandle, state: Arc<AppState>) {
    thread::spawn(move || {
        let result = clipboard::watch(|source| match clipboard::read(source) {
            Ok(clip) => match state.store.ingest(&clip, &state.settings()) {
                Ok(Ingest::Skipped(why)) => log::debug!("not recorded: {why}"),
                Ok(_) => { let _ = app.emit("history-changed", ()); state.wake_sync(); }
                Err(e) => log::error!("could not store the clipboard: {e}"),
            },
            Err(e) => log::warn!("{e}"),
        });
        if let Err(e) = result { log::error!("clipboard capture stopped: {e}"); }
    });
}

fn start_cleanup(app: AppHandle, state: Arc<AppState>) {
    thread::spawn(move || loop {
        match state.store.prune(&state.settings(), now_ms()) {
            Ok(n) if n > 0 => { let _ = app.emit("history-changed", ()); }
            Err(e) => log::error!("cleanup: {e}"),
            _ => {}
        }
        thread::sleep(Duration::from_secs(15));
    });
}

fn build_tray(app: &AppHandle, paused: bool) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open ClipStack", true, None::<&str>)?;
    let quick = MenuItem::with_id(app, "quick", "Quick search", true, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, "pause", "Pause capture", true, paused, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit ClipStack", true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &quick, &pause, &line, &quit])?;
    app.manage(PauseItem(pause));
    TrayIconBuilder::with_id("tray")
        .icon(app.default_window_icon().expect("the app has an icon").clone())
        .tooltip("ClipStack")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => actions::show_main(app, None),
            "quick" => actions::toggle_quick(app, "quick"),
            "pause" => {
                let state = app.state::<Arc<AppState>>();
                let mut s = state.settings();
                s.paused = !s.paused;
                if let Err(e) = commands::save_settings(app.clone(), state, s) { log::error!("{e}"); }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { actions::show_main(tray.app_handle(), None); }
        })
        .build(app)?;
    Ok(())
}
