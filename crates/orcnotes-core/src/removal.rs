//! Removing deleted work for good (prune-old-work FR-013, FR-017): once an
//! entry or a session has been deleted for [`AFTER_DAYS`] days, everything it
//! says goes and only its row stays, since other rows name it. Until then a
//! restore brings it back whole.
//!
//! A **removed entry** keeps its ID, session, workflow, status, and deletion
//! time, and one version, emptied, whose changed field is `removed`: that
//! version is what marks it. A **removed session** keeps its row under the
//! name [`TITLE`] and its last `deleted` event, emptied, whose details mark
//! it, so its name is free.
//!
//! **Old log lines and settled checkpoints** go from an open session too,
//! [`LOG_AFTER_DAYS`] days on and never past its last retro (FR-014). They
//! leave nothing behind; [`OLD_WORK`] says which stay.
//!
//! Only the machine whose work it is judges it, from its own rows, and the
//! caller sends the result to the others as a full copy.

use crate::clock;
use crate::drift;
use crate::error::Result;
use crate::park::blocker_finished_at;
use crate::space;
use crate::store::Store;
use crate::sync::settings::{self, Files};
use crate::sync::{delete, full_copy, outbox};
use crate::version::{self, entry_id};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;

/// How many days a deleted entry or session stays restorable.
pub const AFTER_DAYS: i64 = 14;

/// How many days a log line, or a settled checkpoint, of an open session
/// stays, and longer until a retro of the session follows it.
pub const LOG_AFTER_DAYS: i64 = 30;

/// The title of every removed entry, and the name of every removed session.
pub const TITLE: &str = "(removed)";

/// Whether the entry `e` has been removed for good.
macro_rules! entry_removed {
    () => {
        "EXISTS (SELECT 1 FROM entry_versions rv
                  WHERE rv.entry_id = e.id AND rv.changed = '[\"removed\"]')"
    };
}
pub(crate) use entry_removed;

/// Whether the session `s` has been removed for good.
macro_rules! session_removed {
    () => {
        "EXISTS (SELECT 1 FROM session_events re
                  WHERE re.session_id = s.id AND re.kind = 'deleted'
                    AND re.details = '{\"removed\":true}')"
    };
}
pub(crate) use session_removed;

/// What a removal removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    pub entries: i64,
    pub sessions: i64,
    /// The rows of the workspaces it changed.
    pub workspaces: BTreeSet<i64>,
}

/// The deleted sessions of this machine's own that are due by `?1`.
const DUE_SESSIONS: &str = concat!(
    "SELECT s.id, s.workspace_id FROM sessions s JOIN workspaces w ON w.id = s.workspace_id
      WHERE w.received_at IS NULL AND s.deleted_at <= ?1 AND NOT ",
    session_removed!()
);

/// The deleted entries of this machine's own that are due by `?1`.
const DUE_ENTRIES: &str = concat!(
    "SELECT e.id, e.workspace_id FROM entries e JOIN workspaces w ON w.id = e.workspace_id
      WHERE w.received_at IS NULL AND e.deleted_at <= ?1 AND NOT ",
    entry_removed!()
);

/// The old log lines and settled checkpoints that are due (FR-014), as the
/// start of a query, with the latest time that is old enough as its `?2`, and
/// as its `?1` the one for deleted work:
///
/// - `going`: the entries the same removal takes for good. What stays for an
///   unfinished entry doesn't stay for one of these, or it would be due at
///   once after the removal;
/// - `old_limits`: each open session of this machine's own that has a retro
///   and a checkpoint, with the latest time that goes, and its latest
///   checkpoint, which stays, and that one's log mark;
/// - `old_checkpoints`: the settled ones that go once they have no item left;
/// - `old_items`: what goes of them. An item about an entry that is
///   unfinished stays, since it keeps a later checkpoint from asking the same
///   again. So does one about an entry deleted unfinished, until that's
///   removed for good, for a restore brings the entry back;
/// - `old_lines`: the lines that a checkpoint covered, except one that an
///   item that stays names, and one that counts toward the drift of such an
///   entry. The next checkpoint still asks what a line that none covered
///   promised.
static OLD_WORK: LazyLock<String> = LazyLock::new(|| {
    let unfinished = concat!(
        "JOIN statuses st ON st.id = e.status_id AND st.status_group != 'done'
          WHERE e.id NOT IN (SELECT id FROM going) AND NOT ",
        entry_removed!()
    );
    format!(
        "WITH going AS MATERIALIZED (
             SELECT id FROM ({DUE_ENTRIES})
             UNION SELECT e.id FROM entries e
                    WHERE e.session_id IN (SELECT id FROM ({DUE_SESSIONS}))),
         old_limits AS MATERIALIZED (
             SELECT s.id AS session_id, s.workspace_id, MIN(?2, r.recorded_at) AS upto,
                    c.id AS latest, IFNULL(c.opened_log_mark, 0) AS covered
               FROM sessions s
               JOIN workspaces w ON w.id = s.workspace_id
               JOIN retros r ON r.session_id = s.id
                AND r.number = (SELECT MAX(number) FROM retros WHERE session_id = s.id)
               JOIN checkpoints c ON c.session_id = s.id
                AND c.number = (SELECT MAX(number) FROM checkpoints WHERE session_id = s.id)
              WHERE w.received_at IS NULL AND s.closed_at IS NULL AND s.deleted_at IS NULL),
         old_checkpoints AS MATERIALIZED (
             SELECT c.id, o.workspace_id FROM checkpoints c
               JOIN old_limits o ON o.session_id = c.session_id
              WHERE c.settled_at <= o.upto AND c.id != o.latest),
         old_items AS MATERIALIZED (
             SELECT i.id, c.workspace_id FROM checkpoint_items i
               JOIN old_checkpoints c ON c.id = i.checkpoint_id
              WHERE i.outcome IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM entries e {unfinished} AND e.id = i.entry_id)),
         old_lines AS (
             SELECT l.id, o.workspace_id FROM log_lines l
               JOIN old_limits o ON o.session_id = l.session_id
              WHERE l.written_at <= o.upto AND l.id <= o.covered
                AND l.id NOT IN (SELECT log_line_id FROM checkpoint_items
                     WHERE log_line_id IS NOT NULL AND id NOT IN (SELECT id FROM old_items))
                AND NOT EXISTS (SELECT 1 FROM log_line_entries le
                     JOIN entries e ON e.id = le.entry_id AND e.next_step IS NOT NULL {unfinished}
                      AND le.log_line_id = l.id AND {counted}))",
        counted = drift::COUNTED
    )
});

/// The latest time that is `days` days ago.
fn due_by(days: i64) -> String {
    clock::seconds_ago(days * 86_400)
}

/// The latest time up to which log lines and settled checkpoints may be gone
/// from the session `session`, or, when `None`, from any session of the
/// workspace `workspace`, or `None` when none can be (FR-019). Nothing
/// records that one went, so this is the rule [`OLD_WORK`] removes by, read
/// from what stays: it holds for another machine's copy too, and for a closed
/// session, which lost what was due while it was open.
pub fn log_removed_before(
    conn: &Connection,
    workspace: i64,
    session: Option<i64>,
) -> Result<Option<String>> {
    Ok(conn.query_row(
        "SELECT MAX(upto) FROM (
             SELECT s.created_at,
                    MIN(r.recorded_at,
                        IFNULL(strftime('%Y-%m-%dT%H:%M:%fZ', s.closed_at, ?3), ?4)) AS upto
               FROM sessions s
               JOIN retros r ON r.session_id = s.id
                AND r.number = (SELECT MAX(number) FROM retros WHERE session_id = s.id)
              WHERE s.workspace_id = ?1 AND (?2 IS NULL OR s.id = ?2) AND s.deleted_at IS NULL)
          WHERE created_at <= upto",
        params![
            workspace,
            session,
            format!("-{LOG_AFTER_DAYS} days"),
            due_by(LOG_AFTER_DAYS)
        ],
        |row| row.get(0),
    )?)
}

/// `before`, the time up to which some may be gone ([`log_removed_before`]),
/// for a list that reaches back to it, or `None` for one that doesn't
/// (FR-019). A list does when it leaves nothing out since `from`, a stored
/// time or `""` for the start, that is before then, or when the oldest it
/// shows, from `oldest`, isn't newer: what went could stand in between.
pub fn reached(before: Option<String>, from: Option<&str>, oldest: Option<&str>) -> Option<String> {
    before.filter(|before| {
        from.is_some_and(|from| from < before.as_str())
            || oldest.is_some_and(|oldest| oldest <= before.as_str())
    })
}

/// Whether anything is due.
pub fn is_due(conn: &Connection) -> Result<bool> {
    let deleted = format!("SELECT EXISTS ({DUE_SESSIONS}) OR EXISTS ({DUE_ENTRIES})");
    // A checkpoint can lose its last item with an entry removed for good
    // while its session is closed.
    let old = format!(
        "{} SELECT EXISTS (SELECT 1 FROM old_items) OR EXISTS (SELECT 1 FROM old_lines)
             OR EXISTS (SELECT 1 FROM old_checkpoints c WHERE NOT EXISTS (
                    SELECT 1 FROM checkpoint_items WHERE checkpoint_id = c.id))",
        *OLD_WORK
    );
    Ok(
        conn.query_row(&deleted, [due_by(AFTER_DAYS)], |row| row.get(0))?
            || conn.query_row(&old, [due_by(AFTER_DAYS), due_by(LOG_AFTER_DAYS)], |row| {
                row.get(0)
            })?,
    )
}

/// What the rest of the removal reads: the sessions going, the entries going
/// with whether each is newly removed, the one version each keeps, the fog and
/// log lines going, and the names no session has after them.
const GATHER: &[&str] = &[
    "CREATE TEMP TABLE going_entries AS
       SELECT e.id, e.workspace_id, e.number FROM entries e
        WHERE e.id IN (SELECT id FROM due_entries)
           OR e.session_id IN (SELECT id FROM going_sessions)",
    "CREATE UNIQUE INDEX temp.going_entries_id ON going_entries(id)",
    "CREATE TEMP TABLE kept_versions AS
       SELECT id, entry_id, MAX(version) AS version FROM entry_versions
        WHERE entry_id IN (SELECT id FROM going_entries) GROUP BY entry_id",
    "CREATE UNIQUE INDEX temp.kept_versions_entry ON kept_versions(entry_id)",
    // Fog promoted into an entry holds the title the entry started with.
    "CREATE TEMP TABLE going_fog AS
       SELECT id FROM fog_items
        WHERE session_id IN (SELECT id FROM going_sessions)
           OR (resolution IS NOT NULL
               AND (entry_id IN (SELECT id FROM going_entries)
                    OR promoted_entry_id IN (SELECT id FROM going_entries)))",
    "CREATE UNIQUE INDEX temp.going_fog_id ON going_fog(id)",
    "CREATE TEMP TABLE going_lines AS
       SELECT id FROM log_lines WHERE session_id IN (SELECT id FROM going_sessions)
       UNION SELECT id FROM due_lines",
    "CREATE UNIQUE INDEX temp.going_lines_id ON going_lines(id)",
    // Where a mark on a line that goes moves to, which has to be found
    // without stepping over the lines that go: there can be 100,000 of them,
    // and as many marks.
    "CREATE TEMP TABLE staying_lines AS
       SELECT s.workspace_id, l.id FROM log_lines l JOIN sessions s ON s.id = l.session_id
        WHERE l.id NOT IN (SELECT id FROM going_lines)",
    "CREATE UNIQUE INDEX temp.staying_lines_id ON staying_lines(workspace_id, id)",
    // An entry removed earlier that is linked to one going loses that link,
    // so its snapshot changes too.
    concat!(
        "CREATE TEMP TABLE emptied AS
       SELECT id FROM going_entries
       UNION
       SELECT e.id FROM entries e
        WHERE e.id IN (SELECT target_id FROM links WHERE entry_id IN (SELECT id FROM going_entries)
                       UNION
                       SELECT entry_id FROM links WHERE target_id IN (SELECT id FROM going_entries))
          AND ",
        entry_removed!()
    ),
    "CREATE UNIQUE INDEX temp.emptied_id ON emptied(id)",
    "CREATE TEMP TABLE freed_names AS
       SELECT s.workspace_id, s.name FROM sessions s
        WHERE s.id IN (SELECT id FROM going_sessions)
          AND NOT EXISTS (SELECT 1 FROM sessions o
                           WHERE o.workspace_id = s.workspace_id AND o.name = s.name
                             AND o.id NOT IN (SELECT id FROM going_sessions))",
];

/// The temporary tables, dropped at the end.
const GATHERED: &[&str] = &[
    "due_checkpoints",
    "due_items",
    "due_lines",
    "due_entries",
    "going_sessions",
    "going_entries",
    "kept_versions",
    "going_fog",
    "going_lines",
    "staying_lines",
    "emptied",
    "freed_names",
];

/// Empties and removes, in an order that keeps every foreign key.
/// `tests/removal.rs` searches every table for what goes, and fails on a
/// column of an entry or its versions that has no place there.
const REMOVE: &[&str] = &[
    // Checkpoint items about what goes. A pending one stays, for its
    // checkpoint still asks for it.
    "DELETE FROM checkpoint_items
      WHERE checkpoint_id IN (SELECT id FROM checkpoints
                               WHERE session_id IN (SELECT id FROM going_sessions))
         OR id IN (SELECT id FROM due_items)
         OR (entry_id IN (SELECT id FROM going_entries) AND outcome IS NOT NULL)
         OR fog_id IN (SELECT id FROM going_fog)
         OR log_line_id IN (SELECT id FROM going_lines)",
    "UPDATE checkpoint_items SET settled_version_id = (
         SELECT k.id FROM entry_versions v JOIN kept_versions k ON k.entry_id = v.entry_id
          WHERE v.id = settled_version_id)
      WHERE settled_version_id IN (SELECT id FROM entry_versions
             WHERE entry_id IN (SELECT id FROM going_entries))",
    "UPDATE checkpoint_items SET settled_fog_event_id = NULL
      WHERE settled_fog_event_id IN (SELECT id FROM fog_events
             WHERE fog_id IN (SELECT id FROM going_fog))",
    // A mark on a line that goes moves to the last one before it that stays
    // in its workspace, which tells the same lines apart.
    "UPDATE entries SET next_step_log_mark = (
         SELECT MAX(l.id) FROM staying_lines l
          WHERE l.id < next_step_log_mark AND l.workspace_id = entries.workspace_id)
      WHERE next_step_log_mark IN (SELECT id FROM going_lines)",
    "UPDATE checkpoints SET opened_log_mark = (
         SELECT MAX(l.id) FROM staying_lines l
          WHERE l.id < opened_log_mark AND l.workspace_id = (
                SELECT workspace_id FROM sessions WHERE id = checkpoints.session_id))
      WHERE opened_log_mark IN (SELECT id FROM going_lines)",
    // The sessions' own records. The refusal log names a session by its name,
    // in the case it was typed in. In an older database a session that stays
    // can have that name too, and keeps its refusals. One outside any
    // workspace can be of a session of any.
    "DELETE FROM checkpoints WHERE session_id IN (SELECT id FROM going_sessions)
        OR (id IN (SELECT id FROM due_checkpoints) AND NOT EXISTS (
                SELECT 1 FROM checkpoint_items WHERE checkpoint_id = checkpoints.id))",
    "DELETE FROM retro_links WHERE retro_id IN (SELECT id FROM retros
        WHERE session_id IN (SELECT id FROM going_sessions))",
    "DELETE FROM retros WHERE session_id IN (SELECT id FROM going_sessions)",
    "DELETE FROM log_line_entries WHERE log_line_id IN (SELECT id FROM going_lines)",
    "DELETE FROM log_line_follow_ups WHERE log_line_id IN (SELECT id FROM going_lines)",
    "DELETE FROM log_lines WHERE id IN (SELECT id FROM going_lines)",
    "DELETE FROM instruction_acks WHERE session_id IN (SELECT id FROM going_sessions)",
    "DELETE FROM pending_instructions WHERE session_id IN (SELECT id FROM going_sessions)",
    "DELETE FROM session_check_prints WHERE session_id IN (SELECT id FROM going_sessions)",
    "DELETE FROM sync_state WHERE key IN (
        SELECT prefix || gid FROM sessions,
               (SELECT 'context_left_out:' AS prefix UNION ALL SELECT 'finished_hold:'
                UNION ALL SELECT 'finished_kept:' UNION ALL SELECT 'session_kept:'
                UNION ALL SELECT 'refused_write:')
         WHERE id IN (SELECT id FROM going_sessions))",
    "DELETE FROM refusals WHERE EXISTS (SELECT 1 FROM sessions s
         WHERE s.id IN (SELECT id FROM going_sessions)
           AND s.workspace_id = IFNULL(refusals.workspace_id, s.workspace_id)
           AND s.name = refusals.session COLLATE NOCASE)
        AND NOT EXISTS (SELECT 1 FROM sessions s
         WHERE s.id NOT IN (SELECT id FROM going_sessions)
           AND s.workspace_id = IFNULL(refusals.workspace_id, s.workspace_id)
           AND s.name = refusals.session COLLATE NOCASE)",
    "DELETE FROM session_events WHERE session_id IN (SELECT id FROM going_sessions)
        AND id NOT IN (SELECT MAX(id) FROM session_events
             WHERE kind = 'deleted' AND session_id IN (SELECT id FROM going_sessions)
             GROUP BY session_id)",
    "UPDATE session_events SET reason = NULL, details = '{\"removed\":true}'
      WHERE session_id IN (SELECT id FROM going_sessions)",
    // One deleted before sessions had events.
    "INSERT INTO session_events (session_id, kind, details, at)
     SELECT id, 'deleted', '{\"removed\":true}', deleted_at FROM sessions s
      WHERE id IN (SELECT id FROM going_sessions)
        AND NOT EXISTS (SELECT 1 FROM session_events ev WHERE ev.session_id = s.id)",
    // What hangs off the entries.
    "DELETE FROM fog_events WHERE fog_id IN (SELECT id FROM going_fog)",
    "DELETE FROM fog_items WHERE id IN (SELECT id FROM going_fog)",
    "DELETE FROM entry_checklist_items WHERE entry_id IN (SELECT id FROM going_entries)",
    "DELETE FROM links WHERE entry_id IN (SELECT id FROM emptied)
        AND target_id IN (SELECT id FROM emptied)",
];

/// Empties the entries that go. Each keeps when it finished as its one
/// version's time, which the entries it blocked or woke read. One removed
/// earlier, whose session goes now, keeps when it was removed. That's also
/// when its version arrived, so another machine counts the removal from when
/// the copy without the entry does ([`crate::entry::removed_since`]).
const EMPTY_ENTRIES: &[&str] = &[
    "UPDATE entries AS e SET
        deleted_at = COALESCE(deleted_at, (SELECT s.deleted_at FROM sessions s WHERE s.id = e.session_id))
      WHERE id IN (SELECT id FROM going_entries)",
    concat!(
        "UPDATE entry_versions SET written_at = (SELECT ",
        blocker_finished_at!(),
        " FROM entries b WHERE b.id = entry_versions.entry_id)
          WHERE id IN (SELECT id FROM kept_versions)"
    ),
    concat!(
        "UPDATE entries AS e SET updated_at = ?1 WHERE id IN (SELECT id FROM going_entries) AND NOT ",
        entry_removed!()
    ),
    "UPDATE entries SET title = '(removed)', body = '', human_note = NULL, next_step = NULL,
            next_by = NULL, next_step_changed_at = NULL, next_step_log_mark = NULL,
            parent_id = NULL, runs_on = NULL, deadline_at = NULL, revisit_at = NULL,
            park_reason = NULL, wake_on_id = NULL, wake_on_version = NULL,
            checked_at = updated_at
      WHERE id IN (SELECT id FROM going_entries)",
    "DELETE FROM entry_versions WHERE entry_id IN (SELECT id FROM going_entries)
        AND id NOT IN (SELECT id FROM kept_versions)",
    "UPDATE entry_versions SET changed = '[\"removed\"]', reason = NULL, human_note = NULL,
            wake_on_version = NULL, human_note_unchanged = 0,
            applied_at = (SELECT updated_at FROM entries WHERE id = entry_id)
      WHERE id IN (SELECT id FROM kept_versions)",
];

/// The `sync_state` key of when a machine on no sync service last looked for
/// what is due.
const LOOKED_AT: &str = "removal_looked_at";

/// How often a machine on no sync service looks, in seconds.
const LOOKS_EVERY: i64 = 86_400;

/// How long a machine on no sync service leaves everything as it is after it
/// recorded a share that is still to be sent, in seconds. A connect commits
/// its share a moment before it saves its settings, which are what says that
/// the machine is connected.
const SHARE_WAITS: i64 = 3_600;

/// On a machine on no sync service, looks once a day for what is due and
/// removes it, after a write of its own has committed (FR-015). A connected
/// machine removes in its round, and one whose sync is paused once it's
/// connected again. Then it clears the space they left. It doesn't wait for
/// another process that holds the database, nor for a connect that may be
/// under way ([`SHARE_WAITS`]): a later write looks again.
pub fn remove_daily(store: &mut Store, files: &Files) -> Result<Removed> {
    let looked = |conn: &Connection| -> Result<bool> {
        let at: Option<String> = conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [LOOKED_AT],
                |row| row.get(0),
            )
            .optional()?;
        Ok(clock::within(at.as_deref(), LOOKS_EVERY))
    };
    if store.read(looked)? || settings::writer(files)?.is_some() {
        return Ok(Removed::default());
    }
    let removed = store.write_within(std::time::Duration::ZERO, |tx| {
        let unsent = outbox::newest_unsent_at(tx)?;
        if looked(tx)? || clock::within(unsent.as_deref(), SHARE_WAITS) {
            return Ok(Removed::default());
        }
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![LOOKED_AT, clock::now()],
        )?;
        if !is_due(tx)? {
            return Ok(Removed::default());
        }
        // What it recorded for a service that removed it since, or for one
        // whose connect failed once it had shared its work. That share goes
        // unsent, so the next connect has to make it again. One after a
        // disconnect does so anyway (`Backlog::Fresh`).
        full_copy::empty_left(tx, None)?;
        if unsent.is_some() && files.read()?.last_disconnect.is_none() {
            outbox::forget_shares(tx)?;
        }
        remove_due(tx)
    })?;
    space::clear(store)?;
    Ok(removed)
}

/// The columns that name a log line or a version and have no index: without
/// one, each deleted row makes SQLite read their whole table.
const UNINDEXED: &[(&str, &str)] = &[
    ("entries", "next_step_log_mark"),
    ("checkpoints", "opened_log_mark"),
    ("checkpoint_items", "log_line_id"),
    ("checkpoint_items", "settled_version_id"),
];

/// Runs `f`, which removes many rows for good, in the caller's transaction:
/// with an index on each of [`UNINDEXED`], made and dropped there, so no
/// schema changes, and with `PRAGMA secure_delete`. It owes the clearing of
/// the space they leave ([`space`]).
pub(crate) fn removing<T>(tx: &Connection, f: impl FnOnce() -> Result<T>) -> Result<T> {
    tx.pragma_update(None, "secure_delete", true)?;
    let value = with_references_indexed(tx, f);
    tx.pragma_update(None, "secure_delete", false)?;
    let value = value?;
    space::owe(tx)?;
    Ok(value)
}

fn with_references_indexed<T>(tx: &Connection, f: impl FnOnce() -> Result<T>) -> Result<T> {
    for (table, column) in UNINDEXED {
        tx.execute(
            &format!(
                "CREATE INDEX removing_{column} ON {table}({column}) WHERE {column} IS NOT NULL"
            ),
            [],
        )?;
    }
    let value = f()?;
    for (_, column) in UNINDEXED {
        tx.execute(&format!("DROP INDEX removing_{column}"), [])?;
    }
    Ok(value)
}

/// Removes for good everything that is due, in the caller's transaction, and
/// returns what it removed.
pub fn remove_due(tx: &Connection) -> Result<Removed> {
    let (deleted_by, old_by) = (due_by(AFTER_DAYS), due_by(LOG_AFTER_DAYS));
    let old = |table: &str| format!("{} SELECT id, workspace_id FROM {table}", *OLD_WORK);
    for (table, due) in [
        ("going_sessions", DUE_SESSIONS),
        ("due_entries", DUE_ENTRIES),
    ] {
        tx.execute(
            &format!("CREATE TEMP TABLE {table} AS {due}"),
            [&deleted_by],
        )?;
    }
    for (table, due) in [
        ("due_checkpoints", old("old_checkpoints")),
        ("due_items", old("old_items")),
        ("due_lines", old("old_lines")),
    ] {
        tx.execute(
            &format!("CREATE TEMP TABLE {table} AS {due}"),
            [&deleted_by, &old_by],
        )?;
    }
    for sql in GATHER {
        tx.execute(sql, [])?;
    }
    let removed = Removed {
        entries: tx.query_row(
            concat!(
                "SELECT COUNT(*) FROM going_entries e WHERE NOT ",
                entry_removed!()
            ),
            [],
            |row| row.get(0),
        )?,
        sessions: tx.query_row("SELECT COUNT(*) FROM going_sessions", [], |row| row.get(0))?,
        workspaces: tx
            .prepare(
                // A checkpoint that keeps an item changes nothing by itself.
                "SELECT workspace_id FROM going_sessions
                 UNION SELECT workspace_id FROM going_entries
                 UNION SELECT workspace_id FROM due_items UNION SELECT workspace_id FROM due_lines
                 UNION SELECT workspace_id FROM due_checkpoints c WHERE NOT EXISTS (
                           SELECT 1 FROM checkpoint_items WHERE checkpoint_id = c.id)",
            )?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?,
    };
    if !removed.workspaces.is_empty() {
        removing(tx, || {
            for sql in REMOVE {
                tx.execute(sql, [])?;
            }
            empty_blocker_titles(tx)?;
            for sql in EMPTY_ENTRIES {
                let takes_time = sql.contains("?1");
                tx.execute(sql, rusqlite::params_from_iter(takes_time.then(clock::now)))?;
            }
            empty_names(tx)?;
            // Before the snapshots, which name the session.
            tx.execute(
                "UPDATE sessions SET name = ?1 WHERE id IN (SELECT id FROM going_sessions)",
                [TITLE],
            )?;
            take_snapshots(tx)
        })?;
    }
    for table in GATHERED {
        tx.execute(&format!("DROP TABLE temp.{table}"), [])?;
    }
    Ok(removed)
}

/// Gives the latest version of each emptied entry the entry's snapshot as it
/// now is, so a later change to its workflow compares with the right one.
fn take_snapshots(tx: &Connection) -> Result<()> {
    let rows: Vec<i64> = tx
        .prepare("SELECT id FROM emptied")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut update = tx.prepare(
        "UPDATE entry_versions SET snapshot = ?2 WHERE entry_id = ?1
            AND version = (SELECT MAX(version) FROM entry_versions WHERE entry_id = ?1)",
    )?;
    for row in rows {
        let snapshot = serde_json::to_string(&version::snapshot(tx, row)?)?;
        update.execute(params![row, snapshot])?;
    }
    Ok(())
}

/// Empties the names of the sessions that go from what stays: fog that was in
/// one before it moved, and an instruction removed while it was pending in one.
/// The history of an entry that moved out of one keeps its name. So does all of
/// it where a session that stays has the same name, as an older database can
/// hold, since only the name says whose it is.
fn empty_names(tx: &Connection) -> Result<()> {
    for place in ["$.session", "$.from.session", "$.to.session"] {
        tx.execute(
            &format!(
                "UPDATE fog_events AS t SET details = json_set(details, '{place}', ?1)
                  WHERE EXISTS (SELECT 1 FROM freed_names n JOIN fog_items f ON f.id = t.fog_id
                                 WHERE n.workspace_id = f.workspace_id
                                   AND n.name = json_extract(t.details, '{place}'))"
            ),
            [TITLE],
        )?;
    }
    let names = |sql: &str, param: Option<i64>| -> Result<BTreeSet<String>> {
        Ok(tx
            .prepare(sql)?
            .query_map(rusqlite::params_from_iter(param), |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    };
    let workspaces: Vec<i64> = tx
        .prepare("SELECT DISTINCT workspace_id FROM freed_names")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for workspace in workspaces {
        let going = names(
            "SELECT name FROM freed_names WHERE workspace_id = ?1",
            Some(workspace),
        )?;
        delete::strip_local_names(tx, Some(workspace), &going)?;
    }
    // A global instruction's events don't say whose session a name is, so one
    // that a session of another workspace has stays.
    let going = names(
        "SELECT name FROM sessions WHERE id IN (SELECT id FROM going_sessions)
            AND name NOT IN (SELECT name FROM sessions
                              WHERE id NOT IN (SELECT id FROM going_sessions))",
        None,
    )?;
    delete::strip_local_names(tx, None, &going)
}

/// Empties the titles of the entries that go from the `blocker_finished`
/// items of those that stay, which list each blocker by its ID and title.
fn empty_blocker_titles(tx: &Connection) -> Result<()> {
    let going: HashSet<(i64, String)> = tx
        .prepare("SELECT workspace_id, number FROM going_entries")?
        .query_map([], |row| Ok((row.get(0)?, entry_id(row.get(1)?))))?
        .collect::<rusqlite::Result<_>>()?;
    let items: Vec<(i64, i64, String)> = tx
        .prepare(
            "SELECT i.id, s.workspace_id, i.details FROM checkpoint_items i
               JOIN checkpoints c ON c.id = i.checkpoint_id
               JOIN sessions s ON s.id = c.session_id
              WHERE i.kind = 'blocker_finished' AND i.details IS NOT NULL
                AND s.workspace_id IN (SELECT workspace_id FROM going_entries)",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut update = tx.prepare("UPDATE checkpoint_items SET details = ?2 WHERE id = ?1")?;
    for (item, workspace, details) in items {
        let Ok(mut details) = serde_json::from_str::<Value>(&details) else {
            continue;
        };
        let mut changed = false;
        let blockers = details.get_mut("blockers").and_then(Value::as_array_mut);
        for blocker in blockers.into_iter().flatten() {
            let id = blocker.get("entry").and_then(Value::as_str);
            let goes = id.is_some_and(|id| going.contains(&(workspace, id.to_owned())));
            if let (true, Some(title)) = (goes, blocker.get_mut("title")) {
                *title = Value::from(TITLE);
                changed = true;
            }
        }
        if changed {
            update.execute(params![item, details.to_string()])?;
        }
    }
    Ok(())
}
