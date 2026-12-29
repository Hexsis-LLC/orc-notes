//! `orcnotes skills`: install the Orc Notes skill for the harnesses named, show
//! every copy a harness loads beside the CLI's version, acknowledge it, and
//! remove it. None needs a workspace.

use crate::cli::{Command, SessionCommand, SkillHarnesses, SkillsCommand};
use crate::context::Context;
use crate::output::{CommandResult, Failure, Output};
use crate::skill::{self, Ack, CLI_VERSION, CONTENT_HASH, Copies, Copy, Refresh};
use orcnotes_core::harness::{T3_CODE, names_of};
use orcnotes_core::names::CLI;
use orcnotes_core::skill::folders::{MANAGED, SkillFolder, Variables};
use orcnotes_core::skill::{Place, foreign, other_copies};
use orcnotes_core::{
    Error, ErrorCode, Result, renamed, session, skill_ack, store, updates, workspace,
};
use serde_json::json;
use std::path::Path;

pub fn run(command: &SkillsCommand, ctx: &mut Context) -> CommandResult {
    match command {
        SkillsCommand::Install(harnesses) => install(harnesses, ctx),
        // It only reads.
        SkillsCommand::Status => status(ctx).map_err(unchanged),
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
        if harness == T3_CODE {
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

/// Refuses to change any of `places` while one holds someone else's file,
/// naming every such file at once. `then` ends the advice.
fn ensure_none_foreign(places: &[Place], then: &str) -> Result<()> {
    let found: Vec<&Place> = places
        .iter()
        .filter(|place| Copy::read(&place.path) == Copy::Foreign)
        .collect();
    if found.is_empty() {
        return Ok(());
    }
    Err(foreign(&found, then))
}

/// Whether Orc Notes' own copy, of any version, is at `place`.
fn holds_ours(place: &Place) -> bool {
    matches!(
        Copy::read(&place.path),
        Copy::Current | Copy::Newer(_) | Copy::Outdated
    )
}

/// The copies that serve the harnesses to install the skill for, or why it
/// can't, before any copy is written.
fn to_install(flags: &SkillHarnesses) -> Result<Vec<Place>> {
    let harnesses = chosen("install", flags)?;
    let places = places_for(&harnesses)?;
    let command = command_for("install", &harnesses);
    ensure_none_foreign(&places, &format!(", then run `{command}`"))?;
    Ok(places)
}

fn install(flags: &SkillHarnesses, ctx: &mut Context) -> CommandResult {
    let places = to_install(flags).map_err(Error::as_unchanged)?;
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

/// The harnesses to remove the skill for and the copies that serve them, or
/// why it can't, before any copy goes. While the shared folder holds Orc
/// Notes' copy, naming only some of the harnesses it serves is refused, since
/// the others would lose it too (harness-agent-skills FR-013).
fn to_remove(flags: &SkillHarnesses) -> Result<(Vec<&'static str>, Vec<Place>)> {
    let harnesses = chosen("remove", flags)?;
    let places = places_for(&harnesses)?;
    for place in &places {
        let serves = place.folder.serves();
        let others: Vec<&str> = serves
            .iter()
            .copied()
            .filter(|id| !harnesses.contains(id))
            .collect();
        if holds_ours(place) && !others.is_empty() {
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
            .with_details(json!({ "path": place.path, "harnesses": others, "command": command })));
        }
    }
    // With no copy of Orc Notes' own, clearing the files leaves nothing to
    // remove, so there's no command to give.
    let then = if places.iter().any(holds_ours) {
        format!(", then run `{}`", command_for("remove", &harnesses))
    } else {
        String::new()
    };
    ensure_none_foreign(&places, &then)?;
    Ok((harnesses, places))
}

/// Removes the copies that serve the harnesses named.
fn remove(flags: &SkillHarnesses) -> CommandResult {
    let (harnesses, places) = to_remove(flags).map_err(Error::as_unchanged)?;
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
        Copy::Foreign => {
            let then = format!(", then run `{install}`");
            Some(format!("{}.", foreign(&[place], &then).message))
        }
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
    let refreshes = skill::refresh();
    let untouched = refreshes
        .iter()
        .all(|refresh| matches!(refresh, Refresh::Nothing));
    let acknowledged = acknowledge(ctx, &refreshes);
    if untouched {
        acknowledged.map_err(unchanged)
    } else {
        acknowledged
    }
}

/// `failure`, of a command that changed nothing before it.
fn unchanged(failure: Failure) -> Failure {
    Failure {
        error: failure.error.as_unchanged(),
        ..failure
    }
}

/// [`ack`] once the copies are refreshed, as `refreshes` says.
fn acknowledge(ctx: &mut Context, refreshes: &[Refresh]) -> CommandResult {
    let copies = Copies::read(&ctx.cwd()?)?;
    let acknowledged = acknowledged(ctx)?;
    skill::check(refreshes, &copies, None, Ack::Running)?;
    let copy = skill::ensure_for_harness(&copies, None, false, Ack::Running)?;
    let refreshed = refreshes.iter().find_map(|refresh| match refresh {
        Refresh::Refreshed(path) => Some(path),
        Refresh::Nothing | Refresh::Failed { .. } => None,
    });
    if let Some(path) = refreshed
        && !acknowledged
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

/// Refuses the write `command` while the skill isn't in order: the copies,
/// then the session's harness, then the acknowledgement (ADR 0006). The
/// folders were refreshed first, as `refreshes` says.
pub fn ensure_in_order(ctx: &mut Context, command: &Command, refreshes: &[Refresh]) -> Result<()> {
    let cwd = ctx.cwd()?;
    skill::ensure_no_leftovers(&cwd)?;
    let copies = Copies::read(&cwd)?;
    let ack = if acknowledged(ctx)? {
        Ack::Given
    } else {
        Ack::Due
    };
    let (harness, recorded) = match harness_of(ctx, command) {
        Some((harness, recorded)) => (Some(harness), recorded),
        None => (None, false),
    };
    skill::check(refreshes, &copies, harness.as_deref(), ack)?;
    let copy = skill::ensure_for_harness(&copies, harness.as_deref(), recorded, ack)?;
    ensure_acknowledged(ctx, &copy)
}

/// The harness of the session a write acts in, and whether it's the one the
/// session's record names: `session start` and `session resume` move the
/// session to the one `--harness` names, so that one counts
/// (harness-agent-skills FR-022). `None` when the write acts in no session,
/// or in one that isn't found, which the command itself refuses.
fn harness_of(ctx: &mut Context, command: &Command) -> Option<(String, bool)> {
    let name = match command {
        Command::Session(
            SessionCommand::Start { harness, .. }
            | SessionCommand::Resume {
                harness: Some(harness),
                ..
            },
        ) => return Some((harness.clone(), false)),
        Command::Session(SessionCommand::Resume { name, .. }) => name.clone(),
        _ => ctx.session_flag.clone()?,
    };
    let database = store::data_dir().ok()?.join(store::DATABASE_FILE);
    if !database.exists() {
        return None;
    }
    let locator = ctx.locator().ok()?;
    let found = ctx.store().ok()?.read(|tx| {
        let workspace = workspace::find(tx, &locator)?;
        session::find(tx, &workspace, &name)
    });
    Some((found.ok()?.harness, true))
}

/// Refuses a write with `SKILL_ACK_REQUIRED` until this CLI's version and
/// skill content hash are acknowledged (FR-007). `copy` is the current copy
/// the agent should read. Acknowledgements are only ever added, so reading
/// it before the command's own transaction can't let a write through wrongly.
fn ensure_acknowledged(ctx: &mut Context, copy: &Path) -> Result<()> {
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
