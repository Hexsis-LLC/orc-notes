//! Where work is held on this machine, and the one resolver that finds a
//! workspace or a reference in it (sync-service FR-026, FR-027).
//!
//! A machine holds its own database, and, once connected, a read-only copy
//! of every other machine in `sync/machines/<machine>/` ([`crate::copies`]).
//! A workspace's **owning machine** is the machine whose copy holds it, or
//! this machine for a workspace in its own database. Every read here opens a
//! copy read-only: it never migrates or writes it, and never takes its
//! `apply.lock`.

use crate::copies::{self, Stopped};
use orcnotes_core::instruction_read::MachineInstructions;
use orcnotes_core::machine::MachineRef;
use orcnotes_core::read_only::{self, Opened, ReadOnlyStore};
use orcnotes_core::reference::{Reference, Target};
use orcnotes_core::sync::settings::{Connection, Files};
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Error, ErrorCode, Result, instruction_read};
use rusqlite::OptionalExtension;
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};

/// A machine, by its global ID and name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Machine {
    pub id: String,
    pub name: String,
}

/// Another machine's read-only copy on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Copy {
    pub machine: Machine,
    /// The folder that holds it.
    #[serde(skip)]
    pub dir: PathBuf,
    /// When the service received the last operation the copy applied, or
    /// `None` before it records one.
    pub as_of: Option<String>,
    /// Why the copy stopped, when it has.
    pub stopped: Option<Stopped>,
    /// Whether the sync service listed its machine when it last answered.
    /// A copy left from a machine removed and added again isn't listed.
    #[serde(skip)]
    pub listed: bool,
    /// Whether a rebuild of it can resume now: this machine is connected
    /// and not removed, so `sync now` runs (review of #132, L-b).
    #[serde(skip)]
    pub resumable: bool,
}

impl Copy {
    /// Opens the copy read-only.
    pub fn open(&self) -> Result<ReadOnlyStore> {
        use orcnotes_core::read_only::DatabaseState;
        let name = &self.machine.name;
        // A copy that began a rebuild after the holdings were read is not
        // read half-built (sync-service FR-026).
        if self.dir.join(copies::REBUILDING).exists() {
            return Err(being_rebuilt(name, self.resumable));
        }
        match read_only::open(&self.dir)? {
            Opened::Ready(store) => Ok(store),
            Opened::Unavailable(status) => Err(match status.state {
                // A copy a newer Orc Notes wrote, or one not there yet, is
                // never a missing workspace, which an agent might make anew
                // (review round 3 of #132, L1).
                DatabaseState::Newer => Error::new(
                    ErrorCode::DatabaseTooNew,
                    format!(
                        "{name}'s copy here was written by a newer Orc Notes than this one; update Orc Notes on this machine to read it"
                    ),
                ),
                DatabaseState::Older => Error::new(
                    ErrorCode::DatabaseBusy,
                    format!(
                        "{name}'s copy here is from an older Orc Notes and is brought up to date when this machine next applies {name}'s work; run `orcnotes sync now`, then try again"
                    ),
                ),
                _ => Error::new(
                    ErrorCode::DatabaseBusy,
                    format!(
                        "this machine holds no copy of {name}'s work yet; run `orcnotes sync now`, then try again"
                    ),
                ),
            }
            .with_details(json!({"machine": name}))),
        }
    }

    /// What a read from this copy says first, in text: where it came
    /// from, how current it is, and, for a stopped copy, issue #114's plain
    /// line.
    pub fn line(&self) -> String {
        let name = &self.machine.name;
        let as_of = self
            .as_of
            .as_deref()
            .map(|at| format!(", as of {at}"))
            .unwrap_or_else(|| ", not updated yet".to_owned());
        let stopped = self
            .stopped
            .as_ref()
            .map(|stopped| format!(" {}", stopped.line(name)))
            .unwrap_or_default();
        format!("From {name}'s read-only copy{as_of}. It changes only on {name}.{stopped}")
    }

    /// The envelope's `held_on` for a read from this copy.
    pub fn held_on(&self) -> serde_json::Value {
        json!({
            "machine": self.machine,
            "as_of": self.as_of,
            "stopped": self.stopped,
        })
    }
}

/// Who holds a workspace or instruction on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    /// This machine's own database.
    Here,
    /// Another machine's read-only copy.
    Copy(Copy),
}

impl Holder {
    /// The copy, for another machine's work.
    pub fn copy(&self) -> Option<&Copy> {
        match self {
            Holder::Here => None,
            Holder::Copy(copy) => Some(copy),
        }
    }
}

/// What this machine holds, read once from its data folder.
#[derive(Debug, Clone)]
pub struct Holdings {
    data: PathBuf,
    /// This machine, when it has a connection, live or paused.
    pub this: Option<Machine>,
    /// Every other machine's copy, by machine name.
    pub copies: Vec<Copy>,
    /// The machines whose copy is being rebuilt, left out of `copies`
    /// until it's whole (FR-026).
    pub rebuilding: Vec<Machine>,
    /// Whether a rebuild can resume now: this machine is connected and not
    /// removed, so `sync now` runs (review of #132, L-b).
    pub resumable: bool,
    /// Every machine the service last listed.
    pub known: Vec<Machine>,
}

impl Holdings {
    /// Reads what the data folder `data` holds.
    pub fn read(data: &Path) -> Result<Holdings> {
        let settings = Files::in_dir(data).read().unwrap_or_default();
        let resumable = settings
            .connection
            .as_ref()
            .is_some_and(|connection| connection.removed_at.is_none());
        let connection: Option<&Connection> = settings
            .connection
            .as_ref()
            .or_else(|| settings.last_disconnect.as_ref()?.paused.as_ref());
        let this = connection.map(|connection| Machine {
            id: connection.machine.id.clone(),
            name: connection.machine.name.clone(),
        });
        let mut found = Vec::new();
        let mut rebuilding = Vec::new();
        if let Ok(entries) = std::fs::read_dir(copies::copies_dir(data)) {
            for entry in entries.flatten() {
                let dir = entry.path();
                let Some(id) = dir.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                // A copy being rebuilt is left out until it's whole
                // (FR-026), and named as being rebuilt.
                if dir.join(copies::REBUILDING).exists() {
                    if !this.as_ref().is_some_and(|this| this.id == id) {
                        let listed = connection
                            .and_then(|c| c.machines.iter().find(|machine| machine.id == id))
                            .map(|machine| machine.name.clone());
                        rebuilding.push(Machine {
                            id: id.to_owned(),
                            name: listed.unwrap_or_else(|| id.to_owned()),
                        });
                    }
                    continue;
                }
                if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
                    continue;
                }
                if this.as_ref().is_some_and(|this| this.id == id) {
                    continue;
                }
                // A machine the service doesn't list, such as one removed and
                // added again, whose old copy is left, is named by its global
                // ID (FR-026).
                let listed = connection
                    .and_then(|c| c.machines.iter().find(|machine| machine.id == id))
                    .map(|machine| machine.name.clone());
                let (as_of, stopped) = copy_details(&dir);
                found.push(Copy {
                    machine: Machine {
                        id: id.to_owned(),
                        name: listed.clone().unwrap_or_else(|| id.to_owned()),
                    },
                    as_of,
                    stopped,
                    listed: listed.is_some(),
                    resumable,
                    dir,
                });
            }
        }
        found.sort_by_key(|copy| copy.machine.name.to_lowercase());
        let known = connection
            .map(|connection| {
                connection
                    .machines
                    .iter()
                    .map(|machine| Machine {
                        id: machine.id.clone(),
                        name: machine.name.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Holdings {
            data: data.to_owned(),
            this,
            copies: found,
            rebuilding,
            resumable,
            known,
        })
    }

    /// The machine with global ID `id`, named as the service last listed
    /// it, or by its copy here, or else by its ID.
    pub fn machine_by_id(&self, id: &str) -> Machine {
        self.this
            .iter()
            .chain(self.known.iter())
            .chain(self.copies.iter().map(|copy| &copy.machine))
            .find(|machine| machine.id == id)
            .cloned()
            .unwrap_or_else(|| Machine {
                id: id.to_owned(),
                name: id.to_owned(),
            })
    }

    /// Whether the sync service lists the machine with global ID `id`, as
    /// this machine last heard; every machine counts when it has heard no
    /// list.
    pub(crate) fn listed(&self, id: &str) -> bool {
        self.known.is_empty()
            || self.this.as_ref().is_some_and(|this| this.id == id)
            || self.known.iter().any(|machine| machine.id == id)
    }

    /// Every other machine's workspace for the Git remote `remote`, by its
    /// copy here: for an unlinked checkout of it (sync-service FR-039).
    pub fn for_remote(&self, remote: &str) -> Vec<(Copy, String)> {
        let mut found = Vec::new();
        for copy in &self.copies {
            let Ok(mut store) = copy.open() else {
                continue;
            };
            let names: Vec<String> = store
                .read(|tx| {
                    let mut stmt = tx.prepare(
                        "SELECT name FROM workspaces WHERE remote_url = ?1 ORDER BY name",
                    )?;
                    let names = stmt
                        .query_map([remote], |row| row.get(0))?
                        .collect::<rusqlite::Result<_>>()?;
                    Ok(names)
                })
                .unwrap_or_default();
            found.extend(names.into_iter().map(|name| (copy.clone(), name)));
        }
        found
    }

    /// The data folder these holdings are in.
    pub fn data(&self) -> &Path {
        &self.data
    }

    /// The holder `machine` names: this machine, or another machine's
    /// copy, matched by name ignoring case or by global ID. A name this
    /// machine doesn't know is refused with `MACHINE_UNKNOWN`.
    pub fn machine(&self, machine: &str) -> Result<Holder> {
        let wanted = machine.to_lowercase();
        let matches = |known: &Machine| known.name.to_lowercase() == wanted || known.id == machine;
        if self.this.as_ref().is_some_and(matches) {
            return Ok(Holder::Here);
        }
        if let Some(machine) = self.rebuilding.iter().find(|known| matches(known)) {
            return Err(being_rebuilt(&machine.name, self.resumable));
        }
        let mut named: Vec<&Copy> = self.copies.iter().filter(|c| matches(&c.machine)).collect();
        // A machine the service lists comes before a left-over copy of the
        // same name.
        if named.iter().any(|copy| copy.listed) {
            named.retain(|copy| copy.listed);
        }
        match named.as_slice() {
            [copy] => Ok(Holder::Copy((*copy).clone())),
            [] => {
                let known: Vec<&str> = self
                    .this
                    .iter()
                    .chain(self.copies.iter().map(|copy| &copy.machine))
                    .map(|known| known.name.as_str())
                    .collect();
                let listed = if known.is_empty() {
                    "this machine knows no other machine: it isn't connected to a sync service, or hasn't received another machine's work yet".to_owned()
                } else {
                    format!("the machines this one knows are {}", known.join(", "))
                };
                Err(Error::new(
                    ErrorCode::MachineUnknown,
                    format!("no machine is named '{machine}' here; {listed}"),
                )
                .with_details(json!({"machine": machine, "machines": known})))
            }
            _ => Err(Error::new(
                ErrorCode::MachineUnknown,
                format!(
                    "more than one copy here is of a machine named '{machine}'; name it by its global ID: {}",
                    named
                        .iter()
                        .map(|copy| copy.machine.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
            .with_details(json!({"machine": machine}))),
        }
    }

    /// The machine `holder` is: another machine for its copy, or this
    /// machine, when it has a connection.
    pub fn machine_of(&self, holder: &Holder) -> Option<Machine> {
        match holder {
            Holder::Here => self.this.clone(),
            Holder::Copy(copy) => Some(copy.machine.clone()),
        }
    }

    /// Fills in an owner's machine where its session records none: such a
    /// session runs on the machine whose database holds it (FR-029).
    pub fn fill_owner(&self, holder: &Holder, owner: &mut orcnotes_core::entry::Owner) {
        if owner.machine.is_none() {
            owner.machine =
                self.machine_of(holder)
                    .map(|machine| orcnotes_core::machine::MachineRef {
                        id: machine.id,
                        name: machine.name,
                    });
        }
    }

    /// The copies that hold a workspace named `name`.
    pub fn copies_holding(&self, name: &str) -> Result<Vec<Copy>> {
        let mut holding = Vec::new();
        for copy in &self.copies {
            let Ok(mut store) = copy.open() else {
                continue;
            };
            if store.read(|tx| Ok(holds_name(tx, name))).unwrap_or(false) {
                holding.push(copy.clone());
            }
        }
        Ok(holding)
    }

    /// Whether this machine's own database holds a workspace named `name`.
    pub fn here_holds(&self, name: &str) -> Result<bool> {
        match read_only::open(&self.data)? {
            Opened::Ready(mut store) => Ok(store.read(|tx| Ok(holds_name(tx, name)))?),
            Opened::Unavailable(_) => Ok(false),
        }
    }

    /// Resolves the workspace `name` (FR-027): in the holder `machine`
    /// names when it names one, or else here first, then in the one copy
    /// that holds it.
    pub fn locate(&self, name: &str, machine: Option<&str>) -> Result<Located> {
        if let Some(machine) = machine {
            let holder = self.machine(machine)?;
            if let Holder::Copy(copy) = &holder
                && find_in(copy, name)?.is_none()
            {
                // A workspace that machine deleted is explained through the
                // record of deletions, as any read of the copy is
                // (workspace-delete FR-008, FR-020).
                if let Some(deleted) = deleted_in(copy, name) {
                    return Err(deleted);
                }
                return Err(not_in_copy(copy, name));
            }
            return Ok(Located {
                holder,
                elsewhere: Vec::new(),
            });
        }
        let here = self.here_holds(name)?;
        let elsewhere = self.copies_holding(name)?;
        if here {
            return Ok(Located {
                holder: Holder::Here,
                elsewhere,
            });
        }
        match elsewhere.as_slice() {
            [] => Ok(Located {
                holder: Holder::Here,
                elsewhere,
            }),
            [copy] => Ok(Located {
                holder: Holder::Copy(copy.clone()),
                elsewhere: Vec::new(),
            }),
            several => Err(ambiguous(
                &format!("the workspace '{name}'"),
                several
                    .iter()
                    .map(|copy| {
                        Reference::new(name, Target::Workspace).on(Some(&copy.machine.name))
                    })
                    .collect(),
            )),
        }
    }

    /// Resolves a reference's holder (FR-027, FR-031). For a workspace's
    /// reference, as [`Holdings::locate`]; for a global or harness
    /// instruction, in the holder its machine names, or else here first,
    /// then in the one copy that holds that number.
    pub fn resolve(&self, reference: &Reference) -> Result<Located> {
        if !reference.workspace.is_empty() {
            return self.locate(&reference.workspace, reference.machine.as_deref());
        }
        if let Some(machine) = &reference.machine {
            return Ok(Located {
                holder: self.machine(machine)?,
                elsewhere: Vec::new(),
            });
        }
        let mut holding = Vec::new();
        for copy in &self.copies {
            let Ok(mut store) = copy.open() else {
                continue;
            };
            if store
                .read(|tx| instruction_read::resolve(tx, reference))
                .is_ok()
            {
                holding.push(copy.clone());
            }
        }
        let here = match read_only::open(&self.data)? {
            Opened::Ready(mut store) => {
                match store.read(|tx| instruction_read::resolve(tx, reference)) {
                    Ok(_) => true,
                    // Two of this machine's instructions could be meant: never
                    // pick a copy's in their place (review round 1 of #142, H1).
                    Err(error) if error.code == ErrorCode::ReferenceAmbiguous => return Err(error),
                    Err(_) => false,
                }
            }
            Opened::Unavailable(_) => false,
        };
        if here || holding.is_empty() {
            return Ok(Located {
                holder: Holder::Here,
                elsewhere: holding,
            });
        }
        match holding.as_slice() {
            [copy] => Ok(Located {
                holder: Holder::Copy(copy.clone()),
                elsewhere: Vec::new(),
            }),
            several => Err(ambiguous(
                &format!("the instruction {}", instruction_of(reference)),
                several
                    .iter()
                    .map(|copy| reference.clone().on(Some(&copy.machine.name)))
                    .collect(),
            )),
        }
    }

    /// The machine a reference to `name`, held by `holder`, names (FR-027):
    /// the owning machine when it's another machine's, or when another
    /// machine's copy holds a workspace with the same name; otherwise none,
    /// so the reference is built as it was before.
    pub fn qualifier(&self, holder: &Holder, name: &str) -> Result<Option<String>> {
        match holder {
            Holder::Copy(copy) => Ok(Some(copy.machine.name.clone())),
            Holder::Here => {
                let Some(this) = &self.this else {
                    return Ok(None);
                };
                Ok((!self.copies_holding(name)?.is_empty()).then(|| this.name.clone()))
            }
        }
    }

    /// The machine a reference to a global or harness instruction, held by
    /// `holder`, names: its machine when it's another machine's, or when
    /// another machine's copy has an instruction with the same number.
    pub fn instruction_qualifier(&self, holder: &Holder, id: &str) -> Result<Option<String>> {
        match holder {
            Holder::Copy(copy) => Ok(Some(copy.machine.name.clone())),
            Holder::Here => {
                // Another machine's instruction kept here names its machine
                // (sync-service phase 5, review round 1 of #142, H1).
                if let Opened::Ready(mut store) = read_only::open(&self.data)?
                    && let Ok(found) =
                        store.read(|tx| orcnotes_core::instruction::get(tx, id, None))
                    && !found.owned_here
                    && let Some(owner) = found.owner
                {
                    return Ok(Some(owner.name));
                }
                let Some(this) = &self.this else {
                    return Ok(None);
                };
                let reference = Reference::new("", Target::Instruction(id.to_owned()));
                for copy in &self.copies {
                    let Ok(mut store) = copy.open() else {
                        continue;
                    };
                    if store
                        .read(|tx| instruction_read::resolve(tx, &reference))
                        .is_ok()
                    {
                        return Ok(Some(this.name.clone()));
                    }
                }
                Ok(None)
            }
        }
    }

    /// The other machine that holds a workspace named `name` when this
    /// machine doesn't: for `WORKSPACE_ON_OTHER_MACHINE` (FR-028). With
    /// several, the first by name.
    pub fn owner_elsewhere(&self, name: &str) -> Result<Option<Copy>> {
        if self.here_holds(name)? {
            return Ok(None);
        }
        Ok(self.copies_holding(name)?.into_iter().next())
    }

    /// Where a person's delete of `name` finds the workspace on other
    /// machines: what each copy here says of the name, put to
    /// [`Elsewhere::pick`].
    pub fn deletable_elsewhere(&self, name: &str) -> Result<Elsewhere> {
        let here = match read_only::open(&self.data)? {
            Opened::Ready(mut store) => {
                Naming::of(store.read(|tx| workspace::find_by_name(tx, name)))
            }
            Opened::Unavailable(_) => Naming::Never,
        };
        let rebuilding = self
            .rebuilding
            .iter()
            .map(|machine| (machine, Naming::Rebuilding));
        let copies = self.copies.iter().map(|copy| {
            let found = copy
                .open()
                .and_then(|mut store| store.read(|tx| workspace::find_by_name(tx, name)));
            (&copy.machine, Naming::of(found))
        });
        let no_copy = self.known.iter().filter(|known| {
            let mut held = self.copies.iter().map(|copy| &copy.machine);
            let is = |machine: &Machine| machine.id == known.id;
            !self.this.as_ref().is_some_and(is) && !held.any(is) && !self.rebuilding.iter().any(is)
        });
        let no_copy = no_copy.map(|machine| (machine, Naming::NoCopy));
        let others = copies.chain(rebuilding).chain(no_copy);
        let others = others.map(|(machine, naming)| Other {
            machine: machine.clone(),
            listed: self.listed(&machine.id),
            naming,
        });
        Ok(Elsewhere::pick(&here, others.collect()))
    }

    /// Every other machine's own global, harness, and machine instructions,
    /// by machine, each with its machine-qualified reference (FR-031) and
    /// that machine as its owner, which its copy, holding only its own work,
    /// doesn't name (agent-paper-cuts FR-034).
    pub fn machine_instructions(&self) -> Result<Vec<(Machine, MachineInstructions)>> {
        let mut all = Vec::new();
        for copy in &self.copies {
            let Ok(mut store) = copy.open() else {
                continue;
            };
            let mut found = store
                .read(instruction_read::machine_instructions)?
                .own_only();
            let views = found.global.iter_mut().chain(
                found
                    .harness
                    .iter_mut()
                    .flat_map(|h| h.instructions.iter_mut()),
            );
            for view in views {
                view.instruction.owner = Some(MachineRef {
                    id: copy.machine.id.clone(),
                    name: copy.machine.name.clone(),
                });
                view.reference =
                    Reference::new("", Target::Instruction(view.instruction.id.clone()))
                        .on(Some(&copy.machine.name))
                        .to_string();
            }
            all.push((copy.machine.clone(), found));
        }
        Ok(all)
    }
}

/// What one machine's database says of a workspace's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Naming {
    /// A workspace has the name now.
    Now,
    /// A workspace had it, and has this name now.
    Formerly(String),
    /// None has or had it.
    Never,
    /// The copy is being rebuilt, so it can't say.
    Rebuilding,
    /// The copy can't be read, for this reason, so it can't say.
    Unread(String),
    /// No copy of the machine's work is here yet, so it can't say.
    NoCopy,
}

impl Naming {
    fn of(found: Result<Workspace>) -> Naming {
        let error = match found {
            Ok(_) => return Naming::Now,
            Err(error) => error,
        };
        let detail = |key: &str| error.details.as_ref().map(|details| details[key].clone());
        match error.code {
            ErrorCode::WorkspaceNotFound => Naming::Never,
            ErrorCode::WorkspaceRenamed => match detail("now") {
                Some(serde_json::Value::String(now)) => Naming::Formerly(now),
                _ => Naming::Unread(error.message),
            },
            // A rebuild that began after the holdings were read.
            _ if detail("rebuilding") == Some(json!(true)) => Naming::Rebuilding,
            _ => Naming::Unread(error.message),
        }
    }
}

/// Another machine, and what its copy here says of a workspace's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Other {
    pub machine: Machine,
    /// Whether the sync service lists the machine. One it doesn't list has
    /// only a leftover copy here.
    pub listed: bool,
    pub naming: Naming,
}

/// Where a person's delete of a name finds the workspace on other machines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Elsewhere {
    /// Nowhere, or this machine has it itself.
    Nowhere,
    /// These machines have the name now, and those in `unsure` may too.
    Now { on: Vec<Machine>, unsure: Unsure },
    /// None has it now, and these had it, each with its name there now.
    Formerly(Vec<(Machine, String)>),
    /// None that can say has it now, and these may.
    Unknown(Unsure),
}

/// The listed machines that can't say whether they have a name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unsure {
    pub rebuilding: Vec<Machine>,
    /// Each with why its copy can't be read.
    pub unread: Vec<(Machine, String)>,
    /// Those with no copy here yet.
    pub no_copy: Vec<Machine>,
}

impl Unsure {
    fn is_empty(&self) -> bool {
        self.rebuilding.is_empty() && self.unread.is_empty() && self.no_copy.is_empty()
    }
}

impl Elsewhere {
    /// Picks the machines a delete of a name is for (agent-paper-cuts
    /// FR-022). A person goes and deletes there, so it never leaves out that
    /// another machine can't say, where a read just picks one. A machine
    /// can't say while its copy here is being rebuilt, can't be read, or
    /// isn't here yet. The rule:
    ///
    /// 1. This machine is out of the question only when it has the name now.
    ///    A former name here doesn't stop the search.
    /// 2. The machines the sync service lists are looked at. A leftover copy
    ///    of a machine it no longer lists counts only when no listed machine
    ///    has or had the name, which one that can't say leaves open.
    /// 3. Among those, the ones that have the name now win, and each listed
    ///    machine that can't say is named beside them, since it may have one
    ///    too. Only when none has the name now do former names count, each
    ///    with its name now.
    /// 4. When none has the name now and a listed machine can't say, it may
    ///    have the name. Then the answer is that machine, and never a former
    ///    holder.
    pub fn pick(here: &Naming, others: Vec<Other>) -> Elsewhere {
        if *here == Naming::Now {
            return Elsewhere::Nowhere;
        }
        let (listed, leftover): (Vec<_>, Vec<_>) = others.into_iter().partition(|one| one.listed);
        let counted = if listed.iter().all(|one| one.naming == Naming::Never) {
            leftover
        } else {
            listed
        };
        let (mut on, mut formerly) = (Vec::new(), Vec::new());
        let mut unsure = Unsure::default();
        for Other {
            machine,
            listed,
            naming,
        } in counted
        {
            match naming {
                Naming::Now => on.push(machine),
                Naming::Formerly(name) => formerly.push((machine, name)),
                Naming::Never => {}
                _ if !listed => {}
                Naming::Rebuilding => unsure.rebuilding.push(machine),
                Naming::Unread(why) => unsure.unread.push((machine, why)),
                Naming::NoCopy => unsure.no_copy.push(machine),
            }
        }
        if !on.is_empty() {
            Elsewhere::Now { on, unsure }
        } else if !unsure.is_empty() {
            Elsewhere::Unknown(unsure)
        } else if !formerly.is_empty() {
            Elsewhere::Formerly(formerly)
        } else {
            Elsewhere::Nowhere
        }
    }
}

/// The refusal for a copy being rebuilt: never a missing workspace, which
/// an agent might make anew (review round 3 of #132, L1).
pub fn being_rebuilt(machine: &str, resumable: bool) -> Error {
    Error::new(
        ErrorCode::DatabaseBusy,
        format!(
            "{machine}'s copy here is being rebuilt; {}",
            resuming(resumable)
        ),
    )
    .with_details(json!({"machine": machine, "rebuilding": true, "resumable": resumable}))
}

/// What resumes a copy's rebuild: `sync now` while this machine is
/// connected and not removed; otherwise connecting again, since `sync now`
/// would refuse (review of #132, L-b).
pub fn resuming(resumable: bool) -> &'static str {
    if resumable {
        "run `orcnotes sync now`, then try again"
    } else {
        "it resumes once this machine is connected to the sync service again"
    }
}

/// Where a workspace or reference resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub holder: Holder,
    /// Other machines' copies that also hold that name, when it resolved
    /// here: the notice names them.
    pub elsewhere: Vec<Copy>,
}

impl Located {
    /// The notice for a name held here and by other machines, giving each
    /// one's reference, or `None`.
    pub fn notice(&self, reference: &Reference) -> Option<String> {
        if self.elsewhere.is_empty() || self.holder != Holder::Here {
            return None;
        }
        let others: Vec<String> = self
            .elsewhere
            .iter()
            .map(|copy| {
                format!(
                    "{} has one too: {}",
                    copy.machine.name,
                    reference.clone().on(Some(&copy.machine.name))
                )
            })
            .collect();
        Some(format!(
            "{} opened this machine's own; {}",
            plain(reference),
            others.join("; ")
        ))
    }
}

fn plain(reference: &Reference) -> String {
    if reference.workspace.is_empty() {
        format!("the instruction {}", instruction_of(reference))
    } else {
        format!("'{}'", reference.workspace)
    }
}

fn instruction_of(reference: &Reference) -> &str {
    match &reference.target {
        Target::Instruction(id) => id,
        _ => "",
    }
}

fn ambiguous(what: &str, references: Vec<Reference>) -> Error {
    let texts: Vec<String> = references.iter().map(ToString::to_string).collect();
    Error::new(
        ErrorCode::ReferenceAmbiguous,
        format!(
            "{what} is held by more than one other machine and not by this one; name the machine: {}",
            texts.join(", ")
        ),
    )
    .with_details(json!({"references": texts}))
}

fn find_named(tx: &rusqlite::Connection, name: &str) -> Result<Option<Workspace>> {
    match workspace::find_by_name(tx, name) {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.code == ErrorCode::WorkspaceNotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether the database `tx` reads holds a workspace named `name`, now or,
/// once `workspace-rename` lands, as a former name (`WORKSPACE_RENAMED`), so
/// a renamed workspace is still found where it is (review round 1, L1).
fn holds_name(tx: &rusqlite::Connection, name: &str) -> bool {
    match workspace::find_by_name(tx, name) {
        Ok(_) => true,
        Err(error) => error.code.as_str() == "WORKSPACE_RENAMED",
    }
}

fn find_in(copy: &Copy, name: &str) -> Result<Option<Workspace>> {
    let mut store = copy.open()?;
    store.read(|tx| find_named(tx, name))
}

/// The refusal of a workspace that `copy` doesn't have.
pub(crate) fn not_in_copy(copy: &Copy, name: &str) -> Error {
    Error::new(
        ErrorCode::WorkspaceNotFound,
        format!(
            "{} has no workspace named '{name}' in its copy here; run `orcnotes workspace list --all-machines`",
            copy.machine.name
        ),
    )
    .with_details(json!({"workspace": name, "machine": copy.machine.name}))
}

/// The `WORKSPACE_DELETED` refusal for `name` in `copy`, when the record of
/// deletions says its machine deleted a workspace of that name, or none.
/// Its details are the core's; its message says the delete was that
/// machine's, so an agent isn't sent to `orcnotes init` here, which would
/// make a workspace on this machine.
pub(crate) fn deleted_in(copy: &Copy, name: &str) -> Option<Error> {
    let mut store = copy.open().ok()?;
    let located = orcnotes_core::detect::Locator::Named(name.to_owned());
    let error = match store.read(|tx| workspace::find(tx, &located)) {
        Err(error) if error.code == ErrorCode::WorkspaceDeleted => error,
        _ => return None,
    };
    let at = error
        .details
        .as_ref()
        .and_then(|details| details["deleted_at"].as_str())
        .unwrap_or_default();
    let date = at.get(..10).unwrap_or(at);
    let message = format!(
        "The user deleted the workspace '{name}' on {}, on {date}, and its copy here went with it. Nothing on this machine needs doing.",
        copy.machine.name
    );
    let deleted = Error::new(ErrorCode::WorkspaceDeleted, message);
    Some(match error.details {
        Some(details) => deleted.with_details(details),
        None => deleted,
    })
}

/// When the service received the last operation a copy applied, and why
/// it stopped, read through a read-only connection that never migrates or
/// writes the copy (review round 1, H1).
fn copy_details(dir: &Path) -> (Option<String>, Option<Stopped>) {
    let Ok(Opened::Ready(store)) = read_only::open(dir) else {
        return (None, None);
    };
    let conn = store.connection();
    let stopped = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [copies::STOPPED],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok());
    let as_of = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [copies::COPY_AS_OF],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    (as_of, stopped)
}

/// The machine whose work this command reads: the copy's machine with
/// `--machine`, or this machine. An owner whose session records no machine
/// runs on it (FR-029).
static READER: std::sync::Mutex<Option<Machine>> = std::sync::Mutex::new(None);

/// Sets the machine whose work this command reads.
pub fn set_reader(machine: Option<Machine>) {
    if let Ok(mut reader) = READER.lock() {
        *reader = machine;
    }
}

/// The machine whose work this command reads, when it's known.
pub fn reader() -> Option<Machine> {
    READER.lock().ok().and_then(|reader| reader.clone())
}

/// This machine, from its connection, live or paused, without reading
/// any copy.
pub fn this_machine(data: &Path) -> Option<Machine> {
    let settings = Files::in_dir(data).read().ok()?;
    let connection = settings
        .connection
        .as_ref()
        .or_else(|| settings.last_disconnect.as_ref()?.paused.as_ref())?;
    Some(Machine {
        id: connection.machine.id.clone(),
        name: connection.machine.name.clone(),
    })
}

/// Fills in, through a command's JSON data, every owner's machine and every
/// session's machine that's null with `machine` (FR-029).
pub fn fill_owners(data: &mut serde_json::Value, machine: &Machine) {
    let value = json!({"id": machine.id, "name": machine.name});
    fill(data, &value);
}

fn fill(data: &mut serde_json::Value, machine: &serde_json::Value) {
    match data {
        serde_json::Value::Object(object) => {
            let is_session = object.contains_key("write_count") && object.contains_key("harness");
            if is_session
                && object
                    .get("machine")
                    .is_some_and(serde_json::Value::is_null)
            {
                object.insert("machine".to_owned(), machine.clone());
            }
            if let Some(serde_json::Value::Object(owner)) = object.get_mut("owner")
                && owner.get("machine").is_some_and(serde_json::Value::is_null)
            {
                owner.insert("machine".to_owned(), machine.clone());
            }
            for value in object.values_mut() {
                fill(value, machine);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                fill(item, machine);
            }
        }
        _ => {}
    }
}
