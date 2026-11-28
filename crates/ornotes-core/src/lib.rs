//! The domain and storage of OR Notes: workspaces, sessions, entries, versions,
//! workflows, links, fog items, and instructions, kept in one SQLite database.

/// The version of OR Notes this core belongs to.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
