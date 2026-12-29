//! The boundary between local data and sync. Everything that leaves this
//! device passes through `Outgoing`, which only this file can construct.
use super::blobs::{decode_png, image_digest};
use super::entries::{delete_row, insert, new_id, text_digest, NewRow};
use super::library::{to_snippet, SNIPPET_COLS};
use super::Store;
use crate::classify::{self, preview};
use crate::clock;
use crate::crypto::AccountKeys;
use crate::error::Result;
use crate::model::{Kind, Meta, Pixels, Snippet};
use crate::settings::Settings;
use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordKind { Entry, Snippet, Collection }

impl RecordKind {
    pub fn as_str(self) -> &'static str {
        match self { Self::Entry => "entry", Self::Snippet => "snippet", Self::Collection => "collection" }
    }
    fn table(self) -> &'static str {
        match self { Self::Entry => "entries", Self::Snippet => "snippets", Self::Collection => "collections" }
    }
    fn parse(s: &str) -> Self {
        match s { "snippet" => Self::Snippet, "collection" => Self::Collection, _ => Self::Entry }
    }
}

/// A record cleared for upload. The fields are private and there is no public
/// constructor, so a local-only record cannot be turned into one by mistake.
#[derive(Debug, Clone)]
pub struct Outgoing {
    kind: RecordKind,
    id: String,
    version: String,
    deleted: bool,
    payload: Vec<u8>,
    image: Option<String>,
}

impl Outgoing {
    pub fn kind(&self) -> RecordKind { self.kind }
    pub fn id(&self) -> &str { &self.id }
    pub fn version(&self) -> &str { &self.version }
    pub fn deleted(&self) -> bool { self.deleted }
    pub fn payload(&self) -> &[u8] { &self.payload }
    /// Local hash of an image that has to be uploaded before the record.
    pub fn image(&self) -> Option<&str> { self.image.as_deref() }
}

/// A decrypted, authenticated record from another device.
pub struct Incoming {
    pub kind: RecordKind,
    pub id: String,
    pub version: String,
    pub deleted: bool,
    pub payload: Vec<u8>,
    pub image: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize)]
struct EntryPayload {
    kind: Kind,
    content: Option<String>,
    html: Option<String>,
    rtf: Option<String>,
    source_app: Option<String>,
    captured_at: i64,
    pinned: bool,
    collection_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct CollectionPayload { name: String, color: String, icon: String, position: i64 }

impl Store {
    /// The next records to upload, oldest change first.
    pub fn outbox(&self, s: &Settings, limit: usize) -> Result<Vec<Outgoing>> {
        let c = self.read();
        let mut out = Vec::new();

        let mut stmt = c.prepare_cached("SELECT kind, id, version FROM tombstones ORDER BY version LIMIT ?1")?;
        let rows = stmt.query_map([limit as i64], |r| Ok(Outgoing {
            kind: RecordKind::parse(&r.get::<_, String>(0)?), id: r.get(1)?, version: r.get(2)?, deleted: true, payload: b"{}".to_vec(), image: None,
        }))?;
        for r in rows { out.push(r?); }

        if s.sync_collections {
            let mut stmt = c.prepare_cached("SELECT id, version, name, color, icon, position FROM outbox_collections ORDER BY version LIMIT ?1")?;
            let rows = stmt.query_map([limit as i64], |r| Ok((r.get(0)?, r.get(1)?, CollectionPayload { name: r.get(2)?, color: r.get(3)?, icon: r.get(4)?, position: r.get(5)? })))?;
            for r in rows {
                let (id, version, p) = r?;
                out.push(Outgoing { kind: RecordKind::Collection, id, version, deleted: false, payload: serde_json::to_vec(&p)?, image: None });
            }
        }
        if s.sync_snippets {
            let mut stmt = c.prepare_cached(&format!("SELECT {SNIPPET_COLS} FROM outbox_snippets ORDER BY version LIMIT ?1"))?;
            let rows = stmt.query_map([limit as i64], |r| Ok((to_snippet(r)?, r.get::<_, String>(11)?)))?;
            for r in rows {
                let (sn, version) = r?;
                out.push(Outgoing { kind: RecordKind::Snippet, id: sn.id.clone(), version, deleted: false, payload: serde_json::to_vec(&sn)?, image: None });
            }
        }
        let kinds = Kind::ALL.into_iter().filter(|k| s.syncs_kind(*k)).map(|k| format!("'{}'", k.as_str())).collect::<Vec<_>>().join(",");
        let mut stmt = c.prepare_cached(&format!(
            "SELECT id, version, kind, content, html, rtf, source_app, captured_at, pinned,
                (SELECT c.id FROM collections c WHERE c.id = o.collection_id AND c.scope = 'sync'), blob_hash, uploaded
             FROM outbox_entries o WHERE kind IN ({kinds}) ORDER BY version LIMIT ?1"
        ))?;
        let rows = stmt.query_map([limit as i64], |r| Ok((
            r.get(0)?, r.get(1)?,
            EntryPayload {
                kind: Kind::parse(&r.get::<_, String>(2)?), content: r.get(3)?, html: r.get(4)?, rtf: r.get(5)?,
                source_app: r.get(6)?, captured_at: r.get(7)?, pinned: r.get(8)?, collection_id: r.get(9)?,
            },
            r.get::<_, Option<String>>(10)?, r.get::<_, bool>(11)?,
        )))?;
        // Bounds the request size: always at least one record, then up to about 4 MB.
        let mut bytes = 0;
        for r in rows {
            let (id, version, p, blob, uploaded) = r?;
            let payload = serde_json::to_vec(&p)?;
            bytes += payload.len();
            if bytes > 4 * 1024 * 1024 && !out.is_empty() { break; }
            out.push(Outgoing { kind: RecordKind::Entry, id, version, deleted: false, payload, image: blob.filter(|_| !uploaded) });
        }
        out.truncate(limit);
        Ok(out)
    }

    pub fn pending(&self) -> Result<i64> {
        Ok(self.read().query_row(
            "SELECT (SELECT count(*) FROM outbox_entries) + (SELECT count(*) FROM outbox_snippets)
                  + (SELECT count(*) FROM outbox_collections) + (SELECT count(*) FROM tombstones)", [], |r| r.get(0))?)
    }

    /// The server accepted these versions.
    pub fn acknowledge(&self, sent: &[Outgoing]) -> Result<()> {
        let version = self.clock.tick();
        self.transact(|tx| {
            for o in sent {
                if o.deleted {
                    tx.execute("DELETE FROM tombstones WHERE kind = ?1 AND id = ?2 AND version = ?3", params![o.kind.as_str(), o.id, o.version])?;
                    continue;
                }
                // Stays dirty if it was edited while the request was in flight.
                let known = tx.execute(
                    &format!("UPDATE {} SET uploaded = 1, dirty = (dirty AND version <> ?2) WHERE id = ?1 AND scope = 'sync'", o.kind.table()),
                    params![o.id, o.version],
                )?;
                if known == 0 {
                    // Deleted, or made local, while in flight: the server's copy must go too.
                    tx.execute("INSERT OR REPLACE INTO tombstones VALUES (?1, ?2, ?3)", params![o.kind.as_str(), o.id, version])?;
                }
            }
            Ok(())
        })
    }

    pub fn has_entry(&self, id: &str) -> Result<bool> {
        Ok(self.read().query_row("SELECT EXISTS (SELECT 1 FROM entries WHERE id = ?1)", [id], |r| r.get(0))?)
    }

    /// Merges a page of remote records and saves the new cursor in one transaction,
    /// so a crash repeats the page instead of skipping it. Returns how many changed something.
    pub fn apply(&self, records: &[Incoming], cursor: i64) -> Result<usize> {
        let mut images: Vec<Option<(String, Pixels, i64)>> = Vec::with_capacity(records.len());
        for r in records {
            images.push(match &r.image {
                Some(png) => {
                    let px = decode_png(png)?;
                    let hash = self.keys.hash(&image_digest(&px));
                    self.save_image(&hash, &px, png)?;
                    Some((hash, Pixels { rgba: Vec::new(), ..px }, png.len() as i64))
                }
                None => None,
            });
            self.clock.observe(&r.version);
        }
        let mut blobs = Vec::new();
        let changed = self.transact(|tx| {
            let mut changed = 0;
            for (r, image) in records.iter().zip(&images) {
                changed += self.apply_one(tx, r, image.as_ref(), &mut blobs)? as usize;
            }
            tx.execute("INSERT INTO kv VALUES ('sync_cursor', ?1) ON CONFLICT (key) DO UPDATE SET value = excluded.value", [cursor.to_string()])?;
            Ok(changed)
        })?;
        blobs.extend(images.into_iter().flatten().map(|i| i.0));
        self.drop_unused_blobs(&self.write(), &blobs)?;
        Ok(changed)
    }

    fn apply_one(&self, tx: &Transaction, r: &Incoming, image: Option<&(String, Pixels, i64)>, blobs: &mut Vec<String>) -> Result<bool> {
        let table = r.kind.table();
        let local: Option<(String, String, bool)> = tx.query_row(
            &format!("SELECT scope, version, dirty FROM {table} WHERE id = ?1"), [&r.id], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).optional()?;
        let waiting: Option<String> = tx.query_row("SELECT version FROM tombstones WHERE kind = ?1 AND id = ?2", [r.kind.as_str(), &r.id], |x| x.get(0)).optional()?;

        if waiting.is_some_and(|v| v >= r.version) {
            return Ok(false);
        }
        let mut was_dirty = false;
        if let Some((scope, version, dirty)) = &local {
            // The user keeps this one on the device: sync does not touch it.
            if scope == "local" {
                return Ok(false);
            }
            if *version > r.version {
                if scope == "detached" && !r.deleted {
                    tx.execute(&format!("UPDATE {table} SET scope = 'sync', dirty = 1, uploaded = 1 WHERE id = ?1"), [&r.id])?;
                }
                return Ok(false);
            }
            if *version == r.version {
                tx.execute(&format!("UPDATE {table} SET scope = 'sync', dirty = 0, uploaded = 1 WHERE id = ?1"), [&r.id])?;
                return Ok(false);
            }
            was_dirty = *dirty;
        }
        tx.execute("DELETE FROM tombstones WHERE kind = ?1 AND id = ?2", [r.kind.as_str(), &r.id])?;

        if r.deleted {
            match r.kind {
                RecordKind::Entry => delete_row(tx, &r.id, None, blobs)?,
                RecordKind::Snippet => { tx.execute("DELETE FROM snippets WHERE id = ?1", [&r.id])?; }
                RecordKind::Collection => { tx.execute("DELETE FROM collections WHERE id = ?1", [&r.id])?; }
            }
            return Ok(local.is_some());
        }

        match r.kind {
            RecordKind::Entry => {
                let p: EntryPayload = serde_json::from_slice(&r.payload)?;
                if local.is_some() {
                    tx.execute(
                        "UPDATE entries SET html = coalesce(?2, html), rtf = coalesce(?3, rtf), captured_at = ?4, pinned = ?5,
                            collection_id = ?6, version = ?7, scope = 'sync', dirty = 0, uploaded = 1 WHERE id = ?1",
                        params![r.id, p.html, p.rtf, p.captured_at, p.pinned, p.collection_id, r.version],
                    )?;
                    return Ok(true);
                }
                let (hash, kind, meta, size, text_preview) = match (&p.content, image) {
                    (Some(text), _) if !matches!(p.kind, Kind::Image | Kind::Files) => {
                        let (_, mut meta) = classify::classify(text, p.html.as_deref());
                        meta.language = meta.language.filter(|_| p.kind == Kind::Code);
                        (self.keys.hash(&text_digest(text)), p.kind, meta, text.len() as i64, preview(text))
                    }
                    (None, Some((hash, px, size))) => (hash.clone(), Kind::Image,
                        Meta { width: Some(px.width), height: Some(px.height), ..Meta::default() }, *size, format!("{} × {} image", px.width, px.height)),
                    _ => return Ok(false),
                };
                // The same content already exists here as a local-only entry, which wins.
                let exists: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM entries WHERE hash = ?1)", [&hash], |x| x.get(0))?;
                if exists {
                    return Ok(false);
                }
                insert(tx, &NewRow {
                    id: r.id.clone(), blob_hash: (kind == Kind::Image).then(|| hash.clone()), hash, kind,
                    content: p.content, html: p.html, rtf: p.rtf, secret: None, preview: text_preview, meta, size,
                    source_app: p.source_app, captured_at: p.captured_at, pinned: p.pinned, collection_id: p.collection_id,
                    sensitive: None, expires_at: None, sync: true, version: r.version.clone(), dirty: false,
                })?;
            }
            RecordKind::Snippet => {
                let p: Snippet = serde_json::from_slice(&r.payload)?;
                if was_dirty {
                    // Both devices edited it. Keep the losing edit rather than discard someone's writing.
                    let differs: bool = tx.query_row("SELECT content <> ?2 FROM snippets WHERE id = ?1", [&r.id, &p.content], |x| x.get(0))?;
                    if differs {
                        tx.execute(
                            "INSERT INTO snippets (id, title, content, category, tags, updated_at, scope, version, dirty)
                             SELECT ?2, title || ' (conflict copy)', content, category, tags, updated_at, 'sync', ?3, 1 FROM snippets WHERE id = ?1",
                            params![r.id, new_id(), self.clock.tick()],
                        )?;
                    }
                }
                tx.execute(
                    "INSERT INTO snippets (id, title, content, category, tags, favorite, expansion, shortcut, updated_at, scope, version, uploaded)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'sync',?10,1)
                     ON CONFLICT (id) DO UPDATE SET title = ?2, content = ?3, category = ?4, tags = ?5, favorite = ?6, expansion = ?7,
                        shortcut = ?8, updated_at = ?9, scope = 'sync', version = ?10, dirty = 0, uploaded = 1",
                    params![r.id, p.title, p.content, p.category, serde_json::to_string(&p.tags)?, p.favorite, p.trigger, p.shortcut, p.updated_at, r.version],
                )?;
            }
            RecordKind::Collection => {
                let p: CollectionPayload = serde_json::from_slice(&r.payload)?;
                tx.execute(
                    "INSERT INTO collections (id, name, color, icon, position, scope, version, uploaded) VALUES (?1,?2,?3,?4,?5,'sync',?6,1)
                     ON CONFLICT (id) DO UPDATE SET name = ?2, color = ?3, icon = ?4, position = ?5, scope = 'sync', version = ?6, dirty = 0, uploaded = 1",
                    params![r.id, p.name, p.color, p.icon, p.position, r.version],
                )?;
            }
        }
        Ok(true)
    }

    pub fn sync_cursor(&self) -> Result<i64> {
        Ok(self.kv("sync_cursor")?.and_then(|c| c.parse().ok()).unwrap_or(0))
    }

    /// Starts syncing with an account. Existing data stays local until opted in.
    pub fn attach_account(&self, keys: AccountKeys) -> Result<()> {
        self.set_kv("sync_cursor", "0")?;
        self.set_account(Some(keys));
        Ok(())
    }

    /// Keeps all data on the device but cuts its link to the account, so that signing in
    /// to another account does not upload it there.
    pub fn detach_account(&self) -> Result<()> {
        self.set_account(None);
        self.transact(|tx| {
            for t in ["entries", "snippets", "collections"] {
                tx.execute(&format!("UPDATE {t} SET scope = 'detached', dirty = 0, uploaded = 0 WHERE scope = 'sync'"), [])?;
            }
            tx.execute("DELETE FROM tombstones", [])?;
            tx.execute("DELETE FROM kv WHERE key = 'sync_cursor'", [])?;
            Ok(())
        })
    }

    /// Is this version from a clock that is far ahead? The server refuses those.
    pub fn valid_version(v: &str) -> bool {
        clock::parse(v).is_some()
    }
}
