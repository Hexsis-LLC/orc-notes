//! Text renderings shared by several commands.

use orcnotes_core::clock;
use orcnotes_core::entry::EntrySummary;
use orcnotes_core::fog::{FogEvent, FogItem, Resolution};
use orcnotes_core::log::LogLine;
use orcnotes_core::next_step::NextBy;
use orcnotes_core::removal::LOG_AFTER_DAYS;
use orcnotes_core::session::{EventKind, Session, SessionEvent};
use orcnotes_core::types::StatusGroup;
use orcnotes_core::version::Snapshot;

/// One entry as a list line.
pub fn entry_line(entry: &EntrySummary) -> String {
    let owner = owner_suffix(&entry.owner);
    let mut line = format!(
        "{}  [{}/{}]  {}  (session {}{owner}, changed {})",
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
    if let Some(counts) = entry.checklist {
        let total = counts.open + counts.ticked + counts.waived;
        line.push_str(&format!("  checklist {}/{total}", total - counts.open));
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
/// next step changed or was confirmed)`, or `None` for one that isn't
/// drifting (spec FR-014).
pub fn drift_marker(drifting: bool, drift_count: i64) -> Option<String> {
    drifting.then(|| {
        format!("drifting ({drift_count} log lines since the next step changed or was confirmed)")
    })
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
        if let Some(marker) = park_marker(
            entry.parked,
            entry.revisit_at.as_deref(),
            entry.wake_on.as_ref(),
        ) {
            line.push_str(&format!("  {marker}"));
        }
        if let Some(marker) = deadline_marker(entry.deadline_at.as_deref(), entry.deadline_state) {
            line.push_str(&format!("  {marker}"));
        }
    } else if let Some(marker) = deadline_marker(entry.deadline_at.as_deref(), entry.deadline_state)
    {
        line.push_str(&format!("  {marker}"));
    }
    line
}

/// An entry's park as text (retro-findings FR-035, wake-triggers-deadlines
/// FR-011): while it is parked, `parked until <time> (in 2d)`, `parked
/// until e9 finishes`, or `parked until e9 finishes or <time> (in 2d)`;
/// once the park has ended, `park ended: e9 finished` or `revisit <time>
/// (passed)`; or `None` for an entry with no park.
pub fn park_marker(
    parked: bool,
    revisit_at: Option<&str>,
    wake_on: Option<&orcnotes_core::park::WakeOn>,
) -> Option<String> {
    let time = |at: &str| match clock::seconds_since(at) {
        Some(since) if since < 0 => format!("{at} (in {})", clock::span(-since)),
        _ => format!("{at} (passed)"),
    };
    if parked {
        return Some(match (wake_on, revisit_at) {
            (Some(wake), Some(at)) => {
                format!("parked until {} finishes or {}", wake.entry, time(at))
            }
            (Some(wake), None) => format!("parked until {} finishes", wake.entry),
            (None, Some(at)) => format!("parked until {}", time(at)),
            (None, None) => return None,
        });
    }
    match (wake_on, revisit_at) {
        (Some(wake), _) if wake.finished => Some(format!("park ended: {} finished", wake.entry)),
        (_, Some(at)) => Some(format!("revisit {}", time(at))),
        _ => None,
    }
}

/// An entry's deadline as text (wake-triggers-deadlines FR-018, FR-019):
/// `deadline <time> (in 5d)`, `deadline <time> (in 1d, near)`, or
/// `deadline <time> (passed 3h ago)` while it is unfinished, and `deadline
/// <time> (met)` or `(missed)` once it finished; `None` without one.
pub fn deadline_marker(
    deadline_at: Option<&str>,
    state: Option<orcnotes_core::deadline::DeadlineState>,
) -> Option<String> {
    use orcnotes_core::deadline::{DeadlineState, relative};
    let at = deadline_at?;
    let how = match state {
        Some(state @ (DeadlineState::Met | DeadlineState::Missed)) => state.as_str().to_owned(),
        Some(DeadlineState::Near) => format!("{}, near", relative(at, &clock::now())),
        _ => relative(at, &clock::now()),
    };
    Some(format!("deadline {at} ({how})"))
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

/// How a line that declares it promises nothing is marked (agent-friction
/// FR-018).
pub const NO_PROMISE: &str = "(no promise)";

/// One log line: its age, session, text, the entries it names, and
/// [`NO_PROMISE`] when it declares it promises nothing, then the follow-ups
/// it created on a line of their own. Further lines of a multi-line text
/// are indented under it.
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
    if line.no_promise {
        rendered.push_str(&format!("  {NO_PROMISE}"));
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
    let on = machine_of(session.machine.as_ref())
        .map(|machine| format!(", on {machine}"))
        .unwrap_or_default();
    format!(
        "{}  ({}, {state}{on})  {} unfinished, {} fog  last activity {}",
        session.name,
        session.harness,
        session.unfinished_count,
        session.fog_count,
        clock::age(&session.last_activity_at)
    )
}

/// The machine a row names, or else the one whose work is read, when one
/// is known (sync-service FR-029).
/// An entry owner's harness and machine after its session's name, as
/// ` (claude-code) on mac`, once a machine is known: on a connected
/// machine, or reading another's copy (sync-service FR-029); empty
/// otherwise.
pub fn owner_suffix(owner: &orcnotes_core::entry::Owner) -> String {
    machine_of(owner.machine.as_ref())
        .map(|machine| format!(" ({}) on {machine}", owner.harness))
        .unwrap_or_default()
}

fn machine_of(machine: Option<&orcnotes_core::machine::MachineRef>) -> Option<String> {
    machine
        .map(|machine| machine.name.clone())
        .or_else(|| crate::holders::reader().map(|machine| machine.name))
}

/// What a list that reaches back past `before` says of the log lines that
/// may be gone from it (prune-old-work FR-019).
pub fn lines_removed(before: &str) -> String {
    format!(
        "(Older lines, up to {}, may have been removed. A line goes after {LOG_AFTER_DAYS} days, once a retro has followed it.)",
        clock::date(before)
    )
}

/// What a read from before `before` says of the settled checkpoints that may
/// be gone from it (prune-old-work FR-019).
pub fn checkpoints_removed(before: &str) -> String {
    format!(
        "Checkpoints settled up to {} may have been removed, so there can have been more than these. One goes after {LOG_AFTER_DAYS} days, once a retro has followed it.",
        clock::date(before)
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
    /// The entry's checklist as the version left it, and when the version
    /// was written, which says which items it added, ticked, or waived:
    /// every row one write touches carries its one time. Without them a
    /// checklist change reads `checklist changed`.
    pub checklist: &'a [orcnotes_core::checklist::ChecklistItem],
    pub written_at: Option<&'a str>,
    /// The note of a version that confirmed the next step is still right,
    /// which its change names; without it the change reads `next step
    /// confirmed`.
    pub confirmed: Option<&'a str>,
    /// Whether the version kept the human note unchanged, which its changes
    /// end with as `human note kept` (agent-friction FR-022).
    pub human_note_kept: bool,
}

impl<'a> From<&'a Snapshot> for EntryState<'a> {
    fn from(snapshot: &'a Snapshot) -> Self {
        Self {
            workflow: &snapshot.workflow,
            status: &snapshot.status,
            session: &snapshot.session,
            deleted: snapshot.deleted,
            has_next_step: snapshot.next_step.is_some(),
            checklist: &snapshot.checklist,
            written_at: None,
            confirmed: None,
            human_note_kept: false,
        }
    }
}

impl<'a> EntryState<'a> {
    /// The same state, of a version written at `written_at`.
    pub fn at(mut self, written_at: &'a str) -> Self {
        self.written_at = Some(written_at);
        self
    }

    /// The same state, with `note` as the note of its next step's
    /// confirmation.
    pub fn confirming(mut self, note: Option<&'a str>) -> Self {
        self.confirmed = note;
        self
    }

    /// The same state, of a version that kept the human note unchanged
    /// when `kept`.
    pub fn keeping_note(mut self, kept: bool) -> Self {
        self.human_note_kept = kept;
        self
    }
}

/// Whether `changed` is only a confirmation that the next step is still
/// right, whose reason its change already names, so it isn't repeated.
pub fn only_confirms(changed: &[String]) -> bool {
    matches!(changed, [field] if field == orcnotes_core::entry::NEXT_STEP_CONFIRMED_FIELD)
}

/// A checklist change in words, such as `checklist: added 3, 4; ticked 5`
/// (retro-findings FR-018).
fn checklist_change(state: &EntryState<'_>) -> String {
    use orcnotes_core::checklist::ItemState;
    let Some(at) = state.written_at else {
        return "checklist changed".to_owned();
    };
    let numbers = |keep: &dyn Fn(&orcnotes_core::checklist::ChecklistItem) -> bool| {
        state
            .checklist
            .iter()
            .filter(|item| keep(item))
            .map(|item| item.number.to_string())
            .collect::<Vec<_>>()
    };
    let parts: Vec<String> = [
        ("added", numbers(&|item| item.added_at == at)),
        (
            "ticked",
            numbers(&|item| {
                item.state == ItemState::Ticked && item.settled_at.as_deref() == Some(at)
            }),
        ),
        (
            "waived",
            numbers(&|item| {
                item.state == ItemState::Waived && item.settled_at.as_deref() == Some(at)
            }),
        ),
    ]
    .into_iter()
    .filter(|(_, numbers)| !numbers.is_empty())
    .map(|(verb, numbers)| format!("{verb} {}", numbers.join(", ")))
    .collect();
    if parts.is_empty() {
        "checklist changed".to_owned()
    } else {
        format!("checklist: {}", parts.join("; "))
    }
}

/// Each changed field in plain words, in the order given. A status change
/// already says which status the entry is in, so its status group and
/// needs-the-human flag aren't repeated. The wording stays true when a
/// workflow change, such as a status rename, changed the entry.
pub fn describe_changes(changed: &[String], state: &EntryState<'_>) -> Vec<String> {
    let status_changed = changed.iter().any(|field| field == "status");
    let next_step_changed = changed.iter().any(|field| field == "next_step");
    let kept = state.human_note_kept.then(|| "human note kept".to_owned());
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
            orcnotes_core::entry::NEXT_STEP_CONFIRMED_FIELD => Some(match state.confirmed {
                Some(note) => format!("next step confirmed: {note}"),
                None => "next step confirmed".to_owned(),
            }),
            "reopened" => Some("reopened".to_owned()),
            "checklist" => Some(checklist_change(state)),
            "revisit_at" => Some("revisit time changed".to_owned()),
            "wake_on" => Some("wake trigger changed".to_owned()),
            "park_reason" => Some("park reason changed".to_owned()),
            "deadline_at" => Some("deadline changed".to_owned()),
            other => Some(format!("{other} changed")),
        })
        .chain(kept)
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
