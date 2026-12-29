//! The domain and storage of Orc Notes: workspaces, sessions, entries, versions,
//! workflows, links, fog items, session logs, instructions, and friction,
//! kept in one SQLite database.
//!
//! The CLI and the desktop app are thin adapters over this crate, so every rule
//! lives here once.

pub mod adopt;
pub mod backups;
pub mod baseline;
pub mod carry_out;
pub mod checklist;
pub mod checkpoint;
pub mod clock;
pub mod context_check;
pub mod context_proof;
pub mod data_move;
pub mod deadline;
pub mod deletion;
pub mod detect;
pub mod drift;
pub mod entry;
pub mod error;
pub mod finished;
pub mod fog;
pub mod friction;
pub mod harness;
pub mod human_step;
pub mod link;
pub mod log;
pub mod machine;
pub mod map;
pub mod names;
pub mod next_step;
pub mod note_history;
pub mod note_shape;
pub mod numbering;
pub mod overview;
pub mod park;
pub mod place;
pub mod read_only;
pub mod schema;
pub mod semver;
pub mod session;
pub mod session_overview;
pub mod session_work;
pub mod setup_prompt;
pub mod skill;
pub mod skill_ack;
pub mod space;
pub mod staleness;
pub mod store;
pub mod sync;
pub mod types;
pub mod updates;
pub mod version;
pub mod waiting;
pub mod whole_file;
pub mod workflow;
pub mod workspace;

pub mod instruction;
pub mod instruction_read;
pub mod reference;
pub mod refusal;
pub mod refused_write;
pub mod removal;
pub mod renamed;
pub mod retro;
pub mod revisit;
pub mod rollup;
pub mod workflow_reference;

pub use error::{Error, ErrorCode, Result};
pub use store::Store;

/// The version of Orc Notes this core belongs to.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
