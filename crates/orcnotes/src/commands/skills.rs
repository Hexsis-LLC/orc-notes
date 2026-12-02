//! `orcnotes skills`: install the Orc Notes skill for Claude Code, compare the
//! installed copy's version and content with the CLI's, acknowledge it, and
//! remove it. None needs a workspace.

use crate::cli::SkillsCommand;
use crate::context::Context;
use crate::output::{CommandResult, Output};
use crate::skill::{self, CLI_VERSION, CONTENT_HASH, Copy, Refresh};
use orcnotes_core::{Error, ErrorCode, Result, skill_ack, store, updates};
use serde_json::json;
use std::path::Path;

pub fn run(command: &SkillsCommand, ctx: &mut Context) -> CommandResult {
    match command {
        SkillsCommand::Install => install(ctx),
        SkillsCommand::Status => status(ctx),
        SkillsCommand::Ack => ack(ctx),
        SkillsCommand::Remove => remove(),
    }
}

fn install(ctx: &mut Context) -> CommandResult {
    let path = skill::path()?;
    // The skill copy first, so nothing after it can leave the skill missing
    // (retro-findings FR-101). The core never downgrades it (FR-006).
    skill::install(&path)?;
    // Each harness's block on its own: a failure leaves that file unchanged
    // and is refused once everything else is in.
    let (blocks, block_failed) = crate::blocks::install(ctx)?;
    let hooks = crate::blocks::check_hooks().and_then(|()| crate::blocks::install_hooks());
    if let Some(failed) = block_failed {
        let mut refused = Error::new(
            failed.code,
            format!(
                "installed the Orc Notes skill at {}, but {}; every other instruction block is installed",
                path.display(),
                failed.message
            ),
        );
        if let Some(details) = failed.details.clone() {
            refused = refused.with_details(details);
        }
        return Err(refused.into());
    }
    let hooks = hooks?;
    let shown = path.display().to_string();
    let next = if acknowledged(ctx)? {
        "It is already acknowledged."
    } else {
        "Read it, then run `orcnotes skills ack` before your next write."
    };
    let mut block_lines: Vec<String> = blocks
        .iter()
        .map(|block| match &block.skipped {
            Some(reason) => format!("Left the instruction block off: {reason}."),
            None => format!(
                "{} the Orc Notes instruction block in {} for {}.",
                if block.changed { "Wrote" } else { "Kept" },
                block.path,
                block.harness.as_str()
            ),
        })
        .collect();
    for hook in &hooks {
        block_lines.push(format!(
            "{} the Orc Notes hooks in {} for {}.",
            if hook.changed == Some(true) {
                "Wrote"
            } else {
                "Kept"
            },
            hook.path,
            hook.harness.as_str()
        ));
        if hook.harness == orcnotes_core::block::Harness::Codex && hook.changed == Some(true) {
            block_lines.push(
                "Codex runs a hook only once you trust it: open `/hooks` in Codex and trust the Orc Notes `SessionStart` hook."
                    .to_owned(),
            );
        }
    }
    Ok(Output::new(
        json!({"path": shown, "version": CLI_VERSION, "blocks": blocks, "hooks": hooks}),
        format!(
            "Installed the Orc Notes skill {CLI_VERSION} at {shown}.\n{}\n{next}",
            block_lines.join("\n")
        ),
    ))
}

/// Removes the global copy and the instruction blocks; the core refuses a
/// symbolic link and a missing copy, as it does for the desktop app
/// (FR-022), and an edited block refuses before anything changes
/// (retro-findings FR-084, FR-085).
fn remove() -> CommandResult {
    let path = skill::path()?;
    let installed = skill::status()?.installed;
    crate::blocks::check_hooks()?;
    let blocks = crate::blocks::remove()?;
    let hooks = crate::blocks::remove_hooks()?;
    if installed || (blocks.is_empty() && hooks.is_empty()) {
        skill::remove(&path)?;
    }
    let shown = path.display().to_string();
    let mut text = if installed {
        format!("Removed the Orc Notes skill from {shown}.")
    } else {
        format!("The Orc Notes skill wasn't installed at {shown}.")
    };
    for removed in &blocks {
        text.push_str(&format!(
            "\nRemoved the Orc Notes instruction block from {removed}."
        ));
    }
    for removed in &hooks {
        text.push_str(&format!("\nRemoved the Orc Notes hooks from {removed}."));
    }
    text.push_str(
        "\nUntil it's installed again with `orcnotes skills install`, writes are refused.",
    );
    Ok(Output::new(
        json!({"path": shown, "removed": installed, "blocks_removed": blocks, "hooks_removed": hooks}),
        text,
    ))
}

fn status(ctx: &mut Context) -> CommandResult {
    let status = skill::status()?;
    let acknowledged = acknowledged(ctx)?;
    let shown = status.path.display().to_string();
    let mut text = if status.installed {
        let verdict = match status.copy {
            Copy::Current => "It is up to date.".to_owned(),
            Copy::Newer(_) => format!(
                "It is newer than the CLI; to get the newer CLI, {}.",
                updates::newest_release_advice(updates::DELIVERY)
            ),
            _ => "It is out of date; run `orcnotes skills install` to refresh it.".to_owned(),
        };
        format!(
            "The Orc Notes skill is installed at {shown}: version {} (content {}); the CLI is version {CLI_VERSION} (content {CONTENT_HASH}).\n{verdict}",
            status.installed_version.as_deref().unwrap_or("unknown"),
            status.installed_content.as_deref().unwrap_or("unknown")
        )
    } else {
        format!(
            "The Orc Notes skill isn't installed at {shown}; the CLI is version {CLI_VERSION}.\nInstall it with `orcnotes skills install`."
        )
    };
    text.push('\n');
    text.push_str(if acknowledged {
        "This CLI's skill is acknowledged."
    } else {
        "This CLI's skill isn't acknowledged; read it, then run `orcnotes skills ack`."
    });
    let blocks = crate::blocks::statuses(ctx)?;
    let hooks = crate::blocks::hook_statuses()?;
    for hook in &hooks {
        let state = serde_json::to_value(hook.state)
            .ok()
            .and_then(|state| state.as_str().map(str::to_owned))
            .unwrap_or_default();
        text.push_str(&format!(
            "\nHooks for {} in {}: {state}.",
            hook.harness.as_str(),
            hook.path
        ));
    }
    for block in &blocks {
        let state = serde_json::to_value(&block.state)
            .ok()
            .and_then(|state| state.as_str().map(str::to_owned))
            .unwrap_or_default();
        text.push_str(&format!(
            "\nInstruction block for {} in {}: {state}{}.",
            block.harness.as_str(),
            block.path,
            block
                .reason
                .as_deref()
                .map(|reason| format!(" ({reason})"))
                .unwrap_or_default()
        ));
    }
    Ok(Output::new(
        json!({
            "path": shown,
            "installed": status.installed,
            "installed_version": status.installed_version,
            "cli_version": CLI_VERSION,
            "acknowledged": acknowledged,
            "blocks": blocks,
            "hooks": hooks,
        }),
        text,
    ))
}

/// Records that the agent reread the skill, once the copy it reads is
/// current (FR-007). Like every command but `skills install` and `skills
/// status`, it first refreshes an out-of-date global copy; one it refreshes
/// now hasn't been read yet, so it isn't acknowledged until the next run,
/// unless this version and content hash are already acknowledged, which the
/// acknowledgement then refuses with `NO_CHANGE`.
fn ack(ctx: &mut Context) -> CommandResult {
    let refresh = skill::refresh();
    let copy = skill::check(&refresh, &ctx.cwd()?)?;
    if let Refresh::Refreshed(path) = &refresh
        && !acknowledged(ctx)?
    {
        return Err(Error::new(
            ErrorCode::SkillAckRequired,
            format!(
                "the CLI just refreshed the Orc Notes skill at {} to {CLI_VERSION} (content {CONTENT_HASH}), so you haven't read it yet: read it, then run `orcnotes skills ack` again",
                path.display()
            ),
        )
        .into());
    }
    let at = ctx
        .store()?
        .write(|tx| skill_ack::acknowledge(tx, CLI_VERSION, CONTENT_HASH))?;
    Ok(Output::new(
        json!({
            "version": CLI_VERSION,
            "content_hash": CONTENT_HASH,
            "acknowledged_at": at,
        }),
        format!(
            "Acknowledged the Orc Notes skill {CLI_VERSION} (content {CONTENT_HASH}) at {}.",
            copy.display()
        ),
    ))
}

/// Refuses a write with `SKILL_ACK_REQUIRED` until this CLI's version and
/// skill content hash are acknowledged (FR-007). `copy` is the current copy
/// the agent should read. Acknowledgements are only ever added, so reading
/// it before the command's own transaction can't let a write through wrongly.
pub fn ensure_acknowledged(ctx: &mut Context, copy: &Path) -> Result<()> {
    let acknowledged = ctx
        .store()?
        .read(|tx| skill_ack::is_acknowledged(tx, CLI_VERSION, CONTENT_HASH))?;
    if acknowledged {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::SkillAckRequired,
        format!(
            "the Orc Notes skill {CLI_VERSION} (content {CONTENT_HASH}) at {} isn't acknowledged: read it, then run `orcnotes skills ack`",
            copy.display()
        ),
    ))
}

/// Whether this CLI's version and skill content hash are acknowledged,
/// without creating a database that doesn't exist yet.
pub fn acknowledged(ctx: &mut Context) -> Result<bool> {
    if !store::data_dir()?.join(store::DATABASE_FILE).exists() {
        return Ok(false);
    }
    ctx.store()?
        .read(|tx| skill_ack::is_acknowledged(tx, CLI_VERSION, CONTENT_HASH))
}
