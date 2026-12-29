//! The operating system clipboard behind one small interface:
//! `watch` (blocks, calling back on every change by another app), `read`, `write`.
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::*;

pub type Result<T> = std::result::Result<T, String>;
