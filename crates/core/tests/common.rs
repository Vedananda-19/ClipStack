#![allow(dead_code)]
use clipstack_core::error::{Error, Result};
use clipstack_core::model::*;
use clipstack_core::settings::Settings;
use clipstack_core::store::Store;
use clipstack_core::sync::{protocol::*, Remote};
use std::collections::HashMap;
use std::sync::Mutex;

pub struct Temp { pub store: Store, pub dir: tempfile::TempDir }
impl std::ops::Deref for Temp { type Target = Store; fn deref(&self) -> &Store { &self.store } }

pub fn store() -> Temp {
    let dir = tempfile::tempdir().unwrap();
    Temp { store: Store::open(dir.path(), &[7; 32]).unwrap(), dir }
}
pub fn text(t: &str) -> Clip { Clip { text: Some(t.into()), source_app: Some("Editor".into()), ..Clip::default() } }
pub fn pixels(seed: u8) -> Pixels { Pixels { width: 900, height: 600, rgba: (0..900 * 600 * 4).map(|i| (i as u8).wrapping_mul(seed) | 1).collect() } }
pub fn added(i: Ingest) -> String { match i { Ingest::Added(id) => id, other => panic!("expected Added, got {other:?}") } }
pub fn syncing() -> Settings { Settings { sync_enabled: true, sync_images: true, ..Settings::default() } }
pub fn all(s: &Store) -> Vec<Entry> { s.list(&Query::default()).unwrap().entries }

/// An in-memory server that also records everything it was ever sent.
#[derive(Default)]
pub struct FakeServer { items: Mutex<HashMap<(String, String), (i64, WireItem)>>, blobs: Mutex<HashMap<String, Vec<u8>>>, seq: Mutex<i64>, pub seen: Mutex<Vec<WireItem>>, pub offline: Mutex<bool> }

impl FakeServer {
    fn check(&self) -> Result<()> { if *self.offline.lock().unwrap() { Err(Error::Offline("test".into())) } else { Ok(()) } }
}
impl Remote for FakeServer {
    fn push(&self, items: &[WireItem]) -> Result<Vec<PushStatus>> {
        self.check()?;
        self.seen.lock().unwrap().extend_from_slice(items);
        let mut stored = self.items.lock().unwrap();
        Ok(items.iter().map(|i| {
            let key = (i.kind.as_str().to_string(), i.id.clone());
            if stored.get(&key).is_some_and(|(_, old)| old.version >= i.version) { return PushStatus::Stale; }
            let mut seq = self.seq.lock().unwrap();
            *seq += 1;
            if i.deleted { self.blobs.lock().unwrap().remove(&i.id); }
            stored.insert(key, (*seq, i.clone()));
            PushStatus::Applied
        }).collect())
    }
    fn pull(&self, since: i64, limit: u32) -> Result<PullPage> {
        self.check()?;
        let mut rows: Vec<_> = self.items.lock().unwrap().values().filter(|(s, _)| *s > since).cloned().collect();
        rows.sort_by_key(|r| r.0);
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        Ok(PullPage { cursor: rows.last().map_or(since, |r| r.0), more, items: rows.into_iter().map(|r| r.1).collect() })
    }
    fn put_blob(&self, id: &str, sealed: Vec<u8>) -> Result<()> { self.check()?; self.blobs.lock().unwrap().insert(id.into(), sealed); Ok(()) }
    fn get_blob(&self, id: &str) -> Result<Vec<u8>> { self.check()?; self.blobs.lock().unwrap().get(id).cloned().ok_or(Error::NotFound) }
}
