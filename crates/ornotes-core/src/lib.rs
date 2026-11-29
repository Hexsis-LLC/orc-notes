//! The domain and storage of OR Notes: workspaces, sessions, entries, versions,
//! workflows, links, fog items, session logs, instructions, and friction,
//! kept in one SQLite database.
//!
//! The CLI and the desktop app are thin adapters over this crate, so every rule
//! lives here once.

pub mod baseline;
pub mod carry_out;
pub mod checkpoint;
pub mod clock;
pub mod detect;
pub mod drift;
pub mod entry;
pub mod error;
pub mod fog;
pub mod friction;
pub mod link;
pub mod log;
pub mod map;
pub mod next_step;
pub mod note_shape;
pub mod schema;
pub mod semver;
pub mod session;
pub mod session_work;
pub mod skill_ack;
pub mod staleness;
pub mod store;
pub mod types;
pub mod version;
pub mod workflow;
pub mod workspace;

pub mod instruction;
pub mod reference;
pub mod workflow_reference;

pub use error::{Error, ErrorCode, Result};
pub use store::Store;

/// The version of OR Notes this core belongs to.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
