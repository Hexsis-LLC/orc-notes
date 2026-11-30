//! What's inside an entry, rolled up onto it (desktop-app spec FR-040): for
//! every entry with live descendants through "part of" links, at any depth,
//! the descendants waiting on the human, how many are done of how many, the
//! open fog inside, and how many are blocked by an unfinished entry. Deleted
//! entries and entries of deleted sessions are left out, as every view
//! leaves them out, so the counts match what a person can open.

use crate::Result;
use crate::version::entry_id;
use crate::workspace::Workspace;
use rusqlite::Connection;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// An entry a roll-up names: its ID, its title, and the entry it's part
/// of, whose map its card is on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub id: String,
    pub title: String,
    pub parent: Option<String>,
}

/// What's inside one entry, at any depth.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Rollup {
    /// Descendants whose status needs the human, by entry number.
    pub waiting: Vec<Named>,
    /// Descendants in a done status.
    pub done: usize,
    /// Every live descendant.
    pub total: usize,
    /// Open fog on any descendant.
    pub open_fog: usize,
    /// Descendants still to do whose blockers aren't all done.
    pub blocked: usize,
}

struct Live {
    number: i64,
    title: String,
    parent: Option<i64>,
    done: bool,
    waiting: bool,
}

/// The roll-up of every entry in `workspace` that has live descendants,
/// keyed by entry ID (`e4`). An entry with none has no roll-up.
pub fn rollups(conn: &Connection, workspace: &Workspace) -> Result<BTreeMap<String, Rollup>> {
    let live = live_entries(conn, workspace)?;
    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    for (&row, entry) in &live {
        if let Some(parent) = entry.parent.filter(|parent| live.contains_key(parent)) {
            children.entry(parent).or_default().push(row);
        }
    }
    let fog = open_fog(conn, workspace)?;
    let blocked = blocked(conn, workspace)?;

    let mut rolled: BTreeMap<String, Rollup> = BTreeMap::new();
    for (&row, entry) in &live {
        if !children.contains_key(&row) {
            continue;
        }
        let mut rollup = Rollup::default();
        let mut waiting: Vec<(i64, Named)> = Vec::new();
        // Every descendant once, even through a parent loop.
        let mut seen = HashSet::from([row]);
        let mut stack: Vec<i64> = children[&row].clone();
        while let Some(next) = stack.pop() {
            if !seen.insert(next) {
                continue;
            }
            let descendant = &live[&next];
            rollup.total += 1;
            rollup.done += usize::from(descendant.done);
            rollup.open_fog += fog.get(&next).copied().unwrap_or(0);
            rollup.blocked += usize::from(blocked.contains(&next));
            if descendant.waiting {
                waiting.push((
                    descendant.number,
                    Named {
                        id: entry_id(descendant.number),
                        title: descendant.title.clone(),
                        parent: descendant
                            .parent
                            .and_then(|parent| live.get(&parent))
                            .map(|parent| entry_id(parent.number)),
                    },
                ));
            }
            stack.extend(children.get(&next).into_iter().flatten());
        }
        waiting.sort_by_key(|(number, _)| *number);
        rollup.waiting = waiting.into_iter().map(|(_, named)| named).collect();
        rolled.insert(entry_id(entry.number), rollup);
    }
    Ok(rolled)
}

/// The workspace's live entries, by row: not deleted, in a live session.
fn live_entries(conn: &Connection, workspace: &Workspace) -> Result<HashMap<i64, Live>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.number, e.title, e.parent_id, st.status_group = 'done', st.needs_human
           FROM entries e
           JOIN statuses st ON st.id = e.status_id
           JOIN sessions s ON s.id = e.session_id
          WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL AND s.deleted_at IS NULL",
    )?;
    let rows = stmt.query_map([workspace.id], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            Live {
                number: row.get(1)?,
                title: row.get(2)?,
                parent: row.get(3)?,
                done: row.get(4)?,
                waiting: row.get(5)?,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Open fog per live entry row, from live sessions.
fn open_fog(conn: &Connection, workspace: &Workspace) -> Result<HashMap<i64, usize>> {
    let mut stmt = conn.prepare(
        "SELECT f.entry_id, COUNT(*)
           FROM fog_items f
           JOIN sessions s ON s.id = f.session_id
          WHERE f.workspace_id = ?1 AND f.entry_id IS NOT NULL
            AND f.resolution IS NULL AND s.deleted_at IS NULL
          GROUP BY f.entry_id",
    )?;
    let rows = stmt.query_map([workspace.id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)? as usize))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Live entries still to do with a live blocker that isn't done, as the map
/// shows them blocked.
fn blocked(conn: &Connection, workspace: &Workspace) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT e.id
           FROM entries e
           JOIN statuses st ON st.id = e.status_id
           JOIN links l ON l.entry_id = e.id AND l.kind = 'blocked_by'
           JOIN entries b ON b.id = l.target_id
           JOIN statuses bst ON bst.id = b.status_id
          WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL AND st.status_group = 'todo'
            AND b.deleted_at IS NULL AND bst.status_group != 'done'",
    )?;
    let rows = stmt.query_map([workspace.id], |row| row.get::<_, i64>(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
