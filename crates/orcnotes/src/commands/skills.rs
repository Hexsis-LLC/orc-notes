//! `orcnotes skills`: install the Orc Notes skill for the harnesses named, show
//! every copy a harness loads beside the CLI's version, acknowledge it, and
//! remove it. None needs a workspace.

use crate::cli::{SkillHarnesses, SkillsCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output};
use crate::skill::{self, CLI_VERSION, CONTENT_HASH, Copy, Refresh};
use orcnotes_core::harness::names_of;
use orcnotes_core::names::CLI;
use orcnotes_core::skill::folders::{MANAGED, SkillFolder, Variables};
use orcnotes_core::skill::{Place, foreign, other_copies};
use orcnotes_core::{Error, ErrorCode, Result, renamed, skill_ack, store, updates};
use serde_json::json;
use std::path::Path;

pub fn run(command: &SkillsCommand, ctx: &mut Context) -> CommandResult {
    match command {
        SkillsCommand::Install(harnesses) => install(harnesses, ctx),
        SkillsCommand::Status => status(ctx),
        SkillsCommand::Ack => ack(ctx),
        SkillsCommand::Remove(harnesses) => remove(harnesses),
    }
}

/// The managed harnesses a command's flags name, in [`MANAGED`]'s order, or a
/// refusal that gives the forms that work (harness-agent-skills FR-010).
/// `verb` is `install` or `remove`.
fn chosen(verb: &str, flags: &SkillHarnesses) -> Result<Vec<&'static str>> {
    let refused = |message: String| Err(Error::new(ErrorCode::InvalidInput, message));
    if flags.all != flags.harness.is_empty() {
        let why = if flags.all {
            "takes --all or --harness, not both"
        } else {
            "needs the harnesses it's for"
        };
        return refused(format!(
            "`skills {verb}` {why}: run `{CLI} skills {verb} --all` for {}, or `{CLI} skills {verb} --harness <harness>` for one, repeating the flag for several",
            names_of(&MANAGED)
        ));
    }
    if flags.all {
        return Ok(MANAGED.to_vec());
    }
    for harness in &flags.harness {
        if harness == "t3-code" {
            return refused(format!(
                "T3 Code loads no skills of its own: it runs agents as Claude Code or Codex, so run `{CLI} skills {verb} --harness claude-code` or `{CLI} skills {verb} --harness codex`, for the one it runs"
            ));
        }
        if !MANAGED.contains(&harness.as_str()) {
            return refused(format!(
                "Orc Notes manages no skill for '{harness}': name claude-code, codex, antigravity, or grok-build, or run `{CLI} skills {verb} --all` for all four"
            ));
        }
    }
    Ok(MANAGED
        .into_iter()
        .filter(|id| flags.harness.iter().any(|named| named == id))
        .collect())
}

/// The copies that serve `harnesses`, one per folder.
fn places_for(harnesses: &[&'static str]) -> Result<Vec<Place>> {
    SkillFolder::ALL
        .into_iter()
        .filter_map(|folder| {
            let harness = harnesses.iter().find(|id| folder.serves().contains(id))?;
            Some(Place::here(folder).map(|place| place.for_harness(harness)))
        })
        .collect()
}

/// The command a refusal gives to `verb` the skill for `harnesses`.
fn command_for(verb: &str, harnesses: &[&str]) -> String {
    if harnesses.len() == MANAGED.len() {
        return format!("{CLI} skills {verb} --all");
    }
    let flags: Vec<String> = harnesses
        .iter()
        .map(|harness| renamed::flag("harness", harness))
        .collect();
    format!("{CLI} skills {verb} {}", flags.join(" "))
}

fn install(flags: &SkillHarnesses, ctx: &mut Context) -> CommandResult {
    let places = places_for(&chosen("install", flags)?)?;
    let written = orcnotes_core::skill::install_all(&places)?;
    let next = if acknowledged(ctx)? {
        "It is already acknowledged."
    } else {
        "Read it, then run `orcnotes skills ack` before your next write."
    };
    let folders: Vec<serde_json::Value> = places
        .iter()
        .zip(&written)
        .map(|(place, written)| {
            json!({
                "path": place.path.display().to_string(),
                "harnesses": place.folder.serves(),
                "written": written,
            })
        })
        .collect();
    let lines: Vec<String> = places
        .iter()
        .zip(&written)
        .map(|(place, written)| {
            let names = names_of(place.folder.serves());
            let path = place.path.display();
            if *written {
                format!("Installed the Orc Notes skill {CLI_VERSION} for {names} at {path}.")
            } else {
                format!("The copy for {names} at {path} was already up to date.")
            }
        })
        .collect();
    Ok(Output::new(
        json!({ "version": CLI_VERSION, "folders": folders }),
        format!("{}\n{next}", lines.join("\n")),
    ))
}

/// Removes the copies that serve the harnesses named. While the shared folder
/// holds Orc Notes' copy, naming only some of the harnesses it serves is
/// refused, since the others would lose it too (harness-agent-skills FR-013).
fn remove(flags: &SkillHarnesses) -> CommandResult {
    let harnesses = chosen("remove", flags)?;
    let places = places_for(&harnesses)?;
    for place in &places {
        let serves = place.folder.serves();
        let others: Vec<&str> = serves
            .iter()
            .copied()
            .filter(|id| !harnesses.contains(id))
            .collect();
        let ours = matches!(
            Copy::read(&place.path),
            Copy::Current | Copy::Newer(_) | Copy::Outdated
        );
        if ours && !others.is_empty() {
            let every: Vec<&str> = MANAGED
                .into_iter()
                .filter(|id| harnesses.contains(id) || others.contains(id))
                .collect();
            let command = command_for("remove", &every);
            return Err(Error::new(
                ErrorCode::SkillFolderShared,
                format!(
                    "the copy at {} serves {} too, so removing it takes the skill from them: to remove it for all of them, run `{command}`",
                    place.path.display(),
                    names_of(&others)
                ),
            )
            .with_details(json!({ "path": place.path, "harnesses": others, "command": command }))
            .into());
        }
    }
    let removed = orcnotes_core::skill::remove_all(&places)?;
    let folders: Vec<serde_json::Value> = places
        .iter()
        .zip(&removed)
        .map(|(place, removed)| {
            json!({
                "path": place.path.display().to_string(),
                "harnesses": place.folder.serves(),
                "removed": removed,
            })
        })
        .collect();
    let lines: Vec<String> = places
        .iter()
        .zip(&removed)
        .map(|(place, removed)| {
            let names = names_of(place.folder.serves());
            let path = place.path.display();
            if *removed {
                format!("Removed the Orc Notes skill for {names} from {path}.")
            } else {
                format!("There was no copy for {names} at {path}.")
            }
        })
        .collect();
    Ok(Output::new(
        json!({ "folders": folders }),
        format!(
            "{}\nWrites need a copy the session's harness loads; `{}` puts it back.",
            lines.join("\n"),
            command_for("install", &harnesses)
        ),
    ))
}

/// Every copy a managed harness loads, compared with this CLI's skill
/// (harness-agent-skills FR-012).
fn status(ctx: &mut Context) -> CommandResult {
    let acknowledged = acknowledged(ctx)?;
    let mut harnesses = Vec::new();
    let mut lines = vec![format!(
        "This CLI's Orc Notes skill is version {CLI_VERSION} (content {CONTENT_HASH})."
    )];
    let mut advice = Vec::new();
    for folder in SkillFolder::ALL {
        let place = Place::here(folder)?;
        let path = place.path.display().to_string();
        let (copy, version) = Copy::read_with_version(&place.path);
        for harness in folder.serves() {
            harnesses.push(json!({
                "harness": harness,
                "path": path,
                "state": copy.state(),
                "version": version,
            }));
            lines.push(format!(
                "- {}: {}, at {path}",
                names_of(&[harness]),
                described(&copy)
            ));
        }
        advice.extend(advice_for(&place, &copy));
    }
    let others = other_copies(&Variables::current(), &skill::project_roots(&ctx.cwd()?));
    if !others.is_empty() {
        lines.push("Copies in other folders, which Orc Notes never changes:".to_owned());
    }
    for other in &others {
        lines.push(format!(
            "- {}, at {}, read by {}",
            described(&other.copy),
            other.path.display(),
            names_of(other.readers)
        ));
    }
    lines.extend(advice);
    lines.push(
        if acknowledged {
            "This CLI's skill is acknowledged."
        } else {
            "This CLI's skill isn't acknowledged; read it, then run `orcnotes skills ack`."
        }
        .to_owned(),
    );
    let others: Vec<serde_json::Value> = others
        .iter()
        .map(|other| {
            json!({
                "path": other.path.display().to_string(),
                "state": other.copy.state(),
                "version": other.version,
                "readers": other.readers,
                "project": other.project,
            })
        })
        .collect();
    Ok(Output::new(
        json!({
            "cli_version": CLI_VERSION,
            "acknowledged": acknowledged,
            "harnesses": harnesses,
            "other_copies": others,
        }),
        lines.join("\n"),
    ))
}

/// A copy's state in a person's words.
fn described(copy: &Copy) -> String {
    match copy {
        Copy::Missing => "not installed".to_owned(),
        Copy::Current => "up to date".to_owned(),
        Copy::Newer(version) => format!("newer than this CLI ({version})"),
        Copy::Outdated => "out of date".to_owned(),
        Copy::Foreign => "not written by Orc Notes".to_owned(),
        Copy::Unreadable(_) => "unreadable".to_owned(),
    }
}

/// What to do about one of Orc Notes' copies that isn't current.
fn advice_for(place: &Place, copy: &Copy) -> Option<String> {
    let names = names_of(place.folder.serves());
    let install = place.install_command();
    match copy {
        Copy::Current => None,
        Copy::Missing => Some(format!(
            "The skill isn't installed for {names}: to install it there, run `{install}`."
        )),
        Copy::Outdated => Some(format!(
            "The copy for {names} is out of date; run `{install}` to refresh it."
        )),
        Copy::Newer(_) => Some(format!(
            "The copy for {names} is newer than the CLI; to get the newer CLI, {}.",
            updates::newest_release_advice(updates::DELIVERY)
        )),
        Copy::Foreign => Some(format!("{}.", foreign(place).message)),
        Copy::Unreadable(cause) => Some(format!(
            "The copy for {names} can't be read ({cause}): fix that, then run `{install}`."
        )),
    }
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
