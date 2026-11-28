//! The schema and its forward-only migrations (ADR 0002).

use crate::error::{Error, ErrorCode, Result};
use rusqlite::{Connection, TransactionBehavior};

const MIGRATIONS: &[&str] = &[MIGRATION_1, MIGRATION_2];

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
            "the database uses schema {version}, newer than this CLI's {SCHEMA_VERSION}; upgrade ornotes"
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
