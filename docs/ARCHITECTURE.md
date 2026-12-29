# ClipStack architecture

## Shape

```
            ┌───────────────────────── desktop app (Tauri 2) ─────────────────────────┐
 OS         │  src-tauri (Rust)                         src (React + TypeScript)       │
 clipboard ─┼─▶ clipboard backend ─▶ ingest policy      main window   quick palette    │
            │        ▲                    │                    ▲            ▲          │
            │        └── restore ─────────┤                    └── IPC ─────┘          │
            │                             ▼                                            │
            │              crates/core: Store (SQLite + FTS5 + image files)            │
            │                             │ outbox views (scope = 'sync' only)         │
            └─────────────────────────────┼────────────────────────────────────────────┘
                                          ▼ encrypted records over HTTPS
                          crates/server (axum) ─▶ PostgreSQL
```

| Part | Responsibility | Knows nothing about |
|---|---|---|
| `crates/core` | Storage, search, classification, secret detection, encryption, sync engine | Tauri, windows, the OS clipboard |
| `crates/server` | Accounts, devices, ordered log of opaque records | What any record contains |
| `src-tauri` | OS clipboard, hotkeys, tray, windows, text expansion, keychain | SQL, encryption details |
| `src` | Everything visible; text transformations; search syntax | The OS |

`core` has no UI or OS dependency, so its rules can be tested without a desktop.

## Decisions

### 1. Event-driven capture, not polling (Windows)
Windows notifies a listener window on each clipboard change, so idle CPU is zero and
fast consecutive copies are not missed. macOS and Linux use a polling backend behind the same trait.

### 2. Loop prevention uses a marker, not a timer
When ClipStack writes to the clipboard it adds a private format, `ClipStack.Origin`.
Capture ignores any clipboard that has it. "Ignore changes for 500 ms after a paste" is
simpler, but it drops real copies made in that window.

### 3. Deduplication by keyed hash
Each entry stores a keyed BLAKE3 hash of its content under a UNIQUE constraint. Copying
the same thing again moves the existing entry to the top. The key matters: a plain hash of
a short password can be reversed by guessing. Images are hashed by decoded pixels, so the same
picture encoded two ways is stored once.

### 4. Search is an FTS5 trigram index
Trigrams match any substring (`Conn` finds `useConnection`), which word tokenizers do not.
Cost: a larger index. Terms under three characters fall back to a scan of previews.
Very common words match tens of thousands of rows, so a search first checks the 3,000 most recent
entries directly and uses the index only if they do not fill a page.
Results are ordered by recency, not relevance, because people look for "the one I just copied".

### 5. Local-only entries cannot be uploaded: enforced in four places
1. `scope` defaults to `'local'`. Sync is opt-in for each row.
2. A `CHECK` constraint makes a sensitive or file entry with any other scope unstorable.
3. The sync engine reads only from `outbox_*` views, which filter on `scope = 'sync'`.
4. `Outgoing`, the only type that can be encrypted for upload, has private fields and is
   built only from those views.

Deleting an entry that never left the device sends nothing, not even its ID. Signing out moves rows to
`'detached'`, so signing in to a different account does not upload the first account's data.

### 6. End-to-end encryption
```
password ─Argon2id(salt)─▶ master ─┬─▶ auth key  ─▶ server (stored hashed)
                                   └─▶ wrap key  ─▶ unwraps a random 256-bit data key
```
Records and images are sealed with XChaCha20-Poly1305 under the data key. ID, type, version and
deleted flag are authenticated, so the server cannot swap records or forge a deletion.
The server does see email, device names, record counts, sizes and times.
Changing the password wraps the same data key again, so nothing is re-uploaded, and signs out the
other devices. It does not lock out someone who already copied the data key.
**Trade-off:** a forgotten password cannot be recovered, and there is no server-side search.

### 7. Sync protocol
- **Incremental:** each accepted write takes the next number in a per-user sequence, and clients pull
  "everything after N". Taking the number locks the user's row, so a reader cannot skip an
  uncommitted lower number.
- **Conflicts:** last writer wins per record, ordered by a hybrid logical clock, so ordering survives
  modest clock differences. A snippet edited on two devices keeps the losing edit as a "conflict copy".
- **Same text on two devices:** synced entry IDs are derived from content with an account key, so both
  devices produce the same ID and merge.
- **Offline-first:** the UI only touches SQLite. Changes set a dirty flag, cleared only if the
  row's version still equals the version that was acknowledged.
- **Retry:** exponential backoff with jitter. Every step is idempotent.

### 8. Secrets at rest
Detected secrets are encrypted in their own column with a key held in the OS keychain, never indexed,
masked in lists, and expire (one hour by default). Ordinary history is not encrypted by ClipStack;
it relies on OS account permissions and disk encryption. SQLCipher would cover everything,
but needs an OpenSSL and Perl build chain on Windows. It can be added behind `Store::open`.

ClipStack also honours the formats password managers use to opt out of clipboard history,
and sets them when it restores a secret, so Windows clipboard history does not keep it.

### 9. Copied HTML is hostile input
Rich previews render in an iframe with an empty `sandbox` and a CSP that blocks scripts and all network
access. Links show parsed parts and are never fetched, because fetching reveals what you copied.

### 10. A Rust sync server
Client and server share the wire types from `crates/core`, so they cannot drift. The cost is
a slower build than a Node server.

### 11. Smaller choices
- An entry belongs to at most one collection: simpler to show and to merge.
- Copying from inside ClipStack does not reorder history, so rows do not move under the pointer.
- Closing the window hides it to the tray. Quit is in the tray menu.
- The source app is read the moment the clipboard changes, because command-line tools exit right
  after copying. If ClipStack itself is in front and the owner is gone, the source is left empty.
- Windows are created only after the database and state are ready, so a page can never ask too early.
- Commands that use the network run on blocking threads: the HTTP client panics on async workers.
- Text expansion ignores only ClipStack's own key presses, so on-screen keyboards still work.
- Text expansion needs a system-wide keyboard hook, so it is off by default. It keeps only the
  last few typed characters, in memory.

## Known limits
- Revoking a device ends its access to the server, but does not rotate the data key.
- No account recovery: a forgotten password cannot be reset.
- Copied files are stored as paths, not contents, and never sync.
- Image files on disk are not encrypted.
- Encrypted images are stored in PostgreSQL. Move them to object storage before running at scale.
