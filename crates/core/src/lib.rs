//! ClipStack's platform-independent core: storage, search, classification,
//! secret detection, encryption and the sync engine.
pub mod cf_html;
pub mod classify;
pub mod clock;
pub mod crypto;
pub mod error;
pub mod model;
pub mod sensitive;
pub mod settings;
pub mod store;
pub mod sync;

pub use error::{Error, Result};
