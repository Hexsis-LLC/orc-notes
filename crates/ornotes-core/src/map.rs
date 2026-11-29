//! Maps: entries nested by "part of", with their "blocked by" links and fog
//! items, for the workspace, a session, or an entry (spec FR-023).

use crate::entry;
use crate::error::Result;
use crate::fog::Resolution;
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
    pub session: String,
    pub blocked_by: Vec<String>,
    pub fog: Vec<MapFog>,
    pub children: Vec<MapNode>,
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
    session: String,
    parent: Option<i64>,
}

/// Builds a map.
pub fn map(conn: &Connection, workspace: &Workspace, scope: MapScope<'_>) -> Result<Map> {
    let mut rows: HashMap<i64, Row> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT e.id, e.number, e.title, st.name, st.status_group, st.needs_human, s.name, e.parent_id,
                    e.human_note IS NOT NULL
               FROM entries e
               JOIN statuses st ON st.id = e.status_id
               JOIN sessions s ON s.id = e.session_id
              WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL AND s.deleted_at IS NULL",
        )?;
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
                },
            ))
        })?;
        for item in mapped {
            let (id, row) = item?;
            rows.insert(id, row);
        }
    }
    let mut blocked: HashMap<i64, Vec<i64>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT l.entry_id, t.number FROM links l JOIN entries t ON t.id = l.target_id
              JOIN entries e ON e.id = l.entry_id
              WHERE e.workspace_id = ?1 AND l.kind = 'blocked_by' ORDER BY t.number",
        )?;
        for item in stmt.query_map([workspace.id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })? {
            let (entry, target) = item?;
            blocked.entry(entry).or_default().push(target);
        }
    }
    let mut entry_fog: HashMap<i64, Vec<MapFog>> = HashMap::new();
    let mut session_fog: HashMap<String, Vec<MapFog>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT f.number, f.title, f.entry_id, s.name, f.reason, f.resolution IS NOT NULL
               FROM fog_items f
               JOIN sessions s ON s.id = f.session_id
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
            ))
        })? {
            let (number, title, entry, session, reason, dismissed) = item?;
            let fog = MapFog {
                id: format!("f{number}"),
                title,
                resolution: dismissed.then_some(Resolution::Dismissed),
                reason,
            };
            match entry {
                Some(entry) => entry_fog.entry(entry).or_default().push(fog),
                None => session_fog.entry(session).or_default().push(fog),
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

fn node(
    id: i64,
    rows: &HashMap<i64, Row>,
    children: &HashMap<i64, Vec<i64>>,
    blocked: &HashMap<i64, Vec<i64>>,
    fog: &HashMap<i64, Vec<MapFog>>,
) -> MapNode {
    let row = &rows[&id];
    MapNode {
        id: entry_id(row.number),
        title: row.title.clone(),
        status: row.status.clone(),
        status_group: row.group,
        needs_human: row.needs_human,
        has_human_note: row.has_human_note,
        session: row.session.clone(),
        blocked_by: blocked
            .get(&id)
            .map(|list| list.iter().map(|n| entry_id(*n)).collect())
            .unwrap_or_default(),
        fog: fog.get(&id).cloned().unwrap_or_default(),
        children: children
            .get(&id)
            .map(|list| {
                list.iter()
                    .map(|child| node(*child, rows, children, blocked, fog))
                    .collect()
            })
            .unwrap_or_default(),
    }
}
