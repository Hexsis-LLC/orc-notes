//! Sync between the owner's own machines through their sync service
//! ([ADR 0015](../../../../docs/adr/0015-sync-operations-and-ids.md),
//! [ADR 0016](../../../../docs/adr/0016-sync-transport.md)).
//!
//! The core holds what a machine keeps about its connection and never
//! reaches the network: requests are made by the `orcnotes-sync-client`
//! crate, which the CLI and the app share.

/// Whether several machines can share one workspace (`workspace link`).
/// Off, as built and released: every machine's work stays its own, and
/// another machine holds it as a read-only copy. The code sharing needs is
/// unreachable then, and the tests of it run only with the `sharing`
/// feature, until the next change deletes both. What a development build
/// that shared left in a database stays there and is ignored: the reads of
/// it, such as [`links::of`], answer that there's none.
pub const SHARING: bool = cfg!(feature = "sharing");

pub mod awaiting;
pub mod conflicts;
pub mod delete;
pub mod full_copy;
pub mod group;
pub mod identity;
pub mod later;
pub mod left;
pub mod links;
pub mod locate;
pub mod operation;
pub mod outbox;
pub mod receive;
pub mod scope;
pub mod settings;
pub mod snapshot;
pub mod stopped;
pub mod switch;
pub mod undo;

pub use receive::apply_workspace_delete;
