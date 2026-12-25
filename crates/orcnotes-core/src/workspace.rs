//! Workspaces: one per repository, or named for work outside any repository
//! (spec FR-003 to FR-006).

use crate::baseline;
use crate::clock;
use crate::detect::Locator;
use crate::error::{Error, ErrorCode, Result};
use crate::instruction;
use crate::session::Session;
use crate::types::{StalenessRule, UserSaid, slugify, validate_slug};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// A workspace as agents see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Workspace {
    #[serde(skip)]
    pub id: i64,
    pub name: String,
    pub repo_root: Option<String>,
    pub created_at: String,
    pub last_activity_at: Option<String>,
    /// Its idle-after staleness rule: a session idle longer than this is
    /// stale (spec FR-041). Shown as a duration such as `3d`, or null, when
    /// the default applies ([`crate::staleness::IdleAfter`]).
    pub idle_after: Option<StalenessRule>,
}

const SELECT: &str = "SELECT w.id, w.name, w.repo_root, w.created_at,
        (SELECT MAX(s.last_activity_at) FROM sessions s
          WHERE s.workspace_id = w.id AND s.deleted_at IS NULL),
        w.session_idle_after_secs
     FROM workspaces w";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Workspace> {
    Ok(Workspace {
        id: row.get(0)?,
        name: row.get(1)?,
        repo_root: row.get(2)?,
        created_at: row.get(3)?,
        last_activity_at: row.get(4)?,
        idle_after: crate::workflow::stored_rule(row.get(5)?),
    })
}

/// Sets or, with `None`, clears the workspace's idle-after rule for its
/// sessions (spec FR-041). Setting the rule it already has, or clearing a
/// rule it doesn't have, is refused with `NO_CHANGE` (spec FR-029).
pub fn set_idle_after(
    conn: &Connection,
    workspace: &Workspace,
    rule: Option<StalenessRule>,
) -> Result<Workspace> {
    if apply_idle_after(conn, workspace, rule)?.is_none() {
        return Err(
            Error::new(ErrorCode::NoChange, idle_after_unchanged(workspace, rule))
                .with_details(serde_json::json!({"workspace": workspace.name, "idle_after": rule})),
        );
    }
    reread(conn, workspace)
}

/// Stores the idle-after rule `rule`, returning the rule it had, in
/// seconds, when it changed, or `None` when it didn't.
fn apply_idle_after(
    conn: &Connection,
    workspace: &Workspace,
    rule: Option<StalenessRule>,
) -> Result<Option<Option<i64>>> {
    let current: Option<i64> = conn.query_row(
        "SELECT session_idle_after_secs FROM workspaces WHERE id = ?1",
        [workspace.id],
        |row| row.get(0),
    )?;
    if current == rule.map(StalenessRule::secs) {
        return Ok(None);
    }
    conn.execute(
        "UPDATE workspaces SET session_idle_after_secs = ?2 WHERE id = ?1",
        params![workspace.id, rule.map(StalenessRule::secs)],
    )?;
    Ok(Some(current))
}

fn idle_after_unchanged(workspace: &Workspace, rule: Option<StalenessRule>) -> String {
    match rule {
        Some(rule) => format!(
            "the workspace '{}' already has the idle-after rule {rule}; nothing changed",
            workspace.name
        ),
        None => format!(
            "the workspace '{}' has no idle-after rule to clear, so the default, {}, already applies; nothing changed",
            workspace.name,
            StalenessRule::DEFAULT_IDLE_AFTER
        ),
    }
}

fn reread(conn: &Connection, workspace: &Workspace) -> Result<Workspace> {
    Ok(conn.query_row(
        &format!("{SELECT} WHERE w.id = ?1"),
        [workspace.id],
        from_row,
    )?)
}

/// A workspace threshold that decides when Orc Notes brings something that
/// slipped back to the agent (ADR 0010). Each is null in the database for its
/// default, and only the user's words change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Threshold {
    /// How many log lines may name an entry after its next step last changed
    /// or was confirmed before the entry is drifting.
    #[serde(rename = "drift_after")]
    DriftAfter,
    /// How many occurrences of a friction key make it pending.
    #[serde(rename = "friction_after")]
    FrictionAfter,
    /// How many session writes after a checkpoint opened make the next one
    /// due.
    #[serde(rename = "checkpoint_every")]
    CheckpointEvery,
    /// How many seconds must pass after a checkpoint is settled before the
    /// next one is due.
    #[serde(rename = "checkpoint_min_interval_secs")]
    CheckpointMinInterval,
    /// How many session writes after a session's latest start, resume,
    /// reopen, or context check bring its context check due (retro-findings
    /// FR-120).
    #[serde(rename = "context_check_every")]
    ContextCheckEvery,
    /// How many seconds of active time after a session's latest start,
    /// resume, reopen, or context check bring its context check due
    /// (retro-findings FR-120, FR-121).
    #[serde(rename = "context_check_after_secs")]
    ContextCheckAfter,
    /// How many seconds before an entry's deadline it is near
    /// (wake-triggers-deadlines FR-015).
    #[serde(rename = "deadline_warning_secs")]
    DeadlineWarning,
}

impl Threshold {
    /// Every threshold, in the order `workspace show` lists them.
    pub const ALL: [Threshold; 7] = [
        Threshold::DriftAfter,
        Threshold::FrictionAfter,
        Threshold::CheckpointEvery,
        Threshold::CheckpointMinInterval,
        Threshold::ContextCheckEvery,
        Threshold::ContextCheckAfter,
        Threshold::DeadlineWarning,
    ];

    /// Its name, which is its column in `workspaces` and its `setting` in
    /// `workspace_setting_events`.
    pub fn as_str(self) -> &'static str {
        match self {
            Threshold::DriftAfter => "drift_after",
            Threshold::FrictionAfter => "friction_after",
            Threshold::CheckpointEvery => "checkpoint_every",
            Threshold::CheckpointMinInterval => "checkpoint_min_interval_secs",
            Threshold::ContextCheckEvery => "context_check_every",
            Threshold::ContextCheckAfter => "context_check_after_secs",
            Threshold::DeadlineWarning => "deadline_warning_secs",
        }
    }

    /// The value it has while the workspace hasn't set it: 3 log lines, 3
    /// occurrences, 10 writes, 20 minutes, and, for the context check, 25
    /// writes and 60 minutes of active writing (retro-findings FR-120), and
    /// a deadline warning of two days (wake-triggers-deadlines FR-015).
    pub fn default_value(self) -> i64 {
        match self {
            Threshold::DriftAfter | Threshold::FrictionAfter => 3,
            Threshold::CheckpointEvery => 10,
            Threshold::CheckpointMinInterval => 1_200,
            Threshold::ContextCheckEvery => 25,
            Threshold::ContextCheckAfter => 3_600,
            Threshold::DeadlineWarning => 172_800,
        }
    }

    /// Whether its value is a duration in seconds rather than a count.
    pub fn is_duration(self) -> bool {
        matches!(
            self,
            Threshold::CheckpointMinInterval
                | Threshold::ContextCheckAfter
                | Threshold::DeadlineWarning
        )
    }

    /// The `workspace set` flag that sets it.
    pub fn flag(self) -> &'static str {
        match self {
            Threshold::DriftAfter => "--drift-after",
            Threshold::FrictionAfter => "--friction-after",
            Threshold::CheckpointEvery => "--checkpoint-every",
            Threshold::CheckpointMinInterval => "--checkpoint-min-interval",
            Threshold::ContextCheckEvery => "--context-check-every",
            Threshold::ContextCheckAfter => "--context-check-after",
            Threshold::DeadlineWarning => "--deadline-warning",
        }
    }

    /// Parses the value given to its flag: a whole number of at least 1, or
    /// for a duration threshold a duration above zero such as `30m`, in
    /// seconds. Anything else is refused with `INVALID_INPUT`.
    pub fn parse(self, text: &str) -> Result<i64> {
        let flag = self.flag();
        let value = match self {
            _ if self.is_duration() => crate::clock::parse_duration(text)
                .map(|duration| duration.whole_seconds())
                .ok_or_else(|| {
                    Error::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "{flag} '{text}' isn't a duration; use a whole number with s, m, h, or d, such as 20m or 1h"
                        ),
                    )
                })?,
            _ => text.parse::<i64>().map_err(|_| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!("{flag} '{text}' isn't a whole number; give one of at least 1"),
                )
            })?,
        };
        self.validate(value)?;
        Ok(value)
    }

    /// Refuses a value below 1 with `INVALID_INPUT`.
    fn validate(self, value: i64) -> Result<()> {
        let flag = self.flag();
        if self == Threshold::DeadlineWarning && value > MAX_DEADLINE_WARNING_SECS {
            // A warning this long would reach past the last time that can
            // be stored and warn of nothing (review round 1 of #236, L2).
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("{flag} must be at most 3650d (ten years), not {value}s"),
            ));
        }
        if value >= 1 {
            return Ok(());
        }
        let message = if self.is_duration() {
            format!("{flag} must be a duration above zero, such as 20m, not {value}s")
        } else {
            format!("{flag} must be a whole number of at least 1, not {value}")
        };
        Err(Error::new(ErrorCode::InvalidInput, message))
    }

    fn index(self) -> usize {
        match self {
            Threshold::DriftAfter => 0,
            Threshold::FrictionAfter => 1,
            Threshold::CheckpointEvery => 2,
            Threshold::CheckpointMinInterval => 3,
            Threshold::ContextCheckEvery => 4,
            Threshold::ContextCheckAfter => 5,
            Threshold::DeadlineWarning => 6,
        }
    }

    fn parse_stored(text: &str) -> Option<Threshold> {
        Threshold::ALL.into_iter().find(|t| t.as_str() == text)
    }
}

/// A workspace's tracking thresholds, as stored: each is the workspace's own
/// value or, when it has none, the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackingSettings {
    stored: [Option<i64>; 7],
}

impl TrackingSettings {
    /// The effective value of `threshold`.
    pub fn get(&self, threshold: Threshold) -> i64 {
        self.stored[threshold.index()].unwrap_or_else(|| threshold.default_value())
    }

    /// Whether `threshold` has its default, because the workspace never set it
    /// or cleared it.
    pub fn is_default(&self, threshold: Threshold) -> bool {
        self.stored[threshold.index()].is_none()
    }

    /// The workspace's own value of `threshold`, or `None` for the default.
    pub fn stored(&self, threshold: Threshold) -> Option<i64> {
        self.stored[threshold.index()]
    }

    pub fn drift_after(&self) -> i64 {
        self.get(Threshold::DriftAfter)
    }

    pub fn friction_after(&self) -> i64 {
        self.get(Threshold::FrictionAfter)
    }

    pub fn checkpoint_every(&self) -> i64 {
        self.get(Threshold::CheckpointEvery)
    }

    pub fn checkpoint_min_interval_secs(&self) -> i64 {
        self.get(Threshold::CheckpointMinInterval)
    }

    pub fn context_check_every(&self) -> i64 {
        self.get(Threshold::ContextCheckEvery)
    }

    pub fn context_check_after_secs(&self) -> i64 {
        self.get(Threshold::ContextCheckAfter)
    }
}

/// The workspace's tracking thresholds (ADR 0010).
pub fn settings(conn: &Connection, workspace: &Workspace) -> Result<TrackingSettings> {
    Ok(conn.query_row(
        "SELECT drift_after, friction_after, checkpoint_every, checkpoint_min_interval_secs,
                context_check_every, context_check_after_secs, deadline_warning_secs
           FROM workspaces WHERE id = ?1",
        [workspace.id],
        |row| {
            Ok(TrackingSettings {
                stored: [
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ],
            })
        },
    )?)
}

/// One recorded change of a threshold: its old and new value (`None` for the
/// default), the user's words that asked for it, the acting session, and
/// when.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingEvent {
    pub setting: Threshold,
    pub old: Option<i64>,
    pub new: Option<i64>,
    pub user_said: String,
    pub session: String,
    pub at: String,
}

/// A threshold as `workspace show` presents it: its effective value, whether
/// it is the default, and its latest recorded change, if any.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThresholdView {
    #[serde(skip)]
    pub threshold: Threshold,
    pub value: i64,
    pub default: bool,
    pub last_change: Option<SettingEvent>,
}

/// Every threshold of the workspace, in [`Threshold::ALL`]'s order, with its
/// latest change.
pub fn threshold_views(conn: &Connection, workspace: &Workspace) -> Result<Vec<ThresholdView>> {
    let current = settings(conn, workspace)?;
    let mut stmt = conn.prepare(
        "SELECT e.setting, e.old_value, e.new_value, e.user_said, s.name, e.at
           FROM workspace_setting_events e JOIN sessions s ON s.id = e.session_id
          WHERE e.workspace_id = ?1 AND e.setting = ?2
          ORDER BY e.id DESC LIMIT 1",
    )?;
    Threshold::ALL
        .into_iter()
        .map(|threshold| {
            let last_change = stmt
                .query_row(params![workspace.id, threshold.as_str()], event_from_row)
                .optional()?;
            Ok(ThresholdView {
                threshold,
                value: current.get(threshold),
                default: current.is_default(threshold),
                last_change,
            })
        })
        .collect()
}

fn event_from_row(row: &Row<'_>) -> rusqlite::Result<SettingEvent> {
    let setting: String = row.get(0)?;
    Ok(SettingEvent {
        setting: Threshold::parse_stored(&setting).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                format!("unknown workspace setting '{setting}'").into(),
            )
        })?,
        old: row.get(1)?,
        new: row.get(2)?,
        user_said: row.get(3)?,
        session: row.get(4)?,
        at: row.get(5)?,
    })
}

/// A change of one threshold to a value, or with `None` back to its default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThresholdChange {
    pub threshold: Threshold,
    pub value: Option<i64>,
}

/// The longest deadline warning: ten years.
pub const MAX_DEADLINE_WARNING_SECS: i64 = 3650 * 86_400;

impl ThresholdChange {
    pub fn new(threshold: Threshold, value: Option<i64>) -> ThresholdChange {
        ThresholdChange { threshold, value }
    }
}

/// What `workspace set` changes: the idle-after rule (`Some(None)` clears
/// it), any thresholds, and the user's words, which every threshold change
/// requires.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingsChange {
    pub idle_after: Option<Option<StalenessRule>>,
    pub thresholds: Vec<ThresholdChange>,
    pub user_said: Option<UserSaid>,
}

/// The workspace after [`set_settings`], whether its idle-after rule
/// changed, and one event per threshold it changed.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsChanged {
    pub workspace: Workspace,
    pub idle_changed: bool,
    pub settings: TrackingSettings,
    pub events: Vec<SettingEvent>,
}

/// Changes the workspace's idle-after rule and thresholds in the acting
/// session. A threshold change without the user's words, or with a value
/// below 1, is refused with `INVALID_INPUT`. Each threshold that changes
/// records a setting event with the user's words. A call is refused as a
/// whole with `NO_CHANGE`, writing nothing, when any value it gives would
/// change nothing: the idle-after rule the workspace already has, a
/// threshold given its current effective value (the default while it has
/// never been set included), or cleared while at its default. The refusal
/// names each such flag (ADR 0010).
pub fn set_settings(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    change: &SettingsChange,
) -> Result<SettingsChanged> {
    let user_said = match (&change.user_said, change.thresholds.first()) {
        (Some(words), _) => Some(words),
        (None, Some(first)) => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "changing {} needs the user's words that asked for it: pass --user-said <text>",
                    first.threshold.as_str()
                ),
            ));
        }
        (None, None) => None,
    };
    for threshold in &change.thresholds {
        if let Some(value) = threshold.value {
            threshold.threshold.validate(value)?;
        }
    }

    let idle_old = match change.idle_after {
        Some(rule) => apply_idle_after(conn, workspace, rule)?,
        None => None,
    };
    let idle_changed = idle_old.is_some();
    let before = settings(conn, workspace)?;
    let unchanged: Vec<&ThresholdChange> = change
        .thresholds
        .iter()
        .filter(|threshold| match threshold.value {
            Some(value) => before.get(threshold.threshold) == value,
            None => before.stored(threshold.threshold).is_none(),
        })
        .collect();
    let idle_unchanged = change.idle_after.filter(|_| !idle_changed);
    if idle_unchanged.is_some() || !unchanged.is_empty() {
        let given = usize::from(change.idle_after.is_some()) + change.thresholds.len();
        let named = usize::from(idle_unchanged.is_some()) + unchanged.len();
        return Err(nothing_changed(
            workspace,
            idle_unchanged,
            &unchanged,
            &before,
            named < given,
        ));
    }
    let now = clock::now();
    // An idle-after change is kept as a setting event too, with the user's
    // words when the change gave some (sync-service FR-014).
    if let (Some(old), Some(rule)) = (idle_old, change.idle_after) {
        conn.execute(
            "INSERT INTO workspace_setting_events
                 (workspace_id, setting, old_value, new_value, user_said, session_id, at)
             VALUES (?1, 'session_idle_after_secs', ?2, ?3, ?4, ?5, ?6)",
            params![
                workspace.id,
                old,
                rule.map(StalenessRule::secs),
                user_said.map(|words| words.as_str()),
                acting.id,
                now
            ],
        )?;
    }
    let mut events = Vec::new();
    for threshold in &change.thresholds {
        let old = before.stored(threshold.threshold);
        let words = user_said.expect("checked above").as_str();
        conn.execute(
            &format!(
                "UPDATE workspaces SET {} = ?2 WHERE id = ?1",
                threshold.threshold.as_str()
            ),
            params![workspace.id, threshold.value],
        )?;
        conn.execute(
            "INSERT INTO workspace_setting_events
                 (workspace_id, setting, old_value, new_value, user_said, session_id, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                workspace.id,
                threshold.threshold.as_str(),
                old,
                threshold.value,
                words,
                acting.id,
                now
            ],
        )?;
        events.push(SettingEvent {
            setting: threshold.threshold,
            old,
            new: threshold.value,
            user_said: words.to_owned(),
            session: acting.name.clone(),
            at: now.clone(),
        });
    }

    Ok(SettingsChanged {
        workspace: reread(conn, workspace)?,
        idle_changed,
        settings: settings(conn, workspace)?,
        events,
    })
}

/// The `NO_CHANGE` refusal of a `workspace set` that gives values the
/// workspace already has: `idle_after` (`Some(None)` for no rule) and
/// `thresholds`. It names each such value and its flag, in `details.flags`
/// too, and, when the call gave `others` that would change, says to run it
/// again without the flags named.
fn nothing_changed(
    workspace: &Workspace,
    idle_after: Option<Option<StalenessRule>>,
    thresholds: &[&ThresholdChange],
    current: &TrackingSettings,
    others: bool,
) -> Error {
    let mut parts = Vec::new();
    let mut flags = Vec::new();
    if let Some(rule) = idle_after {
        let (part, flag) = match rule {
            Some(rule) => (
                format!("the idle-after rule {rule}"),
                "--idle-after".to_owned(),
            ),
            None => (
                "no idle-after rule".to_owned(),
                "--clear-idle-after".to_owned(),
            ),
        };
        parts.push(format!("{part} ({flag})"));
        flags.push(flag);
    }
    let mut unchanged = serde_json::Map::new();
    for threshold in thresholds {
        let name = threshold.threshold.as_str();
        let flag = threshold.threshold.flag();
        let (part, flag) = match threshold.value {
            Some(value) if current.is_default(threshold.threshold) => {
                (format!("{name} {value} (the default)"), flag.to_owned())
            }
            Some(value) => (format!("{name} {value}"), flag.to_owned()),
            None => (
                format!(
                    "the default {name} ({})",
                    threshold.threshold.default_value()
                ),
                format!("--clear-{}", flag.trim_start_matches("--")),
            ),
        };
        parts.push(format!("{part} ({flag})"));
        flags.push(flag);
        unchanged.insert(
            name.to_owned(),
            serde_json::json!({
                "value": current.get(threshold.threshold),
                "default": current.is_default(threshold.threshold),
            }),
        );
    }
    let advice = if others {
        format!(
            "; nothing was written, so run the command again without {}",
            flags.join(", ")
        )
    } else {
        "; nothing changed".to_owned()
    };
    Error::new(
        ErrorCode::NoChange,
        format!(
            "the workspace '{}' already has {}{advice}",
            workspace.name,
            parts.join(", ")
        ),
    )
    .with_details(serde_json::json!({
        "workspace": workspace.name,
        "idle_after": idle_after.flatten(),
        "thresholds": unchanged,
        "flags": flags,
    }))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Deletes a workspace: see [`crate::deletion::delete`].
pub use crate::deletion::delete;

/// Finds the workspace a locator names, without creating it. A repository or
/// name the record of deletions names is refused with `WORKSPACE_DELETED`
/// (workspace-delete FR-008).
pub fn find(conn: &Connection, locator: &Locator) -> Result<Workspace> {
    find_live(conn, locator).map_err(|error| match locator {
        Locator::Repository(root) => {
            let root = path_text(root);
            crate::deletion::explain(conn, error, crate::deletion::Lookup::Repository(&root))
        }
        Locator::Named(name) => {
            crate::deletion::explain(conn, error, crate::deletion::Lookup::Name(name))
        }
        Locator::RepositoryNamed { .. } => error,
    })
}

fn find_live(conn: &Connection, locator: &Locator) -> Result<Workspace> {
    match locator {
        Locator::Repository(root) => match find_by_root(conn, root)? {
            Some(found) => Ok(found),
            None => Err(match unlinked_for(conn, root)?.filter(|_| crate::sync::SHARING) {
                Some(name) => Error::new(
                    ErrorCode::WorkspaceNotLinked,
                    format!(
                        "the repository at {} isn't linked to a workspace here, but the synced workspace '{name}' is for the same Git remote; link this checkout to it with `orcnotes workspace link {name} --reason '<why>'`",
                        root.display()
                    ),
                )
                .with_details(serde_json::json!({"workspace": name, "repo_root": path_text(root)})),
                None => Error::new(
                    ErrorCode::WorkspaceNotInitialised,
                    format!(
                        "the repository at {} has no Orc Notes workspace yet; run `orcnotes init`",
                        root.display()
                    ),
                ),
            }),
        },
        Locator::Named(name) => find_by_name(conn, name),
        Locator::RepositoryNamed { root, name } => {
            let own = find_by_root(conn, root)?;
            match own {
                Some(own) if own.name == *name => Ok(own),
                Some(own) => match former_rename(conn, name)? {
                    Some(rename) if rename.workspace.id == own.id => {
                        Err(renamed(&rename, RENAMED_INSIDE_ADVICE))
                    }
                    _ => Err(mismatch(root, name, Some(&own))),
                },
                None => Err(mismatch(root, name, None)),
            }
        }
    }
}

/// The synced workspace with no checkout on this machine whose Git remote
/// is the repository's at `root`, if there is one: another machine's
/// workspace for the same repository, which this checkout must be linked
/// to before it can be written (sync-service FR-014).
fn unlinked_for(conn: &Connection, root: &Path) -> Result<Option<String>> {
    let Some(remote) = crate::detect::git_remote(root) else {
        return Ok(None);
    };
    Ok(conn
        .query_row(
            "SELECT name FROM workspaces WHERE repo_root IS NULL AND remote_url = ?1 ORDER BY id LIMIT 1",
            [remote],
            |row| row.get(0),
        )
        .optional()?)
}

/// Links the checkout at `root` to the synced workspace `name`, which has
/// no checkout on this machine (sync-service FR-014). A checkout that
/// already has a workspace here keeps it: the two stay separate until the
/// owner chooses, so the link is refused. A workspace whose Git remote isn't
/// the checkout's is refused too.
pub fn link(conn: &Connection, root: &Path, name: &str) -> Result<Workspace> {
    if let Some(own) = find_by_root(conn, root)? {
        return Err(Error::new(
            ErrorCode::WorkspaceExists,
            format!(
                "the repository at {} already has the workspace '{}' on this machine, which stays separate from '{name}'; linking it to another workspace needs the owner to choose which one this checkout keeps, so ask them",
                root.display(),
                own.name
            ),
        )
        .with_details(serde_json::json!({"workspace": own.name, "requested": name})));
    }
    let target = find_by_name(conn, name)?;
    if let Some(linked) = &target.repo_root {
        return Err(Error::new(
            ErrorCode::WorkspaceExists,
            format!(
                "the workspace '{name}' is already linked to the checkout at {linked} on this machine; run Orc Notes there"
            ),
        ));
    }
    let (stored_remote, received): (Option<String>, Option<String>) = conn.query_row(
        "SELECT remote_url, received_at FROM workspaces WHERE id = ?1",
        [target.id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if received.is_none() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "the workspace '{name}' was made on this machine, not received from another, so there's no checkout to link it to; a workspace made here with `orcnotes init --workspace` stays outside any repository"
            ),
        ));
    }
    let remote = crate::detect::git_remote(root);
    match (&stored_remote, &remote) {
        (Some(stored), Some(here)) if stored != here => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the workspace '{name}' is for the Git remote {stored}, but this checkout's is {here}; run `orcnotes workspace link {name} --reason '<why>'` in a checkout of {stored}"
                ),
            ));
        }
        (Some(stored), None) => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the workspace '{name}' is for the Git remote {stored}, but this checkout has no `origin`; run `orcnotes workspace link {name} --reason '<why>'` in a checkout of {stored}"
                ),
            ));
        }
        _ => {}
    }
    // Only this machine's checkout changes: the workspace's Git remote is
    // the writer's, which a link here never changes.
    conn.execute(
        "UPDATE workspaces SET repo_root = ?2 WHERE id = ?1",
        params![target.id, path_text(root)],
    )?;
    reread(conn, &target)
}

/// The workspace whose checkout on this machine is `root`, if one is.
pub fn find_by_root(conn: &Connection, root: &Path) -> Result<Option<Workspace>> {
    Ok(conn
        .query_row(
            &format!("{SELECT} WHERE w.repo_root = ?1"),
            [path_text(root)],
            from_row,
        )
        .optional()?)
}

/// The refusal for `--workspace` naming another workspace than the
/// repository's: the override is only for work outside any repository.
fn mismatch(root: &Path, named: &str, own: Option<&Workspace>) -> Error {
    let own_text = match own {
        Some(own) => format!("whose workspace is '{}'", own.name),
        None => "which has no workspace yet".to_owned(),
    };
    Error::new(
        ErrorCode::WorkspaceMismatch,
        format!(
            "--workspace names '{named}', but this folder is inside the repository at {} {own_text}; --workspace is only for work outside any repository, so leave it out here",
            root.display()
        ),
    )
    .with_details(serde_json::json!({
        "workspace": named,
        "repository_workspace": own.map(|own| own.name.clone()),
        "repo_root": path_text(root),
    }))
}

/// Finds a workspace by name. A live workspace with the name wins; a name a
/// workspace had before a rename is refused with `WORKSPACE_RENAMED`, naming
/// the name it has now (workspace-rename FR-008).
pub fn find_by_name(conn: &Connection, name: &str) -> Result<Workspace> {
    if let Some(found) = conn
        .query_row(&format!("{SELECT} WHERE w.name = ?1"), [name], from_row)
        .optional()?
    {
        return Ok(found);
    }
    if let Some(rename) = former_rename(conn, name)? {
        return Err(renamed(
            &rename,
            &format!("use '{}' from now on", rename.workspace.name),
        ));
    }
    Err(Error::new(
        ErrorCode::WorkspaceNotFound,
        format!(
            "no workspace is named '{name}'; run `orcnotes workspace list`, or `orcnotes init --workspace {name}` to create it"
        ),
    )
    // The CLI turns it into WORKSPACE_ON_OTHER_MACHINE when only another
    // machine's copy holds the name (sync-service FR-028).
    .with_details(serde_json::json!({"workspace": name})))
}

/// Refuses `orcnotes init --from <name>` when `name` is another machine's
/// workspace linked here, with `WORKSPACE_ON_OTHER_MACHINE`: a copy made
/// from it names a source the other machines' copies of this one don't
/// hold, and deleting it couldn't find the copy, since only this machine's
/// outbox says what it copied (workspace-delete FR-010, review of #184).
/// A name no workspace here has is left for `init` to refuse. In a copy each
/// workspace is another machine's, so only the writer judges this (#372).
pub fn refuse_received_source(conn: &Connection, name: &str) -> Result<()> {
    crate::sync::scope::judged_by_its_writer(|| refuse_received(conn, name))
}

fn refuse_received(conn: &Connection, name: &str) -> Result<()> {
    let received: Option<i64> = conn
        .query_row(
            "SELECT id FROM workspaces WHERE name = ?1 AND received_at IS NOT NULL",
            [name],
            |row| row.get(0),
        )
        .optional()?;
    let Some(id) = received else {
        return Ok(());
    };
    let machine: Option<String> = conn
        .query_row(
            "SELECT m.name FROM sessions s JOIN machines m ON m.id = s.machine_id
              WHERE s.workspace_id = ?1 ORDER BY s.id LIMIT 1",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    let owner = machine.as_deref().unwrap_or("another machine");
    Err(Error::new(
        ErrorCode::WorkspaceOnOtherMachine,
        format!(
            "the workspace '{name}' belongs to {owner}, linked here from it, so it can't be copied from on this machine; run `orcnotes init --from {name}` on {owner}, or copy from a workspace this machine made"
        ),
    )
    .with_details(serde_json::json!({"workspace": name, "machine": machine})))
}

/// What a workspace's location is: its repository's root, or the folder a
/// workspace outside any repository was made in (workspace-locations FR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocationKind {
    Repository,
    Folder,
}

impl LocationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LocationKind::Repository => "repository",
            LocationKind::Folder => "folder",
        }
    }
}

/// Where a workspace lives on the machine whose database, or read-only copy,
/// holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Location {
    pub path: String,
    pub kind: LocationKind,
}

/// The `sync_state` key holding the folder of the workspace with global ID
/// `gid`: machine-local, never sent as rows (ADR 0002's note of 2026-12-04).
fn folder_key(gid: &str) -> String {
    format!("folder:{gid}")
}

/// The workspace's location: `repo_root` when it's set, else the folder
/// recorded for it, else none. It reads the same way from this machine's
/// database and from a read-only copy of another machine.
pub fn location(conn: &Connection, workspace: &Workspace) -> Result<Option<Location>> {
    if let Some(root) = &workspace.repo_root {
        return Ok(Some(Location {
            path: root.clone(),
            kind: LocationKind::Repository,
        }));
    }
    let Some(gid) = gid(conn, workspace)? else {
        return Ok(None);
    };
    let value = |key: String| -> Result<Option<String>> {
        Ok(conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()?)
    };
    if let Some(path) = value(folder_key(&gid))? {
        return Ok(Some(Location {
            path,
            kind: LocationKind::Folder,
        }));
    }
    // What the machine that sent the workspace said, last: a checkout this
    // machine links, or a folder it records, comes first.
    Ok(value(sent_key(&gid))?.and_then(|sent| serde_json::from_str(&sent).ok()))
}

/// The `sync_state` key holding the location the machine that sent the
/// workspace with global ID `gid` gave it, kept apart from this machine's
/// own `repo_root` and folder, so a sender's checkout never stands for one
/// here.
fn sent_key(gid: &str) -> String {
    format!("location:{gid}")
}

/// Records `folder` as the folder of `workspace`, a workspace outside any
/// repository, when it has no location yet; a folder once recorded never
/// changes (workspace-locations FR-002). Returns whether it recorded one.
pub fn record_folder(conn: &Connection, workspace: &Workspace, folder: &Path) -> Result<bool> {
    if workspace.repo_root.is_some() {
        return Ok(false);
    }
    let Some(gid) = gid(conn, workspace)? else {
        return Ok(false);
    };
    let inserted = conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO NOTHING",
        params![folder_key(&gid), path_text(folder)],
    )?;
    Ok(inserted > 0)
}

/// Keeps the location of the workspace with global ID `gid`, as another
/// machine sent it in `workspace.locate`, under its own `location:` key: it
/// never sets `repo_root` or the `folder:` key, which say where the workspace
/// lives on the machine whose database this is (workspace-locations FR-004). A location for a workspace the copy doesn't
/// hold changes nothing and doesn't stop the copy: it says only where a
/// workspace lives, which the copy can do without.
pub fn set_location(conn: &Connection, gid: &str, location: &Location) -> Result<()> {
    let id: Option<i64> = conn
        .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })
        .optional()?;
    if id.is_none() {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![sent_key(gid), serde_json::to_string(location)?],
    )?;
    Ok(())
}

/// The workspace's global ID.
pub fn gid(conn: &Connection, workspace: &Workspace) -> Result<Option<String>> {
    Ok(conn.query_row(
        "SELECT gid FROM workspaces WHERE id = ?1",
        [workspace.id],
        |row| row.get(0),
    )?)
}

/// Lists every workspace, most recently active first.
pub fn list(conn: &Connection) -> Result<Vec<Workspace>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} ORDER BY COALESCE((SELECT MAX(s.last_activity_at) FROM sessions s
            WHERE s.workspace_id = w.id AND s.deleted_at IS NULL), w.created_at) DESC, w.name"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Where a new workspace's workflows and instructions come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitSource {
    /// The CLI's Baseline.
    Baseline,
    /// Nothing.
    Empty,
    /// A copy of the named workspace's workflows and workspace instructions.
    CopyFrom(String),
}

/// Creates the workspace a locator names, refusing one that exists.
pub fn init(
    conn: &Connection,
    locator: &Locator,
    name: Option<&str>,
    source: &InitSource,
) -> Result<Workspace> {
    let (name, repo_root) = match locator {
        Locator::Named(named) => {
            if let Some(requested) = name
                && requested != named
            {
                return Err(Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "--name '{requested}' differs from --workspace '{named}'; give one of them"
                    ),
                ));
            }
            validate_slug(named, "workspace name")?;
            if exists_by_name(conn, named)? {
                return Err(Error::new(
                    ErrorCode::WorkspaceExists,
                    format!("a workspace named '{named}' already exists"),
                ));
            }
            refuse_former_name(conn, named, None)?;
            (named.clone(), None)
        }
        Locator::RepositoryNamed { root, name: named } => {
            let own = find_by_root(conn, root)?;
            return Err(match own {
                Some(own) if own.name == *named => Error::new(
                    ErrorCode::WorkspaceExists,
                    format!("this repository already has the workspace '{}'", own.name),
                ),
                own => mismatch(root, named, own.as_ref()),
            });
        }
        Locator::Repository(root) => {
            let root_text = path_text(root);
            let existing: Option<String> = conn
                .query_row(
                    "SELECT name FROM workspaces WHERE repo_root = ?1",
                    [&root_text],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(existing) = existing {
                return Err(Error::new(
                    ErrorCode::WorkspaceExists,
                    format!("this repository already has the workspace '{existing}'"),
                ));
            }
            let name = match name {
                Some(requested) => {
                    validate_slug(requested, "workspace name")?;
                    if exists_by_name(conn, requested)? {
                        return Err(Error::new(
                            ErrorCode::WorkspaceExists,
                            format!("a workspace named '{requested}' already exists"),
                        ));
                    }
                    refuse_former_name(conn, requested, None)?;
                    requested.to_owned()
                }
                None => {
                    let default = default_name(root);
                    refuse_taken_default(conn, &default)?;
                    default
                }
            };
            (name, Some(root_text))
        }
    };

    let source_workspace = match source {
        InitSource::CopyFrom(from) => Some(find_by_name(conn, from)?),
        _ => None,
    };

    // A repository's workspace keeps its Git remote, which other machines'
    // checkouts link by (sync-service FR-014).
    let remote_url = match locator {
        Locator::Repository(root) => crate::detect::git_remote(root),
        _ => None,
    };
    conn.execute(
        "INSERT INTO workspaces (name, repo_root, created_at, remote_url) VALUES (?1, ?2, ?3, ?4)",
        params![name, repo_root, clock::now(), remote_url],
    )?;
    let id = conn.last_insert_rowid();

    match source {
        InitSource::Baseline => create_baseline(conn, id)?,
        InitSource::Empty => {}
        InitSource::CopyFrom(_) => {
            copy_from(conn, source_workspace.expect("looked up above").id, id)?
        }
    }
    instruction::record_added_in_workspace(conn, id)?;

    conn.query_row(&format!("{SELECT} WHERE w.id = ?1"), [id], from_row)
        .map_err(Into::into)
}

/// Whether a workspace has the name, ignoring case, as `rename` compares
/// (workspace-rename FR-007). Names are lowercase slugs, so this refuses no
/// name an exact comparison let through.
fn exists_by_name(conn: &Connection, name: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM workspaces WHERE name = ?1 COLLATE NOCASE",
            [name],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn default_name(root: &Path) -> String {
    slugify(
        &root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
}

/// Refuses a default name another workspace already has: workspace names
/// match exactly, and the agent names this one with `--name` instead.
fn refuse_taken_default(conn: &Connection, name: &str) -> Result<()> {
    let holder: Option<Option<String>> = conn
        .query_row(
            "SELECT repo_root FROM workspaces WHERE name = ?1 COLLATE NOCASE",
            [name],
            |row| row.get(0),
        )
        .optional()?;
    let Some(holder) = holder else {
        return refuse_former_name(conn, name, None).map_err(|error| {
            let mut error = error;
            error
                .message
                .push_str("; pass --name <name> to name this repository's workspace");
            error
        });
    };
    let by = match &holder {
        Some(root) => format!("the repository at {root}"),
        None => "a workspace outside any repository".to_owned(),
    };
    Err(Error::new(
        ErrorCode::WorkspaceNameTaken,
        format!(
            "this repository's default workspace name '{name}' is already taken by {by}; pass --name <name> to name this repository's workspace"
        ),
    )
    .with_details(serde_json::json!({"name": name, "repo_root": holder})))
}

fn create_baseline(conn: &Connection, workspace_id: i64) -> Result<()> {
    let now = clock::now();
    for workflow in baseline::WORKFLOWS {
        conn.execute(
            "INSERT INTO workflows (workspace_id, name, created_at) VALUES (?1, ?2, ?3)",
            params![workspace_id, workflow.name, now],
        )?;
        let workflow_id = conn.last_insert_rowid();
        let mut ids = HashMap::new();
        for (position, status) in workflow.statuses.iter().enumerate() {
            conn.execute(
                "INSERT INTO statuses (workflow_id, name, status_group, needs_human, requires_reason, position)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    workflow_id,
                    status.name,
                    status.group.as_str(),
                    status.needs_human,
                    status.requires_reason,
                    position as i64
                ],
            )?;
            ids.insert(status.name, conn.last_insert_rowid());
        }
        for transition in workflow.transitions {
            conn.execute(
                "INSERT INTO transitions (workflow_id, from_status_id, to_status_id, requires_reason)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    workflow_id,
                    transition.from.map(|from| ids[from]),
                    ids[transition.to],
                    transition.requires_reason
                ],
            )?;
        }
    }
    for instruction in baseline::INSTRUCTIONS {
        conn.execute(
            "INSERT INTO instructions (layer, workspace_id, cadence, text, created_at, updated_at)
             VALUES ('workspace', ?1, ?2, ?3, ?4, ?4)",
            params![workspace_id, instruction.cadence, instruction.text, now],
        )?;
    }
    Ok(())
}

fn copy_from(conn: &Connection, from: i64, to: i64) -> Result<()> {
    let now = clock::now();
    let workflows: Vec<(i64, String)> = {
        let mut stmt =
            conn.prepare("SELECT id, name FROM workflows WHERE workspace_id = ?1 ORDER BY id")?;
        stmt.query_map([from], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (old_workflow, name) in workflows {
        conn.execute(
            "INSERT INTO workflows (workspace_id, name, created_at) VALUES (?1, ?2, ?3)",
            params![to, name, now],
        )?;
        let new_workflow = conn.last_insert_rowid();
        let mut ids = HashMap::new();
        // Each status keeps its marks and its check-within rule.
        let old_statuses: Vec<i64> = {
            let mut stmt =
                conn.prepare("SELECT id FROM statuses WHERE workflow_id = ?1 ORDER BY position")?;
            stmt.query_map([old_workflow], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        for old_status in old_statuses {
            conn.execute(
                "INSERT INTO statuses (workflow_id, name, status_group, needs_human, requires_reason, check_within_secs, position)
                 SELECT ?2, name, status_group, needs_human, requires_reason, check_within_secs, position
                   FROM statuses WHERE id = ?1",
                params![old_status, new_workflow],
            )?;
            ids.insert(old_status, conn.last_insert_rowid());
        }
        let transitions: Vec<(Option<i64>, i64, bool)> = {
            let mut stmt = conn.prepare(
                "SELECT from_status_id, to_status_id, requires_reason FROM transitions
                  WHERE workflow_id = ?1 ORDER BY id",
            )?;
            stmt.query_map([old_workflow], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        for (from_status, to_status, requires_reason) in transitions {
            conn.execute(
                "INSERT INTO transitions (workflow_id, from_status_id, to_status_id, requires_reason)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    new_workflow,
                    from_status.map(|id| ids[&id]),
                    ids[&to_status],
                    requires_reason
                ],
            )?;
        }
    }
    conn.execute(
        "INSERT INTO instructions (layer, workspace_id, cadence, text, created_at, updated_at)
         SELECT 'workspace', ?2, cadence, text, ?3, ?3 FROM instructions
          WHERE layer = 'workspace' AND workspace_id = ?1 AND removed_at IS NULL ORDER BY id",
        params![from, to, now],
    )?;
    Ok(())
}

// Renames and former names (workspace-rename FR-001 to FR-009) ---------------

/// The most characters a rename's reason may have, so a rename's operation
/// stays far below the size at which an operation is sent in parts, and the
/// sync service always reads it whole (workspace-rename FR-001).
pub const RENAME_REASON_MAX: usize = 2_000;

/// One rename of a workspace, as its history shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rename {
    pub from: String,
    pub to: String,
    pub reason: String,
    /// The session that renamed it.
    pub session: String,
    pub renamed_at: String,
    /// The machine that wrote it, on a connected machine.
    pub written_on: Option<String>,
}

/// A workspace that had a name before a rename, and that rename.
#[derive(Debug, Clone, PartialEq)]
pub struct FormerRename {
    pub workspace: Workspace,
    pub from: String,
    pub renamed_at: String,
    pub reason: String,
}

/// The live workspace that had `name` before a rename, with its latest
/// rename from it, compared ignoring case; `None` when no workspace had it.
pub fn former_rename(conn: &Connection, name: &str) -> Result<Option<FormerRename>> {
    let found: Option<(i64, String, String, String)> = conn
        .query_row(
            "SELECT r.workspace_id, r.from_name, r.renamed_at, r.reason
               FROM workspace_renames r JOIN workspaces w ON w.id = r.workspace_id
              WHERE r.from_name = ?1 COLLATE NOCASE AND w.name <> r.from_name
              ORDER BY r.id DESC LIMIT 1",
            [name],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((id, from, renamed_at, reason)) = found else {
        return Ok(None);
    };
    let workspace = conn.query_row(&format!("{SELECT} WHERE w.id = ?1"), [id], from_row)?;
    Ok(Some(FormerRename {
        workspace,
        from,
        renamed_at,
        reason,
    }))
}

/// The advice ending `WORKSPACE_RENAMED` for `--workspace` naming the former
/// name of the repository's own workspace, inside that repository.
pub const RENAMED_INSIDE_ADVICE: &str = "this folder is inside its repository, which needs no --workspace, so run the command again without it";

/// The refusal of a former name, `WORKSPACE_RENAMED`, ending with `advice`.
/// The CLI replaces the advice with the exact command for the input that
/// named it.
pub fn renamed(rename: &FormerRename, advice: &str) -> Error {
    let date = rename.renamed_at.get(..10).unwrap_or(&rename.renamed_at);
    Error::new(
        ErrorCode::WorkspaceRenamed,
        format!(
            "the workspace '{}' is now named '{}': it was renamed on {date} ({}); {advice}",
            rename.from, rename.workspace.name, rename.reason
        ),
    )
    .with_details(serde_json::json!({
        "workspace": rename.from,
        "now": rename.workspace.name,
        "renamed_at": rename.renamed_at,
    }))
}

/// Refuses `name` when it is a former name of a workspace other than
/// `except`, with `WORKSPACE_NAME_TAKEN`: a former name stays reserved for
/// its workspace, so an old reference never names another one (FR-007).
fn refuse_former_name(conn: &Connection, name: &str, except: Option<i64>) -> Result<()> {
    match former_rename(conn, name)? {
        Some(rename) if Some(rename.workspace.id) != except => Err(Error::new(
            ErrorCode::WorkspaceNameTaken,
            format!(
                "'{name}' was the name of the workspace now named '{}', and stays reserved for it, so references to it never name another workspace; choose another name",
                rename.workspace.name
            ),
        )
        .with_details(serde_json::json!({"name": name, "workspace": rename.workspace.name}))),
        _ => Ok(()),
    }
}

/// Refuses a rename of `workspace` that only its owner may make, with
/// `WORKSPACE_ON_OTHER_MACHINE` (FR-004): a workspace received from another
/// machine, and, on a machine whose identity on its service is `identity`
/// (`(machine, service)`), one it first shared there under an earlier
/// identity. The CLI's rename makes this check before the rename; a replay
/// never does, since replay marks every workspace it applies as received.
pub fn check_rename_owner(
    conn: &Connection,
    workspace: &Workspace,
    identity: Option<(&str, &str)>,
) -> Result<()> {
    let (gid, received): (Option<String>, Option<String>) = conn.query_row(
        "SELECT gid, received_at FROM workspaces WHERE id = ?1",
        [workspace.id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if received.is_some() {
        let machine: Option<String> = conn
            .query_row(
                "SELECT m.name FROM sessions s JOIN machines m ON m.id = s.machine_id
                  WHERE s.workspace_id = ?1 ORDER BY s.id LIMIT 1",
                [workspace.id],
                |row| row.get(0),
            )
            .optional()?;
        let owner = machine
            .clone()
            .unwrap_or_else(|| "another machine".to_owned());
        return Err(Error::new(
            ErrorCode::WorkspaceOnOtherMachine,
            format!(
                "the workspace '{}' belongs to {owner}; rename it there, and the new name reaches every machine",
                workspace.name
            ),
        )
        .with_details(serde_json::json!({"workspace": workspace.name, "machine": machine})));
    }
    if let (Some(gid), Some((machine, service))) = (gid, identity)
        && let Some(earlier) =
            crate::sync::identity::earlier_identity(conn, &gid, machine, service)?
    {
        return Err(Error::new(
            ErrorCode::WorkspaceOnOtherMachine,
            format!(
                "this machine first shared the workspace '{}' with its sync service under an earlier identity, {earlier}, from before the admin removed it and added it again; the service still holds that identity as the workspace's owner, so it would refuse the rename. It can't be renamed until sync decides who owns it; ask the user what to do meanwhile",
                workspace.name
            ),
        )
        .with_details(serde_json::json!({
            "workspace": workspace.name,
            "machine": serde_json::Value::Null,
            "earlier_identity": earlier,
        })));
    }
    Ok(())
}

/// Renames `workspace` to `new_name` in `session`'s write, keeping the
/// rename and its `reason` in its history (FR-001, FR-002, FR-005). It
/// checks the name on every path, a replay's included: valid, changed, and
/// free, ignoring case, of every other workspace's name and former name. A
/// workspace may take back one of its own former names.
pub fn rename(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    new_name: &str,
    reason: &crate::types::Reason,
) -> Result<Rename> {
    if reason.as_str().chars().count() > RENAME_REASON_MAX {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "a rename's reason is at most {RENAME_REASON_MAX} characters, and this one has {}; say why in fewer words",
                reason.as_str().chars().count()
            ),
        ));
    }
    validate_slug(new_name, "workspace name")?;
    if new_name == workspace.name {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the workspace is already named '{}'; nothing changed",
                workspace.name
            ),
        ));
    }
    let holder: Option<String> = conn
        .query_row(
            "SELECT name FROM workspaces WHERE name = ?1 COLLATE NOCASE AND id <> ?2",
            params![new_name, workspace.id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(holder) = holder {
        return Err(Error::new(
            ErrorCode::WorkspaceNameTaken,
            format!("the workspace '{holder}' already has that name; choose another"),
        )
        .with_details(serde_json::json!({"name": new_name, "workspace": holder})));
    }
    refuse_former_name(conn, new_name, Some(workspace.id))?;
    let renamed_at = clock::now();
    conn.execute(
        "INSERT INTO workspace_renames (workspace_id, from_name, to_name, reason, session_id, renamed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            workspace.id,
            workspace.name,
            new_name,
            reason.as_str(),
            session.id,
            renamed_at
        ],
    )?;
    conn.execute(
        "UPDATE workspaces SET name = ?2 WHERE id = ?1",
        params![workspace.id, new_name],
    )?;
    Ok(Rename {
        from: workspace.name.clone(),
        to: new_name.to_owned(),
        reason: reason.as_str().to_owned(),
        session: session.name.clone(),
        renamed_at,
        written_on: None,
    })
}

const RENAMES: &str = "SELECT r.from_name, r.to_name, r.reason, s.name, r.renamed_at, r.written_on
       FROM workspace_renames r JOIN sessions s ON s.id = r.session_id";

fn rename_row(row: &Row<'_>) -> rusqlite::Result<Rename> {
    Ok(Rename {
        from: row.get(0)?,
        to: row.get(1)?,
        reason: row.get(2)?,
        session: row.get(3)?,
        renamed_at: row.get(4)?,
        written_on: row.get(5)?,
    })
}

/// Every rename of `workspace`, oldest first (FR-006).
pub fn renames(conn: &Connection, workspace: &Workspace) -> Result<Vec<Rename>> {
    let mut stmt = conn.prepare(&format!(
        "{RENAMES} WHERE r.workspace_id = ?1 ORDER BY r.id"
    ))?;
    let rows = stmt.query_map([workspace.id], rename_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The renames of `workspace` this machine received after `after`, oldest
/// first, only the session with the row ID `session` when one is given, for
/// `changes` (FR-006).
pub fn renames_since(
    conn: &Connection,
    workspace: &Workspace,
    after: &str,
    session: Option<i64>,
) -> Result<Vec<Rename>> {
    let mut stmt = conn.prepare(&format!(
        "{RENAMES} WHERE r.workspace_id = ?1 AND COALESCE(r.applied_at, r.renamed_at) > ?2
           AND (?3 IS NULL OR r.session_id = ?3) ORDER BY r.id"
    ))?;
    let rows = stmt.query_map(params![workspace.id, after, session], rename_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The names `workspace` had before, oldest first, without its current name
/// (FR-007).
pub fn former_names(conn: &Connection, workspace: &Workspace) -> Result<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    for rename in renames(conn, workspace)? {
        if rename.from != workspace.name && !names.contains(&rename.from) {
            names.push(rename.from);
        }
    }
    Ok(names)
}
