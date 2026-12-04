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
    let (this_known, said) = store.read(|tx| {
        Ok((
            instruction::this_machine_named(tx)?.as_ref() == Some(&this),
            instruction::everywhere_said(tx)?,
        ))
    })?;
    if fresh.is_empty() && this_known && said {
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
