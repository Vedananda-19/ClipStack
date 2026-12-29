use super::blobs::{decode_png, encode_png, image_digest};
use super::Store;
use crate::classify::{self, preview};
use crate::clock::now_ms;
use crate::crypto::{digest, Key};
use crate::error::{Error, Result};
use crate::model::*;
use crate::sensitive;
use crate::settings::{SensitiveMode, Settings};
use rusqlite::{params, types::Value, OptionalExtension, Row, Transaction};

/// Larger text stays local, to keep sync records a reasonable size.
const MAX_SYNC_BYTES: usize = 4 * 1024 * 1024;
const COLS: &str = "seq, id, kind, preview, meta, size, blob_hash, source_app, captured_at, created_at,
    use_count, pinned, collection_id, sensitive, expires_at, scope";

pub(super) fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn to_entry(r: &Row) -> rusqlite::Result<Entry> {
    Ok(Entry {
        seq: r.get(0)?,
        id: r.get(1)?,
        kind: Kind::parse(&r.get::<_, String>(2)?),
        preview: r.get(3)?,
        meta: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
        size: r.get(5)?,
        blob_hash: r.get(6)?,
        source_app: r.get(7)?,
        captured_at: r.get(8)?,
        created_at: r.get(9)?,
        use_count: r.get(10)?,
        pinned: r.get(11)?,
        collection_id: r.get(12)?,
        sensitive: r.get(13)?,
        expires_at: r.get(14)?,
        synced: r.get::<_, String>(15)? == "sync",
    })
}

pub(super) fn text_digest(text: &str) -> Key {
    digest("text", &[text.as_bytes()])
}

/// A row about to be inserted, from capture or from sync.
pub(super) struct NewRow {
    pub id: String,
    pub hash: String,
    pub kind: Kind,
    pub content: Option<String>,
    pub html: Option<String>,
    pub rtf: Option<String>,
    pub secret: Option<Vec<u8>>,
    pub blob_hash: Option<String>,
    pub preview: String,
    pub meta: Meta,
    pub size: i64,
    pub source_app: Option<String>,
    pub captured_at: i64,
    pub pinned: bool,
    pub collection_id: Option<String>,
    pub sensitive: Option<String>,
    pub expires_at: Option<i64>,
    pub sync: bool,
    pub version: String,
    pub dirty: bool,
}

pub(super) fn insert(tx: &Transaction, r: &NewRow) -> Result<()> {
    tx.prepare_cached(
        "INSERT INTO entries (id, hash, kind, content, html, rtf, secret, blob_hash, preview, meta, size, source_app,
            captured_at, created_at, pinned, collection_id, sensitive, expires_at, scope, version, dirty, uploaded)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
    )?
    .execute(params![
        r.id, r.hash, r.kind.as_str(), r.content, r.html, r.rtf, r.secret, r.blob_hash, r.preview,
        serde_json::to_string(&r.meta)?, r.size, r.source_app, r.captured_at, r.pinned, r.collection_id,
        r.sensitive, r.expires_at, if r.sync { "sync" } else { "local" }, r.version, r.dirty, r.sync && !r.dirty,
    ])?;
    Ok(())
}

impl Store {
    pub fn ingest(&self, clip: &Clip, s: &Settings) -> Result<Ingest> {
        self.ingest_at(clip, s, now_ms())
    }

    /// Applies the capture rules to a clipboard state and stores it if they allow.
    pub fn ingest_at(&self, clip: &Clip, s: &Settings, now: i64) -> Result<Ingest> {
        if s.paused {
            return Ok(Ingest::Skipped("paused"));
        }
        if clip.concealed {
            return Ok(Ingest::Skipped("marked private by its app"));
        }
        if s.excludes_app(clip.source_app.as_deref().unwrap_or(""), clip.source_path.as_deref().unwrap_or("")) {
            return Ok(Ingest::Skipped("excluded app"));
        }
        let text = clip.text.as_deref().filter(|t| !t.trim().is_empty());
        if !clip.files.is_empty() {
            if !s.capture_files {
                return Ok(Ingest::Skipped("files are turned off"));
            }
            self.ingest_files(clip, now)
        } else if let Some(text) = text {
            self.ingest_text(clip, text, s, now)
        } else if let Some(pixels) = &clip.image {
            if !s.capture_images {
                return Ok(Ingest::Skipped("images are turned off"));
            }
            self.ingest_image(clip, pixels, s, now)
        } else {
            Ok(Ingest::Skipped("empty"))
        }
    }

    fn ingest_text(&self, clip: &Clip, text: &str, s: &Settings, now: i64) -> Result<Ingest> {
        let max = s.max_text_kb as usize * 1024;
        if text.len() > max {
            return Ok(Ingest::Skipped("too large"));
        }
        let secret = sensitive::detect(text, s.detect_passwords);
        if secret.is_some() && s.sensitive_mode == SensitiveMode::Exclude {
            return Ok(Ingest::Skipped("sensitive"));
        }
        let digest = text_digest(text);
        let (html, rtf) = if secret.is_some() { (None, None) } else {
            (clip.html.clone().filter(|h| h.len() <= max), clip.rtf.clone().filter(|h| h.len() <= max))
        };
        let expires_at = (secret.is_some() && s.sensitive_expire_minutes > 0)
            .then(|| now + s.sensitive_expire_minutes as i64 * 60_000);
        let (kind, meta) = classify::classify(text, html.as_deref());
        let total = text.len() + html.as_ref().map_or(0, String::len) + rtf.as_ref().map_or(0, String::len);
        let account = self.account().filter(|_| secret.is_none() && s.syncs_kind(kind) && total <= MAX_SYNC_BYTES);
        let id = account.as_ref().map_or_else(new_id, |a| a.content_id(&digest));
        self.commit(NewRow {
            hash: self.keys.hash(&digest),
            kind,
            content: secret.is_none().then(|| text.to_string()),
            secret: secret.map(|_| self.keys.seal(&id, text)),
            preview: match secret {
                Some(reason) => format!("{reason} · {} characters", meta.chars),
                None => preview(text),
            },
            html,
            rtf,
            blob_hash: None,
            meta,
            size: text.len() as i64,
            source_app: clip.source_app.clone(),
            captured_at: now,
            pinned: false,
            collection_id: None,
            sensitive: secret.map(String::from),
            expires_at,
            sync: account.is_some(),
            version: if account.is_some() { self.clock.tick() } else { String::new() },
            dirty: account.is_some(),
            id,
        })
    }

    fn ingest_files(&self, clip: &Clip, now: i64) -> Result<Ingest> {
        let content = clip.files.join("\n");
        let names: Vec<&str> = clip.files.iter().take(6)
            .map(|p| p.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(p)).collect();
        self.commit(NewRow {
            id: new_id(),
            hash: self.keys.hash(&digest("files", &[content.as_bytes()])),
            kind: Kind::Files,
            preview: names.join("\n"),
            meta: Meta { items: clip.files.len() as u32, ..Meta::default() },
            size: content.len() as i64,
            content: Some(content),
            html: None, rtf: None, secret: None, blob_hash: None,
            source_app: clip.source_app.clone(),
            captured_at: now,
            pinned: false, collection_id: None, sensitive: None, expires_at: None,
            sync: false, version: String::new(), dirty: false,
        })
    }

    fn ingest_image(&self, clip: &Clip, pixels: &Pixels, s: &Settings, now: i64) -> Result<Ingest> {
        let digest = image_digest(pixels);
        let hash = self.keys.hash(&digest);
        if let Some(id) = self.bump(&hash, clip.source_app.as_deref(), None, None, None, now)? {
            return Ok(Ingest::Bumped(id));
        }
        let png = encode_png(pixels)?;
        if png.len() as u64 > s.max_image_mb * 1024 * 1024 {
            return Ok(Ingest::Skipped("too large"));
        }
        self.save_image(&hash, pixels, &png)?;
        let account = self.account().filter(|_| s.syncs_kind(Kind::Image));
        self.commit(NewRow {
            id: account.as_ref().map_or_else(new_id, |a| a.content_id(&digest)),
            kind: Kind::Image,
            preview: format!("{} × {} image", pixels.width, pixels.height),
            meta: Meta { width: Some(pixels.width), height: Some(pixels.height), ..Meta::default() },
            size: png.len() as i64,
            blob_hash: Some(hash.clone()),
            hash,
            content: None, html: None, rtf: None, secret: None,
            source_app: clip.source_app.clone(),
            captured_at: now,
            pinned: false, collection_id: None, sensitive: None, expires_at: None,
            sync: account.is_some(),
            version: if account.is_some() { self.clock.tick() } else { String::new() },
            dirty: account.is_some(),
        })
    }

    fn commit(&self, row: NewRow) -> Result<Ingest> {
        if let Some(id) = self.bump(&row.hash, row.source_app.as_deref(), row.html.as_deref(), row.rtf.as_deref(), row.expires_at, row.captured_at)? {
            return Ok(Ingest::Bumped(id));
        }
        self.transact(|tx| {
            insert(tx, &row)?;
            cancel_tombstone(tx, "entry", &row.id)
        })?;
        Ok(Ingest::Added(row.id))
    }

    /// If the content is already stored, moves it to the top and returns its ID.
    fn bump(&self, hash: &str, app: Option<&str>, html: Option<&str>, rtf: Option<&str>, expires: Option<i64>, now: i64) -> Result<Option<String>> {
        let version = self.clock.tick();
        Ok(self.write().prepare_cached(
            "UPDATE entries SET captured_at = ?2, source_app = coalesce(?3, source_app),
                html = CASE WHEN sensitive IS NULL THEN coalesce(?4, html) END,
                rtf  = CASE WHEN sensitive IS NULL THEN coalesce(?5, rtf) END,
                expires_at = CASE WHEN expires_at IS NULL THEN NULL ELSE coalesce(?6, expires_at) END,
                version = ?7, dirty = (scope = 'sync')
             WHERE hash = ?1 RETURNING id",
        )?.query_row(params![hash, now, app, html, rtf, expires, version], |r| r.get(0)).optional()?)
    }

    pub fn list(&self, q: &Query) -> Result<Page> {
        let limit = q.limit.unwrap_or(100).clamp(1, 500) as usize;
        // A common word matches tens of thousands of rows, and collecting them all from the index
        // to show the newest 100 is slow. Those are usually among recent rows, so look there first.
        let mut entries = match recent_match(&q.text) {
            Some(text) => self.fetch(q, text, Some(RECENT_WINDOW), limit + 1)?,
            None => Vec::new(),
        };
        if entries.len() <= limit {
            entries = self.fetch(q, text_filter(&q.text), None, limit + 1)?;
        }
        let more = entries.len() > limit;
        entries.truncate(limit);
        let next = entries.last().filter(|_| more).map(|e| Cursor { captured_at: e.captured_at, seq: e.seq });
        Ok(Page { entries, next })
    }

    fn fetch(&self, q: &Query, text: Filter, window: Option<usize>, limit: usize) -> Result<Vec<Entry>> {
        let mut rows = row_filter(q);
        if let Some(c) = q.cursor {
            rows.add("(captured_at, seq) < (?, ?)", [c.captured_at.into(), c.seq.into()]);
        }
        const ORDER: &str = "ORDER BY captured_at DESC, seq DESC LIMIT";
        let sql = match window {
            Some(n) => format!("SELECT {COLS} FROM (SELECT * FROM entries WHERE {} {ORDER} {n}) WHERE {} {ORDER} {limit}", rows.sql(), text.sql()),
            None => format!("SELECT {COLS} FROM entries WHERE {} AND {} {ORDER} {limit}", rows.sql(), text.sql()),
        };
        let c = self.read();
        let mut stmt = c.prepare_cached(&sql)?;
        let args = rusqlite::params_from_iter(rows.args.into_iter().chain(text.args));
        let entries = stmt.query_map(args, to_entry)?.collect::<rusqlite::Result<_>>()?;
        Ok(entries)
    }

    pub fn count(&self, q: &Query) -> Result<i64> {
        let (rows, text) = (row_filter(q), text_filter(&q.text));
        let c = self.read();
        let mut stmt = c.prepare_cached(&format!("SELECT count(*) FROM entries WHERE {} AND {}", rows.sql(), text.sql()))?;
        Ok(stmt.query_row(rusqlite::params_from_iter(rows.args.into_iter().chain(text.args)), |r| r.get(0))?)
    }

    pub fn detail(&self, id: &str, reveal: bool) -> Result<EntryDetail> {
        let (entry, mut content, html, secret) = self.read().query_row(
            &format!("SELECT {COLS}, content, html, secret FROM entries WHERE id = ?1"), [id],
            |r| Ok((to_entry(r)?, r.get::<_, Option<String>>(16)?, r.get::<_, Option<String>>(17)?, r.get::<_, Option<Vec<u8>>>(18)?)),
        ).optional()?.ok_or(Error::NotFound)?;
        if let (true, Some(sealed)) = (reveal, secret) {
            content = Some(self.keys.open(id, &sealed)?);
        }
        let files = if entry.kind == Kind::Files {
            content.as_deref().unwrap_or("").lines().map(|p| {
                let m = std::fs::metadata(p).ok();
                FileRef { path: p.into(), exists: m.is_some(), is_dir: m.as_ref().is_some_and(|m| m.is_dir()), size: m.map_or(0, |m| m.len()) }
            }).collect()
        } else {
            Vec::new()
        };
        Ok(EntryDetail { entry, content, html, files })
    }

    /// Rebuilds the clipboard contents of an entry and counts the use.
    pub fn restore(&self, id: &str, plain: bool) -> Result<Clip> {
        let d = self.detail(id, true)?;
        let mut clip = Clip { concealed: d.entry.sensitive.is_some(), ..Clip::default() };
        match d.entry.kind {
            Kind::Image => clip.image = Some(decode_png(&self.image_bytes(d.entry.blob_hash.as_deref().unwrap_or(""), false)?)?),
            Kind::Files if !plain => clip.files = d.files.into_iter().map(|f| f.path).collect(),
            _ => {
                clip.text = d.content;
                if !plain {
                    clip.html = d.html;
                    clip.rtf = self.read().query_row("SELECT rtf FROM entries WHERE id = ?1", [id], |r| r.get(0))?;
                }
            }
        }
        self.write().execute("UPDATE entries SET use_count = use_count + 1 WHERE id = ?1", [id])?;
        Ok(clip)
    }

    pub fn set_pinned(&self, ids: &[String], pinned: bool) -> Result<()> {
        let version = self.clock.tick();
        self.transact(|tx| {
            for id in ids {
                // Pinning a secret is a decision to keep it, so it stops expiring.
                tx.execute(
                    "UPDATE entries SET pinned = ?2, expires_at = CASE WHEN ?2 THEN NULL ELSE expires_at END,
                        version = ?3, dirty = (scope = 'sync') WHERE id = ?1",
                    params![id, pinned, version],
                )?;
            }
            Ok(())
        })
    }

    pub fn set_collection(&self, ids: &[String], collection: Option<&str>) -> Result<()> {
        let version = self.clock.tick();
        self.transact(|tx| {
            for id in ids {
                tx.execute(
                    "UPDATE entries SET collection_id = ?2, version = ?3, dirty = (scope = 'sync') WHERE id = ?1",
                    params![id, collection, version],
                )?;
            }
            Ok(())
        })
    }

    pub fn delete(&self, ids: &[String]) -> Result<()> {
        let version = self.clock.tick();
        let blobs = self.transact(|tx| {
            let mut blobs = Vec::new();
            for id in ids {
                delete_row(tx, id, Some(&version), &mut blobs)?;
            }
            Ok(blobs)
        })?;
        self.drop_unused_blobs(&self.write(), &blobs)
    }

    /// Deletes everything except pinned entries and entries in a collection.
    pub fn clear_history(&self) -> Result<usize> {
        let ids: Vec<String> = {
            let c = self.read();
            let mut stmt = c.prepare("SELECT id FROM entries WHERE pinned = 0 AND collection_id IS NULL")?;
            let rows = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            rows
        };
        self.delete(&ids)?;
        Ok(ids.len())
    }

    /// Removes expired secrets and enforces the history limits. Limits are per device,
    /// so entries removed here are not deleted from the server.
    pub fn prune(&self, s: &Settings, now: i64) -> Result<usize> {
        let oldest = if s.max_age_days > 0 { now - s.max_age_days as i64 * 86_400_000 } else { i64::MIN };
        let (n, blobs) = self.transact(|tx| {
            let ids: Vec<String> = tx.prepare_cached(
                "SELECT id FROM entries WHERE expires_at <= ?1
                 UNION SELECT id FROM entries WHERE pinned = 0 AND collection_id IS NULL AND captured_at < ?2
                 UNION SELECT id FROM (SELECT id FROM entries WHERE pinned = 0 AND collection_id IS NULL
                                       ORDER BY captured_at DESC, seq DESC LIMIT -1 OFFSET ?3)",
            )?.query_map(params![now, oldest, s.max_entries as i64], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let mut blobs = Vec::new();
            for id in &ids {
                delete_row(tx, id, None, &mut blobs)?;
            }
            Ok((ids.len(), blobs))
        })?;
        if !blobs.is_empty() {
            self.drop_unused_blobs(&self.write(), &blobs)?;
        }
        Ok(n)
    }

    /// Opts entries in or out of sync. Secrets and files are always refused.
    /// Returns how many entries changed.
    pub fn set_synced(&self, ids: &[String], sync: bool) -> Result<usize> {
        let version = self.clock.tick();
        let account = self.account();
        if sync && account.is_none() {
            return Err(Error::invalid("Sign in to sync entries."));
        }
        let mut changed = 0;
        for id in ids {
            let Some((kind, scope, content, blob, size)) = self.read().query_row(
                "SELECT kind, scope, content, blob_hash, size FROM entries WHERE id = ?1 AND sensitive IS NULL AND kind <> 'files'", [id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, i64>(4)?)),
            ).optional()? else { continue };
            if (scope == "sync") == sync || (sync && kind != "image" && size as usize > MAX_SYNC_BYTES) {
                continue;
            }
            if let (true, Some(account)) = (sync, &account) {
                let digest = match (&content, &blob) {
                    (Some(text), _) => text_digest(text),
                    (None, Some(hash)) => image_digest(&decode_png(&self.image_bytes(hash, false)?)?),
                    _ => continue,
                };
                let new = account.content_id(&digest);
                self.transact(|tx| {
                    tx.execute("UPDATE entries SET id = ?2, scope = 'sync', version = ?3, dirty = 1, uploaded = 0 WHERE id = ?1", params![id, new, version])?;
                    cancel_tombstone(tx, "entry", &new)
                })?;
            } else {
                self.transact(|tx| {
                    tx.execute("INSERT OR REPLACE INTO tombstones SELECT 'entry', id, ?2 FROM entries WHERE id = ?1 AND uploaded = 1", params![id, version])?;
                    tx.execute("UPDATE entries SET scope = 'local', dirty = 0, uploaded = 0 WHERE id = ?1", [id])?;
                    Ok(())
                })?;
            }
            changed += 1;
        }
        Ok(changed)
    }

    /// Opts in existing history of the kinds the user chose to sync.
    pub fn sync_existing(&self, s: &Settings) -> Result<usize> {
        let ids: Vec<String> = {
            let c = self.read();
            let mut stmt = c.prepare("SELECT id, kind FROM entries WHERE scope <> 'sync' AND sensitive IS NULL AND kind <> 'files'")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
            rows.into_iter().filter(|(_, k)| s.syncs_kind(Kind::parse(k))).map(|(id, _)| id).collect()
        };
        self.sync_existing_library(s)?;
        self.set_synced(&ids, true)
    }

    pub fn stats(&self) -> Result<Stats> {
        let c = self.read();
        let (total, pinned) = c.query_row("SELECT count(*), coalesce(sum(pinned), 0) FROM entries", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut stmt = c.prepare("SELECT source_app, count(*) n FROM entries WHERE source_app IS NOT NULL GROUP BY source_app COLLATE NOCASE ORDER BY n DESC LIMIT 50")?;
        let apps = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let database_bytes = std::fs::metadata(self.dir.join("clipstack.db")).map_or(0, |m| m.len());
        Ok(Stats { total, pinned, database_bytes, image_bytes: self.image_disk_usage(), apps })
    }
}

/// A record came back before its deletion was sent. The server still has the old copy,
/// so the record is marked as uploaded: deleting it again must be announced.
pub(super) fn cancel_tombstone(tx: &Transaction, kind: &str, id: &str) -> Result<()> {
    if tx.execute("DELETE FROM tombstones WHERE kind = ?1 AND id = ?2", [kind, id])? > 0 {
        let table = if kind == "entry" { "entries" } else { "snippets" };
        tx.execute(&format!("UPDATE {table} SET uploaded = 1 WHERE id = ?1"), [id])?;
    }
    Ok(())
}

/// `tombstone` carries the version to announce the deletion with, or None to delete only here.
pub(super) fn delete_row(tx: &Transaction, id: &str, tombstone: Option<&str>, blobs: &mut Vec<String>) -> Result<()> {
    if let Some(version) = tombstone {
        tx.prepare_cached("INSERT OR REPLACE INTO tombstones SELECT 'entry', id, ?2 FROM entries WHERE id = ?1 AND scope = 'sync' AND uploaded = 1")?
            .execute([id, version])?;
    }
    let blob: Option<Option<String>> = tx.prepare_cached("DELETE FROM entries WHERE id = ?1 RETURNING blob_hash")?
        .query_row([id], |r| r.get(0)).optional()?;
    blobs.extend(blob.flatten());
    Ok(())
}

const RECENT_WINDOW: usize = 3_000;

/// SQL conditions with their arguments, in matching order.
#[derive(Default)]
struct Filter { parts: Vec<String>, args: Vec<Value> }

impl Filter {
    fn add(&mut self, sql: impl Into<String>, args: impl IntoIterator<Item = Value>) {
        self.parts.push(sql.into());
        self.args.extend(args);
    }
    fn sql(&self) -> String {
        if self.parts.is_empty() { "1".into() } else { self.parts.join(" AND ") }
    }
}

fn like(text: &str) -> Value {
    format!("%{}%", text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")).into()
}

/// The trigram index cannot answer terms under three characters, so those scan the previews.
fn text_filter(text: &str) -> Filter {
    let mut f = Filter::default();
    let (long, short): (Vec<&str>, Vec<&str>) = text.split_whitespace().partition(|t| t.chars().count() >= 3);
    if !long.is_empty() {
        // Quoted, so the user's text is never read as FTS5 query syntax.
        let phrase = long.iter().map(|t| format!("\"{}\"", t.replace('"', "\"\""))).collect::<Vec<_>>().join(" ");
        f.add("seq IN (SELECT rowid FROM entries_fts WHERE entries_fts MATCH ?)", [phrase.into()]);
    }
    for t in short {
        f.add("preview LIKE ? ESCAPE '\\'", [like(t)]);
    }
    f
}

/// The same conditions without the index. None when LIKE could disagree with it:
/// LIKE ignores case only for ASCII letters.
fn recent_match(text: &str) -> Option<Filter> {
    let mut f = Filter::default();
    if !text.is_ascii() || !text.split_whitespace().any(|t| t.len() >= 3) {
        return None;
    }
    for t in text.split_whitespace() {
        f.add(if t.len() >= 3 { "content LIKE ? ESCAPE '\\'" } else { "preview LIKE ? ESCAPE '\\'" }, [like(t)]);
    }
    Some(f)
}

fn row_filter(q: &Query) -> Filter {
    let mut f = Filter::default();
    if !q.kinds.is_empty() {
        f.add(format!("kind IN ({})", q.kinds.iter().map(|k| format!("'{}'", k.as_str())).collect::<Vec<_>>().join(",")), []);
    }
    if let Some(app) = &q.app {
        f.add("source_app LIKE ? ESCAPE '\\'", [like(app)]);
    }
    if let Some(c) = &q.collection_id {
        f.add("collection_id = ?", [c.clone().into()]);
    }
    if q.pinned {
        f.add("pinned = 1", []);
    }
    if let Some(t) = q.after {
        f.add("captured_at >= ?", [t.into()]);
    }
    if let Some(t) = q.before {
        f.add("captured_at < ?", [t.into()]);
    }
    f
}
