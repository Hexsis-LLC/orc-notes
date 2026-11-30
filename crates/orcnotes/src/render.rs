//! Text renderings shared by several commands.

use orcnotes_core::clock;
use orcnotes_core::entry::EntrySummary;
use orcnotes_core::fog::{FogEvent, FogItem, Resolution};
use orcnotes_core::log::LogLine;
use orcnotes_core::next_step::NextBy;
use orcnotes_core::session::{EventKind, Session, SessionEvent};
use orcnotes_core::types::StatusGroup;
use orcnotes_core::version::Snapshot;

/// One entry as a list line.
pub fn entry_line(entry: &EntrySummary) -> String {
    let mut line = format!(
        "{}  [{}/{}]  {}  (session {}, changed {})",
        entry.id,
        entry.workflow,
        entry.status,
        entry.title,
        entry.session,
        clock::age(&entry.updated_at)
    );
    if entry.needs_human {
        line.push_str("  needs the human");
    }
    if entry.deleted {
        line.push_str("  deleted");
    }
    line
}

/// An unfinished entry's next step as a line, such as `next (agent): Ship
/// it.`, or `next: none` when it has none; `None` for a finished or deleted
/// entry, which has none (spec FR-011).
pub fn next_step_line(
    status_group: StatusGroup,
    deleted: bool,
    next_step: Option<&str>,
    next_by: Option<NextBy>,
) -> Option<String> {
    if deleted || status_group == StatusGroup::Done {
        return None;
    }
    Some(match (next_step, next_by) {
        (Some(text), Some(by)) => format!("next ({by}): {text}"),
        _ => "next: none".to_owned(),
    })
}

/// The marker of a drifting entry, such as `drifting (3 log lines since the
/// next step changed)`, or `None` for one that isn't drifting (spec FR-014).
pub fn drift_marker(drifting: bool, drift_count: i64) -> Option<String> {
    drifting.then(|| format!("drifting ({drift_count} log lines since the next step changed)"))
}

/// One entry as a list line with its next step on the line under it,
/// indented by `indent` spaces, when it is unfinished, followed by its
/// drift marker when it is drifting.
pub fn entry_with_next_step(entry: &EntrySummary, indent: usize) -> String {
    let mut line = entry_line(entry);
    if let Some(next) = next_step_line(
        entry.status_group,
        entry.deleted,
        entry.next_step.as_deref(),
        entry.next_by,
    ) {
        line.push_str(&format!("\n{}{next}", " ".repeat(indent)));
        if let Some(marker) = drift_marker(entry.drifting, entry.drift_count) {
            line.push_str(&format!("  {marker}"));
        }
    }
    line
}

/// One fog item as a list line; a dismissed one says so, with its reason.
pub fn fog_line(fog: &FogItem) -> String {
    let mut line = match &fog.entry {
        Some(entry) => format!(
            "{}  {}  (session {}, on {entry})",
            fog.id, fog.title, fog.session
        ),
        None => format!(
            "{}  {}  (session {}, top level)",
            fog.id, fog.title, fog.session
        ),
    };
    match fog.resolution {
        Some(Resolution::Dismissed) => line.push_str(&format!(
            "  dismissed: {}",
            fog.reason.as_deref().unwrap_or("no reason recorded")
        )),
        Some(Resolution::Promoted) => line.push_str("  promoted"),
        None => {}
    }
    line
}

/// One fog event as a line: the fog item, what happened, who did it and
/// when, and the reason when one was given.
pub fn fog_event_line(event: &FogEvent) -> String {
    let field = |value: &serde_json::Value, key: &str| {
        value.get(key).and_then(|v| v.as_str()).map(str::to_owned)
    };
    let what = match event.kind.as_str() {
        "added" => "added".to_owned(),
        "retitled" => format!(
            "retitled from \"{}\"",
            field(&event.details, "from").unwrap_or_default()
        ),
        "moved" => {
            let to = &event.details["to"];
            let place = match field(to, "entry") {
                Some(entry) => format!(
                    "{entry} in session {}",
                    field(to, "session").unwrap_or_default()
                ),
                None => format!(
                    "the top level of session {}",
                    field(to, "session").unwrap_or_default()
                ),
            };
            format!("moved to {place}")
        }
        "promoted" => format!(
            "promoted to {}",
            field(&event.details, "entry").unwrap_or_default()
        ),
        other => other.to_owned(),
    };
    let mut line = format!(
        "{}  {}  {}  ({} by {})",
        event.fog,
        event.title,
        what,
        clock::age(&event.at),
        event.session
    );
    if let Some(reason) = &event.reason {
        line.push_str(&format!("  reason: {reason}"));
    }
    line
}

/// One log line: its age, session, text, and the entries it names, then
/// the follow-ups it created on a line of their own. Further lines of a
/// multi-line text are indented under it.
pub fn log_line(line: &LogLine) -> String {
    let mut rendered = format!(
        "{}  {}  {}",
        clock::age(&line.written_at),
        line.session,
        line.text.trim_end().replace('\n', "\n    ")
    );
    if !line.entries.is_empty() {
        rendered.push_str(&format!("  ({})", line.entries.join(", ")));
    }
    if !line.follow_ups.is_empty() {
        rendered.push_str(&format!(
            "\n    → follow-ups: {}",
            line.follow_ups.join(", ")
        ));
    }
    rendered
}

/// One session event: its age, session, and kind, with a harness change's
/// harnesses, its reason, and the acting session when another session made it.
pub fn session_event_line(event: &SessionEvent) -> String {
    let mut line = format!(
        "{}  {}  {}",
        clock::age(&event.at),
        event.session,
        event.kind.label()
    );
    if event.kind == EventKind::HarnessChanged
        && let Some(details) = &event.details
    {
        let harness = |key: &str| details.get(key).and_then(|value| value.as_str());
        if let (Some(from), Some(to)) = (harness("from"), harness("to")) {
            line.push_str(&format!(" from {from} to {to}"));
        }
    }
    if let Some(reason) = &event.reason {
        line.push_str(&format!(": {}", reason.trim_end().replace('\n', "\n    ")));
    }
    if let Some(acting) = &event.acting_session
        && *acting != event.session
    {
        line.push_str(&format!("  (by {acting})"));
    }
    line
}

/// One session as a list line.
pub fn session_line(session: &Session) -> String {
    let state = match session.state {
        orcnotes_core::session::SessionState::Open => "open",
        orcnotes_core::session::SessionState::Closed => "closed",
        orcnotes_core::session::SessionState::Deleted => "deleted",
    };
    format!(
        "{}  ({}, {state})  {} unfinished, {} fog  last activity {}",
        session.name,
        session.harness,
        session.unfinished_count,
        session.fog_count,
        clock::age(&session.last_activity_at)
    )
}

/// A titled block of lines, or nothing when there are none.
pub fn section(title: &str, lines: impl IntoIterator<Item = String>) -> String {
    let lines: Vec<String> = lines.into_iter().map(|line| format!("  {line}")).collect();
    if lines.is_empty() {
        format!("{title}: none")
    } else {
        format!("{title}:\n{}", lines.join("\n"))
    }
}

/// The entry's state that [`describe_changes`] names: as it is now for
/// `changes`, or as one version left it for a history.
pub struct EntryState<'a> {
    pub workflow: &'a str,
    pub status: &'a str,
    pub session: &'a str,
    pub deleted: bool,
    pub has_next_step: bool,
}

impl<'a> From<&'a Snapshot> for EntryState<'a> {
    fn from(snapshot: &'a Snapshot) -> Self {
        Self {
            workflow: &snapshot.workflow,
            status: &snapshot.status,
            session: &snapshot.session,
            deleted: snapshot.deleted,
            has_next_step: snapshot.next_step.is_some(),
        }
    }
}

/// Each changed field in plain words, in the order given. A status change
/// already says which status the entry is in, so its status group and
/// needs-the-human flag aren't repeated. The wording stays true when a
/// workflow change, such as a status rename, changed the entry.
pub fn describe_changes(changed: &[String], state: &EntryState<'_>) -> Vec<String> {
    let status_changed = changed.iter().any(|field| field == "status");
    let next_step_changed = changed.iter().any(|field| field == "next_step");
    changed
        .iter()
        .filter_map(|field| match field.as_str() {
            "created" => Some("created".to_owned()),
            "title" => Some("retitled".to_owned()),
            "body" => Some("body edited".to_owned()),
            "workflow" => Some(format!("workflow now {}", state.workflow)),
            "status" => Some(format!("status now {}", state.status)),
            "status_group" | "needs_human" if status_changed => None,
            "status_group" => Some("status group changed".to_owned()),
            "needs_human" => Some("needs-the-human flag changed".to_owned()),
            "session" => Some(format!("moved to session {}", state.session)),
            "parent" => Some("part-of link changed".to_owned()),
            "blocked_by" => Some("blocked-by links changed".to_owned()),
            "related_to" => Some("related-to links changed".to_owned()),
            "deleted" if state.deleted => Some("deleted".to_owned()),
            "deleted" => Some("restored".to_owned()),
            "human_note" => Some("human note changed".to_owned()),
            "touched" => Some("touched".to_owned()),
            "next_step" if state.has_next_step => Some("next step changed".to_owned()),
            "next_step" => Some("next step cleared".to_owned()),
            "next_by" if next_step_changed => None,
            "next_by" => Some("next step's owner changed".to_owned()),
            other => Some(format!("{other} changed")),
        })
        .collect()
}

/// A version's reason as text: `reason: <text>`, or `no reason recorded`.
pub fn reason_text(reason: Option<&str>) -> String {
    match reason {
        Some(reason) => format!("reason: {reason}"),
        None => "no reason recorded".to_owned(),
    }
}

/// The reasons recorded on several versions, such as `reason: <text>` for
/// one or `reasons: v2 <text>; v3 <text>` for several, or `None` when none
/// of them has one.
pub fn recorded_reasons(reasons: &[orcnotes_core::entry::VersionReason]) -> Option<String> {
    let recorded: Vec<(i64, &str)> = reasons
        .iter()
        .filter_map(|item| item.reason.as_deref().map(|reason| (item.version, reason)))
        .collect();
    match recorded.as_slice() {
        [] => None,
        [(_, reason)] => Some(format!("reason: {reason}")),
        _ => Some(format!(
            "reasons: {}",
            recorded
                .iter()
                .map(|(version, reason)| format!("v{version} {reason}"))
                .collect::<Vec<_>>()
                .join("; ")
        )),
    }
}
