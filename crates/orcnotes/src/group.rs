//! The parts of a shared workspace, read as one (sync-service FR-053,
//! FR-056, [ADR 0031](../../../docs/adr/0031-shared-workspaces-from-parts.md)).
//!
//! The CLI and the app join a **Group**'s parts through this one interface:
//! [`Groups::read`] works the groups out from what this machine holds,
//! [`Groups::of`] gives the one a workspace is in, and each [`Part`] says
//! whose it is and how old, and runs a read in the database that holds it.
//! Nothing here writes, and it all works offline.
//!
//! **Which entry or session is meant:** short IDs are each machine's own,
//! so `e1` may be in two parts. An item is its machine and its short ID,
//! and is written as its machine-qualified reference, [`Part::reference`],
//! which opens it on every machine. [`Part::mark`] gives a listed item its
//! `machine`, `read_only`, and `reference` the same way everywhere.

use crate::holders::{Copy, Holder, Holdings, Machine};
use orcnotes_core::read_only::{self, Opened};
use orcnotes_core::reference::{Reference, Target};
use orcnotes_core::renamed::advised_span;
use orcnotes_core::sync::group::{self, Mark, Membership};
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Error, ErrorCode, Result};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// One machine's part of a shared workspace, as this machine holds it.
#[derive(Debug, Clone)]
pub struct Part {
    /// Where it's read from: this machine's database, or its machine's
    /// read-only copy, which says how old it is ([`Copy::as_of`]).
    pub holder: Holder,
    /// Its machine; `None` only for this machine's own before it ever
    /// connected.
    pub machine: Option<Machine>,
    /// The part's workspace, by the name it has on its machine.
    pub workspace: Workspace,
    pub gid: String,
    data: PathBuf,
}

impl Part {
    /// Whether it's this machine's own, the only one written here.
    pub fn is_here(&self) -> bool {
        self.holder == Holder::Here
    }

    /// The copy it's read from, for another machine's part.
    pub fn copy(&self) -> Option<&Copy> {
        self.holder.copy()
    }

    /// Runs `f` in the database that holds the part, in one read, with its
    /// workspace there.
    pub fn read<T>(&self, f: impl FnOnce(&Connection, &Workspace) -> Result<T>) -> Result<T> {
        let mut store = match &self.holder {
            Holder::Copy(copy) => copy.open()?,
            Holder::Here => match read_only::open(&self.data)? {
                Opened::Ready(store) => store,
                Opened::Unavailable(_) => {
                    return Err(Error::new(
                        ErrorCode::DatabaseBusy,
                        "this machine's database can't be read now; try again",
                    ));
                }
            },
        };
        store.read(|tx| f(tx, &self.workspace))
    }

    /// The reference of `target` in this part, naming its machine, so it
    /// opens this part's on every machine.
    pub fn reference(&self, target: Target) -> String {
        Reference::new(&self.workspace.name, target)
            .on(self.machine.as_ref().map(|machine| machine.name.as_str()))
            .to_string()
    }

    /// Gives `item`, an entry's, a session's, or another listed item's JSON
    /// from this part, its `machine`, whether it's `read_only` here, and its
    /// `reference`; and names the machine of each owner that records none.
    pub fn mark(&self, item: &mut Value, target: Target) {
        if let Some(machine) = &self.machine {
            crate::holders::fill_owners(item, machine);
        }
        if let Some(object) = item.as_object_mut() {
            object.insert("machine".to_owned(), json!(self.machine));
            object.insert("read_only".to_owned(), json!(!self.is_here()));
            object.insert("reference".to_owned(), json!(self.reference(target)));
        }
    }

    /// The part's machine's name, or "this machine" before it ever
    /// connected.
    pub fn machine_name(&self) -> &str {
        self.machine
            .as_ref()
            .map_or("this machine", |machine| machine.name.as_str())
    }

    /// The part's machine as the core's rows name one.
    pub fn machine_ref(&self) -> Option<orcnotes_core::machine::MachineRef> {
        self.machine
            .as_ref()
            .map(|machine| orcnotes_core::machine::MachineRef {
                id: machine.id.clone(),
                name: machine.name.clone(),
            })
    }

    /// The part for text: "mac's 'repo'".
    pub fn named(&self) -> String {
        format!("{}'s '{}'", self.machine_name(), self.workspace.name)
    }

    /// The part itself as JSON: its machine, its workspace's name there,
    /// whether it's read-only here, and, for another machine's, how old it
    /// is and why it stopped, when it did.
    pub fn data(&self) -> Value {
        json!({
            "machine": self.machine,
            "workspace": self.workspace.name,
            "read_only": !self.is_here(),
            "as_of": self.copy().and_then(|copy| copy.as_of.clone()),
            "stopped": self.copy().and_then(|copy| copy.stopped.clone()),
        })
    }
}

/// The parts that make up one shared workspace, as this machine holds them.
#[derive(Debug, Clone)]
pub struct Group {
    /// This machine's own first, when it has one, then by machine name.
    pub parts: Vec<Part>,
    /// How many more parts are linked but aren't read here: they haven't
    /// arrived, or are in a copy of `unread`.
    pub not_here_yet: usize,
    /// The machines whose copy can't be read now, when some part isn't
    /// here, since it may be one of theirs.
    unread: Vec<Machine>,
    /// What brings those copies back.
    resuming: &'static str,
    /// The marks each part keeps on duplicates, with the machine that made
    /// them ([`Group::merges`]).
    pub(crate) marks: Vec<(Option<Machine>, Mark)>,
}

impl Group {
    /// This machine's own part, when it has one.
    pub fn own(&self) -> Option<&Part> {
        self.parts.iter().find(|part| part.is_here())
    }

    /// The other machines' parts.
    pub fn others(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(|part| !part.is_here())
    }

    /// Why some parts may be missing, for a notice: the copies that can't be
    /// read now, or `None` when they're only not here yet.
    pub fn unread_line(&self) -> Option<String> {
        if self.unread.is_empty() {
            return None;
        }
        Some(format!(
            "{} can't be read now, so what's linked from there is left out; {}",
            copies_of(&self.unread),
            self.resuming
        ))
    }

    /// What it's linked with from here, for text: "mac's 'repo' and
    /// omarchy's 'repo'".
    pub fn with(&self) -> String {
        let mut names: Vec<String> = self.others().map(Part::named).collect();
        match self.not_here_yet {
            0 => {}
            _ if !self.unread.is_empty() => names.push(format!(
                "one in {}, which can't be read now",
                copies_of(&self.unread)
            )),
            1 => names.push("a workspace that hasn't arrived here yet".to_owned()),
            n => names.push(format!("{n} workspaces that haven't arrived here yet")),
        }
        and(&names)
    }

    /// The group's parts and how old each other machine's is, for text.
    pub fn text(&self) -> String {
        let mut lines = vec!["One project, from these machines:".to_owned()];
        lines.extend(self.parts.iter().map(|part| match part.copy() {
            None => format!("  {}, written here", part.named()),
            Some(copy) => {
                let as_of = copy.as_of.as_deref().unwrap_or("not updated yet");
                let stopped = copy.stopped.as_ref().map_or(String::new(), |stopped| {
                    format!("; {}", stopped.line(&copy.machine.name))
                });
                format!("  {}, read-only here, as of {as_of}{stopped}", part.named())
            }
        }));
        if let Some(unread) = self.unread_line() {
            lines.push(format!("  {} more not shown: {unread}", self.not_here_yet));
        } else if self.not_here_yet > 0 {
            lines.push(format!(
                "  {} more that {} arrived here yet",
                self.not_here_yet,
                if self.not_here_yet == 1 {
                    "hasn't"
                } else {
                    "haven't"
                }
            ));
        }
        lines.join("\n")
    }

    /// The group as JSON: its parts, and how many haven't arrived.
    pub fn data(&self) -> Value {
        json!({
            "parts": self.parts.iter().map(Part::data).collect::<Vec<_>>(),
            "not_here_yet": self.not_here_yet,
        })
    }
}

/// Every group this machine holds a part of, or a copy of one.
#[derive(Debug, Clone, Default)]
pub struct Groups {
    groups: Vec<Group>,
    /// Every workspace held here that's linked to no other.
    alone: Vec<Part>,
    memberships: BTreeMap<String, Membership>,
    /// The machines whose copy can't be read now, so whose links aren't
    /// known: one being rebuilt, or one that fails to open. A machine the
    /// service no longer lists doesn't count, since its copy never comes
    /// back.
    unread: Vec<Machine>,
}

impl Groups {
    /// Works the groups out from this machine's database and the copies in
    /// `held`. A copy that can't be read now is left out, as from any list.
    pub fn read(held: &Holdings) -> Result<Groups> {
        let mut parts: BTreeMap<String, Part> = BTreeMap::new();
        let mut memberships: BTreeMap<String, Membership> = BTreeMap::new();
        let mut take = |holder: Holder, found: Vec<(String, Workspace, Membership)>| {
            for (gid, workspace, membership) in found {
                // A machine removed and added again leaves an older copy of
                // the same part: the newest one counts.
                if parts
                    .get(&gid)
                    .is_some_and(|other| newer(&other.holder, &holder))
                {
                    continue;
                }
                parts.insert(
                    gid.clone(),
                    Part {
                        machine: held.machine_of(&holder),
                        holder: holder.clone(),
                        workspace,
                        gid: gid.clone(),
                        data: held.data().to_owned(),
                    },
                );
                memberships.insert(gid, membership);
            }
        };
        if let Opened::Ready(mut store) = read_only::open(held.data())? {
            take(Holder::Here, store.read(|tx| held_parts(tx, true))?);
        }
        let mut unread = held.rebuilding.clone();
        for copy in &held.copies {
            // One bad copy leaves out its own part, never every group.
            let Ok(found) = copy
                .open()
                .and_then(|mut store| store.read(|tx| held_parts(tx, false)))
            else {
                unread.push(copy.machine.clone());
                continue;
            };
            take(Holder::Copy(copy.clone()), found);
        }
        // A workspace this machine recorded as deleted is linked to nothing,
        // though the record that it was unlinked went with it. One that's
        // held here again counts.
        let deleted = orcnotes_core::deletion::record(held.data()).unwrap_or_default();
        let gone: BTreeSet<String> = deleted
            .into_iter()
            .filter_map(|one| one.gid)
            .filter(|gid| !parts.contains_key(gid))
            .collect();
        for membership in memberships.values_mut() {
            membership.ties.retain(|tie| !gone.contains(&tie.workspace));
        }
        unread.retain(|machine| held.listed(&machine.id));
        let mut groups = Vec::new();
        let mut alone = Vec::new();
        while let Some(gid) = parts.keys().next().cloned() {
            let members = group::members(&gid, &memberships);
            let mut joined: Vec<Part> =
                members.iter().filter_map(|gid| parts.remove(gid)).collect();
            if members.len() < 2 {
                alone.append(&mut joined);
                continue;
            }
            joined.sort_by_key(|part| {
                let name = part.machine.as_ref().map(|m| m.name.to_lowercase());
                (!part.is_here(), name, part.gid.clone())
            });
            let marks = joined
                .iter()
                .filter_map(|part| Some((part, memberships.get(&part.gid)?)))
                .flat_map(|(part, membership)| {
                    membership
                        .merged
                        .iter()
                        .filter(|mark| mark.undone.is_none())
                        .map(|mark| (part.machine.clone(), mark.clone()))
                })
                .collect();
            let not_here_yet = members.len() - joined.len();
            groups.push(Group {
                not_here_yet,
                unread: if not_here_yet > 0 {
                    unread.clone()
                } else {
                    Vec::new()
                },
                resuming: crate::holders::resuming(held.resumable),
                marks,
                parts: joined,
            });
        }
        Ok(Groups {
            groups,
            alone,
            memberships,
            unread,
        })
    }

    /// Every group, in no set order.
    pub fn all(&self) -> &[Group] {
        &self.groups
    }

    /// Every workspace held here, linked or not, each with the group it's
    /// in.
    pub fn parts(&self) -> impl Iterator<Item = (&Part, Option<&Group>)> {
        self.groups
            .iter()
            .flat_map(|group| group.parts.iter().map(move |part| (part, Some(group))))
            .chain(self.alone.iter().map(|part| (part, None)))
    }

    /// What each workspace held here says it's linked to, by global ID.
    pub fn memberships(&self) -> &BTreeMap<String, Membership> {
        &self.memberships
    }

    /// The group that the workspace named `name`, held by `holder`, is in,
    /// or `None` for one that isn't linked.
    pub fn of(&self, holder: &Holder, name: &str) -> Option<&Group> {
        let same = |part: &Part| match (&part.holder, holder) {
            (Holder::Here, Holder::Here) => part.workspace.name == name,
            (Holder::Copy(a), Holder::Copy(b)) => a.dir == b.dir && part.workspace.name == name,
            _ => false,
        };
        self.groups
            .iter()
            .find(|group| group.parts.iter().any(same))
    }
}

/// Refuses to `action`, such as "rename", this machine's workspace `name`
/// while it's linked, with `WORKSPACE_LINKED` and the command that unlinks
/// it (sync-service FR-064).
pub fn refuse_linked(held: &Holdings, name: &str, action: &str) -> Result<()> {
    let groups = Groups::read(held)?;
    let Some(group) = groups.of(&Holder::Here, name) else {
        return Ok(());
    };
    let with = group.with();
    Err(Error::new(
        ErrorCode::WorkspaceLinked,
        format!(
            "the workspace '{name}' is linked with {with}, so nothing was changed; unlink it first with {} in its checkout, then {action} it",
            advised_span("orcnotes workspace unlink --reason '<why>'", &[])
        ),
    )
    .with_details(json!({"workspace": name, "linked": group.data()})))
}

/// Refuses to delete this machine's workspace `name`, which no part read
/// here links, while another machine's copy can't be read: that machine may
/// have linked it, and only its own part says so. A workspace that was never
/// shared with a sync service can't be linked, so it isn't refused.
pub fn refuse_unread(held: &Holdings, name: &str) -> Result<()> {
    let groups = Groups::read(held)?;
    let own = groups
        .alone
        .iter()
        .find(|part| part.is_here() && part.workspace.name == name);
    let Some(own) = own.filter(|_| !groups.unread.is_empty()) else {
        return Ok(());
    };
    if !own.read(|tx, _| orcnotes_core::sync::delete::shared(tx, &own.gid))? {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::DatabaseBusy,
        format!(
            "{} can't be read now, so Orc Notes can't tell whether the workspace '{name}' is linked from there, and it wasn't deleted; {}",
            copies_of(&groups.unread),
            crate::holders::resuming(held.resumable)
        ),
    )
    .with_details(json!({"workspace": name, "machines": groups.unread})))
}

/// Whether `a` is a newer holder of one part than `b`: this machine's own
/// database, then a copy of a machine the service lists, then the copy
/// brought up to date last.
fn newer(a: &Holder, b: &Holder) -> bool {
    let rank = |holder: &Holder| match holder {
        Holder::Here => (2, None),
        Holder::Copy(copy) => (i32::from(copy.listed), copy.as_of.clone()),
    };
    rank(a) >= rank(b)
}

/// Every workspace in the database `tx` reads that has a global ID, with its
/// membership; of this machine's `own` database, only those it made.
fn held_parts(tx: &Connection, own: bool) -> Result<Vec<(String, Workspace, Membership)>> {
    let mut found = Vec::new();
    for workspace in workspace::list(tx)? {
        let received: bool = tx.query_row(
            "SELECT received_at IS NOT NULL FROM workspaces WHERE id = ?1",
            [workspace.id],
            |row| row.get(0),
        )?;
        if own && received {
            continue;
        }
        let Some(gid) = workspace::gid(tx, &workspace)? else {
            continue;
        };
        let membership = group::read(tx, &gid)?;
        found.push((gid, workspace, membership));
    }
    Ok(found)
}

/// The copies here of `machines`, in a sentence: "mac's and pc's copies here".
fn copies_of(machines: &[Machine]) -> String {
    let names: Vec<String> = machines
        .iter()
        .map(|machine| format!("{}'s", machine.name))
        .collect();
    let copies = if names.len() == 1 { "copy" } else { "copies" };
    format!("{} {copies} here", and(&names))
}

/// `names` in a sentence: "a", "a and b", "a, b and c".
pub(crate) fn and(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
