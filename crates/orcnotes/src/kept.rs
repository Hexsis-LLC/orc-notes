//! Other machines' global, harness, and machine instructions, kept in this
//! machine's database from their copies (sync-service phase 5, FR-033 to
//! FR-036). The CLI brings them up to date before it works out what's due,
//! only from a copy whose cursor moved since it last did; the app never
//! does (ADR 0007).

use crate::holders::Holdings;
use orcnotes_core::instruction;
use orcnotes_core::sync::scope::{Machine, Writer};
use orcnotes_core::{Result, Store};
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
        let copied = opened.read(|tx| instruction::own_for_others(tx))?;
        fresh.push((copy.machine.clone(), cursor, copied));
    }
    let this = (writer.this.gid.clone(), writer.this.name.clone());
    let listed: Vec<&str> = writer
        .known
        .iter()
        .chain(std::iter::once(&writer.this))
        .map(|machine| machine.gid.as_str())
        .collect();
    let (this_known, said, relisted) = store.read(|tx| {
        Ok((
            instruction::this_machine_named(tx)?.as_ref() == Some(&this),
            instruction::everywhere_said(tx)?,
            listing_changed(tx, &listed)?,
        ))
    })?;
    if fresh.is_empty() && this_known && said && !relisted {
        return Ok(Vec::new());
    }
    store.write(|tx| {
        let mut notices = Vec::new();
        instruction::record_this_machine(tx, &writer.this.gid, &writer.this.name)?;
        for (machine, cursor, copied) in &fresh {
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
            let kept = instruction::keep_from(tx, &named, copied)?;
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
        notices.extend(mark_unlisted(tx, &listed)?);
        if let Some(everywhere) = instruction::now_everywhere(tx)?
            && !everywhere.is_empty()
        {
            let listed: Vec<String> = everywhere
                .iter()
                .map(|found| format!("{} [{}] {}", found.id, found.layer_label(), found.text))
                .collect();
            notices.push(format!(
                "this machine's global and harness instructions now apply on every machine it syncs with: {}; to keep one to this machine, run `orcnotes instructions edit <id> --machine {}`",
                listed.join("; "),
                writer.this.name
            ));
        }
        Ok(notices)
    })
}

/// The `sync_state` key saying this machine has seen the sync service list
/// `machine`: only a machine once listed can be dropped from the list
/// (review round 2 of PR #142, M1).
fn seen_key(machine: &str) -> String {
    format!("listed_machine:{machine}")
}

/// One machine that owns instructions kept here.
struct Owner {
    gid: String,
    /// Whether the sync service lists it now.
    listed: bool,
    /// Whether this machine has seen the service list it.
    seen: bool,
    /// Whether its kept instructions are marked as not applying.
    marked: bool,
}

impl Owner {
    /// Whether it was listed once and has since dropped out of the list.
    fn removed(&self) -> bool {
        self.seen && !self.listed
    }
}

/// Each machine that owns instructions kept here.
fn owners(tx: &rusqlite::Transaction<'_>, listed: &[&str]) -> Result<Vec<Owner>> {
    let mut stmt = tx.prepare(
        "SELECT DISTINCT owner_machine,
                EXISTS (SELECT 1 FROM sync_state WHERE key = 'listed_machine:' || owner_machine),
                EXISTS (SELECT 1 FROM sync_state WHERE key = 'unlisted_owner:' || owner_machine)
           FROM instructions WHERE owner_machine IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, bool>(1)?,
            row.get::<_, bool>(2)?,
        ))
    })?;
    let mut all = Vec::new();
    for row in rows {
        let (gid, seen, marked) = row?;
        all.push(Owner {
            listed: listed.contains(&gid.as_str()),
            gid,
            seen,
            marked,
        });
    }
    Ok(all)
}

/// Whether a machine was listed for the first time, or dropped out of the
/// list or came back to it, since this machine last looked.
fn listing_changed(tx: &rusqlite::Transaction<'_>, listed: &[&str]) -> Result<bool> {
    let unseen: bool = listed.iter().any(|gid| {
        !tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM sync_state WHERE key = ?1)",
            [seen_key(gid)],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(false)
    });
    Ok(unseen
        || owners(tx, listed)?
            .iter()
            .any(|owner| owner.removed() != owner.marked))
}

/// Once the sync service no longer lists a machine it listed before, the
/// instructions kept from it stop applying here and stop being pending, with a notice, since
/// they can't be changed from here; listed again, they apply again (review
/// round 1 of #142, L4). Returns the notices.
fn mark_unlisted(tx: &rusqlite::Transaction<'_>, listed: &[&str]) -> Result<Vec<String>> {
    for gid in listed {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO NOTHING",
            rusqlite::params![seen_key(gid), orcnotes_core::clock::now()],
        )?;
    }
    let mut notices = Vec::new();
    for found in owners(tx, listed)? {
        let owner = found.gid.clone();
        let key = instruction::unlisted_key(&owner);
        // A machine never seen listed, as one that joined since the list was
        // last read, is new, not removed (review round 2 of PR #142, M1).
        if !found.removed() {
            if found.marked {
                tx.execute("DELETE FROM sync_state WHERE key = ?1", [&key])?;
            }
            continue;
        }
        if found.marked {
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
                "SELECT name FROM machines WHERE gid = ?1 ORDER BY id DESC LIMIT 1",
                [&owner],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| owner.clone());
        notices.push(format!(
            "the sync service no longer lists {name}, so the instructions kept from {name} no longer apply here and none of them is pending; `orcnotes instructions` lists them as not applied, and if {name} is added again and shares, they apply again"
        ));
    }
    Ok(notices)
}
