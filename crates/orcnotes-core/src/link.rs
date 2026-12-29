//! Links between entries: "part of", "blocked by", and "related to", with
//! self-links and loops refused (spec FR-020).

use crate::entry::{self, Entry};
use crate::error::{Error, ErrorCode, Result};
use crate::next_step;
use crate::renamed::advised_span;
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
    // A child finishes before its parent and a blocker before what it
    // blocks, so a link that makes an entry wait, through any chain of the
    // two, on something that waits on it can never finish (issue #66).
    let closing = match kind {
        LinkKind::PartOf => waiting_chain(conn, target_row, entry_row)?,
        LinkKind::BlockedBy => waiting_chain(conn, entry_row, target_row)?,
        LinkKind::RelatedTo => None,
    };
    if let Some(chain) = closing {
        return Err(loop_error(
            conn,
            (id, entry_row),
            kind,
            (target, target_row),
            chain,
        )?);
    }
    match kind {
        LinkKind::PartOf => {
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
                        "{id} is already part of {parent}, and an entry has one parent; to move it under {target}, run {}",
                        advised_span(
                            "orcnotes entry link {} --part-of {} --replace --reason <text>",
                            &[&id, &target],
                        ),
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
                        "{target} is finished in '{status}', and a finished entry can't have an unfinished child; reopen {target} first with {}, then add or link the child",
                        advised_span(
                            "orcnotes entry status {} <status> --reason <text> {+}",
                            &[&target, &next_step::FLAGS],
                        ),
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
                        "{id} is finished in '{status}', and a finished entry can't be blocked by an entry that isn't finished, as {target} is; reopen {id} first with {}, or finish {target} before linking",
                        advised_span(
                            "orcnotes entry status {} <status> --reason <text> {+}",
                            &[&id, &next_step::FLAGS],
                        ),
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

/// One link of a chain an entry waits along: `from` is linked as `kind` to
/// `to`, by row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Waits {
    from: i64,
    kind: LinkKind,
    to: i64,
}

/// The chain of existing links along which `later` waits on `earlier`, or
/// `None` when it doesn't: `earlier` must finish before `later` when it is
/// a child, through "part of", of `later`, when `later` is blocked by it,
/// or through any chain of the two. A breadth-first walk, so the chain is
/// one of the shortest.
fn waiting_chain(conn: &Connection, earlier: i64, later: i64) -> Result<Option<Vec<Waits>>> {
    if earlier == later {
        return Ok(Some(Vec::new()));
    }
    let mut came_from: std::collections::HashMap<i64, Waits> = std::collections::HashMap::new();
    let mut seen = HashSet::from([earlier]);
    let mut queue = std::collections::VecDeque::from([earlier]);
    let mut parent = conn.prepare_cached("SELECT parent_id FROM entries WHERE id = ?1")?;
    let mut blocked = conn.prepare_cached(
        "SELECT entry_id FROM links WHERE target_id = ?1 AND kind = 'blocked_by' ORDER BY entry_id",
    )?;
    while let Some(node) = queue.pop_front() {
        let mut next: Vec<(i64, Waits)> = Vec::new();
        let up: Option<i64> = parent.query_row([node], |r| r.get(0))?;
        if let Some(up) = up {
            next.push((
                up,
                Waits {
                    from: node,
                    kind: LinkKind::PartOf,
                    to: up,
                },
            ));
        }
        for waiting in blocked.query_map([node], |r| r.get::<_, i64>(0))? {
            let waiting = waiting?;
            next.push((
                waiting,
                Waits {
                    from: waiting,
                    kind: LinkKind::BlockedBy,
                    to: node,
                },
            ));
        }
        for (reached, step) in next {
            if !seen.insert(reached) {
                continue;
            }
            came_from.insert(reached, step);
            if reached == later {
                let mut chain = Vec::new();
                let mut at = later;
                while let Some(step) = came_from.get(&at) {
                    chain.push(*step);
                    at = if step.kind == LinkKind::PartOf {
                        step.from
                    } else {
                        step.to
                    };
                }
                chain.reverse();
                return Ok(Some(chain));
            }
            queue.push_back(reached);
        }
    }
    Ok(None)
}

/// The `LINK_LOOP` refusal of linking `entry` as `kind` to `target`, which
/// `chain` would close into a loop. `details.path` lists the chain and the
/// new link, each `{from, kind, to}`.
fn loop_error(
    conn: &Connection,
    (id, row): (&str, i64),
    kind: LinkKind,
    (target, target_row): (&str, i64),
    chain: Vec<Waits>,
) -> Result<Error> {
    let name = |row: i64| -> Result<String> {
        Ok(version::entry_id(conn.query_row(
            "SELECT number FROM entries WHERE id = ?1",
            [row],
            |r| r.get(0),
        )?))
    };
    let mut steps = Vec::new();
    for step in chain.into_iter().chain(std::iter::once(Waits {
        from: row,
        kind,
        to: target_row,
    })) {
        steps.push((name(step.from)?, step.kind, name(step.to)?));
    }
    let described = steps
        .iter()
        .map(|(from, kind, to)| format!("{from} {} {to}", kind.label()))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(Error::new(
        ErrorCode::LinkLoop,
        format!(
            "linking {id} as {} {target} would make a loop ({described}): a child finishes before its parent and a blocker before what it blocks, so these entries could never finish; link them another way, or unlink one with {} first",
            kind.label(),
            advised_span("orcnotes entry unlink", &[])
        ),
    )
    .with_details(json!({
        "entry": id,
        "kind": kind,
        "target": target,
        "path": steps
            .iter()
            .map(|(from, kind, to)| json!({"from": from, "kind": kind.stored(), "to": to}))
            .collect::<Vec<_>>(),
    })))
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
                "{} has no parent to replace; run {} without --replace",
                entry.id,
                advised_span(
                    "orcnotes entry link {} --part-of {}",
                    &[&entry.id, &other.id]
                )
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
/// Removing the "blocked by" link to the entry's wake trigger clears the
/// trigger (wake-triggers-deadlines FR-007).
/// For "part of" the target is optional and defaults to the entry's parent.
/// It also works on a deleted entry of the acting session, so a link that
/// blocks restoring the entry, such as an unfinished blocker, can be removed
/// first, as the restore's refusal advises; the change is kept in history.
/// The entry it linked to may have been removed for good.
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
            let (other, _) = entry::find_any(conn, workspace, target)?;
            let removed = conn.execute(
                "DELETE FROM links WHERE kind = ?2 AND ((entry_id = ?1 AND target_id = ?3)
                    OR (?2 = 'related_to' AND entry_id = ?3 AND target_id = ?1))",
                params![entry.row, kind.stored(), other],
            )?;
            if removed == 0 {
                return Err(missing());
            }
            // The trigger is one of the entry's blockers, so removing the
            // link clears it (wake-triggers-deadlines FR-007).
            if kind == LinkKind::BlockedBy {
                crate::park::clear_trigger(conn, entry.row, other)?;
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
