CREATE TABLE users (
    id          TEXT PRIMARY KEY,
    email       TEXT NOT NULL UNIQUE,
    salt        BYTEA NOT NULL,
    auth_hash   BYTEA NOT NULL,
    wrapped_key BYTEA NOT NULL,
    -- Last sequence number given out. Updating it locks the row, which orders this user's writes.
    seq         BIGINT NOT NULL DEFAULT 0,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE devices (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users ON DELETE CASCADE,
    name         TEXT NOT NULL,
    platform     TEXT NOT NULL,
    token_hash   BYTEA NOT NULL UNIQUE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX devices_user ON devices (user_id);

CREATE TABLE items (
    user_id TEXT NOT NULL REFERENCES users ON DELETE CASCADE,
    kind    TEXT NOT NULL,
    id      TEXT NOT NULL,
    -- "C" collation: versions must compare byte by byte, exactly as clients compare them.
    version TEXT COLLATE "C" NOT NULL,
    deleted BOOLEAN NOT NULL,
    payload BYTEA NOT NULL,
    seq     BIGINT NOT NULL,
    PRIMARY KEY (user_id, kind, id)
);
CREATE UNIQUE INDEX items_seq ON items (user_id, seq);

CREATE TABLE blobs (
    user_id TEXT NOT NULL REFERENCES users ON DELETE CASCADE,
    id      TEXT NOT NULL,
    data    BYTEA NOT NULL,
    PRIMARY KEY (user_id, id)
);
