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
use orcnotes_core::sync::group::{self, Membership};
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Error, ErrorCode, Result};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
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
    /// How many more parts are linked but haven't arrived here.
    pub not_here_yet: usize,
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
}

/// Every group this machine holds a part of, or a copy of one.
#[derive(Debug, Clone, Default)]
pub struct Groups {
    groups: Vec<Group>,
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
        for copy in &held.copies {
            let Ok(mut store) = copy.open() else {
                continue;
            };
            take(
                Holder::Copy(copy.clone()),
                store.read(|tx| held_parts(tx, false))?,
            );
        }
        let mut groups = Vec::new();
        while let Some(gid) = parts.keys().next().cloned() {
            let members = group::members(&gid, &memberships);
            let mut joined: Vec<Part> =
                members.iter().filter_map(|gid| parts.remove(gid)).collect();
            if members.len() < 2 {
                continue;
            }
            joined.sort_by_key(|part| {
                let name = part.machine.as_ref().map(|m| m.name.to_lowercase());
                (!part.is_here(), name, part.gid.clone())
            });
            groups.push(Group {
                not_here_yet: members.len() - joined.len(),
                parts: joined,
            });
        }
        Ok(Groups { groups })
    }

    /// Every group, in no set order.
    pub fn all(&self) -> &[Group] {
        &self.groups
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
