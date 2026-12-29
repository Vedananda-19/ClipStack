//! ClipStack sync server. It stores opaque encrypted records and gives them an
//! order; it cannot read them.
use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, State};
use axum::http::{header, request::Parts, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use clipstack_core::clock;
use clipstack_core::crypto::random;
use clipstack_core::sync::protocol::*;
use serde::Deserialize;
use sqlx::{PgPool, Row};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_PUSH: usize = 200;
const MAX_PAYLOAD: usize = 12 * 1024 * 1024;
const MAX_BLOB: usize = 105 * 1024 * 1024;
const LOGIN_WINDOW: Duration = Duration::from_secs(5 * 60);
const LOGIN_TRIES: u32 = 10;
/// A page stops growing at this size, so that large records do not add up to a huge reply.
const PAGE_BYTES: i64 = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct Config {
    pub allow_registration: bool,
    pub quota_bytes: i64,
    /// Use the last X-Forwarded-For address for rate limits. Only safe behind your own proxy.
    pub trust_proxy: bool,
}

impl Default for Config {
    fn default() -> Self { Self { allow_registration: true, quota_bytes: 1024 * 1024 * 1024, trust_proxy: false } }
}

impl Config {
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var(k).ok();
        let d = Self::default();
        Self {
            allow_registration: var("ALLOW_REGISTRATION").map_or(true, |v| v != "false"),
            quota_bytes: var("QUOTA_MB").and_then(|v| v.parse::<i64>().ok()).map_or(d.quota_bytes, |m| m * 1024 * 1024),
            trust_proxy: var("TRUST_PROXY").is_some_and(|v| v == "true"),
        }
    }
}

struct App {
    db: PgPool,
    config: Config,
    /// Makes stable fake salts, so prelogin does not reveal which emails have accounts.
    salt_key: [u8; 32],
    attempts: Mutex<HashMap<String, (u32, Instant)>>,
}
type Ctx = State<Arc<App>>;

pub enum Failure { Client(StatusCode, &'static str), Internal(String) }
type Reply<T> = Result<T, Failure>;

impl From<sqlx::Error> for Failure {
    fn from(e: sqlx::Error) -> Self { Failure::Internal(e.to_string()) }
}
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Failure::Client(s, m) => (s, m.to_string()),
            Failure::Internal(detail) => {
                tracing::error!("{detail}");
                (StatusCode::INTERNAL_SERVER_ERROR, "The sync server had a problem. Try again shortly.".into())
            }
        };
        (status, Json(ErrorReply { error })).into_response()
    }
}
fn bad(m: &'static str) -> Failure { Failure::Client(StatusCode::BAD_REQUEST, m) }

pub fn app(db: PgPool, config: Config) -> Router {
    // Known limit: fake salts change when the server restarts and real ones do not, so a
    // patient observer could still tell them apart.
    let state = Arc::new(App { db, config, salt_key: random(), attempts: Mutex::default() });
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/v1/auth/prelogin", post(prelogin))
        .route("/v1/auth/register", post(register))
        .route("/v1/auth/login", post(login))
        .route("/v1/devices", get(devices))
        .route("/v1/devices/{id}", delete(revoke))
        .route("/v1/account", delete(delete_account))
        .route("/v1/account/password", put(change_password))
        .route("/v1/sync/push", post(push).layer(DefaultBodyLimit::max(64 * 1024 * 1024)))
        .route("/v1/sync/pull", get(pull))
        .route("/v1/blobs/{id}", put(put_blob).get(get_blob).layer(DefaultBodyLimit::max(MAX_BLOB)))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state)
}

struct Auth { user: String, device: String }

impl FromRequestParts<Arc<App>> for Auth {
    type Rejection = Failure;
    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, Failure> {
        let denied = Failure::Client(StatusCode::UNAUTHORIZED, "This device is signed out.");
        let Some(token) = parts.headers.get(header::AUTHORIZATION).and_then(|h| h.to_str().ok()).and_then(|h| h.strip_prefix("Bearer ")) else {
            return Err(denied);
        };
        // Tokens are 256-bit random values, so a fast hash is enough and lookup needs no comparison.
        let hash = blake3::hash(token.as_bytes());
        let row = sqlx::query("UPDATE devices SET last_seen_at = now() WHERE token_hash = $1 RETURNING user_id, id")
            .bind(hash.as_bytes().as_slice()).fetch_optional(&app.db).await?;
        row.map(|r| Auth { user: r.get(0), device: r.get(1) }).ok_or(denied)
    }
}

impl App {
    fn throttle(&self, action: &str, email: &str, peer: SocketAddr, headers: &HeaderMap) -> Reply<()> {
        let forwarded = headers.get("x-forwarded-for").and_then(|h| h.to_str().ok()).and_then(|h| h.rsplit(',').next()).map(|s| s.trim().to_string());
        let ip = forwarded.filter(|_| self.config.trust_proxy).unwrap_or_else(|| peer.ip().to_string());
        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > 10_000 {
            map.retain(|_, (_, at)| at.elapsed() < LOGIN_WINDOW);
        }
        for (key, limit) in [(format!("{action}|{email}|{ip}"), LOGIN_TRIES), (format!("{action}|{ip}"), LOGIN_TRIES * 6)] {
            let slot = map.entry(key).or_insert((0, Instant::now()));
            if slot.1.elapsed() >= LOGIN_WINDOW { *slot = (0, Instant::now()); }
            slot.0 += 1;
            if slot.0 > limit {
                return Err(Failure::Client(StatusCode::TOO_MANY_REQUESTS, "Too many attempts. Try again in a few minutes."));
            }
        }
        Ok(())
    }
}

/// The key was already stretched with Argon2id on the client, so the attacker's cost for a
/// stolen database is set there. This hash only stops a stolen row being used to sign in.
fn auth_hash(key: &[u8]) -> blake3::Hash { blake3::derive_key("ClipStack 2026 server auth hash", key).into() }

fn new_id() -> String { uuid::Uuid::new_v4().simple().to_string() }

async fn add_device(db: &mut sqlx::PgConnection, user: &str, d: &DeviceInfo) -> Reply<(String, String)> {
    let token = blake3::Hash::from(random::<32>()).to_hex().to_string();
    let id = new_id();
    let short = |s: &str| s.chars().filter(|c| !c.is_control()).take(80).collect::<String>();
    sqlx::query("INSERT INTO devices (id, user_id, name, platform, token_hash) VALUES ($1, $2, $3, $4, $5)")
        .bind(&id).bind(user).bind(short(&d.name)).bind(short(&d.platform)).bind(blake3::hash(token.as_bytes()).as_bytes().as_slice())
        .execute(db).await?;
    Ok((token, id))
}

async fn prelogin(State(app): Ctx, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, Json(b): Json<Prelogin>) -> Reply<Json<PreloginReply>> {
    let email = b.email.trim().to_lowercase();
    app.throttle("prelogin", &email, peer, &headers)?;
    let real: Option<Vec<u8>> = sqlx::query_scalar("SELECT salt FROM users WHERE email = $1").bind(&email).fetch_optional(&app.db).await?;
    let salt = real.unwrap_or_else(|| blake3::keyed_hash(&app.salt_key, email.as_bytes()).as_bytes()[..16].to_vec());
    Ok(Json(PreloginReply { salt }))
}

async fn register(State(app): Ctx, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, Json(b): Json<Register>) -> Reply<Json<Session>> {
    if !app.config.allow_registration {
        return Err(Failure::Client(StatusCode::FORBIDDEN, "This server is not accepting new accounts."));
    }
    let email = b.email.trim().to_lowercase();
    app.throttle("register", &email, peer, &headers)?;
    if email.len() > 254 || !email.contains('@') || b.salt.len() != 16 || b.auth_key.len() != 32 || b.wrapped_key.len() != 72 {
        return Err(bad("The registration details are not valid."));
    }
    let mut tx = app.db.begin().await?;
    let user = new_id();
    let added = sqlx::query("INSERT INTO users (id, email, salt, auth_hash, wrapped_key) VALUES ($1, $2, $3, $4, $5) ON CONFLICT (email) DO NOTHING")
        .bind(&user).bind(&email).bind(&b.salt).bind(auth_hash(&b.auth_key).as_bytes().as_slice()).bind(&b.wrapped_key)
        .execute(&mut *tx).await?.rows_affected();
    if added == 0 {
        return Err(Failure::Client(StatusCode::CONFLICT, "An account with this email already exists. Sign in instead."));
    }
    let (token, device_id) = add_device(&mut tx, &user, &b.device).await?;
    tx.commit().await?;
    Ok(Json(Session { token, device_id, wrapped_key: b.wrapped_key }))
}

async fn login(State(app): Ctx, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, Json(b): Json<Login>) -> Reply<Json<Session>> {
    let email = b.email.trim().to_lowercase();
    app.throttle("login", &email, peer, &headers)?;
    let wrong = || Failure::Client(StatusCode::UNAUTHORIZED, "The email or password is not correct.");
    let row = sqlx::query("SELECT id, auth_hash, wrapped_key FROM users WHERE email = $1").bind(&email).fetch_optional(&app.db).await?.ok_or_else(wrong)?;
    let stored: [u8; 32] = row.get::<Vec<u8>, _>(1).try_into().map_err(|_| Failure::Internal("bad auth_hash".into()))?;
    // blake3::Hash compares in constant time.
    if auth_hash(&b.auth_key) != blake3::Hash::from(stored) {
        return Err(wrong());
    }
    let mut c = app.db.acquire().await?;
    let (token, device_id) = add_device(&mut c, row.get(0), &b.device).await?;
    Ok(Json(Session { token, device_id, wrapped_key: row.get(2) }))
}

async fn devices(State(app): Ctx, auth: Auth) -> Reply<Json<Vec<Device>>> {
    let rows = sqlx::query(
        "SELECT id, name, platform, (extract(epoch FROM created_at) * 1000)::bigint, (extract(epoch FROM last_seen_at) * 1000)::bigint
         FROM devices WHERE user_id = $1 ORDER BY last_seen_at DESC",
    ).bind(&auth.user).fetch_all(&app.db).await?;
    Ok(Json(rows.iter().map(|r| {
        let id: String = r.get(0);
        Device { current: id == auth.device, id, name: r.get(1), platform: r.get(2), created_at: r.get(3), last_seen_at: r.get(4) }
    }).collect()))
}

async fn revoke(State(app): Ctx, auth: Auth, Path(id): Path<String>) -> Reply<StatusCode> {
    let n = sqlx::query("DELETE FROM devices WHERE id = $1 AND user_id = $2").bind(&id).bind(&auth.user).execute(&app.db).await?.rows_affected();
    if n == 0 { Err(Failure::Client(StatusCode::NOT_FOUND, "That device is not registered.")) } else { Ok(StatusCode::NO_CONTENT) }
}

async fn delete_account(State(app): Ctx, auth: Auth) -> Reply<StatusCode> {
    sqlx::query("DELETE FROM users WHERE id = $1").bind(&auth.user).execute(&app.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn change_password(State(app): Ctx, auth: Auth, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, Json(b): Json<ChangePassword>) -> Reply<StatusCode> {
    // A stolen session must not allow unlimited guesses at the password.
    app.throttle("password", &auth.user, peer, &headers)?;
    if b.new_salt.len() != 16 || b.new_auth_key.len() != 32 || b.new_wrapped_key.len() != 72 {
        return Err(bad("The new password details are not valid."));
    }
    let mut tx = app.db.begin().await?;
    let stored: Vec<u8> = sqlx::query_scalar("SELECT auth_hash FROM users WHERE id = $1 FOR UPDATE").bind(&auth.user).fetch_one(&mut *tx).await?;
    let stored: [u8; 32] = stored.try_into().map_err(|_| Failure::Internal("bad auth_hash".into()))?;
    if auth_hash(&b.auth_key) != blake3::Hash::from(stored) {
        // Not 401: the device itself is still signed in.
        return Err(Failure::Client(StatusCode::FORBIDDEN, "The current password is not correct."));
    }
    sqlx::query("UPDATE users SET salt = $2, auth_hash = $3, wrapped_key = $4 WHERE id = $1")
        .bind(&auth.user).bind(&b.new_salt).bind(auth_hash(&b.new_auth_key).as_bytes().as_slice()).bind(&b.new_wrapped_key).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM devices WHERE user_id = $1 AND id <> $2").bind(&auth.user).bind(&auth.device).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

fn valid_id(id: &str) -> bool { id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) }

async fn over_quota(app: &App, user: &str, extra: i64) -> Reply<bool> {
    let used: i64 = sqlx::query_scalar(
        "SELECT (SELECT coalesce(sum(length(payload)), 0) FROM items WHERE user_id = $1)::bigint
              + (SELECT coalesce(sum(length(data)), 0) FROM blobs WHERE user_id = $1)::bigint",
    ).bind(user).fetch_one(&app.db).await?;
    Ok(used + extra > app.config.quota_bytes)
}

const FULL: Failure = Failure::Client(StatusCode::INSUFFICIENT_STORAGE, "Your sync storage is full. Delete some synced entries.");

async fn push(State(app): Ctx, auth: Auth, Json(items): Json<Vec<WireItem>>) -> Reply<Json<Vec<PushStatus>>> {
    if items.len() > MAX_PUSH {
        return Err(bad("Too many records in one request."));
    }
    let added: i64 = items.iter().filter(|i| !i.deleted).map(|i| i.payload.len() as i64).sum();
    // Deletions always pass, so a full account can be emptied.
    if added > 0 && over_quota(&app, &auth.user, added).await? {
        return Err(FULL);
    }
    let latest = clock::now_ms() + MAX_CLOCK_SKEW_MS;
    let mut tx = app.db.begin().await?;
    let mut seq: i64 = sqlx::query_scalar("SELECT seq FROM users WHERE id = $1 FOR UPDATE").bind(&auth.user).fetch_one(&mut *tx).await?;
    let mut out = Vec::with_capacity(items.len());
    for i in &items {
        let time = clock::parse(&i.version).map(|v| v.0);
        if !valid_id(&i.id) || i.payload.len() > MAX_PAYLOAD || time.is_none_or(|t| t > latest) {
            out.push(PushStatus::Rejected);
            continue;
        }
        let stored = sqlx::query(
            "INSERT INTO items (user_id, kind, id, version, deleted, payload, seq) VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (user_id, kind, id) DO UPDATE SET version = excluded.version, deleted = excluded.deleted, payload = excluded.payload, seq = excluded.seq
             WHERE items.version < excluded.version",
        ).bind(&auth.user).bind(i.kind.as_str()).bind(&i.id).bind(&i.version).bind(i.deleted).bind(&i.payload).bind(seq + 1)
            .execute(&mut *tx).await?.rows_affected() > 0;
        if stored {
            seq += 1;
            if i.deleted {
                sqlx::query("DELETE FROM blobs WHERE user_id = $1 AND id = $2").bind(&auth.user).bind(&i.id).execute(&mut *tx).await?;
            }
        }
        out.push(if stored { PushStatus::Applied } else { PushStatus::Stale });
    }
    sqlx::query("UPDATE users SET seq = $2 WHERE id = $1").bind(&auth.user).bind(seq).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct PullArgs { since: i64, limit: i64 }

async fn pull(State(app): Ctx, auth: Auth, Query(q): Query<PullArgs>) -> Reply<Json<PullPage>> {
    let limit = q.limit.clamp(1, 500);
    // `before` is the size of the earlier rows, so the first row always fits.
    let rows = sqlx::query(
        "SELECT kind, id, version, deleted, payload, seq FROM (
            SELECT *, coalesce(sum(length(payload)) OVER (ORDER BY seq ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS before
            FROM (SELECT * FROM items WHERE user_id = $1 AND seq > $2 ORDER BY seq LIMIT $3) page
         ) sized WHERE before < $4 ORDER BY seq",
    ).bind(&auth.user).bind(q.since).bind(limit).bind(PAGE_BYTES).fetch_all(&app.db).await?;
    let cursor = rows.last().map_or(q.since, |r| r.get("seq"));
    let more: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM items WHERE user_id = $1 AND seq > $2)").bind(&auth.user).bind(cursor).fetch_one(&app.db).await?;
    let items = rows.iter().map(|r| {
        let kind = serde_json::from_value(serde_json::Value::String(r.get("kind"))).map_err(|e| Failure::Internal(e.to_string()))?;
        Ok(WireItem { kind, id: r.get("id"), version: r.get("version"), deleted: r.get("deleted"), payload: r.get("payload") })
    }).collect::<Reply<Vec<_>>>()?;
    Ok(Json(PullPage { items, cursor, more }))
}

async fn put_blob(State(app): Ctx, auth: Auth, Path(id): Path<String>, body: Bytes) -> Reply<StatusCode> {
    if !valid_id(&id) {
        return Err(bad("That is not a valid image ID."));
    }
    if over_quota(&app, &auth.user, body.len() as i64).await? {
        return Err(FULL);
    }
    sqlx::query("INSERT INTO blobs VALUES ($1, $2, $3) ON CONFLICT (user_id, id) DO UPDATE SET data = excluded.data")
        .bind(&auth.user).bind(&id).bind(body.as_ref()).execute(&app.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_blob(State(app): Ctx, auth: Auth, Path(id): Path<String>) -> Reply<Vec<u8>> {
    sqlx::query_scalar("SELECT data FROM blobs WHERE user_id = $1 AND id = $2").bind(&auth.user).bind(&id).fetch_optional(&app.db).await?
        .ok_or(Failure::Client(StatusCode::NOT_FOUND, "No such image."))
}
