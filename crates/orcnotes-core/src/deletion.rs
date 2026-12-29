//! Deleting a workspace (the Cadre track `workspace-delete`, ADR 0023): only
//! a person does it, from the CLI at a terminal or from the app, both through
//! [`delete`].
//!
//! One `BEGIN IMMEDIATE` transaction, with `secure_delete` on, removes the
//! workspace and every row it owns, and sets to NULL the session references
//! that global rows hold, so the machine's global history stays. Orc Notes
//! makes no backup first, and there is no undo. A `TRUNCATE` checkpoint then
//! takes the deleted pages out of the files, and is owed until it succeeds
//! while a reader holds the write-ahead log. The record of deletions,
//! [`RECORD_FILE`] in the data folder, remembers each deleted workspace, so a
//! checkout of it is told the user deleted it ([`explain`]).

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{Error, ErrorCode, Result};
use crate::renamed::advised_span;
use crate::store::Store;

/// The record of deletions, in the data folder. Machine-local; never synced.
pub const RECORD_FILE: &str = "deleted-workspaces.json";

/// The lock every change to the record of deletions holds, so two of them
/// never lose each other's entries.
pub const RECORD_LOCK: &str = "deleted-workspaces.json.lock";

/// One deleted workspace in the record of deletions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recorded {
    pub workspace: String,
    pub gid: Option<String>,
    pub repo_root: Option<String>,
    pub deleted_at: String,
    /// The machine that deleted it, when this machine was connected to a
    /// sync service; null for a machine that never was.
    pub deleted_on: Option<String>,
    /// Whether a `TRUNCATE` checkpoint has taken its deleted pages out of the
    /// files since: this machine's database's, and the copy's too when
    /// `copy` names one.
    pub checkpointed: bool,
    /// The machine whose read-only copy held the workspace, when another
    /// machine deleted it: its copy's database owes the checkpoint too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
}

/// What deleting a workspace removes, shown before the person confirms
/// (workspace-delete FR-003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub workspace: String,
    pub repo_root: Option<String>,
    /// Every session, open, closed, or deleted.
    pub sessions: i64,
    /// The open sessions' names.
    pub open_sessions: Vec<String>,
    /// Every live entry.
    pub entries: i64,
    /// Live entries in a status outside the done group.
    pub unfinished_entries: i64,
    pub fog_items: i64,
    pub log_lines: i64,
    /// Workspace instructions not removed.
    pub workspace_instructions: i64,
}

/// What a delete did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Deleted {
    pub workspace: String,
    pub repo_root: Option<String>,
    /// Whether the record of deletions was written; if not, a checkout of it
    /// gets `WORKSPACE_NOT_INITIALISED` rather than `WORKSPACE_DELETED`.
    pub record_written: bool,
    /// Why the record of deletions wasn't written, when it wasn't.
    pub record_failure: Option<RecordFailure>,
    /// Whether the checkpoint took the deleted pages out of the files; if
    /// not, a later command finishes it.
    pub checkpointed: bool,
    /// The error the checkpoint failed with, when it failed for a reason
    /// other than a reader holding the log.
    pub checkpoint_failure: Option<String>,
    /// Whether the workspace was shared but this machine writes to no sync
    /// service now, as one that left: the service it shared it with, and
    /// the machines still on it, keep it (FR-014).
    pub left_service: bool,
}

/// Why the record of deletions wasn't written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecordFailure {
    /// The record exists but can't be read, so it was left as it is, and
    /// none of the deletions it holds is reported any more.
    Unreadable { path: String, reason: String },
    /// The record couldn't be written.
    Unwritable { path: String, reason: String },
}

/// The workspace to delete, as the checks need it.
struct Target {
    id: i64,
    name: String,
    repo_root: Option<String>,
    gid: Option<String>,
    received: bool,
}

/// What deleting the workspace `name` would remove, refusing a workspace it
/// would refuse to delete.
pub fn preview(conn: &Connection, name: &str) -> Result<Preview> {
    let target = target(conn, name)?;
    ensure_deletable(conn, &target)?;
    let count =
        |sql: &str| -> Result<i64> { Ok(conn.query_row(sql, [target.id], |row| row.get(0))?) };
    let mut open = conn.prepare(
        "SELECT name FROM sessions
          WHERE workspace_id = ?1 AND closed_at IS NULL AND deleted_at IS NULL
          ORDER BY name",
    )?;
    let open_sessions = open
        .query_map([target.id], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Preview {
        sessions: count("SELECT COUNT(*) FROM sessions WHERE workspace_id = ?1")?,
        open_sessions,
        entries: count(
            "SELECT COUNT(*) FROM entries WHERE workspace_id = ?1 AND deleted_at IS NULL",
        )?,
        unfinished_entries: count(
            "SELECT COUNT(*) FROM entries e JOIN statuses st ON st.id = e.status_id
              WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL AND st.status_group != 'done'",
        )?,
        fog_items: count("SELECT COUNT(*) FROM fog_items WHERE workspace_id = ?1")?,
        log_lines: count(
            "SELECT COUNT(*) FROM log_lines
              WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
        )?,
        workspace_instructions: count(
            "SELECT COUNT(*) FROM instructions WHERE workspace_id = ?1 AND removed_at IS NULL",
        )?,
        workspace: target.name,
        repo_root: target.repo_root,
    })
}

/// [`preview`], also refusing what deleting a shared workspace would refuse
/// on this machine, with the sync settings in `files`: a machine the service
/// removed (`SYNC_MACHINE_REMOVED`), a workspace first shared under an
/// earlier identity (`WORKSPACE_ON_OTHER_MACHINE`), and a copy source
/// (`WORKSPACE_COPY_SOURCE`), so a person learns it before typing the name
/// (workspace-delete FR-017). It only reads.
pub fn preview_checked(
    conn: &Connection,
    files: &crate::sync::settings::Files,
    name: &str,
) -> Result<Preview> {
    let preview = preview(conn, name)?;
    let target = target(conn, name)?;
    if let Some(gid) = &target.gid
        && crate::sync::delete::shared(conn, gid)?
    {
        crate::sync::delete::ensure_deletable(conn, files, &target.name, gid)?;
    }
    Ok(preview)
}

/// Where a shared workspace is shared, as the confirmation shows it
/// (FR-003, FR-019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedWith {
    /// The service this machine writes to, connected or paused, or `None`
    /// when it left the one it shared the workspace with, which keeps it.
    pub service: Option<String>,
    /// The other machines on that service, by name.
    pub machines: Vec<String>,
}

/// Where the workspace `name` is shared, with the sync settings in `files`,
/// or `None` when it was never shared.
pub fn shared_with(
    conn: &Connection,
    files: &crate::sync::settings::Files,
    name: &str,
) -> Result<Option<SharedWith>> {
    let target = target(conn, name)?;
    let Some(gid) = target.gid else {
        return Ok(None);
    };
    if !crate::sync::delete::shared(conn, &gid)? {
        return Ok(None);
    }
    let settings = files.read()?;
    let on = settings.connection.as_ref().or(settings
        .last_disconnect
        .as_ref()
        .and_then(|disconnect| disconnect.paused.as_ref()));
    Ok(Some(SharedWith {
        service: on.map(|connection| connection.service.url.clone()),
        machines: on
            .map(|connection| {
                connection
                    .machines
                    .iter()
                    .filter(|machine| machine.id != connection.machine.id)
                    .map(|machine| machine.name.clone())
                    .collect()
            })
            .unwrap_or_default(),
    }))
}

/// Deletes the workspace `name` and everything it owns, with no backup, then
/// records it in the record of deletions. The caller has made sure a person
/// confirmed it.
pub fn delete(store: &mut Store, name: &str) -> Result<Deleted> {
    let dir = store.data_dir();
    let deleted_on = machine_name(&dir);
    store
        .connection()
        .pragma_update(None, "secure_delete", true)?;
    let files = crate::sync::settings::Files::in_dir(&dir);
    let removed = store.write(|tx| {
        // A machine connected before identities were recorded records its
        // current one in this write (FR-015).
        crate::sync::identity::record_current(tx, &files)?;
        let target = target(tx, name)?;
        ensure_deletable(tx, &target)?;
        let shared = match &target.gid {
            Some(gid) => crate::sync::delete::shared(tx, gid)?,
            None => false,
        };
        let names = crate::sync::delete::session_names(tx, target.id)?;
        let Some(gid) = target.gid.clone().filter(|_| shared) else {
            crate::sync::delete::strip_local_names(tx, None, &names)?;
            remove(tx, target.id)?;
            return Ok((target, false));
        };
        // A shared workspace is deleted everywhere (FR-009, FR-010).
        crate::sync::delete::ensure_deletable(tx, &files, &target.name, &gid)?;
        let sessions = crate::sync::delete::session_gids(tx, target.id)?;
        let before = crate::sync::delete::all_gids(tx)?;
        crate::sync::delete::strip_local_names(tx, None, &names)?;
        remove(tx, target.id)?;
        let after = crate::sync::delete::all_gids(tx)?;
        let owned = before.difference(&after).cloned().collect();
        let recorded = crate::sync::delete::erase(tx, &gid, &sessions, &names, &owned)?;
        Ok((target, !recorded))
    });
    store
        .connection()
        .pragma_update(None, "secure_delete", false)?;
    let (target, left_service) = removed?;
    // The delete has committed: a checkpoint that fails only stays owed.
    let (checkpointed, checkpoint_failure) =
        match checkpoint(store.connection(), crate::store::BUSY_TIMEOUT) {
            Ok(done) => (done, None),
            Err(error) => (false, Some(error.message)),
        };
    let recorded = Recorded {
        workspace: target.name.clone(),
        gid: target.gid,
        repo_root: target.repo_root.clone(),
        deleted_at: crate::clock::now(),
        deleted_on,
        checkpointed,
        copy: None,
    };
    let record_failure = append(&dir, recorded).err();
    Ok(Deleted {
        workspace: target.name,
        repo_root: target.repo_root,
        record_written: record_failure.is_none(),
        record_failure,
        checkpointed,
        checkpoint_failure,
        left_service,
    })
}

/// The record of deletions in `dir`, oldest first; empty when there is none.
pub fn record(dir: &Path) -> Result<Vec<Recorded>> {
    read_record(dir).map_err(|reason| {
        Error::new(
            ErrorCode::Io,
            format!(
                "couldn't read {}: {reason}",
                dir.join(RECORD_FILE).display()
            ),
        )
    })
}

/// The record of deletions in `dir`, or why it can't be read.
fn read_record(dir: &Path) -> std::result::Result<Vec<Recorded>, String> {
    let text = match std::fs::read_to_string(dir.join(RECORD_FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// Turns a refusal that a repository or name has no workspace into
/// `WORKSPACE_DELETED` when the record of deletions next to `conn`'s
/// database names a deleted workspace for it (workspace-delete FR-008).
/// Any other error, or no record, comes back as it was.
pub(crate) fn explain(conn: &Connection, error: Error, by: Lookup<'_>) -> Error {
    if !matches!(
        error.code,
        ErrorCode::WorkspaceNotInitialised | ErrorCode::WorkspaceNotFound
    ) {
        return error;
    }
    let Some(dir) = data_dir_of(conn) else {
        return error;
    };
    // Another machine's read-only copy, in `sync/machines/<machine>/` of the
    // data folder, holds no record: the data folder's does, naming the copy
    // a delete was applied to (FR-011, FR-020).
    let (dir, copy) = match copy_of(&dir) {
        Some((data, machine)) => (data, Some(machine)),
        None => (dir, None),
    };
    let Ok(record) = record(&dir) else {
        return error;
    };
    let found = record.iter().rev().find(|deleted| {
        let named = match by {
            Lookup::Repository(root) => deleted.repo_root.as_deref() == Some(root),
            Lookup::Name(name) => deleted.workspace == name,
        };
        named && (copy.is_none() || deleted.copy == copy)
    });
    let Some(deleted) = found else {
        return error;
    };
    let date = deleted.deleted_at.get(..10).unwrap_or(&deleted.deleted_at);
    // Outside its repository only its name makes it anew.
    let init = match by {
        Lookup::Repository(_) => "`orcnotes init`".to_owned(),
        Lookup::Name(name) => advised_span("orcnotes init --workspace {}", &[&name]),
    };
    let place = deleted
        .repo_root
        .as_deref()
        .map(|root| format!(" for {root}"))
        .unwrap_or_default();
    Error::new(
        ErrorCode::WorkspaceDeleted,
        format!(
            "The user deleted the workspace '{}'{place} on {date}. Don't recreate it on your own: ask the user whether to start a new one, then run {init} if they agree.",
            deleted.workspace
        ),
    )
    .with_details(json!({
        "workspace": deleted.workspace,
        "repo_root": deleted.repo_root,
        "deleted_at": deleted.deleted_at,
        "deleted_on": deleted.deleted_on,
    }))
}

/// What a lookup that found no workspace was looking for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Lookup<'a> {
    Repository(&'a str),
    Name(&'a str),
}

/// Runs the checkpoint a delete still owes, without waiting for a reader,
/// and marks the record's entries once it succeeds (workspace-delete FR-005).
/// Called when the read-write store opens. It is best-effort: it does
/// nothing when no delete owes one, and a record it can't read, lock, or
/// write leaves every command working, the checkpoint still owed.
pub(crate) fn finish_owed_checkpoints(conn: &Connection, dir: &Path) {
    if !dir.join(RECORD_FILE).exists() {
        return;
    }
    let _ = locked(dir, || {
        let mut entries = record(dir)?;
        if entries.iter().all(|entry| entry.checkpointed) {
            return Ok(());
        }
        if !checkpoint(conn, std::time::Duration::ZERO).unwrap_or(false) {
            return Ok(());
        }
        for entry in entries.iter_mut().filter(|entry| !entry.checkpointed) {
            entry.checkpointed = match &entry.copy {
                None => true,
                Some(machine) => copy_checkpointed(dir, machine),
            };
        }
        write(dir, &entries)
    });
}

/// Runs the checkpoint the read-only copy of `machine` in the data folder
/// `dir` owes, without waiting for a reader; whether it took.
fn copy_checkpointed(dir: &Path, machine: &str) -> bool {
    let path = crate::sync::receive::copy_dir(dir, machine).join(crate::store::DATABASE_FILE);
    if !path.exists() {
        return true;
    }
    Connection::open(&path)
        .ok()
        .and_then(|conn| checkpoint(&conn, std::time::Duration::ZERO).ok())
        .unwrap_or(false)
}

fn target(conn: &Connection, name: &str) -> Result<Target> {
    conn.query_row(
        "SELECT id, name, repo_root, gid, received_at IS NOT NULL FROM workspaces WHERE name = ?1",
        [name],
        |row| {
            Ok(Target {
                id: row.get(0)?,
                name: row.get(1)?,
                repo_root: row.get(2)?,
                gid: row.get(3)?,
                received: row.get(4)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| {
        Error::new(
            ErrorCode::WorkspaceNotFound,
            format!("no workspace is named '{name}'; run `orcnotes workspace list` to see them"),
        )
        // As in `workspace::find_by_name`, for the CLI to look in the
        // copies of other machines (agent-paper-cuts FR-022).
        .with_details(serde_json::json!({"workspace": name}))
    })
}

/// Refuses another machine's workspace (FR-013).
fn ensure_deletable(conn: &Connection, target: &Target) -> Result<()> {
    if target.received {
        let machine: Option<String> = conn
            .query_row(
                "SELECT m.name FROM sessions s JOIN machines m ON m.id = s.machine_id
                  WHERE s.workspace_id = ?1 ORDER BY s.id LIMIT 1",
                [target.id],
                |row| row.get(0),
            )
            .optional()?;
        let named = machine.as_deref().unwrap_or("another machine");
        return Err(Error::new(
            ErrorCode::WorkspaceOnOtherMachine,
            format!(
                "The workspace '{}' belongs to {named}; delete it there, and it goes from every machine.",
                target.name
            ),
        )
        .with_details(json!({"workspace": target.name, "machine": machine})));
    }
    Ok(())
}

/// Sets to NULL the session references that global rows hold to the sessions
/// of the workspace with id ?1, so those rows keep their history without the
/// session once its rows go.
const FORGET_SESSIONS: &[&str] = &[
    "UPDATE instruction_events SET session_id = NULL
      WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)
        AND instruction_id IN (SELECT id FROM instructions WHERE workspace_id IS NULL)",
    "UPDATE instructions SET removed_session_id = NULL
      WHERE workspace_id IS NULL
        AND removed_session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    "UPDATE friction_policies SET session_id = NULL
      WHERE scope = 'global' AND session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    "UPDATE friction_policy_events SET session_id = NULL
      WHERE scope = 'global' AND session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
];

/// Moves the log marks of the other workspaces that name a log line of the
/// workspace with id ?1. A mark is the last line of any workspace when it was
/// made, and only tells which of its own workspace's lines came later, so the
/// last of those before it tells the same.
const MOVE_LOG_MARKS: &[&str] = &[
    "UPDATE entries SET next_step_log_mark = (
         SELECT l.id FROM log_lines l JOIN sessions s ON s.id = l.session_id
          WHERE l.id < next_step_log_mark AND s.workspace_id = entries.workspace_id
          ORDER BY l.id DESC LIMIT 1)
      WHERE workspace_id <> ?1
        AND next_step_log_mark IN (SELECT l.id FROM log_lines l
             JOIN sessions s ON s.id = l.session_id WHERE s.workspace_id = ?1)",
    "UPDATE checkpoints SET opened_log_mark = (
         SELECT l.id FROM log_lines l JOIN sessions s ON s.id = l.session_id
          WHERE l.id < opened_log_mark AND s.workspace_id = (
                SELECT workspace_id FROM sessions WHERE id = checkpoints.session_id)
          ORDER BY l.id DESC LIMIT 1)
      WHERE session_id NOT IN (SELECT id FROM sessions WHERE workspace_id = ?1)
        AND opened_log_mark IN (SELECT l.id FROM log_lines l
             JOIN sessions s ON s.id = l.session_id WHERE s.workspace_id = ?1)",
];

/// Removes the workspace with id ?1 and every row it owns, after
/// [`let_go_of`], in an order that keeps every foreign key. Every table
/// is placed in the map of the test `tests/workspace_delete.rs`, which fails
/// on a table this misses.
const REMOVE: &[&str] = &[
    // Checkpoints and retros, which name entries, fog, log lines, and versions.
    "DELETE FROM checkpoint_items WHERE checkpoint_id IN (SELECT id FROM checkpoints
        WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1))",
    "DELETE FROM checkpoints WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    "DELETE FROM retro_links WHERE retro_id IN (SELECT id FROM retros
        WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1))",
    "DELETE FROM retros WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    // What hangs off entries and log lines.
    "DELETE FROM log_line_entries
      WHERE entry_id IN (SELECT id FROM entries WHERE workspace_id = ?1)
         OR log_line_id IN (SELECT id FROM log_lines
              WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1))",
    "DELETE FROM log_line_follow_ups
      WHERE entry_id IN (SELECT id FROM entries WHERE workspace_id = ?1)
         OR log_line_id IN (SELECT id FROM log_lines
              WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1))",
    "DELETE FROM links
      WHERE entry_id IN (SELECT id FROM entries WHERE workspace_id = ?1)
         OR target_id IN (SELECT id FROM entries WHERE workspace_id = ?1)",
    "DELETE FROM entry_checklist_items WHERE entry_id IN (SELECT id FROM entries WHERE workspace_id = ?1)",
    // Friction.
    "DELETE FROM friction_settlements WHERE key_id IN (SELECT id FROM friction_keys WHERE workspace_id = ?1)",
    "DELETE FROM friction_occurrences WHERE key_id IN (SELECT id FROM friction_keys WHERE workspace_id = ?1)",
    "DELETE FROM friction_keys WHERE workspace_id = ?1",
    "DELETE FROM friction_policy_events WHERE scope = 'workspace' AND workspace_id = ?1",
    "DELETE FROM friction_policies WHERE scope = 'workspace' AND workspace_id = ?1",
    // Fog and versions.
    "DELETE FROM fog_events WHERE fog_id IN (SELECT id FROM fog_items WHERE workspace_id = ?1)",
    "DELETE FROM fog_items WHERE workspace_id = ?1",
    "DELETE FROM entry_versions WHERE entry_id IN (SELECT id FROM entries WHERE workspace_id = ?1)",
    // Instructions.
    "DELETE FROM instruction_acks
      WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)
         OR instruction_id IN (SELECT id FROM instructions WHERE workspace_id = ?1)",
    "DELETE FROM pending_instructions
      WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)
         OR instruction_id IN (SELECT id FROM instructions WHERE workspace_id = ?1)",
    "DELETE FROM instruction_events WHERE instruction_id IN (SELECT id FROM instructions WHERE workspace_id = ?1)",
    "DELETE FROM instruction_renumbers
      WHERE workspace_id = ?1
         OR instruction_id IN (SELECT id FROM instructions WHERE workspace_id = ?1)",
    "DELETE FROM instructions WHERE workspace_id = ?1",
    // The workspace's history, sessions' records, and entries.
    "DELETE FROM workspace_setting_events WHERE workspace_id = ?1",
    // Its former names, which name its sessions (revision 16).
    "DELETE FROM workspace_renames WHERE workspace_id = ?1",
    "DELETE FROM workflow_changes WHERE workspace_id = ?1",
    "DELETE FROM session_events WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    "DELETE FROM session_check_prints WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    "DELETE FROM entries WHERE workspace_id = ?1",
    "DELETE FROM log_lines WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    "DELETE FROM transitions WHERE workflow_id IN (SELECT id FROM workflows WHERE workspace_id = ?1)",
    "DELETE FROM statuses WHERE workflow_id IN (SELECT id FROM workflows WHERE workspace_id = ?1)",
    "DELETE FROM workflows WHERE workspace_id = ?1",
    // What this machine keeps of its sessions' holds, of why each was kept
    // (prune-old-work FR-008, FR-009, FR-011), and of their refused writes
    // (agent-paper-cuts FR-013), by their global IDs.
    "DELETE FROM sync_state WHERE key IN (
        SELECT prefix || gid FROM sessions,
               (SELECT 'context_left_out:' AS prefix UNION ALL SELECT 'finished_hold:'
                UNION ALL SELECT 'finished_kept:' UNION ALL SELECT 'session_kept:'
                UNION ALL SELECT 'refused_write:')
         WHERE workspace_id = ?1)",
    "DELETE FROM sessions WHERE workspace_id = ?1",
    // SQLite may give a later workspace this one's id.
    "DELETE FROM refusals WHERE workspace_id = ?1",
    // Where it lives here, where this machine last said it lives, and where
    // its sending machine said it lives, by its global ID (revision 16),
    // which workspaces it's linked to (sync-service FR-054), and
    // what this machine kept of it as it left sync, which holds its text
    // (issue #285).
    "DELETE FROM sync_state WHERE key IN (
        SELECT prefix || gid FROM workspaces,
               (SELECT 'folder:' AS prefix UNION ALL SELECT 'located:' UNION ALL SELECT 'location:'
                UNION ALL SELECT 'linked_cursor:' UNION ALL SELECT 'left:'
                UNION ALL SELECT 'group:' UNION ALL SELECT 'grouped:'
                UNION ALL SELECT 'merged-told:')
         WHERE id = ?1 AND gid IS NOT NULL)",
    // Where on each service its link here took it up (round 14 of #268's
    // review, H-A).
    "DELETE FROM sync_state WHERE substr(key, 1, 13) = 'linked_floor:'
        AND substr(key, 14, length((SELECT gid FROM workspaces WHERE id = ?1)) + 1)
            = (SELECT gid FROM workspaces WHERE id = ?1) || ':'",
    "DELETE FROM workspaces WHERE id = ?1",
];

/// Runs [`FORGET_SESSIONS`] and [`MOVE_LOG_MARKS`], before a delete or sync
/// removes the workspace.
pub(crate) fn let_go_of(tx: &Connection, workspace: i64) -> Result<()> {
    for sql in FORGET_SESSIONS.iter().chain(MOVE_LOG_MARKS) {
        tx.execute(sql, [workspace])?;
    }
    Ok(())
}

pub(crate) fn remove(tx: &Connection, workspace: i64) -> Result<()> {
    let_go_of(tx, workspace)?;
    for sql in REMOVE {
        tx.execute(sql, [workspace])?;
    }
    Ok(())
}

/// Runs a `TRUNCATE` checkpoint, waiting up to `wait` for readers and for
/// another connection's checkpoint; whether it completed. A database that
/// isn't in WAL mode has nothing to truncate.
pub(crate) fn checkpoint(conn: &Connection, wait: std::time::Duration) -> Result<bool> {
    let until = std::time::Instant::now() + wait;
    loop {
        let left = until.saturating_duration_since(std::time::Instant::now());
        conn.busy_timeout(left)?;
        let busy: rusqlite::Result<i64> =
            conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0));
        conn.busy_timeout(crate::store::BUSY_TIMEOUT)?;
        match busy {
            Ok(0) => return Ok(true),
            Ok(_) => {}
            Err(rusqlite::Error::SqliteFailure(failure, _))
                if failure.code == rusqlite::ErrorCode::DatabaseBusy => {}
            Err(error) => return Err(error.into()),
        }
        // SQLite refuses at once while another checkpoint runs, whatever the
        // busy timeout.
        if std::time::Instant::now() >= until {
            return Ok(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// This machine's name on its sync service, if it was ever connected.
fn machine_name(dir: &Path) -> Option<String> {
    let files = crate::sync::settings::Files::in_dir(dir);
    files.read().ok().and_then(|settings| {
        settings
            .connection
            .map(|connection| connection.machine.name)
    })
}

/// Adds `entry` to the record of deletions in `dir`. A record that can't
/// be read is left as it is.
pub(crate) fn append(dir: &Path, entry: Recorded) -> std::result::Result<(), RecordFailure> {
    let path = dir.join(RECORD_FILE).display().to_string();
    let unwritable = |error: Error| RecordFailure::Unwritable {
        path: path.clone(),
        reason: error.message,
    };
    locked(dir, || {
        let mut entries = match read_record(dir) {
            Ok(entries) => entries,
            Err(reason) => {
                return Ok(Err(RecordFailure::Unreadable {
                    path: path.clone(),
                    reason,
                }));
            }
        };
        entries.push(entry);
        Ok(write(dir, &entries).map_err(unwritable))
    })
    .map_err(unwritable)?
}

/// Runs `f` holding an exclusive lock on [`RECORD_LOCK`] in `dir`, released
/// when `f` returns.
#[cfg(unix)]
fn locked<T>(dir: &Path, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let path = dir.join(RECORD_LOCK);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)?;
    let _lock = nix::fcntl::Flock::lock(file, nix::fcntl::FlockArg::LockExclusive).map_err(
        |(_, errno)| {
            Error::new(
                ErrorCode::Io,
                format!("couldn't lock {}: {errno}", path.display()),
            )
        },
    )?;
    f()
}

#[cfg(not(unix))]
fn locked<T>(dir: &Path, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let path = dir.join(RECORD_LOCK);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)?;
    file.lock().map_err(|error| {
        Error::new(
            ErrorCode::Io,
            format!("couldn't lock {}: {error}", path.display()),
        )
    })?;
    let done = f();
    // Closing the file would release it too, but Windows doesn't say when.
    let _ = file.unlock();
    done
}

fn write(dir: &Path, entries: &[Recorded]) -> Result<()> {
    let path = dir.join(RECORD_FILE);
    let mut text = serde_json::to_string_pretty(entries).expect("records serialize");
    text.push('\n');
    crate::whole_file::replace(&path, text.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// The data folder and machine of a read-only copy's folder,
/// `<data>/sync/machines/<machine>`, or none for any other folder: a copy
/// keeps no record of its own, so its deletes are read from the record in
/// that data folder, under its machine.
fn copy_of(dir: &Path) -> Option<(PathBuf, String)> {
    let machine = dir.file_name()?.to_str()?.to_owned();
    let machines = dir.parent()?;
    let sync = machines.parent()?;
    if machines.file_name()? != "machines" || sync.file_name()? != "sync" {
        return None;
    }
    Some((sync.parent()?.to_path_buf(), machine))
}

/// The data folder holding `conn`'s database, if it is a file.
fn data_dir_of(conn: &Connection) -> Option<PathBuf> {
    let path = conn.path().filter(|path| !path.is_empty())?;
    Path::new(path).parent().map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    static WAITS: AtomicBool = AtomicBool::new(false);

    /// SQLite runs one checkpoint of a database at a time, and refuses a
    /// second at once, whatever its busy timeout. Here the first waits for a
    /// reader.
    #[test]
    fn given_another_connections_checkpoint_when_one_runs_then_it_completes_after_that_one() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Connection::open(dir.path().join("notes.db")).unwrap();
        let (conn, reader, mut other) = (open(), open(), open());
        conn.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE lines (text)")
            .unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM lines")
            .unwrap();
        conn.execute_batch("INSERT INTO lines VALUES ('one')")
            .unwrap();
        let first = std::thread::spawn(move || {
            let waits = |_| {
                WAITS.store(true, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(1));
                true
            };
            other.busy_handler(Some(waits)).unwrap();
            other
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
                .unwrap();
        });
        while !WAITS.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(reader);
        });

        let completed = checkpoint(&conn, Duration::from_secs(5)).unwrap();

        first.join().unwrap();
        ends.join().unwrap();
        assert!(completed);
    }
}
