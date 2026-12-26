//! Applying another machine's `workspace.delete` (workspace-delete FR-011):
//! the receiving machine removes the workspace from that machine's
//! read-only copy, drops the parts it holds unfinished of the operations the
//! delete names, and records the deletion, so a checkout it linked is told
//! the user deleted it.
//!
//! A read-only copy holds only its own machine's work, and a delete is
//! applied into the copy of the machine that sent it, so a delete one
//! machine sends of another's workspace finds nothing to remove there.
//! Phase 3 keeps no received envelopes, so there are no received
//! operations to erase: what a copy holds of a workspace is its rows, and
//! its unfinished parts.

use crate::deletion::{Recorded, append, checkpoint, remove};
use crate::error::Result;
use crate::store::{BUSY_TIMEOUT, DATABASE_FILE, Store};
use crate::sync::operation::{Envelope, Operation};
use rusqlite::OptionalExtension;
use std::path::Path;

/// What applying a delete did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// The workspace's name, when the copy held it and no longer does,
    /// including when an earlier try of this delete removed it there and
    /// then failed in this machine's own database.
    pub removed: Option<String>,
    /// How many unfinished parts it dropped.
    pub dropped_parts: usize,
    /// Whether this machine's own database held the workspace, linked to a
    /// checkout, and no longer does.
    pub linked: bool,
    /// Why writing this machine's own database failed on the last part,
    /// which a later sync retries: the copy's part is done.
    pub own_failed: Option<String>,
}

/// Applies the `workspace.delete` `envelope` into `copy`, the read-only
/// copy of the machine that sent it, in one transaction with
/// `PRAGMA secure_delete`, then retries the TRUNCATE checkpoint and records
/// the deletion in the record of deletions in `data`, this machine's data
/// folder. Each part drops the unfinished parts its `parted` names; the
/// last part removes the workspace. A delete of a workspace the copy never
/// held, or one applied twice, changes nothing.
pub fn apply_workspace_delete(
    copy: &mut Store,
    data: &Path,
    envelope: &Envelope,
) -> Result<Applied> {
    let (Operation::WorkspaceDelete(body), Some(gid)) = (&envelope.operation, &envelope.workspace)
    else {
        return Ok(Applied::default());
    };
    let args = &body.args;
    let last = args.part >= args.parts;
    let in_copy = |tx: &rusqlite::Connection| -> Result<(Option<String>, usize)> {
        let mut dropped_parts = 0;
        for of in &args.parted {
            dropped_parts += tx.execute(
                "DELETE FROM sync_state WHERE key LIKE 'part:' || ?1 || ':%'",
                [of],
            )?;
        }
        if dropped_parts > 0 {
            owe_checkpoint(tx)?;
        }
        if !last {
            return Ok((None, dropped_parts));
        }
        let pending = pending_key(gid);
        let target: Option<(i64, String)> = tx
            .query_row(
                "SELECT id, name FROM workspaces WHERE gid = ?1",
                [gid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((id, _)) = &target {
            // The copy's global instruction events name the workspace's
            // sessions, as on its own machine; a name another workspace's
            // session in the copy shares stays (revision 10).
            let names = crate::sync::delete::session_names(tx, *id)?;
            crate::sync::delete::strip_local_names(tx, None, &names)?;
            remove(tx, *id)?;
        }
        let removed = match target {
            // Kept until the record of deletions names it, so a try that
            // fails in this machine's own database leaves the name for the
            // next (review round 3 of #136).
            Some((_, name)) => {
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    rusqlite::params![pending, name],
                )?;
                Some(name)
            }
            None => tx
                .query_row(
                    "SELECT value FROM sync_state WHERE key = ?1",
                    [&pending],
                    |row| row.get(0),
                )
                .optional()?,
        };
        Ok((removed, dropped_parts))
    };
    let (removed, dropped_parts) = secure(copy, in_copy)?;
    // The dropped parts' text stays in the write-ahead log until a
    // checkpoint, on every part, not only the last (review of #184).
    if dropped_parts > 0 {
        settle_checkpoint(copy.connection());
    }
    if !last {
        return Ok(Applied {
            dropped_parts,
            ..Applied::default()
        });
    }
    // This machine's own database, whether or not the copy held the
    // workspace, as a copy rebuilt after the service erased it doesn't: a
    // received workspace it keeps there, as one it linked a checkout to, goes
    // too, and copies made from it lose its name (FR-011). The service
    // stores a delete only from the workspace's first sender, so a delete
    // relayed here is the owner's.
    let failed = |error: crate::Error| Applied {
        removed: removed.clone(),
        dropped_parts,
        own_failed: Some(error.message),
        ..Applied::default()
    };
    let mut own = match Store::open(data) {
        Ok(own) => own,
        Err(error) => return Ok(failed(error)),
    };
    let in_own = |tx: &rusqlite::Connection| -> Result<Option<(String, Option<String>)>> {
        blank_copy_sources(tx, gid)?;
        let linked: Option<(i64, String, Option<String>)> = tx
            .query_row(
                "SELECT id, name, repo_root FROM workspaces WHERE gid = ?1 AND received_at IS NOT NULL",
                [gid],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((id, name, root)) = linked else {
            return Ok(None);
        };
        let names = crate::sync::delete::session_names(tx, id)?;
        crate::sync::delete::strip_local_names(tx, None, &names)?;
        remove(tx, id)?;
        Ok(Some((name, root)))
    };
    let linked = match secure(&mut own, in_own) {
        Ok(linked) => linked,
        Err(error) => return Ok(failed(error)),
    };
    let was_linked = linked.is_some();
    let name = removed
        .clone()
        .or_else(|| linked.as_ref().map(|(name, _)| name.clone()));
    if let Some(name) = name {
        let copy_done = removed.is_none()
            || checkpoint(copy.connection(), crate::store::BUSY_TIMEOUT).unwrap_or(false);
        let own_done = linked.is_none()
            || checkpoint(own.connection(), crate::store::BUSY_TIMEOUT).unwrap_or(false);
        // A failure to write the record leaves the delete applied: the copy
        // no longer holds the workspace, and a checkout is told it has none.
        let _ = append(
            data,
            Recorded {
                workspace: name,
                gid: Some(gid.clone()),
                repo_root: linked.and_then(|(_, root)| root),
                deleted_at: crate::clock::now(),
                deleted_on: Some(body.writer.name.clone()).filter(|name| !name.is_empty()),
                checkpointed: copy_done && own_done,
                copy: removed.is_some().then(|| envelope.machine.clone()),
            },
        );
    }
    if removed.is_some() {
        // A failure leaves the name, which only another try of this delete
        // reads.
        let _ = copy.write_unscoped(|tx| {
            tx.execute("DELETE FROM sync_state WHERE key = ?1", [pending_key(gid)])?;
            Ok(())
        });
    }
    Ok(Applied {
        removed,
        dropped_parts,
        linked: was_linked,
        own_failed: None,
    })
}

/// The `sync_state` key, in a copy, naming the workspace `gid` a delete
/// removed there until the record of deletions names it.
fn pending_key(gid: &str) -> String {
    format!("delete_pending:{gid}")
}

/// The `sync_state` key, in a read-only copy, saying a drop of its parts
/// still owes the `TRUNCATE` checkpoint that clears their text from the
/// write-ahead log. The copy retries it whenever it opens.
const CHECKPOINT_OWED: &str = "checkpoint_owed";

/// Drops what `f` drops from the read-only copy `copy`, as unfinished parts
/// of an operation its machine rewrote: runs `f` in one write transaction
/// with `PRAGMA secure_delete`, marking the checkpoint owed in it, then runs
/// the `TRUNCATE` checkpoint, waiting for readers as a delete does, and
/// clears the mark once it takes. A checkpoint a reader blocks stays owed
/// and is retried when the copy next opens.
pub fn drop_securely<T>(
    copy: &mut Store,
    f: impl FnOnce(&rusqlite::Connection) -> Result<T>,
) -> Result<T> {
    let value = secure(copy, |tx| {
        owe_checkpoint(tx)?;
        f(tx)
    })?;
    settle_checkpoint(copy.connection());
    Ok(value)
}

fn owe_checkpoint(tx: &rusqlite::Connection) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, '1')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [CHECKPOINT_OWED],
    )?;
    Ok(())
}

/// Runs the checkpoint `copy` owes, waiting for readers, and clears the
/// mark once it takes. Best-effort: a failure leaves it owed.
fn settle_checkpoint(copy: &rusqlite::Connection) {
    if checkpoint(copy, BUSY_TIMEOUT).unwrap_or(false) {
        let _ = clear_owed(copy);
    }
}

/// Empties the read-only copy in `dir` through its open database, for a
/// platform that can't delete a file another connection holds: Windows,
/// while the app is open.
///
/// SQLite's backup API restores an empty database, at this core's schema,
/// over it. In a WAL database that is one ordinary write transaction, so a
/// reader, in this process or another, never blocks it and is never cut off:
/// it finishes on what it was reading, and sees the empty copy next. A reset
/// (`SQLITE_DBCONFIG_RESET_DATABASE` and `VACUUM`) would leave a database
/// with no schema until a second transaction made one. It waits up to
/// [`BUSY_TIMEOUT`] for another writer, and a failure changes nothing.
///
/// A deleted file takes its content with it, which a copy rebuilt over a
/// workspace the user deleted relies on. Here the `TRUNCATE` checkpoint does
/// that: it writes every page the empty database has, and cuts the file and
/// its log to them. One a reader blocks stays owed, as for a drop of parts.
pub fn empty_in_place(dir: &Path) -> Result<()> {
    let path = dir.join(DATABASE_FILE);
    if !path.exists() {
        return Ok(());
    }
    let mut empty = rusqlite::Connection::open_in_memory()?;
    crate::sync::scope::register(&empty)?;
    crate::schema::migrate(&mut empty, |_| Ok(()))?;
    owe_checkpoint(&empty)?;
    let mut copy = rusqlite::Connection::open(&path)?;
    copy.busy_timeout(BUSY_TIMEOUT)?;
    copy.pragma_update(None, "journal_mode", "WAL")?;
    let restored = rusqlite::backup::Backup::new(&empty, &mut copy)?.step(-1)?;
    if restored != rusqlite::backup::StepResult::Done {
        return Err(crate::Error::new(
            crate::ErrorCode::DatabaseBusy,
            "another process is writing it",
        ));
    }
    settle_checkpoint(&copy);
    Ok(())
}

fn clear_owed(conn: &rusqlite::Connection) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM sync_state WHERE key = ?1", [CHECKPOINT_OWED])
}

/// Runs the checkpoint a drop of parts still owes in the database `conn`
/// opened, without waiting for a reader. Called when a store opens; it is
/// best-effort, and does nothing when none is owed.
pub(crate) fn finish_owed_checkpoint(conn: &rusqlite::Connection) {
    let owed = conn
        .query_row(
            "SELECT 1 FROM sync_state WHERE key = ?1",
            [CHECKPOINT_OWED],
            |_| Ok(()),
        )
        .optional()
        .ok()
        .flatten()
        .is_some();
    if owed && checkpoint(conn, std::time::Duration::ZERO).unwrap_or(false) {
        let _ = clear_owed(conn);
    }
}

/// Runs `f` in one write transaction of `store` with `PRAGMA secure_delete`.
fn secure<T>(store: &mut Store, f: impl FnOnce(&rusqlite::Connection) -> Result<T>) -> Result<T> {
    store
        .connection()
        .pragma_update(None, "secure_delete", true)?;
    let result = store.write_unscoped(f);
    store
        .connection()
        .pragma_update(None, "secure_delete", false)?;
    result
}

/// Blanks the `was` name of every copy source in this machine's outbox that
/// names the deleted workspace `gid`, keeping the global ID for sync-service
/// phase 4 (FR-010, FR-011). Copies already sent keep the name on the
/// service, which reads no body. A workspace made new has a word for its
/// source, `baseline` or `empty`, and names no copy source.
fn blank_copy_sources(tx: &rusqlite::Connection, gid: &str) -> Result<()> {
    let rows: Vec<(i64, String)> = tx
        .prepare("SELECT id, envelope FROM sync_outbox WHERE kind = 'workspace.create'")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, text) in rows {
        let mut envelope: serde_json::Value = serde_json::from_str(&text)?;
        let Some(source) = envelope
            .pointer_mut("/body/source/copy_from")
            .and_then(serde_json::Value::as_object_mut)
        else {
            continue;
        };
        let names_it = source.get("gid").and_then(serde_json::Value::as_str) == Some(gid);
        if names_it && source.get("was").and_then(serde_json::Value::as_str) != Some("") {
            source.insert("was".to_owned(), serde_json::Value::String(String::new()));
            tx.execute(
                "UPDATE sync_outbox SET envelope = ?2 WHERE id = ?1",
                rusqlite::params![id, envelope.to_string()],
            )?;
        }
    }
    Ok(())
}

/// Where the read-only copy of the machine `machine` lives in the data
/// folder `data`, as the CLI keeps it.
pub fn copy_dir(data: &Path, machine: &str) -> std::path::PathBuf {
    data.join("sync").join("machines").join(machine)
}
