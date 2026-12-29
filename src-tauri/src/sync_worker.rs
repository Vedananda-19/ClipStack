use crate::{secrets, state::{AppState, SyncStatus}};
use clipstack_core::{clock::now_ms, error::Error, sync::{client::HttpRemote, sync_once}};
use std::sync::{mpsc::{Receiver, RecvTimeoutError}, Arc};
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter};

const POLL: Duration = Duration::from_secs(30);

pub fn start(app: AppHandle, state: Arc<AppState>, wake: Receiver<()>) {
    thread::spawn(move || {
        let mut failures = 0u32;
        loop {
            let delay = match pass(&app, &state) {
                Outcome::Fine => { failures = 0; POLL }
                Outcome::Failed => {
                    failures += 1;
                    // 5 s, 10 s, 20 s ... up to 5 minutes, plus up to 25% so devices do not retry together.
                    let base = (5_000u64 << failures.min(7).saturating_sub(1)).min(300_000);
                    Duration::from_millis(base + now_ms() as u64 % (base / 4))
                }
            };
            match wake.recv_timeout(delay) {
                Ok(()) => {
                    // Group a burst of copies into one request.
                    thread::sleep(Duration::from_millis(1_200));
                    while wake.try_recv().is_ok() {}
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

enum Outcome { Fine, Failed }

fn pass(app: &AppHandle, state: &Arc<AppState>) -> Outcome {
    let guard = state.sync_running.lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = state.session.lock().unwrap().clone() else {
        publish(app, state, |s| if s.state != "signedOut" { *s = SyncStatus { state: "signedOut".into(), message: s.message.take(), ..SyncStatus::default() } });
        return Outcome::Fine;
    };
    let settings = state.settings();
    if !settings.sync_enabled {
        publish(app, state, |s| s.state = "paused".into());
        return Outcome::Fine;
    }
    publish(app, state, |s| s.state = "syncing".into());
    let result = session.keys().and_then(|k| sync_once(&state.store, &k, &HttpRemote::new(&session)?, &settings));
    match result {
        Ok(report) => {
            if report.received > 0 {
                let _ = app.emit("history-changed", ());
                let _ = app.emit("library-changed", ());
            }
            publish(app, state, |s| {
                s.last_sync = Some(now_ms());
                (s.state, s.message) = if report.rejected > 0 {
                    ("error".into(), Some("The server refused some records. Check that this computer's date and time are correct.".into()))
                } else { ("idle".into(), None) };
            });
            Outcome::Fine
        }
        Err(Error::Unauthorized) => {
            end_session(state);
            drop(guard);
            publish(app, state, |s| *s = SyncStatus { state: "signedOut".into(), message: Some("This device was signed out. Your history is still here.".into()), ..SyncStatus::default() });
            Outcome::Fine
        }
        Err(e) => {
            log::warn!("sync: {e}");
            let offline = matches!(e, Error::Offline(_));
            publish(app, state, |s| { s.state = if offline { "offline" } else { "error" }.into(); s.message = Some(e.to_string()); });
            Outcome::Failed
        }
    }
}

/// Call while holding `sync_running`.
pub fn end_session(state: &AppState) {
    *state.session.lock().unwrap() = None;
    secrets::clear_session(&state.profile);
    if let Err(e) = state.store.detach_account() { log::error!("could not detach the account: {e}"); }
}

pub fn publish(app: &AppHandle, state: &AppState, change: impl FnOnce(&mut SyncStatus)) {
    let session = state.session.lock().unwrap().as_ref().map(|c| (c.email.clone(), c.server.clone()));
    let status = {
        let mut s = state.sync_status.lock().unwrap();
        change(&mut s);
        (s.email, s.server) = session.unzip();
        s.pending = state.store.pending().unwrap_or(0);
        s.clone()
    };
    let _ = app.emit("sync-status", status);
}
