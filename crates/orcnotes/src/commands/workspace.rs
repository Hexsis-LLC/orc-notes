//! `orcnotes init` and `orcnotes workspace`.

use crate::cli::{InitArgs, WorkspaceCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use orcnotes_core::clock;
use orcnotes_core::types::{StalenessRule, UserSaid};
use orcnotes_core::workspace::{
    self, InitSource, SettingsChange, Threshold, ThresholdChange, ThresholdView, Workspace,
};
use serde_json::json;

pub fn init(args: &InitArgs, ctx: &mut Context) -> CommandResult {
    let locator = ctx.locator()?;
    let source = match (&args.from, args.empty) {
        (Some(from), _) => InitSource::CopyFrom(from.clone()),
        (None, true) => InitSource::Empty,
        (None, false) => InitSource::Baseline,
    };
    let folder = ctx.named_folder()?;
    let created = ctx.store_write(|tx| {
        let created = workspace::init(tx, &locator, args.name.as_deref(), &source)?;
        if let Some(folder) = &folder {
            workspace::record_folder(tx, &created, folder)?;
        }
        Ok(created)
    })?;
    let from = match &source {
        InitSource::Baseline => "the baseline".to_owned(),
        InitSource::Empty => "nothing".to_owned(),
        InitSource::CopyFrom(name) => format!("the workspace {name}"),
    };
    let text = format!(
        "Created the workspace {} from {from}{}.\nNext: start a session with `orcnotes session start <name> --harness <harness>`.",
        created.name,
        created
            .repo_root
            .as_deref()
            .map(|root| format!(" for {root}"))
            .unwrap_or_default()
    );
    Ok(Output::new(json!({"workspace": to_value(&created)}), text))
}

pub fn run(command: &WorkspaceCommand, ctx: &mut Context) -> CommandResult {
    match command {
        WorkspaceCommand::List { all_machines } => {
            // With --machine, that machine's copy's workspaces.
            let workspaces = match ctx.reading() {
                Some(copy) => copy.open()?.read(|tx| workspace::list(tx))?,
                None => ctx.store()?.read(|tx| workspace::list(tx))?,
            };
            let mut text = if workspaces.is_empty() {
                "No workspaces yet; run `orcnotes init` in a repository.".to_owned()
            } else {
                workspaces.iter().map(line).collect::<Vec<_>>().join("\n")
            };
            if !*all_machines {
                return Ok(Output::new(
                    json!({"workspaces": to_value(&workspaces)}),
                    text,
                ));
            }
            // Every machine's workspaces, each with its machine
            // (sync-service FR-028).
            let data_dir = orcnotes_core::store::data_dir()?;
            let held = crate::holders::Holdings::read(&data_dir)?;
            let here = match ctx.reading() {
                Some(copy) => Some(copy.machine.clone()),
                None => held.this.clone(),
            };
            let mut rows: Vec<serde_json::Value> = workspaces
                .iter()
                .map(|found| {
                    let mut row = to_value(found);
                    row["machine"] = json!(here);
                    row
                })
                .collect();
            for copy in &held.copies {
                if ctx
                    .reading()
                    .is_some_and(|reading| reading.machine == copy.machine)
                {
                    continue;
                }
                let Ok(mut store) = copy.open() else {
                    continue;
                };
                let theirs = store.read(|tx| workspace::list(tx))?;
                if !theirs.is_empty() {
                    text.push_str(&format!(
                        "\n\nOn {}, read-only (read with --machine {}):\n{}",
                        copy.machine.name,
                        copy.machine.name,
                        theirs.iter().map(line).collect::<Vec<_>>().join("\n")
                    ));
                }
                for found in &theirs {
                    let mut row = to_value(found);
                    row["machine"] = json!(copy.machine);
                    rows.push(row);
                }
            }
            Ok(Output::new(json!({"workspaces": rows}), text))
        }
        WorkspaceCommand::Link { name } => {
            let cwd = ctx.cwd()?;
            let Some(root) = orcnotes_core::detect::main_worktree_root(&cwd)? else {
                return Err(orcnotes_core::Error::new(
                    orcnotes_core::ErrorCode::NotInWorkspace,
                    "this folder isn't inside a Git repository; run `orcnotes workspace link <name>` in the checkout to link",
                )
                .into());
            };
            // Through the command's write, so the linked checkout's location
            // reaches the other machines (workspace-locations FR-003).
            let linked = ctx.store_write(|tx| workspace::link(tx, &root, name))?;
            Ok(Output::new(
                json!({"workspace": to_value(&linked)}),
                format!(
                    "Linked this checkout to the workspace '{}'. Orc Notes here now reads and writes it.",
                    linked.name
                ),
            ))
        }
        WorkspaceCommand::Show => {
            let (found, views) = ctx.read(|tx, workspace| {
                Ok((
                    workspace.clone(),
                    workspace::threshold_views(tx, workspace)?,
                ))
            })?;
            let text = format!("{}\n{}", line(&found), thresholds_text(&views));
            Ok(Output::new(
                json!({"workspace": to_value(&found), "settings": settings_value(&views)}),
                text,
            ))
        }
        WorkspaceCommand::Set {
            idle_after,
            clear_idle_after,
            drift_after,
            clear_drift_after,
            friction_after,
            clear_friction_after,
            checkpoint_every,
            clear_checkpoint_every,
            checkpoint_min_interval,
            clear_checkpoint_min_interval,
            context_check_every,
            clear_context_check_every,
            context_check_after,
            clear_context_check_after,
            user_said,
        } => {
            let idle_after = match (idle_after, clear_idle_after) {
                (Some(text), _) => Some(Some(StalenessRule::parse(text, "--idle-after")?)),
                (None, true) => Some(None),
                (None, false) => None,
            };
            let mut thresholds = Vec::new();
            for (threshold, value, clear) in [
                (Threshold::DriftAfter, drift_after, clear_drift_after),
                (
                    Threshold::FrictionAfter,
                    friction_after,
                    clear_friction_after,
                ),
                (
                    Threshold::CheckpointEvery,
                    checkpoint_every,
                    clear_checkpoint_every,
                ),
                (
                    Threshold::CheckpointMinInterval,
                    checkpoint_min_interval,
                    clear_checkpoint_min_interval,
                ),
                (
                    Threshold::ContextCheckEvery,
                    context_check_every,
                    clear_context_check_every,
                ),
                (
                    Threshold::ContextCheckAfter,
                    context_check_after,
                    clear_context_check_after,
                ),
            ] {
                match (value, clear) {
                    (Some(text), _) => thresholds.push(ThresholdChange::new(
                        threshold,
                        Some(threshold.parse(text)?),
                    )),
                    (None, true) => thresholds.push(ThresholdChange::new(threshold, None)),
                    (None, false) => {}
                }
            }
            let change = SettingsChange {
                idle_after,
                thresholds,
                user_said: user_said.as_deref().map(UserSaid::new).transpose()?,
            };
            let ((changed, views), due) = ctx.session_write(|tx, workspace, acting| {
                let changed = workspace::set_settings(tx, workspace, acting, &change)?;
                let views = workspace::threshold_views(tx, workspace)?;
                Ok((changed, views))
            })?;
            let mut lines = Vec::new();
            if let Some(rule) = change.idle_after.filter(|_| changed.idle_changed) {
                lines.push(match rule {
                    Some(rule) => format!(
                        "Set the idle-after rule of {} to {rule}: an open session idle longer than that is stale.",
                        changed.workspace.name
                    ),
                    None => format!("Cleared the idle-after rule of {}.", changed.workspace.name),
                });
            }
            if !changed.events.is_empty() {
                lines.push(format!(
                    "Changed the thresholds of {}, recording the user's words:",
                    changed.workspace.name
                ));
                lines.extend(changed.events.iter().map(|event| {
                    format!(
                        "  {}: {} (was {})",
                        label(event.setting),
                        change_text(event.setting, event.new, true),
                        change_text(event.setting, event.old, false)
                    )
                }));
            }
            Ok(Output::new(
                json!({
                    "workspace": to_value(&changed.workspace),
                    "settings": settings_value(&views),
                    "setting_events": to_value(&changed.events),
                }),
                lines.join("\n"),
            )
            .with_instructions(due))
        }
    }
}

/// The `settings` object: each threshold's name with its effective value,
/// whether it is the default, and its latest change.
fn settings_value(views: &[ThresholdView]) -> serde_json::Value {
    serde_json::Value::Object(
        views
            .iter()
            .map(|view| (view.threshold.as_str().to_owned(), to_value(view)))
            .collect(),
    )
}

/// The thresholds as `workspace show` prints them, one line each.
fn thresholds_text(views: &[ThresholdView]) -> String {
    let mut lines = vec!["Thresholds:".to_owned()];
    for view in views {
        let stored = (!view.default).then_some(view.value);
        let mut line = format!(
            "  {}: {}",
            label(view.threshold),
            value_text(view.threshold, stored)
        );
        if let Some(change) = &view.last_change {
            line.push_str(&format!(
                "; the user said \"{}\" ({}, {})",
                change.user_said,
                change.session,
                clock::age(&change.at)
            ));
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// How a threshold reads in text.
fn label(threshold: Threshold) -> &'static str {
    match threshold {
        Threshold::DriftAfter => "drift after",
        Threshold::FrictionAfter => "friction after",
        Threshold::CheckpointEvery => "checkpoint every",
        Threshold::CheckpointMinInterval => "checkpoint min interval",
        Threshold::ContextCheckEvery => "context check every",
        Threshold::ContextCheckAfter => "context check after",
    }
}

/// A threshold's value in text, with its unit; `None` reads as the default,
/// such as `3 log lines (default)`.
fn value_text(threshold: Threshold, value: Option<i64>) -> String {
    let shown = value.unwrap_or_else(|| threshold.default_value());
    let text = match threshold {
        Threshold::DriftAfter => plural(shown, "log line", "log lines"),
        Threshold::FrictionAfter => plural(shown, "occurrence", "occurrences"),
        Threshold::CheckpointEvery | Threshold::ContextCheckEvery => {
            plural(shown, "write", "writes")
        }
        Threshold::CheckpointMinInterval | Threshold::ContextCheckAfter => {
            StalenessRule::from_secs(shown)
                .map_or_else(|_| format!("{shown}s"), |rule| rule.to_string())
        }
    };
    match value {
        Some(_) => text,
        None => format!("{text} (default)"),
    }
}

/// A threshold's value in a change line: the new value with its unit, or
/// the old value as a bare number, each naming the default when it is one,
/// such as `5 log lines (was 3, the default)`.
fn change_text(threshold: Threshold, value: Option<i64>, with_unit: bool) -> String {
    let shown = value.unwrap_or_else(|| threshold.default_value());
    let text = match (threshold, with_unit) {
        (threshold, _) if threshold.is_duration() => value_text(threshold, Some(shown)),
        (_, true) => value_text(threshold, Some(shown)),
        (_, false) => shown.to_string(),
    };
    match value {
        Some(_) => text,
        None => format!("{text}, the default"),
    }
}

fn plural(count: i64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn line(workspace: &Workspace) -> String {
    format!(
        "{}  {}  last activity {}  {}",
        workspace.name,
        workspace.repo_root.as_deref().unwrap_or("(no repository)"),
        workspace
            .last_activity_at
            .as_deref()
            .map_or_else(|| "never".to_owned(), clock::age),
        workspace.idle_after.map_or_else(
            || "no idle-after rule".to_owned(),
            |rule| format!("sessions idle after {rule}")
        )
    )
}
