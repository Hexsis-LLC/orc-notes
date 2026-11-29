//! Workspaces: one per repository, or named for work outside any repository
//! (spec FR-003 to FR-006).

use crate::baseline;
use crate::clock;
use crate::detect::Locator;
use crate::error::{Error, ErrorCode, Result};
use crate::instruction;
use crate::types::{StalenessRule, slugify, validate_slug};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// A workspace as agents see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Workspace {
    #[serde(skip)]
    pub id: i64,
    pub name: String,
    pub repo_root: Option<String>,
    pub created_at: String,
    pub last_activity_at: Option<String>,
    /// Its idle-after staleness rule: an open session idle longer than this
    /// is stale (spec FR-041). Shown as a duration such as `3d`, or null.
    pub idle_after: Option<StalenessRule>,
}

const SELECT: &str = "SELECT w.id, w.name, w.repo_root, w.created_at,
        (SELECT MAX(s.last_activity_at) FROM sessions s
          WHERE s.workspace_id = w.id AND s.deleted_at IS NULL),
        w.session_idle_after_secs
     FROM workspaces w";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Workspace> {
    Ok(Workspace {
        id: row.get(0)?,
        name: row.get(1)?,
        repo_root: row.get(2)?,
        created_at: row.get(3)?,
        last_activity_at: row.get(4)?,
        idle_after: crate::workflow::stored_rule(row.get(5)?),
    })
}

/// Sets or, with `None`, clears the workspace's idle-after rule for its
/// sessions (spec FR-041). Setting the rule it already has, or clearing a
/// rule it doesn't have, is refused with `NO_CHANGE` (spec FR-029).
pub fn set_idle_after(
    conn: &Connection,
    workspace: &Workspace,
    rule: Option<StalenessRule>,
) -> Result<Workspace> {
    let current: Option<i64> = conn.query_row(
        "SELECT session_idle_after_secs FROM workspaces WHERE id = ?1",
        [workspace.id],
        |row| row.get(0),
    )?;
    if current == rule.map(StalenessRule::secs) {
        let message = match rule {
            Some(rule) => format!(
                "the workspace '{}' already has the idle-after rule {rule}; nothing changed",
                workspace.name
            ),
            None => format!(
                "the workspace '{}' has no idle-after rule to clear; nothing changed",
                workspace.name
            ),
        };
        return Err(Error::new(ErrorCode::NoChange, message)
            .with_details(serde_json::json!({"workspace": workspace.name, "idle_after": rule})));
    }
    conn.execute(
        "UPDATE workspaces SET session_idle_after_secs = ?2 WHERE id = ?1",
        params![workspace.id, rule.map(StalenessRule::secs)],
    )?;
    Ok(conn.query_row(
        &format!("{SELECT} WHERE w.id = ?1"),
        [workspace.id],
        from_row,
    )?)
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Finds the workspace a locator names, without creating it.
pub fn find(conn: &Connection, locator: &Locator) -> Result<Workspace> {
    match locator {
        Locator::Repository(root) => conn
            .query_row(
                &format!("{SELECT} WHERE w.repo_root = ?1"),
                [path_text(root)],
                from_row,
            )
            .optional()?
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::WorkspaceNotInitialised,
                    format!(
                        "the repository at {} has no OR Notes workspace yet; run `ornotes init`",
                        root.display()
                    ),
                )
            }),
        Locator::Named(name) => find_by_name(conn, name),
        Locator::RepositoryNamed { root, name } => {
            let own = find_by_root(conn, root)?;
            match own {
                Some(own) if own.name == *name => Ok(own),
                own => Err(mismatch(root, name, own.as_ref())),
            }
        }
    }
}

fn find_by_root(conn: &Connection, root: &Path) -> Result<Option<Workspace>> {
    Ok(conn
        .query_row(
            &format!("{SELECT} WHERE w.repo_root = ?1"),
            [path_text(root)],
            from_row,
        )
        .optional()?)
}

/// The refusal for `--workspace` naming another workspace than the
/// repository's: the override is only for work outside any repository.
fn mismatch(root: &Path, named: &str, own: Option<&Workspace>) -> Error {
    let own_text = match own {
        Some(own) => format!("whose workspace is '{}'", own.name),
        None => "which has no workspace yet".to_owned(),
    };
    Error::new(
        ErrorCode::WorkspaceMismatch,
        format!(
            "--workspace names '{named}', but this folder is inside the repository at {} {own_text}; --workspace is only for work outside any repository, so leave it out here",
            root.display()
        ),
    )
    .with_details(serde_json::json!({
        "workspace": named,
        "repository_workspace": own.map(|own| own.name.clone()),
        "repo_root": path_text(root),
    }))
}

/// Finds a workspace by name.
pub fn find_by_name(conn: &Connection, name: &str) -> Result<Workspace> {
    conn.query_row(&format!("{SELECT} WHERE w.name = ?1"), [name], from_row)
        .optional()?
        .ok_or_else(|| {
            Error::new(
                ErrorCode::WorkspaceNotFound,
                format!("no workspace is named '{name}'; run `ornotes workspace list`, or `ornotes init --workspace {name}` to create it"),
            )
        })
}

/// Lists every workspace, most recently active first.
pub fn list(conn: &Connection) -> Result<Vec<Workspace>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} ORDER BY COALESCE((SELECT MAX(s.last_activity_at) FROM sessions s
            WHERE s.workspace_id = w.id AND s.deleted_at IS NULL), w.created_at) DESC, w.name"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Where a new workspace's workflows and instructions come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitSource {
    /// The CLI's Baseline.
    Baseline,
    /// Nothing.
    Empty,
    /// A copy of the named workspace's workflows and workspace instructions.
    CopyFrom(String),
}

/// Creates the workspace a locator names, refusing one that exists.
pub fn init(
    conn: &Connection,
    locator: &Locator,
    name: Option<&str>,
    source: &InitSource,
) -> Result<Workspace> {
    let (name, repo_root) = match locator {
        Locator::Named(named) => {
            if let Some(requested) = name
                && requested != named
            {
                return Err(Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "--name '{requested}' differs from --workspace '{named}'; give one of them"
                    ),
                ));
            }
            validate_slug(named, "workspace name")?;
            if exists_by_name(conn, named)? {
                return Err(Error::new(
                    ErrorCode::WorkspaceExists,
                    format!("a workspace named '{named}' already exists"),
                ));
            }
            (named.clone(), None)
        }
        Locator::RepositoryNamed { root, name: named } => {
            let own = find_by_root(conn, root)?;
            return Err(match own {
                Some(own) if own.name == *named => Error::new(
                    ErrorCode::WorkspaceExists,
                    format!("this repository already has the workspace '{}'", own.name),
                ),
                own => mismatch(root, named, own.as_ref()),
            });
        }
        Locator::Repository(root) => {
            let root_text = path_text(root);
            let existing: Option<String> = conn
                .query_row(
                    "SELECT name FROM workspaces WHERE repo_root = ?1",
                    [&root_text],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(existing) = existing {
                return Err(Error::new(
                    ErrorCode::WorkspaceExists,
                    format!("this repository already has the workspace '{existing}'"),
                ));
            }
            let name = match name {
                Some(requested) => {
                    validate_slug(requested, "workspace name")?;
                    if exists_by_name(conn, requested)? {
                        return Err(Error::new(
                            ErrorCode::WorkspaceExists,
                            format!("a workspace named '{requested}' already exists"),
                        ));
                    }
                    requested.to_owned()
                }
                None => {
                    let default = default_name(root);
                    refuse_taken_default(conn, &default)?;
                    default
                }
            };
            (name, Some(root_text))
        }
    };

    let source_workspace = match source {
        InitSource::CopyFrom(from) => Some(find_by_name(conn, from)?),
        _ => None,
    };

    conn.execute(
        "INSERT INTO workspaces (name, repo_root, created_at) VALUES (?1, ?2, ?3)",
        params![name, repo_root, clock::now()],
    )?;
    let id = conn.last_insert_rowid();

    match source {
        InitSource::Baseline => create_baseline(conn, id)?,
        InitSource::Empty => {}
        InitSource::CopyFrom(_) => {
            copy_from(conn, source_workspace.expect("looked up above").id, id)?
        }
    }
    instruction::record_added_in_workspace(conn, id)?;

    conn.query_row(&format!("{SELECT} WHERE w.id = ?1"), [id], from_row)
        .map_err(Into::into)
}

fn exists_by_name(conn: &Connection, name: &str) -> Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM workspaces WHERE name = ?1", [name], |_| {
            Ok(())
        })
        .optional()?
        .is_some())
}

fn default_name(root: &Path) -> String {
    slugify(
        &root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
}

/// Refuses a default name another workspace already has: workspace names
/// match exactly, and the agent names this one with `--name` instead.
fn refuse_taken_default(conn: &Connection, name: &str) -> Result<()> {
    let holder: Option<Option<String>> = conn
        .query_row(
            "SELECT repo_root FROM workspaces WHERE name = ?1",
            [name],
            |row| row.get(0),
        )
        .optional()?;
    let Some(holder) = holder else {
        return Ok(());
    };
    let by = match &holder {
        Some(root) => format!("the repository at {root}"),
        None => "a workspace outside any repository".to_owned(),
    };
    Err(Error::new(
        ErrorCode::WorkspaceNameTaken,
        format!(
            "this repository's default workspace name '{name}' is already taken by {by}; pass --name <name> to name this repository's workspace"
        ),
    )
    .with_details(serde_json::json!({"name": name, "repo_root": holder})))
}

fn create_baseline(conn: &Connection, workspace_id: i64) -> Result<()> {
    let now = clock::now();
    for workflow in baseline::WORKFLOWS {
        conn.execute(
            "INSERT INTO workflows (workspace_id, name, created_at) VALUES (?1, ?2, ?3)",
            params![workspace_id, workflow.name, now],
        )?;
        let workflow_id = conn.last_insert_rowid();
        let mut ids = HashMap::new();
        for (position, status) in workflow.statuses.iter().enumerate() {
            conn.execute(
                "INSERT INTO statuses (workflow_id, name, status_group, needs_human, requires_reason, position)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    workflow_id,
                    status.name,
                    status.group.as_str(),
                    status.needs_human,
                    status.requires_reason,
                    position as i64
                ],
            )?;
            ids.insert(status.name, conn.last_insert_rowid());
        }
        for transition in workflow.transitions {
            conn.execute(
                "INSERT INTO transitions (workflow_id, from_status_id, to_status_id, requires_reason)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    workflow_id,
                    transition.from.map(|from| ids[from]),
                    ids[transition.to],
                    transition.requires_reason
                ],
            )?;
        }
    }
    for instruction in baseline::INSTRUCTIONS {
        conn.execute(
            "INSERT INTO instructions (layer, workspace_id, cadence, text, created_at, updated_at)
             VALUES ('workspace', ?1, ?2, ?3, ?4, ?4)",
            params![workspace_id, instruction.cadence, instruction.text, now],
        )?;
    }
    Ok(())
}

fn copy_from(conn: &Connection, from: i64, to: i64) -> Result<()> {
    let now = clock::now();
    let workflows: Vec<(i64, String)> = {
        let mut stmt =
            conn.prepare("SELECT id, name FROM workflows WHERE workspace_id = ?1 ORDER BY id")?;
        stmt.query_map([from], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (old_workflow, name) in workflows {
        conn.execute(
            "INSERT INTO workflows (workspace_id, name, created_at) VALUES (?1, ?2, ?3)",
            params![to, name, now],
        )?;
        let new_workflow = conn.last_insert_rowid();
        let mut ids = HashMap::new();
        // Each status keeps its marks and its check-within rule.
        let old_statuses: Vec<i64> = {
            let mut stmt =
                conn.prepare("SELECT id FROM statuses WHERE workflow_id = ?1 ORDER BY position")?;
            stmt.query_map([old_workflow], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        for old_status in old_statuses {
            conn.execute(
                "INSERT INTO statuses (workflow_id, name, status_group, needs_human, requires_reason, check_within_secs, position)
                 SELECT ?2, name, status_group, needs_human, requires_reason, check_within_secs, position
                   FROM statuses WHERE id = ?1",
                params![old_status, new_workflow],
            )?;
            ids.insert(old_status, conn.last_insert_rowid());
        }
        let transitions: Vec<(Option<i64>, i64, bool)> = {
            let mut stmt = conn.prepare(
                "SELECT from_status_id, to_status_id, requires_reason FROM transitions
                  WHERE workflow_id = ?1 ORDER BY id",
            )?;
            stmt.query_map([old_workflow], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        for (from_status, to_status, requires_reason) in transitions {
            conn.execute(
                "INSERT INTO transitions (workflow_id, from_status_id, to_status_id, requires_reason)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    new_workflow,
                    from_status.map(|id| ids[&id]),
                    ids[&to_status],
                    requires_reason
                ],
            )?;
        }
    }
    conn.execute(
        "INSERT INTO instructions (layer, workspace_id, cadence, text, created_at, updated_at)
         SELECT 'workspace', ?2, cadence, text, ?3, ?3 FROM instructions
          WHERE layer = 'workspace' AND workspace_id = ?1 AND removed_at IS NULL ORDER BY id",
        params![from, to, now],
    )?;
    Ok(())
}
