use clipstack_core::{settings::Settings, store::Store, sync::client::Credentials};
use serde::Serialize;
use std::sync::{atomic::AtomicIsize, mpsc::Sender, Mutex, RwLock};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus { pub action: String, pub hotkey: String, pub error: Option<String> }

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    /// signedOut, paused, idle, syncing, offline or error
    pub state: String,
    pub message: Option<String>,
    pub email: Option<String>,
    pub server: Option<String>,
    pub pending: i64,
    pub last_sync: Option<i64>,
}

pub struct AppState {
    pub store: Store,
    pub profile: String,
    pub key_in_file: bool,
    pub settings: RwLock<Settings>,
    pub session: Mutex<Option<Credentials>>,
    /// Held during a sync pass, so signing in or out never happens in the middle of one.
    pub sync_running: Mutex<()>,
    pub sync_status: Mutex<SyncStatus>,
    pub sync_wake: Sender<()>,
    pub hotkeys: Mutex<Vec<HotkeyStatus>>,
    /// The window to return to after pasting from the quick palette.
    pub previous_window: AtomicIsize,
}

impl AppState {
    pub fn settings(&self) -> Settings { self.settings.read().unwrap_or_else(|e| e.into_inner()).clone() }
    pub fn wake_sync(&self) { let _ = self.sync_wake.send(()); }
}
