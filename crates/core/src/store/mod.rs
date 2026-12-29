//! Local persistence. One writer connection and one reader connection, so a
//! slow search never delays capture.
mod blobs;
mod entries;
mod library;
mod outbox;

pub use blobs::{decode_png, encode_png};
pub use outbox::{Incoming, Outgoing, RecordKind};

use crate::clock::Clock;
use crate::crypto::{AccountKeys, Key, LocalKeys};
use crate::error::Result;
use crate::settings::Settings;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, RwLock};
use std::time::Duration;

const MIGRATIONS: &[&str] = &[include_str!("schema_1.sql")];

pub struct Store {
    dir: PathBuf,
    writer: Mutex<Connection>,
    reader: Mutex<Connection>,
    keys: LocalKeys,
    pub clock: Clock,
    account: RwLock<Option<AccountKeys>>,
}

fn connect(path: &Path) -> Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(Duration::from_secs(5))?;
    c.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA secure_delete = ON;
         PRAGMA cache_size = -32000; PRAGMA temp_store = MEMORY;",
    )?;
    Ok(c)
}

fn migrate(c: &mut Connection) -> Result<()> {
    let done: usize = c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    if done > MIGRATIONS.len() {
        return Err(crate::Error::invalid("This history was created by a newer version of ClipStack."));
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(done) {
        let tx = c.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

impl Store {
    pub fn open(dir: &Path, master: &Key) -> Result<Self> {
        std::fs::create_dir_all(dir.join("images"))?;
        std::fs::create_dir_all(dir.join("thumbs"))?;
        let path = dir.join("clipstack.db");
        let mut writer = connect(&path)?;
        migrate(&mut writer)?;
        let device = match kv_get(&writer, "device")? {
            Some(d) => d,
            None => {
                let d = uuid::Uuid::new_v4().simple().to_string();
                kv_set(&writer, "device", &d)?;
                d
            }
        };
        let clock = Clock::new(&device);
        for table in ["entries", "snippets", "collections", "tombstones"] {
            let latest: Option<String> = writer.query_row(&format!("SELECT max(version) FROM {table}"), [], |r| r.get(0))?;
            clock.observe(latest.as_deref().unwrap_or(""));
        }
        let reader = connect(&path)?;
        let store = Self {
            dir: dir.to_path_buf(),
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
            keys: LocalKeys::new(master),
            clock,
            account: RwLock::new(None),
        };
        store.check_key()?;
        store.sweep_blobs()?;
        Ok(store)
    }

    /// If the keychain entry was lost and replaced, stored secrets cannot be read any more.
    /// Drop those, re-hash the rest, and keep the user's history usable.
    fn check_key(&self) -> Result<()> {
        let check = self.keys.hash(&crate::crypto::digest("key check", &[]));
        let stored = self.kv("key_check")?;
        if stored.as_ref() == Some(&check) {
            return Ok(());
        }
        self.transact(|tx| {
            if stored.is_some() {
                tx.execute("DELETE FROM entries WHERE sensitive IS NOT NULL", [])?;
                let rows: Vec<(i64, String, String)> = tx.prepare("SELECT seq, kind, content FROM entries WHERE content IS NOT NULL")?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
                for (seq, kind, content) in rows {
                    let tag = if kind == "files" { "files" } else { "text" };
                    let hash = self.keys.hash(&crate::crypto::digest(tag, &[content.as_bytes()]));
                    tx.execute("UPDATE entries SET hash = ?2 WHERE seq = ?1", rusqlite::params![seq, hash])?;
                }
            }
            kv_set(tx, "key_check", &check)
        })
    }

    // A panic while holding a lock leaves SQLite itself consistent, so poisoning is ignored.
    fn write(&self) -> MutexGuard<'_, Connection> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn read(&self) -> MutexGuard<'_, Connection> {
        self.reader.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn transact<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut c = self.write();
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    pub fn account(&self) -> Option<AccountKeys> {
        self.account.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn set_account(&self, keys: Option<AccountKeys>) {
        *self.account.write().unwrap_or_else(|e| e.into_inner()) = keys;
    }

    pub fn settings(&self) -> Result<Settings> {
        let raw = kv_get(&self.read(), "settings")?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        kv_set(&self.write(), "settings", &serde_json::to_string(s)?)
    }
    pub fn kv(&self, key: &str) -> Result<Option<String>> {
        kv_get(&self.read(), key)
    }
    pub fn set_kv(&self, key: &str, value: &str) -> Result<()> {
        kv_set(&self.write(), key, value)
    }
}

fn kv_get(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}
fn kv_set(c: &Connection, key: &str, value: &str) -> Result<()> {
    c.execute("INSERT INTO kv VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value", [key, value])?;
    Ok(())
}
