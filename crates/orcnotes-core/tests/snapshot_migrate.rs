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
