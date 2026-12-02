//! The Baseline: the workflows and workspace instructions `orcnotes init`
//! creates by default (spec FR-006). The skill describes it, so a change here
//! changes the skill.

use crate::types::StatusGroup;

/// One baseline status: name, group, whether it needs the human, and
/// whether moving an entry into it needs a reason.
pub struct BaselineStatus {
    pub name: &'static str,
    pub group: StatusGroup,
    pub needs_human: bool,
    pub requires_reason: bool,
}

/// One baseline transition: a `from` of `None` means from any status.
pub struct BaselineTransition {
    pub from: Option<&'static str>,
    pub to: &'static str,
    /// Moving an entry along it needs a reason.
    pub requires_reason: bool,
    /// Whether it is one of the reopen transitions schema 7 added to the
    /// baseline, which `entry reopen` moves along and the migration adds
    /// to workflows that still match the baseline before them
    /// (retro-findings FR-020, FR-024).
    pub reopen: bool,
}

/// One baseline workflow.
pub struct BaselineWorkflow {
    pub name: &'static str,
    pub statuses: &'static [BaselineStatus],
    pub transitions: &'static [BaselineTransition],
}

/// One baseline workspace instruction.
pub struct BaselineInstruction {
    pub text: &'static str,
    pub cadence: &'static str,
}

const fn status(name: &'static str, group: StatusGroup, needs_human: bool) -> BaselineStatus {
    BaselineStatus {
        name,
        group,
        needs_human,
        requires_reason: false,
    }
}

/// A done-group status that drops an entry: moving into it needs a reason
/// (spec FR-025).
const fn dropped() -> BaselineStatus {
    BaselineStatus {
        name: "dropped",
        group: StatusGroup::Done,
        needs_human: false,
        requires_reason: true,
    }
}

const fn transition(from: Option<&'static str>, to: &'static str) -> BaselineTransition {
    BaselineTransition {
        from,
        to,
        requires_reason: false,
        reopen: false,
    }
}

/// A transition that needs a reason, such as reopening a done entry.
const fn reasoned(from: Option<&'static str>, to: &'static str) -> BaselineTransition {
    BaselineTransition {
        from,
        to,
        requires_reason: true,
        reopen: false,
    }
}

/// A reopen transition from a done-group status to the workflow's first
/// unfinished status, which needs a reason.
const fn reopen(from: &'static str, to: &'static str) -> BaselineTransition {
    BaselineTransition {
        from: Some(from),
        to,
        requires_reason: true,
        reopen: true,
    }
}

/// The baseline workflows, in order.
pub const WORKFLOWS: &[BaselineWorkflow] = &[
    BaselineWorkflow {
        name: "work",
        statuses: &[
            status("todo", StatusGroup::Todo, false),
            status("doing", StatusGroup::InProgress, false),
            status("waiting", StatusGroup::Waiting, false),
            status("needs-human", StatusGroup::Waiting, true),
            status("done", StatusGroup::Done, false),
            dropped(),
        ],
        transitions: &[
            transition(Some("todo"), "doing"),
            transition(Some("doing"), "waiting"),
            transition(Some("waiting"), "doing"),
            transition(Some("doing"), "needs-human"),
            transition(Some("needs-human"), "doing"),
            transition(Some("doing"), "done"),
            reasoned(Some("done"), "doing"),
            transition(None, "dropped"),
            reopen("done", "todo"),
            reopen("dropped", "todo"),
        ],
    },
    BaselineWorkflow {
        name: "question",
        statuses: &[
            status("open", StatusGroup::Todo, false),
            status("asked", StatusGroup::Waiting, true),
            status("answered", StatusGroup::Done, false),
            dropped(),
        ],
        transitions: &[
            transition(Some("open"), "asked"),
            transition(Some("asked"), "answered"),
            transition(Some("open"), "answered"),
            transition(Some("asked"), "open"),
            transition(None, "dropped"),
            reopen("answered", "open"),
            reopen("dropped", "open"),
        ],
    },
    BaselineWorkflow {
        name: "check",
        statuses: &[
            status("todo", StatusGroup::Todo, false),
            status("doing", StatusGroup::InProgress, false),
            status("done", StatusGroup::Done, false),
            dropped(),
        ],
        transitions: &[
            transition(Some("todo"), "doing"),
            transition(Some("doing"), "todo"),
            transition(Some("doing"), "done"),
            transition(None, "dropped"),
            reopen("done", "todo"),
            reopen("dropped", "todo"),
        ],
    },
];

/// The reason the schema 7 migration records on each reopen transition it
/// adds.
pub const REOPEN_MIGRATION_REASON: &str = "Orc Notes 0.4.0 adds the baseline's reopen transitions";

/// Adds the baseline's reopen transitions to each existing `work`,
/// `question`, and `check` workflow that still matches that baseline
/// workflow from before them: the same statuses in the same order with the
/// same groups and needs-human and reason marks, and the same transitions
/// with the same reason marks, ignoring check-within rules, which agents are
/// told to add. Each addition is a workflow change with
/// [`REOPEN_MIGRATION_REASON`] and no acting session; it moves no entry.
/// Every other workflow is left as it is: the owner chose "Allow,
/// baseline-only" (retro-findings FR-024, ADR 0021).
pub(crate) fn add_reopen_transitions(conn: &rusqlite::Connection) -> crate::Result<()> {
    use rusqlite::params;
    let workflows: Vec<(i64, i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, name FROM workflows
              WHERE name IN ('work', 'question', 'check') ORDER BY id",
        )?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (id, workspace, name) in workflows {
        let Some(baseline) = WORKFLOWS.iter().find(|workflow| workflow.name == name) else {
            continue;
        };
        if !matches_before_reopens(conn, id, baseline)? {
            continue;
        }
        for added in baseline.transitions.iter().filter(|t| t.reopen) {
            let status_id = |status: &str| -> rusqlite::Result<i64> {
                conn.query_row(
                    "SELECT id FROM statuses WHERE workflow_id = ?1 AND name = ?2",
                    params![id, status],
                    |row| row.get(0),
                )
            };
            let from = status_id(added.from.unwrap_or_default())?;
            let to = status_id(added.to)?;
            conn.execute(
                "INSERT INTO transitions (workflow_id, from_status_id, to_status_id, requires_reason)
                 VALUES (?1, ?2, ?3, 1)",
                params![id, from, to],
            )?;
            conn.execute(
                "INSERT INTO workflow_changes (workspace_id, workflow_id, workflow_name, session_id, change, changed_at, reason)
                 VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6)",
                params![
                    workspace,
                    id,
                    name,
                    serde_json::json!({
                        "action": "add_transition",
                        "from": added.from,
                        "to": added.to,
                        "requires_reason": true,
                    })
                    .to_string(),
                    crate::clock::system_now(),
                    REOPEN_MIGRATION_REASON
                ],
            )?;
        }
    }
    Ok(())
}

/// Whether the workflow `id` matches `baseline` without its reopen
/// transitions.
fn matches_before_reopens(
    conn: &rusqlite::Connection,
    id: i64,
    baseline: &BaselineWorkflow,
) -> crate::Result<bool> {
    let statuses: Vec<(String, String, bool, bool)> = {
        let mut stmt = conn.prepare(
            "SELECT name, status_group, needs_human, requires_reason FROM statuses
              WHERE workflow_id = ?1 ORDER BY position, id",
        )?;
        stmt.query_map([id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let expected: Vec<(String, String, bool, bool)> = baseline
        .statuses
        .iter()
        .map(|status| {
            (
                status.name.to_owned(),
                status.group.as_str().to_owned(),
                status.needs_human,
                status.requires_reason,
            )
        })
        .collect();
    if statuses != expected {
        return Ok(false);
    }
    let mut transitions: Vec<(Option<String>, String, bool)> = {
        let mut stmt = conn.prepare(
            "SELECT f.name, t2.name, t.requires_reason FROM transitions t
               LEFT JOIN statuses f ON f.id = t.from_status_id
               JOIN statuses t2 ON t2.id = t.to_status_id
              WHERE t.workflow_id = ?1",
        )?;
        stmt.query_map([id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut expected: Vec<(Option<String>, String, bool)> = baseline
        .transitions
        .iter()
        .filter(|transition| !transition.reopen)
        .map(|transition| {
            (
                transition.from.map(str::to_owned),
                transition.to.to_owned(),
                transition.requires_reason,
            )
        })
        .collect();
    transitions.sort();
    expected.sort();
    Ok(transitions == expected)
}

/// The baseline workspace instructions, in order. The routine check for
/// anything that slipped is the checkpoint now, which Orc Notes runs itself,
/// so the baseline has no every-10 instruction for it (spec FR-041).
pub const INSTRUCTIONS: &[BaselineInstruction] = &[
    BaselineInstruction {
        text: "Record every commitment as an entry before you act on it: work, a question you owe the user, or something to check, test, research, or prototype.",
        cadence: "start",
    },
    BaselineInstruction {
        text: "Before you close the session, move or abandon every unfinished entry and resolve every fog item.",
        cadence: "close",
    },
];
