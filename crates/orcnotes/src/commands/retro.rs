//! `orcnotes retro` (retro-findings FR-050 to FR-057).

use crate::cli::{RetroArgs, RetroCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::checkpoints_removed;
use orcnotes_core::renamed::advised_span;
use orcnotes_core::retro::{self, NewLinks, Report, Retro, TimeSummary};
use orcnotes_core::{clock, entry, session};
use serde_json::json;

pub fn run(args: &RetroArgs, ctx: &mut Context) -> CommandResult {
    match &args.command {
        None => report(args, ctx),
        Some(RetroCommand::List) => list(ctx),
        Some(RetroCommand::Record {
            summary,
            instructions,
            issues,
            entries,
        }) => {
            let links = NewLinks {
                instructions: instructions.clone(),
                issues: issues.clone(),
                entries: entries.clone(),
            };
            let (recorded, due) = ctx.session_write(|tx, workspace, acting| {
                retro::record(tx, workspace, acting, summary, &links)
            })?;
            let text = format!(
                "Recorded {} in {}: {}{}\nThe next {} reads from {}.",
                recorded.id,
                recorded.session,
                recorded.summary.trim_end().replace('\n', "\n    "),
                links_text(&recorded)
                    .map(|links| format!("\n  {links}"))
                    .unwrap_or_default(),
                advised_span("orcnotes retro", &[]),
                recorded.recorded_at,
            );
            Ok(Output::new(json!({"retro": to_value(&recorded)}), text).with_instructions(due))
        }
    }
}

fn report(args: &RetroArgs, ctx: &mut Context) -> CommandResult {
    let name = ctx.acting_name()?;
    let since = args.since.as_deref().map(entry::parse_since).transpose()?;
    let report = ctx.read(|tx, workspace| {
        let found = session::find(tx, workspace, &name)?;
        let since = since
            .as_ref()
            .map(|since| entry::since_time(tx, workspace, since))
            .transpose()?;
        retro::report(tx, workspace, &found, since)
    })?;
    let text = report_text(&report, args.since.is_some());
    Ok(Output::new(to_value(&report), text))
}

fn list(ctx: &mut Context) -> CommandResult {
    let name = ctx.acting_name()?;
    let retros = ctx.read(|tx, workspace| {
        let found = session::find(tx, workspace, &name)?;
        retro::list(tx, &found)
    })?;
    let text = if retros.is_empty() {
        format!(
            "The session {name} has no retro yet; read one with {}.",
            advised_span("orcnotes retro --session {}", &[&name])
        )
    } else {
        retros
            .iter()
            .map(|retro| {
                let mut line = format!(
                    "{}  {} to {}: {}",
                    retro.id,
                    retro.since,
                    retro.recorded_at,
                    retro.summary.trim_end().replace('\n', "\n    ")
                );
                if let Some(links) = links_text(retro) {
                    line.push_str(&format!("\n    {links}"));
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(Output::new(json!({"retros": to_value(&retros)}), text))
}

/// A retro's links on one line, or `None` when it has none.
fn links_text(retro: &Retro) -> Option<String> {
    let parts: Vec<String> = [
        ("instructions", &retro.links.instructions),
        ("issues", &retro.links.issues),
        ("entries", &retro.links.entries),
    ]
    .iter()
    .filter(|(_, values)| !values.is_empty())
    .map(|(name, values)| format!("{name}: {}", values.join(", ")))
    .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// The report's text: the window first, then each section, `none` when
/// empty (FR-050, FR-051).
pub fn report_text(report: &Report, given_since: bool) -> String {
    let age = clock::age(&report.since);
    let mut lines = vec![match (&report.since_retro, given_since) {
        (Some(retro), _) => format!("Since {retro}, {age} ({})", report.since),
        (None, true) => format!("Since {age} ({})", report.since),
        (None, false) => format!("Since the session started, {age} ({})", report.since),
    }];
    let mut section = |title: &str, body: Vec<String>| {
        if body.is_empty() {
            lines.push(format!("{title}: none"));
        } else {
            lines.push(format!("{title}:"));
            lines.extend(body.into_iter().map(|line| format!("  {line}")));
        }
    };
    section(
        "Friction",
        report
            .friction
            .iter()
            .map(|line| {
                format!(
                    "{} ({}): {} in this window, {} since it was last settled",
                    line.key, line.kind, line.occurrences, line.count
                )
            })
            .collect(),
    );
    let mut refusals: Vec<String> = report
        .refusals
        .iter()
        .map(|group| {
            let commands = group
                .commands
                .iter()
                .map(|command| format!("{} {}", command.command, command.count))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{} {}: {commands}", group.code, group.count)
        })
        .collect();
    if report.refusals_without_session > 0 {
        refusals.push(format!(
            "{} in the workspace named no session",
            report.refusals_without_session
        ));
    }
    section("Refusals", refusals);
    let checks = &report.context_checks;
    section(
        "Context checks",
        if checks.held == 0 {
            Vec::new()
        } else {
            vec![format!(
                "held {} {}, {} {} after",
                checks.held,
                if checks.held == 1 { "time" } else { "times" },
                checks.cleared_after,
                if checks.cleared_after == 1 {
                    "check or resume"
                } else {
                    "checks or resumes"
                }
            )]
        },
    );
    section(
        "Reopened",
        report
            .reopened
            .iter()
            .map(|reopened| {
                format!(
                    "{}  {}  {}{}",
                    reopened.entry,
                    reopened.title,
                    clock::age(&reopened.at),
                    reopened
                        .reason
                        .as_deref()
                        .map(|reason| format!(": {reason}"))
                        .unwrap_or_default()
                )
            })
            .collect(),
    );
    section(
        "Corrected",
        report
            .corrected
            .iter()
            .map(|corrected| {
                format!(
                    "{}  {}  {}, {}",
                    corrected.entry,
                    corrected.title,
                    corrected.detail,
                    clock::age(&corrected.at)
                )
            })
            .collect(),
    );
    let checkpoints = &report.checkpoints;
    let mut checked = if checkpoints.opened == 0 {
        Vec::new()
    } else {
        let mut body = vec![format!(
            "{} opened, {} settled",
            checkpoints.opened, checkpoints.settled
        )];
        body.extend(checkpoints.outcomes.iter().map(|(kind, outcomes)| {
            let outcomes = outcomes
                .iter()
                .map(|(outcome, count)| format!("{outcome} {count}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{kind}: {outcomes}")
        }));
        body.push(format!(
            "still-current {}, still-open {}",
            checkpoints.still_current, checkpoints.still_open
        ));
        body
    };
    checked.extend(report.removed_before.as_deref().map(checkpoints_removed));
    section("Checkpoints", checked);
    section(
        "Instructions added",
        report
            .instructions_added
            .iter()
            .map(|added| {
                format!(
                    "{} [{}, {}] {}",
                    added.id,
                    added.label,
                    added.cadence,
                    added.text.trim_end().replace('\n', "\n    ")
                )
            })
            .collect(),
    );
    section(
        "Overdue time",
        time_lines(
            &report.overdue,
            "against today's staleness rules",
            "still overdue",
        ),
    );
    section(
        "Waiting on the human",
        time_lines(&report.human_waits, "", "still waits"),
    );
    lines.join("\n")
}

fn time_lines(time: &TimeSummary, note: &str, ongoing: &str) -> Vec<String> {
    if time.total_secs == 0 {
        return Vec::new();
    }
    let mut body = vec![if note.is_empty() {
        format!("{} in all", clock::span(time.total_secs))
    } else {
        format!("{} in all, {note}", clock::span(time.total_secs))
    }];
    body.extend(time.longest.iter().map(|entry| {
        format!(
            "{}  {}  {}{}",
            entry.entry,
            entry.title,
            clock::span(entry.secs),
            if entry.ongoing {
                format!(" ({ongoing})")
            } else {
                String::new()
            }
        )
    }));
    body
}
