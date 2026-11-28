//! `ornotes skills`: install the OR Notes skill for Claude Code and compare
//! the installed copy's version and content with the CLI's. Neither needs a
//! workspace.

use crate::cli::SkillsCommand;
use crate::context::Context;
use crate::output::{CommandResult, Output};
use crate::skill::{self, CLI_VERSION, CONTENT_HASH, Copy};
use ornotes_core::{Error, ErrorCode};
use serde_json::json;

pub fn run(command: &SkillsCommand, _ctx: &mut Context) -> CommandResult {
    match command {
        SkillsCommand::Install => {
            let path = skill::path()?;
            // The CLI never downgrades the skill (FR-006).
            if let Copy::Newer(version) = Copy::read(&path) {
                return Err(Error::new(
                    ErrorCode::SkillNewerThanCli,
                    format!(
                        "the OR Notes skill at {} is version {version}, newer than this CLI's {CLI_VERSION}, and OR Notes never downgrades it: install the newer CLI with `task install`, or remove that copy",
                        path.display()
                    ),
                )
                .into());
            }
            skill::write(&path)?;
            let shown = path.display().to_string();
            Ok(Output::new(
                json!({"path": shown, "version": CLI_VERSION}),
                format!("Installed the OR Notes skill {CLI_VERSION} at {shown}."),
            ))
        }
        SkillsCommand::Status => {
            let status = skill::status()?;
            let shown = status.path.display().to_string();
            let text = if status.installed {
                let verdict = match status.copy {
                    Copy::Current => "It is up to date.",
                    Copy::Newer(_) => {
                        "It is newer than the CLI; install the newer CLI with `task install`."
                    }
                    _ => "It is out of date; run `ornotes skills install` to refresh it.",
                };
                format!(
                    "The OR Notes skill is installed at {shown}: version {} (content {}); the CLI is version {CLI_VERSION} (content {CONTENT_HASH}).\n{verdict}",
                    status.installed_version.as_deref().unwrap_or("unknown"),
                    status.installed_content.as_deref().unwrap_or("unknown")
                )
            } else {
                format!(
                    "The OR Notes skill isn't installed at {shown}; the CLI is version {CLI_VERSION}.\nInstall it with `ornotes skills install`."
                )
            };
            Ok(Output::new(
                json!({
                    "path": shown,
                    "installed": status.installed,
                    "installed_version": status.installed_version,
                    "cli_version": CLI_VERSION,
                }),
                text,
            ))
        }
    }
}
