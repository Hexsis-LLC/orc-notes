//! The schema and its forward-only migrations (ADR 0002).

use crate::error::{Error, ErrorCode, Result};
use rusqlite::{Connection, TransactionBehavior};

const MIGRATIONS: &[&str] = &[
    MIGRATION_1,
    MIGRATION_2,
    MIGRATION_3,
    MIGRATION_4,
    MIGRATION_5,
    MIGRATION_6,
    MIGRATION_7,
    MIGRATION_8,
    MIGRATION_9,
    MIGRATION_10,
    MIGRATION_11,
    MIGRATION_12,
    MIGRATION_13,
    MIGRATION_14,
    MIGRATION_15,
];

/// Builds the schema only up to `target`, on a database that has none, so
/// tests can create a database as an older version of Orc Notes left it. It
/// is never used to open a real database.
#[doc(hidden)]
pub fn create_at_version(conn: &Connection, target: i64) -> Result<()> {
    for (index, sql) in MIGRATIONS[..target as usize].iter().enumerate() {
        conn.execute_batch(sql)?;
        after(conn, index as i64 + 1)?;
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
        for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
            tx.execute_batch(sql)?;
            after(&tx, index as i64 + 1)?;
        }
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()?;
    Ok(())
}

/// What a migration does after its SQL, in Rust: schema 6 gives every
/// existing synced row a global ID, then adds the indexes and triggers that
/// need one.
fn after(conn: &Connection, version: i64) -> Result<()> {
    if version == 6 {
        for table in SCHEMA_6_GLOBAL_ID_TABLES.iter().chain(SCHEMA_6_FACT_TABLES) {
            let ids: Vec<i64> = {
                let mut stmt =
                    conn.prepare(&format!("SELECT rowid FROM {table} ORDER BY rowid"))?;
                stmt.query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?
            };
            let mut update =
                conn.prepare(&format!("UPDATE {table} SET gid = ?1 WHERE rowid = ?2"))?;
            for id in ids {
                update.execute(rusqlite::params![crate::sync::scope::new_gid(), id])?;
            }
        }
        conn.execute_batch(&schema_6_triggers())?;
    }
    if version == 7 {
        conn.execute_batch(&schema_7_triggers())?;
        crate::baseline::add_reopen_transitions(conn)?;
    }
    if version == 8 {
        conn.execute_batch(&history_trigger("workspace_renames"))?;
    }
    if version == 10 {
        conn.execute_batch(&gid_trigger("harnesses", "orcnotes_gid"))?;
    }
    if version == 13 {
        conn.execute_batch(&schema_13_triggers())?;
    }
    if version == 15 {
        crate::workflow::backfill_change_ids(conn)?;
    }
    Ok(())
}

/// The tables whose rows sync and get a global ID from the write's scope
/// (`orcnotes_gid()`), which a replay hands back.
pub const GLOBAL_ID_TABLES: &[&str] = &[
    "workspaces",
    "sessions",
    "workflows",
    "statuses",
    "transitions",
    "entries",
    "fog_items",
    "instructions",
    "log_lines",
    "instruction_acks",
    "friction_keys",
    "friction_occurrences",
    "friction_settlements",
    "friction_policies",
    "machines",
    "entry_checklist_items",
    "retros",
    "harnesses",
];

/// The global-ID tables as schema 6 made them, which its migration fills
/// and gives triggers; schema 7's own get theirs in [`schema_7_triggers`].
const SCHEMA_6_GLOBAL_ID_TABLES: &[&str] = &[
    "workspaces",
    "sessions",
    "workflows",
    "statuses",
    "transitions",
    "entries",
    "fog_items",
    "instructions",
    "log_lines",
    "instruction_acks",
    "friction_keys",
    "friction_occurrences",
    "friction_settlements",
    "friction_policies",
    "machines",
];

/// The tables of facts a writing machine judged, whose global IDs are always
/// fresh and travel in an operation's `effects` (`orcnotes_fact_gid()`).
pub const FACT_TABLES: &[&str] = &["checkpoints", "checkpoint_items"];

/// The fact tables as schema 6 made them.
const SCHEMA_6_FACT_TABLES: &[&str] = &["checkpoints", "checkpoint_items"];

/// The history tables, each row of which gains the operation that wrote it,
/// the machine that wrote it, and when this machine applied it.
pub const HISTORY_TABLES: &[&str] = &[
    "entry_versions",
    "workflow_changes",
    "session_events",
    "fog_events",
    "instruction_events",
    "friction_policy_events",
    "workspace_setting_events",
    "workspace_renames",
];

/// The history tables as schema 6 made them.
const SCHEMA_6_HISTORY_TABLES: &[&str] = &[
    "entry_versions",
    "workflow_changes",
    "session_events",
    "fog_events",
    "instruction_events",
    "friction_policy_events",
    "workspace_setting_events",
];

/// Schema 6's unique global-ID indexes and the triggers that fill the new
/// columns on insert.
fn schema_6_triggers() -> String {
    let mut sql = String::new();
    for (tables, function) in [
        (SCHEMA_6_GLOBAL_ID_TABLES, "orcnotes_gid"),
        (SCHEMA_6_FACT_TABLES, "orcnotes_fact_gid"),
    ] {
        for table in tables {
            sql.push_str(&format!(
                "CREATE UNIQUE INDEX {table}_gid ON {table}(gid);
                 CREATE TRIGGER {table}_gid AFTER INSERT ON {table} WHEN NEW.gid IS NULL
                 BEGIN UPDATE {table} SET gid = {function}() WHERE rowid = NEW.rowid; END;\n"
            ));
        }
    }
    // An instruction's number, from the write's scope. A machine that isn't
    // connected takes the next above every number. A connected one numbers
    // a workspace instruction above every number in its workspace and every
    // global and harness one, and above the workspace's floor, the highest
    // old global number connecting moved, ending in its slot; and a global or
    // harness instruction, which applies only on this machine, above every
    // number, ending in 0, which no slot is (ADR 0003).
    sql.push_str(
        "CREATE TRIGGER instructions_number AFTER INSERT ON instructions WHEN NEW.number IS NULL
         BEGIN UPDATE instructions SET number = orcnotes_number(
                 (SELECT MAX(number) FROM instructions),
                 MAX(IFNULL((SELECT MAX(number) FROM instructions
                              WHERE workspace_id = NEW.workspace_id OR workspace_id IS NULL), 0),
                     IFNULL((SELECT instruction_floor FROM workspaces
                              WHERE id = NEW.workspace_id), 0)),
                 NEW.workspace_id IS NULL)
             WHERE rowid = NEW.rowid; END;\n",
    );
    for table in SCHEMA_6_HISTORY_TABLES {
        sql.push_str(&history_trigger(table));
    }
    sql
}

/// The trigger that stamps a history row with the operation, machine, and
/// time applied of the write that inserted it.
fn history_trigger(table: &str) -> String {
    format!(
        "CREATE TRIGGER {table}_sync AFTER INSERT ON {table}
         BEGIN UPDATE {table} SET op = orcnotes_op(), written_on = orcnotes_machine(),
             applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;\n"
    )
}

/// The global-ID index and insert trigger of one table.
fn gid_trigger(table: &str, function: &str) -> String {
    format!(
        "CREATE UNIQUE INDEX {table}_gid ON {table}(gid);
         CREATE TRIGGER {table}_gid AFTER INSERT ON {table} WHEN NEW.gid IS NULL
         BEGIN UPDATE {table} SET gid = {function}() WHERE rowid = NEW.rowid; END;\n"
    )
}

/// Schema 7's triggers: the global IDs of its new synced tables, and those
/// of the tables it rebuilt, which dropping the old table took with it.
fn schema_7_triggers() -> String {
    [
        gid_trigger("entry_checklist_items", "orcnotes_gid"),
        gid_trigger("retros", "orcnotes_gid"),
        gid_trigger("checkpoint_items", "orcnotes_fact_gid"),
        history_trigger("session_events"),
        history_trigger("workspace_setting_events"),
    ]
    .concat()
}

/// Schema 13's triggers: those of the two tables it rebuilt, which dropping
/// the old table took with it: `checkpoint_items`' global ID, with its index, and its two
/// time-settled-here stamps (schema 12), and `workspace_setting_events`'
/// history stamp.
fn schema_13_triggers() -> String {
    [
        gid_trigger("checkpoint_items", "orcnotes_fact_gid"),
        CHECKPOINT_ITEMS_SETTLED_TRIGGERS.to_owned(),
        history_trigger("workspace_setting_events"),
    ]
    .concat()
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

/// Identity and the data model for sync (sync-service FR-014, ADR 0002's
/// and ADR 0010's 2026-12-01 notes).
///
/// Every synced row gains a global ID, filled for existing rows in Rust
/// after this SQL, and every history row the operation, machine, and time
/// applied that wrote it, which stay null for rows from before: the
/// migration invents nothing. A workspace gains its Git remote, null until
/// a checkout tells it; an instruction a `number`, its row ID for every
/// existing one, so `i<N>` keeps naming the same instruction; a session the
/// machine it runs on, and an entry the machine its next step runs on, both
/// null for existing rows. `machines` holds the connected machines this one
/// has met and the name-only ones agents add. `workspace_setting_events`
/// is rebuilt, its rows copied as they are, so it can hold idle-after
/// changes, which have no user's words. The outbox and the sync state hold
/// this machine's operations; neither is ever sent as rows.
const MIGRATION_6: &str = r#"
ALTER TABLE workspaces ADD COLUMN gid TEXT;
ALTER TABLE workspaces ADD COLUMN remote_url TEXT;
ALTER TABLE workspaces ADD COLUMN received_at TEXT;
ALTER TABLE workspaces ADD COLUMN instruction_floor INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN gid TEXT;
ALTER TABLE workflows ADD COLUMN gid TEXT;
ALTER TABLE statuses ADD COLUMN gid TEXT;
ALTER TABLE transitions ADD COLUMN gid TEXT;
ALTER TABLE entries ADD COLUMN gid TEXT;
ALTER TABLE fog_items ADD COLUMN gid TEXT;
ALTER TABLE instructions ADD COLUMN gid TEXT;
ALTER TABLE instructions ADD COLUMN number INTEGER;
UPDATE instructions SET number = id;
CREATE UNIQUE INDEX instructions_number ON instructions(IFNULL(workspace_id, 0), number);
ALTER TABLE log_lines ADD COLUMN gid TEXT;
ALTER TABLE instruction_acks ADD COLUMN gid TEXT;
ALTER TABLE friction_keys ADD COLUMN gid TEXT;
ALTER TABLE friction_occurrences ADD COLUMN gid TEXT;
ALTER TABLE friction_settlements ADD COLUMN gid TEXT;
ALTER TABLE friction_policies ADD COLUMN gid TEXT;
ALTER TABLE checkpoints ADD COLUMN gid TEXT;
ALTER TABLE checkpoint_items ADD COLUMN gid TEXT;

CREATE TABLE machines (
    id INTEGER PRIMARY KEY,
    gid TEXT,
    name TEXT NOT NULL,
    slot INTEGER CHECK (slot IS NULL OR slot BETWEEN 1 AND 9),
    kind TEXT NOT NULL CHECK (kind IN ('connected', 'named')),
    reason TEXT,
    added_at TEXT NOT NULL
);

ALTER TABLE sessions ADD COLUMN machine_id INTEGER REFERENCES machines(id);
ALTER TABLE entries ADD COLUMN runs_on INTEGER REFERENCES machines(id);

ALTER TABLE entry_versions ADD COLUMN op TEXT;
ALTER TABLE entry_versions ADD COLUMN written_on TEXT;
ALTER TABLE entry_versions ADD COLUMN applied_at TEXT;
ALTER TABLE workflow_changes ADD COLUMN op TEXT;
ALTER TABLE workflow_changes ADD COLUMN written_on TEXT;
ALTER TABLE workflow_changes ADD COLUMN applied_at TEXT;
ALTER TABLE session_events ADD COLUMN op TEXT;
ALTER TABLE session_events ADD COLUMN written_on TEXT;
ALTER TABLE session_events ADD COLUMN applied_at TEXT;
ALTER TABLE fog_events ADD COLUMN op TEXT;
ALTER TABLE fog_events ADD COLUMN written_on TEXT;
ALTER TABLE fog_events ADD COLUMN applied_at TEXT;
ALTER TABLE instruction_events ADD COLUMN op TEXT;
ALTER TABLE instruction_events ADD COLUMN written_on TEXT;
ALTER TABLE instruction_events ADD COLUMN applied_at TEXT;
ALTER TABLE friction_policy_events ADD COLUMN op TEXT;
ALTER TABLE friction_policy_events ADD COLUMN written_on TEXT;
ALTER TABLE friction_policy_events ADD COLUMN applied_at TEXT;

CREATE TABLE workspace_setting_events_v6 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    setting TEXT NOT NULL CHECK (setting IN (
        'drift_after', 'friction_after', 'checkpoint_every', 'checkpoint_min_interval_secs',
        'session_idle_after_secs')),
    old_value INTEGER,
    new_value INTEGER,
    user_said TEXT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    at TEXT NOT NULL,
    op TEXT,
    written_on TEXT,
    applied_at TEXT
);
INSERT INTO workspace_setting_events_v6
    (id, workspace_id, setting, old_value, new_value, user_said, session_id, at)
    SELECT id, workspace_id, setting, old_value, new_value, user_said, session_id, at
    FROM workspace_setting_events;
DROP TABLE workspace_setting_events;
ALTER TABLE workspace_setting_events_v6 RENAME TO workspace_setting_events;
CREATE INDEX workspace_setting_events_workspace ON workspace_setting_events(workspace_id, id);

CREATE TABLE sync_outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    op TEXT NOT NULL UNIQUE,
    machine TEXT NOT NULL,
    machine_seq INTEGER NOT NULL,
    workspace TEXT,
    kind TEXT NOT NULL,
    envelope TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    sent_at TEXT,
    seq INTEGER,
    UNIQUE (machine, machine_seq)
);

CREATE TABLE sync_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE received_machine_shares (
    machine TEXT PRIMARY KEY,
    received_at TEXT NOT NULL,
    tables TEXT NOT NULL
);

CREATE TABLE instruction_renumbers (
    id INTEGER PRIMARY KEY,
    workspace_id INTEGER REFERENCES workspaces(id) ON DELETE CASCADE,
    from_number INTEGER NOT NULL,
    instruction_id INTEGER NOT NULL REFERENCES instructions(id) ON DELETE CASCADE,
    renumbered_at TEXT NOT NULL
);
CREATE UNIQUE INDEX instruction_renumbers_from
    ON instruction_renumbers(IFNULL(workspace_id, 0), from_number);
"#;

/// Checklists, revisit times, retros, the refusal log, and the context
/// check (ADR 0021, ADR 0022).
///
/// Every added column is null or zero and every new table empty for
/// existing data: the migration invents no checklist item, revisit time,
/// retro, refusal, threshold, or context check. Checklist items and retros
/// sync and get global IDs, filled by [`schema_7_triggers`]. The refusal log
/// and the record of each session's latest plain `session check` belong to
/// the machine: no global ID, no trigger, and no operation.
/// `session_events`, `workspace_setting_events`, and `checkpoint_items` are
/// rebuilt with their rows copied as they are, because SQLite can't widen a
/// `CHECK`: a session event can be a context check, a setting a context
/// check threshold, and a checkpoint item one of the new kinds.
const MIGRATION_7: &str = r#"
CREATE TABLE entry_checklist_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    gid TEXT,
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    number INTEGER NOT NULL CHECK (number >= 1),
    text TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 300),
    state TEXT NOT NULL CHECK (state IN ('open', 'ticked', 'waived')),
    evidence TEXT,
    reason TEXT,
    added_at TEXT NOT NULL,
    added_session_id INTEGER NOT NULL REFERENCES sessions(id),
    settled_at TEXT,
    settled_session_id INTEGER REFERENCES sessions(id),
    CHECK ((state = 'open') = (settled_at IS NULL)),
    CHECK ((state = 'open') = (settled_session_id IS NULL)),
    CHECK ((state = 'ticked') = (evidence IS NOT NULL)),
    CHECK ((state = 'waived') = (reason IS NOT NULL))
);
CREATE UNIQUE INDEX entry_checklist_items_number ON entry_checklist_items(entry_id, number);

ALTER TABLE entries ADD COLUMN revisit_at TEXT;

CREATE TABLE retros (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    gid TEXT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    number INTEGER NOT NULL CHECK (number >= 1),
    summary TEXT NOT NULL CHECK (length(summary) BETWEEN 1 AND 2000),
    since TEXT NOT NULL,
    recorded_at TEXT NOT NULL
);
CREATE UNIQUE INDEX retros_session_number ON retros(session_id, number);

CREATE TABLE retro_links (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    retro_id INTEGER NOT NULL REFERENCES retros(id),
    kind TEXT NOT NULL CHECK (kind IN ('instruction', 'issue', 'entry')),
    instruction_id INTEGER REFERENCES instructions(id),
    entry_id INTEGER REFERENCES entries(id),
    url TEXT,
    CHECK ((instruction_id IS NOT NULL) = (kind = 'instruction')),
    CHECK ((entry_id IS NOT NULL) = (kind = 'entry')),
    CHECK ((url IS NOT NULL) = (kind = 'issue'))
);
CREATE INDEX retro_links_retro ON retro_links(retro_id, id);

CREATE TABLE refusals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL,
    command TEXT NOT NULL,
    workspace_id INTEGER,
    session TEXT,
    hold TEXT,
    refused_at TEXT NOT NULL
);
CREATE INDEX refusals_session ON refusals(workspace_id, session, id);

CREATE TABLE session_check_prints (
    session_id INTEGER PRIMARY KEY REFERENCES sessions(id),
    printed_at TEXT NOT NULL
);

ALTER TABLE workspaces ADD COLUMN context_check_every INTEGER
    CHECK (context_check_every IS NULL OR context_check_every >= 1);
ALTER TABLE workspaces ADD COLUMN context_check_after_secs INTEGER
    CHECK (context_check_after_secs IS NULL OR context_check_after_secs > 0);

ALTER TABLE sessions ADD COLUMN context_active_secs INTEGER NOT NULL DEFAULT 0
    CHECK (context_active_secs >= 0);
ALTER TABLE sessions ADD COLUMN context_last_write_at TEXT;

CREATE TABLE session_events_v7 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    kind TEXT NOT NULL CHECK (kind IN (
        'started', 'resumed', 'harness_changed', 'closed',
        'reopened', 'deleted', 'restored', 'kept', 'context_checked')),
    reason TEXT,
    details TEXT,
    acting_session_id INTEGER REFERENCES sessions(id),
    at TEXT NOT NULL,
    op TEXT,
    written_on TEXT,
    applied_at TEXT
);
INSERT INTO session_events_v7
    SELECT id, session_id, kind, reason, details, acting_session_id, at, op, written_on, applied_at
    FROM session_events;
DROP TABLE session_events;
ALTER TABLE session_events_v7 RENAME TO session_events;
CREATE INDEX session_events_session ON session_events(session_id, id);

CREATE TABLE workspace_setting_events_v7 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    setting TEXT NOT NULL CHECK (setting IN (
        'drift_after', 'friction_after', 'checkpoint_every', 'checkpoint_min_interval_secs',
        'session_idle_after_secs', 'context_check_every', 'context_check_after_secs')),
    old_value INTEGER,
    new_value INTEGER,
    user_said TEXT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    at TEXT NOT NULL,
    op TEXT,
    written_on TEXT,
    applied_at TEXT
);
INSERT INTO workspace_setting_events_v7
    SELECT id, workspace_id, setting, old_value, new_value, user_said, session_id, at,
           op, written_on, applied_at
    FROM workspace_setting_events;
DROP TABLE workspace_setting_events;
ALTER TABLE workspace_setting_events_v7 RENAME TO workspace_setting_events;
CREATE INDEX workspace_setting_events_workspace ON workspace_setting_events(workspace_id, id);

CREATE TABLE checkpoint_items_v7 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    checkpoint_id INTEGER NOT NULL REFERENCES checkpoints(id),
    number INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN (
        'overdue', 'drifting', 'next_step_missing', 'human_step_misplaced',
        'blocker_finished', 'revisit_due', 'entry_not_updated', 'next_step_stale',
        'checklist_open', 'open_fog', 'log_line', 'friction')),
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
    gid TEXT,
    CHECK ((entry_id IS NOT NULL) = (kind IN (
        'overdue', 'drifting', 'next_step_missing', 'human_step_misplaced',
        'blocker_finished', 'revisit_due', 'entry_not_updated', 'next_step_stale',
        'checklist_open'))),
    CHECK ((fog_id IS NOT NULL) = (kind = 'open_fog')),
    CHECK ((log_line_id IS NOT NULL) = (kind = 'log_line')),
    CHECK ((outcome IS NULL) = (settled_at IS NULL))
);
INSERT INTO checkpoint_items_v7
    SELECT id, checkpoint_id, number, kind, entry_id, fog_id, log_line_id, outcome, note,
           settled_version_id, settled_fog_event_id, details, settled_at, gid
    FROM checkpoint_items;
DROP TABLE checkpoint_items;
ALTER TABLE checkpoint_items_v7 RENAME TO checkpoint_items;
CREATE UNIQUE INDEX checkpoint_items_number ON checkpoint_items(checkpoint_id, number);
-- The checkpoint looks up each entry's earlier blocker_finished and
-- revisit_due items; without this, opening one scans every item ever
-- raised (retro-findings NFR-001).
CREATE INDEX checkpoint_items_entry ON checkpoint_items(entry_id, kind);
"#;

/// Schema version 8 ([ADR 0024](../../../docs/adr/0024-rename-a-workspace-with-former-names.md))
/// keeps every rename of a workspace in `workspace_renames`, a history table
/// like `workspace_setting_events`: its `from_name`s are the workspace's
/// former names, which the name lookups answer with a pointer, found through
/// the index that ignores case. It changes no row, so a workspace from before
/// it has no former names.
const MIGRATION_8: &str = r#"
CREATE TABLE workspace_renames (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    from_name TEXT NOT NULL,
    to_name TEXT NOT NULL,
    reason TEXT NOT NULL,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    renamed_at TEXT NOT NULL,
    op TEXT,
    written_on TEXT,
    applied_at TEXT
);
CREATE INDEX workspace_renames_workspace ON workspace_renames(workspace_id, id);
CREATE INDEX workspace_renames_from ON workspace_renames(from_name COLLATE NOCASE);
"#;

/// Instructions across the owner's machines (sync-service phase 5, FR-033):
/// a global or harness instruction may be scoped to one machine, by its
/// global ID, and one another machine made is kept here owned by it. A
/// machine instruction is stored as a global one with a scope machine, and
/// the combination as a harness one with a scope machine, so the layer's
/// checks and the table's triggers stay as they are.
const MIGRATION_9: &str = r#"
ALTER TABLE instructions ADD COLUMN scope_machine TEXT;
ALTER TABLE instructions ADD COLUMN owner_machine TEXT;
CREATE INDEX instructions_owner ON instructions(owner_machine);
"#;

/// Schema 10 (ADR 0026): the harnesses agents register, this machine's own
/// with no owner and those kept from other machines' copies owned by the
/// machine they came from, one per ID and owner. The built-in harnesses
/// have no row.
const MIGRATION_10: &str = r#"
CREATE TABLE harnesses (
    id            INTEGER PRIMARY KEY,
    gid           TEXT,
    slug          TEXT NOT NULL,
    name          TEXT NOT NULL,
    added_at      TEXT NOT NULL,
    owner_machine TEXT
);
CREATE UNIQUE INDEX harnesses_owned ON harnesses(slug, IFNULL(owner_machine, ''));
"#;

/// Shared workspaces (sync-service phase 6, FR-043; ADRs 0027 and 0028).
///
/// - `workspace_links`: the machines that link each workspace, from the
///   `workspace.link` operations in the service's order, by the machine's
///   global ID. The machine that first shared a workspace counts as linked
///   without a row where it's that machine's own or its copy; a machine that
///   links it keeps a row for it with `first` set.
/// - `sync_applied`: the log of operations applied to this database, with
///   the service's `seq` once it's known (an own write applied at once has
///   none until the service confirms it) and what applying it did. A
///   version is final when its operation and every one before it are
///   confirmed, which this log answers.
/// - `sync_undo`: what undoes each own operation applied ahead of the
///   service's order, so replay can rewind it.
/// - `sync_conflicts`: each operation that no longer fits, with the short
///   ID `sc<N>` every machine gives it, and how it was settled.
///
/// None of them travels in a snapshot or an operation's rows. It changes no
/// row: a workspace from before it is linked nowhere.
const MIGRATION_11: &str = r#"
CREATE TABLE workspace_links (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    machine TEXT NOT NULL,
    first INTEGER NOT NULL DEFAULT 0,
    reason TEXT,
    linked_at TEXT NOT NULL,
    op TEXT
);
CREATE UNIQUE INDEX workspace_links_machine ON workspace_links(workspace_id, machine);
CREATE TABLE sync_applied (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seq INTEGER UNIQUE,
    op TEXT NOT NULL UNIQUE,
    workspace TEXT NOT NULL,
    machine TEXT NOT NULL,
    kind TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN
        ('unconfirmed', 'applied', 'noop', 'moot', 'conflict', 'dropped', 'erased')),
    applied_at TEXT NOT NULL
);
CREATE INDEX sync_applied_workspace ON sync_applied(workspace, seq);
CREATE TABLE sync_undo (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    op TEXT NOT NULL REFERENCES sync_applied(op),
    undo TEXT NOT NULL
);
CREATE INDEX sync_undo_op ON sync_undo(op, id);
CREATE TABLE sync_conflicts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    number INTEGER NOT NULL UNIQUE,
    seq INTEGER NOT NULL,
    op TEXT NOT NULL UNIQUE,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    session_id INTEGER REFERENCES sessions(id),
    code TEXT NOT NULL,
    message TEXT NOT NULL,
    held_with TEXT,
    user_said INTEGER NOT NULL DEFAULT 0,
    raised_at TEXT NOT NULL,
    settled_at TEXT,
    settled_by_op TEXT,
    settlement TEXT CHECK (settlement IN ('redo', 'drop')),
    reason TEXT
);
CREATE INDEX sync_conflicts_session ON sync_conflicts(session_id, settled_at);
"#;

/// The time this machine received each row `changes --since` and
/// `log --since` select by, beside the history tables' `applied_at`
/// (sync-service phase 6, FR-019; ADR 0028): a log line, a friction
/// occurrence or settlement, a checkpoint, and a retro get it when they are
/// written here, and a checkpoint item when it is settled here. A row of
/// another machine arrives later than it was written, so selecting by the
/// time written would leave it out of a window it reached this machine in.
///
/// A trigger stamps each from the write's time applied, so every writer,
/// replay and snapshots included, sets it the same way. It changes no row:
/// a row from before it has none, and `--since` takes its time written.
const MIGRATION_12: &str = r#"
ALTER TABLE log_lines ADD COLUMN applied_at TEXT;
ALTER TABLE friction_occurrences ADD COLUMN applied_at TEXT;
ALTER TABLE friction_settlements ADD COLUMN applied_at TEXT;
ALTER TABLE checkpoints ADD COLUMN applied_at TEXT;
ALTER TABLE retros ADD COLUMN applied_at TEXT;
ALTER TABLE checkpoint_items ADD COLUMN settled_applied_at TEXT;
CREATE TRIGGER log_lines_applied AFTER INSERT ON log_lines
BEGIN UPDATE log_lines SET applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
CREATE TRIGGER friction_occurrences_applied AFTER INSERT ON friction_occurrences
BEGIN UPDATE friction_occurrences SET applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
CREATE TRIGGER friction_settlements_applied AFTER INSERT ON friction_settlements
BEGIN UPDATE friction_settlements SET applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
CREATE TRIGGER checkpoints_applied AFTER INSERT ON checkpoints
BEGIN UPDATE checkpoints SET applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
CREATE TRIGGER retros_applied AFTER INSERT ON retros
BEGIN UPDATE retros SET applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
CREATE TRIGGER checkpoint_items_settled_inserted AFTER INSERT ON checkpoint_items
WHEN NEW.settled_at IS NOT NULL
BEGIN UPDATE checkpoint_items SET settled_applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
CREATE TRIGGER checkpoint_items_settled AFTER UPDATE OF settled_at ON checkpoint_items
WHEN NEW.settled_at IS NOT NULL AND OLD.settled_at IS NULL
BEGIN UPDATE checkpoint_items SET settled_applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
"#;

/// Schema 12's two triggers that stamp when a checkpoint item was settled
/// here, which schema 13 makes again on the table it rebuilds. Kept apart
/// from [`MIGRATION_12`], whose text a database already migrated ran.
const CHECKPOINT_ITEMS_SETTLED_TRIGGERS: &str = "
CREATE TRIGGER checkpoint_items_settled_inserted AFTER INSERT ON checkpoint_items
WHEN NEW.settled_at IS NOT NULL
BEGIN UPDATE checkpoint_items SET settled_applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
CREATE TRIGGER checkpoint_items_settled AFTER UPDATE OF settled_at ON checkpoint_items
WHEN NEW.settled_at IS NOT NULL AND OLD.settled_at IS NULL
BEGIN UPDATE checkpoint_items SET settled_applied_at = orcnotes_applied_at() WHERE rowid = NEW.rowid; END;
";

/// Wake triggers, park reasons, and deadlines (wake-triggers-deadlines
/// FR-030, FR-031; [ADR 0029](../../../docs/adr/0029-wake-triggers-and-deadlines.md)).
///
/// - `entries.wake_on_id`: the entry a parked entry waits on, a reference
///   to `entries`, so snapshots, copies, and the undo log carry it by global
///   ID as they carry every reference. Whether the entry is parked is
///   derived from it and the trigger's versions, never stored.
/// - `entries.wake_on_version`: the trigger's version the park was written
///   against, as this machine numbers it: the park ends at the first
///   version after it in a done-group status, so reopening the trigger
///   doesn't park the entry again. The operation names that version by the
///   operation that wrote it, or by its number when none did.
/// - `entry_versions.wake_on_version`: the entry's `wake_on_version` as
///   the version left it, so the retro counts each past park from the
///   trigger's version it was written against.
/// - `entries.park_reason`: why the agent parked it, until the park is
///   cleared.
/// - `entries.deadline_at`: when the real world needs the entry.
/// - `workspaces.deadline_warning_secs`: how long before a deadline a
///   checkpoint warns, the default when null.
///
/// `checkpoint_items` and `workspace_setting_events` are rebuilt with their
/// rows copied as they are, because SQLite can't widen a `CHECK`: an item
/// can be `deadline_near` or `deadline_passed`, settled `on-track` or
/// `still-needed`, and a setting the deadline warning. Their indexes are
/// made here, and their triggers and the global-ID index in
/// [`schema_13_triggers`]. Every new column
/// is null for existing rows: the migration invents no park, trigger, or
/// deadline, and adds no table.
const MIGRATION_13: &str = r#"
ALTER TABLE entries ADD COLUMN wake_on_id INTEGER REFERENCES entries(id);
ALTER TABLE entries ADD COLUMN wake_on_version INTEGER;
ALTER TABLE entry_versions ADD COLUMN wake_on_version INTEGER;
ALTER TABLE entries ADD COLUMN park_reason TEXT;
ALTER TABLE entries ADD COLUMN deadline_at TEXT;
ALTER TABLE workspaces ADD COLUMN deadline_warning_secs INTEGER
    CHECK (deadline_warning_secs IS NULL OR deadline_warning_secs > 0);

CREATE TABLE workspace_setting_events_v13 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id),
    setting TEXT NOT NULL CHECK (setting IN (
        'drift_after', 'friction_after', 'checkpoint_every', 'checkpoint_min_interval_secs',
        'session_idle_after_secs', 'context_check_every', 'context_check_after_secs',
        'deadline_warning_secs')),
    old_value INTEGER,
    new_value INTEGER,
    user_said TEXT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    at TEXT NOT NULL,
    op TEXT,
    written_on TEXT,
    applied_at TEXT
);
INSERT INTO workspace_setting_events_v13
    SELECT id, workspace_id, setting, old_value, new_value, user_said, session_id, at,
           op, written_on, applied_at
    FROM workspace_setting_events;
DROP TABLE workspace_setting_events;
ALTER TABLE workspace_setting_events_v13 RENAME TO workspace_setting_events;
CREATE INDEX workspace_setting_events_workspace ON workspace_setting_events(workspace_id, id);

CREATE TABLE checkpoint_items_v13 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    checkpoint_id INTEGER NOT NULL REFERENCES checkpoints(id),
    number INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN (
        'overdue', 'drifting', 'next_step_missing', 'human_step_misplaced',
        'blocker_finished', 'revisit_due', 'entry_not_updated', 'next_step_stale',
        'checklist_open', 'deadline_near', 'deadline_passed', 'open_fog', 'log_line',
        'friction')),
    entry_id INTEGER REFERENCES entries(id),
    fog_id INTEGER REFERENCES fog_items(id),
    log_line_id INTEGER REFERENCES log_lines(id),
    outcome TEXT CHECK (outcome IS NULL OR outcome IN (
        'resolved', 'no-update-needed', 'still-current', 'still-open',
        'no-promise', 'follow-up', 'none', 'recorded', 'on-track', 'still-needed')),
    note TEXT,
    settled_version_id INTEGER REFERENCES entry_versions(id),
    settled_fog_event_id INTEGER REFERENCES fog_events(id),
    details TEXT,
    settled_at TEXT,
    gid TEXT,
    settled_applied_at TEXT,
    CHECK ((entry_id IS NOT NULL) = (kind IN (
        'overdue', 'drifting', 'next_step_missing', 'human_step_misplaced',
        'blocker_finished', 'revisit_due', 'entry_not_updated', 'next_step_stale',
        'checklist_open', 'deadline_near', 'deadline_passed'))),
    CHECK ((fog_id IS NOT NULL) = (kind = 'open_fog')),
    CHECK ((log_line_id IS NOT NULL) = (kind = 'log_line')),
    CHECK ((outcome IS NULL) = (settled_at IS NULL))
);
INSERT INTO checkpoint_items_v13
    SELECT id, checkpoint_id, number, kind, entry_id, fog_id, log_line_id, outcome, note,
           settled_version_id, settled_fog_event_id, details, settled_at, gid,
           settled_applied_at
    FROM checkpoint_items;
DROP TABLE checkpoint_items;
ALTER TABLE checkpoint_items_v13 RENAME TO checkpoint_items;
CREATE UNIQUE INDEX checkpoint_items_number ON checkpoint_items(checkpoint_id, number);
CREATE INDEX checkpoint_items_entry ON checkpoint_items(entry_id, kind);
"#;

/// A log line's declaration that it promises nothing (`log add
/// --no-promise`), and an entry version's record that the agent kept the
/// entry's human note unchanged (`entry edit --append
/// --human-note-unchanged`) (agent-friction FR-018, FR-022, FR-024). It
/// invents no declaration: every line and version from before reads as
/// false. Phase 3 of the `agent-friction` track took 13 while #228 was open;
/// #228 landed first with 13, so this step follows it as 14.
const MIGRATION_14: &str = r#"
ALTER TABLE log_lines ADD COLUMN no_promise INTEGER NOT NULL DEFAULT 0;
ALTER TABLE entry_versions ADD COLUMN human_note_unchanged INTEGER NOT NULL DEFAULT 0;
"#;

/// A workflow change names the rows it touches by global ID as well as by
/// name: each new history row records them in its change's `ids`. This
/// step adds no column; its Rust step, `after`, gives each history row from
/// before the global IDs it can resolve unambiguously, and leaves the rest
/// without them, which a later share's redo holds back as unsure rather
/// than match by name ([ADR 0030](../../../docs/adr/0030-workflow-changes-name-rows-by-global-id.md)).
const MIGRATION_15: &str = "-- Schema 15 backfills workflow_changes.change in Rust (`after`).";
