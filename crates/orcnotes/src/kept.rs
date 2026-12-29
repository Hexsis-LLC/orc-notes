//! Other machines' global, harness, and machine instructions, and their
//! registered harnesses, kept in this machine's database from their copies
//! (sync-service phase 5, FR-033 to FR-036; ADR 0026). The CLI brings them up to date before it works out what's due,
//! only from a copy whose cursor moved since it last did; the app never
//! does (ADR 0007).

use crate::holders::Holdings;
use orcnotes_core::renamed::advised_span;
use orcnotes_core::sync::scope::{Machine, Writer};
use orcnotes_core::{Result, Store};
use orcnotes_core::{harness, instruction};
use rusqlite::OptionalExtension;

/// The `sync_state` key, in a copy, of the last operation it applied.
const COPY_CURSOR: &str = "copy_cursor";

/// The `sync_state` key, here, of `machine`'s copy's cursor when its
/// instructions were last kept.
fn kept_at(machine: &str) -> String {
    format!("instructions_from:{machine}")
}

/// The `sync_state` key, here, of `machine`'s instruction IDs held back
/// because their numbers clash with this machine's (FR-035).
pub fn held_key(machine: &str) -> String {
    format!("instructions_held:{machine}")
}

fn state(conn: &rusqlite::Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?)
}

/// What this machine says when it keeps other machines' instructions: the
/// notices for its sessions, and, once, which of its own instructions now
/// apply on every machine.
pub fn keep(store: &mut Store, writer: &Writer) -> Result<Vec<String>> {
    let data = store
        .path()
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    let held = Holdings::read(&data)?;
    // Each copy whose cursor moved since its instructions were last kept.
    let mut fresh = Vec::new();
    for copy in &held.copies {
        let Ok(mut opened) = copy.open() else {
            continue;
        };
        let cursor = opened.read(|tx| state(tx, COPY_CURSOR))?;
        let last = store.read(|tx| state(tx, &kept_at(&copy.machine.id)))?;
        if cursor.is_none() || cursor == last {
            continue;
        }
        let copied = opened.read(instruction::own_for_others)?;
        // Its own registered harnesses, kept with its instructions (ADR
        // 0026); a copy from before schema 10 is read with none.
        let harnesses = opened.read(harness::own_for_others)?;
        // A machine the service no longer lists shows as its own copy names
        // it, not by its global ID; the name is for display only.
        let shown = if copy.listed {
            None
        } else {
            opened.read(|tx| state(tx, crate::copies::COPY_MACHINE_NAME))?
        };
        let mut machine = copy.machine.clone();
        if let Some(name) = &shown {
            machine.name = name.clone();
        }
        fresh.push((machine, cursor, copied, shown, harnesses));
    }
    let this = (writer.this.gid.clone(), writer.this.name.clone());
    let owning = store.read(owner_gids)?;
    let removed = removed_owners(&data, &owning)?;
    let (this_known, said, relisted) = store.read(|tx| {
        Ok((
            instruction::this_machine_named(tx)?.as_ref() == Some(&this),
            instruction::everywhere_said(tx)?,
            listing_changed(tx, &removed)?,
        ))
    })?;
    if fresh.is_empty() && this_known && said && !relisted {
        return Ok(Vec::new());
    }
    let is_listed =
        |gid: &str| writer.this.gid == gid || writer.known.iter().any(|machine| machine.gid == gid);
    // A listed machine's copy is kept last, so what it shares wins over an
    // unlisted one's.
    fresh.sort_by_key(|(machine, _, _, _, _)| is_listed(&machine.id));
    store.write(|tx| {
        let mut notices = Vec::new();
        instruction::record_this_machine(tx, &writer.this.gid, &writer.this.name)?;
        for (machine, cursor, copied, shown, harnesses) in &fresh {
            let key = instruction::display_key(&machine.id);
            match shown {
                Some(name) => {
                    tx.execute(
                        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                        rusqlite::params![key, name],
                    )?;
                }
                None => {
                    tx.execute("DELETE FROM sync_state WHERE key = ?1", [&key])?;
                }
            }
            // The machines the kept instructions are scoped to, by name.
            for scoped in copied.iter().filter_map(|copy| copy.scope_machine.as_ref()) {
                if let Some(known) = writer.known.iter().find(|known| &known.gid == scoped) {
                    orcnotes_core::machine::remember(tx, known)?;
                }
            }
            let named = writer
                .known
                .iter()
                .find(|known| known.gid == machine.id)
                .cloned()
                .unwrap_or_else(|| Machine {
                    gid: machine.id.clone(),
                    name: machine.name.clone(),
                    slot: 0,
                });
            // An instruction a listed machine owns here is never taken over
            // by an unlisted one's copy, as the old identity of a machine
            // added back (review round 3 of PR #142, N1).
            let copied: Vec<instruction::Copied> = if is_listed(&machine.id) {
                copied.clone()
            } else {
                let mut kept_rows = Vec::new();
                for row in copied {
                    let owner: Option<String> = tx
                        .query_row(
                            "SELECT owner_machine FROM instructions WHERE gid = ?1",
                            [&row.gid],
                            |found| found.get(0),
                        )
                        .optional()?
                        .flatten();
                    if !owner.as_deref().is_some_and(is_listed) {
                        kept_rows.push(row.clone());
                    }
                }
                kept_rows
            };
            let kept = instruction::keep_from(tx, &named, &copied, is_listed(&machine.id))?;
            harness::keep_from(tx, &machine.id, harnesses)?;
            notices.extend(kept.notices);
            for (key, value) in [
                (kept_at(&machine.id), cursor.clone().unwrap_or_default()),
                (held_key(&machine.id), serde_json::to_string(&kept.held)?),
            ] {
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    rusqlite::params![key, value],
                )?;
            }
        }
        // Judged after keeping, so an owner first kept now is judged too.
        let removed = removed_owners(&data, &owner_gids(tx)?)?;
        notices.extend(mark_unlisted(tx, &removed)?);
        if let Some(everywhere) = instruction::now_everywhere(tx)?
            && !everywhere.is_empty()
        {
            let listed: Vec<String> = everywhere
                .iter()
                .map(|found| format!("{} [{}] {}", found.id, found.layer_label(), found.text))
                .collect();
            notices.push(format!(
                "this machine's global and harness instructions now apply on every machine it syncs with: {}; to keep one to this machine, run {}",
                listed.join("; "),
                advised_span("orcnotes instructions edit <id> --machine {}", &[&writer.this.name]),
            ));
        }
        Ok(notices)
    })
}

/// Every machine that owns instructions kept here.
pub fn owner_gids(conn: &rusqlite::Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT owner_machine FROM instructions WHERE owner_machine IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Which of `owners` the sync service removed, as the data folder `data`
/// last heard: its list of machines doesn't name the owner, and was read at
/// or after the newest operation the owner's copy here applied. A machine
/// that joined since the list was read has newer operations, so it's never
/// taken for removed; a list from before 0.5.1, with no `machines_seq`,
/// judges nothing until the next hello (review round 3 of PR #142, N1).
pub fn removed_owners(data: &std::path::Path, owners: &[String]) -> Result<Vec<String>> {
    let Some(connection) = orcnotes_core::sync::settings::Files::in_dir(data)
        .read()
        .ok()
        .and_then(|settings| settings.connection)
    else {
        return Ok(Vec::new());
    };
    let Some(read_at) = connection.machines_seq else {
        return Ok(Vec::new());
    };
    let mut removed = Vec::new();
    for owner in owners {
        let listed = connection.machine.id == *owner
            || connection
                .machines
                .iter()
                .any(|machine| &machine.id == owner);
        if listed {
            continue;
        }
        let dir = crate::copies::copy_dir(data, owner);
        if dir.join(crate::copies::REBUILDING).exists() {
            continue;
        }
        let Ok(orcnotes_core::read_only::Opened::Ready(mut copy)) =
            orcnotes_core::read_only::open(&dir)
        else {
            continue;
        };
        let newest: Option<i64> =
            copy.read(|tx| Ok(state(tx, COPY_CURSOR)?.and_then(|value| value.parse().ok())))?;
        if newest.is_some_and(|newest| newest <= read_at) {
            removed.push(owner.clone());
        }
    }
    Ok(removed)
}

/// Whether an owner's judgement changed since this machine last marked it.
fn listing_changed(tx: &rusqlite::Connection, removed: &[String]) -> Result<bool> {
    for owner in owner_gids(tx)? {
        let marked = state(tx, &instruction::unlisted_key(&owner))?.is_some();
        if marked != removed.contains(&owner) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Once the sync service removed a machine ([`removed_owners`]), the
/// instructions kept from it stop applying here and stop being pending, with a notice, since
/// they can't be changed from here; listed again, they apply again (review
/// round 1 of #142, L4). Returns the notices.
fn mark_unlisted(tx: &rusqlite::Connection, removed: &[String]) -> Result<Vec<String>> {
    let mut notices = Vec::new();
    for owner in owner_gids(tx)? {
        let key = instruction::unlisted_key(&owner);
        let marked = state(tx, &key)?.is_some();
        if !removed.contains(&owner) {
            if marked {
                tx.execute("DELETE FROM sync_state WHERE key = ?1", [&key])?;
            }
            continue;
        }
        if marked {
            continue;
        }
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
            rusqlite::params![key, orcnotes_core::clock::now()],
        )?;
        tx.execute(
            "DELETE FROM pending_instructions WHERE instruction_id IN
                 (SELECT id FROM instructions WHERE owner_machine = ?1)",
            [&owner],
        )?;
        let name: String = tx
            .query_row(
                "SELECT COALESCE((SELECT value FROM sync_state WHERE key = 'machine_name:' || ?1),
                        (SELECT name FROM machines WHERE gid = ?1 ORDER BY id DESC LIMIT 1))",
                [&owner],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| owner.clone());
        notices.push(format!(
            "the sync service no longer lists {name}, so the instructions kept from {name} no longer apply here and none of them is pending; {} lists them as not applied, and if {name} is added again and shares, they apply again",
            advised_span("orcnotes instructions list", &[])
        ));
    }
    Ok(notices)
}
