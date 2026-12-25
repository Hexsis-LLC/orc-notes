//! `orcnotes init` and `orcnotes workspace`.

use crate::cli::{InitArgs, WorkspaceCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use orcnotes_core::clock;
use orcnotes_core::deletion::RecordFailure;
use orcnotes_core::staleness::IdleAfter;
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
        if let InitSource::CopyFrom(from) = &source {
            workspace::refuse_received_source(tx, from)?;
        }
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
    let mut output = Output::new(json!({"workspace": to_value(&created)}), text);
    // Another machine's workspace for the same repository stays separate
    // (sync-service FR-039).
    if let Some(root) = created.repo_root.as_deref()
        && let Ok(data) = orcnotes_core::store::data_dir()
        && let Ok(held) = crate::holders::Holdings::read(&data)
        && let Some(notice) = crate::link::init_notice(&held, std::path::Path::new(root))
    {
        output.notices.push(notice);
    }
    Ok(output)
}

pub fn run(command: &WorkspaceCommand, ctx: &mut Context) -> CommandResult {
    match command {
        WorkspaceCommand::Delete { name } => delete(name, ctx),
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
            let here = crate::holders::Holder::Here;
            let own = match orcnotes_core::read_only::open(&data_dir)? {
                orcnotes_core::read_only::Opened::Ready(mut store) => {
                    store.read(|tx| linked_rows(tx, &held, &here))?
                }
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
                let holder = crate::holders::Holder::Copy(copy.clone());
                let theirs = store.read(|tx| linked_rows(tx, &held, &holder))?;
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
            if !replaying {
                refuse_linked(ctx, None, "rename")?;
            }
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
        WorkspaceCommand::Link {
            name,
            machine,
            reason,
            user_said,
        } if !orcnotes_core::sync::SHARING => {
            let linked =
                crate::linking::link(ctx, name, machine.as_deref(), reason, user_said.as_deref())?;
            let mut text = linked.text();
            if linked.created {
                text.push_str("\nNext: start a session with `orcnotes session start <name> --harness <harness>`.");
            }
            let mut output = Output::new(linked.data(), text);
            output.notices.extend(linked.notices);
            Ok(output)
        }
        WorkspaceCommand::Unlink { reason } => {
            let (workspace, left) = crate::linking::unlink(ctx, reason)?;
            Ok(Output::new(
                json!({"workspace": to_value(&workspace), "unlinked": left.data()}),
                format!(
                    "Unlinked '{}' from {}. Each machine keeps its own entries and sessions, and shows them apart from now on.",
                    workspace.name,
                    left.with()
                ),
            ))
        }
        // The first build of sharing (feature `sharing`).
        WorkspaceCommand::Link {
            name,
            machine,
            reason,
            ..
        } => {
            let outcome = crate::link::link(ctx, name, machine.as_deref(), reason)?;
            let this = orcnotes_core::store::data_dir()
                .ok()
                .and_then(|data| crate::holders::this_machine(&data));
            let text = match (&outcome.linked, outcome.already) {
                (Some(linked), true) => format!(
                    "This checkout is already linked to {}'s workspace '{}', shared with {}; nothing changed.",
                    linked.owning_machine.name,
                    outcome.workspace.name,
                    linked.others(this.as_ref())
                ),
                (Some(linked), false) => format!(
                    "Linked this checkout to {}'s workspace '{}'. Agents here now write it, shared with {}.",
                    linked.owning_machine.name,
                    outcome.workspace.name,
                    linked.others(this.as_ref())
                ),
                (None, _) => format!(
                    "Linked this checkout to the workspace '{}'. Orc Notes here now reads and writes it.",
                    outcome.workspace.name
                ),
            };
            Ok(Output::new(outcome.data(), text))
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
            let group = ctx.group()?;
            if let Some(group) = &group {
                text.push_str(&format!("\n{}", group.text()));
            }
            let mut output = Output::new(
                json!({
                    "workspace": to_value(&found),
                    "idle_after": to_value(IdleAfter::of(&found)),
                    "settings": settings_value(&views),
                    "renames": to_value(&renames),
                    "linked": group.as_ref().map(crate::group::Group::data),
                }),
                text,
            );
            output
                .notices
                .extend(group.and_then(|group| group.unread_line()));
            Ok(output)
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
            deadline_warning,
            clear_deadline_warning,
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
                (
                    Threshold::DeadlineWarning,
                    deadline_warning,
                    clear_deadline_warning,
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
                        "Set the idle-after rule of {} to {rule}: a session idle longer than that, open or closed, is stale.",
                        changed.workspace.name
                    ),
                    None => format!(
                        "Cleared the idle-after rule of {}: a session idle longer than {}, the default, open or closed, is stale.",
                        changed.workspace.name,
                        IdleAfter::of(&changed.workspace).value
                    ),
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

/// Refuses to `action` a linked workspace: the one named, or this
/// checkout's.
fn refuse_linked(ctx: &mut Context, name: Option<&str>, action: &str) -> orcnotes_core::Result<()> {
    let name = match name {
        Some(name) => name.to_owned(),
        // A checkout with none is refused by the write itself.
        None => match ctx.read(|_, workspace| Ok(workspace.name.clone())) {
            Ok(name) => name,
            Err(_) => return Ok(()),
        },
    };
    let held = crate::holders::Holdings::read(&ctx.store()?.data_dir())?;
    crate::group::refuse_linked(&held, &name, action)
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
        Threshold::DeadlineWarning => "deadline warning",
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
        Threshold::CheckpointMinInterval
        | Threshold::ContextCheckAfter
        | Threshold::DeadlineWarning => StalenessRule::from_secs(shown)
            .map_or_else(|_| format!("{shown}s"), |rule| rule.to_string()),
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

/// `orcnotes workspace delete <name>` (workspace-delete FR-001 to FR-004):
/// only a person at a terminal completes it, by typing the workspace's
/// name. Off a terminal, or with `--json`, it refuses with `HUMAN_ONLY`
/// before it reads anything.
fn delete(name: &str, ctx: &mut Context) -> CommandResult {
    use std::io::{BufRead, IsTerminal, Write};
    if ctx.json || !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(human_only(name).into());
    }
    refuse_linked(ctx, Some(name), "delete")?;
    let held = crate::holders::Holdings::read(&ctx.store()?.data_dir())?;
    crate::group::refuse_unread(&held, name)?;
    // What deleting a shared workspace would refuse comes before the name
    // is asked for (review of #184, M1).
    let store = ctx.store()?;
    let files = orcnotes_core::sync::settings::Files::in_dir(&store.data_dir());
    let (preview, shared) = store.read(|tx| {
        Ok((
            orcnotes_core::deletion::preview_checked(tx, &files, name)?,
            orcnotes_core::deletion::shared_with(tx, &files, name)?,
        ))
    })?;
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{}", summary(&preview, shared.as_ref()))
        .and_then(|()| write!(stdout, "Type the workspace's name to delete it: "))
        .and_then(|()| stdout.flush())
        .map_err(write_failed)?;
    drop(stdout);
    let mut typed = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut typed)
        .map_err(|error| {
            orcnotes_core::Error::new(
                orcnotes_core::ErrorCode::Io,
                format!("couldn't read the name typed: {error}"),
            )
        })?;
    let typed = typed
        .strip_suffix('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .unwrap_or(&typed);
    if typed != preview.workspace {
        return Err(orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::DeleteNotConfirmed,
            format!(
                "Not deleted: you typed '{typed}', not '{}'.",
                preview.workspace
            ),
        )
        .with_details(json!({"workspace": preview.workspace, "typed": typed}))
        .into());
    }
    let deleted = workspace::delete(ctx.store()?, name)?;
    let mut text = vec![format!("Deleted the workspace '{}'.", deleted.workspace)];
    text.push(match &deleted.repo_root {
        Some(root) => format!(
            "A checkout of {root} now finds no workspace until `orcnotes init` makes a new one."
        ),
        None => format!(
            "`--workspace {}` now finds no workspace until `orcnotes init --workspace {}` makes a new one.",
            deleted.workspace, deleted.workspace
        ),
    });
    if !deleted.checkpointed {
        text.push(match &deleted.checkpoint_failure {
            None => "Another program is reading the database, so the deleted data leaves its files at the next checkpoint.".to_owned(),
            Some(reason) => format!(
                "The checkpoint failed ({reason}), so the deleted data stays in the database's files until a later checkpoint finishes."
            ),
        });
    }
    if deleted.left_service {
        text.push(
            "This machine left the sync service it shared the workspace with, so that service and the machines still on it keep the workspace for good.".to_owned(),
        );
    }
    match &deleted.record_failure {
        None => {}
        Some(RecordFailure::Unreadable { path, reason }) => text.push(format!(
            "The record of deletions at {path} can't be read ({reason}), so it was left as it is. This delete isn't in it, and the deletions it holds are no longer reported either: a checkout of any of them is told it has no workspace rather than that you deleted it. Repair the file, or move it aside to start a new record."
        )),
        Some(RecordFailure::Unwritable { path, reason }) => text.push(format!(
            "The record of deletions at {path} couldn't be written ({reason}), so a checkout of this workspace will be told it has no workspace rather than that you deleted it."
        )),
    }
    Ok(Output::new(
        json!({"deleted": to_value(&deleted)}),
        text.join("\n"),
    ))
}

/// `HUMAN_ONLY` for `workspace delete <name>`: the advice is for the person
/// (workspace-delete FR-002).
fn human_only(name: &str) -> orcnotes_core::Error {
    orcnotes_core::Error::new(
        orcnotes_core::ErrorCode::HumanOnly,
        format!(
            "Only the user can delete a workspace. Don't look for another way to do it: ask the user to run `orcnotes workspace delete {name}` in their own terminal, or to delete it in the Orc Notes app under Settings › Workspaces."
        ),
    )
    .with_details(json!({"workspace": name, "needs": "terminal"}))
}

/// What deleting removes, before the person types the name (FR-003).
fn summary(
    preview: &orcnotes_core::deletion::Preview,
    shared: Option<&orcnotes_core::deletion::SharedWith>,
) -> String {
    let plural = |count: i64, one: &str, many: &str| {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    let open = if preview.open_sessions.is_empty() {
        String::new()
    } else {
        format!(" (open: {})", preview.open_sessions.join(", "))
    };
    // A shared workspace's lines (FR-003): where deleting erases it, and
    // that a service this machine left keeps it.
    let sync: Vec<String> = match shared {
        None => Vec::new(),
        Some(shared) => vec![
            match &shared.service {
                Some(url) => format!(
                    "  Sync: shared with {url}. Deleting erases it there{}, at once, or when this machine next reaches the service if it's offline or paused.",
                    if shared.machines.is_empty() {
                        String::new()
                    } else {
                        format!(" and on {}", shared.machines.join(", "))
                    }
                ),
                None => "  Sync: shared with a sync service this machine left, which keeps it.".to_owned(),
            },
            "  A service this machine left, by switching services or with `--abandon-deletes`, keeps the workspace, and the other machines on it keep their copies, for good.".to_owned(),
        ],
    };
    [
        format!("Delete the workspace '{}'?", preview.workspace),
        format!(
            "  Repository: {}",
            preview.repo_root.as_deref().unwrap_or("no repository")
        ),
        format!("  Sessions: {}{open}", preview.sessions),
        format!(
            "  Entries: {}, {} unfinished",
            preview.entries, preview.unfinished_entries
        ),
        format!(
            "  Also: {}, {}, {}",
            plural(preview.fog_items, "fog item", "fog items"),
            plural(preview.log_lines, "log line", "log lines"),
            plural(
                preview.workspace_instructions,
                "workspace instruction",
                "workspace instructions"
            )
        ),
    ]
    .into_iter()
    .chain(sync)
    .chain(["This deletes it and everything in it. It can't be undone, and Orc Notes makes no backup of it.".to_owned()])
    .collect::<Vec<_>>()
    .join("\n")
}

fn write_failed(error: std::io::Error) -> orcnotes_core::Error {
    orcnotes_core::Error::new(
        orcnotes_core::ErrorCode::Io,
        format!("couldn't write the output: {error}"),
    )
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
        idle_after_text(workspace)
    )
}

/// When the workspace's sessions are stale: `sessions stale after 14d idle
/// (the default)`.
fn idle_after_text(workspace: &Workspace) -> String {
    let idle_after = IdleAfter::of(workspace);
    format!(
        "sessions stale after {} idle{}",
        idle_after.value,
        if idle_after.default {
            " (the default)"
        } else {
            ""
        }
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
/// [`listed_rows`], each with the machines that link it, held by `holder`
/// (sync-service FR-040): `linked` is null for a workspace no other machine
/// links.
fn linked_rows(
    tx: &rusqlite::Connection,
    held: &crate::holders::Holdings,
    holder: &crate::holders::Holder,
) -> orcnotes_core::Result<Vec<(String, serde_json::Value)>> {
    let rows = listed_rows(tx)?;
    let found = workspace::list(tx)?;
    rows.into_iter()
        .zip(found)
        .map(|((mut line, mut value), found)| {
            let linked = held.linked(tx, holder, found.id)?;
            if let Some(linked) = &linked {
                let names: Vec<&str> = linked
                    .machines
                    .iter()
                    .map(|machine| machine.name.as_str())
                    .collect();
                line.push_str(&format!(
                    " (shared by {} with {})",
                    linked.owning_machine.name,
                    names.join(", ")
                ));
            }
            value["linked"] = json!(linked);
            Ok((line, value))
        })
        .collect()
}

fn listed_rows(
    tx: &rusqlite::Connection,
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
