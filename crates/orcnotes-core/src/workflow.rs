//! Workflows: the statuses an entry can be in and the transitions between
//! them, defined and reshaped by agents (spec FR-012 to FR-014).
//!
//! Every change runs inside the caller's transaction, records itself in the
//! workflow's history, and writes a new version for every entry it affects.

use crate::clock;
use crate::entry::{ensure_finish_checks_all, ensure_reopened_not_under_finished, finished_rows};
use crate::error::{Error, ErrorCode, Result};
use crate::note_shape;
use crate::renamed::{advised_for_listed, advised_span, code_span};
use crate::session::Session;
use crate::types::{
    HumanNote, Reason, StalenessRule, StatusGroup, blank_note_message, validate_name,
};
use crate::version;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};

/// A workflow with its statuses and transitions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Workflow {
    #[serde(skip)]
    pub id: i64,
    pub name: String,
    pub statuses: Vec<Status>,
    pub transitions: Vec<Transition>,
}

/// One status of a workflow.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Status {
    #[serde(skip)]
    pub id: i64,
    pub name: String,
    pub group: StatusGroup,
    pub needs_human: bool,
    /// Moving an entry into it needs a reason (spec FR-024).
    pub requires_reason: bool,
    /// Its check-within staleness rule: an entry left in it longer than
    /// this since its latest version is overdue (spec FR-038, FR-039).
    /// Shown as a duration such as `1d`, or null when it has none.
    pub check_within: Option<StalenessRule>,
}

/// One transition. A `from` of `None` means from any status.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Transition {
    #[serde(skip)]
    pub id: i64,
    pub from: Option<String>,
    pub to: String,
    /// Moving an entry along it needs a reason (spec FR-024).
    pub requires_reason: bool,
}

/// Of `statuses` (each name with its group, in order), the unfinished ones
/// with no path along `transitions` (each `from`, `None` for any status, and
/// `to`) to a done-group status, in order (spec FR-036).
pub(crate) fn stranded<'a>(
    statuses: &[(&'a str, StatusGroup)],
    transitions: &[(Option<&str>, &str)],
) -> Vec<&'a str> {
    let mut reaches: Vec<&str> = statuses
        .iter()
        .filter(|(_, group)| *group == StatusGroup::Done)
        .map(|(name, _)| *name)
        .collect();
    loop {
        let before = reaches.len();
        for (from, to) in transitions {
            if !reaches.contains(to) {
                continue;
            }
            let sources: Vec<&str> = match from {
                Some(from) => vec![*from],
                None => statuses.iter().map(|(name, _)| *name).collect(),
            };
            for source in sources {
                if !reaches.contains(&source) {
                    reaches.push(source);
                }
            }
        }
        if reaches.len() == before {
            break;
        }
    }
    statuses
        .iter()
        .filter(|(name, _)| !reaches.contains(name))
        .map(|(name, _)| *name)
        .collect()
}

impl Workflow {
    /// Finds a status by its exact name, including case. A name that differs
    /// only in case is refused with `STATUS_NOT_FOUND`, naming the stored
    /// spelling in the message and `details.did_you_mean` (spec FR-034).
    pub fn status(&self, name: &str) -> Result<&Status> {
        if let Some(found) = self.statuses.iter().find(|status| status.name == name) {
            return Ok(found);
        }
        Err(match self.status_ignoring_case(name) {
            Some(stored) => Error::new(
                ErrorCode::StatusNotFound,
                format!(
                    "the workflow '{}' has no status '{name}'; names match exactly, including case: did you mean '{}'?",
                    self.name, stored.name
                ),
            )
            .with_details(json!({
                "workflow": self.name,
                "status": name,
                "did_you_mean": stored.name,
            })),
            None => Error::new(
                ErrorCode::StatusNotFound,
                format!(
                    "the workflow '{}' has no status '{name}'; its statuses are {}",
                    self.name,
                    self.status_names().join(", ")
                ),
            ),
        })
    }

    /// The status whose name matches `name` ignoring case, which a new or
    /// renamed status may not share: names are unique regardless of case
    /// (ADR 0002).
    pub fn status_ignoring_case(&self, name: &str) -> Option<&Status> {
        self.statuses
            .iter()
            .find(|status| status.name.eq_ignore_ascii_case(name))
    }

    /// The workflow's first status.
    pub fn first_status(&self) -> Result<&Status> {
        self.statuses.first().ok_or_else(|| {
            Error::new(
                ErrorCode::StatusNotFound,
                format!(
                    "the workflow '{}' has no statuses yet; add one first",
                    self.name
                ),
            )
        })
    }

    /// The names of its statuses, in order.
    pub fn status_names(&self) -> Vec<String> {
        self.statuses
            .iter()
            .map(|status| status.name.clone())
            .collect()
    }

    /// The statuses an entry in `from` may move to, in status order.
    pub fn allowed_from(&self, from: &str) -> Vec<String> {
        self.statuses
            .iter()
            .filter(|target| target.name != from)
            .filter(|target| {
                self.transitions.iter().any(|transition| {
                    transition.to == target.name
                        && transition
                            .from
                            .as_deref()
                            .is_none_or(|source| source == from)
                })
            })
            .map(|status| status.name.clone())
            .collect()
    }

    /// The transition a move from `from` to `to` uses: the one from `from`
    /// itself when there is one, else the one from any status.
    pub fn transition_used(&self, from: &str, to: &str) -> Option<&Transition> {
        let leads_to = |transition: &&Transition| transition.to == to;
        self.transitions
            .iter()
            .filter(leads_to)
            .find(|transition| transition.from.as_deref() == Some(from))
            .or_else(|| {
                self.transitions
                    .iter()
                    .filter(leads_to)
                    .find(|transition| transition.from.is_none())
            })
    }

    /// The unfinished statuses with no path along transitions to a
    /// done-group status, in status order. A transition from any status
    /// leads to its target from every status (spec FR-036).
    pub fn stranded(&self) -> Vec<&str> {
        let statuses: Vec<(&str, StatusGroup)> = self
            .statuses
            .iter()
            .map(|status| (status.name.as_str(), status.group))
            .collect();
        let transitions: Vec<(Option<&str>, &str)> = self
            .transitions
            .iter()
            .map(|transition| (transition.from.as_deref(), transition.to.as_str()))
            .collect();
        stranded(&statuses, &transitions)
    }

    /// The shortest path of moves its transitions allow from `from` to
    /// `to`, as the statuses from `from` to `to` inclusive, or `None` when
    /// they reach `to` from `from` by no path; ties go to the earlier
    /// statuses (agent-friction FR-010). The path never passes through a
    /// done-group status, which would finish the entry on the way, or one
    /// that needs the human, which would show it as waiting on the person
    /// (review round 1 of #223, M3).
    pub fn shortest_path(&self, from: &str, to: &str) -> Option<Vec<String>> {
        let passable = |name: &str| {
            name == to
                || self.statuses.iter().any(|status| {
                    status.name == name && status.group != StatusGroup::Done && !status.needs_human
                })
        };
        let mut came_from: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        let mut queue = std::collections::VecDeque::from([from.to_owned()]);
        while let Some(at) = queue.pop_front() {
            if at == to {
                let mut path = vec![at];
                while let Some(previous) = came_from.get(path.last().unwrap()) {
                    path.push(previous.clone());
                }
                path.reverse();
                return Some(path);
            }
            for next in self.allowed_from(&at) {
                if next != from && !came_from.contains_key(&next) && passable(&next) {
                    came_from.insert(next.clone(), at.clone());
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// Whether a move from `from` to `to` needs a reason: the target status
    /// requires one, or the transition the move uses does.
    pub fn move_requires_reason(&self, from: &str, to: &str) -> bool {
        let status = self
            .statuses
            .iter()
            .find(|status| status.name == to)
            .is_some_and(|status| status.requires_reason);
        status
            || self
                .transition_used(from, to)
                .is_some_and(|transition| transition.requires_reason)
    }
}

/// A stored staleness rule in seconds as a rule; the schema allows only
/// null or a number above zero.
pub(crate) fn stored_rule(secs: Option<i64>) -> Option<StalenessRule> {
    secs.and_then(|secs| StalenessRule::from_secs(secs).ok())
}

/// Refuses a check-within rule on a done-group status: its entries are
/// finished, so none of them can be overdue (spec FR-038).
fn rule_on_done(workflow: &Workflow, status: &str, rule: StalenessRule) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "'{status}' of '{}' is in the done group, whose entries are finished and can't go stale, so it can't have a check-within rule ({rule}); put the rule on an unfinished status",
            workflow.name
        ),
    )
    .with_details(json!({"workflow": workflow.name, "status": status, "check_within": rule}))
}

fn load(conn: &Connection, id: i64, name: String) -> Result<Workflow> {
    let statuses = {
        let mut stmt = conn.prepare_cached(
            "SELECT id, name, status_group, needs_human, requires_reason, check_within_secs
               FROM statuses WHERE workflow_id = ?1 ORDER BY position, id",
        )?;
        stmt.query_map([id], |row| {
            let group: String = row.get(2)?;
            Ok(Status {
                id: row.get(0)?,
                name: row.get(1)?,
                group: group.parse().unwrap_or(StatusGroup::Todo),
                needs_human: row.get(3)?,
                requires_reason: row.get(4)?,
                check_within: stored_rule(row.get(5)?),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };
    let transitions = {
        let mut stmt = conn.prepare_cached(
            "SELECT t.id, f.name, s.name, t.requires_reason FROM transitions t
               LEFT JOIN statuses f ON f.id = t.from_status_id
               JOIN statuses s ON s.id = t.to_status_id
              WHERE t.workflow_id = ?1 ORDER BY t.id",
        )?;
        stmt.query_map([id], |row| {
            Ok(Transition {
                id: row.get(0)?,
                from: row.get(1)?,
                to: row.get(2)?,
                requires_reason: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };
    Ok(Workflow {
        id,
        name,
        statuses,
        transitions,
    })
}

/// Lists the workspace's workflows in the order they were created.
pub fn list(conn: &Connection, workspace: &Workspace) -> Result<Vec<Workflow>> {
    let rows: Vec<(i64, String)> = {
        let mut stmt =
            conn.prepare("SELECT id, name FROM workflows WHERE workspace_id = ?1 ORDER BY id")?;
        stmt.query_map([workspace.id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    rows.into_iter()
        .map(|(id, name)| load(conn, id, name))
        .collect()
}

/// Finds a workflow by its exact name, including case. A name that differs
/// only in case is refused with `WORKFLOW_NOT_FOUND`, naming the stored
/// spelling in the message and `details.did_you_mean` (spec FR-034).
pub fn get(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Workflow> {
    let row: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, name FROM workflows WHERE workspace_id = ?1 AND name = ?2",
            params![workspace.id, name],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((id, name)) = row {
        return load(conn, id, name);
    }
    Err(match find_ignoring_case(conn, workspace, name)? {
        Some(stored) => Error::new(
            ErrorCode::WorkflowNotFound,
            format!(
                "no workflow is named '{name}'; names match exactly, including case: did you mean '{}'?",
                stored.name
            ),
        )
        .with_details(json!({"workflow": name, "did_you_mean": stored.name})),
        None => Error::new(
            ErrorCode::WorkflowNotFound,
            format!(
                "no workflow is named '{name}'; run {}",
                advised_span("orcnotes workflow list", &[])
            ),
        ),
    })
}

/// The workflow whose name matches `name` ignoring case, which a new or
/// renamed workflow may not share: names are unique regardless of case
/// (ADR 0002).
pub fn find_ignoring_case(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
) -> Result<Option<Workflow>> {
    let row: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, name FROM workflows WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE",
            params![workspace.id, name],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    row.map(|(id, name)| load(conn, id, name)).transpose()
}

/// Refuses a status name no workflow of the workspace has exactly, as a
/// status filter without a workflow names (spec FR-031). A name that some
/// workflow has in another case names the stored spelling (spec FR-034).
pub fn ensure_status_exists(conn: &Connection, workspace: &Workspace, name: &str) -> Result<()> {
    let workflows = list(conn, workspace)?;
    if workflows
        .iter()
        .any(|workflow| workflow.status(name).is_ok())
    {
        return Ok(());
    }
    let stored = workflows
        .iter()
        .find_map(|workflow| workflow.status_ignoring_case(name));
    Err(match stored {
        Some(stored) => Error::new(
            ErrorCode::StatusNotFound,
            format!(
                "no workflow has a status named '{name}'; names match exactly, including case: did you mean '{}'?",
                stored.name
            ),
        )
        .with_details(json!({"status": name, "did_you_mean": stored.name})),
        None => Error::new(
            ErrorCode::StatusNotFound,
            format!(
                "no workflow has a status named '{name}'; run {} to see each workflow's statuses",
                advised_span("orcnotes workflow list", &[])
            ),
        )
        .with_details(json!({"status": name})),
    })
}

/// Loads a workflow by its row ID.
pub fn get_by_id(conn: &Connection, id: i64) -> Result<Workflow> {
    let name: String = conn.query_row("SELECT name FROM workflows WHERE id = ?1", [id], |row| {
        row.get(0)
    })?;
    load(conn, id, name)
}

/// The global IDs of the rows a workflow change touches, by the field of
/// the change that names each: `rows` gives each field's table and row ID,
/// none for a field the change leaves out. A history row records them as
/// `ids` beside the names, since another row may hold a name later
/// ([ADR 0030](../../../docs/adr/0030-workflow-changes-name-rows-by-global-id.md)).
fn ids(conn: &Connection, rows: &[(&str, &str, Option<i64>)]) -> Result<Value> {
    let mut found = serde_json::Map::new();
    for (field, table, id) in rows {
        let Some(id) = id else {
            continue;
        };
        let gid: Option<String> = conn
            .query_row(
                &format!("SELECT gid FROM {table} WHERE id = ?1"),
                [id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        if let Some(gid) = gid {
            found.insert((*field).to_owned(), Value::from(gid));
        }
    }
    Ok(Value::Object(found))
}

/// `ids` with `transitions`, the global IDs of the transitions `removed`
/// that a status's removal or merge takes away with it
/// ([ADR 0030](../../../docs/adr/0030-workflow-changes-name-rows-by-global-id.md)).
fn with_transitions(conn: &Connection, mut ids: Value, removed: &[i64]) -> Result<Value> {
    let mut gids = Vec::new();
    for id in removed {
        let gid: Option<String> = conn
            .query_row("SELECT gid FROM transitions WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .flatten();
        gids.extend(gid.map(Value::from));
    }
    if let Some(fields) = ids.as_object_mut() {
        fields.insert("transitions".to_owned(), Value::Array(gids));
    }
    Ok(ids)
}

/// `ids` with `statuses`, the global IDs of the statuses `workflow`'s
/// delete takes away with it, so an operation that names one of them alone,
/// as an entry's move to a status does, is refused saying what took it
/// away ([`removal_of`]).
fn with_statuses(conn: &Connection, mut ids: Value, workflow: &Workflow) -> Result<Value> {
    let mut stmt = conn.prepare(
        "SELECT gid FROM statuses WHERE workflow_id = ?1 AND gid IS NOT NULL ORDER BY position, id",
    )?;
    let gids = stmt
        .query_map([workflow.id], |row| row.get::<_, String>(0))?
        .map(|gid| gid.map(Value::from))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if let Some(fields) = ids.as_object_mut() {
        fields.insert("statuses".to_owned(), Value::Array(gids));
    }
    Ok(ids)
}

/// What took a workflow or status away for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    /// `WORKFLOW_NOT_FOUND` or `STATUS_NOT_FOUND`: which of the two went.
    pub code: ErrorCode,
    /// The row and what took it away, to follow a verb: "the status 'held'
    /// of the workflow 'side', which was merged into 'open'".
    pub what: String,
}

/// What took away the workflow or status with the global ID `gid`, from
/// the workflow history here: a workflow's delete, which takes its statuses
/// too, or a status's removal or merge. None for a row that's here, and for
/// one no history row's `ids` name, such as one this machine hasn't
/// received.
pub fn removal_of(conn: &Connection, gid: &str) -> Result<Option<Removal>> {
    let here: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM workflows WHERE gid = ?1)
             OR EXISTS (SELECT 1 FROM statuses WHERE gid = ?1)",
        [gid],
        |row| row.get(0),
    )?;
    if here {
        return Ok(None);
    }
    let mut stmt = conn.prepare(
        "SELECT workflow_name, change FROM workflow_changes
          WHERE instr(change, ?1) > 0 ORDER BY id DESC",
    )?;
    let rows = stmt
        .query_map([gid], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (workflow, text) in rows {
        let Ok(change) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let text_of = |field: &str| change.get(field).and_then(Value::as_str);
        let id_is = |field: &str| change["ids"][field].as_str() == Some(gid);
        let (code, what) = match text_of("action") {
            Some("delete") if id_is("workflow") => (
                ErrorCode::WorkflowNotFound,
                format!("the workflow '{workflow}', which was deleted"),
            ),
            Some("delete")
                if change["ids"]["statuses"]
                    .as_array()
                    .is_some_and(|gids| gids.iter().any(|status| status.as_str() == Some(gid))) =>
            {
                (
                    ErrorCode::StatusNotFound,
                    format!("a status that was deleted with its workflow '{workflow}'"),
                )
            }
            Some("remove_status") if id_is("status") => (
                ErrorCode::StatusNotFound,
                format!(
                    "the status '{}' of the workflow '{workflow}', which was removed{}",
                    text_of("status").unwrap_or("?"),
                    match text_of("move_to") {
                        Some(to) => format!(", its entries moved to '{to}'"),
                        None => String::new(),
                    }
                ),
            ),
            Some("merge_status") if id_is("from") => (
                ErrorCode::StatusNotFound,
                format!(
                    "the status '{}' of the workflow '{workflow}', which was merged into '{}'",
                    text_of("from").unwrap_or("?"),
                    text_of("into").unwrap_or("?")
                ),
            ),
            _ => continue,
        };
        return Ok(Some(Removal { code, what }));
    }
    Ok(None)
}

/// A workflow change's text without the global IDs of the rows it touches,
/// which its history row records for sync alone, so what a person or agent
/// reads of it is as before
/// ([ADR 0030](../../../docs/adr/0030-workflow-changes-name-rows-by-global-id.md)).
pub fn without_ids(text: String) -> String {
    match serde_json::from_str::<Value>(&text) {
        Ok(mut change) if change.get("ids").is_some() => {
            if let Some(fields) = change.as_object_mut() {
                fields.remove("ids");
            }
            change.to_string()
        }
        _ => text,
    }
}

/// `change` with the global IDs `ids` found of the rows it touches.
fn with_ids(mut change: Value, ids: Value) -> Value {
    if let Some(fields) = change.as_object_mut() {
        fields.insert("ids".to_owned(), ids);
    }
    change
}

/// Schema 15's backfill: gives each history row of a workflow that still
/// stands, written before workflow changes recorded `ids`, the global IDs
/// of the workflow and of the statuses it names that resolve unambiguously.
/// Each workflow's changes are walked back from its statuses now, newest
/// first, in the order this database applied them: a rename moves a
/// status's ID back to its old name, and a status's addition, or its
/// removal or merge, leaves its name naming no row known before it. A name
/// it can't resolve stays without an ID, and so do the rows of a deleted
/// workflow and every transition ([ADR 0030](../../../docs/adr/0030-workflow-changes-name-rows-by-global-id.md)).
pub(crate) fn backfill_change_ids(conn: &Connection) -> Result<()> {
    let workflows: Vec<(i64, Option<String>)> = {
        let mut stmt = conn.prepare("SELECT id, gid FROM workflows ORDER BY id")?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let gid_of: std::collections::HashMap<i64, Option<String>> =
        workflows.iter().cloned().collect();
    // Every workflow's changes, oldest first, from one scan of the history,
    // which has no index by workflow (issue #280).
    let mut history: std::collections::HashMap<i64, Vec<(i64, String, String)>> =
        std::collections::HashMap::new();
    // A move of entries between workflows is recorded on both, the same
    // change twice in a row: each copy by its row, with the workflow holding
    // it and its text.
    let mut moves: std::collections::HashMap<i64, (i64, String)> = std::collections::HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, workflow_id, change, workflow_name FROM workflow_changes
              WHERE workflow_id IS NOT NULL ORDER BY id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let (id, workflow, text): (i64, i64, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
            if serde_json::from_str::<Value>(&text).is_ok_and(|change| {
                change.get("action").and_then(Value::as_str) == Some("move_entries")
            }) {
                moves.insert(id, (workflow, text.clone()));
            }
            history
                .entry(workflow)
                .or_default()
                .push((id, text, row.get(3)?));
        }
    }
    let mut update = conn.prepare("UPDATE workflow_changes SET change = ?2 WHERE id = ?1")?;
    for (workflow, workflow_gid) in workflows {
        // Each status name of the workflow, folded as the statuses' unique
        // index folds it, ASCII letters only (`COLLATE NOCASE`), and the
        // global ID of the row it names as of the change being walked; none
        // when that can't be known. `Ärger` and `ärger` are two statuses.
        let mut names: std::collections::HashMap<String, Option<String>> = {
            let mut stmt = conn.prepare("SELECT name, gid FROM statuses WHERE workflow_id = ?1")?;
            stmt.query_map([workflow], |row| {
                Ok((row.get::<_, String>(0)?.to_ascii_lowercase(), row.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        let rows = history.remove(&workflow).unwrap_or_default();
        for (id, text, workflow_name) in rows.into_iter().rev() {
            let Ok(mut change) = serde_json::from_str::<Value>(&text) else {
                names.values_mut().for_each(|gid| *gid = None);
                continue;
            };
            let name = |field: &str| {
                change
                    .get(field)
                    .and_then(Value::as_str)
                    .map(str::to_ascii_lowercase)
            };
            let mut found = serde_json::Map::new();
            if let Some(gid) = &workflow_gid {
                found.insert("workflow".to_owned(), Value::from(gid.clone()));
            }
            let resolve = |field: &str, found: &mut serde_json::Map<String, Value>| {
                if let Some(gid) = name(field).and_then(|name| names.get(&name).cloned().flatten())
                {
                    found.insert(field.to_owned(), Value::from(gid));
                }
            };
            match change.get("action").and_then(Value::as_str) {
                Some("rename_status") => {
                    let gid = name("to").and_then(|to| names.get(&to).cloned().flatten());
                    if let Some(gid) = &gid {
                        found.insert("status".to_owned(), Value::from(gid.clone()));
                    }
                    if let Some(to) = name("to") {
                        names.insert(to, None);
                    }
                    if let Some(from) = name("from") {
                        names.insert(from, gid);
                    }
                }
                Some("add_status") => {
                    if let Some(gid) = name("status").and_then(|n| names.get(&n).cloned().flatten())
                    {
                        found.insert("status".to_owned(), Value::from(gid));
                    }
                    if let Some(status) = name("status") {
                        names.insert(status, None);
                    }
                }
                Some("set_status") => {
                    if let Some(gid) = name("status").and_then(|n| names.get(&n).cloned().flatten())
                    {
                        found.insert("status".to_owned(), Value::from(gid));
                    }
                }
                Some("remove_status") => {
                    resolve("move_to", &mut found);
                    if let Some(status) = name("status") {
                        names.insert(status, None);
                    }
                }
                Some("merge_status") => {
                    resolve("into", &mut found);
                    if let Some(from) = name("from") {
                        names.insert(from, None);
                    }
                }
                Some("add_transition" | "set_transition" | "remove_transition") => {
                    resolve("from", &mut found);
                    resolve("to", &mut found);
                }
                Some("create") => names.clear(),
                Some("move_entries") => {
                    // As schema 15 records it, on both copies: `workflow` and
                    // `from` the source, `to_workflow` and `to` the target.
                    let end = |side: &str, field: &str| {
                        change
                            .get(side)
                            .and_then(|end| end.get(field))
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    };
                    let (source, target) = (end("from", "workflow"), end("to", "workflow"));
                    let within = source == target;
                    let is_source = within || source.as_deref() == Some(workflow_name.as_str());
                    // The other copy: the same change, next to this one, in
                    // the other workflow.
                    let twin = [id - 1, id + 1]
                        .iter()
                        .filter_map(|other| moves.get(other))
                        .find(|(held_by, held)| *held_by != workflow && *held == text)
                        .and_then(|(held_by, _)| gid_of.get(held_by).cloned().flatten());
                    let status = |side: &str| {
                        end(side, "status")
                            .map(|name| name.to_ascii_lowercase())
                            .and_then(|name| names.get(&name).cloned().flatten())
                    };
                    if is_source {
                        let to_workflow = if within { workflow_gid.clone() } else { twin };
                        if let Some(gid) = to_workflow {
                            found.insert("to_workflow".to_owned(), Value::from(gid));
                        }
                        if let Some(gid) = status("from") {
                            found.insert("from".to_owned(), Value::from(gid));
                        }
                        if within && let Some(gid) = status("to") {
                            found.insert("to".to_owned(), Value::from(gid));
                        }
                    } else {
                        found.remove("workflow");
                        if let Some(gid) = twin {
                            found.insert("workflow".to_owned(), Value::from(gid));
                        }
                        if let Some(gid) = &workflow_gid {
                            found.insert("to_workflow".to_owned(), Value::from(gid.clone()));
                        }
                        if let Some(gid) = status("to") {
                            found.insert("to".to_owned(), Value::from(gid));
                        }
                    }
                }
                Some("rename") => {}
                // A change this build doesn't know may have renamed or
                // removed any status: nothing before it resolves.
                _ => names.values_mut().for_each(|gid| *gid = None),
            }
            if change.get("ids").is_none()
                && let Some(fields) = change.as_object_mut()
            {
                fields.insert("ids".to_owned(), Value::Object(found));
                update.execute(params![id, change.to_string()])?;
            }
        }
    }
    Ok(())
}

/// Records a change in the workflow's history, with the reason the agent
/// gave for it, if any.
fn record(
    conn: &Connection,
    workspace: &Workspace,
    workflow: &Workflow,
    session: &Session,
    change: Value,
    reason: Option<&Reason>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO workflow_changes (workspace_id, workflow_id, workflow_name, session_id, change, changed_at, reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            workspace.id,
            workflow.id,
            workflow.name,
            session.id,
            change.to_string(),
            clock::now(),
            reason.map(Reason::as_str)
        ],
    )?;
    Ok(())
}

/// Refuses a workflow change that leaves an entry of a closed session outside
/// the done group: a closed session holds only done entries (spec FR-010).
/// Called after the change and before any version is written, so a refusal
/// rolls the whole change back.
fn ensure_closed_sessions_stay_done(conn: &Connection, workflow_id: i64) -> Result<()> {
    let stranded: Vec<(i64, String, Option<i64>)> = {
        let mut stmt = conn.prepare(
            "SELECT e.number, s.name, CASE WHEN s.deleted_at IS NOT NULL THEN s.id END
               FROM entries e
               JOIN sessions s ON s.id = e.session_id
               JOIN statuses st ON st.id = e.status_id
              WHERE e.workflow_id = ?1 AND e.deleted_at IS NULL
                AND s.closed_at IS NOT NULL AND st.status_group != 'done'
              ORDER BY e.number",
        )?;
        stmt.query_map([workflow_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    if stranded.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = stranded
        .iter()
        .map(|(number, _, _)| version::entry_id(*number))
        .collect();
    let mut sessions: Vec<&str> = stranded
        .iter()
        .map(|(_, session, _)| session.as_str())
        .collect();
    sessions.sort_unstable();
    sessions.dedup();
    let mut deleted_ids: Vec<i64> = stranded.iter().filter_map(|(_, _, id)| *id).collect();
    deleted_ids.sort_unstable();
    deleted_ids.dedup();
    let deleted: Vec<crate::entry::DeletedSession> = deleted_ids
        .into_iter()
        .map(|id| crate::entry::DeletedSession::load(conn, id))
        .collect::<Result<_>>()?;
    let deleted_sessions = crate::entry::deleted_session_details(&deleted);
    // A deleted session is hidden, so reopening it or moving its entries
    // fails until it is restored.
    let advice = if deleted.is_empty() {
        "reopen the session or move those entries first".to_owned()
    } else {
        let names: Vec<&str> = deleted
            .iter()
            .map(|session| session.name.as_str())
            .collect();
        let restores: Vec<String> = deleted
            .iter()
            .map(crate::entry::DeletedSession::restore_command)
            .collect();
        format!(
            "{} is deleted, so run {} first, then reopen the session or move those entries",
            names.join(", "),
            restores.join(" and ")
        )
    };
    Err(Error::new(
        ErrorCode::SessionClosed,
        format!(
            "this change would leave {} unfinished in the closed session {}, which can hold only done entries; {advice}",
            ids.join(", "),
            sessions.join(", ")
        ),
    )
    .with_details(json!({
        "entries": ids,
        "sessions": sessions,
        "deleted_sessions": deleted_sessions,
    })))
}

/// Refuses a change that leaves an unfinished status of the workflow with
/// no path along transitions to a done-group status, naming each such
/// status (spec FR-036). `before` is the workflow as it was before the
/// change; a status already stranded then isn't the change's doing, so it
/// doesn't block the change, and an agent can repair an older workflow one
/// step at a time. Called after the change and before any version.
fn ensure_path_to_done(conn: &Connection, before: &Workflow) -> Result<()> {
    let after = get_by_id(conn, before.id)?;
    let was = before.stranded();
    let stranded: Vec<&str> = after
        .stranded()
        .into_iter()
        .filter(|name| !was.contains(name))
        .collect();
    if stranded.is_empty() {
        return Ok(());
    }
    let done: Vec<&str> = after
        .statuses
        .iter()
        .filter(|status| status.group == StatusGroup::Done)
        .map(|status| status.name.as_str())
        .collect();
    let named = stranded
        .iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let workflow = &after.name;
    let message = match done.first() {
        None => format!(
            "this change would leave {named} with no path to a done-group status, because the workflow '{workflow}' has none; build a workflow in this order: add its done status first ({}), then a transition from any status to it ({}), then its other statuses and their transitions",
            advised_span(
                "orcnotes workflow status add {} <status> --group done",
                &[&workflow]
            ),
            advised_span(
                "orcnotes workflow transition add {} --from any --to <status>",
                &[&workflow]
            )
        ),
        Some(first) => format!(
            "this change would leave {named} with no path along transitions to a done-group status ({}), and every unfinished status needs one; first add a transition that leads on toward one ({}), or one from any status ({}), which also covers a new status before it has transitions of its own",
            done.join(", "),
            code_span(&advised_for_listed(
                "orcnotes workflow transition add {} --from <status> --to <status>",
                &[&workflow],
                "<status>",
                stranded.iter().chain(&done).copied(),
            )),
            advised_span(
                "orcnotes workflow transition add {} --from any --to {}",
                &[&workflow, &first]
            )
        ),
    };
    Err(
        Error::new(ErrorCode::NoPathToDone, message).with_details(json!({
            "workflow": workflow,
            "statuses": stranded,
            "done_statuses": done,
        })),
    )
}

/// Records a change and writes a version, carrying `reason`, for every
/// entry of the workflow it changed.
fn finish(
    conn: &Connection,
    workspace: &Workspace,
    workflow_id: i64,
    session: &Session,
    change: Value,
    reason: Option<&Reason>,
) -> Result<Workflow> {
    let workflow = get_by_id(conn, workflow_id)?;
    record(conn, workspace, &workflow, session, change, reason)?;
    version::sweep_workflow_with(conn, workflow_id, session.id, reason.map(Reason::as_str))?;
    Ok(workflow)
}

/// The rows of every entry whose `column` equals `value`, in row order.
fn entry_rows(conn: &Connection, column: &str, value: i64) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id FROM entries WHERE {column} = ?1 ORDER BY id"
    ))?;
    Ok(stmt
        .query_map([value], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

fn entry_count(conn: &Connection, sql: &str, id: i64) -> Result<i64> {
    Ok(conn.query_row(sql, [id], |row| row.get(0))?)
}

/// How many entries a refusal says are in the way, with how many of them were
/// removed for good, since no list shows those, and the word for them.
fn in_the_way(conn: &Connection, column: &str, value: i64) -> Result<(String, &'static str)> {
    let (entries, removed): (i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE {}) FROM entries e WHERE e.{column} = ?1",
            crate::removal::entry_removed!()
        ),
        [value],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let (noun, them) = match entries {
        1 => ("entry", "it"),
        _ => ("entries", "them"),
    };
    let removed = match removed {
        0 => String::new(),
        1 if entries == 1 => ", removed for good".to_owned(),
        _ if removed == entries => ", all removed for good".to_owned(),
        _ => format!(", {removed} of them removed for good"),
    };
    Ok((format!("{entries} {noun}{removed}"), them))
}

/// A live entry a workflow-level change moved or regrouped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AffectedEntry {
    pub id: String,
    pub title: String,
}

/// A workflow after a change that can move or regroup entries, with each
/// live entry it moved or regrouped (spec FR-035).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntryChange {
    pub workflow: Workflow,
    pub affected: Vec<AffectedEntry>,
}

/// The live entries among `rows`, by entry number.
fn affected_entries(conn: &Connection, rows: &[i64]) -> Result<Vec<AffectedEntry>> {
    let mut stmt = conn.prepare(
        "SELECT number, title FROM entries
          WHERE id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL
          ORDER BY number",
    )?;
    Ok(stmt
        .query_map([serde_json::to_string(rows)?], |r| {
            Ok(AffectedEntry {
                id: version::entry_id(r.get(0)?),
                title: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// Refuses a regroup that would change whether any live entry in `status`
/// is finished: moving a status into or out of the done group would finish
/// or reopen its entries around the finish checks and the transitions
/// (spec FR-035). A regroup of a status with no live entries is allowed.
/// It runs after the change, so a refusal rolls it back, and after the
/// closed-session rule, whose advice is more specific.
fn ensure_regroup_keeps_done(
    conn: &Connection,
    workflow: &Workflow,
    status: &Status,
    group: StatusGroup,
) -> Result<()> {
    if (status.group == StatusGroup::Done) == (group == StatusGroup::Done) {
        return Ok(());
    }
    let affected = affected_entries(conn, &entry_rows(conn, "status_id", status.id)?)?;
    if affected.is_empty() {
        return Ok(());
    }
    let ids: Vec<&str> = affected.iter().map(|entry| entry.id.as_str()).collect();
    let verb = if group == StatusGroup::Done {
        "finish"
    } else {
        "reopen"
    };
    Err(Error::new(
        ErrorCode::RegroupChangesDone,
        format!(
            "regrouping '{}' from {} to {} would {verb} {}, and a regroup can't change whether an entry is finished; move each entry out first, along its transitions ({}, leaving out the next step for a done-group status) or all at once ({}), then regroup",
            status.name,
            status.group.as_str(),
            group.as_str(),
            ids.join(", "),
            advised_span(
                "orcnotes entry status <entry> <status> --next-step <text> --next-by <owner>",
                &[]
            ),
            advised_span(
                "orcnotes workflow move-entries --from {}:{} --to <workflow>:<status> --reason <text>",
                &[&workflow.name, &status.name],
            ),
        ),
    )
    .with_details(json!({
        "workflow": workflow.name,
        "status": status.name,
        "from": status.group,
        "to": group,
        "entries": affected,
    })))
}

/// The human notes for a workflow-level change that puts entries into a
/// status that needs the human: one note per entry, by entry number
/// (spec FR-047).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HumanNotes(Vec<(i64, HumanNote)>);

/// The keyword a transition's `--from` takes for every status (spec
/// FR-034).
pub const ANY: &str = "any";

/// Refuses a status name that isn't a valid name, or that is the transition
/// keyword `any` in any case, with `INVALID_NAME`: such a status could never
/// be a transition's source, and `Any` beside `any` would read as the keyword.
fn validate_status_name(name: &str) -> Result<()> {
    validate_name(name, "status name")?;
    if name.eq_ignore_ascii_case(ANY) {
        return Err(Error::new(
            ErrorCode::InvalidName,
            format!(
                "'{name}' can't be a status name: `{ANY}` is the transition keyword for every status; pick another name"
            ),
        ));
    }
    Ok(())
}

/// A JSON object's members in document order, a repeated key kept each
/// time, so [`HumanNotes::parse`] can refuse it.
struct Members(Vec<(String, Value)>);

impl<'de> serde::Deserialize<'de> for Members {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Members, D::Error> {
        struct MembersVisitor;

        impl<'de> serde::de::Visitor<'de> for MembersVisitor {
            type Value = Members;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Members, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry::<String, Value>()? {
                    members.push(member);
                }
                Ok(Members(members))
            }
        }

        deserializer.deserialize_map(MembersVisitor)
    }
}

impl HumanNotes {
    /// Parses `--human-notes`: a JSON object mapping each entry ID, such as
    /// `"e12"`, to its note. Anything else, an empty object, an ID that
    /// isn't one, a key given twice, a note that isn't text, or a blank note
    /// is refused with `INVALID_INPUT`, and notes that don't follow the shape
    /// [`note_shape`] checks are refused with `HUMAN_NOTE_INVALID`, naming
    /// every such note.
    pub fn parse(text: &str) -> Result<HumanNotes> {
        let invalid = |message: String| Error::new(ErrorCode::InvalidInput, message);
        let value: Value = serde_json::from_str(text).map_err(|error| {
            invalid(format!(
                "the human notes aren't JSON ({error}); write an object mapping each entry ID to its note, such as {{\"e12\": \"...\"}}"
            ))
        })?;
        if !value.is_object() {
            return Err(invalid(
                "the human notes must be a JSON object mapping each entry ID to its note, such as {\"e12\": \"...\"}".to_owned(),
            ));
        }
        // Parsed again member by member: a map keeps only the last value of
        // a repeated key, which would drop a note without saying so.
        let Members(members) = serde_json::from_str(text)
            .map_err(|error| invalid(format!("the human notes aren't a JSON object ({error})")))?;
        if members.is_empty() {
            return Err(invalid(
                "the human notes are an empty object; give a note for each entry the change puts in a status that needs the human, such as {\"e12\": \"...\"}, or drop --human-notes when it puts none there".to_owned(),
            ));
        }
        for (index, (key, _)) in members.iter().enumerate() {
            if members[..index].iter().any(|(seen, _)| seen == key) {
                return Err(invalid(format!(
                    "the human notes give the key \"{key}\" more than once; give each entry one note"
                )));
            }
        }
        let mut notes = Vec::with_capacity(members.len());
        // Every note that doesn't follow the shape, so one refusal names
        // them all.
        let mut misshapen: Vec<(String, note_shape::ShapeProblems)> = Vec::new();
        for (id, note) in members {
            let number = crate::entry::parse_id(&id)?;
            let Value::String(note) = note else {
                return Err(invalid(format!("the human note for {id} must be text")));
            };
            if note.trim().is_empty() {
                return Err(invalid(blank_note_message(&format!(
                    "the human note for {id}"
                ))));
            }
            if notes.iter().any(|(seen, _)| *seen == number) {
                return Err(invalid(format!("the human notes name {id} more than once")));
            }
            match note_shape::check(&note) {
                Some(problems) => misshapen.push((id, problems)),
                None => notes.push((number, HumanNote::new(&note)?)),
            }
        }
        if !misshapen.is_empty() {
            return Err(misshapen_notes_refusal(&misshapen));
        }
        Ok(HumanNotes(notes))
    }

    /// The entry numbers the notes name.
    fn numbers(&self) -> impl Iterator<Item = i64> + '_ {
        self.0.iter().map(|(number, _)| *number)
    }

    fn get(&self, number: i64) -> Option<&HumanNote> {
        self.0
            .iter()
            .find(|(named, _)| *named == number)
            .map(|(_, note)| note)
    }
}

/// The `HUMAN_NOTE_INVALID` refusal of `--human-notes` whose notes for the
/// listed entries don't follow the shape, naming each entry's problems in
/// the message and `details.entries`.
fn misshapen_notes_refusal(misshapen: &[(String, note_shape::ShapeProblems)]) -> Error {
    let ids: Vec<&str> = misshapen.iter().map(|(id, _)| id.as_str()).collect();
    let problems: Vec<String> = misshapen
        .iter()
        .map(|(id, problems)| format!("for {id}, {}", problems.describe()))
        .collect();
    let entries: Vec<Value> = misshapen
        .iter()
        .map(|(id, problems)| {
            let mut item = problems.details();
            item.insert("id".to_owned(), json!(id));
            Value::Object(item)
        })
        .collect();
    let subject = if ids.len() == 1 {
        format!("the human note for {} doesn't", ids[0])
    } else {
        format!("the human notes for {} don't", ids.join(", "))
    };
    note_shape::refusal(
        format!(
            "{subject} follow the required shape: {}",
            problems.join("; ")
        ),
        misshapen
            .iter()
            .any(|(_, problems)| problems.with_headings()),
        json!({ "entries": entries }),
    )
}

/// What a workflow-level change that moves or regroups entries takes beside
/// the change itself. Later rules that apply to the same changes add their
/// inputs here.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChangeOptions<'a> {
    /// The human note for each live entry the change puts into a status that
    /// needs the human.
    pub human_notes: Option<&'a HumanNotes>,
    /// Why the change moves entries, which a status merge, a status removal
    /// or workflow deletion with a target, and moving entries require. It is
    /// kept on the workflow change and on each moved entry's version (spec
    /// FR-037).
    pub reason: Option<&'a Reason>,
}

impl<'a> ChangeOptions<'a> {
    /// Options that carry only a reason.
    pub fn reason(reason: &'a Reason) -> ChangeOptions<'a> {
        ChangeOptions {
            reason: Some(reason),
            ..ChangeOptions::default()
        }
    }

    /// The reason, or `REASON_REQUIRED` naming the command that moves
    /// entries and how to give one (spec FR-037). Called before the change.
    fn required_reason(&self, command: &str) -> Result<&'a Reason> {
        self.reason.ok_or_else(|| {
            Error::new(
                ErrorCode::ReasonRequired,
                format!(
                    "{} moves entries, so it needs a reason, kept on the workflow change and on each moved entry's version; pass --reason <text>",
                    advised_span("orcnotes workflow {+}", &[&command]),
                ),
            )
        })
    }
}

/// Writes the human note of each live entry among `rows`, which the change
/// puts into `status`, a status that needs the human, before any version is
/// written, so each entry's new version carries its note. Refused with
/// `HUMAN_NOTE_REQUIRED`, listing every such entry, without notes, and with
/// `INVALID_INPUT` when the notes leave one out or name an entry the change
/// doesn't put there (spec FR-047). With `needs_human` false, or no live
/// entry among `rows`, the change puts no entry there, so notes given are
/// refused with `INVALID_INPUT`: the flag would do nothing. Every
/// workflow-level change that takes `--human-notes` calls this, whatever it
/// changes.
fn write_human_notes(
    conn: &Connection,
    rows: &[i64],
    status: &str,
    needs_human: bool,
    options: ChangeOptions<'_>,
) -> Result<()> {
    let affected: Vec<(i64, i64, String)> = if needs_human {
        let mut stmt = conn.prepare(
            "SELECT id, number, title FROM entries
              WHERE id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL
              ORDER BY number",
        )?;
        stmt.query_map([serde_json::to_string(rows)?], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    } else {
        Vec::new()
    };
    let ids = |numbers: &[i64]| -> Vec<String> {
        numbers
            .iter()
            .map(|number| version::entry_id(*number))
            .collect()
    };
    let affected_numbers: Vec<i64> = affected.iter().map(|(_, number, _)| *number).collect();
    let Some(notes) = options.human_notes else {
        if affected.is_empty() {
            return Ok(());
        }
        let listed: Vec<Value> = affected
            .iter()
            .map(|(_, number, title)| json!({"id": version::entry_id(*number), "title": title}))
            .collect();
        let named = ids(&affected_numbers).join(", ");
        return Err(Error::new(
            ErrorCode::HumanNoteRequired,
            format!(
                "this change puts {named} in '{status}', which needs the human, so each needs its human note for the person; pass --human-notes <path>, a JSON object mapping each of {named} to its note, each in {}",
                note_shape::rule()
            ),
        )
        .with_details(json!({"status": status, "entries": listed})));
    };
    if affected.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "this change puts no entry in a status that needs the human, so it takes no human notes; drop --human-notes",
        )
        .with_details(json!({
            "status": status,
            "affected": [],
            "unaffected": ids(&notes.numbers().collect::<Vec<_>>()),
        })));
    }
    let mut missing: Vec<i64> = affected_numbers
        .iter()
        .copied()
        .filter(|number| notes.get(*number).is_none())
        .collect();
    missing.sort_unstable();
    let mut extra: Vec<i64> = notes
        .numbers()
        .filter(|number| !affected_numbers.contains(number))
        .collect();
    extra.sort_unstable();
    if !missing.is_empty() || !extra.is_empty() {
        let mut problems = Vec::new();
        if !missing.is_empty() {
            problems.push(format!("leave out {}", ids(&missing).join(", ")));
        }
        if !extra.is_empty() {
            problems.push(format!(
                "name {}, which this change doesn't put in '{status}'",
                ids(&extra).join(", ")
            ));
        }
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "the human notes {}; give a note for exactly {}",
                problems.join(" and "),
                ids(&affected_numbers).join(", ")
            ),
        )
        .with_details(json!({
            "status": status,
            "affected": ids(&affected_numbers),
            "missing": ids(&missing),
            "unaffected": ids(&extra),
        })));
    }
    for (row, number, _) in &affected {
        let note = notes.get(*number).expect("checked above");
        conn.execute(
            "UPDATE entries SET human_note = ?2 WHERE id = ?1",
            params![row, note.as_str()],
        )?;
    }
    Ok(())
}

/// Creates an empty workflow.
pub fn create(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    name: &str,
) -> Result<Workflow> {
    validate_name(name, "workflow name")?;
    if let Some(other) = find_ignoring_case(conn, workspace, name)? {
        return Err(Error::new(
            ErrorCode::WorkflowExists,
            format!(
                "a workflow named '{}' already exists, and names are unique regardless of case",
                other.name
            ),
        ));
    }
    conn.execute(
        "INSERT INTO workflows (workspace_id, name, created_at) VALUES (?1, ?2, ?3)",
        params![workspace.id, name, clock::now()],
    )?;
    let id = conn.last_insert_rowid();
    finish(
        conn,
        workspace,
        id,
        session,
        with_ids(
            json!({"action": "create", "name": name}),
            ids(conn, &[("workflow", "workflows", Some(id))])?,
        ),
        None,
    )
}

/// Renames a workflow.
pub fn rename(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    name: &str,
    new_name: &str,
) -> Result<Workflow> {
    let workflow = get(conn, workspace, name)?;
    validate_name(new_name, "workflow name")?;
    if new_name == workflow.name {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the workflow is already named '{}'; nothing changed",
                workflow.name
            ),
        ));
    }
    if let Some(other) = find_ignoring_case(conn, workspace, new_name)?
        && other.id != workflow.id
    {
        return Err(Error::new(
            ErrorCode::WorkflowExists,
            format!(
                "a workflow named '{}' already exists, and names are unique regardless of case",
                other.name
            ),
        ));
    }
    conn.execute(
        "UPDATE workflows SET name = ?2 WHERE id = ?1",
        params![workflow.id, new_name],
    )?;
    finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "rename", "from": workflow.name, "to": new_name}),
            ids(conn, &[("workflow", "workflows", Some(workflow.id))])?,
        ),
        None,
    )
}

/// Deletes a workflow, first moving its entries to `move_to` (a workflow and
/// one of its statuses), which is required when it has entries. Moving them
/// needs a reason, so a `move_to` is refused here; see [`delete_with`].
pub fn delete(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    name: &str,
    move_to: Option<(&str, &str)>,
) -> Result<Workflow> {
    delete_with(
        conn,
        workspace,
        session,
        name,
        move_to,
        ChangeOptions::default(),
    )
    .map(|changed| changed.workflow)
}

/// [`delete`] with the options a change that moves entries takes, returning
/// the deleted workflow and each live entry it moved. A `move_to` needs
/// `options.reason`, refused with `REASON_REQUIRED` without one.
pub fn delete_with(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    name: &str,
    move_to: Option<(&str, &str)>,
    options: ChangeOptions<'_>,
) -> Result<EntryChange> {
    let workflow = get(conn, workspace, name)?;
    if move_to.is_some() {
        options.required_reason("delete --move-to")?;
    }
    // Resolved even when nothing moves, so `--move-to` always names a
    // status that exists.
    let destination = match move_to {
        Some((target_workflow, target_status)) => {
            let target = get(conn, workspace, target_workflow)?;
            if target.id == workflow.id {
                return Err(Error::new(
                    ErrorCode::InvalidInput,
                    "entries can't move to the workflow being deleted",
                ));
            }
            let status = target.status(target_status)?.clone();
            Some((target, status))
        }
        None => None,
    };
    let entries = entry_count(
        conn,
        "SELECT COUNT(*) FROM entries WHERE workflow_id = ?1",
        workflow.id,
    )?;
    let mut affected = Vec::new();
    if entries > 0 {
        let Some((target, status)) = destination else {
            let (entries, them) = in_the_way(conn, "workflow_id", workflow.id)?;
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the workflow '{}' has {entries}; give --move-to <workflow>:<status> for {them}",
                    workflow.name
                ),
            ));
        };
        let rows = entry_rows(conn, "workflow_id", workflow.id)?;
        write_human_notes(conn, &rows, &status.name, status.needs_human, options)?;
        affected = move_rows(
            conn,
            "workflow_id",
            workflow.id,
            &target,
            status.id,
            session,
            options.reason,
        )?;
    } else {
        write_human_notes(conn, &[], "a status that needs the human", false, options)?;
    }
    record(
        conn,
        workspace,
        &workflow,
        session,
        with_ids(
            json!({"action": "delete", "name": workflow.name}),
            with_statuses(
                conn,
                ids(conn, &[("workflow", "workflows", Some(workflow.id))])?,
                &workflow,
            )?,
        ),
        options.reason,
    )?;
    conn.execute("DELETE FROM workflows WHERE id = ?1", [workflow.id])?;
    Ok(EntryChange { workflow, affected })
}

/// Moves every entry whose `column` equals `value` to a status of `target`,
/// runs the finish checks on each, and writes a version for each, carrying
/// `reason`, returning the live entries it moved.
fn move_rows(
    conn: &Connection,
    column: &str,
    value: i64,
    target: &Workflow,
    status_id: i64,
    session: &Session,
    reason: Option<&Reason>,
) -> Result<Vec<AffectedEntry>> {
    let rows = entry_rows(conn, column, value)?;
    let finished = finished_rows(conn, &rows)?;
    let placed = crate::human_step::placed_rows(conn, &rows)?;
    for row in &rows {
        conn.execute(
            "UPDATE entries SET workflow_id = ?2, status_id = ?3 WHERE id = ?1",
            params![row, target.id, status_id],
        )?;
    }
    ensure_closed_sessions_stay_done(conn, target.id)?;
    ensure_finish_checks_all(conn, &rows)?;
    crate::human_step::ensure_still_placed(conn, &placed)?;
    ensure_reopened_not_under_finished(conn, &finished, session)?;
    let note = version::VersionNote {
        reason: reason.map(Reason::as_str),
        also_changed: &[],
    };
    for row in &rows {
        version::write_version_with(conn, *row, session.id, note)?;
    }
    affected_entries(conn, &rows)
}

/// Options for a new status.
#[derive(Debug, Clone, Default)]
pub struct NewStatus<'a> {
    pub name: &'a str,
    pub group: Option<StatusGroup>,
    pub needs_human: bool,
    /// Moving an entry into it needs a reason.
    pub requires_reason: bool,
    /// Its check-within staleness rule, which a done-group status can't have.
    pub check_within: Option<StalenessRule>,
    /// Place it right after this status; at the end when `None`.
    pub after: Option<&'a str>,
}

/// Adds a status to a workflow.
pub fn add_status(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    new: NewStatus<'_>,
) -> Result<Workflow> {
    let workflow = get(conn, workspace, workflow)?;
    validate_status_name(new.name)?;
    if let Some(other) = workflow.status_ignoring_case(new.name) {
        return Err(Error::new(
            ErrorCode::StatusExists,
            format!(
                "the workflow '{}' already has a status '{}', and names are unique regardless of case",
                workflow.name, other.name
            ),
        ));
    }
    let group = new.group.ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidInput,
            "a new status needs --group todo|in_progress|waiting|done",
        )
    })?;
    if let Some(rule) = new.check_within
        && group == StatusGroup::Done
    {
        return Err(rule_on_done(&workflow, new.name, rule));
    }
    let index = match new.after {
        Some(after) => {
            let after = workflow.status(after)?.name.clone();
            workflow
                .statuses
                .iter()
                .position(|status| status.name == after)
                .unwrap()
                + 1
        }
        None => workflow.statuses.len(),
    };
    let mut order: Vec<Option<i64>> = workflow
        .statuses
        .iter()
        .map(|status| Some(status.id))
        .collect();
    order.insert(index, None);
    conn.execute(
        "INSERT INTO statuses (workflow_id, name, status_group, needs_human, requires_reason, check_within_secs, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            workflow.id,
            new.name,
            group.as_str(),
            new.needs_human,
            new.requires_reason,
            new.check_within.map(StalenessRule::secs),
            index as i64
        ],
    )?;
    let new_id = conn.last_insert_rowid();
    renumber(conn, order.into_iter().map(|id| id.unwrap_or(new_id)))?;
    ensure_path_to_done(conn, &workflow)?;
    finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "add_status", "status": new.name, "group": group, "needs_human": new.needs_human, "requires_reason": new.requires_reason, "check_within": new.check_within}),
            ids(
                conn,
                &[
                    ("workflow", "workflows", Some(workflow.id)),
                    ("status", "statuses", Some(new_id)),
                ],
            )?,
        ),
        None,
    )
}

fn renumber(conn: &Connection, ids: impl Iterator<Item = i64>) -> Result<()> {
    for (position, id) in ids.enumerate() {
        conn.execute(
            "UPDATE statuses SET position = ?2 WHERE id = ?1",
            params![id, position as i64],
        )?;
    }
    Ok(())
}

/// Renames a status.
pub fn rename_status(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    name: &str,
    new_name: &str,
) -> Result<Workflow> {
    let workflow = get(conn, workspace, workflow)?;
    let status = workflow.status(name)?.clone();
    validate_status_name(new_name)?;
    if new_name == status.name {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the status is already named '{}'; nothing changed",
                status.name
            ),
        ));
    }
    if let Some(other) = workflow.status_ignoring_case(new_name)
        && other.id != status.id
    {
        return Err(Error::new(
            ErrorCode::StatusExists,
            format!(
                "the workflow '{}' already has a status '{}', and names are unique regardless of case",
                workflow.name, other.name
            ),
        ));
    }
    conn.execute(
        "UPDATE statuses SET name = ?2 WHERE id = ?1",
        params![status.id, new_name],
    )?;
    finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "rename_status", "from": status.name, "to": new_name}),
            ids(
                conn,
                &[
                    ("workflow", "workflows", Some(workflow.id)),
                    ("status", "statuses", Some(status.id)),
                ],
            )?,
        ),
        None,
    )
}

/// Changes for an existing status.
#[derive(Debug, Clone, Default)]
pub struct StatusChange {
    pub group: Option<StatusGroup>,
    pub needs_human: Option<bool>,
    /// Whether moving an entry into it needs a reason.
    pub requires_reason: Option<bool>,
    /// A new check-within staleness rule.
    pub check_within: Option<StalenessRule>,
    /// Clear its check-within rule; it can't go with `check_within`.
    pub clear_check_within: bool,
    /// Its new 1-based position among the workflow's statuses.
    pub position: Option<usize>,
}

impl StatusChange {
    /// Whether it gives nothing to change.
    fn is_empty(&self) -> bool {
        self.group.is_none()
            && self.needs_human.is_none()
            && self.requires_reason.is_none()
            && self.check_within.is_none()
            && !self.clear_check_within
            && self.position.is_none()
    }

    /// Whether every field it gives already has that value on `status`,
    /// which is at the 1-based `position`.
    fn changes_nothing(&self, status: &Status, position: usize) -> bool {
        self.group.is_none_or(|group| group == status.group)
            && self
                .needs_human
                .is_none_or(|needs_human| needs_human == status.needs_human)
            && self
                .requires_reason
                .is_none_or(|requires_reason| requires_reason == status.requires_reason)
            && self
                .check_within
                .is_none_or(|rule| Some(rule) == status.check_within)
            && (!self.clear_check_within || status.check_within.is_none())
            && self.position.is_none_or(|wanted| wanted == position)
    }

    /// Refuses a change that would leave a check-within rule on a done-group
    /// status: setting one on a status that is or becomes done, or
    /// regrouping a status that has one into the done group without
    /// clearing it in the same change (spec FR-038). Called before the
    /// change, since it reads only the status as it is.
    fn refuse_rule_left_on_done(&self, workflow: &Workflow, status: &Status) -> Result<()> {
        if self.clear_check_within && self.check_within.is_some() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                "give --check-within or --clear-check-within, not both",
            ));
        }
        let group = self.group.unwrap_or(status.group);
        if group != StatusGroup::Done {
            return Ok(());
        }
        if let Some(rule) = self.check_within {
            return Err(rule_on_done(workflow, &status.name, rule));
        }
        match status.check_within {
            Some(rule) if !self.clear_check_within && status.group != StatusGroup::Done => {
                Err(Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "'{}' of '{}' has a check-within rule ({rule}), and a done-group status can't have one, since its entries are finished; clear the rule in the same command with --clear-check-within",
                        status.name, workflow.name
                    ),
                )
                .with_details(json!({
                    "workflow": workflow.name,
                    "status": status.name,
                    "check_within": rule,
                })))
            }
            _ => Ok(()),
        }
    }
}

/// Regroups, marks or unmarks as needing the human, or reorders a status.
pub fn set_status(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    name: &str,
    change: StatusChange,
) -> Result<Workflow> {
    set_status_with(
        conn,
        workspace,
        session,
        workflow,
        name,
        change,
        ChangeOptions::default(),
    )
    .map(|changed| changed.workflow)
}

/// [`set_status`] with the options a change that regroups or marks entries
/// takes, returning each live entry it regrouped or marked. Marking a status
/// that holds live entries as needing the human puts those entries in a
/// status that needs the human, so it needs their human notes. A regroup
/// that would change whether any live entry is finished is refused with
/// `REGROUP_CHANGES_DONE` (spec FR-035). A change that gives nothing to
/// change, or only the values the status already has, is refused with
/// `NO_CHANGE` (spec FR-029).
pub fn set_status_with(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    name: &str,
    change: StatusChange,
    options: ChangeOptions<'_>,
) -> Result<EntryChange> {
    let workflow = get(conn, workspace, workflow)?;
    let status = workflow.status(name)?.clone();
    if change.is_empty() {
        return Err(Error::new(
            ErrorCode::NoChange,
            "nothing changed; give at least one of --group, --needs-human, --not-needs-human, --requires-reason, --not-requires-reason, --check-within, --clear-check-within, or --position",
        ));
    }
    if let Some(position) = change.position
        && (position == 0 || position > workflow.statuses.len())
    {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "--position must be between 1 and {}",
                workflow.statuses.len()
            ),
        ));
    }
    change.refuse_rule_left_on_done(&workflow, &status)?;
    let current = workflow
        .statuses
        .iter()
        .position(|s| s.id == status.id)
        .expect("the status belongs to the workflow")
        + 1;
    if change.changes_nothing(&status, current) {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the status '{}' already has every value given; nothing changed",
                status.name
            ),
        )
        .with_details(json!({"workflow": workflow.name, "status": status})));
    }
    let marks_needs_human = change.needs_human == Some(true) && !status.needs_human;
    let marked = if marks_needs_human {
        entry_rows(conn, "status_id", status.id)?
    } else {
        Vec::new()
    };
    write_human_notes(conn, &marked, &status.name, marks_needs_human, options)?;
    // Its entries change with its group or needs-the-human mark.
    let changes_entries = change.group.is_some_and(|group| group != status.group)
        || change
            .needs_human
            .is_some_and(|needs_human| needs_human != status.needs_human);
    let regrouped = if changes_entries {
        entry_rows(conn, "status_id", status.id)?
    } else {
        Vec::new()
    };
    let placed = crate::human_step::placed_rows(conn, &regrouped)?;
    if let Some(group) = change.group {
        conn.execute(
            "UPDATE statuses SET status_group = ?2 WHERE id = ?1",
            params![status.id, group.as_str()],
        )?;
    }
    if let Some(needs_human) = change.needs_human {
        conn.execute(
            "UPDATE statuses SET needs_human = ?2 WHERE id = ?1",
            params![status.id, needs_human],
        )?;
    }
    if let Some(requires_reason) = change.requires_reason {
        conn.execute(
            "UPDATE statuses SET requires_reason = ?2 WHERE id = ?1",
            params![status.id, requires_reason],
        )?;
    }
    if change.check_within.is_some() || change.clear_check_within {
        conn.execute(
            "UPDATE statuses SET check_within_secs = ?2 WHERE id = ?1",
            params![status.id, change.check_within.map(StalenessRule::secs)],
        )?;
    }
    if let Some(position) = change.position {
        let mut order: Vec<i64> = workflow
            .statuses
            .iter()
            .map(|s| s.id)
            .filter(|id| *id != status.id)
            .collect();
        order.insert(position - 1, status.id);
        renumber(conn, order.into_iter())?;
    }
    if change.group.is_some() {
        ensure_path_to_done(conn, &workflow)?;
    }
    ensure_closed_sessions_stay_done(conn, workflow.id)?;
    if let Some(group) = change.group {
        ensure_regroup_keeps_done(conn, &workflow, &status, group)?;
    }
    ensure_finish_checks_all(conn, &regrouped)?;
    crate::human_step::ensure_still_placed(conn, &placed)?;
    let affected = affected_entries(conn, &regrouped)?;
    let workflow = finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "set_status", "status": status.name, "group": change.group, "needs_human": change.needs_human, "requires_reason": change.requires_reason, "check_within": change.check_within, "clear_check_within": change.clear_check_within, "position": change.position}),
            ids(
                conn,
                &[
                    ("workflow", "workflows", Some(workflow.id)),
                    ("status", "statuses", Some(status.id)),
                ],
            )?,
        ),
        None,
    )?;
    Ok(EntryChange { workflow, affected })
}

/// Merges `from` into `into`: its entries move to `into`, its transitions are
/// redirected to `into`, and `from` is removed. `reason` is kept on the
/// workflow change and on each moved entry's version (spec FR-037).
pub fn merge_status(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    from: &str,
    into: &str,
    reason: &Reason,
) -> Result<Workflow> {
    merge_status_with(
        conn,
        workspace,
        session,
        workflow,
        from,
        into,
        ChangeOptions::reason(reason),
    )
    .map(|changed| changed.workflow)
}

/// [`merge_status`] with the options a change that moves entries takes,
/// returning each live entry it moved. Refused with `REASON_REQUIRED`
/// without `options.reason`.
pub fn merge_status_with(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    from: &str,
    into: &str,
    options: ChangeOptions<'_>,
) -> Result<EntryChange> {
    let workflow = get(conn, workspace, workflow)?;
    let source = workflow.status(from)?.clone();
    let target = workflow.status(into)?.clone();
    if source.id == target.id {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "a status can't merge into itself",
        ));
    }
    // Before the merge removes `source`.
    let merge_ids = ids(
        conn,
        &[
            ("workflow", "workflows", Some(workflow.id)),
            ("from", "statuses", Some(source.id)),
            ("into", "statuses", Some(target.id)),
        ],
    )?;
    let redirected: Vec<i64> = workflow
        .transitions
        .iter()
        .filter(|transition| {
            transition.from.as_deref() == Some(source.name.as_str()) || transition.to == source.name
        })
        .map(|transition| transition.id)
        .collect();
    let merge_ids = with_transitions(conn, merge_ids, &redirected)?;
    let reason = options.required_reason("status merge")?;
    let merged = entry_rows(conn, "status_id", source.id)?;
    let finished = finished_rows(conn, &merged)?;
    let placed = crate::human_step::placed_rows(conn, &merged)?;
    write_human_notes(conn, &merged, &target.name, target.needs_human, options)?;
    conn.execute(
        "UPDATE entries SET status_id = ?2 WHERE status_id = ?1",
        params![source.id, target.id],
    )?;
    let mut kept_marks: Vec<String> = Vec::new();
    // The global IDs of the transitions whose mark the merge kept, beside
    // their names (ADR 0030).
    let mut kept_gids: Vec<Value> = Vec::new();
    // Moving into the merged status needed a reason while the target's
    // doesn't, so each transition redirected into the target carries that
    // mark itself.
    let source_mark = source.requires_reason && !target.requires_reason;
    for transition in &workflow.transitions {
        let from_name = transition.from.as_deref();
        let touches_source =
            from_name.is_some_and(|name| name == source.name) || transition.to == source.name;
        if !touches_source {
            continue;
        }
        let new_from = match from_name {
            Some(name) if name == source.name => Some(target.id),
            Some(name) => Some(workflow.status(name)?.id),
            None => None,
        };
        let new_to = if transition.to == source.name {
            target.id
        } else {
            workflow.status(&transition.to)?.id
        };
        conn.execute("DELETE FROM transitions WHERE id = ?1", [transition.id])?;
        if new_from == Some(new_to) {
            continue;
        }
        let from_status_mark = source_mark && transition.to == source.name;
        let requires_reason = transition.requires_reason || from_status_mark;
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO transitions (workflow_id, from_status_id, to_status_id, requires_reason)
             VALUES (?1, ?2, ?3, ?4)",
            params![workflow.id, new_from, new_to, requires_reason],
        )?;
        // A redirected transition that lands on an existing one keeps the
        // stricter reason mark of the two, and one redirected into the
        // target keeps the merged status's mark, so a merge never drops a
        // reason mark. Each transition whose mark was kept is listed.
        let kept = if inserted == 0 && requires_reason {
            conn.execute(
                "UPDATE transitions SET requires_reason = 1
                  WHERE workflow_id = ?1 AND IFNULL(from_status_id, 0) = IFNULL(?2, 0)
                    AND to_status_id = ?3 AND requires_reason = 0",
                params![workflow.id, new_from, new_to],
            )? > 0
        } else {
            inserted > 0 && from_status_mark && !transition.requires_reason
        };
        if kept {
            let from_label = match from_name {
                Some(name) if name == source.name => target.name.as_str(),
                Some(name) => name,
                None => ANY,
            };
            let to_label = if transition.to == source.name {
                target.name.as_str()
            } else {
                transition.to.as_str()
            };
            let mark = format!("{from_label} -> {to_label}");
            if !kept_marks.contains(&mark) {
                kept_marks.push(mark);
            }
            let gid: Option<String> = conn
                .query_row(
                    "SELECT gid FROM transitions
                      WHERE workflow_id = ?1 AND IFNULL(from_status_id, 0) = IFNULL(?2, 0)
                        AND to_status_id = ?3",
                    params![workflow.id, new_from, new_to],
                    |row| row.get(0),
                )
                .optional()?
                .flatten();
            if let Some(gid) = gid.map(Value::from)
                && !kept_gids.contains(&gid)
            {
                kept_gids.push(gid);
            }
        }
    }
    let mut merge_ids = merge_ids;
    if let Some(fields) = merge_ids.as_object_mut() {
        fields.insert("kept_requires_reason".to_owned(), Value::Array(kept_gids));
    }
    conn.execute("DELETE FROM statuses WHERE id = ?1", [source.id])?;
    let order: Vec<i64> = workflow
        .statuses
        .iter()
        .map(|s| s.id)
        .filter(|id| *id != source.id)
        .collect();
    renumber(conn, order.into_iter())?;
    ensure_path_to_done(conn, &workflow)?;
    ensure_closed_sessions_stay_done(conn, workflow.id)?;
    ensure_finish_checks_all(conn, &merged)?;
    crate::human_step::ensure_still_placed(conn, &placed)?;
    ensure_reopened_not_under_finished(conn, &finished, session)?;
    let affected = affected_entries(conn, &merged)?;
    let workflow = finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "merge_status", "from": source.name, "into": target.name, "kept_requires_reason": kept_marks}),
            merge_ids,
        ),
        Some(reason),
    )?;
    Ok(EntryChange { workflow, affected })
}

/// Removes a status, moving its entries to `move_to` in the same workflow,
/// which is required when it has entries. Its transitions are removed.
/// Moving entries needs a reason, so a `move_to` is refused here; see
/// [`remove_status_with`].
pub fn remove_status(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    name: &str,
    move_to: Option<&str>,
) -> Result<Workflow> {
    remove_status_with(
        conn,
        workspace,
        session,
        workflow,
        name,
        move_to,
        ChangeOptions::default(),
    )
    .map(|changed| changed.workflow)
}

/// [`remove_status`] with the options a change that moves entries takes,
/// returning each live entry it moved. A `move_to` needs `options.reason`,
/// refused with `REASON_REQUIRED` without one.
pub fn remove_status_with(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    name: &str,
    move_to: Option<&str>,
    options: ChangeOptions<'_>,
) -> Result<EntryChange> {
    let workflow = get(conn, workspace, workflow)?;
    let status = workflow.status(name)?.clone();
    if move_to.is_some() {
        options.required_reason("status remove --move-to")?;
    }
    // Resolved even when nothing moves, so `--move-to` always names a
    // status that exists.
    let target = move_to
        .map(|move_to| workflow.status(move_to))
        .transpose()?
        .cloned();
    if target.as_ref().is_some_and(|target| target.id == status.id) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "entries can't move to the status being removed",
        ));
    }
    // Before the removal takes `status` away.
    let remove_ids = ids(
        conn,
        &[
            ("workflow", "workflows", Some(workflow.id)),
            ("status", "statuses", Some(status.id)),
            (
                "move_to",
                "statuses",
                target.as_ref().map(|target| target.id),
            ),
        ],
    )?;
    let going: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT id FROM transitions WHERE from_status_id = ?1 OR to_status_id = ?1 ORDER BY id",
        )?;
        stmt.query_map([status.id], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let remove_ids = with_transitions(conn, remove_ids, &going)?;
    let moved = entry_rows(conn, "status_id", status.id)?;
    let finished = finished_rows(conn, &moved)?;
    let placed = crate::human_step::placed_rows(conn, &moved)?;
    if !moved.is_empty() {
        let Some(target) = target else {
            let (entries, them) = in_the_way(conn, "status_id", status.id)?;
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the status '{}' has {entries}; give --move-to <status> for {them}",
                    status.name
                ),
            ));
        };
        write_human_notes(conn, &moved, &target.name, target.needs_human, options)?;
        conn.execute(
            "UPDATE entries SET status_id = ?2 WHERE status_id = ?1",
            params![status.id, target.id],
        )?;
    } else {
        write_human_notes(conn, &[], &status.name, false, options)?;
    }
    conn.execute(
        "DELETE FROM transitions WHERE from_status_id = ?1 OR to_status_id = ?1",
        [status.id],
    )?;
    conn.execute("DELETE FROM statuses WHERE id = ?1", [status.id])?;
    let order: Vec<i64> = workflow
        .statuses
        .iter()
        .map(|s| s.id)
        .filter(|id| *id != status.id)
        .collect();
    renumber(conn, order.into_iter())?;
    ensure_path_to_done(conn, &workflow)?;
    ensure_closed_sessions_stay_done(conn, workflow.id)?;
    ensure_finish_checks_all(conn, &moved)?;
    crate::human_step::ensure_still_placed(conn, &placed)?;
    ensure_reopened_not_under_finished(conn, &finished, session)?;
    let affected = affected_entries(conn, &moved)?;
    let workflow = finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "remove_status", "status": status.name, "move_to": move_to}),
            remove_ids,
        ),
        options.reason,
    )?;
    Ok(EntryChange { workflow, affected })
}

/// Adds a transition; a `from` of `None` means from any status.
pub fn add_transition(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    from: Option<&str>,
    to: &str,
    requires_reason: bool,
) -> Result<Workflow> {
    let workflow = get(conn, workspace, workflow)?;
    let from_status = from.map(|from| workflow.status(from)).transpose()?.cloned();
    let to_status = workflow.status(to)?.clone();
    if from_status
        .as_ref()
        .is_some_and(|from| from.id == to_status.id)
    {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "a transition can't lead from a status to itself",
        ));
    }
    let exists = workflow.transitions.iter().any(|transition| {
        transition.to == to_status.name
            && transition.from.as_deref() == from_status.as_ref().map(|s| s.name.as_str())
    });
    if exists {
        return Err(Error::new(
            ErrorCode::TransitionExists,
            format!(
                "that transition already exists in the workflow '{}'",
                workflow.name
            ),
        ));
    }
    conn.execute(
        "INSERT INTO transitions (workflow_id, from_status_id, to_status_id, requires_reason)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            workflow.id,
            from_status.as_ref().map(|s| s.id),
            to_status.id,
            requires_reason
        ],
    )?;
    let add_ids = ids(
        conn,
        &[
            ("workflow", "workflows", Some(workflow.id)),
            ("transition", "transitions", Some(conn.last_insert_rowid())),
            ("from", "statuses", from_status.as_ref().map(|s| s.id)),
            ("to", "statuses", Some(to_status.id)),
        ],
    )?;
    ensure_path_to_done(conn, &workflow)?;
    finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "add_transition", "from": from_status.map(|s| s.name), "to": to_status.name, "requires_reason": requires_reason}),
            add_ids,
        ),
        None,
    )
}

/// The global IDs of the transition `transition` of `workflow` and of the
/// statuses it leads from and to.
fn transition_ids(
    conn: &Connection,
    workflow: &Workflow,
    transition: &Transition,
) -> Result<Value> {
    let from = transition
        .from
        .as_deref()
        .map(|name| workflow.status(name).map(|status| status.id))
        .transpose()?;
    let to = workflow.status(&transition.to)?.id;
    ids(
        conn,
        &[
            ("workflow", "workflows", Some(workflow.id)),
            ("transition", "transitions", Some(transition.id)),
            ("from", "statuses", from),
            ("to", "statuses", Some(to)),
        ],
    )
}

/// The transition from `from` (`None` for from any status) to `to`, refused
/// with `TRANSITION_NOT_FOUND` when the workflow has none.
fn find_transition<'w>(
    workflow: &'w Workflow,
    from: Option<&str>,
    to: &str,
) -> Result<&'w Transition> {
    let from_name = from
        .map(|from| workflow.status(from))
        .transpose()?
        .map(|s| s.name.clone());
    let to_name = workflow.status(to)?.name.clone();
    workflow
        .transitions
        .iter()
        .find(|transition| transition.to == to_name && transition.from == from_name)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::TransitionNotFound,
                format!(
                    "the workflow '{}' has no transition from {} to '{to_name}'; add it with {}",
                    workflow.name,
                    from_name
                        .as_deref()
                        .map(|name| format!("'{name}'"))
                        .unwrap_or_else(|| "any status".to_owned()),
                    advised_span("orcnotes workflow transition add", &[])
                ),
            )
        })
}

/// Marks or unmarks a transition as needing a reason; a `from` of `None`
/// names a from-any transition. A change that changes nothing is refused
/// with `NO_CHANGE`. It changes no path between statuses, so it can't leave
/// a status with no path to done (spec FR-036).
pub fn set_transition(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    from: Option<&str>,
    to: &str,
    requires_reason: bool,
) -> Result<Workflow> {
    let workflow = get(conn, workspace, workflow)?;
    let transition = find_transition(&workflow, from, to)?.clone();
    if transition.requires_reason == requires_reason {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the transition from {} to '{}' already {} a reason; nothing changed",
                transition
                    .from
                    .as_deref()
                    .map(|name| format!("'{name}'"))
                    .unwrap_or_else(|| "any status".to_owned()),
                transition.to,
                if requires_reason {
                    "requires"
                } else {
                    "doesn't require"
                }
            ),
        ));
    }
    conn.execute(
        "UPDATE transitions SET requires_reason = ?2 WHERE id = ?1",
        params![transition.id, requires_reason],
    )?;
    finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "set_transition", "from": transition.from, "to": transition.to, "requires_reason": requires_reason}),
            transition_ids(conn, &workflow, &transition)?,
        ),
        None,
    )
}

/// Removes a transition; a `from` of `None` names a from-any transition.
pub fn remove_transition(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    workflow: &str,
    from: Option<&str>,
    to: &str,
) -> Result<Workflow> {
    let workflow = get(conn, workspace, workflow)?;
    let transition = find_transition(&workflow, from, to)?.clone();
    let remove_ids = transition_ids(conn, &workflow, &transition)?;
    conn.execute("DELETE FROM transitions WHERE id = ?1", [transition.id])?;
    ensure_path_to_done(conn, &workflow)?;
    finish(
        conn,
        workspace,
        workflow.id,
        session,
        with_ids(
            json!({"action": "remove_transition", "from": transition.from, "to": transition.to}),
            remove_ids,
        ),
        None,
    )
}

/// Moves every entry in one status of one workflow to a status of another
/// workflow (or the same one), returning how many live entries moved.
/// `reason` is kept on the workflow change and on each moved entry's
/// version (spec FR-037).
pub fn move_entries(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    from: (&str, &str),
    to: (&str, &str),
    reason: &Reason,
) -> Result<usize> {
    move_entries_with(
        conn,
        workspace,
        session,
        from,
        to,
        ChangeOptions::reason(reason),
    )
    .map(|moved| moved.len())
}

/// [`move_entries`] with the options a change that moves entries takes,
/// returning each live entry it moved. Refused with `REASON_REQUIRED`
/// without `options.reason`, and with `NO_CHANGE` when the source status
/// holds no live entry or is the target (spec FR-029, FR-037).
pub fn move_entries_with(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    from: (&str, &str),
    to: (&str, &str),
    options: ChangeOptions<'_>,
) -> Result<Vec<AffectedEntry>> {
    let source = get(conn, workspace, from.0)?;
    let source_status = source.status(from.1)?.clone();
    let target = get(conn, workspace, to.0)?;
    let target_status = target.status(to.1)?.clone();
    let reason = options.required_reason("move-entries")?;
    let rows = entry_rows(conn, "status_id", source_status.id)?;
    if source_status.id == target_status.id {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the entries are already in {}:{}; nothing changed",
                source.name, source_status.name
            ),
        ));
    }
    if affected_entries(conn, &rows)?.is_empty() {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{}:{} holds no entries, so nothing moved; run {} to check",
                source.name,
                source_status.name,
                advised_span(
                    "orcnotes entry list --workflow {} --status {}",
                    &[&source.name, &source_status.name]
                )
            ),
        )
        .with_details(json!({"workflow": source.name, "status": source_status.name})));
    }
    write_human_notes(
        conn,
        &rows,
        &target_status.name,
        target_status.needs_human,
        options,
    )?;
    let moved = move_rows(
        conn,
        "status_id",
        source_status.id,
        &target,
        target_status.id,
        session,
        Some(reason),
    )?;
    let change = with_ids(
        json!({
            "action": "move_entries",
            "from": {"workflow": source.name, "status": source_status.name},
            "to": {"workflow": target.name, "status": target_status.name},
            "count": moved.len(),
        }),
        ids(
            conn,
            &[
                ("workflow", "workflows", Some(source.id)),
                ("from", "statuses", Some(source_status.id)),
                ("to_workflow", "workflows", Some(target.id)),
                ("to", "statuses", Some(target_status.id)),
            ],
        )?,
    );
    record(
        conn,
        workspace,
        &source,
        session,
        change.clone(),
        Some(reason),
    )?;
    if target.id != source.id {
        record(conn, workspace, &target, session, change, Some(reason))?;
    }
    Ok(moved)
}
