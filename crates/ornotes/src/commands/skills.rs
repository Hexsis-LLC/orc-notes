//! `ornotes skills`: install the OR Notes skill for Claude Code and compare
//! the installed copy's version with the CLI's. Neither needs a workspace.

use crate::cli::SkillsCommand;
use crate::context::Context;
use crate::output::{CommandResult, Output};
use crate::skill::{self, CLI_VERSION};
use serde_json::json;

pub fn run(command: &SkillsCommand, _ctx: &mut Context) -> CommandResult {
    match command {
        SkillsCommand::Install => {
            let path = skill::path()?;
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
                format!(
                    "The OR Notes skill is installed at {shown}: version {}; the CLI is version {CLI_VERSION}.",
                    status.installed_version.as_deref().unwrap_or("unknown")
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
