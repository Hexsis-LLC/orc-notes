//! Friction: what got in the agent's way, recorded by kind and stable key
//! (spec FR-022 to FR-031, ADR 0010). A key's count runs from its last
//! settlement across the workspace's sessions; the occurrence that brings it
//! to the workspace's friction after makes it pending in the acting session,
//! which holds that session's writes until the key is settled under the
//! user's friction policy.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::session::Session;
use crate::types::Reason;
use crate::workspace::{self, Workspace};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// The kind of a friction key. The set is closed and grows only by a change
/// here (spec FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrictionKind {
    /// A command or tool that failed and was retried.
    Error,
    /// A command that took far longer than expected.
    SlowCommand,
    /// A warning left unaddressed.
    IgnoredWarning,
    /// A shell-quoting or escaping error.
    Shell,
    /// A step of the process the agent had to work around.
    ProcessGap,
    /// A missing tool or flag.
    ToolGap,
}

impl FrictionKind {
    /// Every kind, in the order refusals and `friction policy` list them.
    pub const ALL: [FrictionKind; 6] = [
        FrictionKind::Error,
        FrictionKind::SlowCommand,
        FrictionKind::IgnoredWarning,
        FrictionKind::Shell,
        FrictionKind::ProcessGap,
        FrictionKind::ToolGap,
    ];

    /// The stored and typed form, such as `slow-command`.
    pub fn as_str(self) -> &'static str {
        match self {
            FrictionKind::Error => "error",
            FrictionKind::SlowCommand => "slow-command",
            FrictionKind::IgnoredWarning => "ignored-warning",
            FrictionKind::Shell => "shell",
            FrictionKind::ProcessGap => "process-gap",
            FrictionKind::ToolGap => "tool-gap",
        }
    }

    fn names() -> Vec<&'static str> {
        FrictionKind::ALL.iter().map(|kind| kind.as_str()).collect()
    }
}

impl fmt::Display for FrictionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FrictionKind {
    type Err = Error;

    /// Parses a kind, refusing any other with `FRICTION_KIND_UNKNOWN`,
    /// listing the set in `details.kinds`.
    fn from_str(text: &str) -> Result<Self> {
        FrictionKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| {
                let names = FrictionKind::names();
                Error::new(
                    ErrorCode::FrictionKindUnknown,
                    format!(
                        "'{text}' isn't a friction kind; use one of {}",
                        names.join(", ")
                    ),
                )
                .with_details(serde_json::json!({"kind": text, "kinds": names}))
            })
    }
}

impl Serialize for FrictionKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// A stable name for the cause of some friction, such as
/// `shell:quote-in-log-text`: 1 to 120 characters of lowercase letters,
/// digits, `-`, `.`, `:`, and `/`, starting with a letter or digit, unique
/// in its workspace (spec FR-022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrictionKey(String);

impl FrictionKey {
    /// Accepts `text`, refusing any other with `INVALID_INPUT`, naming the
    /// rule.
    pub fn new(text: &str) -> Result<FrictionKey> {
        let allowed = |c: char| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.' | ':' | '/')
        };
        let valid = (1..=120).contains(&text.chars().count())
            && text
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && text.chars().all(allowed);
        if !valid {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "'{text}' isn't a friction key: use 1 to 120 lowercase letters, digits, '-', '.', ':', or '/', starting with a letter or digit, naming the cause, such as shell:quote-in-log-text"
                ),
            ));
        }
        Ok(FrictionKey(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A friction policy's mode: how a pending key of its kind is settled
/// besides `dismissed` (spec FR-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Bring it to the user: settled as `surfaced`.
    Surface,
    /// Fix it or file it: settled as `filed`.
    Fix,
    /// Add an instruction for the agent itself: settled as `instruction`.
    Instruct,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Surface, Mode::Fix, Mode::Instruct];

    /// The stored and typed form: `surface`, `fix`, or `instruct`.
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Surface => "surface",
            Mode::Fix => "fix",
            Mode::Instruct => "instruct",
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Mode {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        Mode::ALL
            .into_iter()
            .find(|mode| mode.as_str() == text)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!("'{text}' isn't a friction policy mode; use surface, fix, or instruct"),
                )
            })
    }
}

/// Where a key's effective policy comes from: the first that exists of the
/// workspace's policy for its kind, the workspace's for every kind, the
/// global policy for its kind, the global one for every kind, and the
/// default (spec FR-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicySource {
    WorkspaceKind,
    WorkspaceAll,
    GlobalKind,
    GlobalAll,
    Default,
}

impl PolicySource {
    /// The source as text names it, for a key of `kind`.
    pub fn label(self, kind: FrictionKind) -> String {
        match self {
            PolicySource::WorkspaceKind => format!("the workspace's policy for {kind}"),
            PolicySource::WorkspaceAll => "the workspace's policy for every kind".to_owned(),
            PolicySource::GlobalKind => format!("the global policy for {kind}"),
            PolicySource::GlobalAll => "the global policy for every kind".to_owned(),
            PolicySource::Default => "the default".to_owned(),
        }
    }
}

/// An effective policy: its mode and where it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Policy {
    pub mode: Mode,
    pub source: PolicySource,
}

/// The effective policy for keys of `kind` in `workspace` (spec FR-026).
pub fn effective_policy(
    conn: &Connection,
    workspace: &Workspace,
    kind: FrictionKind,
) -> Result<Policy> {
    let mut stmt = conn.prepare_cached(
        "SELECT mode, scope, kind FROM friction_policies
          WHERE (scope = 'workspace' AND workspace_id = ?1 AND (kind = ?2 OR kind IS NULL))
             OR (scope = 'global' AND (kind = ?2 OR kind IS NULL))
          ORDER BY scope = 'global', kind IS NULL
          LIMIT 1",
    )?;
    let found = stmt
        .query_row(params![workspace.id, kind.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })
        .optional()?;
    let Some((mode, scope, row_kind)) = found else {
        return Ok(Policy {
            mode: Mode::Surface,
            source: PolicySource::Default,
        });
    };
    let source = match (scope.as_str(), row_kind.is_some()) {
        ("workspace", true) => PolicySource::WorkspaceKind,
        ("workspace", false) => PolicySource::WorkspaceAll,
        (_, true) => PolicySource::GlobalKind,
        (_, false) => PolicySource::GlobalAll,
    };
    Ok(Policy {
        mode: mode.parse()?,
        source,
    })
}

/// The exact `friction settle` command that `mode` allows for `key`, acting
/// in `session`.
pub fn settle_command(key: &str, mode: Mode, session: &str) -> String {
    let outcome = match mode {
        Mode::Surface => "surfaced --note <text>",
        Mode::Fix => "filed --link <link>",
        Mode::Instruct => {
            "instruction --add-instruction <text> --layer <layer> --cadence <cadence>"
        }
    };
    format!("ornotes friction settle {key} --outcome {outcome} --session {session}")
}

/// The `friction settle` command that dismisses `key`, which every policy
/// allows.
pub fn dismiss_command(key: &str, session: &str) -> String {
    format!("ornotes friction settle {key} --outcome dismissed --reason <text> --session {session}")
}

/// One recorded occurrence of friction.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Occurrence {
    pub key: String,
    pub kind: FrictionKind,
    pub session: String,
    pub note: Option<String>,
    pub recorded_at: String,
}

/// Whether a key is pending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyState {
    /// Not pending: its count is below the threshold, or no occurrence has
    /// reached it since it was last settled.
    BelowThreshold,
    /// Pending in `pending_session`, holding that session's writes.
    Pending,
}

/// A friction key as `friction list` lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeySummary {
    #[serde(skip)]
    pub row: i64,
    pub key: String,
    pub kind: FrictionKind,
    /// Its occurrences since its last settlement.
    pub count: i64,
    /// All its occurrences.
    pub total: i64,
    /// The workspace's friction after.
    pub threshold: i64,
    pub state: KeyState,
    /// The session it is pending in, if any.
    pub pending_session: Option<String>,
    /// The outcome of its latest settlement, if any.
    pub last_outcome: Option<String>,
}

/// A key pending in a session, as `Friction due:` and `FRICTION_PENDING`
/// give it: its count and threshold, the notes of the occurrences it counts,
/// its effective policy, and the settle command that policy allows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrictionDue {
    pub key: String,
    pub kind: FrictionKind,
    pub count: i64,
    pub threshold: i64,
    pub notes: Vec<String>,
    pub policy: Policy,
    pub settle: String,
}

/// What [`add`] recorded: the occurrence, the key as it now stands, and the
/// key as due when this occurrence made it pending.
#[derive(Debug, Clone, PartialEq)]
pub struct Recorded {
    pub occurrence: Occurrence,
    pub key: KeySummary,
    pub due: Option<FrictionDue>,
}

/// Records one occurrence of friction of `kind` under `key` in `acting`
/// (`friction add`, a session write the caller runs through
/// `session_work::session_write`). A new key takes `kind`; an existing key
/// recorded with another kind is refused with `INVALID_INPUT`, naming its
/// stored kind. When the key isn't pending and this occurrence leaves its
/// count at or above the workspace's friction after, the key becomes
/// pending in `acting` and is returned as due; further occurrences while it
/// is pending add to its count and raise no second due (spec FR-022,
/// FR-023).
pub fn add(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    kind: FrictionKind,
    key: &FrictionKey,
    note: Option<&Reason>,
) -> Result<Recorded> {
    let now = clock::now();
    let stored: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, kind FROM friction_keys WHERE workspace_id = ?1 AND key = ?2",
            params![workspace.id, key.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let row = match stored {
        Some((row, stored_kind)) if stored_kind == kind.as_str() => row,
        Some((_, stored_kind)) => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the friction key {} was first recorded as '{stored_kind}', and a key keeps its kind; record it as {stored_kind} (`ornotes friction add {stored_kind} --key {} --session {}`), or name this cause with a key of its own",
                    key.as_str(),
                    key.as_str(),
                    acting.name
                ),
            )
            .with_details(serde_json::json!({"key": key.as_str(), "kind": stored_kind})));
        }
        None => {
            conn.execute(
                "INSERT INTO friction_keys (workspace_id, key, kind, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![workspace.id, key.as_str(), kind.as_str(), now],
            )?;
            conn.last_insert_rowid()
        }
    };
    conn.execute(
        "INSERT INTO friction_occurrences (key_id, session_id, note, recorded_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![row, acting.id, note.map(Reason::as_str), now],
    )?;
    let occurrence = Occurrence {
        key: key.as_str().to_owned(),
        kind,
        session: acting.name.clone(),
        note: note.map(|note| note.as_str().to_owned()),
        recorded_at: now,
    };
    let current = summary(conn, workspace, row)?;
    let due = if current.state == KeyState::BelowThreshold && current.count >= current.threshold {
        conn.execute(
            "UPDATE friction_keys SET pending_session_id = ?2 WHERE id = ?1",
            params![row, acting.id],
        )?;
        Some(due(conn, workspace, &current, &acting.name)?)
    } else {
        None
    };
    Ok(Recorded {
        occurrence,
        key: summary(conn, workspace, row)?,
        due,
    })
}

const SUMMARY_SELECT: &str = "SELECT k.id, k.key, k.kind,
        (SELECT COUNT(*) FROM friction_occurrences o WHERE o.key_id = k.id
            AND o.id > IFNULL((SELECT MAX(st.covers_occurrence_id) FROM friction_settlements st
                                WHERE st.key_id = k.id), 0)),
        (SELECT COUNT(*) FROM friction_occurrences o WHERE o.key_id = k.id),
        (SELECT s.name FROM sessions s WHERE s.id = k.pending_session_id),
        (SELECT st.outcome FROM friction_settlements st WHERE st.key_id = k.id
          ORDER BY st.id DESC LIMIT 1)
     FROM friction_keys k";

fn summary_from_row(row: &rusqlite::Row<'_>, threshold: i64) -> rusqlite::Result<KeySummary> {
    let kind: String = row.get(2)?;
    let pending_session: Option<String> = row.get(5)?;
    Ok(KeySummary {
        row: row.get(0)?,
        key: row.get(1)?,
        kind: kind.parse().map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                2,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
        count: row.get(3)?,
        total: row.get(4)?,
        threshold,
        state: if pending_session.is_some() {
            KeyState::Pending
        } else {
            KeyState::BelowThreshold
        },
        pending_session,
        last_outcome: row.get(6)?,
    })
}

/// The key of row `row` as it stands.
fn summary(conn: &Connection, workspace: &Workspace, row: i64) -> Result<KeySummary> {
    let threshold = workspace::settings(conn, workspace)?.friction_after();
    Ok(
        conn.query_row(&format!("{SUMMARY_SELECT} WHERE k.id = ?1"), [row], |row| {
            summary_from_row(row, threshold)
        })?,
    )
}

/// `key` as due in `session`: with the notes of the occurrences it counts,
/// oldest first, its effective policy, and the settle command that policy
/// allows.
fn due(
    conn: &Connection,
    workspace: &Workspace,
    key: &KeySummary,
    session: &str,
) -> Result<FrictionDue> {
    let mut stmt = conn.prepare_cached(
        "SELECT o.note FROM friction_occurrences o
          WHERE o.key_id = ?1 AND o.note IS NOT NULL
            AND o.id > IFNULL((SELECT MAX(st.covers_occurrence_id) FROM friction_settlements st
                                WHERE st.key_id = ?1), 0)
          ORDER BY o.id",
    )?;
    let notes = stmt
        .query_map([key.row], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let policy = effective_policy(conn, workspace, key.kind)?;
    Ok(FrictionDue {
        key: key.key.clone(),
        kind: key.kind,
        count: key.count,
        threshold: key.threshold,
        notes,
        policy,
        settle: settle_command(&key.key, policy.mode, session),
    })
}
