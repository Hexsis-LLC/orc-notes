//! The desktop app's overview reads (desktop-app spec FR-004, FR-011, FR-012,
//! FR-015, FR-026, FR-031): workspace cards, Waiting on you across
//! workspaces, a workspace's activity feed, the entries an entry blocks, fog
//! items with their resolutions, and a session's log newest first. They only
//! read, and they live apart from the CLI's write paths.

use crate::entry::{self, EntrySummary, SUMMARY_SELECT, summary_from_row};
use crate::error::Result;
use crate::reference::{Reference, Target};
use crate::removal::entry_removed;
use crate::session;
use crate::version::entry_id;
use crate::workspace::{self, Workspace};
use rusqlite::{Connection, params};
use serde::Serialize;

/// How many items a page of the activity feed or a session's log holds.
pub const PAGE: usize = 100;

/// A workspace on the app's workspace list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkspaceCard {
    #[serde(flatten)]
    pub workspace: Workspace,
    /// Sessions neither closed nor deleted.
    pub open_sessions: i64,
    /// Live entries whose status needs the human.
    pub waiting_on_human: i64,
    pub reference: String,
    /// The names it had before, oldest first, which the app follows to it
    /// (workspace-rename FR-018).
    pub former_names: Vec<String>,
}

/// Every workspace, most recently active first; a workspace with no activity
/// sorts by when it was created, newest first (FR-004).
pub fn workspace_cards(conn: &Connection) -> Result<Vec<WorkspaceCard>> {
    let mut cards = workspace::list(conn)?
        .into_iter()
        .map(|workspace| {
            let (open_sessions, waiting_on_human) = conn.query_row(
                "SELECT
                   (SELECT COUNT(*) FROM sessions s
                     WHERE s.workspace_id = ?1 AND s.closed_at IS NULL AND s.deleted_at IS NULL),
                   (SELECT COUNT(*) FROM entries e
                      JOIN statuses st ON st.id = e.status_id
                      JOIN sessions s ON s.id = e.session_id
                     WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL
                       AND s.deleted_at IS NULL AND st.needs_human = 1)",
                [workspace.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let reference = Reference::new(&workspace.name, Target::Workspace).to_string();
            let former_names = workspace::former_names(conn, &workspace)?;
            Ok(WorkspaceCard {
                workspace,
                open_sessions,
                waiting_on_human,
                reference,
                former_names,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    cards.sort_by(|a, b| {
        let (a, b) = (&a.workspace, &b.workspace);
        match (&a.last_activity_at, &b.last_activity_at) {
            (Some(x), Some(y)) => y.cmp(x),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => b.created_at.cmp(&a.created_at),
        }
        .then_with(|| a.name.cmp(&b.name))
    });
    Ok(cards)
}

/// One workspace's entries in Waiting on you.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WaitingGroup {
    pub workspace: String,
    pub entries: Vec<WaitingEntry>,
}

/// An entry in Waiting on you: its summary and when it began waiting
/// (wake-triggers-deadlines FR-029).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WaitingEntry {
    #[serde(flatten)]
    pub summary: EntrySummary,
    /// When it began waiting on the human, as
    /// [`crate::waiting::waiting_since`] gives it.
    pub waiting_since: Option<String>,
    /// When its deadline comes within its workspace's warning, as
    /// [`crate::deadline::near_at`] gives it, so the app can mark it near
    /// while the view stays open.
    pub deadline_near_at: Option<String>,
}

/// Every entry needing the human, across workspaces (FR-015).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Waiting {
    pub total: usize,
    pub workspaces: Vec<WaitingGroup>,
}

/// The live entries whose status needs the human, grouped by workspace, each
/// group most recently changed first, and the group with the most recent
/// change first.
pub fn waiting_on_you(conn: &Connection) -> Result<Waiting> {
    let mut groups = Vec::new();
    for workspace in workspace::list(conn)? {
        let mut stmt = conn.prepare(&format!(
            "{}
              WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL AND s.deleted_at IS NULL
                AND st.needs_human = 1
              ORDER BY (SELECT MAX(v.id) FROM entry_versions v WHERE v.entry_id = e.id) DESC",
            *SUMMARY_SELECT
        ))?;
        let entries = stmt
            .query_map([workspace.id], summary_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .map(|summary| {
                let row = entry::find_row(conn, &workspace, &summary.id)?;
                Ok(WaitingEntry {
                    waiting_since: crate::waiting::waiting_since(conn, row)?,
                    deadline_near_at: crate::deadline::near_at(conn, row)?,
                    summary,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if entries.is_empty() {
            continue;
        }
        let latest: i64 = conn.query_row(
            "SELECT MAX(v.id) FROM entry_versions v
               JOIN entries e ON e.id = v.entry_id
               JOIN statuses st ON st.id = e.status_id
               JOIN sessions s ON s.id = e.session_id
              WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL
                AND s.deleted_at IS NULL AND st.needs_human = 1",
            [workspace.id],
            |row| row.get(0),
        )?;
        groups.push((
            latest,
            WaitingGroup {
                workspace: workspace.name,
                entries,
            },
        ));
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.0));
    let workspaces: Vec<WaitingGroup> = groups.into_iter().map(|(_, group)| group).collect();
    Ok(Waiting {
        total: workspaces.iter().map(|g| g.entries.len()).sum(),
        workspaces,
    })
}

/// One version written in a workspace, on its activity feed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActivityItem {
    pub version_id: i64,
    pub entry: String,
    /// The entry's title now.
    pub title: String,
    pub version: i64,
    /// The session that wrote the version.
    pub session: String,
    pub written_at: String,
    pub changed: Vec<String>,
}

/// A page of the activity feed and the cursor for the next, older one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActivityPage {
    pub items: Vec<ActivityItem>,
    pub next_before: Option<i64>,
}

/// The versions written in a workspace, newest first, [`PAGE`] at a time:
/// those older than the version ID `before`, and only `session`'s when it's
/// given. Deleted sessions' versions are left out (FR-011), and those of
/// entries removed for good.
pub fn activity(
    conn: &Connection,
    workspace: &Workspace,
    session: Option<&str>,
    before: Option<i64>,
) -> Result<ActivityPage> {
    let session_row = session
        .map(|name| session::find(conn, workspace, name).map(|found| found.id))
        .transpose()?;
    let mut stmt = conn.prepare(concat!(
        "SELECT v.id, e.number, e.title, v.version, s.name, v.written_at, v.changed
           FROM entry_versions v
           JOIN entries e ON e.id = v.entry_id
           JOIN sessions s ON s.id = v.session_id
          WHERE e.workspace_id = ?1 AND s.deleted_at IS NULL
            AND (?2 IS NULL OR v.session_id = ?2) AND (?3 IS NULL OR v.id < ?3)
            AND (e.deleted_at IS NULL OR NOT ",
        entry_removed!(),
        ")
          ORDER BY v.id DESC LIMIT ?4",
    ))?;
    let mut items = stmt
        .query_map(
            params![workspace.id, session_row, before, PAGE as i64 + 1],
            |row| {
                let changed: String = row.get(6)?;
                Ok(ActivityItem {
                    version_id: row.get(0)?,
                    entry: entry_id(row.get(1)?),
                    title: row.get(2)?,
                    version: row.get(3)?,
                    session: row.get(4)?,
                    written_at: row.get(5)?,
                    changed: serde_json::from_str(&changed).unwrap_or_default(),
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let next_before = (items.len() > PAGE).then(|| {
        items.truncate(PAGE);
        items[PAGE - 1].version_id
    });
    Ok(ActivityPage { items, next_before })
}

/// The live entries `entry` blocks: those it's a "blocked by" link of, by ID.
pub fn blocks(conn: &Connection, workspace: &Workspace, entry: &str) -> Result<Vec<EntrySummary>> {
    let row = entry::find_row(conn, workspace, entry)?;
    let mut stmt = conn.prepare(&format!(
        "{}
          JOIN links l ON l.entry_id = e.id AND l.kind = 'blocked_by'
          WHERE l.target_id = ?1 AND e.deleted_at IS NULL AND s.deleted_at IS NULL
          ORDER BY e.number",
        *SUMMARY_SELECT
    ))?;
    let entries = stmt
        .query_map([row], summary_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(entries)
}

/// A fog item with its whole resolution, as the app shows it (FR-026).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FogView {
    pub id: String,
    pub title: String,
    pub session: String,
    pub entry: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// `None` while the fog item is open, else `promoted` or `dismissed`.
    pub resolution: Option<String>,
    pub resolved_at: Option<String>,
    /// A dismissal's reason.
    pub reason: Option<String>,
    pub promoted_entry: Option<String>,
}

/// Every fog item in a workspace, open and resolved, of sessions that
/// aren't deleted, by number. The app hides dismissed ones unless asked.
pub fn fog_items(conn: &Connection, workspace: &Workspace) -> Result<Vec<FogView>> {
    let mut stmt = conn.prepare(
        "SELECT f.number, f.title, s.name, e.number, f.created_at, f.updated_at,
                f.resolution, f.resolved_at, f.reason, p.number
           FROM fog_items f
           JOIN sessions s ON s.id = f.session_id
           LEFT JOIN entries e ON e.id = f.entry_id
           LEFT JOIN entries p ON p.id = f.promoted_entry_id
          WHERE f.workspace_id = ?1 AND s.deleted_at IS NULL
          ORDER BY f.number",
    )?;
    let items = stmt
        .query_map([workspace.id], |row| {
            Ok(FogView {
                id: format!("f{}", row.get::<_, i64>(0)?),
                title: row.get(1)?,
                session: row.get(2)?,
                entry: row.get::<_, Option<i64>>(3)?.map(entry_id),
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
                resolution: row.get(6)?,
                resolved_at: row.get(7)?,
                reason: row.get(8)?,
                promoted_entry: row.get::<_, Option<i64>>(9)?.map(entry_id),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(items)
}

/// One line of a session's log, as the app's Log tab shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogLineView {
    /// The line's row, the cursor for the next page.
    pub row: i64,
    pub text: String,
    pub written_at: String,
    /// The entries the line names, by ID.
    pub entries: Vec<String>,
}

/// A page of a session's log and the cursor for the next, older one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionLogPage {
    pub lines: Vec<LogLineView>,
    pub next_before: Option<i64>,
    /// On the last page, the time up to which older lines may have been
    /// removed, or `None` when none can be (prune-old-work FR-019).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed_before: Option<String>,
}

/// A session's log lines, newest first, [`PAGE`] at a time: those older
/// than the row `before` (FR-031, AC-043).
pub fn session_log(
    conn: &Connection,
    workspace: &Workspace,
    session: &str,
    before: Option<i64>,
) -> Result<SessionLogPage> {
    let session = session::find(conn, workspace, session)?;
    let mut stmt = conn.prepare(
        "SELECT l.id, l.text, l.written_at FROM log_lines l
          WHERE l.session_id = ?1 AND (?2 IS NULL OR l.id < ?2)
          ORDER BY l.id DESC LIMIT ?3",
    )?;
    let rows = stmt
        .query_map(params![session.id, before, PAGE as i64 + 1], |row| {
            Ok((row.get::<_, i64>(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<Vec<(i64, String, String)>>>()?;
    let mut named = conn.prepare(
        "SELECT e.number FROM log_line_entries le JOIN entries e ON e.id = le.entry_id
          WHERE le.log_line_id = ?1 ORDER BY e.number",
    )?;
    let mut lines = rows
        .into_iter()
        .map(|(row, text, written_at)| {
            let entries = named
                .query_map([row], |r| r.get::<_, i64>(0))?
                .map(|number| number.map(entry_id))
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(LogLineView {
                row,
                text,
                written_at,
                entries,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let next_before = (lines.len() > PAGE).then(|| {
        lines.truncate(PAGE);
        lines[PAGE - 1].row
    });
    let removed_before = match next_before {
        None => crate::removal::log_removed_before(conn, workspace.id, Some(session.id))?,
        Some(_) => None,
    };
    Ok(SessionLogPage {
        lines,
        next_before,
        removed_before,
    })
}
