//! Release helpers for the macOS bundle and the Linux packages, run by `scripts/release/` on the
//! owner's Mac and Arch machine (docs/operations/release.md).
//!
//! Each helper refuses an input it can't vouch for, naming the input and
//! what's wrong, so a release never publishes a manifest, cask, or update the
//! app can't use. None of them reads the network or writes outside the paths
//! it's given.

pub mod aur;
pub mod cask;
pub mod deb;
pub mod dependencies;
pub mod elf;
pub mod linux_package;
pub mod manifest;
pub mod release_gate;
pub mod rpm_package;
pub mod signature;
pub mod version;

use std::fmt;

/// The workspace version this tool was built at: the version the app, the
/// CLI, and the skill share.
pub const WORKSPACE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Why a helper refused its input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
