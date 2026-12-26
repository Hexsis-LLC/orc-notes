//! `orcnotes workspace link` and `unlink`: joining this checkout's workspace
//! to another machine's, so every machine shows them as one project
//! (sync-service FR-064, [ADR 0031](../../../docs/adr/0031-shared-workspaces-from-parts.md)).
//!
//! A link changes only what this machine's own part says it's linked to
//! ([`orcnotes_core::sync::group`]): nothing moves between databases, and
//! each machine goes on writing its own part. The write records a
//! `workspace.group`, sent as every write is, so linking on one machine is
//! enough for all.

use crate::context::Context;
use crate::group::{Group, Groups, Part, and};
use crate::holders::{Holder, Holdings};
use orcnotes_core::detect::Locator;
use orcnotes_core::sync::group::{self, Why};
use orcnotes_core::types::{Reason, UserSaid};
use orcnotes_core::workspace::{self, InitSource, Workspace};
use orcnotes_core::{Error, ErrorCode, Result, semver};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

/// The first release that reads a link: an older one stops taking other
/// machines' changes at it until it's updated.
const RELEASE: &str = "0.8.0";

/// What a link did.
pub struct Linked {
    pub workspace: Workspace,
    pub group: Option<Group>,
    /// Whether it made this checkout's workspace, there being none.
    pub created: bool,
    /// Whether the two were already linked, so nothing changed.
    pub already: bool,
    pub notices: Vec<String>,
}

impl Linked {
    pub fn data(&self) -> Value {
        json!({
            "workspace": crate::output::to_value(&self.workspace),
            "linked": self.group.as_ref().map(Group::data),
            "created": self.created,
            "already_linked": self.already,
        })
    }

    pub fn text(&self) -> String {
        let name = &self.workspace.name;
        let with = self.group.as_ref().map(Group::with).unwrap_or_default();
        if self.already {
            return format!("'{name}' is already linked with {with}; nothing changed.");
        }
        let made = if self.created {
            format!(
                "Made the workspace '{name}' for this checkout, with the baseline's workflows, and linked it"
            )
        } else {
            format!("Linked '{name}'")
        };
        format!(
            "{made} with {with}: they show as one project from now on, on every machine once it syncs. Each machine writes only its own entries and sessions; another machine's are read-only here and named with their machine."
        )
    }
}

/// Links this checkout's workspace to the workspace `name` another machine
/// holds, on `machine` when it's given, making this checkout's first when
/// it has none.
pub fn link(
    ctx: &mut Context,
    name: &str,
    machine: Option<&str>,
    reason: &str,
    user_said: Option<&str>,
) -> Result<Linked> {
    let reason = Reason::new(reason, "reason")?;
    let user_said = user_said.map(UserSaid::new).transpose()?;
    let locator = ctx.locator()?;
    let held = Holdings::read(&ctx.store()?.data_dir())?;
    let groups = Groups::read(&held)?;
    let (target, target_group) = target(&held, &groups, name, machine)?;
    let own = ctx.read_db(|tx| own(tx, &locator))?;
    if let Some(own) = &own
        && let Some(group) = groups.of(&Holder::Here, &own.name)
        && group.parts.iter().any(|part| part.gid == target.gid)
    {
        return Ok(Linked {
            workspace: own.clone(),
            group: Some(group.clone()),
            created: false,
            already: true,
            notices: Vec::new(),
        });
    }
    refuse_second_part(&groups, own.as_ref(), target, target_group)?;
    let others: Vec<&Part> = match target_group {
        Some(group) => group.others().collect(),
        None => vec![target],
    };
    // The checkout's remote as it is now, whatever its workspace recorded.
    let checkout = match &locator {
        Locator::Repository(root) | Locator::RepositoryNamed { root, .. } => {
            orcnotes_core::detect::git_remote(root)
        }
        Locator::Named(_) => None,
    };
    let recorded = |tx: &Connection, workspace: &Workspace| -> Result<Option<String>> {
        Ok(tx.query_row(
            "SELECT remote_url FROM workspaces WHERE id = ?1",
            [workspace.id],
            |row| row.get(0),
        )?)
    };
    let (here, work_here) = match &own {
        Some(own) => ctx.read_db(|tx| Ok((recorded(tx, own)?, holds_work(tx, own)?)))?,
        None => (None, false),
    };
    let here = checkout.clone().or(here);
    if user_said.is_none() {
        let theirs = target.read(recorded)?;
        let differs = match (&here, &theirs) {
            (Some(here), Some(theirs)) if here != theirs => Some(format!(
                "this checkout's Git remote is {here}, and {}'s is {theirs}",
                target.named()
            )),
            _ => None,
        };
        let mut both = false;
        if work_here {
            for part in &others {
                both |= part.read(holds_work)?;
            }
        }
        let both = both.then(|| {
            format!(
                "both '{}' here and {} hold work, which would show as one project",
                own.as_ref().map_or(name, |own| own.name.as_str()),
                target.named()
            )
        });
        let why: Vec<String> = differs.into_iter().chain(both).collect();
        if !why.is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{}, so linking them needs the user's words that asked for it: `orcnotes workspace link {name} --machine {} --reason '<why>' --user-said '<their words>'`; nothing was changed",
                    and(&why),
                    quoted(target.machine_name()),
                ),
            )
            .with_details(json!({
                "workspace": name,
                "machine": target.machine,
                "remote": here,
                "their_remote": theirs,
            })));
        }
    }
    let created = own.is_none();
    // The new workspace takes the other's name where it's free here.
    let new_name = if created && ctx.read_db(|tx| name_free(tx, &target.workspace.name))? {
        Some(target.workspace.name.clone())
    } else {
        None
    };
    if created {
        // Its creation is recorded as `init`'s is.
        let mut command = crate::cli::Command::Init(crate::cli::InitArgs {
            empty: false,
            from: None,
            name: new_name.clone(),
        });
        let prepared = crate::operations::prepare(&mut command)?;
        ctx.record_as(command, prepared);
    }
    let to: Vec<(String, String)> = others
        .iter()
        .map(|part| (part.gid.clone(), part.workspace.name.clone()))
        .collect();
    let workspace = ctx.store_write(|tx| {
        let workspace = match own {
            Some(own) => own,
            None => workspace::init(tx, &locator, new_name.as_deref(), &InitSource::Baseline)
                .map_err(name_taken)?,
        };
        if let Some(remote) = &checkout {
            tx.execute(
                "UPDATE workspaces SET remote_url = ?2 WHERE id = ?1 AND remote_url IS NULL",
                rusqlite::params![workspace.id, remote],
            )?;
        }
        let gid = gid(tx, &workspace)?;
        let mut membership = group::read(tx, &gid)?;
        membership.link(
            &to,
            Why {
                reason: reason.as_str(),
                user_said: user_said.as_ref().map(UserSaid::as_str),
                written_at: &orcnotes_core::clock::now(),
            },
        );
        group::write(tx, &gid, &membership)?;
        Ok(workspace)
    })?;
    let group = Groups::read(&held)?
        .of(&Holder::Here, &workspace.name)
        .cloned();
    Ok(Linked {
        workspace,
        notices: older(ctx, group.as_ref())?.into_iter().collect(),
        group,
        created,
        already: false,
    })
}

/// Takes this checkout's workspace out of the group it's in, which keeps
/// what it holds: the workspace, and the group it left.
pub fn unlink(ctx: &mut Context, reason: &str) -> Result<(Workspace, Group)> {
    let reason = Reason::new(reason, "reason")?;
    let locator = ctx.locator()?;
    let held = Holdings::read(&ctx.store()?.data_dir())?;
    let groups = Groups::read(&held)?;
    let own = ctx.read_db(|tx| workspace::find(tx, &locator))?;
    let Some(group) = groups.of(&Holder::Here, &own.name) else {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the workspace '{}' isn't linked to another machine's, so there's nothing to unlink",
                own.name
            ),
        ));
    };
    let others: Vec<(String, String)> = group
        .others()
        .map(|part| (part.gid.clone(), part.workspace.name.clone()))
        .collect();
    ctx.store_write(|tx| {
        let gid = gid(tx, &own)?;
        let mut membership = group::read(tx, &gid)?;
        membership.unlink(
            &gid,
            &others,
            groups.memberships(),
            Why {
                reason: reason.as_str(),
                user_said: None,
                written_at: &orcnotes_core::clock::now(),
            },
        );
        group::write(tx, &gid, &membership)
    })?;
    Ok((own, group.clone()))
}

/// Refuses a link that would give one machine two parts of a project, which
/// has one for each (ADR 0031): a second clone's, or two workspaces of
/// another machine.
fn refuse_second_part(
    groups: &Groups,
    own: Option<&Workspace>,
    target: &Part,
    target_group: Option<&Group>,
) -> Result<()> {
    let of = |part: &Part, group: Option<&Group>| match group {
        Some(group) => group.parts.clone(),
        None => vec![part.clone()],
    };
    let joining = of(target, target_group);
    let Some(own) = own else {
        return match joining.iter().find(|part| part.is_here()) {
            Some(part) => Err(second_clone(part, "a second workspace can't join it")),
            None => Ok(()),
        };
    };
    let ours = groups
        .parts()
        .find(|(part, _)| part.is_here() && part.workspace.name == own.name)
        .map(|(part, group)| of(part, group))
        .unwrap_or_default();
    let same = |a: &Part, b: &Part| {
        a.gid != b.gid
            && (a.is_here() && b.is_here() || a.machine.is_some() && a.machine == b.machine)
    };
    for part in &ours {
        let Some(other) = joining.iter().find(|other| same(part, other)) else {
            continue;
        };
        if part.is_here() {
            return Err(second_clone(
                other,
                &format!("'{}' can't join it", own.name),
            ));
        }
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} is already in this project, which has one workspace on each machine, so {} can't join it; nothing was changed. If the project should hold that one instead, first run `orcnotes workspace unlink --reason '<why>'` in the checkout of the one that shouldn't",
                part.named(),
                other.named()
            ),
        )
        .with_details(json!({
            "workspace": other.workspace.name,
            "machine": other.machine,
            "part": part.workspace.name,
        })));
    }
    Ok(())
}

/// The refusal to link another workspace on this machine beside `part`, its
/// part of the project already.
fn second_clone(part: &Part, so: &str) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{}, and a project has one on each machine, so {so}; nothing was changed. {}",
            taking_part(part),
            WORK_THERE
        ),
    )
    .with_details(json!({
        "workspace": part.workspace.name,
        "machine": part.machine,
        "repo_root": part.workspace.repo_root,
    }))
}

/// What to do in a checkout whose project has a part on this machine.
pub(crate) const WORK_THERE: &str = "Work there, or in a Git worktree of it, which uses the same workspace; or, if the user wants this checkout's work kept apart, make it a workspace of its own with `orcnotes init`";

/// That `part` is this machine's part of its project, and where it is.
pub(crate) fn taking_part(part: &Part) -> String {
    let at = part
        .workspace
        .repo_root
        .as_deref()
        .map_or(String::new(), |root| format!(", for {root}"));
    format!(
        "this machine already takes part in that project with its workspace '{}'{at}",
        part.workspace.name
    )
}

/// The other machine's workspace that `name`, and `machine` when it's
/// given, means, with the group it's in.
fn target<'g>(
    held: &Holdings,
    groups: &'g Groups,
    name: &str,
    machine: Option<&str>,
) -> Result<(&'g Part, Option<&'g Group>)> {
    let on = match machine {
        // It names a machine this one doesn't know, as every read does.
        Some(machine) => Some(held.machine(machine)?),
        None => None,
    };
    if on == Some(Holder::Here) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "a workspace is linked to another machine's; name that machine with --machine",
        ));
    }
    let named: Vec<(&Part, Option<&Group>)> = groups
        .parts()
        .filter(|(part, _)| !part.is_here() && part.workspace.name == name)
        .filter(|(part, _)| on.as_ref().is_none_or(|on| part.holder == *on))
        .collect();
    let Some(first) = named.first() else {
        let on = machine.map_or(String::new(), |machine| format!(" on {machine}"));
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "this machine holds no other machine's workspace named '{name}'{on}; `orcnotes workspace list --all-machines` lists what it holds, and `orcnotes sync now` fetches what's new"
            ),
        ));
    };
    // Several that are already one project are any of them.
    let one = named.iter().all(|(part, _)| match first.1 {
        Some(group) => group.parts.iter().any(|other| other.gid == part.gid),
        None => part.gid == first.0.gid,
    });
    if !one {
        let machines: Vec<String> = named
            .iter()
            .map(|(part, _)| part.machine_name().to_owned())
            .collect();
        return Err(Error::new(
            ErrorCode::WorkspaceAmbiguous,
            format!(
                "{} each have a workspace named '{name}', and they aren't linked to each other; name the one to link to with --machine",
                and(&machines)
            ),
        )
        .with_details(json!({"workspace": name, "machines": machines})));
    }
    Ok(*first)
}

/// This checkout's workspace, or `None` for a repository that has none
/// here, which a link makes.
fn own(tx: &Connection, locator: &Locator) -> Result<Option<Workspace>> {
    match locator {
        Locator::Repository(root) => workspace::find_by_root(tx, root),
        _ => workspace::find(tx, locator).map(Some),
    }
}

fn gid(tx: &Connection, workspace: &Workspace) -> Result<String> {
    workspace::gid(tx, workspace)?
        .ok_or_else(|| Error::new(ErrorCode::Storage, "the workspace has no global ID"))
}

/// Whether anyone has written work in `workspace`: an entry, a fog item, a
/// log line, or a retro, which outlasts the lines it followed.
fn holds_work(tx: &Connection, workspace: &Workspace) -> Result<bool> {
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM entries WHERE workspace_id = ?1)
             OR EXISTS (SELECT 1 FROM fog_items WHERE workspace_id = ?1)
             OR EXISTS (SELECT 1 FROM log_lines l JOIN sessions s ON s.id = l.session_id
                         WHERE s.workspace_id = ?1)
             OR EXISTS (SELECT 1 FROM retros r JOIN sessions s ON s.id = r.session_id
                         WHERE s.workspace_id = ?1)",
        [workspace.id],
        |row| row.get(0),
    )?)
}

/// Whether a new workspace here can be named `name`.
fn name_free(tx: &Connection, name: &str) -> Result<bool> {
    let taken: Option<i64> = tx
        .query_row(
            "SELECT id FROM workspaces WHERE name = ?1 COLLATE NOCASE",
            [name],
            |row| row.get(0),
        )
        .optional()?;
    Ok(taken.is_none() && workspace::former_rename(tx, name)?.is_none())
}

/// `init`'s refusal of a taken name, which advises a flag `link` has not.
fn name_taken(error: Error) -> Error {
    if error.code != ErrorCode::WorkspaceNameTaken {
        return error;
    }
    Error::new(
        error.code,
        "this checkout's workspace can't take its usual name, which another workspace here has; make it with `orcnotes init --name <name>`, then link it",
    )
}

/// A notice naming the machines of `group` whose Orc Notes can't read a
/// link yet, as the service last listed them.
fn older(ctx: &mut Context, group: Option<&Group>) -> Result<Option<String>> {
    // A build of the release in development counts as the release.
    let needed = if semver::is_newer(RELEASE, orcnotes_core::VERSION) {
        orcnotes_core::VERSION
    } else {
        RELEASE
    };
    let files = orcnotes_core::sync::settings::Files::in_dir(&ctx.store()?.data_dir());
    let Some(connection) = files.connection()? else {
        return Ok(None);
    };
    let older: Vec<String> = connection
        .machines
        .iter()
        .filter(|machine| machine.id != connection.machine.id)
        .filter(|machine| {
            machine.version.as_deref().is_some_and(|version| {
                semver::Version::parse(version).is_some() && semver::is_newer(needed, version)
            })
        })
        .map(|machine| {
            let version = machine.version.as_deref().unwrap_or_default();
            format!("{} ({version})", machine.name)
        })
        .collect();
    if group.is_none() || older.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(
        "update Orc Notes on {} to {needed} or later: until then it shows no new changes from other machines, and loses nothing; its own work still reaches this one",
        and(&older)
    )))
}

/// `word` as a shell takes it.
pub(crate) fn quoted(word: &str) -> String {
    if word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}
