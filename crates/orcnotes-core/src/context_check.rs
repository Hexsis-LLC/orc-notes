//! The context check: a forced acknowledgement. A session that has made the
//! workspace's context-check-every session writes (25), or written for its
//! context-check-after of active time (60 minutes), since its latest start,
//! resume, reopen, or context check has its session writes held until the
//! agent answers `orcnotes session check`, so an agent whose context was
//! compacted or lost confirms it still holds the standing instructions
//! (retro-findings FR-120 to FR-125, ADR 0022; the owner's redesign of
//! 2026-12-02).
//!
//! It counts from the latest such session event, which records the
//! session's write count then, and from the session's active time, which
//! each counted write adds to ([`crate::session::record_write`]). It never
//! touches an instruction's cadence or makes an instruction pending.

use crate::error::{Error, ErrorCode, Result};
use crate::instruction::{self, Instruction};
use crate::renamed::{advised, advised_span, code_span};
use crate::session::{self, CheckAnswer, Session};
use crate::workspace::{self, Workspace};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

/// Where a session's context check stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContextCheck {
    /// The session writes since the latest start, resume, reopen, or check.
    pub writes_since: i64,
    /// The writes that bring it due.
    pub every: i64,
    /// The active time since then, in seconds (FR-121).
    pub active_secs: i64,
    /// The active time that brings it due, in seconds.
    pub after_secs: i64,
    /// The session event it counts from, which identifies the hold.
    #[serde(skip)]
    pub event: i64,
}

impl ContextCheck {
    /// Whether the next session write is held.
    pub fn is_due(&self) -> bool {
        self.writes_since >= self.every || self.active_secs >= self.after_secs
    }

    /// The writes left before it comes due, at least zero.
    pub fn writes_left(&self) -> i64 {
        (self.every - self.writes_since).max(0)
    }

    /// The active time left before it comes due, in seconds, at least zero.
    pub fn active_secs_left(&self) -> i64 {
        (self.after_secs - self.active_secs).max(0)
    }
}

/// The session's context check: its writes and active time since its
/// latest start, resume, reopen, or check, against the workspace's
/// thresholds.
pub fn state(conn: &Connection, workspace: &Workspace, session: &Session) -> Result<ContextCheck> {
    let settings = workspace::settings(conn, workspace)?;
    let latest: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT id, details FROM session_events
              WHERE session_id = ?1
                AND kind IN ('started', 'resumed', 'reopened', 'context_checked')
              ORDER BY id DESC LIMIT 1",
            [session.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (event, base) = match latest {
        Some((event, details)) => {
            let base = details
                .and_then(|details| serde_json::from_str::<serde_json::Value>(&details).ok())
                .and_then(|details| {
                    details
                        .get(session::START_WRITE_COUNT)
                        .and_then(serde_json::Value::as_i64)
                })
                .unwrap_or(0);
            (event, base)
        }
        None => (0, 0),
    };
    let (write_count, active_secs): (i64, i64) = conn.query_row(
        "SELECT write_count, context_active_secs FROM sessions WHERE id = ?1",
        [session.id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let left_out = match kept(conn, &left_out_key(conn, session)?)? {
        Some((of, writes)) if of == event => writes,
        _ => 0,
    };
    Ok(ContextCheck {
        writes_since: (write_count - base - left_out).max(0),
        every: settings.context_check_every(),
        active_secs,
        after_secs: settings.context_check_after_secs(),
        event,
    })
}

/// Leaves the write just counted in `session` out of the check: one of
/// several its command made, which the agent ran as one (prune-old-work
/// FR-008). Kept on this machine, which judges the check, with the event the
/// check counts from, so the next check starts afresh.
pub(crate) fn leave_out_write(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
) -> Result<()> {
    let event = state(conn, workspace, session)?.event;
    let key = left_out_key(conn, session)?;
    let writes = match kept(conn, &key)? {
        Some((of, writes)) if of == event => writes + 1,
        _ => 1,
    };
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, format!("{event}:{writes}")],
    )?;
    Ok(())
}

/// The `sync_state` key of the writes left out of `session`'s check.
fn left_out_key(conn: &Connection, session: &Session) -> Result<String> {
    Ok(format!(
        "context_left_out:{}",
        session::gid(conn, session.id)?
    ))
}

/// What [`leave_out_write`] kept under `key`: the event, and how many.
fn kept(conn: &Connection, key: &str) -> Result<Option<(i64, i64)>> {
    let value: Option<String> = conn
        .query_row("SELECT value FROM sync_state WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(value.and_then(|value| {
        let (event, writes) = value.split_once(':')?;
        Some((event.parse().ok()?, writes.parse().ok()?))
    }))
}

/// Refuses a session write with `CONTEXT_CHECK` while the session's context
/// check is due (FR-120). The refusal prints what a plain `session check`
/// prints, the session's state and each standing instruction's ID and cue,
/// and the three answers, on the first refusal and every later one, and
/// its JSON details give each instruction (agent-friction FR-009). It
/// counts as that print: the CLI records it with [`record_refused_print`]
/// after the refused write rolls back, so `--have-all` answers it next. Its
/// hold is the latest start, resume, reopen, or check it counts from, and a
/// repeat prints the same list.
pub fn ensure_not_due(conn: &Connection, workspace: &Workspace, session: &Session) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let check = state(conn, workspace, session)?;
    if !check.is_due() {
        return Ok(());
    }
    let listing = listing(conn, workspace, session, &[], false)?;
    let mut lines = vec![format!(
        "Refused: this session hasn't had a context check for {} {} and {} of writing; this is what {} prints, and this refusal counts as that print, so answer it, then run this command again.",
        check.writes_since,
        if check.writes_since == 1 {
            "write"
        } else {
            "writes"
        },
        hours_and_minutes(check.active_secs),
        advised_span("orcnotes session check --session {}", &[&session.name])
    )];
    lines.extend(list_lines(&listing));
    lines.extend(answer_lines(&session.name, &session.harness));
    let message = lines.join("\n");
    Err(Error::new(ErrorCode::ContextCheck, message.clone())
        .with_details(json!({
            "session": session.name,
            "writes": check.writes_since,
            "active_secs": check.active_secs,
            "every": check.every,
            "after": check.after_secs,
            "instructions": listing
                .instructions
                .iter()
                .map(|listed| json!({
                    "id": listed.id,
                    "layer": listed.layer,
                    "cadence": listed.cadence,
                    "cue": listed.cue,
                }))
                .collect::<Vec<_>>(),
        }))
        .with_hold(format!("context:{}", check.event), message))
}

/// What `session check` prints before its answers: the session, its state
/// line, and each standing instruction's ID and cue, with those printed in
/// full after them.
pub fn list_lines(checked: &SessionCheck) -> Vec<String> {
    let name = &checked.session;
    let state = &checked.state;
    let mut lines = vec![
        format!("Session {name}"),
        format!(
            "{} unfinished {}, {} waiting on the human; {}.",
            state.unfinished,
            if state.unfinished == 1 {
                "entry"
            } else {
                "entries"
            },
            state.needs_human,
            match &state.checkpoint {
                Some(id) => format!("open checkpoint {id}"),
                None => "no open checkpoint".to_owned(),
            }
        ),
    ];
    let count = checked.instructions.len();
    lines.push(format!(
        "You should have {count} standing {} in your context:",
        if count == 1 {
            "instruction"
        } else {
            "instructions"
        }
    ));
    lines.extend(
        checked
            .instructions
            .iter()
            .map(|listed| format!("  {}  {}", listed.id, listed.cue)),
    );
    let full: Vec<_> = checked
        .instructions
        .iter()
        .filter_map(|listed| listed.text.as_ref().map(|text| (&listed.id, text)))
        .collect();
    if !full.is_empty() {
        lines.push("In full:".to_owned());
        lines
            .extend(full.iter().map(|(id, text)| {
                format!("  {id}  {}", text.trim_end().replace('\n', "\n      "))
            }));
    }
    lines
}

/// The answers a plain `session check` and the `CONTEXT_CHECK` refusal
/// give: `--have-all`, `--reload`, `--missing`, and resuming the session.
pub fn answer_lines(name: &str, harness: &str) -> Vec<String> {
    vec![
        format!(
            "If every one is in your context in full, not only these first words, run {}; if your context was compacted since you last read them, run {}.",
            advised_span("orcnotes session check --session {} --have-all", &[&name]),
            advised_span("orcnotes session check --session {} --reload", &[&name])
        ),
        format!(
            "If only some aren't in your context, run {} to print those in full. If you don't recognise the state above, run {}.",
            advised_span(
                "orcnotes session check --session {} --missing <ids>",
                &[&name]
            ),
            advised_span(
                "orcnotes session resume {} --harness {}",
                &[&name, &harness]
            )
        ),
    ]
}

/// Records, after a `CONTEXT_CHECK` refusal of a write in `session` has
/// rolled back, that the refusal printed the session's instructions, in the
/// database in `dir`, as a plain `session check` records its print:
/// machine-local, never synced, so `--have-all` answers the refusal next
/// (agent-friction FR-009). It never fails the refusal: a database it
/// can't open or a session it can't find records nothing.
pub fn record_refused_print(
    dir: &std::path::Path,
    locator: Option<&crate::detect::Locator>,
    session: &str,
) {
    let _ = (|| -> Result<()> {
        let Some(conn) = crate::refusal::open_existing(dir)? else {
            return Ok(());
        };
        let Some(locator) = locator else {
            return Ok(());
        };
        let workspace = workspace::find(&conn, locator)?;
        let found = session::find(&conn, &workspace, session)?;
        record_print(&conn, &found)
    })();
}

/// A span as hours and minutes, such as `1h12m` or `45m`, or as seconds
/// under a minute, such as `30s` or `0s`.
pub fn hours_and_minutes(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < 60 {
        return format!("{seconds}s");
    }
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h{minutes}m"),
    }
}

/// How many words of an instruction its cue keeps (FR-122).
pub const CUE_WORDS: usize = 5;

/// What `orcnotes session check` read, and whether it cleared the check
/// (FR-122 to FR-124).
#[derive(Debug, Clone, Serialize)]
pub struct SessionCheck {
    pub session: String,
    pub state: CheckState,
    pub instructions: Vec<CheckedInstruction>,
    pub cleared: bool,
    /// The workspace's thresholds, for the text.
    #[serde(skip)]
    pub every: i64,
    #[serde(skip)]
    pub after_secs: i64,
}

/// The session's state line: its unfinished entries, how many of them need
/// the human, and its open checkpoint's ID, if any.
#[derive(Debug, Clone, Serialize)]
pub struct CheckState {
    pub unfinished: usize,
    pub needs_human: usize,
    pub checkpoint: Option<String>,
}

/// An instruction that applies to the session, with its cue; `text` is set
/// only when the check prints it in full.
#[derive(Debug, Clone, Serialize)]
pub struct CheckedInstruction {
    pub id: String,
    pub layer: String,
    pub cadence: String,
    pub cue: String,
    pub text: Option<String>,
}

/// An instruction's first [`CUE_WORDS`] words, followed by an ellipsis when
/// it has more.
pub fn cue(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= CUE_WORDS {
        words.join(" ")
    } else {
        format!("{}…", words[..CUE_WORDS].join(" "))
    }
}

/// Runs `orcnotes session check` in `session`. With no answer it records,
/// on this machine only, that it printed the instructions; `--have-all`
/// needs such a print since the session's latest counted write and latest
/// start, resume, reopen, or check (FR-130); `--missing` validates its IDs
/// against the instructions that apply. An answer records the check
/// (FR-123), which counts no write and makes nothing pending.
pub fn check(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    answer: Option<(CheckAnswer, &[String])>,
) -> Result<SessionCheck> {
    match answer {
        None => record_print(conn, session)?,
        Some((CheckAnswer::HaveAll, _)) => ensure_printed(conn, session)?,
        Some(_) => {}
    }
    let applicable =
        instruction::applicable(conn, Some(workspace), Some(session.harness.as_str()))?;
    let full: Vec<String> = match answer {
        Some((CheckAnswer::Missing, ids)) => missing_ids(conn, workspace, &applicable, ids)?,
        Some((CheckAnswer::Reload, _)) => applicable.iter().map(|i| i.id.clone()).collect(),
        _ => Vec::new(),
    };
    if let Some((kind, _)) = answer {
        session::record_check(conn, session, kind, &full_if_missing(kind, &full))?;
    }
    listing(conn, workspace, session, &full, answer.is_some())
}

/// The session's state and the instructions that apply to it, those `full`
/// names with their text, as `session check` and the `CONTEXT_CHECK`
/// refusal print them; `cleared` says whether the check was answered.
fn listing(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    full: &[String],
    cleared: bool,
) -> Result<SessionCheck> {
    let summary = crate::session_work::summary(conn, workspace, session)?;
    let settings = workspace::settings(conn, workspace)?;
    let applicable =
        instruction::applicable(conn, Some(workspace), Some(session.harness.as_str()))?;
    Ok(SessionCheck {
        session: session.name.clone(),
        state: CheckState {
            unfinished: summary.unfinished.len(),
            needs_human: summary.waiting_on_human.len(),
            checkpoint: summary.checkpoint.map(|open| open.id),
        },
        instructions: applicable
            .iter()
            .map(|applies| CheckedInstruction {
                id: applies.id.clone(),
                layer: applies.layer.to_string(),
                cadence: applies.cadence.to_string(),
                cue: cue(&applies.text),
                text: full.contains(&applies.id).then(|| applies.text.clone()),
            })
            .collect(),
        cleared,
        every: settings.context_check_every(),
        after_secs: settings.context_check_after_secs(),
    })
}

fn full_if_missing(kind: CheckAnswer, full: &[String]) -> Vec<String> {
    if kind == CheckAnswer::Missing {
        full.to_vec()
    } else {
        Vec::new()
    }
}

/// The `--missing` IDs as the applicable instructions' IDs, refusing an ID
/// no instruction here has with `INSTRUCTION_NOT_FOUND`, and one that
/// doesn't apply to the session with `INVALID_INPUT`, each listing the IDs
/// that apply (FR-124). Which apply is for the writing machine to say, so a
/// copy takes the IDs as they are (#374).
fn missing_ids(
    conn: &Connection,
    workspace: &Workspace,
    applicable: &[Instruction],
    ids: &[String],
) -> Result<Vec<String>> {
    let listed = || {
        if applicable.is_empty() {
            "no instruction applies to this session".to_owned()
        } else {
            format!(
                "the instructions that apply are {}",
                applicable
                    .iter()
                    .map(|applies| applies.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    };
    let applying: Vec<String> = applicable.iter().map(|i| i.id.clone()).collect();
    let mut found = Vec::new();
    for id in ids {
        let number = instruction::parse_id(id.trim())?;
        instruction::ensure_current(conn, number, Some(workspace.id))?;
        let id = format!("i{number}");
        crate::sync::scope::judged_by_its_writer(|| {
            if applying.contains(&id) {
                return Ok(());
            }
            let details = json!({"id": id, "applicable": applying});
            Err(
                match instruction::get_number(conn, number, Some(workspace)) {
                    // A live instruction of another harness, or one that
                    // applies to no session here.
                    Ok(_) => Error::new(
                        ErrorCode::InvalidInput,
                        format!("{id} doesn't apply to this session; {}", listed()),
                    ),
                    // Removed, or not one here at all (FR-131).
                    Err(error) if error.code == ErrorCode::InstructionNotFound => {
                        let removed: bool = conn.query_row(
                            "SELECT EXISTS (SELECT 1 FROM instructions WHERE number = ?1
                            AND (workspace_id = ?2 OR workspace_id IS NULL)
                            AND removed_at IS NOT NULL)",
                            params![number, workspace.id],
                            |row| row.get(0),
                        )?;
                        Error::new(
                            ErrorCode::InstructionNotFound,
                            if removed {
                                format!(
                                    "{id} was removed, so it isn't a standing instruction; {}",
                                    listed()
                                )
                            } else {
                                format!("no instruction is {id} here; {}", listed())
                            },
                        )
                    }
                    Err(error) => return Err(error),
                }
                .with_details(details),
            )
        })?;
        if !found.contains(&id) {
            found.push(id);
        }
    }
    Ok(found)
}

/// Records that a plain `session check` printed the session's instructions
/// now: machine-local, never synced (FR-130).
fn record_print(conn: &Connection, session: &Session) -> Result<()> {
    conn.execute(
        "INSERT INTO session_check_prints (session_id, printed_at) VALUES (?1, ?2)
         ON CONFLICT (session_id) DO UPDATE SET printed_at = excluded.printed_at",
        params![session.id, crate::clock::now()],
    )?;
    Ok(())
}

/// Refuses `--have-all` with `CONTEXT_CHECK` in one line unless a plain
/// `session check`, or a `CONTEXT_CHECK` refusal of a write, printed the
/// instructions since the session's latest counted write and its latest
/// start, resume, reopen, or check: print first, then answer (the owner's
/// decision of 2026-12-02, FR-130; the refusal as the print, the owner's
/// answer of 2026-12-14, agent-friction FR-009). A
/// replayed answer is never refused for it, since the print stays on the
/// machine that made it.
fn ensure_printed(conn: &Connection, session: &Session) -> Result<()> {
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let printed: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM session_check_prints p
           JOIN sessions s ON s.id = p.session_id
          WHERE p.session_id = ?1
            AND p.printed_at >= COALESCE(s.context_last_write_at, '')
            AND p.printed_at >= COALESCE(
                  (SELECT at FROM session_events
                    WHERE session_id = ?1
                      AND kind IN ('started', 'resumed', 'reopened', 'context_checked')
                    ORDER BY id DESC LIMIT 1), ''))",
        [session.id],
        |row| row.get(0),
    )?;
    if printed {
        return Ok(());
    }
    let reload = advised(
        "orcnotes session check --session {} --reload",
        &[&session.name],
    );
    let line = format!(
        "Refused: print the instructions first with {}, then answer, or answer with {}.",
        advised_span("orcnotes session check --session {}", &[&session.name]),
        code_span(&reload)
    );
    // Not a hold: it records no hold fingerprint, so the retro doesn't count
    // it (FR-132).
    Err(Error::new(ErrorCode::ContextCheck, line)
        .with_details(json!({"session": session.name, "printed": false, "reload": reload})))
}
