//! Harnesses (ADR 0026): the built-in ones, compiled in, and the ones an
//! agent registers with `orcnotes harness add <id> --name <display name>`,
//! kept in `harnesses` with this machine's own and those it keeps from
//! other machines' copies.
//!
//! A command an agent runs accepts a built-in or registered harness and
//! refuses any other with `HARNESS_UNKNOWN`, whose advice registers it. A
//! replay checks only that the ID is well formed: the machine that wrote
//! the operation checked that it was registered there. A replayed
//! registration skips the check that no other harness has its name, too,
//! and writes its row even for an ID this release builds in.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::machine::MachineRef;
use crate::renamed::{advised_span, code_span, flag};
use crate::sync::scope;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

/// T3 Code, which loads no skills of its own: it runs agents as Claude Code
/// or Codex.
pub const T3_CODE: &str = "t3-code";

/// The harnesses compiled in, by ID, with their display names.
pub const BUILT_IN: [(&str, &str); 5] = [
    ("claude-code", "Claude Code"),
    ("codex", "Codex"),
    ("antigravity", "Antigravity"),
    ("grok-build", "Grok Build"),
    (T3_CODE, "T3 Code"),
];

/// The longest harness ID and display name, in characters.
pub const MAX_LEN: usize = 64;

/// A harness this machine accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Harness {
    pub id: String,
    pub name: String,
    pub built_in: bool,
    /// The machine that registered it: `None` for a built-in harness or this
    /// machine's own registration.
    pub machine: Option<MachineRef>,
}

/// Whether `id` is one of [`BUILT_IN`].
pub fn is_built_in(id: &str) -> bool {
    BUILT_IN.iter().any(|(built_in, _)| *built_in == id)
}

/// The display names of the built-in harnesses `ids`, as a sentence lists them:
/// "Codex, Antigravity, and Grok Build". An ID that isn't built in stands for
/// itself.
pub fn names_of(ids: &[&str]) -> String {
    let names: Vec<&str> = ids
        .iter()
        .map(|id| {
            BUILT_IN
                .iter()
                .find(|(built_in, _)| built_in == id)
                .map_or(*id, |(_, name)| *name)
        })
        .collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [one, two] => format!("{one} and {two}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// Checks a harness ID's shape: lowercase letters and digits in groups
/// joined by single hyphens, at most [`MAX_LEN`] characters.
pub fn validate_id(text: &str) -> Result<()> {
    if well_formed(text) {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::InvalidName,
            format!(
                "'{text}' isn't a valid harness ID: use lowercase letters and digits joined by single hyphens, at most {MAX_LEN} characters"
            ),
        ))
    }
}

fn well_formed(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_LEN
        && text.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// The characters a shell reads inside double quotes, which a display name
/// leaves out: the setup prompt quotes it as `--name "<name>"`.
const SHELL_QUOTED: [char; 4] = ['"', '`', '$', '\\'];

/// Checks a display name: one line of 1 to [`MAX_LEN`] characters, with no
/// surrounding spaces and none of `"`, `` ` ``, `$`, or `\`.
pub fn validate_name(text: &str) -> Result<()> {
    let valid = !text.is_empty()
        && text.chars().count() <= MAX_LEN
        && text.trim() == text
        && !text.chars().any(char::is_control)
        && !text.contains(SHELL_QUOTED);
    if valid {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "'{text}' isn't a valid harness name: use one line of 1 to {MAX_LEN} characters with no surrounding spaces and none of \", `, $, or \\"
            ),
        ))
    }
}

/// Checks the harness a command names: on a replay only its shape
/// ([`validate_id`]), otherwise that it is built in or registered
/// ([`ensure_known`]).
pub fn check(conn: &Connection, id: &str) -> Result<()> {
    if scope::replaying() {
        validate_id(id)
    } else {
        ensure_known(conn, id)
    }
}

/// Refuses a harness that is neither built in nor registered with
/// `HARNESS_UNKNOWN`, listing the accepted IDs and saying how to register
/// it.
pub fn ensure_known(conn: &Connection, id: &str) -> Result<()> {
    if is_built_in(id) || registered(conn, id)? {
        return Ok(());
    }
    let accepted = accepted_ids(conn)?;
    let advice = if well_formed(id) {
        format!(
            "check it for a typo; if you run in a harness Orc Notes doesn't know yet, register it with {}",
            advised_span("orcnotes harness add {} --name <display name>", &[&id])
        )
    } else {
        format!(
            "check it for a typo; a harness ID is lowercase letters and digits joined by single hyphens, at most {MAX_LEN} characters, and `orcnotes harness add <id> --name <display name>` registers one"
        )
    };
    Err(Error::new(
        ErrorCode::HarnessUnknown,
        format!(
            "'{id}' isn't a harness Orc Notes knows; use one of {}, or {advice}",
            accepted.join(", ")
        ),
    )
    .with_details(json!({ "harnesses": accepted })))
}

fn registered(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM harnesses WHERE slug = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

/// Every harness ID this machine accepts: the built-in ones, then the
/// registered ones by ID.
pub fn accepted_ids(conn: &Connection) -> Result<Vec<String>> {
    Ok(list(conn)?.into_iter().map(|harness| harness.id).collect())
}

/// Every harness this machine accepts, one per ID: the built-in ones first,
/// then the registered ones by ID, each named as this machine registered it,
/// or else as it was first registered.
pub fn list(conn: &Connection) -> Result<Vec<Harness>> {
    let mut harnesses: Vec<Harness> = BUILT_IN
        .iter()
        .map(|(id, name)| Harness {
            id: (*id).to_owned(),
            name: (*name).to_owned(),
            built_in: true,
            machine: None,
        })
        .collect();
    let mut stmt = conn.prepare(&format!(
        "{SELECT} ORDER BY slug, owner_machine IS NOT NULL, added_at, id"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    for row in rows {
        let harness = row?;
        if !harnesses.iter().any(|known| known.id == harness.id) {
            harnesses.push(harness);
        }
    }
    Ok(harnesses)
}

/// Every registration this machine holds, its own and those it keeps, each
/// with when it was made: one row per registration, not per ID, by ID, this
/// machine's own first, then the earliest. The app merges them with other
/// machines' copies' (ADR 0026).
pub fn registrations(conn: &Connection) -> Result<Vec<(Harness, String)>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} ORDER BY slug, owner_machine IS NOT NULL, added_at, id"
    ))?;
    let rows = stmt.query_map([], |row| Ok((from_row(row)?, row.get(4)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The harness `id`, if this machine accepts it.
pub fn find(conn: &Connection, id: &str) -> Result<Option<Harness>> {
    Ok(list(conn)?.into_iter().find(|harness| harness.id == id))
}

/// The name people read for harness `id`: its display name, or the ID itself
/// when this machine doesn't hold it.
pub fn display_name(conn: &Connection, id: &str) -> Result<String> {
    Ok(find(conn, id)?.map_or_else(|| id.to_owned(), |harness| harness.name))
}

/// Registers harness `id` as `name` on this machine. A built-in ID, or one
/// held with the same name, is refused with a `NO_CHANGE` marked as a
/// repeat, so the CLI reports it as a success that changed nothing; one
/// held with another name, or a new ID with a name another accepted
/// harness has, ignoring case, is refused with `HARNESS_EXISTS`. A replay
/// doesn't check the name, and writes a built-in ID's row.
pub fn add(conn: &Connection, id: &str, name: &str) -> Result<Harness> {
    validate_id(id)?;
    validate_name(name)?;
    // A replayed built-in ID is one a later release built in after an
    // earlier one let the writer register it: refusing it would write no
    // row and stop the copy for good (issue #217). The row takes the
    // recorded gid and stays behind the built-in, which `list` and `find`
    // put first. The other refusals stay: a copy holds only its writer's
    // own registrations, which the writer itself refused to repeat, so a
    // replay meets them only in a copy that has diverged, where the unique
    // index would refuse the row anyway.
    let held = find(conn, id)?.filter(|held| !(held.built_in && scope::replaying()));
    if let Some(held) = held {
        if held.built_in || held.name == name {
            return Err(Error::new(
                ErrorCode::NoChange,
                format!(
                    "the harness {id} is already {}as {}",
                    if held.built_in {
                        "built in "
                    } else {
                        "registered "
                    },
                    held.name
                ),
            )
            .as_repeat());
        }
        let machine = held
            .machine
            .as_ref()
            .map_or_else(|| "this machine".to_owned(), |machine| machine.name.clone());
        return Err(Error::new(
            ErrorCode::HarnessExists,
            format!(
                "the harness {id} is already registered as {} on {machine}; use it with {}, or register another ID",
                held.name,
                code_span(&flag("harness", id))
            ),
        )
        .with_details(json!({
            "id": id,
            "name": held.name,
            "machine": held.machine,
        })));
    }
    // Two harnesses with one name would read alike in the app and in
    // every list (review round 1 of #205). A replay leaves it out, as it
    // leaves out whether an ID is known: the writer checked the name, and a
    // later release may build in a harness under a name an earlier one
    // let a machine register, which would stop that machine's copy for
    // good (review round 2).
    let taken = if scope::replaying() {
        None
    } else {
        list(conn)?
            .into_iter()
            .find(|held| held.name.to_lowercase() == name.to_lowercase())
    };
    if let Some(held) = taken {
        return Err(Error::new(
            ErrorCode::HarnessExists,
            format!(
                "the harness {} already has the name {}; use it with {}, or give {id} another name",
                held.id,
                held.name,
                code_span(&flag("harness", &held.id))
            ),
        )
        .with_details(json!({
            "id": held.id,
            "name": held.name,
            "machine": held.machine,
        })));
    }
    conn.execute(
        "INSERT INTO harnesses (slug, name, added_at) VALUES (?1, ?2, ?3)",
        params![id, name, clock::now()],
    )?;
    Ok(Harness {
        id: id.to_owned(),
        name: name.to_owned(),
        built_in: false,
        machine: None,
    })
}

const SELECT: &str = "SELECT slug, name, owner_machine,
    COALESCE((SELECT value FROM sync_state WHERE key = 'machine_name:' || harnesses.owner_machine),
             (SELECT name FROM machines WHERE machines.gid = harnesses.owner_machine ORDER BY machines.id DESC LIMIT 1),
             harnesses.owner_machine),
    added_at
    FROM harnesses";

fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Harness> {
    let owner: Option<String> = row.get(2)?;
    let owner_name: Option<String> = row.get(3)?;
    Ok(Harness {
        id: row.get(0)?,
        name: row.get(1)?,
        built_in: false,
        machine: owner.map(|id| MachineRef {
            name: owner_name.unwrap_or_else(|| id.clone()),
            id,
        }),
    })
}

/// A registration as a machine holds it: what another machine keeps from
/// that machine's copy (ADR 0026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub gid: String,
    pub id: String,
    pub name: String,
    pub added_at: String,
}

/// This machine's own registrations, which the others keep from its copy.
pub fn own_for_others(conn: &Connection) -> Result<Vec<Registration>> {
    let mut stmt = conn.prepare(
        "SELECT gid, slug, name, added_at FROM harnesses
          WHERE owner_machine IS NULL AND gid IS NOT NULL ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Registration {
            gid: row.get(0)?,
            id: row.get(1)?,
            name: row.get(2)?,
            added_at: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Keeps `registrations` from the machine `owner`'s copy, owned by it: a new
/// one is added, and one kept already, or one with an ID `owner` already
/// has here, is left as it is. Registrations are never removed, so a
/// machine the sync service no longer lists keeps its own. Returns how many
/// were added.
pub fn keep_from(conn: &Connection, owner: &str, registrations: &[Registration]) -> Result<usize> {
    let mut added = 0;
    for registration in registrations {
        added += conn.execute(
            "INSERT INTO harnesses (gid, slug, name, added_at, owner_machine)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT DO NOTHING",
            params![
                registration.gid,
                registration.id,
                registration.name,
                registration.added_at,
                owner
            ],
        )?;
    }
    Ok(added)
}
