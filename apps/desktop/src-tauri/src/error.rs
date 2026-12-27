//! A failed command: the core's error code, message, and details, as the
//! command contract defines them, plus the app's own codes for a database
//! that isn't ready (`docs/design/desktop-app.md`).

use orcnotes_core::read_only::{DatabaseState, DatabaseStatus};
use serde::Serialize;
use serde_json::{Value, json};

/// What a command rejects with.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommandError {
    pub code: String,
    pub message: String,
    pub details: Option<Value>,
}

/// A command's result: its object, or why it failed.
pub type CommandResult<T = Value> = Result<T, CommandError>;

impl CommandError {
    pub fn new(code: &str, message: impl Into<String>) -> CommandError {
        CommandError {
            code: code.to_owned(),
            message: message.into(),
            details: None,
        }
    }

    /// The error for a database that isn't ready: missing, older, or newer
    /// than the app's schema. The front end shows a screen for each.
    pub fn not_ready(status: &DatabaseStatus) -> CommandError {
        let path = status.path.display();
        // A database the app reads at an older schema is still older than
        // the app's own, which only the CLI migrates, as Sync now refuses it.
        let older = match status.state {
            DatabaseState::Older => true,
            DatabaseState::Ready => status.schema_version < Some(status.app_schema_version),
            DatabaseState::Missing | DatabaseState::Newer => false,
        };
        let (code, message) = match status.state {
            DatabaseState::Missing => (
                "DATABASE_MISSING",
                format!(
                    "No Orc Notes database is at {path} yet; the CLI creates it: run `orcnotes skills install --all`, then `orcnotes skills ack` once the agent has read the skill, then `orcnotes init` in a repository."
                ),
            ),
            _ if older => (
                "DATABASE_TOO_OLD",
                format!(
                    "The database at {path} uses an older schema; run any `orcnotes` command to upgrade it."
                ),
            ),
            DatabaseState::Older | DatabaseState::Newer | DatabaseState::Ready => (
                "DATABASE_TOO_NEW",
                format!(
                    "The database at {path} uses a newer schema than this app; update Orc Notes."
                ),
            ),
        };
        CommandError {
            code: code.to_owned(),
            message,
            details: Some(json!({
                "path": status.path.display().to_string(),
                "schema_version": status.schema_version,
                "app_schema_version": status.app_schema_version,
            })),
        }
    }
}

impl From<orcnotes_core::Error> for CommandError {
    fn from(error: orcnotes_core::Error) -> CommandError {
        CommandError {
            code: error.code.as_str().to_owned(),
            message: error.message,
            details: error.details,
        }
    }
}

impl From<serde_json::Error> for CommandError {
    fn from(error: serde_json::Error) -> CommandError {
        CommandError::new("STORAGE", error.to_string())
    }
}
