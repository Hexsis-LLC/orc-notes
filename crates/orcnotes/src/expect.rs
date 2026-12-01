//! An operation's `expect` (ADR 0015): what must still be true for another
//! machine to apply it as written, read just before the write runs, for the
//! kinds the approved plan names: the old name of a rename, the old value of
//! a workspace setting, the old text and cadence of an instruction, the old
//! mode of a friction policy, and whether an entry's move finishes it. Every
//! other kind expects nothing beyond what its words name. Phases 4 and 5 of
//! the `sync-service` track check these on replay.

use crate::cli::{
    Cli, Command, EntryCommand, InstructionsCommand, PolicyCommand, StatusCommand, WorkflowCommand,
};
use orcnotes_core::Result;
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};

/// What the write of kind `kind`, given as `words`, expects, read in `tx`
/// before it runs, in the workspace `workspace` when it has one.
pub fn of(
    tx: &Transaction<'_>,
    _kind: &str,
    words: &[String],
    workspace: Option<i64>,
) -> Result<Value> {
    use clap::Parser;
    let mut args = vec![orcnotes_core::names::CLI.to_owned()];
    args.extend(words.iter().cloned());
    let Ok(cli) = Cli::try_parse_from(&args) else {
        return Ok(json!({}));
    };
    Ok(match (&cli.command, workspace) {
        (Command::Entry(EntryCommand::Status { entry, status, .. }), Some(ws)) => {
            entry_move(tx, ws, entry, None, Some(status))?
        }
        (
            Command::Entry(EntryCommand::Workflow {
                entry,
                workflow,
                status,
                ..
            }),
            Some(ws),
        ) => entry_move(tx, ws, entry, Some(workflow), Some(status))?,
        (Command::Workflow(WorkflowCommand::Rename { workflow, .. }), Some(ws)) => json!({
            "workflow": workflow,
            "exists": exists(tx, "SELECT 1 FROM workflows WHERE workspace_id = ?1 AND name = ?2",
                params![ws, workflow])?,
        }),
        (
            Command::Workflow(WorkflowCommand::Status(StatusCommand::Rename {
                workflow,
                status,
                ..
            })),
            Some(ws),
        ) => json!({
            "workflow": workflow,
            "status": status,
            "exists": exists(tx,
                "SELECT 1 FROM statuses st JOIN workflows w ON w.id = st.workflow_id
                  WHERE w.workspace_id = ?1 AND w.name = ?2 AND st.name = ?3",
                params![ws, workflow, status])?,
        }),
        (Command::Workspace(crate::cli::WorkspaceCommand::Set { .. }), Some(ws)) => tx.query_row(
            "SELECT session_idle_after_secs, drift_after, friction_after, checkpoint_every,
                        checkpoint_min_interval_secs
                   FROM workspaces WHERE id = ?1",
            [ws],
            |row| {
                Ok(json!({
                    "idle_after_secs": row.get::<_, Option<i64>>(0)?,
                    "drift_after": row.get::<_, Option<i64>>(1)?,
                    "friction_after": row.get::<_, Option<i64>>(2)?,
                    "checkpoint_every": row.get::<_, Option<i64>>(3)?,
                    "checkpoint_min_interval_secs": row.get::<_, Option<i64>>(4)?,
                }))
            },
        )?,
        (Command::Instructions(args), _) => match &args.command {
            Some(InstructionsCommand::Edit { id, .. } | InstructionsCommand::Remove { id, .. }) => {
                instruction(tx, id)?
            }
            _ => json!({}),
        },
        (Command::Friction(crate::cli::FrictionCommand::Policy(args)), _) => match &args.command {
            Some(
                PolicyCommand::Set { kind, scope, .. } | PolicyCommand::Clear { kind, scope, .. },
            ) => {
                let mode: Option<String> = tx
                    .query_row(
                        "SELECT mode FROM friction_policies
                              WHERE scope = ?1 AND IFNULL(workspace_id, 0) = ?2
                                AND IFNULL(kind, 'all') = ?3",
                        params![
                            scope.as_str(),
                            if scope.as_str() == "workspace" {
                                workspace.unwrap_or(0)
                            } else {
                                0
                            },
                            kind
                        ],
                        |row| row.get(0),
                    )
                    .optional()?;
                json!({"kind": kind, "scope": scope.as_str(), "mode": mode})
            }
            _ => json!({}),
        },
        _ => json!({}),
    })
}

fn exists(tx: &Transaction<'_>, sql: &str, params: impl rusqlite::Params) -> Result<bool> {
    Ok(tx.query_row(sql, params, |_| Ok(())).optional()?.is_some())
}

/// An entry's status before a move, and whether the move finishes it.
fn entry_move(
    tx: &Transaction<'_>,
    workspace: i64,
    entry: &str,
    workflow: Option<&str>,
    status: Option<&str>,
) -> Result<Value> {
    let Ok(number) = orcnotes_core::entry::parse_id(entry) else {
        return Ok(json!({}));
    };
    let current: Option<(String, String, String)> = tx
        .query_row(
            "SELECT w.name, st.name, st.status_group FROM entries e
               JOIN workflows w ON w.id = e.workflow_id
               JOIN statuses st ON st.id = e.status_id
              WHERE e.workspace_id = ?1 AND e.number = ?2",
            params![workspace, number],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((from_workflow, from_status, from_group)) = current else {
        return Ok(json!({}));
    };
    let to_workflow = workflow.unwrap_or(&from_workflow);
    let to_group: Option<String> = match status {
        Some(status) => tx
            .query_row(
                "SELECT st.status_group FROM statuses st JOIN workflows w ON w.id = st.workflow_id
                  WHERE w.workspace_id = ?1 AND w.name = ?2 AND st.name = ?3",
                params![workspace, to_workflow, status],
                |row| row.get(0),
            )
            .optional()?,
        None => None,
    };
    Ok(json!({
        "workflow": from_workflow,
        "status": from_status,
        "finishes": from_group != "done" && to_group.as_deref() == Some("done"),
    }))
}

/// An instruction's text and cadence before an edit or a removal.
fn instruction(tx: &Transaction<'_>, id: &str) -> Result<Value> {
    let Ok(number) = orcnotes_core::instruction::parse_id(id) else {
        return Ok(json!({}));
    };
    Ok(tx
        .query_row(
            "SELECT text, cadence FROM instructions WHERE number = ?1",
            [number],
            |row| {
                Ok(json!({
                    "instruction": id,
                    "text": row.get::<_, String>(0)?,
                    "cadence": row.get::<_, String>(1)?,
                }))
            },
        )
        .optional()?
        .unwrap_or_else(|| json!({})))
}
