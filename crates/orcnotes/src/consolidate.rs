//! `orcnotes entry merge`, `unmerge`, and `adopt`: an agent consolidating
//! two linked projects (sync-service FR-065). Orc Notes never decides what
//! is a duplicate. Each command writes only this machine's own part: a mark
//! that says one entry is merged into another, and for `adopt`, the new
//! entries that carry the others on. [`crate::merged`] works out what the
//! marks come to.

use crate::cli::{Command, EntryCommand};
use crate::context::Context;
use crate::group::{Group, Part, and};
use crate::merged::Merges;
use crate::output::Output;
use orcnotes_core::adopt::{self, Adopting};
use orcnotes_core::entry::{self, Entry};
use orcnotes_core::instruction::Instruction;
use orcnotes_core::next_step::{NextBy, NextStep};
use orcnotes_core::place;
use orcnotes_core::reference::{self, Target};
use orcnotes_core::renamed::{advised_span, flag};
use orcnotes_core::sync::group::{self, Mark};
use orcnotes_core::sync::operation::Ref;
use orcnotes_core::types::{Reason, StatusGroup};
use orcnotes_core::{Error, ErrorCode, Result, workflow};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// An entry of any part, found by what the command names it with.
struct Found {
    part: Part,
    gid: String,
    entry: Entry,
}

impl Found {
    fn reference(&self) -> String {
        self.part.reference(Target::Entry(self.entry.id.clone()))
    }

    /// As a command here names it: its ID for this machine's own.
    fn name(&self) -> String {
        if self.part.is_here() {
            self.entry.id.clone()
        } else {
            self.reference()
        }
    }

    fn as_ref(&self) -> Ref {
        Ref {
            gid: self.gid.clone(),
            was: self.reference(),
        }
    }

    fn data(&self) -> Value {
        json!({
            "entry": self.entry.id,
            "machine": self.part.machine,
            "reference": self.reference(),
            "title": self.entry.title,
        })
    }
}

/// The group this checkout's workspace is in, which each command here needs.
fn project(ctx: &mut Context, command: &str) -> Result<Group> {
    ctx.group()?.ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} works across the machines of a linked project, and this workspace isn't linked to another machine's; link it first with {}",
                advised_span("orcnotes entry {+}", &[&command]),
                advised_span(
                    "orcnotes workspace link <name> --machine <machine> --reason '<why>'",
                    &[]
                ),
            ),
        )
    })
}

/// The live entry `name` means: a reference's, this machine's own by its
/// short ID, or the only other part's that has one by it.
fn find(group: &Group, name: &str) -> Result<Found> {
    let read = |part: &Part, id: &str| {
        part.read(|tx, workspace| {
            let entry = entry::get_live(tx, workspace, id)?;
            let gid = tx.query_row("SELECT gid FROM entries WHERE id = ?1", [entry.row], |r| {
                r.get(0)
            })?;
            Ok(Found {
                part: part.clone(),
                gid,
                entry,
            })
        })
    };
    if name.starts_with(reference::PREFIX) {
        let parsed = reference::parse(name)?;
        let Target::Entry(id) = &parsed.target else {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("{name} doesn't name an entry"),
            ));
        };
        let part = group.parts.iter().find(|part| {
            part.workspace.name == parsed.workspace
                && match &parsed.machine {
                    Some(machine) => part.machine_name().eq_ignore_ascii_case(machine),
                    None => part.is_here(),
                }
        });
        return match part {
            Some(part) => read(part, id),
            None => Err(Error::new(
                ErrorCode::EntryNotFound,
                format!(
                    "{name} isn't in this project; {} lists what is",
                    advised_span("orcnotes entry list", &[])
                ),
            )
            .with_details(json!({"entry": name}))),
        };
    }
    let own = group.own().map(|part| read(part, name));
    let missing = match own {
        Some(Ok(found)) => return Ok(found),
        Some(Err(error)) if error.code != ErrorCode::EntryNotFound => return Err(error),
        Some(Err(error)) => error,
        None => Error::new(ErrorCode::EntryNotFound, format!("no entry {name}")),
    };
    let mut others: Vec<Found> = group
        .others()
        .filter_map(|part| read(part, name).ok())
        .collect();
    match others.len() {
        0 => Err(missing),
        1 => Ok(others.remove(0)),
        _ => {
            let references: Vec<String> = others.iter().map(Found::reference).collect();
            Err(Error::new(
                ErrorCode::ReferenceAmbiguous,
                format!(
                    "several machines have a '{name}'; name the one you mean by its reference: {}",
                    and(&references)
                ),
            ))
        }
    }
}

/// The entries `names` mean, each once.
fn find_all(group: &Group, names: &[String]) -> Result<Vec<Found>> {
    let mut found: Vec<Found> = Vec::new();
    for name in names {
        let one = find(group, name)?;
        if found.iter().all(|other| other.gid != one.gid) {
            found.push(one);
        }
    }
    Ok(found)
}

/// Changes this machine's own part's marks.
fn change_marks<T>(
    tx: &Connection,
    group: &Group,
    f: impl FnOnce(&mut group::Membership) -> Result<T>,
) -> Result<T> {
    let own = group.own().ok_or_else(|| {
        Error::new(
            ErrorCode::Storage,
            "this machine has no part of the project",
        )
    })?;
    let mut membership = group::read(tx, &own.gid)?;
    let value = f(&mut membership)?;
    group::write(tx, &own.gid, &membership)?;
    Ok(value)
}

/// What a command here did.
pub struct Done {
    pub data: Value,
    pub text: String,
    pub notices: Vec<String>,
    pub due: Vec<Instruction>,
}

impl Done {
    pub fn output(self) -> Output {
        let mut output = Output::new(self.data, self.text).with_instructions(self.due);
        output.notices.extend(self.notices);
        output
    }
}

/// Marks each of `names` as merged into `into`.
pub fn merge(ctx: &mut Context, names: &[String], into: &str, reason: &str) -> Result<Done> {
    let reason = Reason::new(reason, "reason")?;
    let group = project(ctx, "merge")?;
    let merges = group.merges()?;
    let into = find(&group, into)?;
    if let Some(kept) = merges.kept(&into.part, &into.entry.id) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} is itself merged into {kept}, so merge into that one; nothing was changed",
                into.name()
            ),
        ));
    }
    let found = find_all(&group, names)?;
    for one in &found {
        if one.gid == into.gid {
            return Err(Error::new(
                ErrorCode::LinkSelf,
                format!("{} can't be merged into itself", one.name()),
            ));
        }
        refuse_merged(&group, &merges, one)?;
    }
    let written_at = orcnotes_core::clock::now();
    ctx.store_write(|tx| {
        change_marks(tx, &group, |membership| {
            for one in &found {
                membership.merge(Mark {
                    entry: one.as_ref(),
                    into: into.as_ref(),
                    version: one.entry.version,
                    adopted: false,
                    reason: reason.as_str().to_owned(),
                    written_at: written_at.clone(),
                    undone: None,
                });
            }
            Ok(())
        })
    })?;
    let mut lines = vec![format!(
        "Merged {} into {}  {}: every machine's lists show only that one, once each syncs.",
        and(&found.iter().map(Found::name).collect::<Vec<_>>()),
        into.name(),
        into.entry.title
    )];
    for one in &found {
        if one.part.is_here() && one.entry.status_group != StatusGroup::Done {
            lines.push(format!(
                "{} is still unfinished here: {}.",
                one.entry.id,
                finishing(&one.part, &one.entry, &into.reference())?
            ));
        }
    }
    Ok(Done {
        data: json!({
            "merged": found.iter().map(Found::data).collect::<Vec<_>>(),
            "into": into.data(),
        }),
        text: lines.join("\n"),
        notices: Vec::new(),
        due: Vec::new(),
    })
}

/// Refuses one that's merged already, unless it changed since.
fn refuse_merged(group: &Group, merges: &Merges, one: &Found) -> Result<()> {
    let Some(mark) = merges
        .mark_on(&one.part, &one.entry.id)
        .filter(|mark| mark["changed_since"] != true)
    else {
        return Ok(());
    };
    // Only the machine that merged it takes that back.
    let unmerge = || {
        advised_span(
            "orcnotes entry unmerge {} --reason '<why>'",
            &[&one.reference()],
        )
    };
    let own = json!(group.own().map(|own| &own.machine));
    let unmerge = if mark["merged_by"]["id"] == own["id"] {
        unmerge()
    } else {
        place::elsewhere(unmerge)
    };
    Err(Error::new(
        ErrorCode::NoChange,
        format!(
            "{} is already merged into {}; nothing was changed. To merge it elsewhere, take that back first with {} on {}",
            one.name(),
            mark["reference"].as_str().unwrap_or_default(),
            unmerge,
            mark["merged_by"]["name"].as_str().unwrap_or("this machine")
        ),
    ))
}

/// Takes back this machine's marks on each of `names`.
pub fn unmerge(ctx: &mut Context, names: &[String], reason: &str) -> Result<Done> {
    let reason = Reason::new(reason, "reason")?;
    let group = project(ctx, "unmerge")?;
    let merges = group.merges()?;
    let found = find_all(&group, names)?;
    let written_at = orcnotes_core::clock::now();
    ctx.store_write(|tx| {
        change_marks(tx, &group, |membership| {
            for one in &found {
                if membership.unmerge(&one.gid, reason.as_str(), &written_at) {
                    continue;
                }
                let by = merges
                    .mark_on(&one.part, &one.entry.id)
                    .and_then(|mark| mark["merged_by"]["name"].as_str().map(str::to_owned));
                return Err(match by {
                    Some(by) => Error::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "{by} merged {}, so only {by} takes it back: run {} there; nothing was changed",
                            one.name(),
                            place::elsewhere(|| advised_span(
                                "orcnotes entry unmerge {} --reason '<why>'",
                                &[&one.reference()],
                            )),
                        ),
                    ),
                    None => Error::new(
                        ErrorCode::NoChange,
                        format!(
                            "{} isn't merged into another entry; nothing was changed",
                            one.name(),
                        ),
                    ),
                });
            }
            Ok(())
        })
    })?;
    Ok(Done {
        data: json!({"unmerged": found.iter().map(Found::data).collect::<Vec<_>>()}),
        text: format!(
            "{} {} shown on its own again, on every machine once it syncs.",
            and(&found.iter().map(Found::name).collect::<Vec<_>>()),
            if found.len() == 1 { "is" } else { "are each" }
        ),
        notices: Vec::new(),
        due: Vec::new(),
    })
}

/// Where an adopted entry starts when this part hasn't its workflow or
/// status.
pub struct Fallback<'a> {
    pub workflow: Option<&'a str>,
    pub status: Option<&'a str>,
}

/// Brings each of `names`, other machines' entries, into the acting
/// session, and marks each as merged into the new one. A finished one comes
/// as finished, so a project can be brought over whole.
pub fn adopt(
    ctx: &mut Context,
    names: &[String],
    reason: &str,
    fallback: &Fallback<'_>,
) -> Result<Done> {
    let checked = Reason::new(reason, "reason")?;
    let group = project(ctx, "adopt")?;
    let merges = group.merges()?;
    let found = find_all(&group, names)?;
    for one in &found {
        if one.part.is_here() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{} is this machine's own entry, so there's nothing to adopt; name another machine's by its reference. To take it into another session here, run {}",
                    one.entry.id,
                    advised_span(
                        "orcnotes entry move {} --to-session <name> --reason '<why>'",
                        &[&one.entry.id]
                    )
                ),
            ));
        }
        refuse_merged(&group, &merges, one)?;
    }
    let machine = group.own().map(|own| own.machine_name().to_owned());
    let mut adopting = Vec::new();
    for one in &found {
        adopting.push(content(ctx, one, &found, machine.as_deref(), fallback)?);
    }
    link_once(&mut adopting);
    let mut command = Command::Entry(EntryCommand::Adopt {
        entries: names.to_vec(),
        reason: reason.to_owned(),
        workflow: None,
        status: None,
        adopting: adopting.clone(),
    });
    let prepared = crate::operations::prepare(&mut command)?;
    ctx.record_as(command, prepared);
    let written_at = orcnotes_core::clock::now();
    let (added, due) = ctx.session_write(|tx, workspace, session| {
        let added = adopt::adopt(tx, workspace, session, &adopting, checked.as_str())?;
        change_marks(tx, &group, |membership| {
            for (one, new) in found.iter().zip(&added) {
                let gid: String =
                    tx.query_row("SELECT gid FROM entries WHERE id = ?1", [new.row], |r| {
                        r.get(0)
                    })?;
                let own = group
                    .own()
                    .map(|own| own.reference(Target::Entry(new.id.clone())));
                membership.merge(Mark {
                    entry: one.as_ref(),
                    into: Ref {
                        gid,
                        was: own.unwrap_or_default(),
                    },
                    version: one.entry.version,
                    adopted: true,
                    reason: checked.as_str().to_owned(),
                    written_at: written_at.clone(),
                    undone: None,
                });
            }
            Ok(())
        })?;
        Ok(added)
    })?;
    let lines: Vec<String> = found
        .iter()
        .zip(&added)
        .map(|(one, new)| {
            format!(
                "{}  [{}/{}]  {}  (from {})",
                new.id,
                new.workflow,
                new.status,
                new.title,
                one.reference()
            )
        })
        .collect();
    let notices = found
        .iter()
        .zip(&added)
        .filter(|(one, _)| one.entry.parked)
        .map(|(one, new)| {
            format!(
                "{} was parked on {}, and {} isn't: park it again if it still waits",
                one.reference(),
                one.part.machine_name(),
                new.id
            )
        })
        .collect();
    Ok(Done {
        data: json!({
            "adopted": found.iter().zip(&added).map(|(one, new)| json!({
                "entry": crate::output::to_value(new),
                "original": one.data(),
            })).collect::<Vec<_>>(),
        }),
        text: format!(
            "Adopted {}; every machine's lists show the new one in place of the original, once each syncs:\n{}",
            if added.len() == 1 {
                "1 entry".to_owned()
            } else {
                format!("{} entries", added.len())
            },
            lines.join("\n")
        ),
        notices,
        due,
    })
}

/// What the new entry takes from `one`, with its links to the others of
/// `found`.
fn content(
    ctx: &mut Context,
    one: &Found,
    found: &[Found],
    machine: Option<&str>,
    fallback: &Fallback<'_>,
) -> Result<Adopting> {
    let entry = &one.entry;
    let finished = entry.status_group == StatusGroup::Done;
    let human_note = one
        .part
        .read(|tx, workspace| entry::human_note(tx, workspace, &entry.id, None))?
        .human_note;
    let (workflow, status, needs_human) = ctx.read(|tx, workspace| {
        let own = |workflow: &str, status: &str| -> Result<(String, String, bool)> {
            let workflow = workflow::get(tx, workspace, workflow)?;
            let status = workflow.status(status)?;
            // A status of the same name that finishes an entry only here, or
            // only there, isn't the same status.
            if (status.group == StatusGroup::Done) != finished {
                return Err(Error::new(
                    ErrorCode::StatusNotFound,
                    format!(
                        "{} is {}, and {}/{} here isn't for such an entry; give one that is with --workflow <workflow> --status <status>; nothing was changed",
                        one.reference(),
                        if finished { "finished" } else { "unfinished" },
                        workflow.name,
                        status.name
                    ),
                ));
            }
            Ok((workflow.name.clone(), status.name.clone(), status.needs_human))
        };
        match own(&entry.workflow, &entry.status) {
            Err(error)
                if matches!(
                    error.code,
                    ErrorCode::WorkflowNotFound | ErrorCode::StatusNotFound
                ) =>
            {
                match (fallback.workflow, fallback.status) {
                    (Some(workflow), Some(status)) => own(workflow, status),
                    _ => Err(Error::new(
                        error.code,
                        format!(
                            "{} is in {}/{}, which this machine's workspace doesn't have; say where such an entry starts here with --workflow <workflow> --status <status>, or add the status first; nothing was changed",
                            one.reference(),
                            entry.workflow,
                            entry.status
                        ),
                    )
                    .with_details(json!({
                        "entry": one.reference(),
                        "workflow": entry.workflow,
                        "status": entry.status,
                    }))),
                }
            }
            result => result,
        }
    })?;
    if needs_human && human_note.is_none() {
        return Err(Error::new(
            ErrorCode::HumanNoteRequired,
            format!(
                "{workflow}/{status} needs the human here, and {} has no human note to bring; adopt it with --workflow <workflow> --status <status> naming a status that doesn't; nothing was changed",
                one.reference()
            ),
        ));
    }
    let next_step = match (&entry.next_step, entry.next_by) {
        _ if finished => None,
        (Some(text), Some(by)) => {
            // What ran there runs here from now on.
            let runs_on = (entry.runs_on.is_some() || by == NextBy::Subagent)
                .then_some(machine)
                .flatten();
            Some(NextStep::new(text, by.as_str())?.runs_on(runs_on))
        }
        _ => Some(NextStep::new("Carry on with this entry.", "agent")?),
    };
    // An ID in the original names an entry of its own part.
    let place = |id: &String| {
        found
            .iter()
            .position(|other| other.part.gid == one.part.gid && other.entry.id == *id)
    };
    Ok(Adopting {
        original: one.as_ref(),
        title: entry.title.clone(),
        body: entry.body.clone(),
        workflow,
        status,
        human_note,
        next_step,
        deadline_at: entry.deadline_at.clone(),
        checklist: entry.checklist.clone(),
        part_of: entry.parent.as_ref().and_then(place),
        blocked_by: entry.blocked_by.iter().filter_map(place).collect(),
        related_to: entry.related_to.iter().filter_map(place).collect(),
    })
}

/// Keeps each "related to" once: both of its entries list it.
fn link_once(adopting: &mut [Adopting]) {
    for at in 0..adopting.len() {
        let earlier: Vec<usize> = (0..at)
            .filter(|other| adopting[*other].related_to.contains(&at))
            .collect();
        adopting[at]
            .related_to
            .retain(|other| !earlier.contains(other));
    }
}

/// How to finish `entry`, this machine's own, now that `kept` stands for it.
fn finishing(part: &Part, entry: &Entry, kept: &str) -> Result<String> {
    let done = part.read(|tx, workspace| {
        let workflow = workflow::get(tx, workspace, &entry.workflow)?;
        let done: Vec<String> = workflow
            .allowed_from(&entry.status)
            .into_iter()
            .filter(|name| {
                workflow
                    .status(name)
                    .is_ok_and(|status| status.group == StatusGroup::Done)
            })
            .collect();
        let dropped = done.iter().find(|name| {
            ["cancel", "drop", "duplicate", "wont", "won't"]
                .iter()
                .any(|word| name.contains(word))
        });
        Ok(dropped.or(done.first()).cloned())
    })?;
    Ok(match done {
        Some(status) => format!(
            "finish this copy with {}",
            advised_span(
                "orcnotes entry status {} {} {+} --session {}",
                &[
                    &entry.id,
                    &status,
                    &flag("reason", &format!("Merged into {kept}.")),
                    &entry.session
                ],
            )
        ),
        None => format!(
            "finish this copy too, from the statuses {} lists",
            advised_span("orcnotes entry transitions {}", &[&entry.id])
        ),
    })
}

/// How many merged entries [`news`] names at once.
const NAMED: usize = 5;

/// Says once which of this machine's own unfinished entries another machine
/// merged: a notice for each of the first few, with the command that
/// finishes it, those inside others first, since an entry finishes only
/// after what's in it; then how many more there are, and what lists them.
pub fn news(ctx: &mut Context) -> Result<Vec<String>> {
    let Some(group) = ctx.group()? else {
        return Ok(Vec::new());
    };
    let Some(own) = group.own().cloned() else {
        return Ok(Vec::new());
    };
    let merges = group.merges()?;
    let merged = merges.merged_by_others(&own);
    if merged.is_empty() {
        return Ok(Vec::new());
    }
    let key = format!("merged-told:{}", own.gid);
    let told = ctx.read_db(|tx| told(tx, &key))?;
    let mut now = told.clone();
    let mut new = own.read(|tx, workspace| {
        let mut new = Vec::new();
        for (id, mark) in &merged {
            let kept = mark["reference"].as_str().unwrap_or_default();
            if told.get(id).map(String::as_str) != Some(kept) {
                new.push((entry::get(tx, workspace, id)?, kept.to_owned(), mark));
            }
        }
        Ok(new)
    })?;
    let parents: BTreeMap<String, String> = new
        .iter()
        .filter_map(|(entry, ..)| Some((entry.id.clone(), entry.parent.clone()?)))
        .collect();
    let depth = |id: &str| std::iter::successors(parents.get(id), |id| parents.get(*id)).count();
    new.sort_by_key(|(entry, ..)| (std::cmp::Reverse(depth(&entry.id)), entry.row));
    let mut notices = Vec::new();
    for (entry, kept, mark) in new.iter().take(NAMED) {
        notices.push(format!(
            "{} merged this machine's {} ('{}') into {kept}, so lists show that one in its place: {}",
            mark["merged_by"]["name"].as_str().unwrap_or_default(),
            entry.id,
            entry.title,
            finishing(&own, entry, kept)?
        ));
    }
    if new.len() > NAMED {
        notices.push(format!(
            "{} more of this machine's entries were merged the same way; {} names each in `merged_away`. Finish what's inside an entry before the entry itself.",
            new.len() - NAMED,
            advised_span("orcnotes entry list --json", &[])
        ));
    }
    now.extend(new.into_iter().map(|(entry, kept, _)| (entry.id, kept)));
    if now != told {
        let text = serde_json::to_string(&now)?;
        ctx.store()?.write_unscoped(|tx| {
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [&key, &text],
            )?;
            Ok(())
        })?;
    }
    Ok(notices)
}

fn told(tx: &Connection, key: &str) -> Result<BTreeMap<String, String>> {
    let text: Option<String> = tx
        .query_row("SELECT value FROM sync_state WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(match text {
        Some(text) => serde_json::from_str(&text)?,
        None => BTreeMap::new(),
    })
}
