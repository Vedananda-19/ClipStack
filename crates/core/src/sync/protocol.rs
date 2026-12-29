//! Wire types shared by the desktop client and the server.
use crate::store::RecordKind;
use serde::{Deserialize, Serialize};

/// Base64 for byte fields inside JSON.
pub mod b64 {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> { s.serialize_str(&STANDARD.encode(v)) }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        STANDARD.decode(String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireItem {
    pub kind: RecordKind,
    pub id: String,
    pub version: String,
    pub deleted: bool,
    #[serde(with = "b64")]
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PushStatus {
    Applied,
    /// The server has the same or a newer version. Pull to receive it.
    Stale,
    Rejected,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PullPage { pub items: Vec<WireItem>, pub cursor: i64, pub more: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo { pub name: String, pub platform: String }

#[derive(Debug, Serialize, Deserialize)]
pub struct Prelogin { pub email: String }

#[derive(Debug, Serialize, Deserialize)]
pub struct PreloginReply { #[serde(with = "b64")] pub salt: Vec<u8> }

#[derive(Debug, Serialize, Deserialize)]
pub struct Register {
    pub email: String,
    #[serde(with = "b64")] pub salt: Vec<u8>,
    #[serde(with = "b64")] pub auth_key: Vec<u8>,
    #[serde(with = "b64")] pub wrapped_key: Vec<u8>,
    pub device: DeviceInfo,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Login { pub email: String, #[serde(with = "b64")] pub auth_key: Vec<u8>, pub device: DeviceInfo }

/// The data key stays the same and is only wrapped again, so nothing is uploaded a second time.
#[derive(Debug, Serialize, Deserialize)]
pub struct ChangePassword {
    #[serde(with = "b64")] pub auth_key: Vec<u8>,
    #[serde(with = "b64")] pub new_salt: Vec<u8>,
    #[serde(with = "b64")] pub new_auth_key: Vec<u8>,
    #[serde(with = "b64")] pub new_wrapped_key: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Session { pub token: String, pub device_id: String, #[serde(with = "b64")] pub wrapped_key: Vec<u8> }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device { pub id: String, pub name: String, pub platform: String, pub created_at: i64, pub last_seen_at: i64, pub current: bool }

#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorReply { pub error: String }

/// Versions further in the future than this are refused, since they would win every conflict.
pub const MAX_CLOCK_SKEW_MS: i64 = 24 * 60 * 60 * 1000;
