use crate::{actions, clipboard, hotkeys, secrets, state::*, sync_worker};
use clipstack_core::{model::*, sensitive, settings::Settings, sync::{client::{self, HttpRemote}, protocol::{Device, DeviceInfo}}};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

type St<'a> = State<'a, Arc<AppState>>;
type Reply<T> = Result<T, String>;
fn text(e: impl ToString) -> String { e.to_string() }

fn history_changed(app: &AppHandle, s: &AppState) { let _ = app.emit("history-changed", ()); s.wake_sync(); }
/// Snippets and collections: hotkeys and triggers may have changed with them.
fn library_changed(app: &AppHandle, s: &Arc<AppState>) {
    hotkeys::apply(app);
    #[cfg(windows)] crate::expander::refresh(s);
    let _ = app.emit("library-changed", ());
    s.wake_sync();
}

#[tauri::command(async)] pub fn list_entries(s: St, query: Query) -> Reply<Page> { s.store.list(&query).map_err(text) }
#[tauri::command(async)] pub fn count_entries(s: St, query: Query) -> Reply<i64> { s.store.count(&query).map_err(text) }
#[tauri::command(async)] pub fn get_entry(s: St, id: String, reveal: bool) -> Reply<EntryDetail> { s.store.detail(&id, reveal).map_err(text) }
#[tauri::command(async)] pub fn stats(s: St) -> Reply<Stats> { s.store.stats().map_err(text) }

#[tauri::command(async)]
pub fn copy_entry(app: AppHandle, id: String, plain: bool, paste: bool, from_palette: bool) -> Reply<()> {
    actions::copy_entry(&app, &id, plain, paste, from_palette)
}
/// Copies text made inside ClipStack, such as a transformation, and adds it to history.
#[tauri::command(async)]
pub fn copy_text(app: AppHandle, s: St, content: String) -> Reply<()> {
    let settings = s.settings();
    let clip = Clip { concealed: sensitive::detect(&content, settings.detect_passwords).is_some(), text: Some(content), ..Clip::default() };
    clipboard::write(&clip)?;
    s.store.ingest(&Clip { concealed: false, source_app: Some("ClipStack".into()), ..clip }, &Settings { paused: false, ..settings }).map_err(text)?;
    history_changed(&app, &s);
    Ok(())
}
#[tauri::command(async)] pub fn delete_entries(app: AppHandle, s: St, ids: Vec<String>) -> Reply<()> { s.store.delete(&ids).map_err(text)?; history_changed(&app, &s); Ok(()) }
#[tauri::command(async)] pub fn pin_entries(app: AppHandle, s: St, ids: Vec<String>, pinned: bool) -> Reply<()> { s.store.set_pinned(&ids, pinned).map_err(text)?; history_changed(&app, &s); Ok(()) }
#[tauri::command(async)]
pub fn collect_entries(app: AppHandle, s: St, ids: Vec<String>, collection_id: Option<String>) -> Reply<()> {
    s.store.set_collection(&ids, collection_id.as_deref()).map_err(text)?;
    history_changed(&app, &s);
    let _ = app.emit("library-changed", ());
    Ok(())
}
#[tauri::command(async)] pub fn sync_entries(app: AppHandle, s: St, ids: Vec<String>, sync: bool) -> Reply<usize> { let n = s.store.set_synced(&ids, sync).map_err(text)?; history_changed(&app, &s); Ok(n) }
#[tauri::command(async)] pub fn clear_history(app: AppHandle, s: St) -> Reply<usize> { let n = s.store.clear_history().map_err(text)?; history_changed(&app, &s); Ok(n) }

#[tauri::command(async)] pub fn list_snippets(s: St) -> Reply<Vec<Snippet>> { s.store.snippets().map_err(text) }
#[tauri::command(async)]
pub fn save_snippet(app: AppHandle, s: St, snippet: Snippet) -> Reply<Snippet> {
    if !snippet.shortcut.is_empty() { hotkeys::check(&snippet.shortcut)?; }
    let saved = s.store.save_snippet(snippet, &s.settings()).map_err(text)?;
    library_changed(&app, &s);
    Ok(saved)
}
#[tauri::command(async)] pub fn delete_snippet(app: AppHandle, s: St, id: String) -> Reply<()> { s.store.delete_snippet(&id).map_err(text)?; library_changed(&app, &s); Ok(()) }
#[tauri::command(async)] pub fn copy_snippet(app: AppHandle, id: String, paste: bool, from_palette: bool) -> Reply<()> { actions::copy_snippet(&app, &id, paste, from_palette) }

#[tauri::command(async)] pub fn list_collections(s: St) -> Reply<Vec<Collection>> { s.store.collections().map_err(text) }
#[tauri::command(async)] pub fn save_collection(app: AppHandle, s: St, collection: Collection) -> Reply<Collection> { let c = s.store.save_collection(collection, &s.settings()).map_err(text)?; library_changed(&app, &s); Ok(c) }
#[tauri::command(async)] pub fn delete_collection(app: AppHandle, s: St, id: String) -> Reply<()> { s.store.delete_collection(&id).map_err(text)?; library_changed(&app, &s); history_changed(&app, &s); Ok(()) }

#[tauri::command(async)] pub fn get_settings(s: St) -> Settings { s.settings() }
#[tauri::command(async)]
pub fn save_settings(app: AppHandle, s: St, settings: Settings) -> Reply<Settings> {
    let old = s.settings();
    let new = settings.normalized();
    for (h, before) in [(&new.hotkey_history, &old.hotkey_history), (&new.hotkey_quick, &old.hotkey_quick), (&new.hotkey_snippets, &old.hotkey_snippets)] {
        if h != before && !h.is_empty() { hotkeys::check(h)?; }
    }
    if new.launch_at_login != old.launch_at_login {
        let auto = app.autolaunch();
        if new.launch_at_login { auto.enable() } else { auto.disable() }.map_err(|e| format!("Could not change the startup setting: {e}"))?;
    }
    s.store.save_settings(&new).map_err(text)?;
    *s.settings.write().unwrap() = new.clone();
    let _ = app.emit("settings-changed", &new);
    crate::tray_refresh(&app, new.paused);
    library_changed(&app, &s);
    Ok(new)
}
#[tauri::command(async)] pub fn hotkey_status(s: St) -> Vec<HotkeyStatus> { s.hotkeys.lock().unwrap().clone() }
/// While the user records a shortcut, existing ones must not fire.
#[tauri::command(async)]
pub fn suspend_hotkeys(app: AppHandle, suspend: bool) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    if suspend { let _ = app.global_shortcut().unregister_all(); } else { hotkeys::apply(&app); }
}
#[tauri::command(async)] pub fn key_in_file(s: St) -> bool { s.key_in_file }

#[tauri::command(async)] pub fn sync_status(s: St) -> SyncStatus { s.sync_status.lock().unwrap().clone() }
#[tauri::command(async)] pub fn sync_now(s: St) { s.wake_sync() }

/// Commands that wait for the network. The HTTP client blocks, and panics if it is used
/// on an async worker, which is where Tauri runs ordinary commands.
async fn off_thread<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&AppHandle, &Arc<AppState>) -> Reply<T> + Send + 'static) -> Reply<T> {
    let s = app.state::<Arc<AppState>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || f(&app, &s)).await.map_err(text)?
}
#[tauri::command]
pub async fn sync_sign_in(app: AppHandle, server: String, email: String, password: String, create: bool) -> Reply<()> {
    off_thread(app, move |app, s| sign_in(app, s, &server, &email, &password, create)).await
}
#[tauri::command] pub async fn sync_sign_out(app: AppHandle) -> Reply<()> { off_thread(app, sign_out).await }
#[tauri::command] pub async fn sync_delete_account(app: AppHandle) -> Reply<()> { off_thread(app, |app, s| { remote(s)?.delete_account().map_err(text)?; sign_out(app, s) }).await }
#[tauri::command]
pub async fn sync_change_password(app: AppHandle, current: String, new: String) -> Reply<()> {
    off_thread(app, move |_, s| {
        let c = s.session.lock().unwrap().clone().ok_or("Sign in first.")?;
        client::change_password(&c, &current, &new).map_err(text)
    }).await
}
#[tauri::command] pub async fn sync_devices(app: AppHandle) -> Reply<Vec<Device>> { off_thread(app, |_, s| remote(s)?.devices().map_err(text)).await }
#[tauri::command] pub async fn sync_revoke(app: AppHandle, id: String) -> Reply<()> { off_thread(app, move |_, s| remote(s)?.revoke(&id).map_err(text)).await }

fn sign_in(app: &AppHandle, s: &Arc<AppState>, server: &str, email: &str, password: &str, create: bool) -> Reply<()> {
    if s.session.lock().unwrap().is_some() { return Err("Sign out first.".into()); }
    let device = DeviceInfo { name: device_name(), platform: std::env::consts::OS.into() };
    let session = if create { client::register(server, email, password, device) } else { client::login(server, email, password, device) }.map_err(|e| match e {
        clipstack_core::Error::Decrypt => "The email or password is not correct.".into(),
        e => e.to_string(),
    })?;
    {
        let _guard = s.sync_running.lock().unwrap_or_else(|e| e.into_inner());
        secrets::save_session(&s.profile, &session)?;
        s.store.attach_account(session.keys().map_err(text)?).map_err(text)?;
        *s.session.lock().unwrap() = Some(session);
    }
    let settings = Settings { sync_enabled: true, ..s.settings() };
    s.store.save_settings(&settings).map_err(text)?;
    *s.settings.write().unwrap() = settings.clone();
    let _ = app.emit("settings-changed", settings);
    sync_worker::publish(app, s, |st| *st = SyncStatus { state: "syncing".into(), ..SyncStatus::default() });
    s.wake_sync();
    Ok(())
}
fn sign_out(app: &AppHandle, s: &Arc<AppState>) -> Reply<()> {
    let _guard = s.sync_running.lock().unwrap_or_else(|e| e.into_inner());
    // Best effort: signing out must also work offline.
    if let Some(c) = s.session.lock().unwrap().clone() { let _ = HttpRemote::new(&c).and_then(|r| r.revoke(&c.device_id)); }
    sync_worker::end_session(s);
    sync_worker::publish(app, s, |st| *st = SyncStatus { state: "signedOut".into(), ..SyncStatus::default() });
    history_changed(app, s);
    Ok(())
}
#[tauri::command(async)] pub fn sync_existing(app: AppHandle, s: St) -> Reply<usize> { let n = s.store.sync_existing(&s.settings()).map_err(text)?; history_changed(&app, &s); let _ = app.emit("library-changed", ()); Ok(n) }

fn remote(s: &AppState) -> Reply<HttpRemote> {
    let c = s.session.lock().unwrap().clone().ok_or("Sign in first.")?;
    HttpRemote::new(&c).map_err(text)
}
fn device_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "My computer".into())
}

#[tauri::command(async)] pub fn hide_quick(app: AppHandle) { actions::hide_quick(&app) }
#[tauri::command(async)] pub fn show_main(app: AppHandle, view: Option<String>) { actions::hide_quick(&app); actions::show_main(&app, view.as_deref()) }
#[tauri::command(async)]
pub fn open_link(app: AppHandle, url: String) -> Reply<()> {
    let url = url.trim();
    let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    // Copied text is untrusted: other schemes can start programs.
    if !(url.starts_with("https://") || url.starts_with("http://")) { return Err("Only web links can be opened.".into()); }
    app.opener().open_url(url, None::<&str>).map_err(text)
}
#[tauri::command(async)] pub fn reveal_file(app: AppHandle, path: String) -> Reply<()> { app.opener().reveal_item_in_dir(path).map_err(text) }
