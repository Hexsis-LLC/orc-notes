//! `orcnotes link` and `orcnotes show`: building and opening references
//! (ADR 0003).

use crate::cli::{LinkCommand, ShowArgs};
use crate::commands::entry::{
    diff_output, entry_output, filter, human_note_output, version_output,
};
use crate::context::Context;
use crate::group::Part;
use crate::merged::Merges;
use crate::output::{CommandResult, Output, to_value};
use crate::render::{entry_line, fog_line, section, session_line};
use orcnotes_core::entry::{self, ListFilter};
use orcnotes_core::fog;
use orcnotes_core::instruction::Instruction;
use orcnotes_core::instruction_read;
use orcnotes_core::reference::{self, Reference, Target, ViewFilter};
use orcnotes_core::session;
use orcnotes_core::session_work;
use orcnotes_core::workspace;
use serde_json::json;

pub fn link(command: &LinkCommand, ctx: &mut Context) -> CommandResult {
    // An instruction's reference names its own workspace, or none for a
    // global or harness one, so it doesn't need the current workspace.
    if let LinkCommand::Instruction { instruction } = command {
        let locator = ctx.locator().ok();
        let built = ctx.read_db(|tx| {
            let within = locator
                .as_ref()
                .and_then(|locator| workspace::find(tx, locator).ok())
                .map(|found| found.id);
            instruction_read::reference_of_in(tx, instruction, within)
        })?;
        let data_dir = orcnotes_core::store::data_dir()?;
        let held = crate::holders::Holdings::read(&data_dir)?;
        let holder = match ctx.reading() {
            Some(copy) => crate::holders::Holder::Copy(copy.clone()),
            None => crate::holders::Holder::Here,
        };
        let built = if built.workspace.is_empty() {
            let qualifier = held.instruction_qualifier(&holder, instruction)?;
            built.on(qualifier)
        } else {
            let qualifier = held.qualifier(&holder, &built.workspace)?;
            built.on(qualifier)
        };
        let text = built.to_string();
        return Ok(Output::new(json!({"reference": text}), text));
    }
    let session_flag = ctx.session_flag.clone();
    let built = ctx.read(|tx, workspace| {
        let target = match command {
            LinkCommand::Workspace => Target::Workspace,
            LinkCommand::Session { name } => {
                Target::Session(session::find(tx, workspace, name)?.name)
            }
            LinkCommand::Entry {
                entry: id,
                version,
                human_note,
            } => {
                let found = entry::get(tx, workspace, id)?;
                match version {
                    _ if *human_note => Target::HumanNote(found.id),
                    Some(version) => {
                        entry::show_version(tx, workspace, id, *version)?;
                        Target::Version {
                            entry: found.id,
                            version: *version,
                        }
                    }
                    None => Target::Entry(found.id),
                }
            }
            LinkCommand::Compare {
                entry: id,
                from,
                to,
            } => {
                let found = entry::get(tx, workspace, id)?;
                entry::show_version(tx, workspace, id, *from)?;
                entry::show_version(tx, workspace, id, *to)?;
                Target::Compare {
                    entry: found.id,
                    from: *from,
                    to: *to,
                }
            }
            LinkCommand::View(args) => {
                let list = filter(args, session_flag.clone());
                entry::validate_filter(tx, workspace, &list)?;
                Target::View(ViewFilter {
                    session: list.session,
                    workflow: list.workflow,
                    status: list.status,
                    group: list.group,
                    needs_human: list.needs_human,
                    parent: list.parent,
                    text: list.text,
                    all: list.all,
                    deleted: list.deleted,
                })
            }
            LinkCommand::Instruction { .. } => unreachable!("built above"),
        };
        Ok(Reference::new(workspace.name.clone(), target))
    })?;
    // A reference names the owning machine when the workspace is another
    // machine's, or when another machine holds one with the same name
    // (sync-service FR-027).
    let data_dir = orcnotes_core::store::data_dir()?;
    let held = crate::holders::Holdings::read(&data_dir)?;
    let holder = match ctx.reading() {
        Some(copy) => crate::holders::Holder::Copy(copy.clone()),
        None => crate::holders::Holder::Here,
    };
    let built = {
        let qualifier = held.qualifier(&holder, &built.workspace)?;
        built.on(qualifier)
    };
    let text = built.to_string();
    Ok(Output::new(json!({"reference": text}), text))
}

pub fn show(args: &ShowArgs, ctx: &mut Context) -> CommandResult {
    let parsed = reference::parse(&args.reference)?;
    // The one resolver finds what the reference names, here or in another
    // machine's read-only copy (sync-service FR-027).
    let data_dir = orcnotes_core::store::data_dir()?;
    let held = crate::holders::Holdings::read(&data_dir)?;
    let located = held.resolve(&parsed)?;
    let notice = located.notice(&parsed);
    // An entry of a linked workspace says what was merged into it.
    let linked = match &parsed.target {
        Target::Entry(_) => crate::merged::of(&held, &located.holder, &parsed.workspace)?,
        _ => None,
    };
    let mut output = match &located.holder {
        crate::holders::Holder::Here => {
            let store = ctx.store()?;
            store.read(|tx| shown(tx, &parsed, linked.as_ref()))?
        }
        crate::holders::Holder::Copy(copy) => {
            crate::holders::set_reader(Some(copy.machine.clone()));
            let mut output = copy
                .open()?
                .read(|tx| shown(tx, &parsed, linked.as_ref()))?;
            crate::holders::fill_owners(&mut output.data, &copy.machine);
            output.held_on = Some((copy.held_on(), copy.line()));
            output
        }
    };
    output.notices.extend(notice);
    Ok(output)
}

/// What a reference names, read in `tx`.
fn shown(
    tx: &rusqlite::Connection,
    parsed: &Reference,
    linked: Option<&(Merges, Part)>,
) -> orcnotes_core::Result<Output> {
    if matches!(parsed.target, Target::Instruction(_)) {
        let found = instruction_read::resolve(tx, parsed)?;
        return Ok(instruction_output(&found));
    }
    {
        {
            let found = workspace::find_by_name(tx, &parsed.workspace)?;
            Ok(match &parsed.target {
                Target::Workspace => {
                    let sessions = session::list(tx, &found, false)?;
                    // Where it lives here, a repository's root or a folder
                    // (workspace-locations FR-001).
                    let location = workspace::location(tx, &found)?;
                    let text = format!(
                        "{}  {}\n{}",
                        found.name,
                        location
                            .as_ref()
                            .map_or("(folder not recorded yet)", |location| location
                                .path
                                .as_str()),
                        section("Open sessions", sessions.iter().map(session_line))
                    );
                    Output::new(
                        json!({"workspace": to_value(&found), "sessions": to_value(&sessions)}),
                        text,
                    )
                }
                Target::Session(name) => {
                    let found_session = session::find(tx, &found, name)?;
                    let summary = session_work::summary(tx, &found, &found_session)?;
                    let text = [
                        session_line(&summary.session),
                        section(
                            "Unfinished entries",
                            summary.unfinished.iter().map(entry_line),
                        ),
                        section("Fog", summary.fog.iter().map(fog_line)),
                    ]
                    .join("\n");
                    Output::new(to_value(&summary), text)
                }
                Target::Entry(id) => {
                    let shown = entry::get(tx, &found, id)?;
                    let mut deleted = Vec::new();
                    for linked in shown
                        .parent
                        .iter()
                        .chain(&shown.blocked_by)
                        .chain(&shown.related_to)
                    {
                        if entry::get(tx, &found, linked).is_ok_and(|other| other.deleted) {
                            deleted.push(linked.clone());
                        }
                    }
                    let fog_items = fog::list(tx, &found, None, Some(&shown.id))?;
                    match linked {
                        Some((merges, part)) => {
                            merges.shown_entry(part, shown, &deleted, &fog_items)
                        }
                        None => entry_output(&shown, &deleted, &fog_items),
                    }
                }
                Target::Version { entry: id, version } => {
                    version_output(&entry::show_version(tx, &found, id, *version)?)
                }
                Target::HumanNote(id) => {
                    let view = entry::human_note(tx, &found, id, None)?;
                    let mut output = human_note_output(&view, false);
                    if view.human_note.is_none() {
                        output.text = format!(
                            "The person asked for a human note on {}, and it has none; write one with `orcnotes entry human-note set {} --text <text>` (or `--file <path>`).",
                            view.entry, view.entry
                        );
                    }
                    output
                }
                Target::Compare {
                    entry: id,
                    from,
                    to,
                } => diff_output(&entry::diff(tx, &found, id, *from, Some(*to))?),
                Target::View(view) => {
                    let list = ListFilter {
                        session: view.session.clone(),
                        workflow: view.workflow.clone(),
                        status: view.status.clone(),
                        group: view.group,
                        needs_human: view.needs_human,
                        parent: view.parent.clone(),
                        text: view.text.clone(),
                        all: view.all,
                        deleted: view.deleted,
                        finished_for: None,
                    };
                    let entries = entry::list(tx, &found, &list)?;
                    let text = if entries.is_empty() {
                        "No entries match.".to_owned()
                    } else {
                        entries
                            .iter()
                            .map(entry_line)
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                    Output::new(json!({"entries": to_value(&entries)}), text)
                }
                Target::Instruction(_) => unreachable!("shown above"),
            })
        }
    }
}

/// An instruction a reference names: `<id> [<layer>, <cadence>] <text>`.
fn instruction_output(instruction: &Instruction) -> Output {
    let text = format!(
        "{} [{}, {}] {}",
        instruction.id,
        instruction.layer_label(),
        instruction.cadence,
        instruction.text
    );
    Output::new(json!({"instruction": to_value(instruction)}), text)
}
