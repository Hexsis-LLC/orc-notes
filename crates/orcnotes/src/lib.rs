//! The `orcnotes` CLI as a library: its command tree, its commands, and
//! how they record and replay operations (sync-service FR-015). The binary
//! in `main.rs` parses the command line and runs it; tests and replay run
//! commands in process.

pub mod advice;
pub mod cli;
pub mod commands;
pub mod consolidate;
pub mod context;
pub mod contract;
pub mod copies;
pub mod expect;
pub mod group;
pub mod holders;
pub mod joined;
pub mod kept;
pub mod link;
pub mod linking;
pub mod merged;
pub mod misplaced;
pub mod only_reads;
pub mod operations;
pub mod output;
pub mod place;
pub mod proof;
pub mod render;
pub mod skill;
pub mod sync_now;
