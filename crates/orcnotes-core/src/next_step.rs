//! Next steps: the one short thing that moves an unfinished entry on, and
//! who takes it (spec FR-007 to FR-013, ADR 0010).
//!
//! Every way an entry becomes or stays unfinished through a change of its own
//! gives it a next step, and a finished entry has none: [`clear_if_finished`]
//! runs inside [`crate::version::write_version_with`], which every entry
//! change goes through, so finishing clears it on every path, workflow-level
//! changes included. Every change of the next step, clearing included, sets
//! `next_step_changed_at` and `next_step_log_mark`.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::renamed::{advised, advised_for_listed, code_span, flag_for_listed, shell_word};
use crate::version::entry_id;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt;
use std::str::FromStr;

/// The longest next step, in characters.
pub const MAX_LEN: usize = 200;

/// The flags that give a next step, as refusal advice shows them.
pub const FLAGS: &str = "--next-step <text> --next-by <owner>";

/// Who takes a next step. The set is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextBy {
    Agent,
    Subagent,
    Human,
}

impl NextBy {
    pub const ALL: [NextBy; 3] = [NextBy::Agent, NextBy::Subagent, NextBy::Human];

    /// The stored and JSON form: `agent`, `subagent`, or `human`.
    pub fn as_str(self) -> &'static str {
        match self {
            NextBy::Agent => "agent",
            NextBy::Subagent => "subagent",
            NextBy::Human => "human",
        }
    }

    pub(crate) fn names() -> Vec<&'static str> {
        NextBy::ALL.iter().map(|by| by.as_str()).collect()
    }
}

impl fmt::Display for NextBy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NextBy {
    type Err = Error;

    /// Parses an owner, refusing anything outside the closed set with
    /// `INVALID_INPUT`.
    fn from_str(text: &str) -> Result<Self> {
        NextBy::ALL
            .into_iter()
            .find(|by| by.as_str() == text)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "'{text}' isn't who takes a next step; use one of {}",
                        NextBy::names().join(", ")
                    ),
                )
                .with_details(json!({"next_by": text, "owners": NextBy::names()}))
            })
    }
}

/// A valid next step and who takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextStep {
    text: String,
    by: NextBy,
    /// The machine it runs on, by name, when `--runs-on` named one
    /// (sync-service FR-014).
    runs_on: Option<String>,
}

impl NextStep {
    /// Accepts `text` taken by `by`, refusing with `INVALID_INPUT`, naming
    /// the rule, text that is blank, longer than [`MAX_LEN`] characters, or
    /// holds a line break or other control character, and an owner outside
    /// `agent`, `subagent`, `human` (spec FR-007).
    pub fn new(text: &str, by: &str) -> Result<NextStep> {
        let valid = !text.trim().is_empty()
            && text.chars().count() <= MAX_LEN
            && !text.chars().any(char::is_control);
        if !valid {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{text:?} isn't a valid next step: use 1 to {MAX_LEN} characters of text on one line, with no line break or control character"
                ),
            )
            .with_details(json!({"next_step": text})));
        }
        Ok(NextStep {
            text: text.to_owned(),
            by: by.parse()?,
            runs_on: None,
        })
    }

    /// The same next step, run on the machine `runs_on` names; written, the
    /// name must be a machine this one knows (`MACHINE_UNKNOWN`).
    pub fn runs_on(mut self, runs_on: Option<&str>) -> NextStep {
        self.runs_on = runs_on.map(str::to_owned);
        self
    }

    /// The machine it runs on, by name, if one was named.
    pub fn machine(&self) -> Option<&str> {
        self.runs_on.as_deref()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn by(&self) -> NextBy {
        self.by
    }
}

/// An entry's stored next step and owner, or `None` when it has none.
pub(crate) fn current(conn: &Connection, row: i64) -> Result<Option<(String, NextBy)>> {
    let stored: Option<(String, String)> = conn
        .query_row(
            "SELECT next_step, next_by FROM entries WHERE id = ?1 AND next_step IS NOT NULL",
            [row],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    stored.map(|(text, by)| Ok((text, by.parse()?))).transpose()
}

/// Whether `next` is the next step the entry already has, on the same
/// machine.
pub(crate) fn is_current(conn: &Connection, row: i64, next: &NextStep) -> Result<bool> {
    let runs_on: Option<String> = conn.query_row(
        "SELECT (SELECT m.name FROM machines m WHERE m.id = e.runs_on) FROM entries e WHERE e.id = ?1",
        [row],
        |r| r.get(0),
    )?;
    let same_machine = match (&runs_on, &next.runs_on) {
        (None, None) => true,
        (Some(stored), Some(named)) => stored.eq_ignore_ascii_case(named),
        _ => false,
    };
    Ok(same_machine
        && current(conn, row)?.is_some_and(|(text, by)| text == next.text && by == next.by))
}

/// Writes `next` as the entry's next step, or clears it for `None`, setting
/// when it changed and the highest log line row in the database, which drift
/// counts from (ADR 0010).
pub(crate) fn write(conn: &Connection, row: i64, next: Option<&NextStep>) -> Result<()> {
    let runs_on = next
        .map(|next| machine_row(conn, next))
        .transpose()?
        .flatten();
    conn.execute(
        "UPDATE entries SET next_step = ?2, next_by = ?3, next_step_changed_at = ?4,
                next_step_log_mark = (SELECT MAX(id) FROM log_lines), runs_on = ?5
          WHERE id = ?1",
        params![
            row,
            next.map(NextStep::text),
            next.map(|next| next.by.as_str()),
            clock::now(),
            runs_on
        ],
    )?;
    Ok(())
}

/// The row of the machine `next` runs on, if it names one. Once more than
/// one machine is connected, a subagent's next step must name the machine
/// its subagent runs on, so the agent there takes it: one that names none
/// is refused with `INVALID_INPUT`, listing the connected machines
/// (sync-service FR-021). A replay applies what was written.
pub(crate) fn machine_row(conn: &Connection, next: &NextStep) -> Result<Option<i64>> {
    if next.by == NextBy::Subagent
        && next.runs_on.is_none()
        && !crate::sync::scope::replaying()
        && let Some(writer) = crate::sync::scope::writer()
        && writer.known.len() > 1
    {
        let mut machines: Vec<String> = writer
            .known
            .iter()
            .map(|machine| machine.name.clone())
            .collect();
        machines.sort_by_key(|name| name.to_lowercase());
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "a subagent's next step needs --runs-on while more than one machine is connected, so the agent on that machine takes it: add {}, one of {}",
                code_span(&flag_for_listed(
                    "runs-on",
                    "<machine>",
                    machines.iter().map(String::as_str)
                )),
                machines.join(", ")
            ),
        )
        .with_details(json!({"next_by": next.by.as_str(), "machines": machines})));
    }
    next.machine()
        .map(|name| crate::machine::resolve(conn, name))
        .transpose()
}

/// Clears the next step of an entry in a done-group status, as part of the
/// change that finished it. Called by the version writer before it reads the
/// snapshot, so the version that records the finish records the clearing
/// too (spec FR-008, FR-010).
pub(crate) fn clear_if_finished(conn: &Connection, row: i64) -> Result<()> {
    // A finished entry has nothing to revisit or wait on either, so its
    // whole park clears (retro-findings FR-033, wake-triggers-deadlines
    // FR-006).
    conn.execute(
        "UPDATE entries SET revisit_at = NULL, wake_on_id = NULL, wake_on_version = NULL, park_reason = NULL
          WHERE id = ?1
            AND (revisit_at IS NOT NULL OR wake_on_id IS NOT NULL OR park_reason IS NOT NULL)
            AND (SELECT status_group FROM statuses WHERE id = entries.status_id) = 'done'",
        [row],
    )?;
    let finished_with_one: bool = conn.query_row(
        "SELECT e.next_step IS NOT NULL AND st.status_group = 'done'
           FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.id = ?1",
        [row],
        |r| r.get(0),
    )?;
    if finished_with_one {
        write(conn, row, None)?;
    }
    Ok(())
}

/// The entry a change into a status is about, as [`check_for_target`]'s
/// refusals name it: its ID (`None` for an entry not yet added), title, and
/// session.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Changing<'a> {
    pub id: Option<&'a str>,
    pub title: &'a str,
    pub session: &'a str,
}

/// Checks the next step a change of one entry into `status` gives: into an
/// unfinished status it is required, refused with `NEXT_STEP_REQUIRED` and
/// `command`, the same command with both flags, as advice; into a done-group
/// status it is refused with `INVALID_INPUT`, since finishing clears it
/// (spec FR-008). Checked before the change, from its input alone. The
/// `NEXT_STEP_REQUIRED` details give the one entry at the top level, as
/// every refusal about one entry does: `entry`, `title`, `session`,
/// `status`, and `owners`.
pub(crate) fn check_for_target(
    changing: Changing<'_>,
    status: &str,
    finishes: bool,
    next: Option<&NextStep>,
    command: impl FnOnce() -> String,
) -> Result<()> {
    let entry = changing.id.unwrap_or("the new entry");
    match (finishes, next) {
        (false, Some(_)) | (true, None) => Ok(()),
        (true, Some(_)) => Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "'{status}' is a done-group status, and finishing {entry} clears its next step, so this change takes no --next-step or --next-by; run it again without them"
            ),
        )
        .with_details(json!({"entry": entry, "status": status}))),
        (false, None) => Err(Error::new(
            ErrorCode::NextStepRequired,
            format!(
                "this puts {entry} in '{status}', which isn't finished, so it needs its next step and who takes it ({}); run {}",
                NextBy::names().join(", "),
                code_span(&command())
            ),
        )
        .with_details(json!({
            "entry": changing.id,
            "title": changing.title,
            "session": changing.session,
            "status": status,
            "owners": NextBy::names(),
        }))),
    }
}

/// The command that gives the entry `entry`, a name or a placeholder such
/// as `<entry>`, its next step, as new refusal advice shows it, built with
/// the [`crate::renamed`] helpers.
pub(crate) fn next_command(entry: &str, session: &str) -> String {
    for_entry("entry next", entry, &format!(" {FLAGS}"), session)
}

/// [`next_command`] for several entries, whose `sessions` the message lists.
pub(crate) fn next_command_for_each<'a>(sessions: impl IntoIterator<Item = &'a str>) -> String {
    advised_for_listed(
        "orcnotes entry next <entry> {+} --session <session>",
        &[&FLAGS],
        "<session>",
        sessions,
    )
}

/// The command that confirms the next step and owner of the entry `entry`,
/// a name or a placeholder such as `<entry>`, are still right, with the
/// note left as `<why>` (`entry next --still-current`, agent-friction
/// FR-020).
pub(crate) fn still_current_command(entry: &str, session: &str) -> String {
    for_entry(
        "entry next",
        entry,
        " --still-current --note <why>",
        session,
    )
}

/// `orcnotes <verb> <entry><flags> --session <session>`: `entry`, an ID or a
/// reference, is quoted as a name unless it is a placeholder such as
/// `<entry>`.
fn for_entry(verb: &str, entry: &str, flags: &str, session: &str) -> String {
    let entry = if entry.starts_with('<') && entry.ends_with('>') {
        entry.to_owned()
    } else {
        shell_word(entry)
    };
    advised(
        "orcnotes {+} {+} {+} --session {}",
        &[&verb, &entry, &flags, &session],
    )
}

/// Refuses a write whose subjects include a live unfinished entry with no
/// next step, with `NEXT_STEP_REQUIRED`, then one whose subjects include a
/// drifting entry, with `ENTRY_DRIFTING` (spec FR-012, FR-015). Every write
/// whose subject is an entry calls this for its subjects, except for a
/// subject whose next step the same command changes or that it finishes
/// (FR-043). The two never meet on one entry, since an entry with no next
/// step never drifts. Called before the change, which touches neither.
pub(crate) fn ensure_current(conn: &Connection, rows: &[i64]) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    ensure_present(conn, rows)?;
    crate::drift::ensure_none_drifting(conn, rows)
}

/// Refuses a write whose subjects include a live unfinished entry with no
/// next step, such as one from before schema version 5 or one a
/// workflow-level change reopened, with `NEXT_STEP_REQUIRED`, naming each
/// such entry and the `entry next` command that gives it one (spec FR-012).
/// Its details give one entry at the top level (`entry`, `title`,
/// `session`) and several under `entries` (`id`, `title`, `session`), as
/// `ENTRY_DRIFTING`'s do, both with `owners`.
fn ensure_present(conn: &Connection, rows: &[i64]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let missing: Vec<(String, String, String)> = {
        let mut stmt = conn.prepare_cached(
            "SELECT e.number, e.title, s.name FROM entries e
               JOIN statuses st ON st.id = e.status_id
               JOIN sessions s ON s.id = e.session_id
              WHERE e.id IN (SELECT value FROM json_each(?1))
                AND e.deleted_at IS NULL AND st.status_group != 'done'
                AND e.next_step IS NULL
              ORDER BY e.number",
        )?;
        stmt.query_map([serde_json::to_string(rows)?], |r| {
            Ok((entry_id(r.get(0)?), r.get(1)?, r.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let rule = "an unfinished entry needs a next step and who takes it before anything else is written to it";
    let sessions = missing.iter().map(|(_, _, session)| session.as_str());
    let message = match missing.as_slice() {
        [] => return Ok(()),
        [(id, _, session)] => format!(
            "{id} has no next step, and {rule}; run {} first, then run this command again",
            code_span(&next_command(id, session))
        ),
        _ => format!(
            "{} have no next step, and {rule}; give each one with {} first ({}), then run this command again",
            missing
                .iter()
                .map(|(id, _, _)| id.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            code_span(&next_command_for_each(sessions)),
            missing
                .iter()
                .map(|(id, _, session)| format!("{id} in '{session}'"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let details = match missing.as_slice() {
        [(id, title, session)] => json!({
            "entry": id,
            "title": title,
            "session": session,
            "owners": NextBy::names(),
        }),
        _ => {
            let entries: Vec<_> = missing
                .iter()
                .map(|(id, title, session)| json!({"id": id, "title": title, "session": session}))
                .collect();
            json!({"entries": entries, "owners": NextBy::names()})
        }
    };
    Err(Error::new(ErrorCode::NextStepRequired, message).with_details(details))
}
