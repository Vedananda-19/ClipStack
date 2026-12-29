//! Snippets and collections.
use super::entries::{cancel_tombstone, new_id};
use super::Store;
use crate::clock::now_ms;
use crate::error::{Error, Result};
use crate::model::{Collection, Snippet};
use crate::sensitive;
use crate::settings::Settings;
use rusqlite::{params, OptionalExtension, Row};

pub(super) const SNIPPET_COLS: &str = "id, title, content, category, tags, favorite, expansion, shortcut, use_count, updated_at, scope, version";

pub(super) fn to_snippet(r: &Row) -> rusqlite::Result<Snippet> {
    Ok(Snippet {
        id: r.get(0)?,
        title: r.get(1)?,
        content: r.get(2)?,
        category: r.get(3)?,
        tags: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
        favorite: r.get(5)?,
        trigger: r.get(6)?,
        shortcut: r.get(7)?,
        use_count: r.get(8)?,
        updated_at: r.get(9)?,
        local_only: r.get::<_, String>(10)? != "sync",
    })
}

impl Store {
    pub fn snippets(&self) -> Result<Vec<Snippet>> {
        let c = self.read();
        let mut stmt = c.prepare_cached(&format!("SELECT {SNIPPET_COLS} FROM snippets ORDER BY favorite DESC, use_count DESC, title COLLATE NOCASE"))?;
        let rows = stmt.query_map([], to_snippet)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn save_snippet(&self, mut s: Snippet, settings: &Settings) -> Result<Snippet> {
        s.title = s.title.trim().into();
        s.trigger = s.trigger.trim().into();
        s.category = s.category.trim().into();
        s.tags = s.tags.iter().map(|t| t.trim().trim_start_matches('#').to_lowercase()).filter(|t| !t.is_empty()).collect();
        s.tags.dedup();
        if s.content.is_empty() {
            return Err(Error::invalid("Add some content to the snippet."));
        }
        if s.title.is_empty() {
            s.title = crate::classify::preview(&s.content).lines().next().unwrap_or("Untitled").chars().take(60).collect();
        }
        if !s.trigger.is_empty() {
            if s.trigger.chars().count() < 2 || s.trigger.contains(char::is_whitespace) {
                return Err(Error::invalid("A trigger needs at least two characters and no spaces."));
            }
            // ";a" would always fire before ";ab" could be typed.
            if let Some(o) = self.snippets()?.iter().find(|o| o.id != s.id && !o.trigger.is_empty()
                && (o.trigger.starts_with(&s.trigger) || s.trigger.starts_with(&o.trigger))) {
                return Err(Error::invalid(format!("This trigger clashes with “{}” ({}).", o.title, o.trigger)));
            }
        }
        if s.id.is_empty() {
            s.id = new_id();
        }
        // The same rule as for history: detected secrets never leave the device.
        let secret = sensitive::detect(&s.content, settings.detect_passwords).is_some();
        let sync = !s.local_only && !secret && settings.sync_enabled && settings.sync_snippets && self.account().is_some();
        s.local_only = !sync;
        s.updated_at = now_ms();
        let version = self.clock.tick();
        self.transact(|tx| {
            if !sync {
                tx.execute("INSERT OR REPLACE INTO tombstones SELECT 'snippet', id, ?2 FROM snippets WHERE id = ?1 AND scope = 'sync' AND uploaded = 1", [&s.id, &version])?;
            }
            tx.execute(
                "INSERT INTO snippets (id, title, content, category, tags, favorite, expansion, shortcut, updated_at, scope, version, dirty)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT (id) DO UPDATE SET title = ?2, content = ?3, category = ?4, tags = ?5, favorite = ?6, expansion = ?7,
                    shortcut = ?8, updated_at = ?9, scope = ?10, version = ?11, dirty = ?12, uploaded = uploaded AND ?12",
                params![s.id, s.title, s.content, s.category, serde_json::to_string(&s.tags)?, s.favorite, s.trigger, s.shortcut,
                        s.updated_at, if sync { "sync" } else { "local" }, version, sync],
            )?;
            if sync { cancel_tombstone(tx, "snippet", &s.id)?; }
            Ok(())
        })?;
        Ok(s)
    }

    pub fn delete_snippet(&self, id: &str) -> Result<()> {
        let version = self.clock.tick();
        self.transact(|tx| {
            tx.execute("INSERT OR REPLACE INTO tombstones SELECT 'snippet', id, ?2 FROM snippets WHERE id = ?1 AND scope = 'sync' AND uploaded = 1", [id, &version])?;
            tx.execute("DELETE FROM snippets WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    /// Returns the text and counts the use. Usage counts stay on this device.
    pub fn use_snippet(&self, id: &str) -> Result<String> {
        self.write().query_row("UPDATE snippets SET use_count = use_count + 1 WHERE id = ?1 RETURNING content", [id], |r| r.get(0))
            .optional()?.ok_or(Error::NotFound)
    }

    pub fn collections(&self) -> Result<Vec<Collection>> {
        let c = self.read();
        let mut stmt = c.prepare_cached(
            "SELECT id, name, color, icon, position, (SELECT count(*) FROM entries WHERE collection_id = c.id)
             FROM collections c ORDER BY position, name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| Ok(Collection {
            id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, icon: r.get(3)?, position: r.get(4)?, count: r.get(5)?,
        }))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn save_collection(&self, mut c: Collection, settings: &Settings) -> Result<Collection> {
        c.name = c.name.trim().chars().take(60).collect();
        if c.name.is_empty() {
            return Err(Error::invalid("Give the collection a name."));
        }
        if c.id.is_empty() {
            c.id = new_id();
            c.position = self.read().query_row("SELECT coalesce(max(position), 0) + 1 FROM collections", [], |r| r.get(0))?;
        }
        let sync = settings.sync_enabled && settings.sync_collections && self.account().is_some();
        let version = self.clock.tick();
        self.write().execute(
            "INSERT INTO collections (id, name, color, icon, position, scope, version, dirty) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT (id) DO UPDATE SET name = ?2, color = ?3, icon = ?4, position = ?5, version = ?7, dirty = (scope = 'sync')",
            params![c.id, c.name, c.color, c.icon, c.position, if sync { "sync" } else { "local" }, version, sync],
        )?;
        Ok(c)
    }

    /// The entries in the collection are kept.
    pub fn delete_collection(&self, id: &str) -> Result<()> {
        let version = self.clock.tick();
        self.transact(|tx| {
            tx.execute("UPDATE entries SET collection_id = NULL, version = ?2, dirty = (scope = 'sync') WHERE collection_id = ?1", [id, &version])?;
            tx.execute("INSERT OR REPLACE INTO tombstones SELECT 'collection', id, ?2 FROM collections WHERE id = ?1 AND scope = 'sync' AND uploaded = 1", [id, &version])?;
            tx.execute("DELETE FROM collections WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    pub(super) fn sync_existing_library(&self, s: &Settings) -> Result<()> {
        if self.account().is_none() || !s.sync_enabled {
            return Ok(());
        }
        let version = self.clock.tick();
        if s.sync_collections {
            self.write().execute("UPDATE collections SET scope = 'sync', dirty = 1, uploaded = 0, version = ?1 WHERE scope <> 'sync'", [&version])?;
        }
        if s.sync_snippets {
            for sn in self.snippets()?.iter().filter(|x| x.local_only && sensitive::detect(&x.content, s.detect_passwords).is_none()) {
                self.write().execute("UPDATE snippets SET scope = 'sync', dirty = 1, uploaded = 0, version = ?2 WHERE id = ?1", [&sn.id, &version])?;
            }
        }
        Ok(())
    }
}
