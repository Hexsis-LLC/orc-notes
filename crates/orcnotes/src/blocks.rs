//! The instruction block in the CLI (retro-findings FR-080 to FR-088):
//! `skills install`, `skills remove`, and `skills status` manage it, the
//! skill gate restores a missing one and refreshes an outdated one before a
//! write, and the commands that change sessions or instructions refresh it
//! after they run.

use crate::context::Context;
use orcnotes_core::block::{self, File, Harness, State, Wrote};
use orcnotes_core::hooks;
use orcnotes_core::{Error, ErrorCode, Result};
use serde::Serialize;

/// This machine's global ID when it is connected to a sync service, so the
/// block lists only its own sessions.
pub(crate) fn this_machine() -> Option<String> {
    let files = orcnotes_core::sync::settings::Files::default_location().ok()?;
    orcnotes_core::sync::settings::writer(&files)
        .ok()
        .flatten()
        .map(|writer| writer.this.gid)
}

/// Each harness's file with the lines its block should hold now. Before
/// there is a database, which `skills install` never creates, the block
/// holds the rule alone.
fn planned(ctx: &mut Context) -> Result<Vec<(File, String)>> {
    let files = block::files()?;
    if !orcnotes_core::store::data_dir()?
        .join(orcnotes_core::store::DATABASE_FILE)
        .exists()
    {
        let inner = block::content_without_data();
        return Ok(files
            .into_iter()
            .map(|file| (file, inner.clone()))
            .collect());
    }
    let machine = this_machine();
    ctx.store()?.read(|tx| {
        files
            .into_iter()
            .map(|file| {
                let inner = block::content(tx, file.harness, machine.as_deref())?;
                Ok((file, inner))
            })
            .collect()
    })
}

/// One file's block as `skills status` reports it.
#[derive(Debug, Clone, Serialize)]
pub struct BlockStatus {
    pub harness: Harness,
    pub path: String,
    pub state: State,
}

/// What `skills install` did to one file.
#[derive(Debug, Clone, Serialize)]
pub struct Installed {
    pub harness: Harness,
    pub path: String,
    pub changed: bool,
}

/// Writes the block into each harness's file (FR-080), refusing the whole
/// install before writing anything when any block was edited by hand
/// (FR-084).
pub fn install(ctx: &mut Context) -> Result<Vec<Installed>> {
    let planned = planned(ctx)?;
    for (file, inner) in &planned {
        if block::state(&file.path, inner)? == State::Edited {
            return Err(block::edited_error(&file.path));
        }
    }
    let mut installed = Vec::new();
    for (file, inner) in &planned {
        let wrote = block::write(&file.path, inner)?;
        installed.push(Installed {
            harness: file.harness,
            path: file.path.display().to_string(),
            changed: wrote != Wrote::Nothing,
        });
    }
    Ok(installed)
}

/// Takes the block out of each harness's file, refusing before changing
/// anything when one was edited by hand (FR-084, FR-085). Returns the files
/// a block was taken out of.
pub fn remove() -> Result<Vec<String>> {
    let files = block::files()?;
    for file in &files {
        if !block::is_link(&file.path) && block::state(&file.path, "")? == State::Edited {
            return Err(block::edited_error(&file.path));
        }
    }
    let mut removed = Vec::new();
    for file in &files {
        if block::is_link(&file.path) {
            continue;
        }
        if block::remove(&file.path)? {
            removed.push(file.path.display().to_string());
        }
    }
    Ok(removed)
}

/// Each harness's block: `current`, `outdated`, `missing`, or `edited`
/// (FR-085).
pub fn statuses(ctx: &mut Context) -> Result<Vec<BlockStatus>> {
    planned(ctx)?
        .into_iter()
        .map(|(file, inner)| {
            Ok(BlockStatus {
                harness: file.harness,
                path: file.path.display().to_string(),
                state: block::state(&file.path, &inner)?,
            })
        })
        .collect()
}

/// Before a write, as the skill gate does for the skill copy: refuses with
/// `INSTRUCTION_BLOCK_EDITED` while a block was edited by hand, refreshes an
/// outdated one, and installs a missing one in Claude Code's file while the
/// skill is installed there (FR-084, FR-088). A block it can't write refuses the write with
/// `SKILL_REFRESH_FAILED`. Returns the notices to print.
pub fn gate(ctx: &mut Context, skill_installed: bool) -> Result<Vec<String>> {
    let mut notices = Vec::new();
    for (file, inner) in planned(ctx)? {
        if block::is_link(&file.path) {
            continue;
        }
        let state = block::state(&file.path, &inner)?;
        let wanted = match state {
            State::Current => continue,
            State::Edited => return Err(block::edited_error(&file.path)),
            State::Outdated => true,
            State::Missing => file.harness == Harness::ClaudeCode && skill_installed,
        };
        if !wanted {
            continue;
        }
        match block::write(&file.path, &inner) {
            Ok(_) => notices.push(match state {
                State::Missing => format!(
                    "Installed the Orc Notes instruction block in {}, which keeps the rule to resume after compaction where {} reads it.",
                    file.path.display(),
                    file.harness.as_str()
                ),
                _ => format!(
                    "Refreshed the Orc Notes instruction block in {}.",
                    file.path.display()
                ),
            }),
            Err(error) => return Err(refresh_failed(&file, &error)),
        }
    }
    Ok(notices)
}

/// After a command that changed what a block holds (FR-083): rewrites each
/// block whose content changed, writing only when it differs, and leaves a
/// file with no block alone. A block it can't write is reported as a notice,
/// since the command's own change is done; the next write's gate refuses
/// until it is fixed.
pub fn refresh(ctx: &mut Context) -> Vec<String> {
    let planned = match planned(ctx) {
        Ok(planned) => planned,
        Err(error) => {
            return vec![format!(
                "couldn't refresh the Orc Notes instruction blocks: {}",
                error.message
            )];
        }
    };
    let mut notices = Vec::new();
    for (file, inner) in planned {
        if block::is_link(&file.path) {
            continue;
        }
        match block::state(&file.path, &inner) {
            Ok(State::Outdated) => {
                if let Err(error) = block::write(&file.path, &inner) {
                    notices.push(format!(
                        "couldn't refresh the Orc Notes instruction block in {}: {}; the next write is refused until it can be",
                        file.path.display(),
                        error.message
                    ));
                }
            }
            Ok(State::Edited) => notices.push(format!(
                "the Orc Notes instruction block in {} was edited by hand, so it wasn't refreshed; the next write is refused until it's fixed",
                file.path.display()
            )),
            Ok(State::Current | State::Missing) => {}
            Err(error) => notices.push(format!(
                "couldn't read the Orc Notes instruction block in {}: {}",
                file.path.display(),
                error.message
            )),
        }
    }
    notices
}

fn refresh_failed(file: &File, error: &Error) -> Error {
    if error.code == ErrorCode::InstructionBlockEdited {
        return error.clone();
    }
    Error::new(
        ErrorCode::SkillRefreshFailed,
        format!(
            "couldn't refresh the Orc Notes instruction block in {}: {}; fix that, then retry",
            file.path.display(),
            error.message
        ),
    )
    .with_details(serde_json::json!({ "path": file.path }))
}

/// One harness's hooks as `skills install` and `skills status` report them
/// (FR-090, FR-100).
#[derive(Debug, Clone, Serialize)]
pub struct HookStatus {
    pub harness: Harness,
    pub path: String,
    pub state: hooks::State,
    /// Whether the command changed the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<bool>,
}

/// Refuses before anything changes when a hook file isn't valid settings
/// (`HARNESS_SETTINGS_INVALID`).
pub fn check_hooks() -> Result<()> {
    for file in hooks::files()? {
        if !block::is_link(&file.path) {
            hooks::state(&file)?;
        }
    }
    Ok(())
}

/// Merges the hooks into each harness's settings (FR-090, FR-100).
pub fn install_hooks() -> Result<Vec<HookStatus>> {
    hooks::files()?
        .into_iter()
        .map(|file| {
            let wrote = hooks::install(&file)?;
            Ok(HookStatus {
                harness: file.harness,
                path: file.path.display().to_string(),
                state: hooks::State::Current,
                changed: Some(wrote == hooks::Wrote::Written),
            })
        })
        .collect()
}

/// Takes the hooks out of each harness's settings, returning the files they
/// were taken out of.
pub fn remove_hooks() -> Result<Vec<String>> {
    let mut removed = Vec::new();
    for file in hooks::files()? {
        if block::is_link(&file.path) {
            continue;
        }
        if hooks::remove(&file)? {
            removed.push(file.path.display().to_string());
        }
    }
    Ok(removed)
}

/// Each harness's hooks: `current`, `outdated`, or `missing`.
pub fn hook_statuses() -> Result<Vec<HookStatus>> {
    hooks::files()?
        .into_iter()
        .map(|file| {
            Ok(HookStatus {
                harness: file.harness,
                state: hooks::state(&file)?,
                path: file.path.display().to_string(),
                changed: None,
            })
        })
        .collect()
}

/// Before a write: refreshes outdated hooks, and restores Claude Code's
/// missing ones while the skill is installed, with a notice (FR-096).
/// Settings that can't be read or changed are left alone with a notice:
/// the hooks are a help, and a person's broken settings never hold a
/// write.
pub fn gate_hooks(skill_installed: bool) -> Vec<String> {
    let Ok(files) = hooks::files() else {
        return Vec::new();
    };
    let mut notices = Vec::new();
    for file in files {
        if block::is_link(&file.path) {
            continue;
        }
        let wanted = match hooks::state(&file) {
            Ok(hooks::State::Current) => false,
            Ok(hooks::State::Outdated) => true,
            Ok(hooks::State::Missing) => file.harness == Harness::ClaudeCode && skill_installed,
            Err(error) => {
                notices.push(format!(
                    "couldn't check the Orc Notes hooks in {}: {}",
                    file.path.display(),
                    error.message
                ));
                false
            }
        };
        if !wanted {
            continue;
        }
        match hooks::install(&file) {
            Ok(_) => notices.push(format!(
                "Installed the Orc Notes hooks in {}, which bring your session back after compaction.",
                file.path.display()
            )),
            Err(error) => notices.push(format!(
                "couldn't install the Orc Notes hooks in {}: {}",
                file.path.display(),
                error.message
            )),
        }
    }
    notices
}
