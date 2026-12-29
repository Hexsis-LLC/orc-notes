//! Friction: what got in the agent's way, recorded by kind and stable key
//! (spec FR-022 to FR-031, ADR 0010). A key's count runs from its last
//! settlement across the workspace's sessions; the occurrence that brings it
//! to the workspace's friction after makes it pending in the acting session,
//! which holds that session's writes until the key is settled under the
//! user's friction policy.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::instruction::{self, Cadence, DONT_ADD, Instruction, Layer};
use crate::renamed::{advised, advised_span, code_span, flag};
use crate::session::Session;
use crate::sync::scope;
use crate::types::{Reason, UserSaid};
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

    /// Whether `other` is this key but for an `area:` prefix that only one
    /// of the two has, so both name one cause. Two prefixes are two causes,
    /// and a key with several is one with its first.
    pub fn repeats(&self, other: &FrictionKey) -> bool {
        match (self.0.split_once(':'), other.0.split_once(':')) {
            (Some((_, cause)), None) => cause == other.0,
            (None, Some((_, cause))) => cause == self.0,
            _ => false,
        }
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
    advised(
        "orcnotes friction settle {} --outcome {+} --session {}",
        &[&key, &outcome, &session],
    )
}

/// The `friction settle` command that dismisses `key`, which every policy
/// allows.
pub fn dismiss_command(key: &str, session: &str) -> String {
    advised(
        "orcnotes friction settle {} --outcome dismissed --reason <text> --session {}",
        &[&key, &session],
    )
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
    /// Not pending: its count is below the threshold.
    BelowThreshold,
    /// Not pending, with its count at or over the threshold, which was
    /// lowered after its latest occurrence: a key becomes pending only when
    /// an occurrence is recorded, so the next occurrence makes it pending.
    ThresholdReached,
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

/// The global ID a new friction key `key` in `workspace` takes: derived
/// from the workspace's global ID and the key, so two machines that make
/// the key apart name it alike, and recorded; when replaying, the one the
/// write recorded. A workspace without a global ID makes it fresh.
fn key_gid(conn: &Connection, workspace: &Workspace, key: &FrictionKey) -> Result<String> {
    let derived = workspace::gid(conn, workspace)?
        .and_then(|gid| scope::derived_gid(&gid, &format!("friction-key:{}", key.as_str())));
    match derived {
        Some(derived) => scope::next_gid_as(derived),
        None => scope::next_gid(),
    }
}

/// The keys of `workspace`, each with its kind, ordered by key.
pub(crate) fn stored_keys(
    conn: &Connection,
    workspace: &Workspace,
) -> Result<Vec<(FrictionKey, FrictionKind)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT key, kind FROM friction_keys WHERE workspace_id = ?1 ORDER BY key",
    )?;
    let keys = stmt
        .query_map([workspace.id], |row| {
            Ok((FrictionKey(row.get(0)?), parse_column(row, 1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(keys)
}

/// The keys of `workspace` that `key`, one it doesn't have, repeats, with
/// each one's kind, ordered by key. None when the workspace has `key`.
pub(crate) fn repeated_by(
    conn: &Connection,
    workspace: &Workspace,
    key: &FrictionKey,
) -> Result<Vec<(FrictionKey, FrictionKind)>> {
    let keys = stored_keys(conn, workspace)?;
    if keys.iter().any(|(stored, _)| stored == key) {
        return Ok(Vec::new());
    }
    Ok(keys
        .into_iter()
        .filter(|(stored, _)| key.repeats(stored))
        .collect())
}

/// The `FRICTION_KEY_EXISTS` refusal of `key`, which repeats each of
/// `existing`, given with its kind and the command that records the friction
/// under it instead.
pub(crate) fn key_exists(
    key: &FrictionKey,
    existing: &[(FrictionKey, FrictionKind, String)],
) -> Error {
    let key = key.as_str();
    let listed: Vec<String> = existing
        .iter()
        .map(|(stored, kind, command)| {
            format!("{} ({kind}): {}", stored.as_str(), code_span(command))
        })
        .collect();
    Error::new(
        ErrorCode::FrictionKeyExists,
        format!(
            "{key} would be a new friction key, and this workspace has the same one but for an `area:` prefix that only one of the two has, so one cause would count under two keys; record it under the key the workspace has, {}; or, when this is another cause, name it with a key that differs in more than that prefix",
            listed.join(", or "),
        ),
    )
    .with_details(serde_json::json!({
        "key": key,
        "existing": existing
            .iter()
            .map(|(stored, kind, command)| serde_json::json!({
                "key": stored.as_str(),
                "kind": kind,
                "command": command,
            }))
            .collect::<Vec<_>>(),
    }))
}

/// Records one occurrence of friction of `kind` under `key` in `acting`
/// (`friction add`, a session write the caller runs through
/// `session_work::session_write`). A new key takes `kind`; an existing key
/// recorded with another kind is refused with `INVALID_INPUT`, naming its
/// stored kind, and a new one that [repeats](FrictionKey::repeats) one of
/// the workspace's with `FRICTION_KEY_EXISTS`, unless this is a replay, whose
/// writer recorded it (agent-paper-cuts FR-045). When the key isn't pending and this occurrence leaves its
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
    add_for(conn, workspace, acting, kind, key, note, &[])
}

/// [`add`] for a write that carries out the instructions `for_ids` names
/// with `--for`, which the command a `FRICTION_KEY_EXISTS` gives names too:
/// without them, an instruction still pending refuses it.
pub fn add_for(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    kind: FrictionKind,
    key: &FrictionKey,
    note: Option<&Reason>,
    for_ids: &[&str],
) -> Result<Recorded> {
    let now = clock::now();
    let stored: Option<(i64, String, Option<String>)> = conn
        .query_row(
            "SELECT id, kind, gid FROM friction_keys WHERE workspace_id = ?1 AND key = ?2",
            params![workspace.id, key.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let row = match stored {
        Some((row, stored_kind, gid)) if stored_kind == kind.as_str() => {
            // Another machine may have made the key too, before either had
            // the other's: a replay of its write passes over the key it
            // made, when this machine holds the key under the same global
            // ID (sync-service FR-020).
            if let Some(gid) = gid {
                scope::pass_over_gid(&gid);
            }
            row
        }
        Some((_, stored_kind, _)) => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the friction key {} was first recorded as '{stored_kind}', and a key keeps its kind; record it as {stored_kind} ({}), or name this cause with a key of its own",
                    key.as_str(),
                    advised_span(
                        "orcnotes friction add {} --key {} --session {}",
                        &[&stored_kind, &key.as_str(), &acting.name],
                    ),
                ),
            )
            .with_details(serde_json::json!({"key": key.as_str(), "kind": stored_kind})));
        }
        None => {
            scope::judged_by_its_writer(|| {
                let repeated = repeated_by(conn, workspace, key)?;
                if repeated.is_empty() {
                    return Ok(());
                }
                let note = note
                    .map(|note| flag("note", note.as_str()))
                    .unwrap_or_default();
                let carried: Vec<_> = for_ids.iter().map(|id| flag("for", id)).collect();
                let carried = carried.join(" ");
                let existing: Vec<_> = repeated
                    .into_iter()
                    .map(|(stored, kind)| {
                        let command = advised(
                            "orcnotes friction add {} --key {} {+} {+} --session {}",
                            &[&kind, &stored.as_str(), &note, &carried, &acting.name],
                        );
                        (stored, kind, command)
                    })
                    .collect();
                Err(key_exists(key, &existing))
            })?;
            let gid = key_gid(conn, workspace, key)?;
            conn.execute(
                "INSERT INTO friction_keys (workspace_id, key, kind, created_at, gid)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![workspace.id, key.as_str(), kind.as_str(), now, gid],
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
    let due = if current.state != KeyState::Pending && current.count >= current.threshold {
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
    let count: i64 = row.get(3)?;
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
        count,
        total: row.get(4)?,
        threshold,
        state: if pending_session.is_some() {
            KeyState::Pending
        } else if count >= threshold {
            KeyState::ThresholdReached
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

/// How a pending key is settled (spec FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeKind {
    /// The agent brought it to the user; `surface` allows it.
    Surfaced,
    /// The agent fixed it or filed it; `fix` allows it.
    Filed,
    /// The agent added an instruction for itself; `instruct` allows it.
    Instruction,
    /// Not worth acting on; every policy allows it.
    Dismissed,
}

impl OutcomeKind {
    pub const ALL: [OutcomeKind; 4] = [
        OutcomeKind::Surfaced,
        OutcomeKind::Filed,
        OutcomeKind::Instruction,
        OutcomeKind::Dismissed,
    ];

    /// The stored and typed form, such as `surfaced`.
    pub fn as_str(self) -> &'static str {
        match self {
            OutcomeKind::Surfaced => "surfaced",
            OutcomeKind::Filed => "filed",
            OutcomeKind::Instruction => "instruction",
            OutcomeKind::Dismissed => "dismissed",
        }
    }

    /// The outcome `mode` allows besides `dismissed`.
    pub fn allowed_by(mode: Mode) -> OutcomeKind {
        match mode {
            Mode::Surface => OutcomeKind::Surfaced,
            Mode::Fix => OutcomeKind::Filed,
            Mode::Instruct => OutcomeKind::Instruction,
        }
    }
}

impl fmt::Display for OutcomeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for OutcomeKind {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        OutcomeKind::ALL
            .into_iter()
            .find(|outcome| outcome.as_str() == text)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "'{text}' isn't a friction outcome; use surfaced, filed, instruction, or dismissed"
                    ),
                )
            })
    }
}

/// The instruction an `instruction` outcome adds, as `instructions add`
/// takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewInstruction {
    pub text: String,
    pub layer: Layer,
    pub harness: Option<String>,
    pub cadence: Cadence,
}

/// An outcome with what it records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The proposal made to the user (fix it in a tool, or add an
    /// instruction).
    Surfaced { note: Reason },
    /// The issue, pull request, or commit that fixed or filed it.
    Filed { link: Reason },
    /// The instruction to add for the agent itself.
    Instruction(NewInstruction),
    /// Why it isn't worth acting on.
    Dismissed { reason: Reason },
}

impl Outcome {
    pub fn kind(&self) -> OutcomeKind {
        match self {
            Outcome::Surfaced { .. } => OutcomeKind::Surfaced,
            Outcome::Filed { .. } => OutcomeKind::Filed,
            Outcome::Instruction(_) => OutcomeKind::Instruction,
            Outcome::Dismissed { .. } => OutcomeKind::Dismissed,
        }
    }
}

/// One settlement of a key.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settlement {
    pub key: String,
    pub kind: FrictionKind,
    pub session: String,
    pub outcome: OutcomeKind,
    pub note: Option<String>,
    pub link: Option<String>,
    /// The ID of the instruction an `instruction` outcome added, such as
    /// `i7`.
    pub instruction: Option<String>,
    pub reason: Option<String>,
    /// How many occurrences it settled: the key's count when it was
    /// settled.
    pub count: i64,
    pub settled_at: String,
}

/// What [`settle`] recorded: the settlement and, for an `instruction`
/// outcome, the instruction it added.
#[derive(Debug, Clone, PartialEq)]
pub struct Settled {
    pub settlement: Settlement,
    pub instruction: Option<Instruction>,
}

/// Settles `key`, pending in `acting`, with `outcome` (`friction settle`,
/// which the caller runs through `session_work::settle_friction`, so it
/// isn't counted as a write). Refuses, changing nothing: a key not pending
/// with `FRICTION_NOT_PENDING`, giving its count and threshold; a key
/// pending in another session with `NOT_IN_ACTING_SESSION`; and an outcome
/// its effective policy doesn't allow with `FRICTION_OUTCOME_NOT_ALLOWED`,
/// naming the mode, where it comes from, and the allowed command. The
/// `instruction` outcome adds its instruction as `instructions add` would,
/// in the same transaction, and records its ID. The settlement covers every
/// occurrence so far, so the key's count restarts, and the key stops being
/// pending (spec FR-025, FR-026).
pub fn settle(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    key: &FrictionKey,
    outcome: &Outcome,
) -> Result<Settled> {
    let threshold = workspace::settings(conn, workspace)?.friction_after();
    let row: Option<i64> = conn
        .query_row(
            "SELECT id FROM friction_keys WHERE workspace_id = ?1 AND key = ?2",
            params![workspace.id, key.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(row) = row else {
        return Err(not_pending(key.as_str(), None, 0, threshold, &acting.name));
    };
    let current = summary(conn, workspace, row)?;
    match &current.pending_session {
        None => {
            return Err(not_pending(
                &current.key,
                Some(current.kind),
                current.count,
                threshold,
                &acting.name,
            ));
        }
        Some(session) if *session != acting.name => {
            return Err(Error::new(
                ErrorCode::NotInActingSession,
                format!(
                    "the friction key {} is pending in the session '{session}', not the acting session '{}'; settle it with {}",
                    current.key,
                    acting.name,
                    flag("session", session)
                ),
            )
            .with_details(serde_json::json!({"key": current.key, "session": session})));
        }
        Some(_) => {}
    }
    let policy = effective_policy(conn, workspace, current.kind)?;
    let allowed = OutcomeKind::allowed_by(policy.mode);
    let kind = outcome.kind();
    if kind != allowed && kind != OutcomeKind::Dismissed {
        let settle = settle_command(&current.key, policy.mode, &acting.name);
        let dismiss = dismiss_command(&current.key, &acting.name);
        return Err(Error::new(
            ErrorCode::FrictionOutcomeNotAllowed,
            format!(
                "the friction key {} can't be settled as {kind}: its policy is `{}`, from {}, which allows {allowed} or dismissed; settle it with {}, or dismiss it with {}; only the user's words change a policy",
                current.key,
                policy.mode,
                policy.source.label(current.kind),
                code_span(&settle),
                code_span(&dismiss),
            ),
        )
        .with_details(serde_json::json!({
            "key": current.key,
            "kind": current.kind,
            "outcome": kind,
            "policy": policy,
            "allowed": [allowed, OutcomeKind::Dismissed],
            "settle": settle,
            "dismiss": dismiss,
        })));
    }
    let instruction = match outcome {
        Outcome::Instruction(new) => {
            let added = instruction::add(
                conn,
                new.layer,
                new.harness.as_deref(),
                Some(workspace),
                new.cadence,
                &new.text,
                Some(acting),
            );
            Some(added.map_err(|error| dismiss_first(error, &current.key, &acting.name))?)
        }
        _ => None,
    };
    let (note, link, reason) = match outcome {
        Outcome::Surfaced { note } => (Some(note.as_str()), None, None),
        Outcome::Filed { link } => (None, Some(link.as_str()), None),
        Outcome::Dismissed { reason } => (None, None, Some(reason.as_str())),
        Outcome::Instruction(_) => (None, None, None),
    };
    let now = clock::now();
    conn.execute(
        "INSERT INTO friction_settlements
             (key_id, session_id, outcome, note, link, instruction_id, reason,
              covers_occurrence_id, settled_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                 (SELECT MAX(id) FROM friction_occurrences WHERE key_id = ?1), ?8)",
        params![
            row,
            acting.id,
            kind.as_str(),
            note,
            link,
            instruction.as_ref().map(|added| added.row_id),
            reason,
            now
        ],
    )?;
    conn.execute(
        "UPDATE friction_keys SET pending_session_id = NULL WHERE id = ?1",
        [row],
    )?;
    Ok(Settled {
        settlement: Settlement {
            key: current.key,
            kind: current.kind,
            session: acting.name.clone(),
            outcome: kind,
            note: note.map(str::to_owned),
            link: link.map(str::to_owned),
            instruction: instruction.as_ref().map(|added| added.id.clone()),
            reason: reason.map(str::to_owned),
            count: current.count,
            settled_at: now,
        },
        instruction,
    })
}

/// `error`, saying first how to dismiss `key` when it refuses a copy of an
/// instruction: an `instruct` policy allows nothing else, and while the key
/// is pending it holds the session's edit of the instruction that's there
/// already (agent-paper-cuts FR-030).
fn dismiss_first(mut error: Error, key: &str, session: &str) -> Error {
    if error.code == ErrorCode::InstructionExists {
        let dismiss = code_span(&dismiss_command(key, session));
        let first = format!("{DONT_ADD}dismiss the friction first with {dismiss}, then ");
        error.message = error.message.replacen(DONT_ADD, &first, 1);
    }
    error
}

/// The `FRICTION_NOT_PENDING` refusal for `key`, of `kind` when it has been
/// recorded, with `count` occurrences since its last settlement.
fn not_pending(
    key: &str,
    kind: Option<FrictionKind>,
    count: i64,
    threshold: i64,
    session: &str,
) -> Error {
    let kind_text = kind.map_or("<kind>".to_owned(), |kind| kind.to_string());
    let standing = if count >= threshold {
        format!(
            "it has {count} occurrences since its last settlement, at or over the threshold of {threshold}, which was lowered after its latest one, and a key becomes pending only when an occurrence is recorded, so the next occurrence makes it pending"
        )
    } else {
        format!("it has {count} of {threshold} occurrences since its last settlement")
    };
    Error::new(
        ErrorCode::FrictionNotPending,
        format!(
            "the friction key {key} isn't pending, so there is nothing to settle: {standing}; when it happens again, record it with {}",
            advised_span(
                "orcnotes friction add {+} --key {} --session {}",
                &[&kind_text, &key, &session],
            ),
        ),
    )
    .with_details(serde_json::json!({
        "key": key,
        "kind": kind,
        "count": count,
        "threshold": threshold,
    }))
}

/// The scope of a friction policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Every workspace on the machine.
    Global,
    /// One workspace.
    Workspace,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Global => "global",
            Scope::Workspace => "workspace",
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Scope {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        match text {
            "global" => Ok(Scope::Global),
            "workspace" => Ok(Scope::Workspace),
            _ => Err(Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't a policy scope; use global or workspace"),
            )),
        }
    }
}

/// Parses the kind a policy names: a friction kind, or `all` (`None`) for
/// every kind.
pub fn parse_kind_or_all(text: &str) -> Result<Option<FrictionKind>> {
    if text == "all" {
        return Ok(None);
    }
    text.parse().map(Some)
}

/// One change of a friction policy.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PolicyEvent {
    pub scope: Scope,
    /// The workspace, for the workspace scope.
    pub workspace: Option<String>,
    /// The kind, or null for every kind.
    pub kind: Option<FrictionKind>,
    pub old_mode: Option<Mode>,
    pub new_mode: Option<Mode>,
    pub user_said: String,
    /// The acting session, or null for a global change that named none.
    pub session: Option<String>,
    pub at: String,
}

/// Sets the policy of `scope` for `kind` (`None` for every kind) to `mode`,
/// or clears it with `None`, recording a policy event with the old and new
/// mode, the user's words, and `acting`. The workspace scope needs
/// `workspace`. Setting the mode the policy has, or clearing a policy that
/// doesn't exist, is refused with `NO_CHANGE` (spec FR-027).
pub fn set_policy(
    conn: &Connection,
    scope: Scope,
    workspace: Option<&Workspace>,
    kind: Option<FrictionKind>,
    mode: Option<Mode>,
    user_said: &UserSaid,
    acting: Option<&Session>,
) -> Result<PolicyEvent> {
    let workspace = match scope {
        Scope::Global => None,
        Scope::Workspace => Some(workspace.ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                "a workspace policy needs a workspace; run it in a repository or give --workspace",
            )
        })?),
    };
    let workspace_id = workspace.map(|workspace| workspace.id);
    let kind_name = kind.map(FrictionKind::as_str);
    let old: Option<Mode> = conn
        .query_row(
            "SELECT mode FROM friction_policies
              WHERE scope = ?1 AND IFNULL(workspace_id, 0) = IFNULL(?2, 0)
                AND IFNULL(kind, '') = IFNULL(?3, '')",
            params![scope.as_str(), workspace_id, kind_name],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .map(|mode| mode.parse())
        .transpose()?;
    let subject = format!(
        "the {scope} policy for {}",
        kind.map_or("every kind".to_owned(), |kind| kind.to_string())
    );
    if old == mode {
        let message = match mode {
            Some(mode) => format!("{subject} is already `{mode}`; nothing changed"),
            None => format!("there is no {subject} to clear; nothing changed"),
        };
        return Err(Error::new(ErrorCode::NoChange, message)
            .with_details(serde_json::json!({"scope": scope, "kind": kind, "mode": mode})));
    }
    let now = clock::now();
    let session_id = acting.map(|acting| acting.id);
    conn.execute(
        "DELETE FROM friction_policies
          WHERE scope = ?1 AND IFNULL(workspace_id, 0) = IFNULL(?2, 0)
            AND IFNULL(kind, '') = IFNULL(?3, '')",
        params![scope.as_str(), workspace_id, kind_name],
    )?;
    if let Some(mode) = mode {
        conn.execute(
            "INSERT INTO friction_policies
                 (scope, workspace_id, kind, mode, user_said, session_id, set_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                scope.as_str(),
                workspace_id,
                kind_name,
                mode.as_str(),
                user_said.as_str(),
                session_id,
                now
            ],
        )?;
    }
    conn.execute(
        "INSERT INTO friction_policy_events
             (scope, workspace_id, kind, old_mode, new_mode, user_said, session_id, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            scope.as_str(),
            workspace_id,
            kind_name,
            old.map(Mode::as_str),
            mode.map(Mode::as_str),
            user_said.as_str(),
            session_id,
            now
        ],
    )?;
    Ok(PolicyEvent {
        scope,
        workspace: workspace.map(|workspace| workspace.name.clone()),
        kind,
        old_mode: old,
        new_mode: mode,
        user_said: user_said.as_str().to_owned(),
        session: acting.map(|acting| acting.name.clone()),
        at: now,
    })
}

const EVENT_SELECT: &str = "SELECT ev.scope, w.name, ev.kind, ev.old_mode, ev.new_mode,
        ev.user_said, s.name, ev.at
     FROM friction_policy_events ev
     LEFT JOIN workspaces w ON w.id = ev.workspace_id
     LEFT JOIN sessions s ON s.id = ev.session_id";

fn event_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PolicyEvent> {
    let parse = |index: usize, error: Error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    };
    let scope: String = row.get(0)?;
    let kind: Option<String> = row.get(2)?;
    let old_mode: Option<String> = row.get(3)?;
    let new_mode: Option<String> = row.get(4)?;
    Ok(PolicyEvent {
        scope: scope.parse().map_err(|error| parse(0, error))?,
        workspace: row.get(1)?,
        kind: kind
            .map(|kind| kind.parse())
            .transpose()
            .map_err(|error| parse(2, error))?,
        old_mode: old_mode
            .map(|mode| mode.parse())
            .transpose()
            .map_err(|error| parse(3, error))?,
        new_mode: new_mode
            .map(|mode| mode.parse())
            .transpose()
            .map_err(|error| parse(4, error))?,
        user_said: row.get(5)?,
        session: row.get(6)?,
        at: row.get(7)?,
    })
}

/// The policy events that bear on `workspace`: every global one and the
/// workspace's own, oldest first; only the global ones without a workspace.
pub fn policy_history(
    conn: &Connection,
    workspace: Option<&Workspace>,
) -> Result<Vec<PolicyEvent>> {
    let mut stmt = conn.prepare(&format!(
        "{EVENT_SELECT} WHERE ev.scope = 'global' OR ev.workspace_id = ?1 ORDER BY ev.id"
    ))?;
    let rows = stmt.query_map([workspace.map(|workspace| workspace.id)], event_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A kind's effective policy, as `friction policy` lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KindPolicy {
    pub kind: FrictionKind,
    #[serde(flatten)]
    pub policy: Policy,
}

/// The effective policy of every kind in `workspace`, in
/// [`FrictionKind::ALL`]'s order (spec FR-028).
pub fn policies(conn: &Connection, workspace: &Workspace) -> Result<Vec<KindPolicy>> {
    FrictionKind::ALL
        .into_iter()
        .map(|kind| {
            Ok(KindPolicy {
                kind,
                policy: effective_policy(conn, workspace, kind)?,
            })
        })
        .collect()
}

/// The keys pending in `session`, each as due there, ordered by key.
pub fn pending(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
) -> Result<Vec<FrictionDue>> {
    let threshold = workspace::settings(conn, workspace)?.friction_after();
    let keys: Vec<KeySummary> = {
        let mut stmt = conn.prepare_cached(&format!(
            "{SUMMARY_SELECT} WHERE k.pending_session_id = ?1 ORDER BY k.key"
        ))?;
        stmt.query_map([session.id], |row| summary_from_row(row, threshold))?
            .collect::<rusqlite::Result<_>>()?
    };
    keys.iter()
        .map(|key| due(conn, workspace, key, &session.name))
        .collect()
}

/// Refuses with `FRICTION_PENDING` while any friction key is pending in
/// `session`, listing each with its effective policy and the settle command
/// it allows in `details.friction`, so the agent settles it before it can
/// do `what` ("write again", or "close"). Every session write meets it
/// inside its transaction, after `INSTRUCTIONS_PENDING` and before
/// `ENTRIES_OVERDUE`, and `session close` before its emptiness check;
/// `friction settle` and `instructions ack` skip it (spec FR-024, FR-040,
/// ADR 0006).
pub(crate) fn ensure_none_pending(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    what: &str,
    retry: crate::session_work::Retry<'_>,
) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let pending = pending(conn, workspace, session)?;
    if pending.is_empty() {
        return Ok(());
    }
    let name = &session.name;
    let listed: Vec<String> = pending
        .iter()
        .map(|due| {
            format!(
                "{} ({}, {} of {} occurrences, policy `{}` from {}): {}",
                due.key,
                due.kind,
                due.count,
                due.threshold,
                due.policy.mode,
                due.policy.source.label(due.kind),
                code_span(&due.settle)
            )
        })
        .collect();
    Err(Error::new(
        ErrorCode::FrictionPending,
        format!(
            "the session '{name}' has friction to settle before it can {what}{}; settle each key with the command its policy allows: {}; {} (any key can instead be settled with --outcome dismissed --reason <text>; reads still work)",
            retry.first(name),
            listed.join("; "),
            retry.then(name)
        ),
    )
    .with_details(serde_json::json!({ "friction": pending }))
    .with_hold(
        format!(
            "friction:{}@{}",
            pending
                .iter()
                .map(|due| format!("{}#{}", due.key, due.count))
                .collect::<Vec<_>>()
                .join(","),
            session.write_count
        ),
        format!(
            "Refused: friction {} still holds this session's writes. See {}.",
            pending
                .iter()
                .map(|due| due.key.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            advised_span("orcnotes friction list --pending", &[])
        ),
    ))
}

/// The workspace's friction keys, ordered by key: all of them, only the
/// pending ones with `pending_only`, and only those of `kind` when given
/// (spec FR-029).
pub fn list(
    conn: &Connection,
    workspace: &Workspace,
    pending_only: bool,
    kind: Option<FrictionKind>,
) -> Result<Vec<KeySummary>> {
    let threshold = workspace::settings(conn, workspace)?.friction_after();
    let mut stmt = conn.prepare(&format!(
        "{SUMMARY_SELECT} WHERE k.workspace_id = ?1
            AND (?2 = 0 OR k.pending_session_id IS NOT NULL)
            AND (?3 IS NULL OR k.kind = ?3)
          ORDER BY k.key"
    ))?;
    let rows = stmt.query_map(
        params![workspace.id, pending_only, kind.map(FrictionKind::as_str)],
        |row| summary_from_row(row, threshold),
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A key as the desktop app reads it: the fields `friction list` gives it,
/// with every settlement, oldest first, as `friction show` gives them
/// (spec FR-048, FR-049).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeyOverview {
    #[serde(flatten)]
    pub key: KeySummary,
    pub settlements: Vec<Settlement>,
}

/// A workspace's friction as the desktop app reads it: every key, ordered
/// by key, and the effective policy of every kind with where it comes
/// from, under the field names `friction list` and `friction policy` use
/// (ADR 0010).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrictionOverview {
    pub keys: Vec<KeyOverview>,
    pub policies: Vec<KindPolicy>,
}

/// The workspace's friction keys with their settlements, and the effective
/// policy of every kind (spec FR-048).
pub fn overview(conn: &Connection, workspace: &Workspace) -> Result<FrictionOverview> {
    let keys = list(conn, workspace, false, None)?
        .into_iter()
        .map(|key| {
            let settlements = settlements(conn, "st.key_id = ?1", params![key.row])?;
            Ok(KeyOverview { key, settlements })
        })
        .collect::<Result<_>>()?;
    Ok(FrictionOverview {
        keys,
        policies: policies(conn, workspace)?,
    })
}

/// A key with every occurrence and settlement, oldest first, as `friction
/// show` prints it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeyDetail {
    pub key: KeySummary,
    pub occurrences: Vec<Occurrence>,
    pub settlements: Vec<Settlement>,
}

/// `key` with its occurrences and settlements. A key the workspace hasn't
/// recorded is refused with `INVALID_INPUT`.
pub fn show(conn: &Connection, workspace: &Workspace, key: &FrictionKey) -> Result<KeyDetail> {
    let row: i64 = conn
        .query_row(
            "SELECT id FROM friction_keys WHERE workspace_id = ?1 AND key = ?2",
            params![workspace.id, key.as_str()],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "no friction key {} is recorded in this workspace; run {} to see its keys",
                    key.as_str(),
                    advised_span("orcnotes friction list", &[])
                ),
            )
        })?;
    Ok(KeyDetail {
        key: summary(conn, workspace, row)?,
        occurrences: occurrences(conn, "o.key_id = ?1", params![row])?,
        settlements: settlements(conn, "st.key_id = ?1", params![row])?,
    })
}

const OCCURRENCE_SELECT: &str = "SELECT k.key, k.kind, s.name, o.note, o.recorded_at
     FROM friction_occurrences o
     JOIN friction_keys k ON k.id = o.key_id
     JOIN sessions s ON s.id = o.session_id";

fn occurrences(
    conn: &Connection,
    filter: &str,
    params: &[&dyn rusqlite::ToSql],
) -> Result<Vec<Occurrence>> {
    let mut stmt = conn.prepare(&format!("{OCCURRENCE_SELECT} WHERE {filter} ORDER BY o.id"))?;
    let rows = stmt.query_map(params, |row| {
        Ok(Occurrence {
            key: row.get(0)?,
            kind: parse_column(row, 1)?,
            session: row.get(2)?,
            note: row.get(3)?,
            recorded_at: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

const SETTLEMENT_SELECT: &str = "SELECT k.key, k.kind, s.name, st.outcome, st.note, st.link,
        (SELECT i.number FROM instructions i WHERE i.id = st.instruction_id), st.reason,
        (SELECT COUNT(*) FROM friction_occurrences o
          WHERE o.key_id = st.key_id AND o.id <= st.covers_occurrence_id
            AND o.id > IFNULL((SELECT MAX(p.covers_occurrence_id) FROM friction_settlements p
                                WHERE p.key_id = st.key_id AND p.id < st.id), 0)),
        st.settled_at
     FROM friction_settlements st
     JOIN friction_keys k ON k.id = st.key_id
     JOIN sessions s ON s.id = st.session_id";

fn settlements(
    conn: &Connection,
    filter: &str,
    params: &[&dyn rusqlite::ToSql],
) -> Result<Vec<Settlement>> {
    let mut stmt = conn.prepare(&format!(
        "{SETTLEMENT_SELECT} WHERE {filter} ORDER BY st.id"
    ))?;
    let rows = stmt.query_map(params, |row| {
        Ok(Settlement {
            key: row.get(0)?,
            kind: parse_column(row, 1)?,
            session: row.get(2)?,
            outcome: parse_column(row, 3)?,
            note: row.get(4)?,
            link: row.get(5)?,
            instruction: row
                .get::<_, Option<i64>>(6)?
                .map(|number| format!("i{number}")),
            reason: row.get(7)?,
            count: row.get(8)?,
            settled_at: row.get(9)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Reads column `index` as text and parses it.
fn parse_column<T: FromStr<Err = Error>>(
    row: &rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    text.parse().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

/// The friction recorded in a window, as `changes` lists it under
/// `Friction` (spec FR-030).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FrictionChanges {
    pub occurrences: Vec<Occurrence>,
    pub settlements: Vec<Settlement>,
    pub policy_events: Vec<PolicyEvent>,
}

impl FrictionChanges {
    pub fn is_empty(&self) -> bool {
        self.occurrences.is_empty() && self.settlements.is_empty() && self.policy_events.is_empty()
    }
}

/// The workspace's friction occurrences, settlements, and policy events
/// (global and its own) this machine received after the time `after`,
/// oldest first, made in the session `session_row` when given.
pub fn changes_since(
    conn: &Connection,
    workspace: &Workspace,
    after: &str,
    session_row: Option<i64>,
) -> Result<FrictionChanges> {
    Ok(FrictionChanges {
        occurrences: occurrences(
            conn,
            "k.workspace_id = ?1 AND COALESCE(o.applied_at, o.recorded_at) > ?2
             AND (?3 IS NULL OR o.session_id = ?3)",
            params![workspace.id, after, session_row],
        )?,
        settlements: settlements(
            conn,
            "k.workspace_id = ?1 AND COALESCE(st.applied_at, st.settled_at) > ?2
             AND (?3 IS NULL OR st.session_id = ?3)",
            params![workspace.id, after, session_row],
        )?,
        policy_events: {
            let mut stmt = conn.prepare(&format!(
                "{EVENT_SELECT} WHERE (ev.scope = 'global' OR ev.workspace_id = ?1)
                    AND COALESCE(ev.applied_at, ev.at) > ?2 AND (?3 IS NULL OR ev.session_id = ?3)
                  ORDER BY ev.id"
            ))?;
            stmt.query_map(params![workspace.id, after, session_row], event_from_row)?
                .collect::<rusqlite::Result<_>>()?
        },
    })
}
