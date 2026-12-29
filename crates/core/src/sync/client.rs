//! HTTP implementation of `Remote`, plus account and device management.
use super::protocol::*;
use super::Remote;
use crate::crypto::{random, AccountKeys, Key, PasswordKeys};
use crate::error::{Error, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::{redirect, Method, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::time::Duration;
use zeroize::Zeroizing;

/// Everything needed to resume a session. Belongs in the OS keychain only.
#[derive(Clone, Serialize, Deserialize)]
pub struct Credentials {
    pub server: String,
    pub email: String,
    pub device_id: String,
    token: String,
    data_key: String,
}

impl Credentials {
    fn data_key(&self) -> Result<Zeroizing<Key>> {
        let raw = Zeroizing::new(STANDARD.decode(&self.data_key).map_err(|_| Error::Decrypt)?);
        Ok(Zeroizing::new(raw.as_slice().try_into().map_err(|_| Error::Decrypt)?))
    }
    pub fn keys(&self) -> Result<AccountKeys> { Ok(AccountKeys::new(&*self.data_key()?)) }
}

/// Accepts HTTPS anywhere, and plain HTTP only for this computer.
pub fn check_server(raw: &str) -> Result<Url> {
    let url = Url::parse(raw.trim().trim_end_matches('/')).map_err(|_| Error::invalid("Enter a full server address, such as https://sync.example.com."))?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    match url.scheme() {
        "https" => Ok(url),
        "http" if local => Ok(url),
        _ => Err(Error::invalid("The server address must start with https://.")),
    }
}

pub struct HttpRemote { http: Client, base: String, token: Option<String> }

impl HttpRemote {
    fn anonymous(server: &str) -> Result<Self> {
        let base = check_server(server)?.as_str().trim_end_matches('/').to_string();
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(90))
            // A redirect could move the session token to another host or to plain HTTP.
            .redirect(redirect::Policy::none())
            .user_agent("ClipStack")
            .build().map_err(|e| Error::Offline(e.to_string()))?;
        Ok(Self { http, base, token: None })
    }

    pub fn new(c: &Credentials) -> Result<Self> {
        Ok(Self { token: Some(c.token.clone()), ..Self::anonymous(&c.server)? })
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let r = self.http.request(method, format!("{}/v1/{path}", self.base));
        match &self.token { Some(t) => r.bearer_auth(t), None => r }
    }

    fn send(&self, r: RequestBuilder) -> Result<Response> {
        let res = r.send().map_err(|e| Error::Offline(if e.is_timeout() { "timed out".into() } else { "no connection".into() }))?;
        let status = res.status();
        if status.is_success() {
            return Ok(res);
        }
        let message = res.json::<ErrorReply>().map(|e| e.error).unwrap_or_else(|_| format!("server error {status}"));
        Err(match status {
            StatusCode::UNAUTHORIZED if self.token.is_some() => Error::Unauthorized,
            StatusCode::NOT_FOUND => Error::NotFound,
            s if s.is_server_error() || (s == StatusCode::TOO_MANY_REQUESTS && self.token.is_some()) => Error::Offline(message),
            _ => Error::Invalid(message),
        })
    }

    fn json<T: DeserializeOwned>(&self, r: RequestBuilder) -> Result<T> {
        self.send(r)?.json().map_err(|e| Error::Offline(e.to_string()))
    }

    pub fn devices(&self) -> Result<Vec<Device>> { self.json(self.request(Method::GET, "devices")) }
    pub fn revoke(&self, id: &str) -> Result<()> { self.send(self.request(Method::DELETE, &format!("devices/{id}"))).map(drop) }
    /// Erases the account and everything stored on the server.
    pub fn delete_account(&self) -> Result<()> { self.send(self.request(Method::DELETE, "account")).map(drop) }
}

fn clean_email(email: &str) -> Result<String> {
    let e = email.trim().to_lowercase();
    if e.len() > 254 || !e.contains('@') || e.starts_with('@') || e.ends_with('@') {
        return Err(Error::invalid("Enter a valid email address."));
    }
    Ok(e)
}

fn check_password(password: &str) -> Result<()> {
    if password.chars().count() < 10 {
        return Err(Error::invalid("Use a password of at least 10 characters. It protects everything you sync."));
    }
    Ok(())
}

/// Changes the password and signs out every other device.
pub fn change_password(c: &Credentials, current: &str, new: &str) -> Result<()> {
    check_password(new)?;
    let api = HttpRemote::new(c)?;
    let salt: PreloginReply = api.json(api.request(Method::POST, "auth/prelogin").json(&Prelogin { email: c.email.clone() }))?;
    let old = PasswordKeys::derive(current, &salt.salt)?;
    let new_salt = random::<16>();
    let keys = PasswordKeys::derive(new, &new_salt)?;
    let body = ChangePassword {
        auth_key: old.auth.to_vec(), new_salt: new_salt.to_vec(),
        new_auth_key: keys.auth.to_vec(), new_wrapped_key: keys.wrap(&*c.data_key()?),
    };
    api.send(api.request(Method::PUT, "account/password").json(&body)).map(drop)
}

pub fn register(server: &str, email: &str, password: &str, device: DeviceInfo) -> Result<Credentials> {
    let email = clean_email(email)?;
    check_password(password)?;
    let api = HttpRemote::anonymous(server)?;
    let salt = random::<16>();
    let data_key = random::<32>();
    let keys = PasswordKeys::derive(password, &salt)?;
    let body = Register { email: email.clone(), salt: salt.to_vec(), auth_key: keys.auth.to_vec(), wrapped_key: keys.wrap(&data_key), device };
    let s: Session = api.json(api.request(Method::POST, "auth/register").json(&body))?;
    Ok(Credentials { server: api.base, email, device_id: s.device_id, token: s.token, data_key: STANDARD.encode(data_key) })
}

pub fn login(server: &str, email: &str, password: &str, device: DeviceInfo) -> Result<Credentials> {
    let email = clean_email(email)?;
    let api = HttpRemote::anonymous(server)?;
    let salt: PreloginReply = api.json(api.request(Method::POST, "auth/prelogin").json(&Prelogin { email: email.clone() }))?;
    let keys = PasswordKeys::derive(password, &salt.salt)?;
    let s: Session = api.json(api.request(Method::POST, "auth/login").json(&Login { email: email.clone(), auth_key: keys.auth.to_vec(), device }))?;
    let data_key = keys.unwrap(&s.wrapped_key)?;
    Ok(Credentials { server: api.base, email, device_id: s.device_id, token: s.token, data_key: STANDARD.encode(data_key) })
}

impl Remote for HttpRemote {
    fn push(&self, items: &[WireItem]) -> Result<Vec<PushStatus>> { self.json(self.request(Method::POST, "sync/push").json(items)) }
    fn pull(&self, since: i64, limit: u32) -> Result<PullPage> { self.json(self.request(Method::GET, &format!("sync/pull?since={since}&limit={limit}"))) }
    fn put_blob(&self, id: &str, sealed: Vec<u8>) -> Result<()> { self.send(self.request(Method::PUT, &format!("blobs/{id}")).body(sealed)).map(drop) }
    fn get_blob(&self, id: &str) -> Result<Vec<u8>> {
        Ok(self.send(self.request(Method::GET, &format!("blobs/{id}")))?.bytes().map_err(|e| Error::Offline(e.to_string()))?.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_is_only_allowed_locally() {
        assert!(check_server("https://sync.example.com").is_ok());
        assert!(check_server("http://localhost:8787/").is_ok());
        assert!(check_server("http://sync.example.com").is_err());
        assert!(check_server("http://localhost.evil.com").is_err());
        assert!(check_server("sync.example.com").is_err());
    }
}
