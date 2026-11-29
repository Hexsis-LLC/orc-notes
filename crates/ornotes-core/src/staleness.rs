//! Staleness rules agents declare, and what they enforce: an entry left in a
//! status longer than its check-within rule is overdue and holds its
//! session's writes (spec FR-038 to FR-040). Staleness is computed from the
//! stored times, never stored (ADR 0005).

use crate::clock;
use crate::entry::{self, EntrySummary, ListFilter};
use crate::error::{Error, ErrorCode, Result};
use crate::session::Session;
use crate::types::StalenessRule;
use crate::version::entry_id;
use crate::workflow::stored_rule;
use crate::workspace::Workspace;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::json;

/// An overdue entry, as `entry list --overdue` lists it: the entry, its
/// status's rule, and how many whole seconds past the rule it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OverdueEntry {
    #[serde(flatten)]
    pub entry: EntrySummary,
    pub check_within: StalenessRule,
    /// Whole seconds past the rule: the time since the entry's latest
    /// version, less the rule.
    pub overdue_by: i64,
}

/// One overdue entry, as the stored rows give it.
struct Overdue {
    number: i64,
    title: String,
    status: String,
    rule: StalenessRule,
    overdue_by: i64,
}

/// The overdue entries of the workspace, or of the session `session_id`
/// when given: live entries outside the done group, in a status with a
/// check-within rule, whose latest version is older than the rule. Most
/// overdue first, then by entry number.
fn overdue(conn: &Connection, workspace_id: i64, session_id: Option<i64>) -> Result<Vec<Overdue>> {
    let mut stmt = conn.prepare_cached(
        "SELECT e.number, e.title, st.name, e.updated_at, st.check_within_secs
           FROM entries e
           JOIN statuses st ON st.id = e.status_id
           JOIN sessions s ON s.id = e.session_id
          WHERE e.workspace_id = ?1 AND (?2 IS NULL OR e.session_id = ?2)
            AND s.deleted_at IS NULL AND e.deleted_at IS NULL
            AND st.status_group != 'done' AND st.check_within_secs IS NOT NULL",
    )?;
    let rows = stmt.query_map(params![workspace_id, session_id], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<i64>>(4)?,
        ))
    })?;
    let mut found = Vec::new();
    for row in rows {
        let (number, title, status, updated_at, secs) = row?;
        let (Some(rule), Some(age)) = (stored_rule(secs), clock::seconds_since(&updated_at)) else {
            continue;
        };
        let overdue_by = age - rule.secs();
        if overdue_by > 0 {
            found.push(Overdue {
                number,
                title,
                status,
                rule,
                overdue_by,
            });
        }
    }
    found.sort_by(|a, b| {
        b.overdue_by
            .cmp(&a.overdue_by)
            .then(a.number.cmp(&b.number))
    });
    Ok(found)
}

/// The overdue entries that match `filter`, in the workspace or the
/// filter's session, most overdue first (spec FR-039). Every filter value
/// must name something that exists, as for [`entry::list`].
pub fn list_overdue(
    conn: &Connection,
    workspace: &Workspace,
    filter: &ListFilter,
) -> Result<Vec<OverdueEntry>> {
    let matching = entry::list(conn, workspace, filter)?;
    let session = crate::session::filter_row(conn, workspace, filter.session.as_deref())?;
    Ok(overdue(conn, workspace.id, session)?
        .into_iter()
        .filter_map(|item| {
            let id = entry_id(item.number);
            matching
                .iter()
                .find(|summary| summary.id == id)
                .map(|summary| OverdueEntry {
                    entry: summary.clone(),
                    check_within: item.rule,
                    overdue_by: item.overdue_by,
                })
        })
        .collect())
}

/// Refuses a session write with `ENTRIES_OVERDUE` while the acting session
/// holds an overdue entry, listing each (spec FR-040). `resolving` is the
/// entry an `entry status`, `entry workflow`, `entry move`, or `entry touch`
/// acts on: when it is one of the overdue entries, the write resolves it and
/// isn't held, so an agent can always clear the refusal one entry at a time
/// (ADR 0006). Called inside the write's transaction, after the pending
/// instructions and before the work, since it reads nothing the work
/// changes first.
pub fn ensure_none_overdue(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    resolving: Option<&str>,
) -> Result<()> {
    let overdue = overdue(conn, workspace.id, Some(acting.id))?;
    if overdue.is_empty() {
        return Ok(());
    }
    let target = resolving.and_then(|id| entry::parse_id(id).ok());
    if target.is_some_and(|number| overdue.iter().any(|item| item.number == number)) {
        return Ok(());
    }
    let listed: Vec<String> = overdue
        .iter()
        .map(|item| {
            format!(
                "{} in '{}' (check within {}, overdue by {})",
                entry_id(item.number),
                item.status,
                item.rule,
                clock::span(item.overdue_by)
            )
        })
        .collect();
    let details: Vec<serde_json::Value> = overdue
        .iter()
        .map(|item| {
            json!({
                "id": entry_id(item.number),
                "title": item.title,
                "status": item.status,
                "check_within": item.rule,
                "overdue_by": item.overdue_by,
            })
        })
        .collect();
    Err(Error::new(
        ErrorCode::EntriesOverdue,
        format!(
            "the session '{}' holds overdue entries: {}; before any other write, resolve each: move it along its transitions (`ornotes entry status <entry> <status>`), touch it with a note on where it stands (`ornotes entry touch <entry> --note <text>`), or move it to another session (`ornotes entry move <entry> --to-session <session> --reason <text>`)",
            acting.name,
            listed.join(", ")
        ),
    )
    .with_details(json!({"session": acting.name, "entries": details})))
}
