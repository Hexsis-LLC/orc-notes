//! The schema and its forward-only migrations (ADR 0002).

use crate::error::{Error, ErrorCode, Result};
use rusqlite::{Connection, TransactionBehavior};

const MIGRATIONS: &[&str] = &[
    MIGRATION_1,
    MIGRATION_2,
    MIGRATION_3,
    MIGRATION_4,
    MIGRATION_5,
];

/// Builds the schema only up to `target`, on a database that has none, so
/// tests can create a database as an older version of Orc Notes left it. It
/// is never used to open a real database.
#[doc(hidden)]
pub fn create_at_version(conn: &Connection, target: i64) -> Result<()> {
    for sql in &MIGRATIONS[..target as usize] {
        conn.execute_batch(sql)?;
    }
    conn.pragma_update(None, "user_version", target)?;
    Ok(())
}

/// The newest schema version this build knows.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// Applies every migration newer than the database's `user_version` in one
/// immediate transaction that re-reads the version once it holds the write
/// lock, so two processes opening an older database at once migrate it once.
/// `before` runs inside that transaction, only when a migration is due, with
/// the version found; the store uses it to back the database up.
pub fn migrate(conn: &mut Connection, before: impl FnOnce(i64) -> Result<()>) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(too_new(current));
    }
    if current < SCHEMA_VERSION {
        before(current)?;
        for sql in &MIGRATIONS[current as usize..] {
            tx.execute_batch(sql)?;
        }
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()?;
    Ok(())
}

/// The refusal for a database another process moved to a newer schema while
/// this one waited for the write lock.
fn too_new(version: i64) -> Error {
    Error::new(
        ErrorCode::DatabaseTooNew,
        format!(
            "the database uses schema {version}, newer than this CLI's {SCHEMA_VERSION}; upgrade orcnotes"
        ),
    )
}

const MIGRATION_1: &str = r#"
CREATE TABLE workspaces (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    repo_root TEXT UNIQUE,
    created_at TEXT NOT NULL,
    next_entry_number INTEGER NOT NULL DEFAULT 1,
    next_fog_number INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE sessions (
    id INTEGER PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    name TEXT NOT NULL,
    harness TEXT NOT NULL,
    write_count INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    last_activity_at TEXT NOT NULL,
    closed_at TEXT,
    deleted_at TEXT
);
CREATE UNIQUE INDEX sessions_live_name
    ON sessions(workspace_id, name COLLATE NOCASE) WHERE deleted_at IS NULL;

CREATE TABLE workflows (
    id INTEGER PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE (workspace_id, name COLLATE NOCASE)
);

CREATE TABLE statuses (
    id INTEGER PRIMARY KEY,
    workflow_id INTEGER NOT NULL REFERENCES workflows(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    status_group TEXT NOT NULL
        CHECK (status_group IN ('todo', 'in_progress', 'waiting', 'done')),
    needs_human INTEGER NOT NULL DEFAULT 0 CHECK (needs_human IN (0, 1)),
    position INTEGER NOT NULL,
    UNIQUE (workflow_id, name COLLATE NOCASE)
);

CREATE TABLE transitions (
    id INTEGER PRIMARY KEY,
    workflow_id INTEGER NOT NULL REFERENCES workflows(id) ON DELETE CASCADE,
    from_status_id INTEGER REFERENCES statuses(id) ON DELETE CASCADE,
    to_status_id INTEGER NOT NULL REFERENCES statuses(id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX transitions_unique
    ON transitions(workflow_id, IFNULL(from_status_id, 0), to_status_id);

CREATE TABLE workflow_changes (
    id INTEGER PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    workflow_id INTEGER REFERENCES workflows(id) ON DELETE SET NULL,
    workflow_name TEXT NOT NULL,
    session_id INTEGER REFERENCES sessions(id),
    change TEXT NOT NULL,
    changed_at TEXT NOT NULL
);

CREATE TABLE entries (
    id INTEGER PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    number INTEGER NOT NULL,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    workflow_id INTEGER NOT NULL REFERENCES workflows(id),
    status_id INTEGER NOT NULL REFERENCES statuses(id),
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    parent_id INTEGER REFERENCES entries(id),
    version INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT,
    UNIQUE (workspace_id, number)
);
CREATE INDEX entries_session ON entries(session_id);
CREATE INDEX entries_parent ON entries(parent_id);
CREATE INDEX entries_status ON entries(status_id);

CREATE TABLE links (
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    kind TEXT NOT NULL CHECK (kind IN ('blocked_by', 'related_to')),
    target_id INTEGER NOT NULL REFERENCES entries(id),
    PRIMARY KEY (entry_id, kind, target_id)
);
CREATE INDEX links_target ON links(target_id);

CREATE TABLE entry_versions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    version INTEGER NOT NULL,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    written_at TEXT NOT NULL,
    changed TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    UNIQUE (entry_id, version)
);

CREATE TABLE fog_items (
    id INTEGER PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    number INTEGER NOT NULL,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    entry_id INTEGER REFERENCES entries(id),
    title TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (workspace_id, number)
);
CREATE INDEX fog_items_session ON fog_items(session_id);

CREATE TABLE instructions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    layer TEXT NOT NULL CHECK (layer IN ('global', 'harness', 'workspace')),
    harness TEXT,
    workspace_id INTEGER REFERENCES workspaces(id),
    cadence TEXT NOT NULL,
    text TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK ((layer = 'harness') = (harness IS NOT NULL)),
    CHECK ((layer = 'workspace') = (workspace_id IS NOT NULL))
);
"#;

/// The session log: append-only lines in a session, each naming any related
/// entries.
const MIGRATION_2: &str = r#"
CREATE TABLE log_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    text TEXT NOT NULL,
    written_at TEXT NOT NULL
);
CREATE INDEX log_lines_session ON log_lines(session_id, id);

CREATE TABLE log_line_entries (
    log_line_id INTEGER NOT NULL REFERENCES log_lines(id),
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    PRIMARY KEY (log_line_id, entry_id)
);
"#;

/// Reasons, events, staleness rules, human notes, soft resolution of fog and
/// instructions, pending instructions, and acknowledgements (ADR 0005).
const MIGRATION_3: &str = r#"
ALTER TABLE statuses ADD COLUMN requires_reason INTEGER NOT NULL DEFAULT 0
    CHECK (requires_reason IN (0, 1));
ALTER TABLE statuses ADD COLUMN check_within_secs INTEGER
    CHECK (check_within_secs IS NULL OR check_within_secs > 0);
ALTER TABLE transitions ADD COLUMN requires_reason INTEGER NOT NULL DEFAULT 0
    CHECK (requires_reason IN (0, 1));
ALTER TABLE workspaces ADD COLUMN session_idle_after_secs INTEGER
    CHECK (session_idle_after_secs IS NULL OR session_idle_after_secs > 0);
ALTER TABLE entries ADD COLUMN human_note TEXT;
ALTER TABLE entry_versions ADD COLUMN reason TEXT;
ALTER TABLE entry_versions ADD COLUMN human_note TEXT;
ALTER TABLE workflow_changes ADD COLUMN reason TEXT;
ALTER TABLE fog_items ADD COLUMN resolution TEXT
    CHECK (resolution IS NULL OR resolution IN ('promoted', 'dismissed'));
ALTER TABLE fog_items ADD COLUMN resolved_at TEXT;
ALTER TABLE fog_items ADD COLUMN reason TEXT;
ALTER TABLE fog_items ADD COLUMN promoted_entry_id INTEGER REFERENCES entries(id);
ALTER TABLE instructions ADD COLUMN removed_at TEXT;
ALTER TABLE instructions ADD COLUMN removed_reason TEXT;
ALTER TABLE instructions ADD COLUMN removed_session_id INTEGER REFERENCES sessions(id);

CREATE TABLE session_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    kind TEXT NOT NULL CHECK (kind IN (
        'started', 'resumed', 'harness_changed', 'closed',
        'reopened', 'deleted', 'restored', 'kept')),
    reason TEXT,
    details TEXT,
    acting_session_id INTEGER REFERENCES sessions(id),
    at TEXT NOT NULL
);
CREATE INDEX session_events_session ON session_events(session_id, id);

CREATE TABLE fog_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    fog_id INTEGER NOT NULL REFERENCES fog_items(id),
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    kind TEXT NOT NULL CHECK (kind IN (
        'added', 'retitled', 'moved', 'promoted', 'dismissed')),
    reason TEXT,
    details TEXT,
    at TEXT NOT NULL
);
CREATE INDEX fog_events_fog ON fog_events(fog_id, id);

CREATE TABLE instruction_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    instruction_id INTEGER NOT NULL REFERENCES instructions(id),
    kind TEXT NOT NULL CHECK (kind IN ('added', 'edited', 'removed')),
    old_text TEXT,
    new_text TEXT,
    old_cadence TEXT,
    new_cadence TEXT,
    reason TEXT,
    details TEXT,
    session_id INTEGER REFERENCES sessions(id),
    at TEXT NOT NULL
);
CREATE INDEX instruction_events_instruction ON instruction_events(instruction_id, id);

CREATE TABLE pending_instructions (
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    instruction_id INTEGER NOT NULL REFERENCES instructions(id),
    moment TEXT NOT NULL CHECK (moment IN ('start', 'write')),
    write_count INTEGER NOT NULL,
    due_at TEXT NOT NULL,
    PRIMARY KEY (session_id, instruction_id)
);

CREATE TABLE instruction_acks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    instruction_id INTEGER NOT NULL REFERENCES instructions(id),
    moment TEXT NOT NULL CHECK (moment IN ('start', 'write', 'close')),
    due_at TEXT,
    acked_at TEXT NOT NULL,
    note TEXT
);
CREATE INDEX instruction_acks_session ON instruction_acks(session_id, instruction_id, id);

CREATE TABLE skill_acks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    acked_at TEXT NOT NULL,
    UNIQUE (version, content_hash)
);
"#;

/// The staleness clock and pending close instructions (ADR 0005, amended).
///
/// `entries.checked_at` is when an entry last had an entry-level change or
/// was touched, and overdue is measured from it, so workflow-wide changes
/// and links made from other entries, which write versions and move
/// `updated_at`, don't restart it. Each existing entry starts from its
/// `updated_at`. SQLite can't give an added column a default read from
/// another column, so the core sets it on every insert; the empty default
/// only satisfies `NOT NULL`.
///
/// `pending_instructions.moment` can also be `close`, which a refused
/// `session close` stores (ADR 0006, amended). SQLite can't change a
/// `CHECK`, so the table is rebuilt with the same columns and primary key
/// and every row copied across; no index or table refers to it.
const MIGRATION_4: &str = r#"
ALTER TABLE entries ADD COLUMN checked_at TEXT NOT NULL DEFAULT '';
UPDATE entries SET checked_at = updated_at;

CREATE TABLE pending_instructions_v4 (
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    instruction_id INTEGER NOT NULL REFERENCES instructions(id),
    moment TEXT NOT NULL CHECK (moment IN ('start', 'write', 'close')),
    write_count INTEGER NOT NULL,
    due_at TEXT NOT NULL,
    PRIMARY KEY (session_id, instruction_id)
);
INSERT INTO pending_instructions_v4 (session_id, instruction_id, moment, write_count, due_at)
    SELECT session_id, instruction_id, moment, write_count, due_at FROM pending_instructions;
DROP TABLE pending_instructions;
ALTER TABLE pending_instructions_v4 RENAME TO pending_instructions;
"#;

/// Next steps, follow-ups, workspace thresholds, checkpoints, friction, and
/// acknowledgement evidence (ADR 0010).
///
/// Every added column is null for existing rows and every new table starts
/// empty: the migration invents no next step, threshold, checkpoint,
/// friction, or evidence for existing data. A null threshold means its
/// default. Friction kinds aren't checked here, because the set grows on
/// purpose and the core refuses an unknown kind; the other closed sets ADR
/// 0010 fixes are.
const MIGRATION_5: &str = r#"
ALTER TABLE entries ADD COLUMN next_step TEXT
    CHECK (next_step IS NULL OR length(next_step) BETWEEN 1 AND 200);
ALTER TABLE entries ADD COLUMN next_by TEXT
    CHECK (next_by IS NULL OR next_by IN ('agent', 'subagent', 'human'));
ALTER TABLE entries ADD COLUMN next_step_changed_at TEXT;
ALTER TABLE entries ADD COLUMN next_step_log_mark INTEGER REFERENCES log_lines(id);

ALTER TABLE workspaces ADD COLUMN drift_after INTEGER
    CHECK (drift_after IS NULL OR drift_after >= 1);
ALTER TABLE workspaces ADD COLUMN friction_after INTEGER
    CHECK (friction_after IS NULL OR friction_after >= 1);
ALTER TABLE workspaces ADD COLUMN checkpoint_every INTEGER
    CHECK (checkpoint_every IS NULL OR checkpoint_every >= 1);
ALTER TABLE workspaces ADD COLUMN checkpoint_min_interval_secs INTEGER
    CHECK (checkpoint_min_interval_secs IS NULL OR checkpoint_min_interval_secs > 0);

ALTER TABLE instruction_acks ADD COLUMN write_count INTEGER;
ALTER TABLE instruction_acks ADD COLUMN evidence TEXT;

CREATE INDEX log_line_entries_entry ON log_line_entries(entry_id, log_line_id);

CREATE TABLE log_line_follow_ups (
    log_line_id INTEGER NOT NULL REFERENCES log_lines(id),
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    PRIMARY KEY (log_line_id, entry_id)
);
CREATE INDEX log_line_follow_ups_entry ON log_line_follow_ups(entry_id);

CREATE TABLE workspace_setting_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    setting TEXT NOT NULL CHECK (setting IN (
        'drift_after', 'friction_after', 'checkpoint_every', 'checkpoint_min_interval_secs')),
    old_value INTEGER,
    new_value INTEGER,
    user_said TEXT NOT NULL,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    at TEXT NOT NULL
);
CREATE INDEX workspace_setting_events_workspace ON workspace_setting_events(workspace_id, id);

CREATE TABLE checkpoints (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    number INTEGER NOT NULL,
    opened_at TEXT NOT NULL,
    opened_by TEXT NOT NULL CHECK (opened_by IN ('cadence', 'run')),
    opened_write_count INTEGER NOT NULL,
    opened_log_mark INTEGER REFERENCES log_lines(id),
    settled_at TEXT
);
CREATE UNIQUE INDEX checkpoints_session_number ON checkpoints(session_id, number);

CREATE TABLE checkpoint_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    checkpoint_id INTEGER NOT NULL REFERENCES checkpoints(id),
    number INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN (
        'overdue', 'drifting', 'next_step_missing', 'entry_not_updated',
        'next_step_stale', 'open_fog', 'log_line', 'friction')),
    entry_id INTEGER REFERENCES entries(id),
    fog_id INTEGER REFERENCES fog_items(id),
    log_line_id INTEGER REFERENCES log_lines(id),
    outcome TEXT CHECK (outcome IS NULL OR outcome IN (
        'resolved', 'no-update-needed', 'still-current', 'still-open',
        'no-promise', 'follow-up', 'none', 'recorded')),
    note TEXT,
    settled_version_id INTEGER REFERENCES entry_versions(id),
    settled_fog_event_id INTEGER REFERENCES fog_events(id),
    details TEXT,
    settled_at TEXT,
    CHECK ((entry_id IS NOT NULL) = (kind IN (
        'overdue', 'drifting', 'next_step_missing', 'entry_not_updated', 'next_step_stale'))),
    CHECK ((fog_id IS NOT NULL) = (kind = 'open_fog')),
    CHECK ((log_line_id IS NOT NULL) = (kind = 'log_line')),
    CHECK ((outcome IS NULL) = (settled_at IS NULL))
);
CREATE UNIQUE INDEX checkpoint_items_number ON checkpoint_items(checkpoint_id, number);

CREATE TABLE friction_keys (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    key TEXT NOT NULL,
    kind TEXT NOT NULL,
    created_at TEXT NOT NULL,
    pending_session_id INTEGER REFERENCES sessions(id)
);
CREATE UNIQUE INDEX friction_keys_workspace_key ON friction_keys(workspace_id, key);

CREATE TABLE friction_occurrences (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    key_id INTEGER NOT NULL REFERENCES friction_keys(id),
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    note TEXT,
    recorded_at TEXT NOT NULL
);
CREATE INDEX friction_occurrences_key ON friction_occurrences(key_id, id);

CREATE TABLE friction_settlements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    key_id INTEGER NOT NULL REFERENCES friction_keys(id),
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    outcome TEXT NOT NULL CHECK (outcome IN ('surfaced', 'filed', 'instruction', 'dismissed')),
    note TEXT,
    link TEXT,
    instruction_id INTEGER REFERENCES instructions(id),
    reason TEXT,
    covers_occurrence_id INTEGER NOT NULL REFERENCES friction_occurrences(id),
    settled_at TEXT NOT NULL
);
CREATE INDEX friction_settlements_key ON friction_settlements(key_id, id);

CREATE TABLE friction_policies (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    scope TEXT NOT NULL CHECK (scope IN ('global', 'workspace')),
    workspace_id INTEGER REFERENCES workspaces(id),
    kind TEXT,
    mode TEXT NOT NULL CHECK (mode IN ('surface', 'fix', 'instruct')),
    user_said TEXT NOT NULL,
    session_id INTEGER REFERENCES sessions(id),
    set_at TEXT NOT NULL,
    CHECK ((scope = 'workspace') = (workspace_id IS NOT NULL))
);
CREATE UNIQUE INDEX friction_policies_unique
    ON friction_policies(scope, IFNULL(workspace_id, 0), IFNULL(kind, ''));

CREATE TABLE friction_policy_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    scope TEXT NOT NULL CHECK (scope IN ('global', 'workspace')),
    workspace_id INTEGER REFERENCES workspaces(id),
    kind TEXT,
    old_mode TEXT CHECK (old_mode IS NULL OR old_mode IN ('surface', 'fix', 'instruct')),
    new_mode TEXT CHECK (new_mode IS NULL OR new_mode IN ('surface', 'fix', 'instruct')),
    user_said TEXT NOT NULL,
    session_id INTEGER REFERENCES sessions(id),
    at TEXT NOT NULL,
    CHECK ((scope = 'workspace') = (workspace_id IS NOT NULL))
);
CREATE INDEX friction_policy_events_scope ON friction_policy_events(scope, workspace_id, id);
"#;
