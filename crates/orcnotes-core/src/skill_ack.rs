//! Acknowledgements of the Orc Notes skill (ADR 0006): after the CLI refreshes
//! or installs the skill, writes wait until an agent rereads it and records
//! the CLI's version and the skill's content hash here. One acknowledgement
//! covers one version and content hash. They belong to no workspace.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use rusqlite::{Connection, OptionalExtension, params};

/// Whether the skill at `version` with `content_hash` is acknowledged.
pub fn is_acknowledged(conn: &Connection, version: &str, content_hash: &str) -> Result<bool> {
    Ok(acknowledged_at(conn, version, content_hash)?.is_some())
}

/// When the skill at `version` with `content_hash` was acknowledged, if it was.
pub fn acknowledged_at(
    conn: &Connection,
    version: &str,
    content_hash: &str,
) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT acked_at FROM skill_acks WHERE version = ?1 AND content_hash = ?2",
            params![version, content_hash],
            |row| row.get(0),
        )
        .optional()?)
}

/// Records that an agent reread the skill at `version` with `content_hash`,
/// returning when. Refuses with `NO_CHANGE` when it is already acknowledged.
pub fn acknowledge(conn: &Connection, version: &str, content_hash: &str) -> Result<String> {
    if let Some(at) = acknowledged_at(conn, version, content_hash)? {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the Orc Notes skill {version} (content {content_hash}) was already acknowledged at {at}, so there's nothing to do"
            ),
        ));
    }
    let now = clock::now();
    conn.execute(
        "INSERT INTO skill_acks (version, content_hash, acked_at) VALUES (?1, ?2, ?3)",
        params![version, content_hash, now],
    )?;
    Ok(now)
}
