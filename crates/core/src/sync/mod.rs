//! Sync engine: pull, merge, push. Safe to interrupt at any point.
pub mod client;
pub mod protocol;

use crate::crypto::AccountKeys;
use crate::error::{Error, Result};
use crate::settings::Settings;
use crate::store::{Incoming, Outgoing, Store};
use protocol::*;

/// What the engine needs from a server. Implemented over HTTP and, in tests, in memory.
pub trait Remote {
    fn push(&self, items: &[WireItem]) -> Result<Vec<PushStatus>>;
    fn pull(&self, since: i64, limit: u32) -> Result<PullPage>;
    fn put_blob(&self, id: &str, sealed: Vec<u8>) -> Result<()>;
    fn get_blob(&self, id: &str) -> Result<Vec<u8>>;
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Report {
    pub received: usize,
    pub sent: usize,
    /// Records the server refused, for example because this device's clock is far ahead.
    pub rejected: usize,
}

const PAGE: u32 = 200;
const BATCH: usize = 100;

fn aad(kind: &str, id: &str, version: &str, deleted: bool) -> String {
    format!("{kind}|{id}|{version}|{deleted}")
}

fn seal(keys: &AccountKeys, o: &Outgoing) -> WireItem {
    WireItem {
        kind: o.kind(),
        id: o.id().into(),
        version: o.version().into(),
        deleted: o.deleted(),
        payload: keys.seal_record(&aad(o.kind().as_str(), o.id(), o.version(), o.deleted()), o.payload()),
    }
}

pub fn sync_once(store: &Store, keys: &AccountKeys, remote: &dyn Remote, settings: &Settings) -> Result<Report> {
    let mut report = Report { received: pull(store, keys, remote)?, ..Report::default() };
    // Bounded, so a server that keeps answering "stale" cannot spin this loop.
    for _ in 0..1_000 {
        let batch = store.outbox(settings, BATCH)?;
        if batch.is_empty() {
            break;
        }
        for o in &batch {
            if let Some(hash) = o.image() {
                remote.put_blob(o.id(), keys.seal_blob(o.id(), &store.image_bytes(hash, false)?))?;
            }
        }
        let wire: Vec<WireItem> = batch.iter().map(|o| seal(keys, o)).collect();
        let statuses = remote.push(&wire)?;
        if statuses.len() != batch.len() {
            return Err(Error::invalid("The sync server sent an unexpected reply."));
        }
        let accepted: Vec<Outgoing> = batch.iter().zip(&statuses).filter(|(_, s)| **s == PushStatus::Applied).map(|(o, _)| o.clone()).collect();
        store.acknowledge(&accepted)?;
        report.sent += accepted.len();
        report.rejected += statuses.iter().filter(|s| **s == PushStatus::Rejected).count();
        if statuses.contains(&PushStatus::Stale) {
            report.received += pull(store, keys, remote)?;
        }
        if accepted.is_empty() {
            break;
        }
    }
    Ok(report)
}

fn pull(store: &Store, keys: &AccountKeys, remote: &dyn Remote) -> Result<usize> {
    let mut received = 0;
    loop {
        let since = store.sync_cursor()?;
        let page = remote.pull(since, PAGE)?;
        let mut records = Vec::with_capacity(page.items.len());
        for item in &page.items {
            if !Store::valid_version(&item.version) {
                return Err(Error::Decrypt);
            }
            let plain = keys.open_record(&aad(item.kind.as_str(), &item.id, &item.version, item.deleted), &item.payload)?;
            let is_image = item.kind == crate::store::RecordKind::Entry && !item.deleted
                && serde_json::from_slice::<serde_json::Value>(&plain)?["kind"] == "image";
            let image = if is_image && !store.has_entry(&item.id)? {
                match remote.get_blob(&item.id) {
                    Ok(sealed) => Some(keys.open_blob(&item.id, &sealed)?.to_vec()),
                    // Deleted since this page was read. The deletion arrives on a later page.
                    Err(Error::NotFound) => None,
                    Err(e) => return Err(e),
                }
            } else {
                None
            };
            records.push(Incoming {
                kind: item.kind, id: item.id.clone(), version: item.version.clone(), deleted: item.deleted, payload: plain.to_vec(), image,
            });
        }
        received += store.apply(&records, page.cursor.max(since))?;
        if !page.more || page.cursor <= since {
            return Ok(received);
        }
    }
}
