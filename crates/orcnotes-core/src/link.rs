//! Links between entries: "part of", "blocked by", and "related to", with
//! self-links and loops refused (spec FR-020).

use crate::entry::{self, Entry};
use crate::error::{Error, ErrorCode, Result};
use crate::next_step;
use crate::session::Session;
use crate::types::Reason;
use crate::version::{self, VersionNote};
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;
use std::collections::HashSet;

/// The kind of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    PartOf,
    BlockedBy,
    RelatedTo,
}

impl LinkKind {
    /// The readable form, such as `blocked by`.
    pub fn label(self) -> &'static str {
        match self {
            LinkKind::PartOf => "part of",
            LinkKind::BlockedBy => "blocked by",
            LinkKind::RelatedTo => "related to",
        }
    }

    fn stored(self) -> &'static str {
        match self {
            LinkKind::PartOf => "part_of",
            LinkKind::BlockedBy => "blocked_by",
            LinkKind::RelatedTo => "related_to",
        }
    }
}

/// Links `entry_row` to `target_row` without writing versions, returning the
/// rows whose snapshots changed. Refuses self-links, loops, duplicates, and
/// a "part of" link on an entry that already has another parent, which only
/// [`replace_parent`] changes (spec FR-027). It also holds the rule that a
/// finished entry has no unfinished child or blocker: a live unfinished
/// entry made part of a live finished one is refused with
/// `ENTRY_HAS_UNFINISHED_CHILDREN`, and a live finished entry made blocked
/// by a live unfinished one with `ENTRY_BLOCKED`, each naming the finished
/// entry. Every way to link (`entry link`, `--replace`, `entry add`, and
/// `fog promote`) runs through here, before any change, since the rule
/// reads only statuses, which linking doesn't touch.
pub(crate) fn apply(
    conn: &Connection,
    entry_row: i64,
    kind: LinkKind,
    target_row: i64,
    ids: (&str, &str),
) -> Result<Vec<i64>> {
    let (id, target) = ids;
    if entry_row == target_row {
        return Err(Error::new(
            ErrorCode::LinkSelf,
            format!("{id} can't be linked to itself"),
        ));
    }
    let loop_error = || {
        Error::new(
            ErrorCode::LinkLoop,
            format!(
                "linking {id} as {} {target} would make a loop",
                kind.label()
            ),
        )
        .with_details(json!({"entry": id, "kind": kind, "target": target}))
    };
    match kind {
        LinkKind::PartOf => {
            if ancestors(conn, target_row)?.contains(&entry_row) {
                return Err(loop_error());
            }
            let current: Option<i64> = conn.query_row(
                "SELECT parent_id FROM entries WHERE id = ?1",
                [entry_row],
                |r| r.get(0),
            )?;
            if current == Some(target_row) {
                return Err(Error::new(
                    ErrorCode::LinkExists,
                    format!("{id} is already part of {target}"),
                ));
            }
            if let Some(parent_row) = current {
                let parent = version::entry_id(conn.query_row(
                    "SELECT number FROM entries WHERE id = ?1",
                    [parent_row],
                    |r| r.get(0),
                )?);
                return Err(Error::new(
                    ErrorCode::LinkExists,
                    format!(
                        "{id} is already part of {parent}, and an entry has one parent; to move it under {target}, run `orcnotes entry link {id} --part-of {target} --replace --reason <text>`"
                    ),
                )
                .with_details(json!({"entry": id, "parent": parent, "target": target})));
            }
            if entry::is_live_unfinished(conn, entry_row)?
                && let Some(status) = entry::finished_status(conn, target_row)?
            {
                return Err(Error::new(
                    ErrorCode::EntryHasUnfinishedChildren,
                    format!(
                        "{target} is finished in '{status}', and a finished entry can't have an unfinished child; reopen {target} first with `orcnotes entry status {target} <status> --reason <text> {flags}`, then add or link the child",
                        flags = next_step::FLAGS
                    ),
                )
                .with_details(json!({"entry": target, "status": status})));
            }
            conn.execute(
                "UPDATE entries SET parent_id = ?2 WHERE id = ?1",
                params![entry_row, target_row],
            )?;
            Ok(vec![entry_row])
        }
        LinkKind::BlockedBy => {
            if blocked_closure(conn, target_row)?.contains(&entry_row) {
                return Err(loop_error());
            }
            if exists(conn, entry_row, kind, target_row)? {
                return Err(Error::new(
                    ErrorCode::LinkExists,
                    format!("{id} is already blocked by {target}"),
                ));
            }
            if let Some(status) = entry::finished_status(conn, entry_row)?
                && entry::is_live_unfinished(conn, target_row)?
            {
                return Err(Error::new(
                    ErrorCode::EntryBlocked,
                    format!(
                        "{id} is finished in '{status}', and a finished entry can't be blocked by an entry that isn't finished, as {target} is; reopen {id} first with `orcnotes entry status {id} <status> --reason <text> {flags}`, or finish {target} before linking",
                        flags = next_step::FLAGS
                    ),
                )
                .with_details(json!({"entry": id, "status": status, "blocked_by": target})));
            }
            insert(conn, entry_row, kind, target_row)?;
            Ok(vec![entry_row])
        }
        LinkKind::RelatedTo => {
            if exists(conn, entry_row, kind, target_row)?
                || exists(conn, target_row, kind, entry_row)?
            {
                return Err(Error::new(
                    ErrorCode::LinkExists,
                    format!("{id} is already related to {target}"),
                ));
            }
            insert(conn, entry_row, kind, target_row)?;
            Ok(vec![entry_row, target_row])
        }
    }
}

fn insert(conn: &Connection, entry_row: i64, kind: LinkKind, target_row: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO links (entry_id, kind, target_id) VALUES (?1, ?2, ?3)",
        params![entry_row, kind.stored(), target_row],
    )?;
    Ok(())
}

fn exists(conn: &Connection, entry_row: i64, kind: LinkKind, target_row: i64) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM links WHERE entry_id = ?1 AND kind = ?2 AND target_id = ?3",
            params![entry_row, kind.stored(), target_row],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// The row and every ancestor of it through "part of".
fn ancestors(conn: &Connection, row: i64) -> Result<HashSet<i64>> {
    let mut seen = HashSet::new();
    let mut current = Some(row);
    while let Some(node) = current {
        if !seen.insert(node) {
            break;
        }
        current = conn.query_row("SELECT parent_id FROM entries WHERE id = ?1", [node], |r| {
            r.get(0)
        })?;
    }
    Ok(seen)
}

/// The row and every entry it is transitively blocked by.
fn blocked_closure(conn: &Connection, row: i64) -> Result<HashSet<i64>> {
    let mut seen = HashSet::new();
    let mut stack = vec![row];
    let mut stmt = conn.prepare_cached(
        "SELECT target_id FROM links WHERE entry_id = ?1 AND kind = 'blocked_by'",
    )?;
    while let Some(node) = stack.pop() {
        if !seen.insert(node) {
            continue;
        }
        let targets = stmt.query_map([node], |r| r.get::<_, i64>(0))?;
        for target in targets {
            stack.push(target?);
        }
    }
    Ok(seen)
}

/// Links an entry to another, writing a version for each entry it changes.
pub fn link(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    kind: LinkKind,
    target: &str,
) -> Result<Entry> {
    let entry = entry::get_live(conn, workspace, id)?;
    entry::ensure_in_acting_session(conn, &entry, acting)?;
    next_step::ensure_current(conn, &[entry.row])?;
    let other = entry::get_live(conn, workspace, target)?;
    let changed = apply(conn, entry.row, kind, other.row, (&entry.id, &other.id))?;
    for row in changed {
        version::write_version(conn, row, acting.id)?;
    }
    entry::load(conn, entry.row)
}

/// Moves an entry that is part of one entry under `target` instead, keeping
/// `reason` on the version it writes (spec FR-027). An entry with no parent
/// is refused: link it without replacing.
pub fn replace_parent(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    target: &str,
    reason: &Reason,
) -> Result<Entry> {
    let entry = entry::get_live(conn, workspace, id)?;
    entry::ensure_in_acting_session(conn, &entry, acting)?;
    next_step::ensure_current(conn, &[entry.row])?;
    let other = entry::get_live(conn, workspace, target)?;
    if entry.parent.is_none() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} has no parent to replace; run `orcnotes entry link {} --part-of {}` without --replace",
                entry.id, entry.id, other.id
            ),
        ));
    }
    if entry.parent.as_deref() == Some(other.id.as_str()) {
        return Err(Error::new(
            ErrorCode::LinkExists,
            format!("{} is already part of {}", entry.id, other.id),
        ));
    }
    conn.execute(
        "UPDATE entries SET parent_id = NULL WHERE id = ?1",
        [entry.row],
    )?;
    apply(
        conn,
        entry.row,
        LinkKind::PartOf,
        other.row,
        (&entry.id, &other.id),
    )?;
    let note = VersionNote {
        reason: Some(reason.as_str()),
        also_changed: &[],
    };
    version::write_version_with(conn, entry.row, acting.id, note)?;
    entry::load(conn, entry.row)
}

/// Removes a link, keeping `reason` on each version it writes (spec FR-027).
/// For "part of" the target is optional and defaults to the entry's parent.
/// It also works on a deleted entry of the acting session, so a link that
/// blocks restoring the entry, such as an unfinished blocker, can be removed
/// first, as the restore's refusal advises; the change is kept in history.
pub fn unlink(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    kind: LinkKind,
    target: Option<&str>,
    reason: &Reason,
) -> Result<Entry> {
    let entry = entry::get(conn, workspace, id)?;
    entry::ensure_in_acting_session(conn, &entry, acting)?;
    next_step::ensure_current(conn, &[entry.row])?;
    let missing = || {
        Error::new(
            ErrorCode::LinkNotFound,
            format!("{id} has no such {} link", kind.label()),
        )
    };
    let mut changed = vec![entry.row];
    match kind {
        LinkKind::PartOf => {
            let parent = entry.parent.clone().ok_or_else(missing)?;
            if let Some(target) = target
                && entry::parse_id(target)? != entry::parse_id(&parent)?
            {
                return Err(missing());
            }
            conn.execute(
                "UPDATE entries SET parent_id = NULL WHERE id = ?1",
                [entry.row],
            )?;
        }
        LinkKind::BlockedBy | LinkKind::RelatedTo => {
            let target = target.ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!("name the entry to unlink from {id}"),
                )
            })?;
            let other = entry::find_row(conn, workspace, target)?;
            let removed = conn.execute(
                "DELETE FROM links WHERE kind = ?2 AND ((entry_id = ?1 AND target_id = ?3)
                    OR (?2 = 'related_to' AND entry_id = ?3 AND target_id = ?1))",
                params![entry.row, kind.stored(), other],
            )?;
            if removed == 0 {
                return Err(missing());
            }
            if kind == LinkKind::RelatedTo {
                changed.push(other);
            }
        }
    }
    let note = VersionNote {
        reason: Some(reason.as_str()),
        also_changed: &[],
    };
    for row in changed {
        version::write_version_with(conn, row, acting.id, note)?;
    }
    entry::load(conn, entry.row)
}
