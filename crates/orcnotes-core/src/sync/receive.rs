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
use crate::store::Store;
use crate::sync::operation::{Envelope, Operation};
use rusqlite::OptionalExtension;
use std::path::Path;

/// What applying a delete did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// The workspace's name, when the copy held it and no longer does.
    pub removed: Option<String>,
    /// How many unfinished parts it dropped.
    pub dropped_parts: usize,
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
    copy.connection()
        .pragma_update(None, "secure_delete", true)?;
    let result = copy.write_unscoped(|tx| {
        let mut dropped_parts = 0;
        for of in &args.parted {
            dropped_parts += tx.execute(
                "DELETE FROM sync_state WHERE key LIKE 'part:' || ?1 || ':%'",
                [of],
            )?;
        }
        if !last {
            return Ok((None, dropped_parts));
        }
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
            crate::sync::delete::strip_local_names(tx, &names)?;
            remove(tx, *id)?;
        }
        Ok((target.map(|(_, name)| name), dropped_parts))
    });
    copy.connection()
        .pragma_update(None, "secure_delete", false)?;
    let (removed, dropped_parts) = result?;
    // A received workspace this machine keeps in its own database, as one
    // it linked a checkout to, goes too, and its checkout is recorded so it
    // is told the user deleted it (FR-008).
    let mut repo_root = None;
    if last && removed.is_some() {
        let mut own = Store::open(data)?;
        let linked: Option<(i64, Option<String>)> = own
            .connection()
            .query_row(
                "SELECT id, repo_root FROM workspaces WHERE gid = ?1 AND received_at IS NOT NULL",
                [gid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((id, root)) = linked {
            own.connection()
                .pragma_update(None, "secure_delete", true)?;
            let removing = own.write_unscoped(|tx| remove(tx, id));
            own.connection()
                .pragma_update(None, "secure_delete", false)?;
            removing?;
            repo_root = root;
        }
    }
    if let Some(name) = &removed {
        let checkpointed =
            checkpoint(copy.connection(), crate::store::BUSY_TIMEOUT).unwrap_or(false);
        // A failure to write the record leaves the delete applied: the copy
        // no longer holds the workspace, and a checkout is told it has none.
        let _ = append(
            data,
            Recorded {
                workspace: name.clone(),
                gid: Some(gid.clone()),
                repo_root,
                deleted_at: crate::clock::now(),
                deleted_on: Some(body.writer.name.clone()).filter(|name| !name.is_empty()),
                checkpointed,
            },
        );
    }
    Ok(Applied {
        removed,
        dropped_parts,
    })
}
