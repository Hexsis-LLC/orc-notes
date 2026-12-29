//! `orcnotes checkpoint`.

use crate::cli::{CheckpointCommand, FrictionFlags};
use crate::commands::log::follow_ups_from;
use crate::context::Context;
use crate::output::{CommandResult, Output, checkpoint_item_line, to_value};
use orcnotes_core::checkpoint::{
    self, Checkpoint, CheckpointDue, CheckpointSummary, GivenFriction, Item, ItemId, ItemState,
    Settle, ways_text,
};
use orcnotes_core::clock;
use orcnotes_core::friction::FrictionKey;
use orcnotes_core::renamed::advised_span;
use orcnotes_core::session;
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::types::Reason;
use serde_json::json;

pub fn run(command: &CheckpointCommand, ctx: &mut Context) -> CommandResult {
    match command {
        CheckpointCommand::Show { checkpoint } => show(checkpoint.as_deref(), ctx),
        CheckpointCommand::List => list(ctx),
        CheckpointCommand::Run => open(ctx),
        CheckpointCommand::Settle {
            items,
            outcome,
            note,
            follow_ups,
            friction,
        } => {
            let ids = items
                .iter()
                .map(|id| ItemId::parse(id))
                .collect::<Result<Vec<_>, _>>()?;
            let note = note
                .as_deref()
                .map(|note| Reason::new(note, "note"))
                .transpose()?;
            let follow_ups = follow_ups_from(follow_ups)?;
            let settle = Settle {
                outcome: *outcome,
                note: note.as_ref(),
                follow_ups: follow_ups.as_ref(),
            };
            let (settled, recorded, due) = if friction.is_empty() {
                let settled = ctx.session_settle_checkpoint(|tx, workspace, session| {
                    checkpoint::settle(tx, workspace, session, &ids, &settle)
                })?;
                (settled, Vec::new(), Vec::new())
            } else {
                let given = given_friction(friction)?;
                // Recording friction is a session write that skips the
                // checkpoint, as `friction add` is (spec FR-004).
                let (done, mut due) = ctx.session_write_with(
                    WriteOptions::skipping_checkpoint(),
                    |tx, workspace, session| {
                        checkpoint::settle_recording(tx, workspace, session, &ids, &settle, &given)
                    },
                )?;
                due.extend(done.due);
                (done.settled, done.recorded, due)
            };
            let mut lines: Vec<String> = settled
                .items
                .iter()
                .map(|item| {
                    let note = item
                        .note
                        .as_deref()
                        .map(|note| format!(" (note: {note})"))
                        .unwrap_or_default();
                    format!(
                        "Settled {} as {}{note}.",
                        item.id,
                        item.outcome.map(|outcome| outcome.as_str()).unwrap_or("")
                    )
                })
                .collect();
            for created in &settled.follow_ups {
                lines.push(format!(
                    "Added follow-up {}  [{}/{}]  {} (version {}).",
                    created.id, created.workflow, created.status, created.title, created.version
                ));
            }
            for done in &recorded {
                lines.push(format!(
                    "Recorded friction {} [{}]: {} of {} occurrences since its last settlement.",
                    done.key.key, done.key.kind, done.key.count, done.key.threshold
                ));
            }
            lines.push(remaining(&settled.checkpoint));
            let mut data = json!({
                "settled": to_value(&settled.items),
                "follow_ups": to_value(&settled.follow_ups),
                "checkpoint": to_value(&settled.checkpoint),
            });
            if !recorded.is_empty() {
                data["friction"] = recorded
                    .iter()
                    .map(|done| {
                        json!({
                            "occurrence": to_value(&done.occurrence),
                            "key": to_value(&done.key),
                        })
                    })
                    .collect();
            }
            let friction_due = recorded.into_iter().filter_map(|done| done.due).collect();
            Ok(Output::new(data, lines.join("\n"))
                .with_instructions(due)
                .with_friction_due(friction_due))
        }
    }
}

/// The occurrences `--friction-kind`, `--friction-key`, and
/// `--friction-note` give, paired by order; the parser has checked their
/// counts (spec FR-002).
fn given_friction(flags: &FrictionFlags) -> Result<Vec<GivenFriction>, orcnotes_core::Error> {
    flags
        .friction_kind
        .iter()
        .zip(&flags.friction_key)
        .enumerate()
        .map(|(index, (kind, key))| {
            Ok(GivenFriction {
                kind: kind.parse()?,
                key: FrictionKey::new(key)?,
                note: flags
                    .friction_note
                    .get(index)
                    .map(|note| Reason::new(note, "friction note"))
                    .transpose()?,
            })
        })
        .collect()
}

/// Opens a checkpoint now; the output's `Checkpoint c<N> due:` block lists
/// its items.
fn open(ctx: &mut Context) -> CommandResult {
    let opened = ctx.session_run_checkpoint()?;
    ctx.opened(Some(CheckpointDue::from(&opened)));
    let text = format!(
        "Opened the checkpoint {} in {}. Settle each item below, one by one.",
        opened.id, opened.session
    );
    Ok(Output::new(json!({"checkpoint": to_value(&opened)}), text))
}

/// The session's open checkpoint, or the one named.
fn show(named: Option<&str>, ctx: &mut Context) -> CommandResult {
    let name = ctx.acting_name()?;
    let number = named.map(checkpoint::parse_id).transpose()?;
    let found = ctx.read(|tx, workspace| {
        let found = session::find(tx, workspace, &name)?;
        match number {
            Some(number) => checkpoint::get(tx, &found, number).map(Some),
            None => checkpoint::open_checkpoint(tx, &found),
        }
    })?;
    let text = match &found {
        Some(checkpoint) => checkpoint_text(checkpoint),
        None if ctx.reading().is_some() => format!("No checkpoint is open in {name}."),
        None => format!(
            "No checkpoint is open in {name}; run one with {}.",
            advised_span("orcnotes checkpoint run --session {}", &[&name])
        ),
    };
    Ok(Output::new(json!({"checkpoint": to_value(&found)}), text))
}

/// The session's checkpoints, oldest first.
fn list(ctx: &mut Context) -> CommandResult {
    let name = ctx.acting_name()?;
    let (checkpoints, removed) = ctx.read(|tx, workspace| {
        let found = session::find(tx, workspace, &name)?;
        Ok((
            checkpoint::list(tx, &found)?,
            checkpoint::removed_count(tx, &found)?,
        ))
    })?;
    let mut text = if checkpoints.is_empty() {
        format!("The session {name} has no checkpoint yet.")
    } else {
        checkpoints
            .iter()
            .map(summary_line)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut data = json!({"checkpoints": to_value(&checkpoints)});
    if removed > 0 {
        let were = if removed == 1 {
            "checkpoint was"
        } else {
            "checkpoints were"
        };
        text = format!("({removed} earlier {were} removed)\n{text}");
        data["removed"] = json!(removed);
    }
    Ok(Output::new(data, text))
}

/// A checkpoint as `checkpoint list` lists it: `<id>  opened <age> (<why>)
/// in <session>  <state>`, and whether some of its items were removed.
pub fn summary_line(summary: &CheckpointSummary) -> String {
    let removed = if summary.items_removed {
        ", some items removed"
    } else {
        ""
    };
    format!("{}  opened {}{removed}", summary.id, opening_text(summary))
}

/// A checkpoint's opening as `changes` lists it: `opened <id> <age>
/// (<why>) in <session>  <state>`.
pub fn opening_line(summary: &CheckpointSummary) -> String {
    format!("opened {} {}", summary.id, opening_text(summary))
}

/// `<age> (<why>) in <session>  <state>`.
fn opening_text(summary: &CheckpointSummary) -> String {
    let state = match &summary.settled_at {
        Some(at) => format!("settled {}", clock::age(at)),
        None => format!(
            "open, {} of {} items pending",
            summary.pending, summary.items
        ),
    };
    format!(
        "{} ({}) in {}  {state}",
        clock::age(&summary.opened_at),
        summary.opened_label(),
        summary.session
    )
}

/// A checkpoint with each item's kind, subject, state, outcome, and note.
pub fn checkpoint_text(checkpoint: &Checkpoint) -> String {
    let state = match &checkpoint.settled_at {
        Some(at) => format!("settled {}", clock::age(at)),
        None => "open".to_owned(),
    };
    let mut lines = vec![format!(
        "Checkpoint {} in {}: opened {} ({}), {state}.",
        checkpoint.id,
        checkpoint.session,
        clock::age(&checkpoint.opened_at),
        checkpoint.opened_label()
    )];
    for item in &checkpoint.items {
        lines.extend(item_lines(item, &checkpoint.session));
    }
    if checkpoint.items_removed {
        lines.push("Its other items were removed.".to_owned());
    }
    lines.join("\n")
}

/// One item of a checkpoint of `session` and, beneath it, every way to
/// settle it, the action first, or how it was settled.
pub fn item_lines(item: &Item, session: &str) -> Vec<String> {
    let mut lines = vec![checkpoint_item_line(
        &item.id,
        item.kind,
        item.subject.as_deref(),
        &item.text,
    )];
    match item.state {
        ItemState::Pending => lines.push(format!(
            "    pending: to settle it, {}",
            ways_text(
                item.kind,
                item.settle.as_deref().unwrap_or_default(),
                &item.alternatives,
                session
            )
        )),
        ItemState::Settled => lines.push(format!("    {}", settled_text(item))),
    }
    lines
}

/// How an item was settled: `settled as <outcome> (<note>) <age>`.
pub fn settled_text(item: &Item) -> String {
    let outcome = item.outcome.map(|outcome| outcome.as_str()).unwrap_or("");
    let note = item
        .note
        .as_deref()
        .map(|note| format!(" (note: {note})"))
        .unwrap_or_default();
    let at = item
        .settled_at
        .as_deref()
        .map(|at| format!(" {}", clock::age(at)))
        .unwrap_or_default();
    format!("settled as {outcome}{note}{at}")
}

/// What is still pending in a checkpoint after a settle: one line, the
/// count and the first pending item's line as `CHECKPOINT_PENDING` gives
/// it, pointing at `checkpoint show` for the rest (spec FR-001).
fn remaining(checkpoint: &Checkpoint) -> String {
    let pending: Vec<&Item> = checkpoint.pending().collect();
    let Some(first) = pending.first() else {
        return format!("The checkpoint {} is fully settled.", checkpoint.id);
    };
    let count = match pending.len() {
        1 => "1 pending item".to_owned(),
        n => format!("{n} pending items"),
    };
    format!(
        "{} has {count}; next: {}. All of them: {}.",
        checkpoint.id,
        checkpoint::pending_line(first, &checkpoint.session),
        advised_span(
            "orcnotes checkpoint show --session {}",
            &[&checkpoint.session]
        )
    )
}
