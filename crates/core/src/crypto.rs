//! Keys and authenticated encryption. Two separate key families:
//! `LocalKeys` protect data on this device; `AccountKeys` protect synced data.
use crate::error::{Error, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub type Key = [u8; 32];

pub fn random<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).expect("the operating system provides randomness");
    out
}

/// Output is `nonce (24 bytes) || ciphertext`. `aad` is authenticated but not stored.
pub fn seal(key: &Key, aad: &[u8], plain: &[u8]) -> Vec<u8> {
    let nonce = random::<24>();
    let cipher = XChaCha20Poly1305::new(key.into());
    let body = cipher.encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad }).expect("in-memory encryption");
    [nonce.as_slice(), &body].concat()
}

pub fn open(key: &Key, aad: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if sealed.len() < 24 {
        return Err(Error::Decrypt);
    }
    let (nonce, body) = sealed.split_at(24);
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad })
        .map(Zeroizing::new)
        .map_err(|_| Error::Decrypt)
}

/// Identifies content. Never stored directly: always keyed first.
pub fn digest(tag: &str, parts: &[&[u8]]) -> Key {
    let mut h = blake3::Hasher::new();
    h.update(tag.as_bytes());
    for p in parts {
        h.update(&(p.len() as u64).to_le_bytes());
        h.update(p);
    }
    *h.finalize().as_bytes()
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct LocalKeys { hash: Key, secret: Key }

impl LocalKeys {
    pub fn new(master: &Key) -> Self {
        Self {
            hash: blake3::derive_key("ClipStack 2026 local content hash", master),
            secret: blake3::derive_key("ClipStack 2026 local secret encryption", master),
        }
    }
    pub fn hash(&self, digest: &Key) -> String {
        blake3::keyed_hash(&self.hash, digest).to_hex().to_string()
    }
    pub fn seal(&self, id: &str, text: &str) -> Vec<u8> {
        seal(&self.secret, id.as_bytes(), text.as_bytes())
    }
    pub fn open(&self, id: &str, sealed: &[u8]) -> Result<String> {
        let plain = open(&self.secret, id.as_bytes(), sealed)?;
        String::from_utf8(plain.to_vec()).map_err(|_| Error::Decrypt)
    }
}

/// Derived from the account's random data key. Identical on all of the user's devices.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct AccountKeys { id: Key, record: Key, blob: Key }

impl AccountKeys {
    pub fn new(data_key: &Key) -> Self {
        Self {
            id: blake3::derive_key("ClipStack 2026 sync content id", data_key),
            record: blake3::derive_key("ClipStack 2026 sync record encryption", data_key),
            blob: blake3::derive_key("ClipStack 2026 sync blob encryption", data_key),
        }
    }
    /// Same content, same account: same ID on every device. Reveals nothing to the server.
    pub fn content_id(&self, digest: &Key) -> String {
        blake3::keyed_hash(&self.id, digest).to_hex()[..32].to_string()
    }
    pub fn seal_record(&self, aad: &str, plain: &[u8]) -> Vec<u8> { seal(&self.record, aad.as_bytes(), plain) }
    pub fn open_record(&self, aad: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> { open(&self.record, aad.as_bytes(), sealed) }
    pub fn seal_blob(&self, id: &str, plain: &[u8]) -> Vec<u8> { seal(&self.blob, id.as_bytes(), plain) }
    pub fn open_blob(&self, id: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> { open(&self.blob, id.as_bytes(), sealed) }
}

/// What a password turns into. Only `auth` is ever sent to the server.
pub struct PasswordKeys { pub auth: Key, wrap: Key }

impl PasswordKeys {
    /// Deliberately slow and memory-hard (64 MB), to make password guessing expensive.
    pub fn derive(password: &str, salt: &[u8]) -> Result<Self> {
        let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| Error::invalid(e.to_string()))?;
        let mut master = Zeroizing::new([0u8; 32]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password.as_bytes(), salt, master.as_mut())
            .map_err(|e| Error::invalid(e.to_string()))?;
        Ok(Self {
            auth: blake3::derive_key("ClipStack 2026 password authentication", master.as_ref()),
            wrap: blake3::derive_key("ClipStack 2026 password key wrapping", master.as_ref()),
        })
    }
    pub fn wrap(&self, data_key: &Key) -> Vec<u8> { seal(&self.wrap, b"data-key", data_key) }
    pub fn unwrap(&self, wrapped: &[u8]) -> Result<Key> {
        open(&self.wrap, b"data-key", wrapped)?.as_slice().try_into().map_err(|_| Error::Decrypt)
    }
}

impl Drop for PasswordKeys {
    fn drop(&mut self) { self.auth.zeroize(); self.wrap.zeroize(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_data_is_bound_to_its_context() {
        let key = random::<32>();
        let sealed = seal(&key, b"record-1", b"hello");
        assert_eq!(open(&key, b"record-1", &sealed).unwrap().as_slice(), b"hello");
        assert!(open(&key, b"record-2", &sealed).is_err());
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(&key, b"record-1", &bad).is_err());
    }

    #[test]
    fn only_the_right_password_unwraps_the_data_key() {
        let data_key = random::<32>();
        let salt = random::<16>();
        let keys = PasswordKeys::derive("correct horse", &salt).unwrap();
        let wrapped = keys.wrap(&data_key);
        assert_eq!(PasswordKeys::derive("correct horse", &salt).unwrap().unwrap(&wrapped).unwrap(), data_key);
        assert!(PasswordKeys::derive("wrong horse", &salt).unwrap().unwrap(&wrapped).is_err());
        assert_ne!(keys.auth, keys.wrap);
    }
}
