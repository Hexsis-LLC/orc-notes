//! Sync between the owner's own machines through their sync service
//! ([ADR 0015](../../../../docs/adr/0015-sync-operations-and-ids.md),
//! [ADR 0016](../../../../docs/adr/0016-sync-transport.md)).
//!
//! The core holds what a machine keeps about its connection and never
//! reaches the network: requests are made by the `orcnotes-sync-client`
//! crate, which the CLI and the app share.

pub mod awaiting;
pub mod conflicts;
pub mod delete;
pub mod identity;
pub mod later;
pub mod left;
pub mod links;
pub mod locate;
pub mod operation;
pub mod outbox;
pub mod receive;
pub mod restored;
pub mod scope;
pub mod settings;
pub mod snapshot;
pub mod stopped;
pub mod switch;
pub mod undo;

pub use receive::apply_workspace_delete;
