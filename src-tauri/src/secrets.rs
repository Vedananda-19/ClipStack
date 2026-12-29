//! Keys and session tokens live in the OS keychain, never in the database.
use clipstack_core::{crypto::{random, Key}, sync::client::Credentials};
use std::path::Path;

fn entry(profile: &str, name: &str) -> keyring::Result<keyring::Entry> {
    keyring::Entry::new(&format!("ClipStack{profile}"), name)
}

/// The device key, and whether it had to be kept in a file because there is no keychain.
pub fn device_key(dir: &Path, profile: &str) -> std::io::Result<(Key, bool)> {
    let file = dir.join("device.key");
    let from_file = || std::fs::read(&file).ok().and_then(|b| Key::try_from(b).ok());
    let found = entry(profile, "device-key").and_then(|e| e.get_secret());
    if let Ok(Ok(key)) = found.as_ref().map(|k| Key::try_from(k.as_slice())) {
        return Ok((key, false));
    }
    if let Some(key) = from_file() {
        return Ok((key, true));
    }
    let key = random::<32>();
    if matches!(found, Err(keyring::Error::NoEntry)) && entry(profile, "device-key").and_then(|e| e.set_secret(&key)).is_ok() {
        return Ok((key, false));
    }
    log::warn!("no usable keychain: keeping the device key in a file");
    std::fs::create_dir_all(dir)?;
    std::fs::write(&file, key)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok((key, true))
}

pub fn load_session(profile: &str) -> Option<Credentials> {
    serde_json::from_slice(&entry(profile, "sync-session").ok()?.get_secret().ok()?).ok()
}
pub fn save_session(profile: &str, c: &Credentials) -> Result<(), String> {
    let json = serde_json::to_vec(c).map_err(|e| e.to_string())?;
    entry(profile, "sync-session").and_then(|e| e.set_secret(&json)).map_err(|e| format!("The system keychain refused the sign-in: {e}"))
}
pub fn clear_session(profile: &str) {
    if let Ok(e) = entry(profile, "sync-session") { let _ = e.delete_credential(); }
}
