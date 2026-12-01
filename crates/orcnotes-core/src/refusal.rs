//! The refusal log: one machine-local row per CLI refusal, for retros
//! (retro-findings FR-058 to FR-062, ADR 0021).
//!
//! A row holds the refusal's code, the command's subcommand path without its
//! arguments, the workspace when one was found, the session named with
//! `--session`, a hold's fingerprint, and the time. Writing it is never a
//! session write and never refuses: [`record`] swallows every failure, so
//! the refusal it records prints and exits as it would without the log. It
//! never opens a database that doesn't exist yet or that isn't at this
//! build's schema, so recording a refusal never creates, migrates, or moves
//! anything. The log keeps its newest [`KEEP`] rows and never syncs.

use crate::clock;
use crate::detect::Locator;
use crate::error::Result;
use crate::schema::SCHEMA_VERSION;
use crate::store::DATABASE_FILE;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::path::Path;
use std::time::Duration;

/// How many rows the refusal log keeps: weeks of refusals at the rate
/// dogfooding showed, and well under a megabyte.
pub const KEEP: i64 = 10_000;

/// How long recording a refusal waits for another writer before it gives
/// up, so the log never slows a refused command much.
const BUSY_TIMEOUT: Duration = Duration::from_millis(500);

/// One refusal to record.
#[derive(Debug, Clone, Copy)]
pub struct Refusal<'a> {
    /// The error code, such as `CHECKPOINT_PENDING`, or `USAGE` for a usage
    /// error.
    pub code: &'a str,
    /// The subcommand path, such as `entry status`: never an argument.
    pub command: &'a str,
    /// Where the command ran, to find its workspace, when known.
    pub locator: Option<&'a Locator>,
    /// The session given with `--session`, as given.
    pub session: Option<&'a str>,
    /// A hold's fingerprint, for the hold codes.
    pub hold: Option<&'a str>,
}

/// Records `refusal` in the database in `dir`, ignoring every failure: a
/// missing database, one at another schema, a busy one, or a failed write
/// all leave the refusal unrecorded and change nothing else.
pub fn record(dir: &Path, refusal: &Refusal<'_>) {
    let _ = try_record(dir, refusal);
}

fn try_record(dir: &Path, refusal: &Refusal<'_>) -> Result<()> {
    let Some(conn) = open_existing(dir)? else {
        return Ok(());
    };
    record_in(&conn, refusal)
}

/// Records `refusal` on an open connection, trimming the log to [`KEEP`]
/// rows in the same transaction.
pub fn record_in(conn: &Connection, refusal: &Refusal<'_>) -> Result<()> {
    let workspace = refusal
        .locator
        .and_then(|locator| crate::workspace::find(conn, locator).ok())
        .map(|workspace| workspace.id);
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let written = (|| -> Result<()> {
        conn.execute(
            "INSERT INTO refusals (code, command, workspace_id, session, hold, refused_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                refusal.code,
                refusal.command,
                workspace,
                refusal.session,
                refusal.hold,
                clock::system_now()
            ],
        )?;
        conn.execute(
            "DELETE FROM refusals WHERE id <= (SELECT MAX(id) FROM refusals) - ?1",
            [KEEP],
        )?;
        Ok(())
    })();
    match written {
        Ok(()) => conn.execute_batch("COMMIT")?,
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(error);
        }
    }
    Ok(())
}

/// The database in `dir`, opened without creating or migrating it, or
/// `None` when there is none or it isn't at this build's schema.
pub fn open_existing(dir: &Path) -> Result<Option<Connection>> {
    let path = dir.join(DATABASE_FILE);
    let exists = std::fs::metadata(&path)
        .map(|meta| meta.len() > 0)
        .unwrap_or(false);
    if !exists {
        return Ok(None);
    }
    let conn = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != SCHEMA_VERSION {
        return Ok(None);
    }
    Ok(Some(conn))
}

/// Whether the log already holds a refusal in `session` of workspace
/// `workspace` with `code` and the hold fingerprint `hold`: a repeat of the
/// same hold.
pub fn seen(
    conn: &Connection,
    workspace: Option<i64>,
    session: &str,
    code: &str,
    hold: &str,
) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM refusals
              WHERE workspace_id IS ?1 AND session = ?2 AND code = ?3 AND hold = ?4
              LIMIT 1",
            params![workspace, session, code, hold],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}
