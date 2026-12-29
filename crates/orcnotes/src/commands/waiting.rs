//! `orcnotes waiting`: what waits on the human, then what is parked and what
//! is near or past its deadline, for the workspace or the session
//! `--session` names (wake-triggers-deadlines FR-020 to FR-025).

use crate::context::Context;
use crate::joined::{Joined, entry_in, marked};
use crate::output::{CommandResult, Output, to_value};
use crate::render::{deadline_marker, owner_suffix, park_marker};
use orcnotes_core::clock;
use orcnotes_core::entry::Owner;
use orcnotes_core::next_step::NextBy;
use orcnotes_core::reference::Target;
use orcnotes_core::renamed::{advised_span, flag};
use orcnotes_core::waiting::{self, DeadlineItem, NEED_HEADING, ParkedItem, Waiting, WaitingItem};
use serde_json::{Value, json};

pub fn run(ctx: &mut Context) -> CommandResult {
    let session = ctx.session_flag.clone();
    let joined = ctx.each_part(|tx, workspace| waiting::read(tx, workspace, session.as_deref()))?;
    if joined.group.is_some() {
        return Ok(joined_output(&joined));
    }
    let read = &joined.reads[0].value;
    // Reading another machine's copy, the advice to read a note names the
    // same copy, so it runs as given.
    let copy = ctx.reading().map(|copy| {
        format!(
            "{} {}",
            flag(
                "workspace",
                ctx.workspace_flag.as_deref().unwrap_or_default()
            ),
            flag("machine", &copy.machine.name)
        )
    });
    Ok(Output::new(
        to_value(read),
        text(read, copy.as_deref().unwrap_or_default()),
    ))
}

/// What waits in every part of a linked workspace, as one view: another
/// machine's entries are marked with it, and named by their references,
/// since a short ID is each machine's own (sync-service FR-056).
fn joined_output(joined: &Joined<Waiting>) -> Output {
    let mut all = Waiting {
        waiting_on_human: Vec::new(),
        parked: Vec::new(),
        deadlines: Vec::new(),
    };
    let mut values: [Vec<Value>; 3] = Default::default();
    let mut away = Vec::new();
    for read in &joined.reads {
        let mut part = read.value.clone();
        part.waiting_on_human
            .retain(|item| !joined.merged_away(read, &item.entry, &mut away));
        part.parked
            .retain(|item| !joined.merged_away(read, &item.entry, &mut away));
        part.deadlines
            .retain(|item| !joined.merged_away(read, &item.entry, &mut away));
        let sections = [
            to_value(&part.waiting_on_human),
            to_value(&part.parked),
            to_value(&part.deadlines),
        ];
        for (all, section) in values.iter_mut().zip(sections) {
            all.extend(marked(read.part.as_ref(), section, |item| {
                entry_in(item, "entry")
            }));
        }
        if let Some(other) = read.other() {
            let name = |id: &mut String, owner: &mut Owner| {
                *id = other.reference(Target::Entry(id.clone()));
                owner.machine = owner.machine.take().or_else(|| other.machine_ref());
            };
            for item in &mut part.waiting_on_human {
                name(&mut item.entry, &mut item.owner);
            }
            for item in &mut part.parked {
                name(&mut item.entry, &mut item.owner);
            }
            for item in &mut part.deadlines {
                name(&mut item.entry, &mut item.owner);
            }
        }
        all.waiting_on_human.append(&mut part.waiting_on_human);
        all.parked.append(&mut part.parked);
        all.deadlines.append(&mut part.deadlines);
    }
    // Each section in the order one part gives it: longest waiting, park
    // ending soonest, deadline soonest.
    let at = |value: &Value, key: &str| {
        let time = value[key].as_str().map(str::to_owned);
        (time.is_none(), time)
    };
    let [mut waiting, mut parked, mut deadlines] = values;
    waiting.sort_by_key(|item| at(item, "waiting_since"));
    parked.sort_by_key(|item| at(item, "revisit_at"));
    deadlines.sort_by_key(|item| at(item, "deadline_at"));
    all.waiting_on_human
        .sort_by(|a, b| a.waiting_since.cmp(&b.waiting_since));
    all.parked
        .sort_by_key(|item| (item.revisit_at.is_none(), item.revisit_at.clone()));
    all.deadlines
        .sort_by(|a, b| a.deadline_at.cmp(&b.deadline_at));
    let mut data = json!({
        "waiting_on_human": waiting,
        "parked": parked,
        "deadlines": deadlines,
    });
    let mut text = text(&all, "");
    away.sort();
    away.dedup();
    joined.describe_away(&away, &mut data, &mut text);
    joined.describe(&mut data, &mut text);
    Output::new(data, text)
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
            "    Its human note has no `## {NEED_HEADING}` section; read the note with {}.",
            advised_span("orcnotes entry human-note {} {+}", &[&item.entry, &copy])
        )),
        (None, false) => lines.push("    It has no human note.".to_owned()),
    }
    lines
}
