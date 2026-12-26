//! Migrating an older workspace snapshot on arrival (workspace-rename
//! FR-016, AC-007; ADR 0019): a step per schema from the oldest a build
//! migrates, and a refusal for a newer schema or one no step reaches.

use orcnotes_core::ErrorCode;
use orcnotes_core::schema::SCHEMA_VERSION;
use orcnotes_core::sync::operation::{SnapshotTable, WorkspaceSnapshot};
use orcnotes_core::sync::snapshot::{OLDEST_MIGRATABLE, migrate};

fn snapshot(tables: &[&str]) -> WorkspaceSnapshot {
    WorkspaceSnapshot {
        name: "repo".to_owned(),
        remote_url: None,
        tables: tables
            .iter()
            .map(|table| SnapshotTable {
                table: (*table).to_owned(),
                columns: Vec::new(),
                rows: Vec::new(),
            })
            .collect(),
    }
}

#[test]
fn given_the_oldest_migratable_schema_then_it_is_7() {
    assert_eq!(OLDEST_MIGRATABLE, 7);
}

#[test]
fn given_a_schema_7_snapshot_when_it_is_migrated_then_its_tables_are_unchanged() {
    let mut migrated = snapshot(&["workspaces", "entries"]);
    migrate(&mut migrated, 7).unwrap();
    assert_eq!(migrated, snapshot(&["workspaces", "entries"]));
}

#[test]
fn given_a_schema_7_snapshot_carrying_workspace_renames_when_it_is_migrated_then_it_is_refused() {
    let mut migrated = snapshot(&["workspaces", "workspace_renames"]);
    assert_eq!(
        migrate(&mut migrated, 7).unwrap_err().code,
        ErrorCode::Storage
    );
}

#[test]
fn given_a_snapshot_at_this_schema_when_it_is_migrated_then_nothing_changes() {
    let mut migrated = snapshot(&["workspaces", "workspace_renames"]);
    migrate(&mut migrated, SCHEMA_VERSION).unwrap();
    assert_eq!(migrated, snapshot(&["workspaces", "workspace_renames"]));
}

#[test]
fn given_a_snapshot_from_a_newer_schema_when_it_is_migrated_then_it_is_refused() {
    let mut migrated = snapshot(&["workspaces"]);
    let error = migrate(&mut migrated, SCHEMA_VERSION + 1).unwrap_err();
    assert!(error.message.contains("can't be applied at schema"));
}

#[test]
fn given_a_schema_6_snapshot_when_it_is_migrated_then_it_is_refused() {
    let mut migrated = snapshot(&["workspaces"]);
    let error = migrate(&mut migrated, 6).unwrap_err();
    assert!(error.message.contains("can't be applied at schema"));
}

mod given_a_machine_share {
    use super::*;
    use orcnotes_core::sync::operation::MachineSnapshot;
    use orcnotes_core::sync::snapshot::migrate_machine;

    fn share(tables: &[&str]) -> MachineSnapshot {
        MachineSnapshot {
            tables: tables
                .iter()
                .map(|table| SnapshotTable {
                    table: (*table).to_owned(),
                    columns: Vec::new(),
                    rows: Vec::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn when_a_schema_7_share_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = share(&["instructions", "friction_policies"]);
        migrate_machine(&mut migrated, 7).unwrap();
        assert_eq!(migrated, share(&["instructions", "friction_policies"]));
    }

    #[test]
    fn when_a_share_from_a_newer_schema_is_migrated_then_it_is_refused() {
        let mut migrated = share(&["instructions"]);
        let error = migrate_machine(&mut migrated, SCHEMA_VERSION + 1).unwrap_err();
        assert!(error.message.contains("can't be applied at schema"));
    }

    #[test]
    fn when_a_schema_6_share_is_migrated_then_it_is_refused() {
        let mut migrated = share(&["instructions"]);
        let error = migrate_machine(&mut migrated, 6).unwrap_err();
        assert!(error.message.contains("can't be applied at schema"));
    }
}

/// Schema 9 adds `instructions.scope_machine` and `owner_machine`
/// (sync-service phase 5, FR-033).
mod given_a_schema_8_snapshot {
    use super::*;

    fn with_instruction_columns(columns: &[&str]) -> WorkspaceSnapshot {
        let mut migrated = snapshot(&["workspaces", "instructions"]);
        migrated.tables[1].columns = columns.iter().map(|c| (*c).to_owned()).collect();
        migrated
    }

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = with_instruction_columns(&["id", "layer", "text"]);
        migrate(&mut migrated, 8).unwrap();
        assert_eq!(migrated, with_instruction_columns(&["id", "layer", "text"]));
    }

    #[test]
    fn when_it_carries_a_scope_machine_then_it_is_refused() {
        let mut migrated = with_instruction_columns(&["id", "scope_machine"]);
        let error = migrate(&mut migrated, 8).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }
}

mod given_a_schema_8_machine_share {
    use super::*;
    use orcnotes_core::sync::operation::MachineSnapshot;
    use orcnotes_core::sync::snapshot::migrate_machine;

    fn share(columns: &[&str]) -> MachineSnapshot {
        MachineSnapshot {
            tables: vec![SnapshotTable {
                table: "instructions".to_owned(),
                columns: columns.iter().map(|c| (*c).to_owned()).collect(),
                rows: Vec::new(),
            }],
        }
    }

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = share(&["id", "layer", "text"]);
        migrate_machine(&mut migrated, 8).unwrap();
        assert_eq!(migrated, share(&["id", "layer", "text"]));
    }

    #[test]
    fn when_it_carries_an_owner_machine_then_it_is_refused() {
        let mut migrated = share(&["id", "owner_machine"]);
        let error = migrate_machine(&mut migrated, 8).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }
}

/// Schema 10 adds `harnesses` (ADR 0026).
mod given_a_schema_9_snapshot {
    use super::*;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = snapshot(&["workspaces", "entries"]);
        migrate(&mut migrated, 9).unwrap();
        assert_eq!(migrated, snapshot(&["workspaces", "entries"]));
    }

    #[test]
    fn when_it_carries_harnesses_then_it_is_refused() {
        let mut migrated = snapshot(&["workspaces", "harnesses"]);
        let error = migrate(&mut migrated, 9).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }
}

mod given_a_schema_9_machine_share {
    use super::*;
    use orcnotes_core::sync::operation::MachineSnapshot;
    use orcnotes_core::sync::snapshot::migrate_machine;

    fn share(tables: &[&str]) -> MachineSnapshot {
        MachineSnapshot {
            tables: tables
                .iter()
                .map(|table| SnapshotTable {
                    table: (*table).to_owned(),
                    columns: Vec::new(),
                    rows: Vec::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = share(&["instructions", "friction_policies"]);
        migrate_machine(&mut migrated, 9).unwrap();
        assert_eq!(migrated, share(&["instructions", "friction_policies"]));
    }

    #[test]
    fn when_it_carries_harnesses_then_it_is_refused() {
        let mut migrated = share(&["instructions", "harnesses"]);
        let error = migrate_machine(&mut migrated, 9).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }
}

/// Schema 11 adds the tables of the first build of shared workspaces
/// (sync-service phase 6, FR-043), which no snapshot carries.
mod given_a_schema_10_snapshot {
    use super::*;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = snapshot(&["workspaces", "entries"]);
        migrate(&mut migrated, 10).unwrap();
        assert_eq!(migrated, snapshot(&["workspaces", "entries"]));
    }

    #[test]
    fn when_it_carries_workspace_links_then_it_is_refused() {
        let mut migrated = snapshot(&["workspaces", "workspace_links"]);
        let error = migrate(&mut migrated, 10).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }
}

mod given_a_schema_10_machine_share {
    use super::*;
    use orcnotes_core::sync::operation::MachineSnapshot;
    use orcnotes_core::sync::snapshot::migrate_machine;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let share = || MachineSnapshot {
            tables: vec![SnapshotTable {
                table: "instructions".to_owned(),
                columns: vec!["id".to_owned(), "owner_machine".to_owned()],
                rows: Vec::new(),
            }],
        };
        let mut migrated = share();
        migrate_machine(&mut migrated, 10).unwrap();
        assert_eq!(migrated, share());
    }
}

/// Schema 12 adds the time this machine received a log line, a friction
/// occurrence or settlement, a checkpoint or its settled item, and a retro
/// (sync-service phase 6, FR-019), which each machine stamps for itself.
mod given_a_schema_11_snapshot {
    use super::*;

    fn carrying(table: &str, column: &str) -> WorkspaceSnapshot {
        let mut snapshot = snapshot(&["workspaces"]);
        snapshot.tables.push(SnapshotTable {
            table: table.to_owned(),
            columns: vec!["id".to_owned(), column.to_owned()],
            rows: Vec::new(),
        });
        snapshot
    }

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = snapshot(&["workspaces", "log_lines"]);
        migrate(&mut migrated, 11).unwrap();
        assert_eq!(migrated, snapshot(&["workspaces", "log_lines"]));
    }

    #[test]
    fn when_its_log_lines_carry_a_time_received_then_it_is_refused() {
        let mut migrated = carrying("log_lines", "applied_at");
        let error = migrate(&mut migrated, 11).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }

    #[test]
    fn when_its_checkpoint_items_carry_a_time_settled_here_then_it_is_refused() {
        let mut migrated = carrying("checkpoint_items", "settled_applied_at");
        let error = migrate(&mut migrated, 11).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }
}

/// Schema 13 adds an entry's wake trigger, park reason, and deadline, and a
/// workspace's deadline warning (wake-triggers-deadlines FR-033): a schema
/// 12 snapshot carries none, which is right, since schema 12 had none.
mod given_a_schema_12_snapshot {
    use super::*;

    fn carrying(table: &str, column: &str) -> WorkspaceSnapshot {
        let mut snapshot = snapshot(&["workspaces"]);
        snapshot.tables.push(SnapshotTable {
            table: table.to_owned(),
            columns: vec!["id".to_owned(), column.to_owned()],
            rows: Vec::new(),
        });
        snapshot
    }

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = snapshot(&["workspaces", "entries"]);
        migrate(&mut migrated, 12).unwrap();
        assert_eq!(migrated, snapshot(&["workspaces", "entries"]));
    }

    #[test]
    fn when_its_entries_carry_a_wake_trigger_then_it_is_refused() {
        let mut migrated = carrying("entries", "wake_on_id");
        let error = migrate(&mut migrated, 12).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }

    #[test]
    fn when_its_entries_carry_a_wake_trigger_version_then_it_is_refused() {
        let mut migrated = carrying("entries", "wake_on_version");
        let error = migrate(&mut migrated, 12).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }

    #[test]
    fn when_its_versions_carry_a_wake_trigger_version_then_it_is_refused() {
        let mut migrated = carrying("entry_versions", "wake_on_version");
        let error = migrate(&mut migrated, 12).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }

    #[test]
    fn when_its_entries_carry_a_deadline_then_it_is_refused() {
        let mut migrated = carrying("entries", "deadline_at");
        let error = migrate(&mut migrated, 12).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }

    #[test]
    fn when_its_workspace_carries_a_deadline_warning_then_it_is_refused() {
        let mut migrated = carrying("workspaces", "deadline_warning_secs");
        let error = migrate(&mut migrated, 12).unwrap_err();
        assert!(error.message.contains("doesn't have"));
    }
}

mod given_a_schema_12_machine_share {
    use super::*;
    use orcnotes_core::sync::operation::MachineSnapshot;
    use orcnotes_core::sync::snapshot::migrate_machine;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let share = || MachineSnapshot {
            tables: vec![SnapshotTable {
                table: "instructions".to_owned(),
                columns: vec!["id".to_owned(), "owner_machine".to_owned()],
                rows: Vec::new(),
            }],
        };
        let mut migrated = share();
        migrate_machine(&mut migrated, 12).unwrap();
        assert_eq!(migrated, share());
    }
}

/// Schema 14 adds a log line's declaration that it promises nothing and an
/// entry version's record that its human note was kept unchanged
/// (agent-friction FR-024): a schema 13 snapshot carries neither, and its
/// rows read both as false.
mod given_a_schema_13_snapshot {
    use super::*;

    fn carrying(table: &str, column: &str) -> WorkspaceSnapshot {
        let mut snapshot = snapshot(&["workspaces"]);
        snapshot.tables.push(SnapshotTable {
            table: table.to_owned(),
            columns: vec!["id".to_owned(), column.to_owned()],
            rows: Vec::new(),
        });
        snapshot
    }

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = snapshot(&["workspaces", "log_lines", "entry_versions"]);
        migrate(&mut migrated, 13).unwrap();
        assert_eq!(
            migrated,
            snapshot(&["workspaces", "log_lines", "entry_versions"])
        );
    }

    #[test]
    fn when_its_log_lines_carry_no_promise_then_it_is_refused() {
        let mut migrated = carrying("log_lines", "no_promise");
        let error = migrate(&mut migrated, 13).unwrap_err();
        assert!(
            error.message.contains("schema 13 doesn't have"),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_its_entry_versions_carry_human_note_unchanged_then_it_is_refused() {
        let mut migrated = carrying("entry_versions", "human_note_unchanged");
        let error = migrate(&mut migrated, 13).unwrap_err();
        assert!(
            error.message.contains("schema 13 doesn't have"),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_its_entries_carry_a_wake_trigger_then_it_is_migrated() {
        let mut migrated = carrying("entries", "wake_on_id");
        assert!(migrate(&mut migrated, 13).is_ok());
    }
}

/// Schema 14 changes none of a machine's own tables.
mod given_a_schema_13_machine_share {
    use super::*;
    use orcnotes_core::sync::operation::MachineSnapshot;
    use orcnotes_core::sync::snapshot::migrate_machine;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let share = || MachineSnapshot {
            tables: vec![SnapshotTable {
                table: "instructions".to_owned(),
                columns: vec!["id".to_owned(), "owner_machine".to_owned()],
                rows: Vec::new(),
            }],
        };
        let mut migrated = share();
        migrate_machine(&mut migrated, 13).unwrap();
        assert_eq!(migrated, share());
    }
}

/// Schema 15 adds no column: a schema 14 snapshot's workflow changes carry
/// no `ids`, and a redo matches them by name (ADR 0030). A guard: at schema
/// 14 it passes too, with no step to run.
mod given_a_schema_14_snapshot {
    use super::*;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = snapshot(&["workspaces", "workflows", "workflow_changes"]);
        migrate(&mut migrated, 14).unwrap();
        assert_eq!(
            migrated,
            snapshot(&["workspaces", "workflows", "workflow_changes"])
        );
    }
}

/// Schema 15 changes none of a machine's own tables. A guard, as above.
mod given_a_schema_14_machine_share {
    use super::*;
    use orcnotes_core::sync::operation::MachineSnapshot;
    use orcnotes_core::sync::snapshot::migrate_machine;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let share = || MachineSnapshot {
            tables: vec![SnapshotTable {
                table: "instructions".to_owned(),
                columns: vec!["id".to_owned(), "owner_machine".to_owned()],
                rows: Vec::new(),
            }],
        };
        let mut migrated = share();
        migrate_machine(&mut migrated, 14).unwrap();
        assert_eq!(migrated, share());
    }
}

/// Schema 16 drops only tables no snapshot carries (sync-service FR-052), so
/// a full copy from 0.7.0 to 0.9.0, at schema 15, applies as it is.
mod given_a_schema_15_snapshot {
    use super::*;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let mut migrated = snapshot(&["workspaces", "entries", "workspace_renames"]);
        migrate(&mut migrated, 15).unwrap();
        assert_eq!(
            migrated,
            snapshot(&["workspaces", "entries", "workspace_renames"])
        );
    }
}

/// Schema 16 changes none of a machine's own tables.
mod given_a_schema_15_machine_share {
    use super::*;
    use orcnotes_core::sync::operation::MachineSnapshot;
    use orcnotes_core::sync::snapshot::migrate_machine;

    #[test]
    fn when_it_is_migrated_then_its_tables_are_unchanged() {
        let share = || MachineSnapshot {
            tables: vec![SnapshotTable {
                table: "instructions".to_owned(),
                columns: vec!["id".to_owned(), "owner_machine".to_owned()],
                rows: Vec::new(),
            }],
        };
        let mut migrated = share();
        migrate_machine(&mut migrated, 15).unwrap();
        assert_eq!(migrated, share());
    }
}
