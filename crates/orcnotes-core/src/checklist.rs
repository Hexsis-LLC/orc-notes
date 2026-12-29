//! An entry's **Checklist**: the items it must get through before it
//! finishes, such as the checks in a plan, each ticked with evidence of what
//! was run or seen, or waived with a reason (retro-findings FR-010 to
//! FR-019, ADR 0021).
//!
//! The items live in `entry_checklist_items` and are part of the entry's
//! version snapshot, so every change writes a version naming `checklist`.
//! An entry can't finish while one is open ([`ensure_none_open`], in the
//! shared finish checks).

use crate::clock;
use crate::entry::{self, Entry};
use crate::error::{Error, ErrorCode, Result};
use crate::next_step;
use crate::renamed::{advised_span, flag, flag_for_listed, shell_word};
use crate::session::Session;
use crate::types::{Reason, StatusGroup};
use crate::version::{self, VersionNote, entry_id};
use crate::workspace::Workspace;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The longest item text, in characters.
pub const MAX_LEN: usize = 300;

/// Where an item stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Open,
    Ticked,
    Waived,
}

impl ItemState {
    /// The stored and JSON form.
    pub fn as_str(self) -> &'static str {
        match self {
            ItemState::Open => "open",
            ItemState::Ticked => "ticked",
            ItemState::Waived => "waived",
        }
    }

    fn parse(text: &str) -> ItemState {
        match text {
            "ticked" => ItemState::Ticked,
            "waived" => ItemState::Waived,
            _ => ItemState::Open,
        }
    }
}

/// One checklist item, as `entry show` and an entry version give it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub number: i64,
    pub text: String,
    pub state: ItemState,
    /// What was run or seen, for a ticked item.
    pub evidence: Option<String>,
    /// Why it was waived, for a waived item.
    pub reason: Option<String>,
    pub added_at: String,
    pub settled_at: Option<String>,
}

/// How many of an entry's items are in each state, as `entry list` gives
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ChecklistCounts {
    pub open: i64,
    pub ticked: i64,
    pub waived: i64,
}

/// The entry's items, in number order.
pub fn items(conn: &Connection, entry_row: i64) -> Result<Vec<ChecklistItem>> {
    let mut stmt = conn.prepare_cached(
        "SELECT number, text, state, evidence, reason, added_at, settled_at
           FROM entry_checklist_items WHERE entry_id = ?1 ORDER BY number",
    )?;
    let items = stmt
        .query_map([entry_row], |row| {
            let state: String = row.get(2)?;
            Ok(ChecklistItem {
                number: row.get(0)?,
                text: row.get(1)?,
                state: ItemState::parse(&state),
                evidence: row.get(3)?,
                reason: row.get(4)?,
                added_at: row.get(5)?,
                settled_at: row.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(items)
}

/// The entry's counts by state, or `None` for an entry with no items.
pub fn counts(conn: &Connection, entry_row: i64) -> Result<Option<ChecklistCounts>> {
    let (total, open, ticked, waived): (i64, i64, i64, i64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(state = 'open'), 0), COALESCE(SUM(state = 'ticked'), 0),
                COALESCE(SUM(state = 'waived'), 0)
           FROM entry_checklist_items WHERE entry_id = ?1",
        [entry_row],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    Ok((total > 0).then_some(ChecklistCounts {
        open,
        ticked,
        waived,
    }))
}

/// The items `text` holds, one per non-blank line, as `--from-file` reads
/// them.
pub fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

/// Refuses item text that is blank, longer than [`MAX_LEN`] characters,
/// or holds a control character, naming the item by its place.
fn validate(text: &str, place: usize) -> Result<()> {
    let valid = !text.trim().is_empty()
        && text.chars().count() <= MAX_LEN
        && !text.chars().any(char::is_control);
    if valid {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::InvalidInput,
        format!(
            "checklist item {place} ({text:?}) isn't valid: use 1 to {MAX_LEN} characters of text on one line, with no control character"
        ),
    )
    .with_details(json!({"item": place, "text": text})))
}

/// The live, unfinished entry of the acting session a checklist write is
/// about, after the checks every write to an entry runs: it must belong to
/// the acting session, and have a next step and not drift.
fn subject(conn: &Connection, workspace: &Workspace, acting: &Session, id: &str) -> Result<Entry> {
    let entry = entry::get_live(conn, workspace, id)?;
    entry::ensure_in_acting_session(conn, &entry, acting)?;
    if entry.status_group == StatusGroup::Done {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{id} is finished in '{status}', so its checklist can't change; reopen it first with {}",
                advised_span(
                    "orcnotes entry reopen {} --reason <text> {+} --session {}",
                    &[&entry.id, &next_step::FLAGS, &acting.name],
                ),
                id = entry.id,
                status = entry.status,
            ),
        )
        .with_details(json!({"entry": entry.id, "status": entry.status})));
    }
    next_step::ensure_current(conn, &[entry.row])?;
    Ok(entry)
}

/// Adds `texts` as new open items of the entry `id`, numbered after its
/// highest item, in one version.
pub fn add(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    texts: &[String],
) -> Result<Entry> {
    if texts.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "give at least one checklist item; the file held none",
        ));
    }
    for (index, text) in texts.iter().enumerate() {
        validate(text, index + 1)?;
    }
    let entry = subject(conn, workspace, acting, id)?;
    let highest: i64 = conn.query_row(
        "SELECT COALESCE(MAX(number), 0) FROM entry_checklist_items WHERE entry_id = ?1",
        [entry.row],
        |row| row.get(0),
    )?;
    let now = clock::now();
    for (offset, text) in texts.iter().enumerate() {
        conn.execute(
            "INSERT INTO entry_checklist_items (entry_id, number, text, state, added_at, added_session_id)
             VALUES (?1, ?2, ?3, 'open', ?4, ?5)",
            params![entry.row, highest + 1 + offset as i64, text, now, acting.id],
        )?;
    }
    version::write_entry_version(conn, entry.row, acting.id, VersionNote::default())?;
    entry::load(conn, entry.row)
}

/// Ticks the open item `number` of the entry `id`, keeping `evidence`, what
/// was run or seen, as the version's reason.
pub fn tick(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    number: i64,
    evidence: &Reason,
) -> Result<Entry> {
    let entry = subject(conn, workspace, acting, id)?;
    ensure_open(conn, &entry, &[number])?;
    conn.execute(
        "UPDATE entry_checklist_items
            SET state = 'ticked', evidence = ?3, settled_at = ?4, settled_session_id = ?5
          WHERE entry_id = ?1 AND number = ?2",
        params![
            entry.row,
            number,
            evidence.as_str(),
            clock::now(),
            acting.id
        ],
    )?;
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        VersionNote {
            reason: Some(evidence.as_str()),
            also_changed: &[],
        },
    )?;
    entry::load(conn, entry.row)
}

/// Waives the open items `numbers` of the entry `id` with one `reason`.
pub fn waive(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    numbers: &[i64],
    reason: &Reason,
) -> Result<Entry> {
    let entry = subject(conn, workspace, acting, id)?;
    let mut seen = std::collections::BTreeSet::new();
    if let Some(repeated) = numbers.iter().find(|number| !seen.insert(**number)) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!("item {repeated} is named twice; name each item once"),
        )
        .with_details(json!({"entry": entry.id, "item": repeated})));
    }
    ensure_open(conn, &entry, numbers)?;
    let now = clock::now();
    for number in numbers {
        conn.execute(
            "UPDATE entry_checklist_items
                SET state = 'waived', reason = ?3, settled_at = ?4, settled_session_id = ?5
              WHERE entry_id = ?1 AND number = ?2",
            params![entry.row, number, reason.as_str(), now, acting.id],
        )?;
    }
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        VersionNote {
            reason: Some(reason.as_str()),
            also_changed: &[],
        },
    )?;
    entry::load(conn, entry.row)
}

/// Refuses naming an item the entry doesn't have, with
/// `CHECKLIST_ITEM_NOT_FOUND`, then one that isn't open, with
/// `CHECKLIST_ITEM_NOT_OPEN`, each listing every such item.
fn ensure_open(conn: &Connection, entry: &Entry, numbers: &[i64]) -> Result<()> {
    let all = items(conn, entry.row)?;
    let missing: Vec<i64> = numbers
        .iter()
        .copied()
        .filter(|number| !all.iter().any(|item| item.number == *number))
        .collect();
    if !missing.is_empty() {
        let highest = all.last().map(|item| item.number).unwrap_or(0);
        return Err(Error::new(
            ErrorCode::ChecklistItemNotFound,
            format!(
                "{} has no checklist item {}; its items are numbered 1 to {highest}: read them with {}",
                entry.id,
                join(&missing),
                advised_span("orcnotes entry show {}", &[&entry.id]),
            ),
        )
        .with_details(json!({"entry": entry.id, "items": missing})));
    }
    let settled: Vec<&ChecklistItem> = all
        .iter()
        .filter(|item| numbers.contains(&item.number) && item.state != ItemState::Open)
        .collect();
    if !settled.is_empty() {
        let states: std::collections::BTreeSet<&str> =
            settled.iter().map(|item| item.state.as_str()).collect();
        let states = states.into_iter().collect::<Vec<_>>().join(" or ");
        return Err(Error::new(
            ErrorCode::ChecklistItemNotOpen,
            format!(
                "{}'s checklist item {} is already {}, so nothing was recorded; name only open items, which {} lists",
                entry.id,
                join(&settled.iter().map(|item| item.number).collect::<Vec<_>>()),
                states,
                advised_span("orcnotes entry show {}", &[&entry.id]),
            ),
        )
        .with_details(json!({
            "entry": entry.id,
            "items": settled
                .iter()
                .map(|item| json!({"number": item.number, "state": item.state}))
                .collect::<Vec<_>>(),
        })));
    }
    Ok(())
}

fn join(numbers: &[i64]) -> String {
    numbers
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// One entry's open items: its ID, its session, and each item's number and
/// text.
type OpenItems = (String, String, Vec<(i64, String)>);

/// The open items of each live entry among `rows` in a done-group status,
/// by entry: what [`ensure_none_open`] refuses.
fn open_on_finished(conn: &Connection, rows: &[i64]) -> Result<Vec<OpenItems>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare_cached(
        "SELECT e.number, s.name, c.number, c.text
           FROM entry_checklist_items c
           JOIN entries e ON e.id = c.entry_id
           JOIN statuses st ON st.id = e.status_id
           JOIN sessions s ON s.id = e.session_id
          WHERE e.id IN (SELECT value FROM json_each(?1))
            AND e.deleted_at IS NULL AND st.status_group = 'done' AND c.state = 'open'
          ORDER BY e.number, c.number",
    )?;
    let rows: Vec<(i64, String, i64, String)> = stmt
        .query_map([serde_json::to_string(rows)?], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut grouped: Vec<OpenItems> = Vec::new();
    for (number, session, item, text) in rows {
        let id = entry_id(number);
        match grouped.last_mut() {
            Some((last, _, items)) if *last == id => items.push((item, text)),
            _ => grouped.push((id, session, vec![(item, text)])),
        }
    }
    Ok(grouped)
}

/// Refuses a change that would finish an entry among `rows` while it has an
/// open checklist item, with `CHECKLIST_OPEN`: one entry's items under
/// `details.items`, several entries under `details.entries`, and the tick
/// and waive commands that settle them. Part of the shared finish checks,
/// run after the change, on every path that can finish an entry.
pub(crate) fn ensure_none_open(conn: &Connection, rows: &[i64]) -> Result<()> {
    let open = open_on_finished(conn, rows)?;
    let advice = |id: &str, session: &str| {
        format!(
            "tick each with what you ran or saw ({}) or waive it ({})",
            advised_span(
                "orcnotes entry checklist tick {+} <n> --evidence <text> {+}",
                &[&id, &session]
            ),
            advised_span(
                "orcnotes entry checklist waive {+} <n>... --reason <text> {+}",
                &[&id, &session]
            )
        )
    };
    let items_json = |items: &[(i64, String)]| {
        items
            .iter()
            .map(|(number, text)| json!({"number": number, "text": text}))
            .collect::<Vec<_>>()
    };
    let sessions = open.iter().map(|(_, session, _)| session.as_str());
    match open.as_slice() {
        [] => Ok(()),
        [(id, session, items)] => Err(Error::new(
            ErrorCode::ChecklistOpen,
            format!(
                "{id} can't finish while its checklist has open items ({}): {}, then finish it",
                items
                    .iter()
                    .map(|(number, text)| format!("{number}. {text}"))
                    .collect::<Vec<_>>()
                    .join("; "),
                advice(&shell_word(id), &flag("session", session))
            ),
        )
        .with_details(json!({"entry": id, "items": items_json(items)}))),
        several => Err(Error::new(
            ErrorCode::ChecklistOpen,
            format!(
                "{} can't finish while their checklists have open items; for each, {}",
                several
                    .iter()
                    .map(|(id, _, items)| format!("{id} ({} open)", items.len()))
                    .collect::<Vec<_>>()
                    .join(", "),
                advice("<entry>", &flag_for_listed("session", "<session>", sessions))
            ),
        )
        .with_details(json!({
            "entries": several
                .iter()
                .map(|(id, session, items)| json!({"id": id, "session": session, "items": items_json(items)}))
                .collect::<Vec<_>>(),
        }))),
    }
}
