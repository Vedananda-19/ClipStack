-- Text columns are NULL for secrets, whose content exists only in `secret`, encrypted.
CREATE TABLE entries (
    seq           INTEGER PRIMARY KEY AUTOINCREMENT,
    id            TEXT NOT NULL UNIQUE,
    hash          TEXT NOT NULL UNIQUE,
    kind          TEXT NOT NULL,
    content       TEXT,
    html          TEXT,
    rtf           TEXT,
    secret        BLOB,
    blob_hash     TEXT,
    preview       TEXT NOT NULL,
    meta          TEXT NOT NULL,
    size          INTEGER NOT NULL,
    source_app    TEXT,
    captured_at   INTEGER NOT NULL,
    created_at    INTEGER NOT NULL,
    use_count     INTEGER NOT NULL DEFAULT 0,
    pinned        INTEGER NOT NULL DEFAULT 0,
    collection_id TEXT,
    sensitive     TEXT,
    expires_at    INTEGER,
    scope         TEXT NOT NULL DEFAULT 'local' CHECK (scope IN ('local', 'detached', 'sync')),
    version       TEXT NOT NULL DEFAULT '',
    dirty         INTEGER NOT NULL DEFAULT 0,
    uploaded      INTEGER NOT NULL DEFAULT 0,
    CHECK (sensitive IS NULL OR (scope = 'local' AND content IS NULL AND html IS NULL AND rtf IS NULL)),
    CHECK (kind <> 'files' OR scope = 'local')
);
CREATE INDEX entries_recent     ON entries (captured_at DESC, seq DESC);
CREATE INDEX entries_kind       ON entries (kind, captured_at DESC, seq DESC);
CREATE INDEX entries_app        ON entries (source_app COLLATE NOCASE, captured_at DESC, seq DESC);
CREATE INDEX entries_pinned     ON entries (captured_at DESC, seq DESC) WHERE pinned = 1;
CREATE INDEX entries_collection ON entries (collection_id, captured_at DESC, seq DESC) WHERE collection_id IS NOT NULL;
CREATE INDEX entries_expiry     ON entries (expires_at) WHERE expires_at IS NOT NULL;
CREATE INDEX entries_blob       ON entries (blob_hash) WHERE blob_hash IS NOT NULL;
CREATE INDEX entries_dirty      ON entries (version) WHERE dirty = 1;

-- Substring search. Contentless: the text itself is stored only in `entries`.
CREATE VIRTUAL TABLE entries_fts USING fts5 (body, content = '', tokenize = 'trigram');
INSERT INTO entries_fts (entries_fts, rank) VALUES ('secure-delete', 1);

CREATE TRIGGER entries_fts_insert AFTER INSERT ON entries WHEN new.content IS NOT NULL BEGIN
    INSERT INTO entries_fts (rowid, body) VALUES (new.seq, substr(new.content, 1, 200000));
END;
CREATE TRIGGER entries_fts_delete AFTER DELETE ON entries WHEN old.content IS NOT NULL BEGIN
    INSERT INTO entries_fts (entries_fts, rowid, body) VALUES ('delete', old.seq, substr(old.content, 1, 200000));
END;
-- Entry text never changes after insertion, so an update trigger would hide a bug.
CREATE TRIGGER entries_content_is_fixed BEFORE UPDATE OF content ON entries
WHEN old.content IS NOT new.content BEGIN
    SELECT RAISE(ABORT, 'entry content cannot change');
END;

CREATE TABLE collections (
    id       TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    color    TEXT NOT NULL,
    icon     TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0,
    scope    TEXT NOT NULL DEFAULT 'local' CHECK (scope IN ('local', 'detached', 'sync')),
    version  TEXT NOT NULL DEFAULT '',
    dirty    INTEGER NOT NULL DEFAULT 0,
    uploaded INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE snippets (
    id         TEXT PRIMARY KEY,
    title      TEXT NOT NULL,
    content    TEXT NOT NULL,
    category   TEXT NOT NULL DEFAULT '',
    tags       TEXT NOT NULL DEFAULT '[]',
    favorite   INTEGER NOT NULL DEFAULT 0,
    expansion  TEXT NOT NULL DEFAULT '',
    shortcut   TEXT NOT NULL DEFAULT '',
    use_count  INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL,
    scope      TEXT NOT NULL DEFAULT 'local' CHECK (scope IN ('local', 'detached', 'sync')),
    version    TEXT NOT NULL DEFAULT '',
    dirty      INTEGER NOT NULL DEFAULT 0,
    uploaded   INTEGER NOT NULL DEFAULT 0
);

-- Deletions still to be told to the server. Holds only records that were uploaded.
CREATE TABLE tombstones (
    kind    TEXT NOT NULL,
    id      TEXT NOT NULL,
    version TEXT NOT NULL,
    PRIMARY KEY (kind, id)
);

CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);

-- The only places the sync engine may read from.
CREATE VIEW outbox_entries AS
    SELECT * FROM entries WHERE scope = 'sync' AND dirty = 1 AND sensitive IS NULL AND kind <> 'files';
CREATE VIEW outbox_snippets    AS SELECT * FROM snippets    WHERE scope = 'sync' AND dirty = 1;
CREATE VIEW outbox_collections AS SELECT * FROM collections WHERE scope = 'sync' AND dirty = 1;
