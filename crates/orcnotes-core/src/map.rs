//! Maps: entries nested by "part of", with their "blocked by" links and fog
//! items, for the workspace, a session, or an entry (spec FR-023), each
//! parent rolling up what sits beneath it (spec FR-054).

use crate::drift::{self, Drift};
use crate::entry;
use crate::error::Result;
use crate::fog::Resolution;
use crate::next_step::NextBy;
use crate::types::StatusGroup;
use crate::version::entry_id;
use crate::workspace::Workspace;
use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashMap;

/// A fog item on a map: an open one, or a dismissed one with its reason.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapFog {
    pub id: String,
    pub title: String,
    /// The entry it is attached to, or `None` at the session's top level. A
    /// fog item whose entry is deleted or belongs to another session shows
    /// with its own session's top-level fog, still naming that entry.
    pub entry: Option<String>,
    /// `None` while open; `dismissed` for a dismissed one.
    pub resolution: Option<Resolution>,
    /// The reason it was dismissed.
    pub reason: Option<String>,
}

/// One entry on a map, with its children.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapNode {
    pub id: String,
    pub title: String,
    pub status: String,
    pub status_group: StatusGroup,
    pub needs_human: bool,
    pub has_human_note: bool,
    /// Its next step, or `None` when it has none (spec FR-011).
    pub next_step: Option<String>,
    /// Who takes the next step.
    pub next_by: Option<NextBy>,
    /// When the next step last changed or was confirmed, clearing included.
    pub next_step_changed_at: Option<String>,
    /// Whether the entry is drifting (spec FR-014).
    pub drifting: bool,
    pub session: String,
    /// Every entry it's blocked by, finished and deleted ones too.
    pub blocked_by: Vec<String>,
    /// Those of `blocked_by` that still hold it: live and unfinished
    /// (`agent-paper-cuts` FR-040).
    pub blocked_by_open: Vec<String>,
    pub fog: Vec<MapFog>,
    pub children: Vec<MapNode>,
    /// What its live descendants add up to, or `None` when it has no
    /// children (spec FR-054).
    pub rollup: Option<Rollup>,
}

/// A parent's roll-up over its live descendants at every depth: deleted
/// entries aren't on a map, so they never count (spec FR-054).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Rollup {
    /// The unfinished descendants in a status that needs the human.
    pub waiting_on_human: usize,
    /// The open fog items on the parent itself and on its descendants;
    /// dismissed and promoted ones don't count.
    pub open_fog: usize,
    /// The finished descendants, those in a done-group status.
    pub done: usize,
    /// Every descendant.
    pub total: usize,
}

impl Rollup {
    fn add(&mut self, other: Rollup) {
        self.waiting_on_human += other.waiting_on_human;
        self.open_fog += other.open_fog;
        self.done += other.done;
        self.total += other.total;
    }
}

/// One session's map: its top-level entries and top-level fog.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionMap {
    pub session: String,
    pub entries: Vec<MapNode>,
    pub fog: Vec<MapFog>,
}

/// A map of the workspace, a session, or an entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Map {
    pub scope: &'static str,
    /// The session maps, for the workspace or a session.
    pub sessions: Vec<SessionMap>,
    /// The entry's map, for an entry.
    pub entry: Option<MapNode>,
}

/// What a map covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapScope<'a> {
    Workspace,
    Session(&'a str),
    Entry(&'a str),
}

struct Row {
    number: i64,
    title: String,
    status: String,
    group: StatusGroup,
    needs_human: bool,
    has_human_note: bool,
    next_step: Option<String>,
    next_by: Option<NextBy>,
    next_step_changed_at: Option<String>,
    drifting: bool,
    session: String,
    parent: Option<i64>,
}

/// The IDs of an entry's blockers: every one, and those still open.
#[derive(Clone, Default)]
struct Blockers {
    all: Vec<String>,
    open: Vec<String>,
}

/// Builds a map.
pub fn map(conn: &Connection, workspace: &Workspace, scope: MapScope<'_>) -> Result<Map> {
    let mut rows: HashMap<i64, Row> = HashMap::new();
    {
        let mut stmt = conn.prepare(&format!(
            "SELECT e.id, e.number, e.title, st.name, st.status_group, st.needs_human, s.name, e.parent_id,
                    e.human_note IS NOT NULL, e.next_step, e.next_by, e.next_step_changed_at, {}
               FROM entries e
               JOIN statuses st ON st.id = e.status_id
               JOIN sessions s ON s.id = e.session_id
              WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL AND s.deleted_at IS NULL",
            *drift::COLUMNS
        ))?;
        let mapped = stmt.query_map([workspace.id], |row| {
            let group: String = row.get(4)?;
            Ok((
                row.get::<_, i64>(0)?,
                Row {
                    number: row.get(1)?,
                    title: row.get(2)?,
                    status: row.get(3)?,
                    group: group.parse().unwrap_or(StatusGroup::Todo),
                    needs_human: row.get(5)?,
                    session: row.get(6)?,
                    parent: row.get(7)?,
                    has_human_note: row.get(8)?,
                    next_step: row.get(9)?,
                    next_by: row
                        .get::<_, Option<String>>(10)?
                        .and_then(|by| by.parse().ok()),
                    next_step_changed_at: row.get(11)?,
                    drifting: Drift::new(row.get(12)?, row.get(13)?).is_drifting(),
                },
            ))
        })?;
        for item in mapped {
            let (id, row) = item?;
            rows.insert(id, row);
        }
    }
    let mut blocked: HashMap<i64, Blockers> = HashMap::new();
    {
        // The open ones are those `entry::UNFINISHED_BLOCKERS` finds.
        let mut stmt = conn.prepare(
            "SELECT l.entry_id, t.number, t.deleted_at IS NULL AND st.status_group != 'done'
               FROM links l JOIN entries t ON t.id = l.target_id
               JOIN statuses st ON st.id = t.status_id
               JOIN entries e ON e.id = l.entry_id
              WHERE e.workspace_id = ?1 AND l.kind = 'blocked_by' ORDER BY t.number",
        )?;
        for item in stmt.query_map([workspace.id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, bool>(2)?,
            ))
        })? {
            let (entry, target, open) = item?;
            let blockers = blocked.entry(entry).or_default();
            blockers.all.push(entry_id(target));
            if open {
                blockers.open.push(entry_id(target));
            }
        }
    }
    let mut entry_fog: HashMap<i64, Vec<MapFog>> = HashMap::new();
    let mut session_fog: HashMap<String, Vec<MapFog>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT f.number, f.title, f.entry_id, s.name, f.reason, f.resolution IS NOT NULL,
                    fe.number
               FROM fog_items f
               JOIN sessions s ON s.id = f.session_id
               LEFT JOIN entries fe ON fe.id = f.entry_id
              WHERE f.workspace_id = ?1 AND s.deleted_at IS NULL
                AND (f.resolution IS NULL OR f.resolution = 'dismissed')
              ORDER BY f.resolution IS NOT NULL, f.number",
        )?;
        for item in stmt.query_map([workspace.id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, bool>(5)?,
                r.get::<_, Option<i64>>(6)?,
            ))
        })? {
            let (number, title, entry, session, reason, dismissed, entry_number) = item?;
            let fog = MapFog {
                id: format!("f{number}"),
                title,
                entry: entry_number.map(entry_id),
                resolution: dismissed.then_some(Resolution::Dismissed),
                reason,
            };
            // Only open fog moves with its entry, so a dismissed item can be
            // on an entry that is deleted, which no map shows, or that has
            // moved to another session, whose map isn't this item's. Either
            // way it shows at its own session's top level, so every map of
            // its session shows it (spec FR-028).
            match entry {
                Some(entry) if rows.get(&entry).is_some_and(|row| row.session == session) => {
                    entry_fog.entry(entry).or_default().push(fog)
                }
                _ => session_fog.entry(session).or_default().push(fog),
            }
        }
    }
    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    for (id, row) in &rows {
        if let Some(parent) = row.parent
            && rows.contains_key(&parent)
        {
            children.entry(parent).or_default().push(*id);
        }
    }
    for list in children.values_mut() {
        list.sort_by_key(|id| rows[id].number);
    }
    let build = |id: i64| node(id, &rows, &children, &blocked, &entry_fog);

    match scope {
        MapScope::Entry(id) => {
            let row = entry::find_row(conn, workspace, id)?;
            entry::get_live(conn, workspace, id)?;
            Ok(Map {
                scope: "entry",
                sessions: Vec::new(),
                entry: Some(build(row)),
            })
        }
        MapScope::Workspace | MapScope::Session(_) => {
            let only = match scope {
                MapScope::Session(name) => Some(crate::session::find(conn, workspace, name)?.name),
                _ => None,
            };
            let sessions: Vec<String> = match &only {
                Some(name) => vec![name.clone()],
                None => crate::session::list(conn, workspace, true)?
                    .into_iter()
                    .map(|s| s.name)
                    .collect(),
            };
            let single = only.is_some();
            let mut maps = Vec::new();
            for session in sessions {
                let mut roots: Vec<i64> = rows
                    .iter()
                    .filter(|(_, row)| {
                        // In one session's map, an entry whose parent belongs to
                        // another session is top level; the workspace map shows it
                        // under its parent instead.
                        row.session == session
                            && row.parent.is_none_or(|p| {
                                rows.get(&p)
                                    .is_none_or(|parent| single && parent.session != session)
                            })
                    })
                    .map(|(id, _)| *id)
                    .collect();
                roots.sort_by_key(|id| rows[id].number);
                maps.push(SessionMap {
                    entries: roots.into_iter().map(build).collect(),
                    fog: session_fog.remove(&session).unwrap_or_default(),
                    session,
                });
            }
            Ok(Map {
                scope: if only.is_some() {
                    "session"
                } else {
                    "workspace"
                },
                sessions: maps,
                entry: None,
            })
        }
    }
}

/// The node of entry row `id` with its children, and what its subtree,
/// itself included, adds to its ancestors' roll-ups. One pass over the rows
/// already loaded, with no query per node (NFR-001).
fn node(
    id: i64,
    rows: &HashMap<i64, Row>,
    children: &HashMap<i64, Vec<i64>>,
    blocked: &HashMap<i64, Blockers>,
    fog: &HashMap<i64, Vec<MapFog>>,
) -> MapNode {
    subtree(id, rows, children, blocked, fog).0
}

fn subtree(
    id: i64,
    rows: &HashMap<i64, Row>,
    children: &HashMap<i64, Vec<i64>>,
    blocked: &HashMap<i64, Blockers>,
    fog: &HashMap<i64, Vec<MapFog>>,
) -> (MapNode, Rollup) {
    let row = &rows[&id];
    let own_fog = fog.get(&id).cloned().unwrap_or_default();
    let mut below = Rollup::default();
    let kids: Vec<MapNode> = children
        .get(&id)
        .map(|list| {
            list.iter()
                .map(|child| {
                    let (built, counted) = subtree(*child, rows, children, blocked, fog);
                    below.add(counted);
                    built
                })
                .collect()
        })
        .unwrap_or_default();
    below.open_fog += own_fog
        .iter()
        .filter(|item| item.resolution.is_none())
        .count();
    let finished = row.group == StatusGroup::Done;
    let counted = Rollup {
        waiting_on_human: below.waiting_on_human + usize::from(row.needs_human && !finished),
        open_fog: below.open_fog,
        done: below.done + usize::from(finished),
        total: below.total + 1,
    };
    let blockers = blocked.get(&id).cloned().unwrap_or_default();
    let built = MapNode {
        id: entry_id(row.number),
        title: row.title.clone(),
        status: row.status.clone(),
        status_group: row.group,
        needs_human: row.needs_human,
        has_human_note: row.has_human_note,
        next_step: row.next_step.clone(),
        next_by: row.next_by,
        next_step_changed_at: row.next_step_changed_at.clone(),
        drifting: row.drifting,
        session: row.session.clone(),
        blocked_by: blockers.all,
        blocked_by_open: blockers.open,
        fog: own_fog,
        rollup: (!kids.is_empty()).then_some(below),
        children: kids,
    };
    (built, counted)
}
