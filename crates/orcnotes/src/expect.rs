//! An operation's `expect` (ADR 0015): what must still be true for another
//! machine to apply it as written, read just before the write runs, for the
//! kinds the approved plan names: the old name of a rename, the old value of
//! a workspace setting, the old text and cadence of an instruction, the old
//! mode of a friction policy, and whether an entry's move finishes it. Every
//! other kind expects nothing beyond what its words name. Phases 4 and 5 of
//! the `sync-service` track check these on replay.

use crate::cli::{
    Command, EntryCommand, InstructionsCommand, PolicyCommand, StatusCommand, WorkflowCommand,
};
use orcnotes_core::Result;
use orcnotes_core::sync::operation::{Expect, Ref, StatusRef};
use rusqlite::{OptionalExtension, Transaction, params};

fn named(gid: String, was: impl Into<String>) -> Ref {
    Ref {
        gid,
        was: was.into(),
    }
}

/// What the write `command` expects, read in `tx` before it runs, in the
/// workspace `workspace` when it acts in one. A row the command names that
/// doesn't exist expects nothing: the write refuses it.
pub fn of(tx: &Transaction<'_>, command: &Command, workspace: Option<i64>) -> Result<Expect> {
    Ok(match (command, workspace) {
        (Command::Entry(EntryCommand::Status { entry, status, .. }), Some(ws)) => {
            entry_move(tx, ws, entry, None, status)?
        }
        (
            Command::Entry(EntryCommand::Workflow {
                entry,
                workflow,
                status,
                ..
            }),
            Some(ws),
        ) => entry_move(tx, ws, entry, Some(workflow), status)?,
        (Command::Workflow(WorkflowCommand::Rename { workflow, .. }), Some(ws)) => tx
            .query_row(
                "SELECT gid FROM workflows WHERE workspace_id = ?1 AND name = ?2",
                params![ws, workflow],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .map_or(Expect::Nothing, |gid| Expect::WorkflowRename {
                workflow: named(gid, workflow.as_str()),
            }),
        (
            Command::Workflow(WorkflowCommand::Status(StatusCommand::Rename {
                workflow,
                status,
                ..
            })),
            Some(ws),
        ) => tx
            .query_row(
                "SELECT w.gid, st.gid FROM statuses st JOIN workflows w ON w.id = st.workflow_id
                  WHERE w.workspace_id = ?1 AND w.name = ?2 AND st.name = ?3",
                params![ws, workflow, status],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?
            .map_or(Expect::Nothing, |(workflow_gid, status_gid)| {
                Expect::StatusRename {
                    status: StatusRef {
                        workflow: named(workflow_gid, workflow.as_str()),
                        status: named(status_gid, status.as_str()),
                    },
                }
            }),
        (Command::Workspace(crate::cli::WorkspaceCommand::Rename { .. }), Some(ws)) => tx
            .query_row(
                "SELECT gid, name FROM workspaces WHERE id = ?1",
                [ws],
                |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?
            .and_then(|(gid, name)| gid.map(|gid| (gid, name)))
            .map_or(Expect::Nothing, |(gid, name)| Expect::WorkspaceRename {
                workspace: named(gid, &name),
            }),
        (Command::Workspace(crate::cli::WorkspaceCommand::Set { .. }), Some(ws)) => tx.query_row(
            "SELECT session_idle_after_secs, drift_after, friction_after, checkpoint_every,
                        checkpoint_min_interval_secs, context_check_every, context_check_after_secs
                   FROM workspaces WHERE id = ?1",
            [ws],
            |row| {
                Ok(Expect::WorkspaceSettings {
                    idle_after_secs: row.get(0)?,
                    drift_after: row.get(1)?,
                    friction_after: row.get(2)?,
                    checkpoint_every: row.get(3)?,
                    checkpoint_min_interval_secs: row.get(4)?,
                    context_check_every: row.get(5)?,
                    context_check_after_secs: row.get(6)?,
                })
            },
        )?,
        (Command::Instructions(args), workspace) => match &args.command {
            Some(InstructionsCommand::Edit { id, .. } | InstructionsCommand::Remove { id, .. }) => {
                instruction(tx, id, workspace)?
            }
            _ => Expect::Nothing,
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
                Expect::FrictionPolicy {
                    kind: kind.clone(),
                    scope: scope.as_str().to_owned(),
                    mode,
                }
            }
            _ => Expect::Nothing,
        },
        _ => Expect::Nothing,
    })
}

/// An entry's status before a move, by global ID, and whether the move
/// finishes it.
fn entry_move(
    tx: &Transaction<'_>,
    workspace: i64,
    entry: &str,
    workflow: Option<&str>,
    status: &str,
) -> Result<Expect> {
    let Ok(number) = orcnotes_core::entry::parse_id(entry) else {
        return Ok(Expect::Nothing);
    };
    let current: Option<(String, String, String, String, String, String)> = tx
        .query_row(
            "SELECT e.gid, w.gid, w.name, st.gid, st.name, st.status_group FROM entries e
               JOIN workflows w ON w.id = e.workflow_id
               JOIN statuses st ON st.id = e.status_id
              WHERE e.workspace_id = ?1 AND e.number = ?2",
            params![workspace, number],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .optional()?;
    let Some((entry_gid, workflow_gid, from_workflow, status_gid, from_status, from_group)) =
        current
    else {
        return Ok(Expect::Nothing);
    };
    let to_workflow = workflow.unwrap_or(&from_workflow);
    let to_group: Option<String> = tx
        .query_row(
            "SELECT st.status_group FROM statuses st JOIN workflows w ON w.id = st.workflow_id
              WHERE w.workspace_id = ?1 AND w.name = ?2 AND st.name = ?3",
            params![workspace, to_workflow, status],
            |row| row.get(0),
        )
        .optional()?;
    Ok(Expect::EntryMove {
        entry: named(entry_gid, entry),
        from: StatusRef {
            workflow: named(workflow_gid, from_workflow),
            status: named(status_gid, from_status),
        },
        finishes: from_group != "done" && to_group.as_deref() == Some("done"),
    })
}

/// An instruction's text and cadence before an edit or a removal, preferring
/// the workspace's own of that number, as the write does.
fn instruction(tx: &Transaction<'_>, id: &str, workspace: Option<i64>) -> Result<Expect> {
    let Ok(number) = orcnotes_core::instruction::parse_id(id) else {
        return Ok(Expect::Nothing);
    };
    Ok(tx
        .query_row(
            "SELECT gid, text, cadence FROM instructions WHERE number = ?1
               AND (workspace_id = ?2 OR workspace_id IS NULL)
             ORDER BY workspace_id IS NULL LIMIT 1",
            params![number, workspace],
            |row| {
                Ok(Expect::Instruction {
                    instruction: named(row.get(0)?, id),
                    text: row.get(1)?,
                    cadence: row.get(2)?,
                })
            },
        )
        .optional()?
        .unwrap_or(Expect::Nothing))
}
