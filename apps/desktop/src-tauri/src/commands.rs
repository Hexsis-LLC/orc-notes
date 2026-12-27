//! The app's commands as plain functions over [`AppState`], one per command
//! in the contract (`docs/design/desktop-app.md`). Every one reads through
//! the read-only store except Orc Notes' own management: the three skill
//! commands, which write only the skill's file, the update-check switch,
//! which writes only the shared settings file, and `sync_connect` and
//! `sync_disconnect`, which write only the sync connection's files in the
//! data folder, through the same code as `orcnotes sync`, and the close
//! behaviour, which writes only the app's own `window.json` (ADR 0007). The one
//! change to work is `workspace_delete`, a person's delete in Settings ›
//! Workspaces, through the core's read-write store opened for that write.
//! `ipc.rs` wraps each as a Tauri command.

use crate::error::{CommandError, CommandResult};
use crate::joined::{self, Before};
use crate::state::AppState;
use crate::updater::{CheckEvent, Checking};
use crate::versions;
use orcnotes_core::entry::{self, ListFilter};
use orcnotes_core::machine::MachineRef;
use orcnotes_core::map::{self, MapScope};
use orcnotes_core::overview::{self, FogView};
use orcnotes_core::reference::{self, Reference, Target, ViewFilter};
use orcnotes_core::rollup::{self, Rollup};
use orcnotes_core::skill::folders::SkillFolder;
use orcnotes_core::skill::{Place, isolation};
use orcnotes_core::types::StatusGroup;
use orcnotes_core::updates::{self, ReleaseSource};
use orcnotes_core::workflow_reference::workflow_reference;
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{
    deadline, harness, instruction, instruction_read, note_history, session, session_overview,
    skill,
};
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The filters of ADR 0003, as the front end sends them.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilterArgs {
    pub session: Option<String>,
    pub workflow: Option<String>,
    pub status: Option<String>,
    pub group: Option<StatusGroup>,
    pub needs_human: Option<bool>,
    pub parent: Option<String>,
    pub text: Option<String>,
    pub all: Option<bool>,
    pub deleted: Option<bool>,
}

impl FilterArgs {
    fn list(&self) -> ListFilter {
        ListFilter {
            session: self.session.clone(),
            workflow: self.workflow.clone(),
            status: self.status.clone(),
            group: self.group,
            needs_human: self.needs_human.unwrap_or(false),
            parent: self.parent.clone(),
            text: self.text.clone(),
            all: self.all.unwrap_or(false),
            deleted: self.deleted.unwrap_or(false),
            finished_for: None,
        }
    }

    fn view(&self) -> ViewFilter {
        let list = self.list();
        ViewFilter {
            session: list.session,
            workflow: list.workflow,
            status: list.status,
            group: list.group,
            needs_human: list.needs_human,
            parent: list.parent,
            text: list.text,
            all: list.all,
            deleted: list.deleted,
        }
    }
}

/// What tailors the setup prompt, as the front end sends it (FR-046).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupArgs {
    pub harness: String,
    /// The display name of a harness that isn't built in, which the prompt
    /// registers (session-overview-harness FR-028).
    #[serde(default)]
    pub harness_name: Option<String>,
    pub repository: Option<String>,
    pub session: Option<String>,
    #[serde(default)]
    pub repository_rule: bool,
}

/// What a map covers, as the front end sends it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeArgs {
    pub session: Option<String>,
    pub entry: Option<String>,
}

/// What a reference names, as the front end sends it.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TargetArgs {
    Workspace {
        workspace: String,
    },
    Session {
        workspace: String,
        session: String,
    },
    Entry {
        workspace: String,
        entry: String,
    },
    HumanNote {
        workspace: String,
        entry: String,
    },
    Version {
        workspace: String,
        entry: String,
        version: i64,
    },
    Compare {
        workspace: String,
        entry: String,
        from: i64,
        to: i64,
    },
    View {
        workspace: String,
        filter: FilterArgs,
    },
    Instruction {
        workspace: Option<String>,
        instruction: String,
    },
}

/// The workspace named `name`, refusing one the record of deletions names
/// with `WORKSPACE_DELETED`, this machine's or a copy's, so a view of it
/// goes back to the workspace list (workspace-delete FR-020).
fn find(conn: &Connection, name: &str) -> orcnotes_core::Result<Workspace> {
    workspace::find(
        conn,
        &orcnotes_core::detect::Locator::Named(name.to_owned()),
    )
}

/// Fills in owners' and sessions' machines that their sessions don't
/// record with the machine whose work was read (sync-service FR-029), and,
/// for another machine's copy, says where the read came from.
pub fn owned(state: &AppState, machine: Option<&str>, result: CommandResult) -> CommandResult {
    let mut data = result?;
    if let Some(reading) = state.reading(machine) {
        orcnotes::holders::fill_owners(&mut data, &reading);
    }
    if let (Some(machine), Some(object)) = (machine, data.as_object_mut()) {
        let copy = state.copy(machine)?;
        object.insert("held_on".to_owned(), copy.held_on());
    }
    Ok(data)
}

fn value(serializable: impl serde::Serialize) -> CommandResult {
    Ok(serde_json::to_value(serializable)?)
}

/// The database's state and where it is (FR-002).
pub fn database_status(state: &AppState) -> CommandResult {
    // Data that can't be reached yet is said as such, never as a missing
    // database (rename track, review round 1).
    if let Some(blocked) = state.blocked() {
        return Ok(json!({
            "state": "blocked",
            "path": state.dir().display().to_string(),
            "schema_version": null,
            "app_schema_version": orcnotes_core::schema::SCHEMA_VERSION,
            "code": blocked.code,
            "message": blocked.message,
            "detail": blocked.detail,
        }));
    }
    value(state.status()?)
}

/// One holder's cards, each with its open sessions and their harnesses,
/// its machine, whether it's read-only, and a reference that names its
/// machine when it needs to (sync-service FR-030).
fn cards_of(
    tx: &Connection,
    held: &orcnotes::holders::Holdings,
    holder: &orcnotes::holders::Holder,
) -> orcnotes_core::Result<Vec<Value>> {
    let machine = held.machine_of(holder);
    let copy = holder.copy();
    let mut cards = Vec::new();
    for card in overview::workspace_cards(tx)? {
        let sessions = session::list(tx, &card.workspace, false)?;
        let reference = Reference::new(&card.workspace.name, Target::Workspace)
            .on(held.qualifier(holder, &card.workspace.name)?)
            .to_string();
        let mut row = serde_json::to_value(&card)?;
        row["reference"] = json!(reference);
        row["sessions"] = json!(sessions
            .iter()
            .map(|open| json!({
                "name": open.name,
                "harness": open.harness,
                "machine": open.machine.as_ref().map(|m| json!(m)).unwrap_or_else(|| json!(machine)),
            }))
            .collect::<Vec<_>>());
        row["machine"] = json!(machine);
        row["read_only"] = json!(copy.is_some());
        row["as_of"] = json!(copy.and_then(|copy| copy.as_of.clone()));
        row["stopped"] = json!(copy.and_then(|copy| copy.stopped.clone()));
        cards.push(row);
    }
    Ok(cards)
}

/// The workspace list's cards (FR-004): this machine's, then every other
/// machine's from its read-only copy, labelled with the machine, all most
/// recently active first (sync-service FR-030).
pub fn workspaces(state: &AppState) -> CommandResult {
    let held = orcnotes::holders::Holdings::read(state.dir())?;
    let here = orcnotes::holders::Holder::Here;
    let (mut cards, here_held) =
        state.read(|tx| Ok((cards_of(tx, &held, &here)?, crate::places::held(tx)?)))?;
    // Where each workspace lives on each machine (workspace-locations):
    // a card's home is its owning machine's database.
    let this = this_database(state, here_held)?;
    let others = other_databases(state, &this)?;
    for card in &mut cards {
        place(card, &this, &others);
    }
    for copy in &held.copies {
        let holder = orcnotes::holders::Holder::Copy(copy.clone());
        let Ok(mut store) = copy.open() else {
            continue;
        };
        // One bad copy leaves out its own cards, never the whole list.
        let Ok(mut theirs) = store.read(|tx| cards_of(tx, &held, &holder)) else {
            continue;
        };
        let home = others
            .iter()
            .find(|database| database.machine.id.as_deref() == Some(copy.machine.id.as_str()));
        for card in &mut theirs {
            match home {
                Some(home) => {
                    let rest: Vec<crate::places::Database> = std::iter::once(this.clone())
                        .chain(others.iter().filter(|other| *other != home).cloned())
                        .collect();
                    place(card, home, &rest);
                }
                // A paused connection, or a copy the places couldn't open:
                // the card still has both, empty (review round 1 of #139, H1).
                None => {
                    card["location"] = Value::Null;
                    card["machines"] = json!([]);
                }
            }
        }
        cards.extend(theirs);
    }
    // One card for a shared workspace, not one for each machine (FR-064).
    joined::cards(&mut cards, &orcnotes::group::Groups::read(&held)?)?;
    let last = |card: &Value| card["last_activity_at"].as_str().map(str::to_owned);
    cards.sort_by(|a, b| match (last(a), last(b)) {
        (Some(x), Some(y)) => y.cmp(&x),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b["created_at"].as_str().cmp(&a["created_at"].as_str()),
    });
    Ok(json!({ "workspaces": cards, "deleted": deleted_names(state.dir()) }))
}

/// Each workspace the record of deletions names, with the machine whose
/// read-only copy held it, or null for this machine's, and when it was last
/// deleted, so the app forgets what it remembered for one it never read
/// again, and once for a workspace made since under the same name
/// (workspace-delete FR-020). A record that can't be read gives none: the
/// list still shows.
fn deleted_names(dir: &Path) -> Vec<Value> {
    let mut names: Vec<Value> = Vec::new();
    // The record is oldest first, so a name's last delete replaces its
    // earlier ones.
    for deleted in orcnotes_core::deletion::record(dir).unwrap_or_default() {
        let named = json!({
            "workspace": deleted.workspace,
            "machine": deleted.copy,
            "deleted_at": deleted.deleted_at,
        });
        let same = |other: &Value| {
            other["workspace"] == named["workspace"] && other["machine"] == named["machine"]
        };
        match names.iter_mut().find(|other| same(other)) {
            Some(other) => *other = named,
            None => names.push(named),
        }
    }
    names
}

/// Gives a card its `location` and `machines` (workspace-locations) from
/// its home database, the one that holds it, and the others.
fn place(card: &mut Value, home: &crate::places::Database, others: &[crate::places::Database]) {
    let name = card["name"].as_str().unwrap_or_default().to_owned();
    let found = home.workspaces.iter().find(|held| held.name == name);
    card["location"] = json!(found.and_then(|held| held.location.clone()));
    card["machines"] = json!(
        found
            .map(|held| crate::places::places(home, held, others))
            .unwrap_or_default()
    );
}

/// This machine's database for [`crate::places`]: its machine as the sync
/// service named it, or none when it isn't connected.
fn this_database(
    state: &AppState,
    workspaces: Vec<crate::places::Held>,
) -> Result<crate::places::Database, CommandError> {
    let files = orcnotes_core::sync::settings::Files::in_dir(state.dir());
    let connection = files.read()?.connection;
    Ok(crate::places::Database {
        machine: crate::places::Machine {
            id: connection.as_ref().map(|c| c.machine.id.clone()),
            name: connection.as_ref().map(|c| c.machine.name.clone()),
            slot: connection.as_ref().map(|c| c.machine.slot),
        },
        this: true,
        status: None,
        last_seen: None,
        workspaces,
    })
}

/// Each other machine's read-only copy, for [`crate::places`], while this
/// machine is connected (`this` names its machine); a copy that can't be
/// opened is left out, as in [`other_machines`].
fn other_databases(
    state: &AppState,
    this: &crate::places::Database,
) -> Result<Vec<crate::places::Database>, CommandError> {
    if this.machine.id.is_none() {
        return Ok(Vec::new());
    }
    let live = state.sync().live();
    // Names the service listed when it last answered, for a machine the
    // worker hasn't heard about yet.
    let listed = orcnotes_core::sync::settings::Files::in_dir(state.dir())
        .read()?
        .connection
        .map(|connection| connection.machines)
        .unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(orcnotes::copies::copies_dir(state.dir())) else {
        return Ok(Vec::new());
    };
    let mut databases = Vec::new();
    for dir in entries.flatten().map(|entry| entry.path()) {
        let Some(id) = dir
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        // A copy being rebuilt is half-written; it's left out until it's
        // whole (review round 3 of #132, M1).
        if dir.join(orcnotes::copies::REBUILDING).exists() {
            continue;
        }
        let Ok(orcnotes_core::read_only::Opened::Ready(mut store)) =
            orcnotes_core::read_only::open(&dir)
        else {
            continue;
        };
        let Ok(workspaces) = store.read(crate::places::held) else {
            continue;
        };
        let known = live.machines.iter().find(|machine| machine.id == id);
        let named = listed.iter().find(|machine| machine.id == id);
        databases.push(crate::places::Database {
            machine: crate::places::Machine {
                name: known
                    .map(|machine| machine.name.clone())
                    .or_else(|| named.map(|machine| machine.name.clone())),
                slot: known
                    .map(|machine| machine.slot)
                    .or_else(|| named.map(|machine| machine.slot)),
                id: Some(id),
            },
            this: false,
            status: known.map(|machine| machine.status.clone()),
            last_seen: known.and_then(|machine| machine.last_seen.clone()),
            workspaces,
        });
    }
    Ok(databases)
}

/// Waiting on you across workspaces (FR-015), this machine's first, then
/// every other machine's, each group with its machine (sync-service FR-030).
pub fn waiting_on_you(state: &AppState) -> CommandResult {
    let held = orcnotes::holders::Holdings::read(state.dir())?;
    let mut groups = Vec::new();
    let here = state.read(overview::waiting_on_you)?;
    let mut add = |waiting: overview::Waiting,
                   machine: Option<orcnotes::holders::Machine>,
                   read_only: bool|
     -> CommandResult<()> {
        for group in waiting.workspaces {
            let mut row = serde_json::to_value(&group)?;
            row["machine"] = json!(machine);
            row["read_only"] = json!(read_only);
            if let Some(machine) = &machine {
                orcnotes::holders::fill_owners(&mut row, machine);
            }
            groups.push(row);
        }
        Ok(())
    };
    add(here, held.this.clone(), false)?;
    for copy in &held.copies {
        let Ok(mut store) = copy.open() else {
            continue;
        };
        let Ok(theirs) = store.read(overview::waiting_on_you) else {
            continue;
        };
        add(theirs, Some(copy.machine.clone()), true)?;
    }
    // One group for a shared workspace, not one for each machine (FR-064).
    joined::waiting(&mut groups, &orcnotes::group::Groups::read(&held)?)?;
    let total: usize = groups
        .iter()
        .filter_map(|group| group["entries"].as_array().map(Vec::len))
        .sum();
    Ok(json!({ "total": total, "workspaces": groups }))
}

/// A workspace's sessions, open and closed, and its workflows.
fn workspace_in(tx: &Connection, found: &Workspace) -> orcnotes_core::Result<Value> {
    Ok(json!({
        "sessions": session::list(tx, found, true)?,
        "workflows": workflow_reference(tx, found)?,
    }))
}

/// A workspace with its sessions, open and closed, and its workflows; for a
/// linked one, every part's, with each part's machine and age.
pub fn workspace(state: &AppState, machine: Option<&str>, name: &str) -> CommandResult {
    if let Some(group) = joined::group_of(state, machine, name)? {
        let parts = joined::each(&group, |tx, part| workspace_in(tx, &part.workspace))?;
        return Ok(joined::workspace(&group, parts));
    }
    // Its reference names the owning machine when FR-027 says it should
    // (review round 2, N4).
    let held = orcnotes::holders::Holdings::read(state.dir())?;
    let holder = match machine {
        Some(machine) => orcnotes::holders::Holder::Copy(state.copy(machine)?),
        None => orcnotes::holders::Holder::Here,
    };
    let qualifier = held.qualifier(&holder, name)?;
    state.read_on(machine, |tx| {
        let found = find(tx, name)?;
        let reference = Reference::new(&found.name, Target::Workspace)
            .on(qualifier)
            .to_string();
        let mut detail = workspace_in(tx, &found)?;
        detail["reference"] = json!(reference);
        detail["workspace"] = json!(found);
        Ok(detail)
    })
}

/// A workspace's fog items by ID, with their resolutions.
fn fog_by_id(
    conn: &Connection,
    found: &Workspace,
) -> orcnotes_core::Result<HashMap<String, FogView>> {
    Ok(overview::fog_items(conn, found)?
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect())
}

/// Each entry's roll-up of what's inside it (FR-040), as its `rollup`
/// field, null for an entry with nothing inside.
fn with_rollup(entry: &mut Value, rollups: &BTreeMap<String, Rollup>) {
    let id = entry.get("id").and_then(Value::as_str).unwrap_or_default();
    let rolled = rollups
        .get(id)
        .and_then(|r| serde_json::to_value(r).ok())
        .unwrap_or(Value::Null);
    if let Some(object) = entry.as_object_mut() {
        object.insert("rollup".to_owned(), rolled);
    }
}

/// The entries of one workspace that the filters match, each with its
/// roll-up, and its fog items (of the filtered session, when there is one).
fn entries_in(
    tx: &Connection,
    found: &Workspace,
    filter: &FilterArgs,
) -> orcnotes_core::Result<Value> {
    let rollups = rollup::rollups(tx, found)?;
    let mut listed = serde_json::to_value(entry::list(tx, found, &filter.list())?)
        .map_err(orcnotes_core::Error::from)?;
    for item in listed.as_array_mut().into_iter().flatten() {
        with_rollup(item, &rollups);
    }
    let fog: Vec<FogView> = overview::fog_items(tx, found)?
        .into_iter()
        .filter(|item| filter.session.as_ref().is_none_or(|s| &item.session == s))
        .collect();
    Ok(json!({ "entries": listed, "fog": fog }))
}

/// The entries the filters match, each with its roll-up, and the fog items;
/// for a shared workspace, every part's in one list, but for a session's or
/// a parent's, which are one machine's.
pub fn entries(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
    filter: &FilterArgs,
) -> CommandResult {
    if let Some(group) = joined::group_of(state, machine, name)? {
        let merges = group.merges()?;
        let shown = joined::shown(group, machine, name, joined::whole(filter));
        let parts = joined::each(&shown, |tx, part| entries_in(tx, &part.workspace, filter))?;
        return Ok(joined::entries(&merges, parts));
    }
    state.read_on(machine, |tx| entries_in(tx, &find(tx, name)?, filter))
}

/// Replaces each fog item in a map's JSON with the whole item, so the front
/// end has its resolution, time, and reason, and gives each entry node its
/// roll-up (FR-040).
fn fill_fog(node: &mut Value, fog: &HashMap<String, FogView>, rollups: &BTreeMap<String, Rollup>) {
    if node.get("status").is_some() {
        with_rollup(node, rollups);
    }
    if let Some(items) = node.get_mut("fog").and_then(Value::as_array_mut) {
        for item in items.iter_mut() {
            let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
            if let Some(full) = fog.get(id) {
                *item = serde_json::to_value(full).unwrap_or(Value::Null);
            }
        }
    }
    for key in ["children", "entries"] {
        if let Some(children) = node.get_mut(key).and_then(Value::as_array_mut) {
            for child in children {
                fill_fog(child, fog, rollups);
            }
        }
    }
}

/// The map of one workspace, or of a session or an entry in it, each fog
/// item whole.
fn map_in(tx: &Connection, found: &Workspace, scope: &ScopeArgs) -> orcnotes_core::Result<Value> {
    let scope = match (&scope.entry, &scope.session) {
        (Some(entry), _) => MapScope::Entry(entry),
        (None, Some(session)) => MapScope::Session(session),
        (None, None) => MapScope::Workspace,
    };
    let built = map::map(tx, found, scope)?;
    let fog = fog_by_id(tx, found)?;
    let rollups = rollup::rollups(tx, found)?;
    let mut json = serde_json::to_value(built).map_err(orcnotes_core::Error::from)?;
    if let Some(sessions) = json.get_mut("sessions").and_then(Value::as_array_mut) {
        for session in sessions {
            fill_fog(session, &fog, &rollups);
        }
    }
    if let Some(node) = json.get_mut("entry").filter(|node| !node.is_null()) {
        fill_fog(node, &fog, &rollups);
    }
    Ok(json)
}

/// What the marks of `group` come to, and its part that is the workspace
/// `name` on `machine`; `None` for a workspace that isn't linked.
fn merges_in<'a>(
    group: Option<&'a orcnotes::group::Group>,
    machine: Option<&str>,
    name: &str,
) -> CommandResult<Option<(orcnotes::merged::Merges, &'a orcnotes::group::Part)>> {
    let Some(group) = group else {
        return Ok(None);
    };
    let part = group
        .parts
        .iter()
        .find(|part| joined::is(part, machine, name));
    Ok(match part {
        Some(part) => Some((group.merges()?, part)),
        None => None,
    })
}

/// The map of the workspace, a session, or an entry (FR-006); a linked
/// workspace's holds every part's sessions.
pub fn map(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
    scope: &ScopeArgs,
) -> CommandResult {
    let group = joined::group_of(state, machine, name)?;
    if let Some(group) = &group
        && scope.session.is_none()
        && scope.entry.is_none()
    {
        let parts = joined::each(group, |tx, part| map_in(tx, &part.workspace, scope))?;
        return Ok(joined::map(&group.merges()?, parts));
    }
    let mut built = state.read_on(machine, |tx| map_in(tx, &find(tx, name)?, scope))?;
    if let Some((merges, part)) = merges_in(group.as_ref(), machine, name)? {
        joined::leave_out_of_map(&merges, part, &mut built);
    }
    Ok(built)
}

/// An entry with its children, the entries it blocks, its fog, and which of
/// its links point at deleted entries (FR-012); in a linked workspace, also
/// what was merged into it and what it was merged into (sync-service FR-065).
pub fn entry(state: &AppState, machine: Option<&str>, name: &str, id: &str) -> CommandResult {
    let mut detail = state.read_on(machine, |tx| {
        let found = find(tx, name)?;
        let shown = entry::get(tx, &found, id)?;
        let children = entry::list(
            tx,
            &found,
            &ListFilter {
                parent: Some(shown.id.clone()),
                all: true,
                ..Default::default()
            },
        )?;
        let blocks = overview::blocks(tx, &found, &shown.id)?;
        let fog: Vec<FogView> = overview::fog_items(tx, &found)?
            .into_iter()
            .filter(|item| item.entry.as_deref() == Some(shown.id.as_str()))
            .collect();
        let deleted_links = entry::deleted_links(tx, &found, &shown)?;
        // The entry carries when its deadline turns near, which only the
        // core can work out, so an open view can mark it near (review cycle
        // 1 of wake-triggers-deadlines, BUG-002).
        let near = deadline::near_at(tx, entry::find_row(tx, &found, &shown.id)?)?;
        let mut shown = serde_json::to_value(&shown)?;
        shown["deadline_near_at"] = json!(near);
        Ok(json!({
            "entry": shown,
            "children": children,
            "blocks": blocks,
            "fog": fog,
            "deleted_links": deleted_links,
        }))
    })?;
    let group = joined::group_of(state, machine, name)?;
    if let Some((merges, part)) = merges_in(group.as_ref(), machine, name)? {
        joined::entry(&merges, part, &mut detail);
    }
    Ok(detail)
}

/// An entry's human note now, or as of a version (FR-024).
pub fn human_note(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
    id: &str,
    version: Option<i64>,
) -> CommandResult {
    value(state.read_on(machine, |tx| {
        entry::human_note(tx, &find(tx, name)?, id, version)
    })?)
}

/// An entry's versions (FR-014).
pub fn history(state: &AppState, machine: Option<&str>, name: &str, id: &str) -> CommandResult {
    state.read_on(machine, |tx| {
        let found = find(tx, name)?;
        let shown = entry::get(tx, &found, id)?;
        Ok(json!({ "entry": shown.id, "versions": entry::history(tx, &found, id)? }))
    })
}

/// One version of an entry, as it was (FR-014).
pub fn version(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
    id: &str,
    version: i64,
) -> CommandResult {
    state.read_on(machine, |tx| {
        let found = find(tx, name)?;
        Ok(json!({ "version": entry::show_version(tx, &found, id, version)? }))
    })
}

/// A comparison of two versions, with the human note's line diff (FR-014).
pub fn compare(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
    id: &str,
    from: i64,
    to: i64,
) -> CommandResult {
    state.read_on(machine, |tx| {
        let found = find(tx, name)?;
        let diff = entry::diff(tx, &found, id, from, Some(to))?;
        let mut json = serde_json::to_value(diff).map_err(orcnotes_core::Error::from)?;
        json["human_note_diff"] = json!(note_history::human_note_diff(tx, &found, id, from, to)?);
        Ok(json!({ "diff": json }))
    })
}

/// A page of the workspace's activity feed (FR-011); for a linked one,
/// every part's, or the one a session is in.
pub fn activity(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
    session: Option<&str>,
    before: Option<&Before>,
) -> CommandResult {
    if let Some(group) = joined::group_of(state, machine, name)? {
        let shown = joined::shown(group, machine, name, session.is_none());
        let parts = joined::each(&shown, |tx, part| {
            let before = before.and_then(|before| before.of(&part.gid));
            let page = overview::activity(tx, &part.workspace, session, before)?;
            Ok(serde_json::to_value(page)?)
        })?;
        return Ok(joined::activity(parts, before));
    }
    let before = match before {
        Some(Before::Version(version)) => Some(*version),
        // A joined feed's, from before the workspace was unlinked: it starts
        // again from the newest.
        _ => None,
    };
    value(state.read_on(machine, |tx| {
        overview::activity(tx, &find(tx, name)?, session, before)
    })?)
}

/// A page of a session's log, newest first (FR-031).
pub fn session_log(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
    session: &str,
    before: Option<i64>,
) -> CommandResult {
    value(state.read_on(machine, |tx| {
        overview::session_log(tx, &find(tx, name)?, session, before)
    })?)
}

/// A session's Overview (the track `session-overview-harness`, FR-017):
/// from this machine's database, or from another machine's copy with the
/// global, harness, and machine instructions this machine holds that apply
/// on that machine (FR-020).
pub fn session_overview(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
    session: &str,
) -> CommandResult {
    let Some(machine) = machine else {
        return value(state.read(|tx| session_overview::read(tx, &find(tx, name)?, session))?);
    };
    let copy = state.read_on(Some(machine), |tx| {
        session_overview::read_copy(tx, &find(tx, name)?, session)
    })?;
    let harness = copy.session.harness.clone();
    let applies = state.read(|tx| instruction::applicable_on(tx, &harness, Some(machine)))?;
    value(copy.with_instructions(applies))
}

/// Every harness the app can name (FR-026): the built-in ones, this
/// machine's registrations and those it keeps, then those only another
/// machine's copy holds, one row per ID, named as this machine registered
/// it, or else as it was first registered anywhere (ADR 0026).
pub fn harnesses(state: &AppState) -> CommandResult {
    let mut listed = state.read(harness::list)?;
    // Each ID's earliest registration other than this machine's own.
    let mut earliest: Vec<(harness::Harness, String)> = Vec::new();
    let mut consider = |candidate: harness::Harness, added_at: String| match earliest
        .iter_mut()
        .find(|(held, _)| held.id == candidate.id)
    {
        Some(held) if added_at < held.1 => *held = (candidate, added_at),
        Some(_) => {}
        None => earliest.push((candidate, added_at)),
    };
    for (registered, added_at) in state.read(harness::registrations)? {
        if registered.machine.is_some() {
            consider(registered, added_at);
        }
    }
    let held = orcnotes::holders::Holdings::read(state.dir())?;
    for copy in &held.copies {
        // A copy from before registrations holds none.
        let Ok(mut store) = copy.open() else {
            continue;
        };
        let Ok(theirs) = store.read(harness::registrations) else {
            continue;
        };
        for (mut registered, added_at) in theirs {
            if registered.machine.is_none() {
                registered.machine = Some(MachineRef {
                    id: copy.machine.id.clone(),
                    name: copy.machine.name.clone(),
                });
            }
            consider(registered, added_at);
        }
    }
    for (registered, _) in earliest {
        match listed.iter_mut().find(|known| known.id == registered.id) {
            // Built-in harnesses and this machine's own keep their names.
            Some(known) if known.built_in || known.machine.is_none() => {}
            Some(known) => *known = registered,
            None => listed.push(registered),
        }
    }
    listed.sort_by_key(|harness| {
        (
            !harness.built_in,
            if harness.built_in {
                String::new()
            } else {
                harness.id.clone()
            },
        )
    });
    Ok(json!({ "harnesses": listed }))
}

/// The machine's instructions (FR-028).
pub fn machine_instructions(state: &AppState) -> CommandResult {
    value(state.read(instruction_read::machine_instructions)?)
}

/// A workspace's instructions and workflow reference (FR-029).
pub fn workspace_instructions(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
) -> CommandResult {
    value(state.read_on(machine, |tx| {
        instruction_read::workspace_instructions(tx, &find(tx, name)?)
    })?)
}

/// The setup prompt a person copies to an agent (FR-046), written by the
/// core. It only builds text: nothing is read, written, or run.
pub fn setup_prompt(options: &SetupArgs) -> CommandResult {
    let prompt =
        orcnotes_core::setup_prompt::setup_prompt(&orcnotes_core::setup_prompt::SetupOptions {
            harness: options.harness.clone(),
            harness_name: options.harness_name.clone(),
            repository: options.repository.clone(),
            session: options.session.clone(),
            repository_rule: options.repository_rule,
        })?;
    Ok(json!({ "prompt": prompt }))
}

/// The reference for a target (FR-016), built by the core.
pub fn build_reference(
    state: &AppState,
    machine: Option<&str>,
    target: &TargetArgs,
) -> CommandResult {
    let built = match target {
        TargetArgs::Workspace { workspace } => Reference::new(workspace, Target::Workspace),
        TargetArgs::Session { workspace, session } => {
            Reference::new(workspace, Target::Session(session.clone()))
        }
        TargetArgs::Entry { workspace, entry } => {
            Reference::new(workspace, Target::Entry(entry.clone()))
        }
        TargetArgs::HumanNote { workspace, entry } => {
            Reference::new(workspace, Target::HumanNote(entry.clone()))
        }
        TargetArgs::Version {
            workspace,
            entry,
            version,
        } => Reference::new(
            workspace,
            Target::Version {
                entry: entry.clone(),
                version: *version,
            },
        ),
        TargetArgs::Compare {
            workspace,
            entry,
            from,
            to,
        } => Reference::new(
            workspace,
            Target::Compare {
                entry: entry.clone(),
                from: *from,
                to: *to,
            },
        ),
        TargetArgs::View { workspace, filter } => {
            Reference::new(workspace, Target::View(filter.view()))
        }
        TargetArgs::Instruction {
            workspace,
            instruction,
        } => Reference::new(
            workspace.clone().unwrap_or_default(),
            Target::Instruction(instruction.clone()),
        ),
    };
    // It names the owning machine when the workspace is another machine's,
    // or when another machine holds one with the same name (sync-service
    // FR-027).
    let held = orcnotes::holders::Holdings::read(state.dir())?;
    let holder = match machine {
        Some(machine) => orcnotes::holders::Holder::Copy(state.copy(machine)?),
        None => orcnotes::holders::Holder::Here,
    };
    let qualifier = match &built.target {
        Target::Instruction(id) if built.workspace.is_empty() => {
            held.instruction_qualifier(&holder, id)?
        }
        _ if let Some(group) =
            orcnotes::group::Groups::read(&held)?.of(&holder, &built.workspace) =>
        {
            joined::machine_name(group, machine, &built.workspace)
        }
        _ => held.qualifier(&holder, &built.workspace)?,
    };
    let built = built.on(qualifier);
    // A reference always parses back to what it was built from, so one built
    // from bad input fails here: either it doesn't parse, or a part holding
    // `/` or `?` makes it read as another target.
    let text = built.to_string();
    if reference::parse(&text)? != built {
        return Err(CommandError::new(
            "INVALID_REFERENCE",
            format!("{text} reads as another target than the one it was built from"),
        ));
    }
    Ok(json!({ "reference": text }))
}

/// The search part of a view reference: its filters in ADR 0003's order.
fn view_search(workspace: &str, filter: ViewFilter) -> String {
    let text = Reference::new(workspace, Target::View(filter)).to_string();
    text.split_once('?')
        .map(|(_, query)| format!("?{query}"))
        .unwrap_or_default()
}

/// The app route a reference opens, after checking that what it names
/// exists (FR-017, ADR 0009). `written_on` is the machine, by its global ID,
/// whose text the reference is a link in, when that's another machine's.
pub fn resolve_reference(state: &AppState, text: &str, written_on: Option<&str>) -> CommandResult {
    let parsed = reference::parse(text)?;
    let held = orcnotes::holders::Holdings::read(state.dir())?;
    let mut located = match where_written(&held, &parsed, written_on)? {
        Some(located) => located,
        // The one resolver the CLI shares finds it here or in another
        // machine's read-only copy (sync-service FR-027, ADR 0009).
        None => held.resolve(&parsed)?,
    };
    // A shared workspace opens as one, whichever machine's part the reference
    // names, but for a session's, a parent's, or an entry's view, which is
    // that machine's (FR-064).
    let groups = orcnotes::group::Groups::read(&held)?;
    let group = match &parsed.target {
        Target::Workspace => groups.of(&located.holder, &parsed.workspace),
        Target::View(filter) if filter.session.is_none() && filter.parent.is_none() => {
            groups.of(&located.holder, &parsed.workspace)
        }
        _ => None,
    };
    if let Some(group) = group {
        joined::leave_out_parts(&mut located.elsewhere, group, &parsed.workspace);
        let route = group_route(group, &parsed.target)?;
        let notice = located.notice(&parsed);
        return Ok(json!({
            "route": route,
            "elsewhere": elsewhere(&parsed, &located, notice.is_some()),
            "notice": notice,
        }));
    }
    let notice = located.notice(&parsed);
    let (machine, prefix) = match &located.holder {
        orcnotes::holders::Holder::Here => (None, String::new()),
        orcnotes::holders::Holder::Copy(copy) => (
            Some(copy.machine.id.clone()),
            format!("/m/{}", copy.machine.id),
        ),
    };
    let route = state.read_on(machine.as_deref(), |tx| {
        if let Target::Instruction(_) = &parsed.target {
            let found = instruction_read::resolve(tx, &parsed)?;
            return Ok(if parsed.workspace.is_empty() {
                // The Instructions screen lists every machine's, so another
                // machine's is focused by its machine and ID (review round 1
                // of #139, M2).
                match &machine {
                    Some(id) => format!("/instructions?focus={id}:{}", found.id),
                    None => format!("/instructions?focus={}", found.id),
                }
            } else {
                format!(
                    "{prefix}/w/{}/instructions?focus={}",
                    parsed.workspace, found.id
                )
            });
        }
        let found = find(tx, &parsed.workspace)?;
        let base = format!("{prefix}/w/{}", found.name);
        Ok(match &parsed.target {
            Target::Workspace => base,
            Target::Session(name) => {
                let session = session::find(tx, &found, name)?;
                let search = view_search(
                    &found.name,
                    ViewFilter {
                        session: Some(session.name),
                        ..Default::default()
                    },
                );
                format!("{base}/list{search}")
            }
            Target::Entry(id) => format!("{base}/entry/{}", entry::get(tx, &found, id)?.id),
            Target::HumanNote(id) => {
                format!("{base}/entry/{}/human-note", entry::get(tx, &found, id)?.id)
            }
            Target::Version { entry: id, version } => {
                let shown = entry::show_version(tx, &found, id, *version)?;
                format!("{base}/entry/{}/version/{}", shown.entry, shown.version)
            }
            Target::Compare {
                entry: id,
                from,
                to,
            } => {
                entry::show_version(tx, &found, id, *from)?;
                let shown = entry::show_version(tx, &found, id, *to)?;
                format!("{base}/entry/{}/compare/{from}..{to}", shown.entry)
            }
            Target::View(filter) => {
                entry::validate_filter(tx, &found, &list_filter(filter))?;
                format!("{base}/list{}", view_search(&found.name, filter.clone()))
            }
            Target::Instruction(_) => unreachable!("resolved above"),
        })
    });
    let route = route.map_err(|error| naming_the_machine(error, &located.holder))?;
    let elsewhere = elsewhere(&parsed, &located, notice.is_some());
    Ok(json!({ "route": route, "notice": notice, "elsewhere": elsewhere }))
}

/// Where a link that names no machine opens from the text of the machine
/// `written_on`: in that machine's copy, when it holds the workspace, by a
/// former name too (ADR 0025, issue #325). `None` when the link names a
/// machine or no workspace, or the copy doesn't hold it, so the shared
/// resolver decides.
fn where_written(
    held: &orcnotes::holders::Holdings,
    parsed: &Reference,
    written_on: Option<&str>,
) -> CommandResult<Option<orcnotes::holders::Located>> {
    let names_only_a_workspace = parsed.machine.is_none() && !parsed.workspace.is_empty();
    let Some(writer) = written_on.filter(|_| names_only_a_workspace) else {
        return Ok(None);
    };
    let holding = held.copies_holding(&parsed.workspace)?;
    Ok(holding
        .into_iter()
        .find(|copy| copy.machine.id == writer)
        .map(|copy| orcnotes::holders::Located {
            holder: orcnotes::holders::Holder::Copy(copy),
            elsewhere: Vec::new(),
        }))
}

/// The refusal of a former name found in another machine's copy, naming that
/// machine, so the app opens the new name there: a reference that names no
/// machine would open this machine's own workspace of that name (issue #333).
fn naming_the_machine(
    mut refused: CommandError,
    holder: &orcnotes::holders::Holder,
) -> CommandError {
    if refused.code == orcnotes_core::ErrorCode::WorkspaceRenamed.as_str()
        && let Some(copy) = holder.copy()
        && let Some(details) = &mut refused.details
    {
        details["machine"] = json!(copy.machine.name);
    }
    refused
}

/// Each other machine that holds the same name, with the reference that
/// opens its own, for the notice's action (FR-030).
fn elsewhere(
    parsed: &Reference,
    located: &orcnotes::holders::Located,
    noticed: bool,
) -> Vec<Value> {
    if !noticed {
        return Vec::new();
    }
    located
        .elsewhere
        .iter()
        .map(|copy| {
            json!({
                "machine": copy.machine,
                "reference": parsed.clone().on(Some(&copy.machine.name)).to_string(),
            })
        })
        .collect()
}

/// A view reference's filters, as the core lists by them.
fn list_filter(filter: &ViewFilter) -> ListFilter {
    ListFilter {
        session: filter.session.clone(),
        workflow: filter.workflow.clone(),
        status: filter.status.clone(),
        group: filter.group,
        needs_human: filter.needs_human,
        parent: filter.parent.clone(),
        text: filter.text.clone(),
        all: filter.all,
        deleted: filter.deleted,
        finished_for: None,
    }
}

/// The route of a shared workspace's joined view, `target`: its first part's,
/// this machine's when it has one, once some part has what the view's
/// filters name.
fn group_route(group: &orcnotes::group::Group, target: &Target) -> CommandResult<String> {
    let first = &group.parts[0];
    let prefix = first
        .copy()
        .map(|copy| format!("/m/{}", copy.machine.id))
        .unwrap_or_default();
    let base = format!("{prefix}/w/{}", first.workspace.name);
    let Target::View(filter) = target else {
        return Ok(base);
    };
    joined::each(group, |tx, part| {
        entry::validate_filter(tx, &part.workspace, &list_filter(filter))
    })?;
    Ok(format!(
        "{base}/list{}",
        view_search(&first.workspace.name, filter.clone())
    ))
}

/// The app's, the CLI's, and the skill's versions, and the About details
/// (FR-021, FR-036).
pub fn app_versions(state: &AppState) -> CommandResult {
    value(versions::app_versions(state))
}

fn settings_path(state: &AppState) -> PathBuf {
    updates::settings_path(state.dir())
}

/// Whether this build can update, the shared update-check switch, and what
/// the last check found (FR-037).
pub fn update_status(state: &AppState) -> CommandResult {
    let mut status = value(updates::status(
        &settings_path(state),
        orcnotes_core::VERSION,
    )?)?;
    status["install"] = value(state.install().current())?;
    status["checking"] = json!(state.checks().running());
    Ok(status)
}

/// Turns the update-check switch the CLI and the app share on or off. It
/// writes only the settings file in the data folder, Orc Notes' own
/// management (ADR 0007). Where the app has no updater, on Linux, nothing
/// checks for updates, so it refuses and writes nothing, as `orcnotes update
/// checks` does (release-arch-linux FR-006).
pub fn set_update_check(state: &AppState, enabled: bool) -> CommandResult {
    crate::updater::refuse_without_updater(updates::DELIVERY)?;
    updates::set_check_for_updates(&settings_path(state), enabled)?;
    update_status(state)
}

/// Checks `source` for a newer release by hand (FR-037), unless the person
/// turned update checks off, and records what it found in the settings file
/// the CLI reads. It writes only that file, Orc Notes' own management
/// (ADR 0007).
pub fn check_for_updates_with(state: &AppState, source: &dyn ReleaseSource) -> CommandResult {
    check_for_updates_telling(state, source, &|_| {})
}

/// [`check_for_updates_with`], telling `tell` when the check starts and
/// ends. While another check is asking, it asks nothing and answers
/// `{outcome: "checking"}`: that check's end comes as its event.
pub fn check_for_updates_telling(
    state: &AppState,
    source: &dyn ReleaseSource,
    tell: &dyn Fn(CheckEvent),
) -> CommandResult {
    // Where the app has no updater, there's nothing to check
    // (release-arch-linux FR-006).
    crate::updater::refuse_without_updater(updates::DELIVERY)?;
    let path = settings_path(state);
    let check = match state.checks().begin() {
        Some(checking) => {
            let check = asking(checking, tell, || {
                updates::check_now(&path, source, orcnotes_core::VERSION, true)
            })?;
            value(check)?
        }
        None => json!({ "outcome": "checking" }),
    };
    Ok(json!({
        "check": check,
        "status": updates::status(&path, orcnotes_core::VERSION)?,
    }))
}

/// The app's automatic check at `now`: it asks `source` only while update
/// checks are on and no check ran in the last day (release-homebrew
/// FR-010), and records what it found in the settings file the CLI reads.
pub fn automatic_check_with(
    state: &AppState,
    source: &dyn ReleaseSource,
    now: time::OffsetDateTime,
) -> CommandResult {
    automatic_check_telling(state, source, now, &|_| {})
}

/// [`automatic_check_with`], telling `tell` when a check that asks starts
/// and ends. An hourly wake that finds nothing due tells nothing, and one
/// that finds a check by hand asking leaves the asking to it.
pub fn automatic_check_telling(
    state: &AppState,
    source: &dyn ReleaseSource,
    now: time::OffsetDateTime,
    tell: &dyn Fn(CheckEvent),
) -> CommandResult {
    let path = settings_path(state);
    let check = || updates::check(&path, source, orcnotes_core::VERSION, false, now);
    // Where the core refuses every check before it reads anything, it
    // answers alone.
    if updates::DELIVERY.no_updater_reason().is_some() || !updates::ENABLED {
        return value(check()?);
    }
    // Off and not due are answered from this one read, so they always agree
    // with the settings that decided not to ask.
    let settings = updates::read(&path)?;
    if !settings.check_for_updates {
        return value(updates::Check::Off);
    }
    if !updates::is_due(&settings, now) {
        return value(updates::Check::NotDue);
    }
    match state.checks().begin() {
        Some(checking) => value(asking(checking, tell, check)?),
        None => value(updates::Check::NotDue),
    }
}

/// Why a check ended without an answer: it stopped, as a panic does.
const CHECK_STOPPED: &str = "the check stopped before it finished";

/// A check that's asking: it frees the check, then tells that it ended,
/// however it ends, a panic included.
struct Asking<'a> {
    checking: Option<Checking<'a>>,
    tell: &'a dyn Fn(CheckEvent),
    /// Why it failed, once it has an answer: none when it found a release.
    ended: Option<Option<String>>,
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        drop(self.checking.take());
        let error = self
            .ended
            .take()
            .unwrap_or_else(|| Some(CHECK_STOPPED.to_owned()));
        (self.tell)(CheckEvent::Finished { error });
    }
}

/// Runs `check` while holding `checking`, telling `tell` it started, then,
/// once the check is free again, that it ended and how.
fn asking<'a>(
    checking: Checking<'a>,
    tell: &'a dyn Fn(CheckEvent),
    check: impl FnOnce() -> orcnotes_core::Result<updates::Check>,
) -> CommandResult<updates::Check> {
    tell(CheckEvent::Started);
    let mut asking = Asking {
        checking: Some(checking),
        tell,
        ended: None,
    };
    let checked = check().map_err(CommandError::from);
    asking.ended = Some(checked.as_ref().err().map(|error| error.message.clone()));
    drop(asking);
    checked
}

/// What the move from OR Notes did, from the record it left in the data
/// folder, or null when nothing moved (rename track FR-005). Only reads.
pub fn data_move_record(state: &AppState) -> CommandResult {
    let path = state.dir().join(orcnotes_core::data_move::MOVED_RECORD);
    match std::fs::read(&path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(error) => Err(CommandError::new("IO", error.to_string())),
    }
}

/// The platform the app runs on: `macos`, `linux`, `windows`, or `other`.
pub const PLATFORM: &str = if cfg!(target_os = "macos") {
    "macos"
} else if cfg!(target_os = "linux") {
    "linux"
} else if cfg!(windows) {
    "windows"
} else {
    "other"
};

/// The platform, for the front end's shortcuts and Settings
/// (release-arch-linux FR-007, FR-008; windows-release FR-008).
pub fn platform() -> Value {
    json!({ "platform": PLATFORM })
}

/// The close behaviour, and whether the window can be kept running now
/// (close-to-menu-bar FR-011). It writes nothing; a damaged file reads as
/// `ask`.
pub fn close_behaviour(state: &AppState, can_keep_running: bool) -> CommandResult {
    Ok(json!({
        "on_close": crate::close::read(state.dir()),
        "can_keep_running": can_keep_running,
    }))
}

/// Sets the close behaviour from Settings › General, writing only the app's
/// own `window.json` (close-to-menu-bar FR-009, FR-011). A value that names
/// no behaviour is refused and writes nothing.
pub fn set_close_behaviour(
    state: &AppState,
    on_close: &str,
    can_keep_running: bool,
) -> CommandResult {
    let behaviour = crate::close::CloseBehaviour::parse(on_close).ok_or_else(|| {
        CommandError::new(
            "INVALID_INPUT",
            format!("`{on_close}` isn't a close behaviour; use ask, keep_running, or quit."),
        )
    })?;
    crate::close::write(state.dir(), behaviour)
        .map_err(|error| CommandError::new("IO", error.to_string()))?;
    close_behaviour(state, can_keep_running)
}

/// Takes the close prompt's answer (close-to-menu-bar FR-005): with
/// `remember`, it stores the answer as the close behaviour first. A failed
/// write is logged and the window still closes as chosen, since the person
/// has answered; an answer that names no choice is refused.
pub fn answer_close(
    state: &AppState,
    choice: &str,
    remember: bool,
) -> CommandResult<crate::close::Choice> {
    let choice = crate::close::Choice::parse(choice).ok_or_else(|| {
        CommandError::new(
            "INVALID_INPUT",
            format!("`{choice}` isn't an answer to the close prompt; use keep_running or quit."),
        )
    })?;
    if remember && let Err(error) = crate::close::write(state.dir(), choice.behaviour()) {
        crate::applog::line(format!("couldn't remember the close choice: {error}"));
    }
    Ok(choice)
}

/// Shows the data folder in Finder (FR-036).
pub fn reveal_data_folder(state: &AppState) -> CommandResult {
    state.host().reveal(state.dir())?;
    Ok(Value::Null)
}

/// The copy in the skill folder with the ID `folder`, for a command that
/// changes it: refused in a development build that could reach the person's
/// own folders.
fn copy_to_change(state: &AppState, folder: &str) -> CommandResult<Place> {
    let Some(folder) = SkillFolder::with_id(folder) else {
        let ids = SkillFolder::ALL.map(SkillFolder::id).join(" or ");
        return Err(CommandError::new(
            "INVALID_INPUT",
            format!("a skill folder is {ids}, not '{folder}'"),
        ));
    };
    if let Some(reason) = state.host().skills_held() {
        let setup = if cfg!(windows) {
            isolation::SETUP_POWERSHELL
        } else {
            isolation::SETUP_SH
        };
        return Err(CommandError::new(
            "DEVELOPMENT_BUILD",
            format!(
                "this is a development build of Orc Notes, which changes your coding agents' skill only in a temporary home, and {reason}: quit it, run `{setup}`, then start it again from the same terminal (docs/development/desktop-app.md, \"Run it\")"
            ),
        ));
    }
    let path = folder.copy_path(&state.host().variables())?;
    Ok(Place::new(folder, path))
}

/// Installs the skill in `folder`, a skill folder's ID (FR-022,
/// harness-agent-skills FR-032), refusing to downgrade a newer copy.
pub fn skill_install(state: &AppState, folder: &str) -> CommandResult {
    let place = copy_to_change(state, folder)?;
    skill::install(&place)?;
    value(versions::skill_status(&place))
}

/// Updates the copy in `folder` to the app's version, refusing when there's
/// none to update.
pub fn skill_update(state: &AppState, folder: &str) -> CommandResult {
    let place = copy_to_change(state, folder)?;
    if !place.path.exists() {
        return Err(CommandError::new(
            "SKILL_MISSING",
            format!(
                "the skill isn't installed at {}; install it instead",
                place.path.display()
            ),
        ));
    }
    skill::install(&place)?;
    value(versions::skill_status(&place))
}

/// Removes the copy in `folder`, refusing a symbolic link or a missing copy.
pub fn skill_remove(state: &AppState, folder: &str) -> CommandResult {
    let place = copy_to_change(state, folder)?;
    skill::remove(&place)?;
    value(versions::skill_status(&place))
}

/// This machine's sync connection and what the app's sync worker knows:
/// the live stream's state and every machine's status (sync-service
/// FR-013). It reads the connection's files and the worker's state only,
/// and makes no request.
pub fn sync_status(state: &AppState) -> CommandResult {
    let files = orcnotes_core::sync::settings::Files::in_dir(state.dir());
    let settings = files.read()?;
    // What connecting would share and renumber, so Settings › Sync says so
    // first, and what it renumbered, once connected, read through the app's
    // read-only store. A database that isn't there, or isn't at this
    // schema, which connecting refuses, has none; a read that fails says
    // so rather than showing nothing.
    let readable = {
        let status = state.status()?;
        status.state != orcnotes_core::read_only::DatabaseState::Missing
            && status.schema_version == Some(orcnotes_core::schema::SCHEMA_VERSION)
    };
    let (preview, renumbered) = if !readable {
        (
            orcnotes_core::sync::snapshot::Preview::default(),
            Vec::new(),
        )
    } else if settings.connection.is_none() {
        // As `connection::preview` reads it, so Connect and share sends
        // exactly what the connect checks against.
        let service = orcnotes_core::sync::settings::paused_service(&settings);
        let preview = state.read(|tx| orcnotes_core::sync::snapshot::preview(tx, service))?;
        (preview, Vec::new())
    } else {
        let renumbered = state.read(orcnotes_core::instruction::renumbered)?;
        (
            orcnotes_core::sync::snapshot::Preview::default(),
            renumbered,
        )
    };
    // The operation this machine stopped at, which this build can't read,
    // read read-only (review round 1 of PR #240, M1).
    let update_required = if readable && settings.connection.is_some() {
        state.read(orcnotes::copies::update_required_in)?
    } else {
        None
    };
    // What keeps this machine's old changes on the service, while a full copy
    // could replace them (prune-old-work FR-006).
    let old_changes = match &settings.connection {
        Some(connection) if readable && connection.removed_at.is_none() => state
            .read(|tx| orcnotes_core::sync::full_copy::held_back(tx, connection))?
            .map(|held| held.json())
            .transpose()?,
        _ => None,
    };
    let live = state.sync().live();
    Ok(json!({
        "connected": settings.connection.is_some(),
        "connection": settings.connection,
        "last_disconnect": settings.last_disconnect,
        "stream": live.stream,
        "machines": live.machines,
        "service_version": live.service_version,
        "skew_seconds": live.skew_seconds,
        "stopped": live.stopped,
        "update_required": update_required,
        "old_changes": old_changes,
        "to_share": preview.workspaces,
        "to_share_machine": preview.machine,
        "to_renumber": preview.renumbered,
        "renumbered": renumbered,
    }))
}

/// Sync now (sync-service FR-024): sends everything this machine queued and
/// fetches and applies the other machines' operations at once, through the
/// same code as `orcnotes sync now`, and wakes a stream waiting to reconnect.
/// What it did, `{ sent, received, applied, waiting, seq, stopped, summary }`,
/// or why it couldn't.
pub fn sync_now(state: &AppState) -> CommandResult {
    // Sync now reads and writes the database, which would create or migrate
    // it: until the CLI has, it's refused as the worker waits, and a newer
    // database is refused with the app's advice, not the CLI's (issue #214).
    let status = state.status()?;
    if !crate::sync::at_the_apps_schema(&status) {
        return Err(CommandError::not_ready(&status));
    }
    let files = orcnotes_core::sync::settings::Files::in_dir(state.dir());
    let synced = orcnotes::sync_now::sync_now(&files, orcnotes_sync_client::INTERACTIVE)?;
    if let Some(why) = &synced.refused {
        crate::sync::log_kept_changes(why);
    }
    for why in &synced.kept_backups {
        crate::sync::log_kept_backup(why);
    }
    state.sync().reconnect_now();
    let mut value = serde_json::to_value(&synced).map_err(orcnotes_core::Error::from)?;
    value["summary"] = Value::String(synced.summary());
    Ok(value)
}

/// The other machines' work, read-only (sync-service FR-018): for each
/// machine whose copy this machine holds, its name, slot, and status as the
/// service last sent them, its workspaces with their sessions and entries,
/// its global and harness instructions and global friction policies, and,
/// when its copy stopped, why. Each copy is read through a read-only
/// connection; nothing here writes. A machine that isn't connected has none.
pub fn other_machines(state: &AppState) -> CommandResult {
    let live = state.sync().live();
    let stopped = orcnotes::copies::stopped(state.dir()).unwrap_or_default();
    let mut machines = Vec::new();
    let Ok(entries) = std::fs::read_dir(orcnotes::copies::copies_dir(state.dir())) else {
        return Ok(json!({ "machines": machines, "this_machine": this_machine(state) }));
    };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    dirs.sort();
    for dir in dirs {
        let Some(id) = dir
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        // A copy being rebuilt, or one that won't open or read mid-rebuild,
        // is left out of this read rather than failing it (sync-service
        // FR-026).
        let known = live.machines.iter().find(|machine| machine.id == id);
        // A copy being rebuilt is named as being rebuilt, with nothing read
        // from it until it's whole (review round 3 of #132, M1).
        if dir.join(orcnotes::copies::REBUILDING).exists() {
            machines.push(json!({
                "id": id,
                "name": known.map_or(id.as_str(), |machine| machine.name.as_str()),
                "slot": known.map(|machine| machine.slot),
                "status": known.map(|machine| machine.status.as_str()),
                "stopped": Value::Null,
                "rebuilding": true,
                "instructions": {"global": [], "harness": []},
                "friction_policies": [],
            }));
            continue;
        }
        let Ok(orcnotes_core::read_only::Opened::Ready(mut store)) =
            orcnotes_core::read_only::open(&dir)
        else {
            continue;
        };
        // Its workspaces open in the main views now (sync-service FR-030),
        // so this gives only what belongs to the machine.
        let Ok((mut instructions, friction_policies)) = store.read(|tx| {
            // Its global friction policies, which apply only on it (review A
            // M1 of PR #101): `all` for the policy of every kind.
            let policies: Vec<Value> = {
                let mut stmt = tx.prepare(
                    "SELECT IFNULL(kind, 'all'), mode, set_at FROM friction_policies
                      WHERE scope = 'global' ORDER BY IFNULL(kind, '')",
                )?;
                stmt.query_map([], |row| {
                    Ok(json!({
                        "kind": row.get::<_, String>(0)?,
                        "mode": row.get::<_, String>(1)?,
                        "set_at": row.get::<_, String>(2)?,
                    }))
                })?
                .collect::<rusqlite::Result<_>>()?
            };
            Ok((
                instruction_read::machine_instructions(tx)?.own_only(),
                policies,
            ))
        }) else {
            continue;
        };
        // Each reference names the machine, so it opens this copy's
        // instruction on every machine (FR-027).
        let name = known.map_or(id.as_str(), |machine| machine.name.as_str());
        for view in instructions.global.iter_mut().chain(
            instructions
                .harness
                .iter_mut()
                .flat_map(|h| h.instructions.iter_mut()),
        ) {
            view.reference = Reference::new("", Target::Instruction(view.instruction.id.clone()))
                .on(Some(name))
                .to_string();
        }
        machines.push(json!({
            "id": id,
            "name": known.map_or(id.as_str(), |machine| machine.name.as_str()),
            "slot": known.map(|machine| machine.slot),
            "status": known.map(|machine| machine.status.as_str()),
            "stopped": stopped.iter().find(|copy| copy.machine == id),
            "instructions": instructions,
            "friction_policies": friction_policies,
        }));
    }
    Ok(json!({ "machines": machines, "this_machine": this_machine(state) }))
}

/// This machine, once it has connected, so the Other machines page can say
/// an instruction is kept to it: as `{id, name}`, or null before it connects
/// or when the database can't be read.
fn this_machine(state: &AppState) -> Value {
    state
        .read(orcnotes_core::instruction::this_machine_named)
        .ok()
        .flatten()
        .map_or(Value::Null, |(id, name)| json!({ "id": id, "name": name }))
}

/// Connects this machine to the sync service at `url` with a connect token
/// from its web UI, through the same code as `orcnotes sync connect`, and
/// wakes the sync worker. `workspaces`, `machine`, and `renumber` are what
/// Settings › Sync showed connecting would share and renumber; a connect that would do
/// anything else is refused with `SYNC_SHARE_UNCONFIRMED`. While a
/// workspace's delete waits unsent, connecting to another service, or again
/// as a machine the service removed, is refused with `SYNC_DELETE_UNSENT`,
/// unless `abandon_deletes` names each such workspace, as the person typed
/// it in Settings › Sync's confirmation (workspace-delete FR-014). Besides
/// `sync.json` and `sync-token`, connecting writes the database once: each
/// workspace's snapshot, and the renumbering, after a backup (ADR 0007).
pub fn sync_connect(
    state: &AppState,
    url: &str,
    token: &str,
    workspaces: Vec<String>,
    machine: orcnotes_core::sync::snapshot::MachineShare,
    renumber: Vec<orcnotes_core::instruction::Renumbered>,
    abandon_deletes: &[String],
) -> CommandResult {
    // Connecting writes through the core's store, which would migrate an
    // older database; the app leaves that to the CLI (ADR 0007).
    writable(state, "connect")?;
    let files = orcnotes_core::sync::settings::Files::in_dir(state.dir());
    let shown = orcnotes_core::sync::snapshot::Preview {
        workspaces,
        machine,
        renumbered: renumber,
    };
    orcnotes_sync_client::connection::connect(
        &files,
        url,
        token,
        orcnotes_sync_client::connection::Share::Shown(shown),
        abandoning(&files, abandon_deletes)?,
    )?;
    state.sync().settings_changed(true);
    sync_status(state)
}

/// Disconnects this machine, as `orcnotes sync disconnect` does, and tells
/// the sync worker to drop its stream. `abandon_deletes` is as for
/// [`sync_connect`].
pub fn sync_disconnect(
    state: &AppState,
    reason: &str,
    abandon_deletes: &[String],
) -> CommandResult {
    let files = orcnotes_core::sync::settings::Files::in_dir(state.dir());
    orcnotes_sync_client::connection::disconnect(
        &files,
        reason,
        abandoning(&files, abandon_deletes)?,
    )?;
    state.sync().settings_changed(false);
    sync_status(state)
}

/// What `abandon_deletes`, the workspace names a person typed in Settings ›
/// Sync's confirmation, lets connecting or disconnecting drop: the unsent
/// deletes of exactly those workspaces, by global ID. With no names it
/// refuses (workspace-delete FR-014, FR-015).
fn abandoning(
    files: &orcnotes_core::sync::settings::Files,
    abandon_deletes: &[String],
) -> CommandResult<orcnotes_sync_client::connection::UnsentDeletes> {
    use orcnotes_sync_client::connection::{UnsentDeletes, unsent_deletes};
    if abandon_deletes.is_empty() {
        return Ok(UnsentDeletes::Refuse);
    }
    let gids = unsent_deletes(files)?
        .map(|unsent| {
            unsent
                .workspaces
                .into_iter()
                .zip(unsent.gids)
                .filter(|(name, _)| abandon_deletes.contains(name))
                .map(|(_, gid)| gid)
                .collect()
        })
        .unwrap_or_default();
    Ok(UnsentDeletes::Abandon(gids))
}

/// The database's status, when the core's read-write store may open it for
/// one write: not one the app can't read, and at the app's own schema, since
/// the store would migrate an older one, which the app leaves to the CLI
/// (ADR 0007). `doing` names the write for the refusal's advice.
fn writable(
    state: &AppState,
    doing: &str,
) -> CommandResult<orcnotes_core::read_only::DatabaseStatus> {
    let status = state.status()?;
    if matches!(
        status.state,
        orcnotes_core::read_only::DatabaseState::Newer
            | orcnotes_core::read_only::DatabaseState::Older
    ) {
        return Err(CommandError::not_ready(&status));
    }
    if status.state != orcnotes_core::read_only::DatabaseState::Missing
        && status.schema_version != Some(orcnotes_core::schema::SCHEMA_VERSION)
    {
        return Err(CommandError::new(
            "DATABASE_TOO_OLD",
            format!(
                "The database at {} uses an older schema; run any `orcnotes` command to upgrade it, then {doing}.",
                status.path.display()
            ),
        ));
    }
    Ok(status)
}

/// What deleting the workspace `workspace` would remove, as `orcnotes
/// workspace delete` shows before the person types its name, read through
/// the read-only store. It refuses what the delete would refuse here:
/// another machine's workspace (`WORKSPACE_ON_OTHER_MACHINE`), a shared one
/// on a machine the service removed (`SYNC_MACHINE_REMOVED`), and a copy
/// source (`WORKSPACE_COPY_SOURCE`) (workspace-delete FR-017). `shared`
/// says, for a shared workspace, the service it's erased from, null when
/// this machine is on none, and the other machines it's erased on, which
/// Settings › Workspaces shows; null for a workspace never shared. With
/// `machine`, it counts another machine's workspace from that machine's
/// read-only copy, for its row, which this machine never deletes. A linked
/// workspace is refused with `WORKSPACE_LINKED`, on any machine
/// (sync-service FR-064).
pub fn workspace_delete_preview(
    state: &AppState,
    machine: Option<&str>,
    workspace: &str,
) -> CommandResult {
    joined::refuse_delete(state, machine, workspace)?;
    if let Some(machine) = machine {
        let preview = state.read_on(Some(machine), |tx| {
            orcnotes_core::deletion::preview(tx, workspace)
        })?;
        let mut value = serde_json::to_value(preview)?;
        value["shared"] = Value::Null;
        return Ok(value);
    }
    let files = orcnotes_core::sync::settings::Files::in_dir(state.dir());
    let (preview, shared) = state.read(|tx| {
        Ok((
            orcnotes_core::deletion::preview_checked(tx, &files, workspace)?,
            orcnotes_core::deletion::shared_with(tx, &files, workspace)?,
        ))
    })?;
    let mut value = serde_json::to_value(preview)?;
    value["shared"] = serde_json::to_value(shared)?;
    Ok(value)
}

/// Deletes the workspace `workspace` through the same
/// `orcnotes_core::workspace::delete` as the CLI, operations included, once
/// `confirm`, the name the person typed, equals it; otherwise refuses with
/// `DELETE_NOT_CONFIRMED`. It opens the core's read-write store for this one
/// write and closes it after, refusing a database at an older or newer
/// schema rather than migrating it. The sync worker sends the operation at
/// its next keep-alive; `erasing` says the delete waits to be sent
/// (workspace-delete FR-017, FR-019).
pub fn workspace_delete(state: &AppState, workspace: &str, confirm: &str) -> CommandResult {
    if confirm != workspace {
        return Err(CommandError::from(
            orcnotes_core::Error::new(
                orcnotes_core::ErrorCode::DeleteNotConfirmed,
                format!("Not deleted: you typed '{confirm}', not '{workspace}'."),
            )
            .with_details(json!({"workspace": workspace, "typed": confirm})),
        ));
    }
    let status = writable(state, "delete the workspace")?;
    if status.state == orcnotes_core::read_only::DatabaseState::Missing {
        return Err(CommandError::from(orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::WorkspaceNotFound,
            format!("no workspace is named '{workspace}'"),
        )));
    }
    // A person unlinks a shared workspace before deleting it, so nobody takes
    // one part's delete for the whole group's (sync-service FR-064).
    joined::refuse_delete(state, None, workspace)?;
    let files = orcnotes_core::sync::settings::Files::in_dir(state.dir());
    let mut store = orcnotes_core::Store::open(state.dir())?;
    store.set_writer(orcnotes_core::sync::settings::writer(&files)?);
    let gid: Option<String> = store.read(|tx| {
        Ok(tx
            .query_row(
                "SELECT gid FROM workspaces WHERE name = ?1",
                [workspace],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    })?;
    let deleted = orcnotes_core::workspace::delete(&mut store, workspace)?;
    let erasing = match &gid {
        Some(gid) => orcnotes_core::sync::delete::unsent(store.connection())?.contains(gid),
        None => false,
    };
    drop(store);
    Ok(json!({"deleted": deleted, "erasing": erasing}))
}
