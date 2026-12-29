//! `orcnotes friction`.

use crate::cli::{FrictionCommand, PolicyCommand};
use crate::commands::instructions::optional_workspace;
use crate::context::Context;
use crate::output::{CommandResult, Output, friction_due_line, instruction_line, to_value};
use orcnotes_core::carry_out::{self, CarryOut};
use orcnotes_core::clock;
use orcnotes_core::friction::{
    self, FrictionKey, FrictionKind, KeyState, KeySummary, Mode, NewInstruction, Occurrence,
    Outcome, OutcomeKind, PolicyEvent, Scope, Settlement,
};
use orcnotes_core::renamed::code_span;
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::types::{Reason, UserSaid};
use orcnotes_core::{Error, ErrorCode};
use serde_json::json;

pub fn run(command: &FrictionCommand, ctx: &mut Context) -> CommandResult {
    match command {
        FrictionCommand::Add { kind, key, note } => add(kind, key, note.as_deref(), ctx),
        FrictionCommand::Settle {
            key,
            outcome,
            note,
            link,
            add_instruction,
            layer,
            harness,
            cadence,
            reason,
        } => {
            let outcome = build_outcome(
                *outcome,
                Given {
                    note: note.as_deref(),
                    link: link.as_deref(),
                    add_instruction: add_instruction.as_deref(),
                    layer: *layer,
                    harness: harness.as_deref(),
                    cadence: *cadence,
                    reason: reason.as_deref(),
                },
            )?;
            settle(key, &outcome, ctx)
        }
        FrictionCommand::List { pending, kind } => list(*pending, kind.as_deref(), ctx),
        FrictionCommand::Show { key } => show(key, ctx),
        FrictionCommand::Policy(args) => match &args.command {
            None => policies(ctx),
            Some(PolicyCommand::History) => history(ctx),
            Some(PolicyCommand::Set {
                kind,
                mode,
                scope,
                user_said,
            }) => change_policy(kind, Some(*mode), *scope, user_said, ctx),
            Some(PolicyCommand::Clear {
                kind,
                scope,
                user_said,
            }) => change_policy(kind, None, *scope, user_said, ctx),
        },
    }
}

/// Records one occurrence in the acting session, a session write, and
/// prints the key as due when it made it pending.
fn add(kind: &str, key: &str, note: Option<&str>, ctx: &mut Context) -> CommandResult {
    let kind: FrictionKind = kind.parse()?;
    let key = FrictionKey::new(key)?;
    let note = note.map(|note| Reason::new(note, "note")).transpose()?;
    // `friction add` skips the checkpoint hold, so the agent can record
    // the friction a checkpoint's `friction` item asks about (ADR 0006).
    let options = WriteOptions::skipping_checkpoint();
    let carry_out = ctx.carry_out.clone();
    let for_ids: Vec<&str> = carry_out.iter().map(String::as_str).collect();
    let (recorded, due) = ctx.session_write_with(options, |tx, workspace, acting| {
        friction::add_for(tx, workspace, acting, kind, &key, note.as_ref(), &for_ids)
    })?;
    let summary = &recorded.key;
    let text = format!(
        "Recorded friction {} [{}]: {} of {} occurrences since its last settlement.",
        summary.key, summary.kind, summary.count, summary.threshold
    );
    Ok(Output::new(
        json!({
            "occurrence": to_value(&recorded.occurrence),
            "key": to_value(summary),
        }),
        text,
    )
    .with_instructions(due)
    .with_friction_due(recorded.due.into_iter().collect()))
}

/// The flags `friction settle` was given besides the outcome.
struct Given<'a> {
    note: Option<&'a str>,
    link: Option<&'a str>,
    add_instruction: Option<&'a str>,
    layer: Option<orcnotes_core::instruction::Layer>,
    harness: Option<&'a str>,
    cadence: Option<orcnotes_core::instruction::Cadence>,
    reason: Option<&'a str>,
}

/// The outcome `kind` with its own flags, refusing a flag that belongs to
/// another outcome with `INVALID_INPUT`. Clap requires each outcome's own
/// flags, so a missing one is a usage error before this runs.
fn build_outcome(kind: OutcomeKind, given: Given<'_>) -> Result<Outcome, Error> {
    let flags = [
        ("--note", given.note.is_some(), OutcomeKind::Surfaced),
        ("--link", given.link.is_some(), OutcomeKind::Filed),
        (
            "--add-instruction",
            given.add_instruction.is_some(),
            OutcomeKind::Instruction,
        ),
        ("--layer", given.layer.is_some(), OutcomeKind::Instruction),
        (
            "--harness",
            given.harness.is_some(),
            OutcomeKind::Instruction,
        ),
        (
            "--cadence",
            given.cadence.is_some(),
            OutcomeKind::Instruction,
        ),
        ("--reason", given.reason.is_some(), OutcomeKind::Dismissed),
    ];
    if let Some((flag, _, owner)) = flags.iter().find(|(_, set, owner)| *set && *owner != kind) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!("{flag} goes only with --outcome {owner}, not --outcome {kind}; leave it out"),
        ));
    }
    fn required(value: Option<&str>) -> &str {
        value.expect("clap requires it for this outcome")
    }
    Ok(match kind {
        OutcomeKind::Surfaced => Outcome::Surfaced {
            note: Reason::new(required(given.note), "note")?,
        },
        OutcomeKind::Filed => Outcome::Filed {
            link: Reason::new(required(given.link), "link")?,
        },
        OutcomeKind::Instruction => Outcome::Instruction(NewInstruction {
            text: required(given.add_instruction).to_owned(),
            layer: given.layer.expect("clap requires it for this outcome"),
            harness: given.harness.map(str::to_owned),
            cadence: given.cadence.expect("clap requires it for this outcome"),
        }),
        OutcomeKind::Dismissed => Outcome::Dismissed {
            reason: Reason::new(required(given.reason), "reason")?,
        },
    })
}

/// Settles a key pending in the acting session, and says what is still
/// pending there.
fn settle(key: &str, outcome: &Outcome, ctx: &mut Context) -> CommandResult {
    let key = FrictionKey::new(key)?;
    let (settled, remaining) = ctx.session_settle_friction(|tx, workspace, acting| {
        let settled = friction::settle(tx, workspace, acting, &key, outcome)?;
        Ok((settled, friction::pending(tx, workspace, acting)?))
    })?;
    let settlement = &settled.settlement;
    let mut text = format!("Settled {}", settlement_text(settlement));
    if let Some(added) = &settled.instruction {
        text.push_str(&format!("\nAdded {}", &instruction_line(added)[2..]));
    }
    if remaining.is_empty() {
        text.push_str(&format!(
            "\nNo friction is still pending in {}.",
            settlement.session
        ));
    } else {
        text.push_str("\nStill pending:");
        for due in &remaining {
            text.push_str(&format!(
                "\n{}\n    {}",
                friction_due_line(due),
                code_span(&due.settle)
            ));
        }
    }
    Ok(Output::new(
        json!({
            "settlement": to_value(settlement),
            "instruction": to_value(&settled.instruction),
            "pending_friction": to_value(&remaining),
        }),
        text,
    ))
}

/// Lists the workspace's keys, only the pending ones with `pending`, and
/// only those of `kind` when given.
fn list(pending: bool, kind: Option<&str>, ctx: &mut Context) -> CommandResult {
    let kind = kind.map(str::parse::<FrictionKind>).transpose()?;
    let keys = ctx.read(|tx, workspace| friction::list(tx, workspace, pending, kind))?;
    let text = if keys.is_empty() {
        if pending {
            "No friction is pending.".to_owned()
        } else {
            "No friction is recorded.".to_owned()
        }
    } else {
        keys.iter().map(key_line).collect::<Vec<_>>().join("\n")
    };
    Ok(Output::new(json!({"keys": to_value(&keys)}), text))
}

/// A key with its occurrences and settlements.
fn show(key: &str, ctx: &mut Context) -> CommandResult {
    let key = FrictionKey::new(key)?;
    let detail = ctx.read(|tx, workspace| friction::show(tx, workspace, &key))?;
    let mut lines = vec![key_line(&detail.key), "Occurrences:".to_owned()];
    lines.extend(
        detail
            .occurrences
            .iter()
            .map(|occurrence| format!("  - {}", occurrence_text(occurrence))),
    );
    lines.push("Settlements:".to_owned());
    if detail.settlements.is_empty() {
        lines.push("  none".to_owned());
    }
    lines.extend(detail.settlements.iter().map(|settlement| {
        format!(
            "  - {} ({} in {})",
            settlement_text(settlement),
            clock::age(&settlement.settled_at),
            settlement.session
        )
    }));
    Ok(Output::new(to_value(&detail), lines.join("\n")))
}

/// The effective policy of every kind, with where each comes from.
fn policies(ctx: &mut Context) -> CommandResult {
    let policies = ctx.read(friction::policies)?;
    let text = policies
        .iter()
        .map(|policy| {
            format!(
                "{}  {}  (from {})",
                policy.kind,
                policy.policy.mode,
                policy.policy.source.label(policy.kind)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Output::new(json!({"policies": to_value(&policies)}), text))
}

/// The policy changes that bear on the workspace, oldest first.
fn history(ctx: &mut Context) -> CommandResult {
    let events = ctx.read(|tx, workspace| friction::policy_history(tx, Some(workspace)))?;
    let text = if events.is_empty() {
        "No friction policy has been set.".to_owned()
    } else {
        events
            .iter()
            .map(|event| format!("{}  {}", clock::age(&event.at), policy_event_text(event)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(Output::new(json!({"events": to_value(&events)}), text))
}

/// Sets or, with no mode, clears a policy. A workspace policy is a session
/// write in the acting session; a global one is a session write when
/// `--session` names one, and a change by no session otherwise, as
/// instruction changes are (spec FR-027).
fn change_policy(
    kind: &str,
    mode: Option<Mode>,
    scope: Scope,
    user_said: &str,
    ctx: &mut Context,
) -> CommandResult {
    let kind = friction::parse_kind_or_all(kind)?;
    let words = UserSaid::new(user_said)?;
    let locator = ctx.locator();
    let carry_out = ctx.carry_out.clone();
    let command = ctx.command.clone();
    let named = match scope {
        Scope::Workspace => Some(ctx.acting_name()?),
        Scope::Global if ctx.session_flag.is_none() && !carry_out.is_empty() => {
            Some(ctx.acting_name()?)
        }
        Scope::Global => ctx.session_flag.clone(),
    };
    let mut known = None;
    let mut opened = None;
    let result = ctx.store_write(|tx| {
        let workspace = optional_workspace(tx, &locator)?;
        let Some(name) = named else {
            let event =
                friction::set_policy(tx, scope, workspace.as_ref().ok(), kind, mode, &words, None)?;
            return Ok((event, Vec::new()));
        };
        let workspace = workspace?;
        let acting = orcnotes_core::session::acting(tx, &workspace, &name)?;
        known = Some(acting.name.clone());
        let ids: Vec<&str> = carry_out.iter().map(String::as_str).collect();
        let carry_out = CarryOut::new(&command, &ids);
        carry_out::session_write_for(
            tx,
            &workspace,
            &acting,
            &WriteOptions::default(),
            &carry_out,
            || {
                friction::set_policy(
                    tx,
                    scope,
                    Some(&workspace),
                    kind,
                    mode,
                    &words,
                    Some(&acting),
                )
            },
        )
        .map(|written| {
            opened = written.checkpoint;
            (written.value, written.due)
        })
    });
    if let Some(name) = known {
        ctx.act_in(name);
    }
    if result.is_ok() {
        ctx.opened(opened);
    }
    let (event, due) = result?;
    let text = match event.new_mode {
        Some(_) => format!("Set {}", policy_event_text(&event)),
        None => format!("Cleared {}", policy_event_text(&event)),
    };
    Ok(Output::new(json!({"event": to_value(&event)}), text).with_instructions(due))
}

/// A key as a `friction list` line.
fn key_line(key: &KeySummary) -> String {
    let state = match (key.state, &key.pending_session) {
        (KeyState::Pending, Some(session)) => format!("pending in {session}"),
        (KeyState::ThresholdReached, _) => {
            "threshold reached; the next occurrence makes it pending".to_owned()
        }
        _ => "below threshold".to_owned(),
    };
    let last = key
        .last_outcome
        .as_deref()
        .map(|outcome| format!("  last settled: {outcome}"))
        .unwrap_or_default();
    format!(
        "{} [{}]  {} of {} since its last settlement, {} in all  {state}{last}",
        key.key, key.kind, key.count, key.threshold, key.total
    )
}

fn occurrence_text(occurrence: &Occurrence) -> String {
    let note = occurrence
        .note
        .as_deref()
        .map(|note| format!(": {note}"))
        .unwrap_or_default();
    format!(
        "{} in {}{note}",
        clock::age(&occurrence.recorded_at),
        occurrence.session
    )
}

/// A settlement as text: `<key> as <outcome> (<what it recorded>), covering
/// <n> occurrences`.
pub fn settlement_text(settlement: &Settlement) -> String {
    let recorded = match settlement.outcome {
        OutcomeKind::Surfaced => settlement
            .note
            .as_deref()
            .map(|note| format!("note: {note}")),
        OutcomeKind::Filed => settlement
            .link
            .as_deref()
            .map(|link| format!("link: {link}")),
        OutcomeKind::Instruction => settlement
            .instruction
            .as_deref()
            .map(|id| format!("instruction {id}")),
        OutcomeKind::Dismissed => settlement
            .reason
            .as_deref()
            .map(|reason| format!("reason: {reason}")),
    }
    .map(|recorded| format!(" ({recorded})"))
    .unwrap_or_default();
    format!(
        "{} as {}{recorded}, covering {} occurrences",
        settlement.key, settlement.outcome, settlement.count
    )
}

/// A policy change as text: `the <scope> policy for <kind>: <old> to <new>,
/// by <session> (the user said: "<words>")`.
pub fn policy_event_text(event: &PolicyEvent) -> String {
    let kind = event
        .kind
        .map_or("every kind".to_owned(), |kind| kind.to_string());
    let mode = |mode: Option<Mode>| mode.map_or("none".to_owned(), |mode| mode.to_string());
    format!(
        "the {} policy for {kind}: {} to {}, by {} (the user said: \"{}\")",
        event.scope,
        mode(event.old_mode),
        mode(event.new_mode),
        event.session.as_deref().unwrap_or("no session"),
        event.user_said
    )
}

/// An occurrence as a `changes` line.
pub fn occurrence_change_line(occurrence: &Occurrence) -> String {
    format!(
        "recorded {} [{}] {}",
        occurrence.key,
        occurrence.kind,
        occurrence_text(occurrence)
    )
}

/// A settlement as a `changes` line.
pub fn settlement_change_line(settlement: &Settlement) -> String {
    format!(
        "settled {} {} in {}",
        settlement_text(settlement),
        clock::age(&settlement.settled_at),
        settlement.session
    )
}

/// A policy change as a `changes` line.
pub fn policy_change_line(event: &PolicyEvent) -> String {
    format!(
        "changed {} {}",
        policy_event_text(event),
        clock::age(&event.at)
    )
}
