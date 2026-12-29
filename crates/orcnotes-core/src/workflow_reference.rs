//! The workflow reference `orcnotes instructions` prints, generated from the
//! workspace's live workflow tables (spec FR-027).

use crate::error::Result;
use crate::types::{StalenessRule, StatusGroup};
use crate::workspace::Workspace;
use rusqlite::Connection;
use serde::Serialize;

/// One workflow: its statuses in order, its transitions, its stranded
/// statuses: the unfinished ones with no path along transitions to a
/// done-group status, which a workflow from before that rule can still hold
/// (spec FR-036), and the unfinished ones with no check-within rule, whose
/// entries never go overdue (agent-paper-cuts FR-057).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkflowReference {
    pub name: String,
    pub statuses: Vec<StatusReference>,
    pub transitions: Vec<TransitionReference>,
    pub stranded: Vec<String>,
    pub no_check_within: Vec<String>,
}

impl WorkflowReference {
    /// The reference for `statuses` and `transitions`, with the stranded
    /// statuses and those with no check-within rule computed from them.
    pub fn new(
        name: String,
        statuses: Vec<StatusReference>,
        transitions: Vec<TransitionReference>,
    ) -> WorkflowReference {
        let groups: Vec<(&str, StatusGroup)> = statuses
            .iter()
            .map(|status| (status.name.as_str(), status.group))
            .collect();
        let edges: Vec<(Option<&str>, &str)> = transitions
            .iter()
            .map(|transition| (transition.from.as_deref(), transition.to.as_str()))
            .collect();
        let stranded = crate::workflow::stranded(&groups, &edges)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let no_check_within = statuses
            .iter()
            .filter(|status| status.group != StatusGroup::Done && status.check_within.is_none())
            .map(|status| status.name.clone())
            .collect();
        WorkflowReference {
            name,
            statuses,
            transitions,
            stranded,
            no_check_within,
        }
    }
}

/// One status: its name, group, whether it needs the human, whether moving
/// an entry into it needs a reason, and its check-within staleness rule.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatusReference {
    pub name: String,
    pub group: StatusGroup,
    pub needs_human: bool,
    pub requires_reason: bool,
    pub check_within: Option<StalenessRule>,
}

/// One allowed transition, and whether moving along it needs a reason. A
/// `from` of `None` means from any status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TransitionReference {
    pub from: Option<String>,
    pub to: String,
    pub requires_reason: bool,
}

/// The workspace's workflows as they are now, in creation order, each with
/// its statuses by position and its transitions in creation order.
pub fn workflow_reference(
    conn: &Connection,
    workspace: &Workspace,
) -> Result<Vec<WorkflowReference>> {
    let workflows: Vec<(i64, String)> = {
        let mut stmt =
            conn.prepare("SELECT id, name FROM workflows WHERE workspace_id = ?1 ORDER BY id")?;
        stmt.query_map([workspace.id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut statuses = conn.prepare(
        "SELECT name, status_group, needs_human, requires_reason, check_within_secs
           FROM statuses WHERE workflow_id = ?1 ORDER BY position, id",
    )?;
    let mut transitions = conn.prepare(
        "SELECT f.name, t.name, tr.requires_reason FROM transitions tr
           LEFT JOIN statuses f ON f.id = tr.from_status_id
           JOIN statuses t ON t.id = tr.to_status_id
          WHERE tr.workflow_id = ?1 ORDER BY tr.id",
    )?;
    let mut references = Vec::with_capacity(workflows.len());
    for (id, name) in workflows {
        let statuses = statuses
            .query_map([id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })?
            .map(|row| {
                let (name, group, needs_human, requires_reason, check_within) = row?;
                Ok(StatusReference {
                    name,
                    group: group.parse()?,
                    needs_human,
                    requires_reason,
                    check_within: crate::workflow::stored_rule(check_within),
                })
            })
            .collect::<Result<_>>()?;
        let transitions = transitions
            .query_map([id], |row| {
                Ok(TransitionReference {
                    from: row.get(0)?,
                    to: row.get(1)?,
                    requires_reason: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        references.push(WorkflowReference::new(name, statuses, transitions));
    }
    Ok(references)
}
