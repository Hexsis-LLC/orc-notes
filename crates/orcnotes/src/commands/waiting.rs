//! `orcnotes waiting`: what waits on the human, then what is parked and what
//! is near or past its deadline, for the workspace or the session
//! `--session` names (wake-triggers-deadlines FR-020 to FR-025).

use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::{deadline_marker, owner_suffix, park_marker};
use orcnotes_core::clock;
use orcnotes_core::next_step::NextBy;
use orcnotes_core::waiting::{self, DeadlineItem, NEED_HEADING, ParkedItem, Waiting, WaitingItem};

pub fn run(ctx: &mut Context) -> CommandResult {
    let session = ctx.session_flag.clone();
    let read = ctx.read(|tx, workspace| waiting::read(tx, workspace, session.as_deref()))?;
    // Reading another machine's copy, the advice to read a note names the
    // same copy, so it runs as given.
    let copy = ctx.reading().map(|copy| {
        format!(
            " --workspace {} --machine {}",
            ctx.workspace_flag.as_deref().unwrap_or_default(),
            copy.machine.name
        )
    });
    Ok(Output::new(
        to_value(&read),
        text(&read, copy.as_deref().unwrap_or_default()),
    ))
}

/// The view as text: its `Waiting on you (<n>)`, `Parked (<n>)`, and
/// `Deadlines (<n>)` sections, apart by a blank line, each saying `none`
/// when it is empty. `copy` follows each command it quotes, to read the
/// same machine's copy.
pub fn text(read: &Waiting, copy: &str) -> String {
    [
        section("Waiting on you", &read.waiting_on_human, |item| {
            item_lines(item, copy)
        }),
        section("Parked", &read.parked, parked_lines),
        section("Deadlines", &read.deadlines, deadline_lines),
    ]
    .join("\n\n")
}

/// One section: its heading with how many items it has, then each item's
/// lines, or `none`.
fn section<T>(heading: &str, items: &[T], lines_of: impl Fn(&T) -> Vec<String>) -> String {
    if items.is_empty() {
        return format!("{heading} (0): none");
    }
    let mut lines = vec![format!("{heading} ({}):", items.len())];
    for item in items {
        lines.extend(lines_of(item));
    }
    lines.join("\n")
}

/// A next step as a line, as lists give it.
fn next_line(next_step: Option<&str>, next_by: Option<NextBy>) -> String {
    match (next_step, next_by) {
        (Some(text), Some(by)) => format!("    next ({by}): {text}"),
        _ => "    next: none".to_owned(),
    }
}

/// One parked entry: its line with how long it has been parked, then its
/// reason, its park, its trigger, its deadline, and its next step.
fn parked_lines(item: &ParkedItem) -> Vec<String> {
    let since = clock::seconds_since(&item.parked_since).unwrap_or(0).max(0);
    let mut lines = vec![
        format!(
            "  {}  {}  (session {}{}): parked {}, since {}",
            item.entry,
            item.title,
            item.session,
            owner_suffix(&item.owner),
            clock::span(since),
            item.parked_since,
        ),
        format!(
            "    reason: {}",
            item.park_reason.as_deref().unwrap_or("none recorded")
        ),
    ];
    if let Some(park) = park_marker(true, item.revisit_at.as_deref(), item.wake_on.as_ref()) {
        lines.push(format!("    {park}"));
    }
    if let Some(wake) = &item.wake_on {
        let state = if wake.finished {
            "finished"
        } else {
            "not finished"
        };
        lines.push(format!(
            "    trigger: {} {} ({state})",
            wake.entry, wake.title
        ));
    }
    if let Some(deadline) = deadline_marker(item.deadline_at.as_deref(), item.deadline_state) {
        lines.push(format!("    {deadline}"));
    }
    lines.push(next_line(item.next_step.as_deref(), item.next_by));
    lines
}

/// One entry near or past its deadline, then its next step.
fn deadline_lines(item: &DeadlineItem) -> Vec<String> {
    let deadline =
        deadline_marker(Some(&item.deadline_at), Some(item.deadline_state)).unwrap_or_default();
    vec![
        format!(
            "  {}  {}  (session {}{}): {deadline}",
            item.entry,
            item.title,
            item.session,
            owner_suffix(&item.owner),
        ),
        next_line(item.next_step.as_deref(), item.next_by),
    ]
}

/// One waiting entry: its line, then what its note asks, indented.
fn item_lines(item: &WaitingItem, copy: &str) -> Vec<String> {
    let mut lines = vec![format!(
        "  {}  [{}]  {}  (session {}{}): waiting {}, since {}",
        item.entry,
        item.status,
        item.title,
        item.session,
        owner_suffix(&item.owner),
        clock::span(item.waiting_secs),
        item.waiting_since,
    )];
    if let Some(deadline) = deadline_marker(item.deadline_at.as_deref(), item.deadline_state) {
        lines.push(format!("    {deadline}"));
    }
    match (&item.need, item.has_human_note) {
        (Some(need), _) => {
            lines.push(format!("    {NEED_HEADING}:"));
            lines.extend(need.lines().map(|line| {
                if line.is_empty() {
                    String::new()
                } else {
                    format!("      {line}")
                }
            }));
        }
        (None, true) => lines.push(format!(
            "    Its human note has no `## {NEED_HEADING}` section; read the note with `orcnotes entry human-note {}{copy}`.",
            item.entry
        )),
        (None, false) => lines.push("    It has no human note.".to_owned()),
    }
    lines
}
