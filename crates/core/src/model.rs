use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Text, Rich, Url, Email, Phone, Color, Code, Json, Sql, Command, Image, Files }

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Text, Kind::Rich, Kind::Url, Kind::Email, Kind::Phone, Kind::Color,
        Kind::Code, Kind::Json, Kind::Sql, Kind::Command, Kind::Image, Kind::Files,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text", Kind::Rich => "rich", Kind::Url => "url", Kind::Email => "email",
            Kind::Phone => "phone", Kind::Color => "color", Kind::Code => "code", Kind::Json => "json",
            Kind::Sql => "sql", Kind::Command => "command", Kind::Image => "image", Kind::Files => "files",
        }
    }

    pub fn parse(s: &str) -> Kind {
        Kind::ALL.into_iter().find(|k| k.as_str() == s).unwrap_or(Kind::Text)
    }
}

/// Decoded pixels, RGBA8.
#[derive(Clone)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One clipboard state, as read from or written to the operating system.
#[derive(Clone, Default)]
pub struct Clip {
    pub text: Option<String>,
    pub html: Option<String>,
    pub rtf: Option<String>,
    pub image: Option<Pixels>,
    pub files: Vec<String>,
    pub source_app: Option<String>,
    pub source_path: Option<String>,
    /// On read: the source asked not to be recorded. On write: ask others not to record it.
    pub concealed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Meta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    pub lines: u32,
    pub words: u32,
    pub chars: u32,
    /// Number of files for file entries.
    pub items: u32,
    pub has_rich: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub preview: String,
    pub meta: Meta,
    pub size: i64,
    pub blob_hash: Option<String>,
    pub source_app: Option<String>,
    pub captured_at: i64,
    pub created_at: i64,
    pub use_count: i64,
    pub pinned: bool,
    pub collection_id: Option<String>,
    /// Why the entry is treated as a secret, for example "GitHub token".
    pub sensitive: Option<String>,
    pub expires_at: Option<i64>,
    pub synced: bool,
    #[serde(skip)]
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRef {
    pub path: String,
    pub exists: bool,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDetail {
    #[serde(flatten)]
    pub entry: Entry,
    /// None for a secret that was not explicitly revealed.
    pub content: Option<String>,
    pub html: Option<String>,
    pub files: Vec<FileRef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Query {
    pub text: String,
    pub kinds: Vec<Kind>,
    pub app: Option<String>,
    pub collection_id: Option<String>,
    pub pinned: bool,
    pub after: Option<i64>,
    pub before: Option<i64>,
    pub cursor: Option<Cursor>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cursor {
    pub captured_at: i64,
    pub seq: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub entries: Vec<Entry>,
    pub next: Option<Cursor>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Snippet {
    pub id: String,
    pub title: String,
    pub content: String,
    pub category: String,
    pub tags: Vec<String>,
    pub favorite: bool,
    /// Typed text that expands into the snippet, for example ";sig".
    pub trigger: String,
    pub shortcut: String,
    pub use_count: i64,
    pub updated_at: i64,
    pub local_only: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub color: String,
    pub icon: String,
    pub position: i64,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "type", content = "value")]
pub enum Ingest {
    Added(String),
    /// Already known: moved to the top of history.
    Bumped(String),
    Skipped(&'static str),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: i64,
    pub pinned: i64,
    pub database_bytes: u64,
    pub image_bytes: u64,
    pub apps: Vec<(String, i64)>,
}
