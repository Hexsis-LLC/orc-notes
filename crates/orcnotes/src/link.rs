//! `orcnotes workspace link`: joining this checkout to another machine's
//! workspace for the same repository (sync-service FR-039, ADR 0027).
//!
//! The workspace moves, by global ID, from that machine's read-only copy
//! into this machine's database, with every row and its history; other
//! machines' sessions keep their machine. The copy no longer holds it, and
//! its checkout here is this one. The link records a `workspace.link`
//! operation in the same write, sent as every write is.

use crate::context::Context;
use crate::copies;
use crate::group::{Groups, Part};
use crate::holders::{Copy, Holder, Holdings, Linked, Machine};
use crate::linking::quoted;
use orcnotes_core::sync::links::{self, Link};
use orcnotes_core::sync::operation::Ref;
use orcnotes_core::sync::settings;
use orcnotes_core::types::Reason;
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Error, ErrorCode, Result, Store};
use rusqlite::OptionalExtension;
use serde_json::json;
use std::path::{Path, PathBuf};

/// The `sync_state` key holding the last service `seq` applied to the
/// workspace with global ID `gid` in this machine's own database, which
/// starts at its copy's cursor when it's linked.
pub fn linked_cursor_key(gid: &str) -> String {
    format!("linked_cursor:{gid}")
}

/// What linking did.
pub struct Outcome {
    pub workspace: Workspace,
    pub linked: Option<Linked>,
    /// Whether this checkout was already linked to it, so nothing changed.
    pub already: bool,
}

impl Outcome {
    pub fn data(&self) -> serde_json::Value {
        json!({
            "workspace": crate::output::to_value(&self.workspace),
            "linked": self.linked,
            "already_linked": self.already,
        })
    }
}

/// The advice placeholder for a reason, which the agent fills.
const WHY: &str = "'<why>'";

/// Links the checkout `ctx` runs in to the workspace `name`, in the copy of
/// `machine` when it's given.
pub fn link(ctx: &mut Context, name: &str, machine: Option<&str>, reason: &str) -> Result<Outcome> {
    let reason = Reason::new(reason, "reason")?;
    let cwd = ctx.cwd()?;
    let Some(root) = orcnotes_core::detect::main_worktree_root(&cwd)? else {
        return Err(Error::new(
            ErrorCode::NotInWorkspace,
            format!(
                "this folder isn't inside a Git repository; run `orcnotes workspace link {name} --reason {WHY}` in the checkout to link"
            ),
        ));
    };
    let data = ctx.store()?.data_dir();
    let held = Holdings::read(&data)?;
    // Already linked, or a workspace received before copies (schema 6),
    // which links in place as it always did (AC-034).
    let here = ctx.read_db(|tx| {
        let by_root = workspace::find_by_root(tx, &root)?;
        let legacy: Option<Workspace> = match workspace::find_by_name(tx, name) {
            Ok(found) if found.repo_root.is_none() => {
                let received: Option<String> = tx.query_row(
                    "SELECT received_at FROM workspaces WHERE id = ?1",
                    [found.id],
                    |row| row.get(0),
                )?;
                received.map(|_| found)
            }
            // A former name of this checkout's workspace, or of one
            // received before copies, is refused with its new name, which
            // the advice links. One of another checkout's workspace here
            // stays reserved for it, a clash refused below (review round 2
            // of PR #209, M).
            Err(error) if error.code == ErrorCode::WorkspaceRenamed => {
                let elsewhere = match workspace::former_rename(tx, name)? {
                    Some(former) => {
                        let received: Option<String> = tx.query_row(
                            "SELECT received_at FROM workspaces WHERE id = ?1",
                            [former.workspace.id],
                            |row| row.get(0),
                        )?;
                        let legacy = former.workspace.repo_root.is_none() && received.is_some();
                        let own = by_root
                            .as_ref()
                            .is_some_and(|own| own.id == former.workspace.id);
                        !legacy && !own
                    }
                    None => false,
                };
                if !elsewhere {
                    return Err(error);
                }
                None
            }
            _ => None,
        };
        Ok((by_root, legacy))
    })?;
    if let (Some(own), _) = &here
        && let Some((linked_ws, linked)) = held.linked_here(name)?
        && linked_ws.id == own.id
        && machine.is_none_or(|machine| named(&linked.owning_machine, machine))
    {
        return Ok(Outcome {
            workspace: own.clone(),
            linked: Some(linked),
            already: true,
        });
    }
    // `workspace::link` refuses a checkout with its own workspace here.
    if let (_, Some(received)) = &here
        && machine.is_none()
    {
        // Recorded like any link, so the other machines count this one as
        // linking it (review of PR #209, L1).
        let this = orcnotes_core::sync::settings::Files::in_dir(&data).connection()?;
        // That link joins the workspace of the machine whose copy here
        // holds its global ID, so the versions are checked as for any link
        // (review round 2 of PR #264, L-e). One no copy holds has no other
        // machine here to check.
        if let Some(connection) = &this
            && let Some(gid) = ctx.read_db(|tx| workspace::gid(tx, received))?
            && let Some((copy, linking)) = copy_holding(&held, &gid)?
        {
            check_versions(
                connection,
                &copy,
                received,
                &linking,
                &format!("orcnotes workspace link {name} --reason {WHY}"),
            )?;
        }
        let linked = ctx.store_write(|tx| {
            let linked = workspace::link(tx, &root, name)?;
            if let (Some(this), Some(gid)) = (&this, workspace::gid(tx, &linked)?) {
                let now =
                    orcnotes_core::sync::scope::time().unwrap_or_else(orcnotes_core::clock::now);
                let op = orcnotes_core::sync::scope::op();
                orcnotes_core::sync::links::add(
                    tx,
                    linked.id,
                    &this.machine.id,
                    false,
                    Some(reason.as_str()),
                    &now,
                    op.as_deref(),
                )?;
                orcnotes_core::sync::links::record(
                    tx,
                    Ref {
                        gid,
                        was: linked.name.clone(),
                    },
                    reason.as_str(),
                )?;
            }
            Ok(linked)
        })?;
        return Ok(Outcome {
            workspace: linked,
            linked: None,
            already: false,
        });
    }
    let files = orcnotes_core::sync::settings::Files::in_dir(&data);
    let Some(connection) = files.connection()? else {
        return Err(Error::new(
            ErrorCode::SyncNotConnected,
            format!(
                "this machine isn't connected to a sync service, so it holds no other machine's workspace to link; connect it with `orcnotes sync connect <url> --token <token>`, fetch the other machines' work with `orcnotes sync now`, then run `orcnotes workspace link {name} --reason {WHY}` again"
            ),
        ));
    };
    let this = Machine {
        id: connection.machine.id.clone(),
        name: connection.machine.name.clone(),
    };
    let copy = choose(&held, name, machine)?;
    if let Some(stopped) = &copy.stopped {
        return Err(Error::new(
            ErrorCode::SyncCopyStopped,
            format!(
                "the copy of {} here stopped at the service's operation {}: {}; it may not hold the workspace's latest work, so it isn't linked; run `orcnotes sync now`, which starts the copy again where it can, then link again",
                copy.machine.name, stopped.seq, stopped.why
            ),
        )
        .with_details(json!({"machine": copy.machine.name, "stopped": stopped})));
    }
    let found = {
        let mut store = copy.open()?;
        store.read(|tx| {
            let found = workspace::find_by_name(tx, name)?;
            let (remote, gid): (Option<String>, Option<String>) = tx.query_row(
                "SELECT remote_url, gid FROM workspaces WHERE id = ?1",
                [found.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let linking = links::of(tx, found.id)?;
            Ok((found, remote, gid, linking))
        })?
    };
    let (theirs, stored_remote, their_gid, linking) = found;
    let advice = format!(
        "orcnotes workspace link {} --machine {} --reason {WHY}",
        theirs.name, copy.machine.name
    );
    let remote = orcnotes_core::detect::git_remote(&root);
    match (&stored_remote, &remote) {
        (Some(stored), Some(here)) if stored == here => {}
        (Some(stored), Some(here)) => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{}'s workspace '{}' is for the Git remote {stored}, but this checkout's is {here}; run `{advice}` in a checkout of {stored}",
                    copy.machine.name, theirs.name
                ),
            ));
        }
        (Some(stored), None) => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{}'s workspace '{}' is for the Git remote {stored}, but this checkout has no `origin`; run `{advice}` in a checkout of {stored}",
                    copy.machine.name, theirs.name
                ),
            ));
        }
        (None, _) => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{}'s workspace '{}' isn't for a Git repository, so no checkout links to it; read it with `--workspace {} --machine {}`",
                    copy.machine.name, theirs.name, theirs.name, copy.machine.name
                ),
            ));
        }
    }
    if let (Some(own), _) = &here {
        return Err(Error::new(
            ErrorCode::WorkspaceExists,
            format!(
                "the repository at {} already has the workspace '{}' on this machine, which stays separate from {}'s '{}'; merging the two is the owner's choice, so ask them, and once they say so, merge them with `orcnotes workspace merge {} --machine {}`, which takes the owner's words",
                root.display(),
                own.name,
                copy.machine.name,
                theirs.name,
                theirs.name,
                copy.machine.name
            ),
        )
        .with_details(json!({
            "workspace": own.name,
            "requested": theirs.name,
            "machine": copy.machine.name,
        })));
    }
    // Another checkout's workspace here with the same name: names are
    // unique on a machine (review of PR #209, M3).
    // A name a workspace here was renamed from stays reserved for it, so
    // the other machine's workspace takes another name instead (review
    // round 2 of PR #209, M).
    let clash = ctx.read_db(|tx| match workspace::find_by_name(tx, &theirs.name) {
        Ok(found) if workspace::gid(tx, &found)? != their_gid => Ok(Some((found, false))),
        Ok(_) => Ok(None),
        Err(error) if error.code == ErrorCode::WorkspaceNotFound => Ok(None),
        Err(error) if error.code == ErrorCode::WorkspaceRenamed => {
            match workspace::former_rename(tx, &theirs.name)? {
                Some(former) if workspace::gid(tx, &former.workspace)? != their_gid => {
                    Ok(Some((former.workspace, true)))
                }
                _ => Ok(None),
            }
        }
        Err(error) => Err(error),
    })?;
    if let Some((clash, former)) = clash {
        let held = if former {
            format!(
                "this machine's workspace '{}' was named '{}' before a rename, and a former name stays reserved for its workspace",
                clash.name, theirs.name
            )
        } else {
            format!(
                "this machine already has a workspace named '{}', and names are unique on a machine",
                clash.name
            )
        };
        return Err(Error::new(
            ErrorCode::WorkspaceExists,
            format!(
                "{held}, so {}'s '{}' can't be linked here under that name; if the user agrees, rename {}'s one on {}, in one of its sessions in its checkout, with `orcnotes --session <session> workspace rename <new-name> --reason {WHY}`, then run `orcnotes sync now` here and `orcnotes workspace link <new-name> --reason {WHY}`",
                copy.machine.name, theirs.name, copy.machine.name, copy.machine.name
            ),
        )
        .with_details(json!({
            "workspace": clash.name,
            "requested": theirs.name,
            "machine": copy.machine.name,
        })));
    }
    check_versions(&connection, &copy, &theirs, &linking, &advice)?;
    move_here(ctx, &held, &copy, &theirs, &root, &this, &reason)
}

/// Refuses the link while a machine that owns or links `theirs` may be on
/// a version of Orc Notes before the one linked workspaces need
/// (sync-service FR-050): its owning machine, whose copy holds it, and each
/// machine `linking` names.
///
/// Each is judged by the version the sync service last listed for it in
/// `sync.json`. A listed machine whose version this machine doesn't know,
/// or that isn't a version, is refused too, never taken for current: a
/// `sync.json` 0.6.0 wrote keeps no versions until `orcnotes sync now`
/// reads the list again (review round 1 of PR #264, H1). A machine the
/// service no longer lists isn't counted: it writes nothing more, so it
/// can't diverge, and no update of it could ever let the link go ahead.
fn check_versions(
    connection: &settings::Connection,
    copy: &Copy,
    theirs: &Workspace,
    linking: &[Link],
    advice: &str,
) -> Result<()> {
    let this_version = orcnotes_core::VERSION;
    let mut ids: Vec<String> = vec![copy.machine.id.clone()];
    for link in linking {
        if !ids.contains(&link.machine) {
            ids.push(link.machine.clone());
        }
    }
    ids.retain(|id| *id != connection.machine.id);
    // Each machine to update, with the version it last reported, and each
    // whose version this machine doesn't know.
    let mut older: Vec<(String, String)> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    for id in &ids {
        // A machine the service no longer lists isn't counted.
        let Some(machine) = connection.machines.iter().find(|machine| machine.id == *id) else {
            continue;
        };
        // An empty version says nothing, as none doesn't (review round 2 of
        // PR #264, L-c).
        let version = machine
            .version
            .as_deref()
            .map(str::trim)
            .filter(|version| !version.is_empty());
        match version {
            Some(version) if links::update_required(version, this_version) => {
                older.push((machine.name.clone(), version.to_owned()));
            }
            Some(_) => {}
            None => unknown.push(machine.name.clone()),
        }
    }
    if older.is_empty() && unknown.is_empty() {
        return Ok(());
    }
    let needed = links::needed(this_version);
    let ws = &theirs.name;
    // The requirement once, then what this machine knows of each machine
    // that falls short (review round 2 of PR #264, L-b).
    let mut facts: Vec<String> = older
        .iter()
        .map(|(name, version)| format!("{name} last reported {version}"))
        .collect();
    if !unknown.is_empty() {
        facts.push(format!(
            "this machine doesn't know which version {} last reported",
            and_list(&unknown)
        ));
    }
    let mut what_to_do = if older.is_empty() {
        format!(
            "run `orcnotes sync now` here, which reads each machine's version from the sync service, then `{advice}` again"
        )
    } else {
        let names: Vec<String> = older.iter().map(|(name, _)| name.clone()).collect();
        let on = if names.len() == 1 {
            names[0].clone()
        } else {
            format!("each of {}", and_list(&names))
        };
        format!(
            "update Orc Notes on {on} and run `orcnotes sync now` there, then run `orcnotes sync now` here and `{advice}` again"
        )
    };
    // The service may never have heard a version from it, which no `sync
    // now` here can learn (review round 2 of PR #264, L-a).
    if !unknown.is_empty() {
        let (still, has, it) = if unknown.len() == 1 {
            ("it's", "hasn't", "it")
        } else {
            ("they're", "haven't", "them")
        };
        what_to_do.push_str(&format!(
            "; if {still} still unknown after that, {} {has} reported a version; have {it} run `orcnotes sync now`",
            and_list(&unknown)
        ));
    }
    let machines: Vec<serde_json::Value> = older
        .iter()
        .map(|(name, version)| json!({"name": name, "version": version}))
        .chain(
            unknown
                .iter()
                .map(|name| json!({"name": name, "version": null})),
        )
        .collect();
    Err(Error::new(
        ErrorCode::MachineUpdateRequired,
        format!(
            "every machine that owns or links '{ws}' needs Orc Notes {needed} or later: {}, so this checkout isn't linked to '{ws}'; {what_to_do}",
            and_list(&facts)
        ),
    )
    .with_details(json!({
        "workspace": ws,
        "machine": copy.machine.name,
        "needed": needed,
        "machines": machines,
    })))
}

/// The copy here that holds the workspace with global ID `gid`, with the
/// machines that link it there.
fn copy_holding(held: &Holdings, gid: &str) -> Result<Option<(Copy, Vec<Link>)>> {
    for copy in &held.copies {
        let Ok(mut store) = copy.open() else {
            continue;
        };
        let linking = store.read(|tx| {
            let id: Option<i64> = tx
                .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
                    row.get(0)
                })
                .optional()?;
            id.map(|id| links::of(tx, id)).transpose()
        })?;
        if let Some(linking) = linking {
            return Ok(Some((copy.clone(), linking)));
        }
    }
    Ok(None)
}

/// `names` for text: "mac", "mac and pc", "mac, pc and box".
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Whether `machine`, as `--machine` gives it, names `known`.
fn named(known: &Machine, machine: &str) -> bool {
    known.name.eq_ignore_ascii_case(machine) || known.id == machine
}

/// The one copy that holds `name`, in the copy of `machine` when it's
/// given.
fn choose(held: &Holdings, name: &str, machine: Option<&str>) -> Result<Copy> {
    let holding = match machine {
        Some(machine) => match held.machine(machine)? {
            Holder::Here => {
                return Err(Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "{machine} is this machine, whose workspaces need no link; run Orc Notes in the workspace's own checkout"
                    ),
                ));
            }
            Holder::Copy(copy) => {
                let holds = held
                    .copies_holding(name)?
                    .into_iter()
                    .any(|holding| holding.machine.id == copy.machine.id);
                if holds { vec![copy] } else { Vec::new() }
            }
        },
        None => held.copies_holding(name)?,
    };
    match holding.as_slice() {
        [copy] => Ok(copy.clone()),
        [] => {
            let searched: Vec<&Copy> = match machine {
                Some(machine) => held
                    .copies
                    .iter()
                    .filter(|copy| named(&copy.machine, machine))
                    .collect(),
                None => held.copies.iter().collect(),
            };
            for copy in searched {
                if let Some(deleted) = crate::holders::deleted_in(copy, name) {
                    let details = deleted.details.clone();
                    let mut error = Error::new(
                        ErrorCode::WorkspaceDeleted,
                        format!(
                            "{}; there's nothing to link, so make a new workspace for this checkout with `orcnotes init` if the user wants one",
                            deleted
                                .message
                                .trim_end_matches(" Nothing on this machine needs doing.")
                                .trim_end_matches('.')
                        ),
                    );
                    if let Some(details) = details {
                        error = error.with_details(details);
                    }
                    return Err(error);
                }
            }
            Err(Error::new(
                ErrorCode::WorkspaceNotFound,
                format!(
                    "no other machine's copy here holds a workspace named '{name}'; list every machine's workspaces with `orcnotes workspace list --all-machines`, then link one by its name"
                ),
            )
            .with_details(json!({"workspace": name, "machine": machine})))
        }
        several => {
            let mut machines: Vec<String> = several
                .iter()
                .map(|copy| copy.machine.name.clone())
                .collect();
            machines.sort_by_key(|machine| machine.to_lowercase());
            let commands: Vec<String> = machines
                .iter()
                .map(|machine| {
                    format!("`orcnotes workspace link {name} --machine {machine} --reason {WHY}`")
                })
                .collect();
            Err(Error::new(
                ErrorCode::WorkspaceAmbiguous,
                format!(
                    "{} each have a workspace named '{name}'; name the machine whose workspace this checkout joins: {}",
                    machines.join(" and "),
                    commands.join(", or ")
                ),
            )
            .with_details(json!({"workspace": name, "machines": machines})))
        }
    }
}

/// Moves `theirs` from `copy` into this machine's database as the
/// workspace of the checkout at `root`, linked by `this`.
fn move_here(
    ctx: &mut Context,
    held: &Holdings,
    copy: &Copy,
    theirs: &Workspace,
    root: &Path,
    this: &Machine,
    reason: &Reason,
) -> Result<Outcome> {
    // One applier at a time per copy: nothing applies into it while the
    // workspace leaves it (sync-service FR-018).
    let _lock = copies::lock_copy(&copy.dir)?;
    let mut copy_store = Store::open(&copy.dir)?;
    // Operations the copy hasn't finished with would never reach this
    // machine's database once the workspace is here: parts of one whose
    // last part hasn't come, and ones it waits to pull again (review of PR
    // #209, M1).
    let pending: bool = copy_store.read(|tx| {
        Ok(tx
            .query_row(
                "SELECT 1 FROM sync_state WHERE key LIKE 'part:%' OR key = ?1 LIMIT 1",
                [copies::REPULL],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    })?;
    if pending {
        return Err(Error::new(
            ErrorCode::DatabaseBusy,
            format!(
                "the copy of {} here is still receiving operations, part of one sent in parts or ones it waits to pull again, which would be lost if '{}' moved here now; run `orcnotes sync now`, then link again",
                copy.machine.name, theirs.name
            ),
        )
        .with_details(json!({"machine": copy.machine.name, "workspace": theirs.name})));
    }
    let (snapshot, links, successors, switches, cursor, gid) = copy_store.read(|tx| {
        let snapshot = orcnotes_core::sync::snapshot::take(tx, theirs.id)?;
        let links = orcnotes_core::sync::links::of(tx, theirs.id)?;
        let successors = orcnotes_core::sync::identity::successors(tx)?;
        let cursor = copies::read_key(tx, copies::COPY_CURSOR)?.unwrap_or(0);
        let gid = workspace::gid(tx, theirs)?.ok_or_else(|| {
            Error::new(
                ErrorCode::Storage,
                format!(
                    "the workspace '{}' in the copy has no global ID",
                    theirs.name
                ),
            )
        })?;
        let switches = orcnotes_core::sync::switch::held(tx, &gid)?;
        Ok((snapshot, links, successors, switches, cursor, gid))
    })?;
    let owner = copy.machine.clone();
    let root_text = root.to_string_lossy().into_owned();
    // The service whose order the copy's cursor follows.
    let service = orcnotes_core::sync::settings::Files::in_dir(&ctx.store()?.data_dir())
        .connection()?
        .map(|connection| connection.service.id);
    let workspace = ctx.store_write(|tx| {
        let taken: Option<String> = tx
            .query_row(
                "SELECT repo_root FROM workspaces WHERE gid = ?1",
                [&gid],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        if let Some(taken) = taken {
            return Err(Error::new(
                ErrorCode::WorkspaceExists,
                format!(
                    "{}'s workspace '{}' is already linked to the checkout at {taken} on this machine; run Orc Notes there",
                    owner.name, theirs.name
                ),
            ));
        }
        orcnotes_core::sync::snapshot::apply(tx, &snapshot)?;
        let id: i64 = tx.query_row("SELECT id FROM workspaces WHERE gid = ?1", [&gid], |row| {
            row.get(0)
        })?;
        tx.execute(
            "UPDATE workspaces SET repo_root = ?2 WHERE id = ?1",
            rusqlite::params![id, root_text],
        )?;
        // A name a workspace here has, or was renamed from, stays its own:
        // a former name of theirs that clashes with one isn't moved in, so
        // the name keeps opening the workspace that had it here, as when
        // the link follows `WORKSPACE_EXISTS`'s advice to rename theirs
        // (round 3 of PR #209's review, M).
        tx.execute(
            "DELETE FROM workspace_renames
              WHERE workspace_id = ?1
                AND (from_name COLLATE NOCASE IN (SELECT name FROM workspaces WHERE id <> ?1)
                  OR from_name COLLATE NOCASE IN
                     (SELECT from_name FROM workspace_renames WHERE workspace_id <> ?1))",
            [id],
        )?;
        // A session the copy's machine ran before it connected names no
        // machine, since it ran on the machine that held it: here it's
        // that machine's, not this one's.
        let owner_row = orcnotes_core::machine::remember(
            tx,
            &orcnotes_core::sync::scope::Machine {
                gid: owner.id.clone(),
                name: owner.name.clone(),
                slot: 0,
            },
        )?;
        tx.execute(
            "UPDATE sessions SET machine_id = ?2 WHERE workspace_id = ?1 AND machine_id IS NULL",
            rusqlite::params![id, owner_row],
        )?;
        let now = orcnotes_core::sync::scope::time().unwrap_or_else(orcnotes_core::clock::now);
        orcnotes_core::sync::links::add(tx, id, &owner.id, true, None, &now, None)?;
        for link in &links {
            orcnotes_core::sync::links::add(
                tx,
                id,
                &link.machine,
                false,
                link.reason.as_deref(),
                &link.linked_at,
                None,
            )?;
        }
        // The copy's successors come with the workspace, so a write a
        // linking machine sends under an identity it connected afresh as
        // applies here as it did there (round 1 of #245's review, H1).
        for (former, successor) in &successors {
            orcnotes_core::sync::identity::record_successor(tx, former, successor)?;
        }
        // So do the switches the copy held it by, so a share of a later
        // switch is taken here as there (the extra round of #268's review).
        orcnotes_core::sync::switch::keep(tx, &gid, &switches)?;
        let op = orcnotes_core::sync::scope::op();
        orcnotes_core::sync::links::add(
            tx,
            id,
            &this.id,
            false,
            Some(reason.as_str()),
            &now,
            op.as_deref(),
        )?;
        orcnotes_core::sync::links::record(
            tx,
            Ref {
                gid: gid.clone(),
                was: theirs.name.clone(),
            },
            reason.as_str(),
        )?;
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![linked_cursor_key(&gid), cursor.to_string()],
        )?;
        if let Some(service) = &service {
            orcnotes_core::sync::snapshot::record_linked_floor(tx, &gid, service, cursor)?;
        }
        workspace::find_by_root(tx, root)?.ok_or_else(|| {
            Error::new(ErrorCode::Storage, "the linked workspace didn't arrive here")
        })
    })?;
    // The copy no longer holds it: from now on its operations apply here
    // (FR-040).
    copy_store.write_unscoped(|tx| orcnotes_core::sync::snapshot::remove_received(tx, &gid))?;
    let linked = {
        let conn = rusqlite::Connection::open(ctx.store()?.path())?;
        held.linked(&conn, &Holder::Here, workspace.id)?
    };
    Ok(Outcome {
        workspace,
        linked,
        already: false,
    })
}

/// This checkout's root, for the advice of an unlinked checkout.
pub fn checkout_root(cwd: &Path) -> Option<PathBuf> {
    orcnotes_core::detect::main_worktree_root(cwd)
        .ok()
        .flatten()
}

/// The refusal for a checkout with no workspace here whose Git remote
/// another machine's workspace is for (FR-039), or none.
pub fn not_linked(held: &Holdings, root: &Path) -> Option<Error> {
    let remote = orcnotes_core::detect::git_remote(root)?;
    let found = held.for_remote(&remote);
    let (copy, name) = found.first()?;
    if let Some(part) = part_here(held, &found) {
        return Some(
            Error::new(
                ErrorCode::WorkspaceNotLinked,
                format!(
                    "the repository at {} has no workspace here: {}, and a project has one on each machine. {}",
                    root.display(),
                    crate::linking::taking_part(&part),
                    crate::linking::WORK_THERE
                ),
            )
            .with_details(json!({
                "workspace": part.workspace.name,
                "machine": part.machine_name(),
                "repo_root": root.to_string_lossy(),
            })),
        );
    }
    Some(
        Error::new(
            ErrorCode::WorkspaceNotLinked,
            format!(
                "the repository at {} has no workspace here, but {}'s workspace '{name}' is for the same Git remote; join it with `orcnotes workspace link {name} --machine {} --reason {WHY}`, or make a separate workspace for this checkout with `orcnotes init`",
                root.display(),
                copy.machine.name,
                quoted(&copy.machine.name)
            ),
        )
        .with_details(json!({
            "workspace": name,
            "machine": copy.machine.name,
            "repo_root": root.to_string_lossy(),
        })),
    )
}

/// This machine's part of a project one of `found` is in, if it has one: a
/// second clone here can't join it too.
fn part_here(held: &Holdings, found: &[(Copy, String)]) -> Option<Part> {
    let groups = Groups::read(held).ok()?;
    found
        .iter()
        .find_map(|(copy, name)| groups.of(&Holder::Copy(copy.clone()), name)?.own().cloned())
}

/// The notice `init` gives in a checkout another machine's workspace is
/// for (FR-039), or none.
pub fn init_notice(held: &Holdings, root: &Path) -> Option<String> {
    let remote = orcnotes_core::detect::git_remote(root)?;
    let found = held.for_remote(&remote);
    let (copy, name) = found.first()?;
    if part_here(held, &found).is_some() {
        return None;
    }
    if !orcnotes_core::sync::SHARING {
        return Some(format!(
            "{}'s workspace '{name}' is for this repository too; to show the two as one project on every machine, link them with `orcnotes workspace link {name} --machine {} --reason {WHY}`",
            copy.machine.name,
            quoted(&copy.machine.name)
        ));
    }
    Some(format!(
        "{}'s workspace '{name}' is for this repository too, and stays separate from this one; to work in it instead, the owner can merge the two, and another checkout joins it with `orcnotes workspace link {name} --machine {} --reason {WHY}`",
        copy.machine.name, copy.machine.name
    ))
}
