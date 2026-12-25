//! `orcnotes entry`.

use crate::cli::{
    BodyArgs, ChecklistCommand, DeadlineCommand, EntryCommand, EntryListArgs, HumanNoteArgs,
    HumanNoteCommand, HumanNoteFlags, LinkArgs, LinkTarget, ListArgs, NextStepFlags,
    RequiredNextStep, UnlinkArgs,
};
use crate::consolidate;
use crate::context::{Context, Outcome};
use crate::joined;
use crate::output::{CommandResult, Output, to_value};
use crate::render::{
    EntryState, describe_changes, drift_marker, entry_line, entry_with_next_step, fog_line,
    next_step_line, only_confirms, reason_text, section,
};
use orcnotes_core::clock;
use orcnotes_core::entry::{
    self, ChangeNotes, Diff, Entry, EntryEdit, HumanNoteView, ListFilter, NewEntry, VersionDetail,
};
use orcnotes_core::finished;
use orcnotes_core::fog::{self, FogItem};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::park::ParkGiven;
use orcnotes_core::reference::Target;
use orcnotes_core::session::Session;
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::staleness;
use orcnotes_core::types::{HumanNote, Reason, StalenessRule};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cell::Cell;
use std::io::Read;

pub fn run(command: &EntryCommand, ctx: &mut Context) -> CommandResult {
    match command {
        EntryCommand::Add {
            title,
            workflow,
            status,
            body,
            human_note,
            next_step,
            part_of,
            blocked_by,
            related_to,
            deadline,
        } => {
            refuse_two_stdin_reads(body, human_note)?;
            let next_step = required_next_step(next_step)?;
            let new = NewEntry {
                title: title.clone(),
                workflow: workflow.clone(),
                status: status.clone(),
                body: read_body(body)?,
                parent: part_of.clone(),
                blocked_by: blocked_by.clone(),
                related_to: related_to.clone(),
                human_note: read_human_note(human_note)?,
                next_step: Some(next_step),
                deadline: deadline.clone(),
            };
            let (added, due) = ctx
                .session_write(|tx, workspace, session| entry::add(tx, workspace, session, &new))?;
            Ok(changed("Added", &added).with_instructions(due))
        }
        EntryCommand::Show { entry: id, version } => match version {
            Some(version) => {
                let detail =
                    ctx.read(|tx, workspace| entry::show_version(tx, workspace, id, *version))?;
                Ok(version_output(&detail))
            }
            None => {
                let (found, deleted_links, fog_items) = ctx.read(|tx, workspace| {
                    let found = entry::get(tx, workspace, id)?;
                    let fog_items = fog::list(tx, workspace, None, Some(&found.id))?;
                    let mut deleted = Vec::new();
                    for linked in found
                        .parent
                        .iter()
                        .chain(&found.blocked_by)
                        .chain(&found.related_to)
                    {
                        if entry::get(tx, workspace, linked).is_ok_and(|other| other.deleted) {
                            deleted.push(linked.clone());
                        }
                    }
                    Ok((found, deleted, fog_items))
                })?;
                let linked = ctx.group()?.and_then(|group| {
                    let part = group
                        .parts
                        .iter()
                        .find(|part| part.copy() == ctx.reading())?
                        .clone();
                    Some((group.merges(), part))
                });
                Ok(match linked {
                    Some((merges, part)) => {
                        merges?.shown_entry(&part, found, &deleted_links, &fog_items)
                    }
                    None => entry_output(&found, &deleted_links, &fog_items),
                })
            }
        },
        EntryCommand::List(args) => list(args, ctx),
        EntryCommand::Merge {
            entries,
            into,
            reason,
        } => Ok(consolidate::merge(ctx, entries, into, reason)?.output()),
        EntryCommand::Unmerge { entries, reason } => {
            Ok(consolidate::unmerge(ctx, entries, reason)?.output())
        }
        // Replayed, what it adds was read when it was written.
        EntryCommand::Adopt {
            adopting, reason, ..
        } if ctx.is_replaying() => {
            let (_, due) = ctx.session_write(|tx, workspace, session| {
                orcnotes_core::adopt::adopt(tx, workspace, session, adopting, reason)
            })?;
            Ok(Output::new(json!({}), String::new()).with_instructions(due))
        }
        EntryCommand::Adopt {
            entries,
            reason,
            workflow,
            status,
            ..
        } => {
            let fallback = consolidate::Fallback {
                workflow: workflow.as_deref(),
                status: status.as_deref(),
            };
            Ok(consolidate::adopt(ctx, entries, reason, &fallback)?.output())
        }
        EntryCommand::Edit {
            entry: id,
            title,
            body,
            append,
            clear_body,
            human_note,
            next_step,
            human_note_unchanged,
        } => {
            refuse_two_stdin_reads(body, human_note)?;
            let edit = EntryEdit {
                title: title.clone(),
                body: read_body(body)?,
                append: append.clone(),
                human_note: read_human_note(human_note)?,
                clear_body: *clear_body,
                next_step: optional_next_step(next_step)?,
                human_note_unchanged: *human_note_unchanged,
            };
            // An edit that gives the next step resolves its entry being
            // overdue, as `entry next` does; only `entry next` itself goes
            // through an open checkpoint for it (ADR 0006, FR-043).
            let options = match edit.next_step {
                Some(_) => WriteOptions::resolving(id),
                None => WriteOptions::on_entry(id),
            };
            entry_write(ctx, options, id, "Changed", |tx, workspace, session| {
                entry::edit(tx, workspace, session, id, &edit)
            })
        }
        EntryCommand::Status {
            entry: id,
            status,
            reason,
            human_note,
            next_step,
            revisit,
            wake_on,
        } => {
            let reason = optional_reason(reason)?;
            let human_note = read_human_note(human_note)?;
            let next_step = optional_next_step(next_step)?;
            let since = ctx.replayed_wake_since();
            let notes = ChangeNotes {
                reason: reason.as_ref(),
                human_note: human_note.as_ref(),
                next_step: next_step.as_ref(),
                park: ParkGiven {
                    revisit: revisit.as_deref(),
                    wake_on: wake_on.as_deref(),
                    since: since.as_ref(),
                    replaying: ctx.is_replaying(),
                    ..ParkGiven::default()
                },
            };
            let options = WriteOptions::resolving(id);
            let linked = Cell::new(None);
            let moved = entry_write(ctx, options, id, "Moved", |tx, workspace, session| {
                noting_link(&linked, tx, workspace, id, || {
                    entry::set_status_with(tx, workspace, session, id, status, notes)
                })
            });
            with_link_note(moved, linked)
        }
        EntryCommand::Transitions { entry: id } => {
            let (found, moves) = ctx.read(|tx, workspace| {
                Ok((
                    entry::get(tx, workspace, id)?,
                    entry::allowed_moves(tx, workspace, id)?,
                ))
            })?;
            let text = format!(
                "{} is in {}/{}; it can move to {}.",
                found.id,
                found.workflow,
                found.status,
                if moves.is_empty() {
                    "no other status".to_owned()
                } else {
                    moves
                        .iter()
                        .map(|allowed| {
                            if allowed.requires_reason {
                                format!("{} (requires a reason)", allowed.status)
                            } else {
                                allowed.status.clone()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            );
            let allowed: Vec<&str> = moves.iter().map(|m| m.status.as_str()).collect();
            let requires_reason: Vec<&str> = moves
                .iter()
                .filter(|m| m.requires_reason)
                .map(|m| m.status.as_str())
                .collect();
            Ok(Output::new(
                json!({
                    "entry": found.id,
                    "status": found.status,
                    "allowed": allowed,
                    "requires_reason": requires_reason,
                }),
                text,
            ))
        }
        EntryCommand::Workflow {
            entry: id,
            workflow,
            status,
            reason,
            human_note,
            next_step,
        } => {
            let reason = optional_reason(reason)?;
            let human_note = read_human_note(human_note)?;
            let next_step = optional_next_step(next_step)?;
            let notes = ChangeNotes {
                reason: reason.as_ref(),
                human_note: human_note.as_ref(),
                next_step: next_step.as_ref(),
                park: ParkGiven::default(),
            };
            let options = WriteOptions::resolving(id);
            entry_write(ctx, options, id, "Moved", |tx, workspace, session| {
                entry::set_workflow_with(tx, workspace, session, id, workflow, status, notes)
            })
        }
        EntryCommand::Move {
            entry: id,
            to_session,
            reason,
        } => {
            let reason = Reason::new(reason, "reason")?;
            let options = WriteOptions::resolving(id);
            let replaying = ctx.is_replaying();
            entry_write(ctx, options, id, "Moved", |tx, workspace, session| {
                // The session it moves to, as the one it acts in, isn't one
                // this machine's held start also names (review round 2 of
                // PR #212, M).
                if !replaying {
                    crate::context::ensure_no_conflicting_start(tx, workspace, to_session)?;
                }
                entry::move_to_session(tx, workspace, session, id, to_session, &reason)
            })
        }
        EntryCommand::Next {
            entry: id,
            still_current: true,
            note,
            ..
        } => {
            // clap requires --note with --still-current.
            let note = Reason::new(note.as_deref().unwrap_or_default(), "note")?;
            let options = WriteOptions::confirming_next_step(id);
            let verb = "Confirmed the next step of";
            entry_write(ctx, options, id, verb, |tx, workspace, session| {
                entry::confirm_next_step(tx, workspace, session, id, &note)
            })
        }
        EntryCommand::Next {
            entry: id,
            next_step,
            next_by,
            runs_on,
            revisit,
            wake_on,
            reason,
            ..
        } => {
            // clap requires --next-step and --next-by without --still-current.
            let next_step = NextStep::new(
                next_step.as_deref().unwrap_or_default(),
                next_by.as_deref().unwrap_or_default(),
            )?
            .runs_on(runs_on.as_deref());
            let reason = optional_reason(reason)?;
            let options = WriteOptions::resolving(id).giving_next_step(Some(&next_step));
            let verb = "Changed the next step of";
            let since = ctx.replayed_wake_since();
            let park = ParkGiven {
                revisit: revisit.as_deref(),
                wake_on: wake_on.as_deref(),
                reason: reason.as_ref().map(Reason::as_str),
                since: since.as_ref(),
                replaying: ctx.is_replaying(),
            };
            let linked = Cell::new(None);
            let changed = entry_write(ctx, options, id, verb, |tx, workspace, session| {
                noting_link(&linked, tx, workspace, id, || {
                    entry::set_next_step_with(tx, workspace, session, id, &next_step, park)
                })
            });
            with_link_note(changed, linked)
        }
        EntryCommand::Touch {
            entry: id,
            note,
            revisit,
            wake_on,
        } => {
            let note = Reason::new(note, "note")?;
            let since = ctx.replayed_wake_since();
            let park = ParkGiven {
                revisit: revisit.as_deref(),
                wake_on: wake_on.as_deref(),
                since: since.as_ref(),
                replaying: ctx.is_replaying(),
                ..ParkGiven::default()
            };
            let linked = Cell::new(None);
            let (touched, due) = ctx.session_write_resolving(id, |tx, workspace, session| {
                noting_link(&linked, tx, workspace, id, || {
                    entry::touch_with(tx, workspace, session, id, &note, park)
                })
            })?;
            with_link_note(
                Ok(changed("Touched", &touched).with_instructions(due)),
                linked,
            )
        }
        EntryCommand::History { entry: id } => {
            let (history, linked) = ctx.read(|tx, workspace| {
                let linked = !orcnotes_core::sync::links::of(tx, workspace.id)?.is_empty();
                Ok((entry::history(tx, workspace, id)?, linked))
            })?;
            let text = history
                .iter()
                .map(|version| {
                    // The machine that wrote it, and a version the sync
                    // service may still renumber, in a workspace another
                    // machine links (sync-service FR-019); elsewhere the
                    // text reads as before machines synced, and the JSON
                    // says both everywhere.
                    let on = version
                        .written_on
                        .as_deref()
                        .filter(|_| linked)
                        .map(|machine| format!(" on {machine}"))
                        .unwrap_or_default();
                    let unsettled = if version.is_final || !linked {
                        ""
                    } else {
                        "  not final"
                    };
                    // A confirmation names its note in its change, so it
                    // isn't repeated as the reason.
                    let reason = if only_confirms(&version.changed) {
                        String::new()
                    } else {
                        format!("  ({})", reason_text(version.reason.as_deref()))
                    };
                    format!(
                        "v{}  {}  by {}{on}  {}{reason}{unsettled}",
                        version.version,
                        clock::age(&version.written_at),
                        version.session,
                        describe_changes(
                            &version.changed,
                            &EntryState::from(&version.snapshot)
                                .at(&version.written_at)
                                .confirming(version.reason.as_deref())
                                .keeping_note(version.human_note_unchanged),
                        )
                        .join("; "),
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Output::new(
                json!({"entry": id, "versions": to_value(&history)}),
                text,
            ))
        }
        EntryCommand::Diff {
            entry: id,
            from,
            to,
        } => {
            let diff = ctx.read(|tx, workspace| entry::diff(tx, workspace, id, *from, *to))?;
            Ok(diff_output(&diff))
        }
        EntryCommand::Delete { entries, reason } => {
            let reason = Reason::new(reason, "reason")?;
            let [id] = entries.as_slice() else {
                let deleted = ctx.delete_entries(entries, &reason)?;
                let lines: Vec<String> = deleted
                    .iter()
                    .map(|entry| changed_line("Deleted", entry))
                    .collect();
                return Ok(Output::new(
                    json!({"entries": to_value(&deleted)}),
                    lines.join("\n"),
                ));
            };
            let (deleted, due) = ctx
                .session_write_with(WriteOptions::deleting(id), |tx, workspace, session| {
                    entry::delete(tx, workspace, session, id, &reason)
                })?;
            Ok(changed("Deleted", &deleted).with_instructions(due))
        }
        EntryCommand::KeepFinished { reason } => {
            let reason = Reason::new(reason, "reason")?;
            let (logged, due) = ctx.session_write_with(
                WriteOptions::keeping_finished(),
                |tx, workspace, session| finished::keep(tx, workspace, session, &reason),
            )?;
            let text = format!(
                "Logged in {}: {}\nOrc Notes asks again once {} more have finished that long ago.",
                logged.line.session,
                logged.line.text.trim_end().replace('\n', "\n    "),
                finished::MORE
            );
            Ok(
                Output::new(json!({"log_line": to_value(&logged.line)}), text)
                    .with_instructions(due),
            )
        }
        EntryCommand::Restore {
            entry: id,
            reason,
            human_note,
            next_step,
        } => {
            let reason = Reason::new(reason, "reason")?;
            let human_note = read_human_note(human_note)?;
            let next_step = optional_next_step(next_step)?;
            let notes = ChangeNotes {
                reason: Some(&reason),
                human_note: human_note.as_ref(),
                next_step: next_step.as_ref(),
                park: ParkGiven::default(),
            };
            let options = WriteOptions::on_entry(id);
            let (restored, due) = ctx.session_write_with(options, |tx, workspace, session| {
                entry::restore_with(tx, workspace, session, id, notes)
            })?;
            Ok(changed("Restored", &restored).with_instructions(due))
        }
        EntryCommand::Reopen {
            entry: id,
            reason,
            human_note,
            next_step,
        } => {
            let reason = Reason::new(reason, "reason")?;
            let human_note = read_human_note(human_note)?;
            let next_step = required_next_step(next_step)?;
            let notes = ChangeNotes {
                reason: Some(&reason),
                human_note: human_note.as_ref(),
                next_step: Some(&next_step),
                park: ParkGiven::default(),
            };
            let options = WriteOptions::on_entry(id);
            let (reopened, due) = ctx.session_write_with(options, |tx, workspace, session| {
                entry::reopen(tx, workspace, session, id, notes)
            })?;
            Ok(changed("Reopened", &reopened).with_instructions(due))
        }
        EntryCommand::HumanNote(args) => human_note(args, ctx),
        EntryCommand::Checklist(command) => checklist(command, ctx),
        EntryCommand::Deadline(command) => deadline(command, ctx),
        EntryCommand::Link(args) => link(args, ctx),
        EntryCommand::Unlink(args) => unlink(args, ctx),
    }
}

/// `entry deadline set` and `entry deadline clear`: session writes on the
/// entry, so they go through while a checkpoint item about it is pending,
/// and settle its deadline items (wake-triggers-deadlines FR-013, FR-017).
/// A replayed set keeps its writer's judgement of the reason and the time
/// (FR-034).
fn deadline(command: &DeadlineCommand, ctx: &mut Context) -> CommandResult {
    let replaying = ctx.is_replaying();
    let (verb, written, due) = match command {
        DeadlineCommand::Set {
            entry: id,
            when,
            reason,
        } => {
            let reason = reason
                .as_deref()
                .map(|text| Reason::new(text, "reason"))
                .transpose()?;
            let (set, due) =
                ctx.session_write_with(WriteOptions::on_entry(id), |tx, workspace, session| {
                    orcnotes_core::deadline::set(
                        tx,
                        workspace,
                        session,
                        id,
                        when,
                        orcnotes_core::deadline::Given {
                            reason: reason.as_ref(),
                            replaying,
                        },
                    )
                })?;
            ("Set the deadline of", set, due)
        }
        DeadlineCommand::Clear { entry: id, reason } => {
            let reason = Reason::new(reason, "reason")?;
            let (cleared, due) =
                ctx.session_write_with(WriteOptions::on_entry(id), |tx, workspace, session| {
                    orcnotes_core::deadline::clear(tx, workspace, session, id, &reason)
                })?;
            ("Cleared the deadline of", cleared, due)
        }
    };
    let mut output = changed(verb, &written);
    if let Some(marker) =
        crate::render::deadline_marker(written.deadline_at.as_deref(), written.deadline_state)
    {
        output.text = format!("{}\n  {marker}", output.text);
    }
    Ok(output.with_instructions(due))
}

/// `entry checklist add`, `tick`, and `waive`: writes to the entry they
/// name, which go through an open checkpoint for a pending item's entry
/// (retro-findings FR-010 to FR-012, FR-019).
fn checklist(command: &ChecklistCommand, ctx: &mut Context) -> CommandResult {
    match command {
        ChecklistCommand::Add {
            entry: id,
            texts,
            from_file,
        } => {
            let texts = match from_file {
                Some(path) => orcnotes_core::checklist::lines(&read_text(path)?),
                None => texts.clone(),
            };
            let (added, due) =
                ctx.session_write_with(WriteOptions::on_entry(id), |tx, workspace, session| {
                    orcnotes_core::checklist::add(tx, workspace, session, id, &texts)
                })?;
            let verb = format!(
                "Added {} checklist item{} to",
                texts.len(),
                if texts.len() == 1 { "" } else { "s" }
            );
            Ok(changed(&verb, &added).with_instructions(due))
        }
        ChecklistCommand::Tick {
            entry: id,
            item,
            evidence,
        } => {
            let evidence = Reason::new(evidence, "evidence")?;
            let (ticked, due) =
                ctx.session_write_with(WriteOptions::on_entry(id), |tx, workspace, session| {
                    orcnotes_core::checklist::tick(tx, workspace, session, id, *item, &evidence)
                })?;
            Ok(
                changed(&format!("Ticked checklist item {item} of"), &ticked)
                    .with_instructions(due),
            )
        }
        ChecklistCommand::Waive {
            entry: id,
            items,
            reason,
        } => {
            let reason = Reason::new(reason, "reason")?;
            let (waived, due) =
                ctx.session_write_with(WriteOptions::on_entry(id), |tx, workspace, session| {
                    orcnotes_core::checklist::waive(tx, workspace, session, id, items, &reason)
                })?;
            let numbers = items
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            Ok(changed(
                &format!(
                    "Waived checklist item{} {numbers} of",
                    if items.len() == 1 { "" } else { "s" }
                ),
                &waived,
            )
            .with_instructions(due))
        }
    }
}

/// The lines `entry show` prints for a checklist: a count, then each item
/// with its mark, and the evidence or reason of a settled one.
fn checklist_lines(items: &[orcnotes_core::checklist::ChecklistItem]) -> Vec<String> {
    use orcnotes_core::checklist::ItemState;
    if items.is_empty() {
        return Vec::new();
    }
    let open = items
        .iter()
        .filter(|item| item.state == ItemState::Open)
        .count();
    let mut lines = vec![format!(
        "  Checklist: {}/{} done, {open} open",
        items.len() - open,
        items.len()
    )];
    for item in items {
        lines.push(match item.state {
            ItemState::Open => format!("    [ ] {} {}", item.number, item.text),
            ItemState::Ticked => format!(
                "    [x] {} {} — evidence: {}",
                item.number,
                item.text,
                item.evidence.as_deref().unwrap_or("")
            ),
            ItemState::Waived => format!(
                "    [-] {} {} — waived: {}",
                item.number,
                item.text,
                item.reason.as_deref().unwrap_or("")
            ),
        });
    }
    lines
}

/// The link kind and target entry the `--part-of`, `--blocked-by`, or
/// `--related-to` flag names.
fn link_target(target: &LinkTarget) -> Result<(LinkKind, &String), Error> {
    match (&target.part_of, &target.blocked_by, &target.related_to) {
        (Some(target), _, _) => Ok((LinkKind::PartOf, target)),
        (_, Some(target), _) => Ok((LinkKind::BlockedBy, target)),
        (_, _, Some(target)) => Ok((LinkKind::RelatedTo, target)),
        _ => Err(Error::new(
            ErrorCode::Usage,
            "give --part-of, --blocked-by, or --related-to",
        )),
    }
}

/// `entry link`, which replaces the parent with `--replace --reason`.
fn link(args: &LinkArgs, ctx: &mut Context) -> CommandResult {
    let (kind, target) = link_target(&args.target)?;
    let reason = optional_reason(&args.reason)?;
    let options = WriteOptions::on_entry(&args.entry);
    let (linked, due) =
        ctx.session_write_with(options, |tx, workspace, session| match &reason {
            Some(reason) if args.replace => {
                link::replace_parent(tx, workspace, session, &args.entry, target, reason)
            }
            _ => link::link(tx, workspace, session, &args.entry, kind, target),
        })?;
    let mut output = changed("Linked", &linked);
    output.text = format!("Linked {} {} {target}.", linked.id, kind.label());
    Ok(output.with_instructions(due))
}

/// `entry unlink`, which always takes a reason.
fn unlink(args: &UnlinkArgs, ctx: &mut Context) -> CommandResult {
    let (kind, target) = link_target(&args.target)?;
    let reason = Reason::new(&args.reason, "reason")?;
    let options = WriteOptions::on_entry(&args.entry);
    let trigger = Cell::new(None);
    let (linked, due) = ctx.session_write_with(options, |tx, workspace, session| {
        trigger.set(
            entry::get(tx, workspace, &args.entry)?
                .wake_on
                .map(|wake| wake.entry),
        );
        link::unlink(
            tx,
            workspace,
            session,
            &args.entry,
            kind,
            Some(target),
            &reason,
        )
    })?;
    let mut output = changed("Unlinked", &linked);
    output.text = format!("Unlinked {} from {} {target}.", linked.id, kind.label());
    // Removing the link to the wake trigger clears the trigger
    // (wake-triggers-deadlines FR-007).
    if let Some(cleared) = trigger.into_inner()
        && linked.wake_on.is_none()
    {
        let still = match (&linked.revisit_at, linked.parked) {
            (Some(at), true) => format!("its revisit time still parks it until {at}"),
            _ => "nothing parks it now".to_owned(),
        };
        output.text.push_str(&format!(
            " {cleared} was the entry it waited on, so that wake trigger is cleared; {still}."
        ));
    }
    Ok(output.with_instructions(due))
}

/// `entry human-note <entry> [--version <n>]`, which shows the note, and
/// `entry human-note set`, which writes it.
fn human_note(args: &HumanNoteArgs, ctx: &mut Context) -> CommandResult {
    match &args.command {
        Some(HumanNoteCommand::Set {
            entry: id,
            text,
            file,
        }) => {
            let text = match (text, file) {
                (Some(text), _) => text.clone(),
                (_, Some(path)) => read_text(path)?,
                _ => {
                    return Err(Error::new(ErrorCode::Usage, "give --text or --file").into());
                }
            };
            let note = HumanNote::new(&text)?;
            let options = WriteOptions::on_entry(id);
            let mut output = entry_write(
                ctx,
                options,
                id,
                "Set the human note of",
                |tx, workspace, session| entry::set_human_note(tx, workspace, session, id, &note),
            )?;
            if output.data["changed"] == true {
                output.text = format!(
                    "Set the human note of {} (version {}).",
                    output.data["entry"]["id"].as_str().unwrap_or_default(),
                    output.data["entry"]["version"]
                );
            }
            Ok(output)
        }
        None => {
            let id = args.entry.as_deref().unwrap_or_default();
            let view =
                ctx.read(|tx, workspace| entry::human_note(tx, workspace, id, args.version))?;
            Ok(human_note_output(&view, args.version.is_some()))
        }
    }
}

/// An entry's human note as `entry human-note` prints it: the note, or a
/// line saying there is none.
pub fn human_note_output(view: &HumanNoteView, at_version: bool) -> Output {
    let text = match &view.human_note {
        Some(note) => note.trim_end().to_owned(),
        None if at_version => format!(
            "{} had no human note at version {}.",
            view.entry, view.version
        ),
        None => format!("{} has no human note.", view.entry),
    };
    Output::new(to_value(view), text)
}

/// Reads `--human-note`, or `--human-note-file` (`-` for standard input),
/// refusing a blank note.
pub fn read_human_note(flags: &HumanNoteFlags) -> Result<Option<HumanNote>, Error> {
    let text = match (&flags.human_note, &flags.human_note_file) {
        (Some(text), _) => text.clone(),
        (_, Some(path)) => read_text(path)?,
        _ => return Ok(None),
    };
    HumanNote::new(&text).map(Some)
}

/// Refuses `--body-file -` with `--human-note-file -`: standard input can be
/// read only once.
fn refuse_two_stdin_reads(body: &BodyArgs, flags: &HumanNoteFlags) -> Result<(), Error> {
    if body.body_file.as_deref() == Some("-") && flags.human_note_file.as_deref() == Some("-") {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "--body-file - and --human-note-file - both read standard input; read one of them from a file",
        ));
    }
    Ok(())
}

/// Reads a file's text, or standard input for `-`.
/// A command that records its operation keeps the text, so a replay never
/// reads the file (sync-service FR-015).
pub fn read_text(path: &str) -> Result<String, Error> {
    crate::operations::read_input(|| {
        if path == "-" {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            return Ok(text);
        }
        std::fs::read_to_string(path)
            .map_err(|error| Error::new(ErrorCode::Io, format!("couldn't read {path}: {error}")))
    })
}

/// The next step `--next-step` and `--next-by` give, where a command
/// requires them.
pub fn required_next_step(flags: &RequiredNextStep) -> Result<NextStep, Error> {
    Ok(NextStep::new(&flags.next_step, &flags.next_by)?.runs_on(flags.runs_on.as_deref()))
}

/// The next step `--next-step` and `--next-by` give, if they are given;
/// clap requires each with the other.
fn optional_next_step(flags: &NextStepFlags) -> Result<Option<NextStep>, Error> {
    match (&flags.next_step, &flags.next_by) {
        (Some(text), Some(by)) => Ok(Some(
            NextStep::new(text, by)?.runs_on(flags.runs_on.as_deref()),
        )),
        _ => Ok(None),
    }
}

/// An optional `--reason`, refused when blank.
fn optional_reason(reason: &Option<String>) -> Result<Option<Reason>, Error> {
    reason
        .as_deref()
        .map(|text| Reason::new(text, "reason"))
        .transpose()
}

/// Reads `--body`, or `--body-file` (`-` for standard input).
pub fn read_body(args: &BodyArgs) -> Result<Option<String>, Error> {
    if let Some(body) = &args.body {
        return Ok(Some(body.clone()));
    }
    args.body_file.as_deref().map(read_text).transpose()
}

/// The entry-list filter from `entry list` flags and the `--session` flag.
pub fn filter(args: &ListArgs, session: Option<String>) -> ListFilter {
    ListFilter {
        session,
        workflow: args.workflow.clone(),
        status: args.status.clone(),
        group: args.group,
        needs_human: args.needs_human,
        parent: args.parent.clone(),
        text: args.text.clone(),
        all: args.all,
        deleted: args.deleted,
        finished_for: None,
    }
}

/// `entry list`: the entries that match, then the open fog items of the
/// workspace or the `--session` session, so the routine check sees fog too.
/// With `--overdue`, only the overdue entries, each with how long it is
/// overdue.
pub fn list(args: &EntryListArgs, ctx: &mut Context) -> CommandResult {
    if args.overdue {
        return list_overdue(&args.filter, ctx);
    }
    let finished_for = args
        .finished_for
        .as_deref()
        .map(|text| StalenessRule::parse(text, "--finished-for"))
        .transpose()?;
    let filter = ListFilter {
        finished_for,
        ..filter(&args.filter, ctx.session_flag.clone())
    };
    let joined = ctx.each_part(|tx, workspace| {
        Ok((
            entry::list(tx, workspace, &filter)?,
            entry::finished_matches(tx, workspace, &filter)?,
            fog::list_open(tx, workspace, filter.session.as_deref(), None)?,
        ))
    })?;
    // One list, the latest changed first whichever machine changed it.
    let mut rows: Vec<(String, String, Value)> = Vec::new();
    let mut away = Vec::new();
    let mut finished: Option<i64> = None;
    let mut fog_lines = Vec::new();
    let mut open_fog = Vec::new();
    for read in &joined.reads {
        let (entries, part_finished, part_fog) = &read.value;
        let values = joined::marked(read.part.as_ref(), to_value(entries), |item| {
            joined::entry_in(item, "id")
        });
        for (entry, mut value) in entries.iter().zip(values) {
            if joined.merged_away(read, &entry.id, &mut away) {
                continue;
            }
            let line = as_named(read, entry);
            let mut line = entry_with_next_step(&line, 2) + &matched_in_line(entry);
            if let Some(part) = &read.part {
                let merged = joined.merges.describe(part, &entry.id, &mut value);
                if !merged.is_empty() {
                    line += &format!("\n{merged}");
                }
            }
            rows.push((entry.updated_at.clone(), line, value));
        }
        finished = match (finished, part_finished) {
            (Some(all), Some(more)) => Some(all + more),
            (all, more) => all.or(*more),
        };
        fog_lines.extend(part_fog.iter().map(|fog| match read.other() {
            Some(part) => format!("{} on {}", fog_line(fog), part.machine_name()),
            None => fog_line(fog),
        }));
        open_fog.extend(joined::marked(
            read.part.as_ref(),
            to_value(part_fog),
            |item| joined::session_in(item, "session"),
        ));
    }
    if joined.group.is_some() {
        rows.sort_by(|a, b| b.0.cmp(&a.0));
    }
    let (lines, entries): (Vec<String>, Vec<Value>) = rows
        .into_iter()
        .map(|(_, line, value)| (line, value))
        .unzip();
    let mut text = if entries.is_empty() {
        "No entries match.".to_owned()
    } else {
        lines.join("\n")
    };
    text.push_str(&finished_line(finished));
    if !open_fog.is_empty() {
        text.push_str("\n\n");
        text.push_str(&section("Open fog", fog_lines));
    }
    let mut data = json!({"entries": entries, "fog": open_fog});
    if let Some(finished) = finished {
        data["finished_matches"] = finished.into();
    }
    joined.describe_away(&away, &mut data, &mut text);
    joined.describe(&mut data, &mut text);
    Ok(Output::new(data, text))
}

/// `entry` as a joined list's text names it: another machine's by its
/// reference, since a short ID is each machine's own.
fn as_named<T>(read: &joined::Read<T>, entry: &entry::EntrySummary) -> entry::EntrySummary {
    let mut named = entry.clone();
    if let Some(part) = read.other() {
        named.id = part.reference(Target::Entry(entry.id.clone()));
        if named.owner.machine.is_none() {
            named.owner.machine = part.machine_ref();
        }
    }
    named
}

/// `entry list --overdue`: the overdue entries that match, most overdue
/// first, each with its status's rule and how long past it the entry is.
fn list_overdue(args: &ListArgs, ctx: &mut Context) -> CommandResult {
    let filter = filter(args, ctx.session_flag.clone());
    let joined = ctx.each_part(|tx, workspace| staleness::list_overdue(tx, workspace, &filter))?;
    let mut rows: Vec<(i64, String, Value)> = Vec::new();
    let mut away = Vec::new();
    for read in &joined.reads {
        let values = joined::marked(read.part.as_ref(), to_value(&read.value), |item| {
            joined::entry_in(item, "id")
        });
        for (item, value) in read.value.iter().zip(values) {
            if joined.merged_away(read, &item.entry.id, &mut away) {
                continue;
            }
            rows.push((
                item.overdue_by,
                format!(
                    "{}  overdue by {} (check within {}){}",
                    entry_line(&as_named(read, &item.entry)),
                    clock::span(item.overdue_by),
                    item.check_within,
                    matched_in_line(&item.entry)
                ),
                value,
            ));
        }
    }
    if joined.group.is_some() {
        rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    }
    let (lines, overdue): (Vec<String>, Vec<Value>) = rows
        .into_iter()
        .map(|(_, line, value)| (line, value))
        .unzip();
    // No finished entry is ever overdue, so `--all` would list none here:
    // none is left out (review round 2 of #223, M).
    let finished = (filter.text.is_some() && !filter.all).then_some(0);
    let mut text = if overdue.is_empty() {
        "No entries are overdue.".to_owned()
    } else {
        lines.join("\n")
    };
    text.push_str(&finished_line(finished));
    let mut data = json!({"entries": overdue});
    if let Some(finished) = finished {
        data["finished_matches"] = finished.into();
    }
    joined.describe_away(&away, &mut data, &mut text);
    joined.describe(&mut data, &mut text);
    Ok(Output::new(data, text))
}

/// Where a text filter matched `entry`, as a line to follow its own, or
/// nothing without one (agent-friction FR-015).
fn matched_in_line(entry: &entry::EntrySummary) -> String {
    entry
        .matched_in
        .as_ref()
        .map(|places| format!("\n  matched in: {}", places.join(", ")))
        .unwrap_or_default()
}

/// The line that ends a text-filtered list when finished entries match too,
/// or nothing (agent-friction FR-016).
fn finished_line(finished: Option<i64>) -> String {
    match finished {
        Some(1) => "\n1 finished entry also matches; add --all to list it.".to_owned(),
        Some(n) if n > 1 => {
            format!("\n{n} finished entries also match; add --all to list them.")
        }
        _ => String::new(),
    }
}

/// Runs an entry write whose repeat is harmless (issue #141) and reports
/// it: `verb` and the entry it changed, or, when it asked for exactly the
/// state the entry is already in and so wrote nothing, the entry as it
/// stands and why nothing changed. `data.changed` says which. A repeat on an
/// overdue entry counts as a check of it instead, which writes a version
/// whose only changed field is `touched`, so it reports that it checked the
/// entry; with `--for`, it is refused with `NO_CHANGE`, as a repeat is.
fn entry_write(
    ctx: &mut Context,
    options: WriteOptions<'_>,
    id: &str,
    verb: &str,
    f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<Entry, Error>,
) -> CommandResult {
    // A check changes nothing the command asked for, so, like a repeat, it
    // carries out no instruction: with `--for` it is refused as a repeat,
    // which rolls it back (review round 2 of PR #146).
    let carrying_out = !ctx.carry_out.is_empty();
    let write = |tx: &Connection, workspace: &Workspace, session: &Session| {
        let entry = f(tx, workspace, session)?;
        let checked = entry::only_touched(tx, &entry)?;
        if checked && carrying_out {
            return Err(Error::new(
                ErrorCode::NoChange,
                format!(
                    "{} already has what this change gives, so on the overdue entry it would only count as a check; nothing changed",
                    entry.id
                ),
            )
            .with_details(json!({"entry": entry.id}))
            .as_repeat());
        }
        Ok((entry, checked))
    };
    match ctx.session_write_or_repeat(options, write)? {
        Outcome::Changed((entry, checked), due) => {
            let mut output = changed(verb, &entry);
            if checked {
                output.text = format!(
                    "Checked {}  [{}/{}]  {} (version {}): it already had what this change gives, but was overdue, so this counts as a check of it and restarts its clock.",
                    entry.id, entry.workflow, entry.status, entry.title, entry.version
                );
            }
            output.data["changed"] = json!(true);
            Ok(output.with_instructions(due))
        }
        Outcome::Unchanged(repeat) => {
            let entry = ctx.read(|tx, workspace| entry::get(tx, workspace, id))?;
            let text = format!(
                "Unchanged {}  [{}/{}]  {} (version {}): {}.",
                entry.id, entry.workflow, entry.status, entry.title, entry.version, repeat.message
            );
            Ok(Output::new(
                json!({"entry": to_value(&entry), "changed": false}),
                text,
            ))
        }
    }
}

/// Runs `write`, a write of the entry `id` that may park it, keeping in
/// `linked` the trigger it added the "blocked by" link to, if it added one
/// (wake-triggers-deadlines FR-004).
fn noting_link(
    linked: &Cell<Option<String>>,
    tx: &Connection,
    workspace: &Workspace,
    id: &str,
    write: impl FnOnce() -> Result<Entry, Error>,
) -> Result<Entry, Error> {
    let before = entry::get(tx, workspace, id)?.blocked_by;
    let entry = write()?;
    if let Some(wake) = &entry.wake_on
        && !before.contains(&wake.entry)
    {
        linked.set(Some(wake.entry.clone()));
    }
    Ok(entry)
}

/// `result` with a line saying which "blocked by" link the park added, if
/// it added one.
fn with_link_note(result: CommandResult, linked: Cell<Option<String>>) -> CommandResult {
    let mut output = result?;
    if let Some(trigger) = linked.into_inner() {
        output.text.push_str(&format!(
            " It is now blocked by {trigger}, the entry it waits on, as the park added that link."
        ));
    }
    Ok(output)
}

fn changed(verb: &str, entry: &Entry) -> Output {
    Output::new(json!({"entry": to_value(entry)}), changed_line(verb, entry))
}

fn changed_line(verb: &str, entry: &Entry) -> String {
    format!(
        "{verb} {}  [{}/{}]  {} (version {}).",
        entry.id, entry.workflow, entry.status, entry.title, entry.version
    )
}

/// An entry as `entry show` prints it, with its fog items: the open ones,
/// then the dismissed ones with their reasons.
/// Who owns an entry, as `entry show` prints it (sync-service FR-029):
/// `Owner: <session> (<harness>) on <machine>`, the machine being the
/// session's, or the one whose work is read when it records none.
pub fn owner_line(owner: &orcnotes_core::entry::Owner) -> String {
    let machine = owner
        .machine
        .as_ref()
        .map(|machine| machine.name.clone())
        .or_else(|| crate::holders::reader().map(|machine| machine.name))
        .unwrap_or_else(|| "this machine".to_owned());
    format!(
        "  Owner: {} ({}) on {machine}",
        owner.session, owner.harness
    )
}

pub fn entry_output(entry: &Entry, deleted_links: &[String], fog_items: &[FogItem]) -> Output {
    let mark = |id: &String| {
        if deleted_links.contains(id) {
            format!("{id} (deleted)")
        } else {
            id.clone()
        }
    };
    let list = |ids: &[String]| {
        if ids.is_empty() {
            "none".to_owned()
        } else {
            ids.iter().map(mark).collect::<Vec<_>>().join(", ")
        }
    };
    let mut lines = vec![
        format!(
            "{}  {}{}",
            entry.id,
            entry.title,
            if entry.deleted { "  (deleted)" } else { "" }
        ),
        format!(
            "  workflow {}, status {} ({}{}), session {}",
            entry.workflow,
            entry.status,
            entry.status_group.label(),
            if entry.needs_human {
                ", needs the human"
            } else {
                ""
            },
            entry.session
        ),
        format!(
            "  part of {}; blocked by {}; related to {}",
            entry
                .parent
                .as_ref()
                .map(mark)
                .unwrap_or_else(|| "none".to_owned()),
            list(&entry.blocked_by),
            list(&entry.related_to)
        ),
        format!(
            "  version {}, changed {}, created {}",
            entry.version,
            clock::age(&entry.updated_at),
            clock::age(&entry.created_at)
        ),
        owner_line(&entry.owner),
    ];
    if let Some(next) = next_step_line(
        entry.status_group,
        entry.deleted,
        entry.next_step.as_deref(),
        entry.next_by,
    ) {
        let mut line = match &entry.next_step_changed_at {
            Some(changed) if entry.next_step.is_some() => {
                format!("  {next}  (changed or confirmed {})", clock::age(changed))
            }
            _ => format!("  {next}"),
        };
        if let Some(marker) = drift_marker(entry.drifting, entry.drift_count) {
            line.push_str(&format!("  {marker}"));
        }
        if let Some(marker) = crate::render::park_marker(
            entry.parked,
            entry.revisit_at.as_deref(),
            entry.wake_on.as_ref(),
        ) {
            line.push_str(&format!("  {marker}"));
        }
        lines.push(line);
        if let Some(reason) = &entry.park_reason {
            lines.push(format!("  park reason: {reason}"));
        }
    }
    if let Some(marker) =
        crate::render::deadline_marker(entry.deadline_at.as_deref(), entry.deadline_state)
    {
        lines.push(format!("  {marker}"));
    }
    lines.extend(checklist_lines(&entry.checklist));
    if !fog_items.is_empty() {
        lines.push(format!(
            "  {}",
            section("fog", fog_items.iter().map(fog_line)).replace('\n', "\n  ")
        ));
    }
    if !entry.body.is_empty() {
        lines.push(String::new());
        lines.push(entry.body.trim_end().to_owned());
    }
    Output::new(
        json!({
            "entry": to_value(entry),
            "deleted_links": deleted_links,
            "fog": to_value(fog_items),
        }),
        lines.join("\n"),
    )
}

pub fn version_output(detail: &VersionDetail) -> Output {
    let snapshot = &detail.snapshot;
    let mut lines = vec![
        format!(
            "{} version {}  {}",
            detail.entry, detail.version, snapshot.title
        ),
        format!(
            "  written {} by {}; changed {}",
            clock::age(&detail.written_at),
            detail.session,
            detail.changed.join(", ")
        ),
        format!("  {}", reason_text(detail.reason.as_deref())),
        format!(
            "  workflow {}, status {}, session {}",
            snapshot.workflow, snapshot.status, snapshot.session
        ),
    ];
    if !snapshot.body.is_empty() {
        lines.push(String::new());
        lines.push(snapshot.body.trim_end().to_owned());
    }
    Output::new(json!({"version": to_value(detail)}), lines.join("\n"))
}

pub fn diff_output(diff: &Diff) -> Output {
    let show = |value: &Value| match value {
        Value::String(text) => format!("\"{text}\""),
        other => other.to_string(),
    };
    let mut lines = vec![format!(
        "{} version {} -> {}",
        diff.entry, diff.from, diff.to
    )];
    for item in &diff.reasons {
        lines.push(format!(
            "  v{}: {}",
            item.version,
            reason_text(item.reason.as_deref())
        ));
    }
    for change in &diff.fields {
        lines.push(format!(
            "  {}: {} -> {}",
            change.field,
            show(&change.before),
            show(&change.after)
        ));
    }
    if diff.human_note_changed {
        lines.push("  human note changed".to_owned());
    }
    match &diff.body_diff {
        Some(body) => {
            lines.push(String::new());
            lines.push(body.trim_end().to_owned());
        }
        None if diff.fields.is_empty() && !diff.human_note_changed => {
            lines.push("  no changes".to_owned())
        }
        None => {}
    }
    Output::new(json!({"diff": to_value(diff)}), lines.join("\n"))
}
