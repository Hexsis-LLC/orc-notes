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
    /// Why the block is off, for a linked file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What `skills install` did to one file.
#[derive(Debug, Clone, Serialize)]
pub struct Installed {
    pub harness: Harness,
    pub path: String,
    pub changed: bool,
    /// Why the block was left off, for a linked file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
}

/// Writes the block into each harness's file (FR-080), each harness on its
/// own: a linked file is left alone and reported (FR-117), and a block that
/// is edited or can't be written leaves its file unchanged while the other
/// harness's block is still installed (FR-101). Returns what was done, and
/// the first failure, if any, to refuse with once everything else is in.
pub fn install(ctx: &mut Context) -> Result<(Vec<Installed>, Option<Error>)> {
    let mut installed = Vec::new();
    let mut failed = None;
    for (file, inner) in planned(ctx)? {
        let path = file.path.display().to_string();
        if let Some(reason) = block::linked(&file) {
            installed.push(Installed {
                harness: file.harness,
                path,
                changed: false,
                skipped: Some(reason),
            });
            continue;
        }
        let wrote = match block::state(&file.path, &inner) {
            Ok(State::Edited) => Err(block::edited_error(&file.path)),
            Ok(_) => block::write(&file.path, &inner),
            Err(error) => Err(error),
        };
        match wrote {
            Ok(wrote) => {
                let _ = remove_unread(&file);
                installed.push(Installed {
                    harness: file.harness,
                    path,
                    changed: wrote != Wrote::Nothing,
                    skipped: None,
                });
            }
            Err(error) => {
                failed.get_or_insert(error);
            }
        }
    }
    Ok((installed, failed))
}

/// Takes the block out of a Codex file Codex no longer reads, when it has
/// one (FR-105), returning whether it did, since the block then belongs in
/// the file Codex reads now. A failure there is left for `skills status` to
/// report.
fn remove_unread(file: &File) -> bool {
    block::unread_file(file)
        .filter(|unread| !block::is_link(unread))
        .is_some_and(|unread| block::remove(&unread).unwrap_or(false))
}

/// Every file that may hold a block: each harness's file, and the Codex file
/// Codex no longer reads.
fn every_file() -> Result<Vec<File>> {
    let mut all = Vec::new();
    for file in block::files()? {
        if let Some(unread) = block::unread_file(&file) {
            all.push(File {
                harness: file.harness,
                path: unread,
            });
        }
        all.push(file);
    }
    Ok(all)
}

/// Takes the block out of each file that may hold one, both of Codex's
/// included, refusing before changing anything when one was edited by hand
/// (FR-084, FR-085, FR-105). A linked file is left alone. Returns the files
/// a block was taken out of.
pub fn remove() -> Result<Vec<String>> {
    let files: Vec<File> = every_file()?
        .into_iter()
        .filter(|file| block::linked(file).is_none())
        .collect();
    for file in &files {
        if block::state(&file.path, "")? == State::Edited {
            return Err(block::edited_error(&file.path));
        }
    }
    let mut removed = Vec::new();
    for file in &files {
        if block::remove(&file.path)? {
            removed.push(file.path.display().to_string());
        }
    }
    Ok(removed)
}

/// Each harness's block: `current`, `outdated`, `missing`, `edited`,
/// `linked`, or `unreadable`, and `stale` for a block in the Codex file
/// Codex no longer reads (FR-085, FR-103, FR-105, FR-117).
pub fn statuses(ctx: &mut Context) -> Result<Vec<BlockStatus>> {
    let mut statuses = Vec::new();
    for (file, inner) in planned(ctx)? {
        if let Some(unread) = block::unread_file(&file)
            && matches!(block::state(&unread, ""), Ok(state) if state != State::Missing)
        {
            statuses.push(BlockStatus {
                harness: file.harness,
                path: unread.display().to_string(),
                state: State::Stale,
                reason: None,
            });
        }
        let linked = block::linked(&file);
        let state = match &linked {
            Some(_) => State::Linked,
            None => block::state(&file.path, &inner).unwrap_or(State::Unreadable),
        };
        statuses.push(BlockStatus {
            harness: file.harness,
            path: file.path.display().to_string(),
            state,
            reason: linked,
        });
    }
    Ok(statuses)
}

/// Why each harness's block is off because its file is linked, as lines for
/// `session resume` (FR-117).
pub fn linked_lines() -> Vec<String> {
    block::files()
        .map(|files| {
            files
                .iter()
                .filter_map(block::linked)
                .map(|reason| format!("Instruction block off: {reason}."))
                .collect()
        })
        .unwrap_or_default()
}

/// Before a write, as the skill gate does for the skill copy (FR-084,
/// FR-088, FR-103): refuses with `INSTRUCTION_BLOCK_EDITED` while a block
/// was edited by hand, refreshes an outdated one, installs Claude Code's
/// missing one while the skill is installed, and takes out a block left in
/// the Codex file Codex no longer reads. Where Orc Notes keeps a block, or
/// should, a file it can't read or write refuses the write with
/// `SKILL_REFRESH_FAILED`, naming the file and the fix; a harness where
/// nothing of Orc Notes is installed and whose file can't be read is
/// skipped, as is a linked file. Returns the notices to print.
pub fn gate(ctx: &mut Context, skill_installed: bool) -> Result<Vec<String>> {
    let mut notices = Vec::new();
    for (file, inner) in planned(ctx)? {
        if block::linked(&file).is_some() {
            continue;
        }
        let moved = remove_unread(&file);
        let kept_here = moved || (file.harness == Harness::ClaudeCode && skill_installed);
        let state = match block::state(&file.path, &inner) {
            Ok(state) => state,
            Err(error) if kept_here => return Err(refresh_failed(&file, &error)),
            Err(_) => continue,
        };
        let wanted = match state {
            State::Current => continue,
            State::Edited => return Err(block::edited_error(&file.path)),
            State::Outdated => true,
            State::Missing => kept_here,
            State::Linked | State::Unreadable | State::Stale => false,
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
/// block whose content changed, writing only when it differs, leaves a file
/// with no block alone, and takes out a block left in the Codex file Codex
/// no longer reads. A block it can't write is reported as a notice, since
/// the command's own change is done; the next write's gate refuses with
/// `SKILL_REFRESH_FAILED` until it can be written.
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
        if block::linked(&file).is_some() {
            continue;
        }
        let moved = remove_unread(&file);
        match block::state(&file.path, &inner) {
            Ok(State::Missing) if moved => {
                if let Err(error) = block::write(&file.path, &inner) {
                    notices.push(format!(
                        "couldn't move the Orc Notes instruction block into {}: {}; the next write is refused until it can be",
                        file.path.display(),
                        error.message
                    ));
                }
            }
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
            Ok(_) => {}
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
/// A hook file that can't be read is left out, so the blocks' report still
/// stands (retro-findings FR-103).
pub fn hook_statuses() -> Result<Vec<HookStatus>> {
    let mut statuses = Vec::new();
    for file in hooks::files()? {
        let state = match hooks::state(&file) {
            Ok(state) => state,
            Err(error) if error.code == ErrorCode::Io => continue,
            Err(error) => return Err(error),
        };
        statuses.push(HookStatus {
            harness: file.harness,
            state,
            path: file.path.display().to_string(),
            changed: None,
        });
    }
    Ok(statuses)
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
