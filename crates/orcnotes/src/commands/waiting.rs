//! `orcnotes waiting`: what waits on the human, for the workspace or the
//! session `--session` names (wake-triggers-deadlines FR-020 to FR-025).

use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::owner_suffix;
use orcnotes_core::clock;
use orcnotes_core::waiting::{self, NEED_HEADING, Waiting, WaitingItem};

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

/// The view as text: a `Waiting on you (<n>)` section, or `none` when
/// nothing waits. `copy` follows each command it quotes, to read the same
/// machine's copy.
pub fn text(read: &Waiting, copy: &str) -> String {
    let items = &read.waiting_on_human;
    if items.is_empty() {
        return "Waiting on you (0): none".to_owned();
    }
    let mut lines = vec![format!("Waiting on you ({}):", items.len())];
    for item in items {
        lines.extend(item_lines(item, copy));
    }
    lines.join("\n")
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
