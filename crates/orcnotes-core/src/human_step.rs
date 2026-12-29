//! A next step the human takes sits on a status that needs the human, so
//! every view of what waits on the person shows it with its human note
//! ([issue #54](https://github.com/Hexsis-LLC/orc-notes/issues/54);
//! retro-findings FR-026 to FR-030, ADR 0021).
//!
//! Every check here looks only at what a change sets or moves
//! ([scope-guards-to-the-change]): an entry that broke the rule before this
//! rule existed blocks no unrelated write, and a checkpoint raises it as
//! `human_step_misplaced` instead.

use crate::error::{Error, ErrorCode, Result};
use crate::next_step::{NextBy, NextStep};
use crate::renamed::{
    Arg, advised_for_listed, advised_span, code_span, command, command_with, flag,
};
use crate::types::StatusGroup;
use crate::version::entry_id;
use crate::workflow::{self, Status, Workflow};
use rusqlite::{Connection, params};
use serde_json::json;

/// What the rule says, as each refusal opens.
const RULE: &str = "a next step the human takes must sit on a status that needs the human, so \"Waiting on you\" shows it";

fn is_human(next: Option<&NextStep>) -> bool {
    next.is_some_and(|next| next.by() == NextBy::Human)
}

/// The workflow's unfinished statuses that need the human, in order.
fn needing(workflow: &Workflow) -> Vec<&Status> {
    workflow
        .statuses
        .iter()
        .filter(|status| status.needs_human && status.group != StatusGroup::Done)
        .collect()
}

/// Refuses a new entry, from `entry add`, `fog promote`, or a follow-up,
/// whose next step the human takes in `status`, a status that doesn't need
/// the human. Checked before the entry is written.
pub(crate) fn ensure_for_new(
    workflow: &Workflow,
    status: &Status,
    next: Option<&NextStep>,
    title: &str,
    session: &str,
) -> Result<()> {
    if !is_human(next) || status.needs_human {
        return Ok(());
    }
    let statuses: Vec<&str> = needing(workflow)
        .iter()
        .map(|status| status.name.as_str())
        .collect();
    let advice = match statuses.first() {
        Some(first) => format!(
            "add it in one that does, such as with {}, or give the step to `agent` or `subagent`",
            code_span(&format!(
                "{} --human-note-file <path>",
                flag("status", first)
            ))
        ),
        None => none_needs_human(&workflow.name, session),
    };
    Err(Error::new(
        ErrorCode::HumanStepNeedsHumanStatus,
        format!(
            "{RULE}, and '{}' in '{}' doesn't need the human; {advice}",
            status.name, workflow.name
        ),
    )
    .with_details(json!({
        "entry": null,
        "title": title,
        "session": session,
        "workflow": workflow.name,
        "status": status.name,
        "statuses": statuses,
        "reachable": statuses,
    })))
}

/// The advice for a workflow with no unfinished status that needs the
/// human.
fn none_needs_human(workflow: &str, session: &str) -> String {
    let add = command(
        "orcnotes workflow status add",
        &[Arg::Name(workflow), Arg::Placeholder("<status>")],
        &format!(
            " --group waiting --needs-human {}",
            flag("session", session)
        ),
    );
    format!(
        "the workflow '{workflow}' has no status that needs the human, so add one with {} and a transition into it, make the human's step a child entry in a workflow that has one, or give the step to `agent` or `subagent`",
        code_span(&add)
    )
}

/// Refuses a change of the entry `row` that gives it a next step the human
/// takes, `next`, while the status it is in after the change doesn't need
/// the human. `from` is its status before the change when it stays in its
/// workflow, which the advice moves it from along a transition; `None` for
/// a change that moves it to another workflow or restores it, whose advice
/// gives the step to the agent first. Checked inside the change, after its
/// status and next step are written, so a refusal rolls both back.
pub(crate) fn ensure_placed(
    conn: &Connection,
    row: i64,
    next: Option<&NextStep>,
    from: Option<&str>,
) -> Result<()> {
    if !is_human(next) {
        return Ok(());
    }
    let (number, title, session, workflow_id, status, needs_human, group): (
        i64,
        String,
        String,
        i64,
        String,
        bool,
        String,
    ) = conn.query_row(
        "SELECT e.number, e.title, s.name, e.workflow_id, st.name, st.needs_human, st.status_group
           FROM entries e JOIN statuses st ON st.id = e.status_id
           JOIN sessions s ON s.id = e.session_id
          WHERE e.id = ?1",
        [row],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        },
    )?;
    if needs_human || group == StatusGroup::Done.as_str() {
        return Ok(());
    }
    let workflow = workflow::get_by_id(conn, workflow_id)?;
    let id = entry_id(number);
    let statuses: Vec<String> = needing(&workflow)
        .iter()
        .map(|status| status.name.clone())
        .collect();
    let allowed = from
        .map(|from| workflow.allowed_from(from))
        .unwrap_or_default();
    let reachable: Vec<String> = statuses
        .iter()
        .filter(|status| allowed.contains(status))
        .cloned()
        .collect();
    // The step the command gave, as one shell word, so the advice runs as
    // given (agent-friction FR-011).
    let step = next.map_or_else(
        || "--next-step <text>".to_owned(),
        |next| flag("next-step", next.text()),
    );
    let flags = format!(
        " --human-note-file <path> {step} --next-by human {}",
        flag("session", &session)
    );
    let advice = match (from, reachable.first(), statuses.first()) {
        (None, _, Some(_)) => format!(
            "give the step to `agent` or `subagent` in this command, then move {id} to one that does ({}) with {}",
            statuses.join(", "),
            code_span(&advised_for_listed(
                "orcnotes entry status {} <status> {+}",
                &[&id, &flags],
                "<status>",
                statuses.iter().map(String::as_str)
            ))
        ),
        (Some(from), Some(target), _) => {
            // The move gives a reason where the status or the transition
            // requires one (review round 3 of #223, L2).
            let reason = if workflow.move_requires_reason(from, target) {
                " --reason <text>"
            } else {
                ""
            };
            format!(
                "move it there with {}, or give the step to `agent` or `subagent`",
                code_span(&command(
                    "orcnotes entry status",
                    &[Arg::Name(&id), Arg::Name(target)],
                    &format!("{reason}{flags}")
                ))
            )
        }
        (Some(from), None, Some(first)) => {
            // A transition out of a finished status reopens, so the one
            // advised requires a reason (review round 2 of #223).
            let reopens = workflow
                .statuses
                .iter()
                .any(|status| status.name == from && status.group == StatusGroup::Done);
            let add = command(
                "orcnotes workflow transition add",
                &[Arg::Name(&workflow.name)],
                &format!(
                    " {} {}{} {}",
                    flag("from", from),
                    flag("to", first),
                    if reopens { " --requires-reason" } else { "" },
                    flag("session", &session)
                ),
            );
            format!(
                "no transition from '{from}' reaches one ({}), so give the step to `agent` or `subagent` for now, or add one with {}",
                statuses.join(", "),
                code_span(&add)
            )
        }
        (_, _, None) => none_needs_human(&workflow.name, &session),
    };
    Err(Error::new(
        ErrorCode::HumanStepNeedsHumanStatus,
        format!("{RULE}, and {id} would be in '{status}', which doesn't need the human; {advice}"),
    )
    .with_details(json!({
        "entry": id,
        "title": title,
        "session": session,
        "workflow": workflow.name,
        "status": status,
        "statuses": statuses,
        "reachable": reachable,
    })))
}

/// Refuses follow-ups whose next step the human takes: a follow-up can't
/// take a human note, so it can't start in a status that needs the human.
pub(crate) fn ensure_no_human_follow_up(nexts: &[NextStep], session: &str) -> Result<()> {
    if !nexts.iter().any(|next| next.by() == NextBy::Human) {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::HumanStepNeedsHumanStatus,
        format!(
            "{RULE}, and a follow-up can't take a human note, so it can't start in one; create it with `--follow-up-by agent`, then move it with {}",
            // The statuses aren't known here, so the entry and status come
            // after `--`, which takes one starting with `-` too (review
            // round 3 of #223, L1).
            code_span(&command_with(
                "orcnotes entry status",
                &[Arg::Placeholder("<entry>"), Arg::Placeholder("<status>")],
                &format!(
                    " --human-note-file <path> --next-step <text> --next-by human {}",
                    flag("session", session)
                ),
                true
            ))
        ),
    )
    .with_details(json!({"entry": null, "session": session, "statuses": [], "reachable": []})))
}

/// The entries among `rows` whose next step the human takes and whose
/// status needs the human now, before a workflow-level change.
pub(crate) fn placed_rows(conn: &Connection, rows: &[i64]) -> Result<Vec<i64>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare_cached(
        "SELECT e.id FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.id IN (SELECT value FROM json_each(?1))
            AND e.deleted_at IS NULL AND e.next_by = 'human'
            AND st.needs_human = 1 AND st.status_group != 'done'
          ORDER BY e.id",
    )?;
    let rows = stmt
        .query_map([serde_json::to_string(rows)?], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// Refuses a workflow-level change that moved an entry of `before`, each
/// placed by [`placed_rows`] before it, to an unfinished status that
/// doesn't need the human, naming each with the `entry next` that gives
/// its step to the agent first.
pub(crate) fn ensure_still_placed(conn: &Connection, before: &[i64]) -> Result<()> {
    if before.is_empty() {
        return Ok(());
    }
    let displaced: Vec<(String, String, String, String, String)> = {
        let mut stmt = conn.prepare_cached(
            "SELECT e.number, e.title, s.name, w.name, st.name
               FROM entries e JOIN statuses st ON st.id = e.status_id
               JOIN workflows w ON w.id = e.workflow_id
               JOIN sessions s ON s.id = e.session_id
              WHERE e.id IN (SELECT value FROM json_each(?1))
                AND st.needs_human = 0 AND st.status_group != 'done'
              ORDER BY e.number",
        )?;
        stmt.query_map(params![serde_json::to_string(before)?], |r| {
            Ok((
                entry_id(r.get(0)?),
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    if displaced.is_empty() {
        return Ok(());
    }
    let commands: Vec<String> = displaced
        .iter()
        .map(|(id, _, session, _, _)| {
            advised_span(
                "orcnotes entry next {} --next-step <text> --next-by agent --session {}",
                &[&id, &session],
            )
        })
        .collect();
    Err(Error::new(
        ErrorCode::HumanStepNeedsHumanStatus,
        format!(
            "{RULE}, and this change would leave {} in a status that doesn't need the human; give each step to the agent first ({}), then run this change again",
            displaced
                .iter()
                .map(|(id, _, _, _, status)| format!("{id} in '{status}'"))
                .collect::<Vec<_>>()
                .join(", "),
            commands.join(", ")
        ),
    )
    .with_details(json!({
        "entries": displaced
            .iter()
            .map(|(id, title, session, workflow, status)| json!({
                "id": id,
                "title": title,
                "session": session,
                "workflow": workflow,
                "status": status,
            }))
            .collect::<Vec<_>>(),
    })))
}
