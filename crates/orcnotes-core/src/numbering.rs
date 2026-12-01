//! Short-ID numbers for entries (`e<N>`) and fog items (`f<N>`), per
//! workspace. A machine that isn't connected takes the workspace's next
//! number, as before; a connected one takes the next number above every one
//! it has seen that ends in its slot, so no two machines take the same short
//! ID, offline or not (ADR 0015). A replayed write takes the number its
//! operation recorded ([`crate::sync::scope`]).

use crate::error::Result;
use crate::sync::scope;
use rusqlite::{Connection, params};

/// What is numbered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numbered {
    Entry,
    Fog,
}

impl Numbered {
    fn table(self) -> &'static str {
        match self {
            Numbered::Entry => "entries",
            Numbered::Fog => "fog_items",
        }
    }

    fn counter(self) -> &'static str {
        match self {
            Numbered::Entry => "next_entry_number",
            Numbered::Fog => "next_fog_number",
        }
    }
}

/// The number for a new entry or fog item in workspace `workspace`, and
/// moves the workspace's counter past it.
pub fn next(conn: &Connection, workspace: i64, numbered: Numbered) -> Result<i64> {
    let (counter, highest): (i64, i64) = conn.query_row(
        &format!(
            "SELECT w.{counter}, IFNULL((SELECT MAX(number) FROM {table} WHERE workspace_id = w.id), 0)
             FROM workspaces w WHERE w.id = ?1",
            counter = numbered.counter(),
            table = numbered.table(),
        ),
        [workspace],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let number = scope::next_number(|slot| match slot {
        None if counter <= scope::NUMBER_CEILING => Ok(counter),
        None => scope::number_after(counter, None),
        Some(_) => scope::number_after(highest.max(counter - 1), slot),
    })?;
    conn.execute(
        &format!(
            "UPDATE workspaces SET {counter} = MAX({counter}, ?2) WHERE id = ?1",
            counter = numbered.counter()
        ),
        params![workspace, number.saturating_add(1)],
    )?;
    Ok(number)
}
