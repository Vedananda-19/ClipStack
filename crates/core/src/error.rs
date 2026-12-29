#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("Invalid data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Could not decrypt: wrong key or damaged data")]
    Decrypt,
    #[error("Not found")]
    NotFound,
    /// Worth retrying: the server could not be reached or is overloaded.
    #[error("Cannot reach the sync server: {0}")]
    Offline(String),
    /// The device was revoked or the session is no longer valid.
    #[error("This device is signed out")]
    Unauthorized,
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Error::Invalid(msg.into())
    }
}
