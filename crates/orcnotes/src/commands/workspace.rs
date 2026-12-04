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
            let rows = ctx.read_db(listed_rows)?;
            let text = if rows.is_empty() {
                "No workspaces yet; run `orcnotes init` in a repository.".to_owned()
            } else {
                rows.iter()
                    .map(|(line, _)| line.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            if !*all_machines {
                let workspaces: Vec<serde_json::Value> =
                    rows.into_iter().map(|(_, value)| value).collect();
                return Ok(Output::new(json!({"workspaces": workspaces}), text));
            }
            // Every machine's workspaces, each with its machine: this
            // machine's own, then each other machine's copy, whichever
            // --machine read (sync-service FR-028).
            let data_dir = orcnotes_core::store::data_dir()?;
            let held = crate::holders::Holdings::read(&data_dir)?;
            let mut workspaces: Vec<serde_json::Value> = Vec::new();
            let own = match orcnotes_core::read_only::open(&data_dir)? {
                orcnotes_core::read_only::Opened::Ready(mut store) => store.read(listed_rows)?,
                orcnotes_core::read_only::Opened::Unavailable(_) => Vec::new(),
            };
            let mut text = own
                .iter()
                .map(|(line, _)| line.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            for (_, mut value) in own {
                value["machine"] = json!(held.this);
                workspaces.push(value);
            }
            for copy in &held.copies {
                let Ok(mut store) = copy.open() else {
                    continue;
                };
                let theirs = store.read(listed_rows)?;
                if !theirs.is_empty() {
                    text.push_str(&format!(
                        "\n\nOn {}, read-only (read with --machine {}):\n{}",
                        copy.machine.name,
                        copy.machine.name,
                        theirs
                            .iter()
                            .map(|(line, _)| line.as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    ));
                }
                for (_, mut value) in theirs {
                    value["machine"] = json!(copy.machine);
                    workspaces.push(value);
                }
            }
            Ok(Output::new(json!({"workspaces": workspaces}), text))
        }
        WorkspaceCommand::Rename { new_name, reason } => {
            let reason = orcnotes_core::types::Reason::new(reason, "reason")?;
            // The machine's own identity on its service, live or paused, for
            // the earlier-identity check (FR-004).
            let identity = ctx
                .store()?
                .writer()
                .and_then(|writer| Some((writer.this.gid.clone(), writer.service.clone()?)));
            let replaying = ctx.is_replaying();
            let (renamed, due) = ctx.session_write(|tx, workspace, acting| {
                // Only the writing machine checks whose workspace it is: a
                // replay marks every workspace it applies as received.
                if !replaying {
                    workspace::check_rename_owner(
                        tx,
                        workspace,
                        identity
                            .as_ref()
                            .map(|(machine, service)| (machine.as_str(), service.as_str())),
                    )?;
                }
                let renamed = workspace::rename(tx, workspace, acting, new_name, &reason)?;
                let mut now = workspace.clone();
                now.name = renamed.to.clone();
                Ok((renamed, now))
            })?;
            let (renamed, now) = renamed;
            let text = format!(
                "Renamed the workspace '{}' to '{}'.\nFrom now on, references and --workspace that name '{}' are refused with WORKSPACE_RENAMED, naming '{}'.",
                renamed.from, renamed.to, renamed.from, renamed.to
            );
            Ok(Output::new(
                json!({"workspace": to_value(&now), "renamed": to_value(&renamed)}),
                text,
            )
            .with_instructions(due))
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
            let (found, views, renames, location) = ctx.read(|tx, workspace| {
                Ok((
                    workspace.clone(),
                    workspace::threshold_views(tx, workspace)?,
                    workspace::renames(tx, workspace)?,
                    workspace::location(tx, workspace)?,
                ))
            })?;
            let mut text = format!(
                "{}\n{}",
                line(&found, location.as_ref()),
                thresholds_text(&views)
            );
            if !renames.is_empty() {
                text.push_str("\nRenamed:");
                for rename in &renames {
                    text.push_str(&format!("\n  {}", rename_line(rename)));
                }
            }
            Ok(Output::new(
                json!({
                    "workspace": to_value(&found),
                    "settings": settings_value(&views),
                    "renames": to_value(&renames),
                }),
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

/// One workspace as a line, with where it lives here: its repository's
/// root or its folder (workspace-locations FR-001).
fn line(workspace: &Workspace, location: Option<&workspace::Location>) -> String {
    format!(
        "{}  {}  last activity {}  {}",
        workspace.name,
        location.map_or("(folder not recorded yet)", |location| location
            .path
            .as_str()),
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

/// One rename as a line: `<from> → <to>  <when>  <reason> (<session>)`.
pub fn rename_line(rename: &workspace::Rename) -> String {
    format!(
        "{} → {}  {}  {} ({})",
        rename.from,
        rename.to,
        clock::age(&rename.renamed_at),
        rename.reason,
        rename.session
    )
}

/// Each workspace in a database as its line and its JSON row. The row gains
/// the names it had before (workspace-rename FR-006) and where it lives on
/// the machine read (workspace-locations FR-001).
fn listed_rows(
    tx: &rusqlite::Transaction<'_>,
) -> orcnotes_core::Result<Vec<(String, serde_json::Value)>> {
    workspace::list(tx)?
        .into_iter()
        .map(|found| {
            let former = workspace::former_names(tx, &found)?;
            let location = workspace::location(tx, &found)?;
            let mut value = to_value(&found);
            value["former_names"] = json!(former);
            value["location"] = json!(location);
            Ok((line(&found, location.as_ref()), value))
        })
        .collect()
}
