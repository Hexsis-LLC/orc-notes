//! `orcnotes map`.

use crate::cli::MapArgs;
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use orcnotes_core::map::{self, Map, MapFog, MapNode, MapScope};
use orcnotes_core::session;

pub fn run(args: &MapArgs, ctx: &mut Context) -> CommandResult {
    let session = ctx.session_flag.clone();
    let built = ctx.read(|tx, workspace| {
        // A session filter must name a session that exists; `--entry` never
        // comes with one (`Command::only_checks_session`).
        session::filter_row(tx, workspace, session.as_deref())?;
        let scope = match (&args.entry, &session) {
            (Some(entry), _) => MapScope::Entry(entry),
            (None, Some(session)) => MapScope::Session(session),
            (None, None) => MapScope::Workspace,
        };
        map::map(tx, workspace, scope)
    })?;
    Ok(Output::new(to_value(&built), text(&built)))
}

/// A map as an indented tree, each parent's roll-up after its title (spec
/// FR-054).
pub fn text(built: &Map) -> String {
    let mut lines = Vec::new();
    if let Some(entry) = &built.entry {
        node(entry, 0, &mut lines);
    }
    for session in &built.sessions {
        lines.push(format!("Session {}", session.session));
        for entry in &session.entries {
            node(entry, 1, &mut lines);
        }
        fog(&session.fog, 1, true, &mut lines);
        if session.entries.is_empty() && session.fog.is_empty() {
            lines.push("  (empty)".to_owned());
        }
    }
    if lines.is_empty() {
        lines.push("The map is empty.".to_owned());
    }
    lines.join("\n")
}

fn node(entry: &MapNode, depth: usize, lines: &mut Vec<String>) {
    let mut line = format!(
        "{}{} [{}] {}",
        "  ".repeat(depth),
        entry.id,
        entry.status,
        entry.title
    );
    if let Some(rollup) = &entry.rollup {
        line.push_str(&format!(
            "  {} waiting on you · {} fog · {}/{} done",
            rollup.waiting_on_human, rollup.open_fog, rollup.done, rollup.total
        ));
    }
    if !entry.blocked_by_open.is_empty() {
        let open = entry.blocked_by_open.join(", ");
        line.push_str(&format!("  (blocked by {open})"));
    }
    if entry.needs_human {
        line.push_str("  (needs the human)");
    }
    lines.push(line);
    for child in &entry.children {
        node(child, depth + 1, lines);
    }
    fog(&entry.fog, depth + 1, false, lines);
}

/// Each fog item as a line; at a session's top level (`top_level`), an item
/// that is on an entry the map doesn't show it under names that entry.
fn fog(items: &[MapFog], depth: usize, top_level: bool, lines: &mut Vec<String>) {
    for item in items {
        let mut line = format!("{}? {} {}", "  ".repeat(depth), item.id, item.title);
        if top_level && let Some(entry) = &item.entry {
            line.push_str(&format!("  (on {entry})"));
        }
        if item.resolution.is_some() {
            line.push_str(&format!(
                "  (dismissed: {})",
                item.reason.as_deref().unwrap_or("no reason recorded")
            ));
        }
        lines.push(line);
    }
}
