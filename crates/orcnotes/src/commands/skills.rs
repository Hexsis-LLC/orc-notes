//! `orcnotes skills`: install the Orc Notes skill for Claude Code, compare the
//! installed copy's version and content with the CLI's, acknowledge it, and
//! remove it. None needs a workspace.

use crate::cli::SkillsCommand;
use crate::context::Context;
use crate::output::{CommandResult, Output};
use crate::skill::{self, CLI_VERSION, CONTENT_HASH, Copy, Refresh};
use orcnotes_core::skill::foreign;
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
    // The core never downgrades the skill (FR-006).
    skill::install(&path)?;
    let shown = path.display().to_string();
    let next = if acknowledged(ctx)? {
        "It is already acknowledged."
    } else {
        "Read it, then run `orcnotes skills ack` before your next write."
    };
    Ok(Output::new(
        json!({"path": shown, "version": CLI_VERSION}),
        format!("Installed the Orc Notes skill {CLI_VERSION} at {shown}.\n{next}"),
    ))
}

/// Removes the global copy; the core refuses a symbolic link and a missing
/// copy, as it does for the desktop app (FR-022).
fn remove() -> CommandResult {
    let path = skill::path()?;
    skill::remove(&path)?;
    let shown = path.display().to_string();
    Ok(Output::new(
        json!({"path": shown, "removed": true}),
        format!(
            "Removed the Orc Notes skill from {shown}.\nUntil it's installed again with `orcnotes skills install`, writes are refused."
        ),
    ))
}

fn status(ctx: &mut Context) -> CommandResult {
    let status = skill::status()?;
    let acknowledged = acknowledged(ctx)?;
    let shown = status.path.display().to_string();
    let mut text = if status.copy == Copy::Foreign {
        format!(
            "The Orc Notes skill isn't installed: {}.",
            foreign(&status.path).message
        )
    } else if status.installed {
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
    Ok(Output::new(
        json!({
            "path": shown,
            // Someone else's file isn't this skill installed.
            "installed": status.installed && status.copy != Copy::Foreign,
            "state": status.copy.state(),
            "installed_version": status.installed_version,
            "cli_version": CLI_VERSION,
            "acknowledged": acknowledged,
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
