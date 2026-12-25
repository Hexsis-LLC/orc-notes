//! Deleting a workspace (workspace-delete FR-005 to FR-008, FR-010's
//! temporary refusal, FR-013, AC-003, AC-004): one transaction removes every
//! row the workspace owns and clears the session references global rows
//! hold, with no backup; the record of deletions remembers it, so a checkout
//! of it is told the user deleted it.

use std::collections::{BTreeMap, BTreeSet};

use orcnotes_core::deletion::{self, Deleted, Preview, RecordFailure};
use orcnotes_core::detect::Locator;
use orcnotes_core::workspace::{self, InitSource};
use orcnotes_core::{Error, ErrorCode, Store};
use rusqlite::{Connection, params};
use tempfile::TempDir;

mod support;

mod given_two_workspaces_seeded_across_every_table {
    use super::*;

    fn setup() -> Seeded {
        Seeded::new()
    }

    #[test]
    fn then_every_table_is_in_the_map() {
        let seeded = setup();
        let tables = tables(seeded.store.connection());
        let mapped: BTreeSet<String> = MAP.iter().map(|g| g.table.to_owned()).collect();
        assert_eq!(tables, mapped, "every table needs a place in the map");
    }

    #[test]
    fn then_the_seed_fills_every_owned_and_global_group() {
        let seeded = setup();
        let empty: Vec<String> = MAP
            .iter()
            .filter(|g| matches!(g.kind, Kind::Owned | Kind::Global(_)))
            .filter(|g| match g.kind {
                Kind::Global(column) => {
                    named_rows(seeded.store.connection(), g, column, seeded.doomed).is_empty()
                }
                _ => rows_of(seeded.store.connection(), g, seeded.doomed).is_empty(),
            })
            .map(|g| format!("{} ({:?})", g.table, g.kind))
            .collect();
        assert!(empty.is_empty(), "seed no row in {empty:?}");
    }

    #[test]
    fn then_every_row_of_every_table_falls_into_exactly_one_group() {
        let seeded = setup();
        let conn = seeded.store.connection();
        let mut counts: BTreeMap<(String, i64), usize> = BTreeMap::new();
        for (table, rows) in snapshot(conn) {
            for rowid in rows.keys() {
                counts.insert((table.clone(), *rowid), 0);
            }
        }
        for group in MAP {
            let workspaces: &[(i64, &str)] = match group.kind {
                Kind::Owned | Kind::SyncBookkeeping | Kind::Erased => &[seeded.doomed, seeded.kept],
                _ => &[seeded.doomed],
            };
            let rows: BTreeSet<i64> = workspaces
                .iter()
                .flat_map(|workspace| rows_of(conn, group, *workspace))
                .collect();
            for rowid in rows {
                *counts.get_mut(&(group.table.to_owned(), rowid)).unwrap() += 1;
            }
        }
        let wrong: Vec<_> = counts
            .into_iter()
            .filter(|(_, count)| *count != 1)
            .collect();
        assert!(
            wrong.is_empty(),
            "rows in no group or in several: {wrong:?}"
        );
    }

    mod when_one_is_deleted {
        use super::*;

        #[test]
        fn then_every_table_is_as_before_but_for_its_rows_and_the_references_cleared() {
            let outcome = act();
            let mut expected = outcome.before.clone();
            for (table, rowids) in &outcome.owned {
                for rowid in rowids {
                    expected.get_mut(*table).unwrap().remove(rowid);
                }
            }
            for ((table, column), rowids) in &outcome.global {
                let at = column_index(outcome.seeded.store.connection(), table, column);
                for rowid in rowids {
                    expected.get_mut(*table).unwrap().get_mut(rowid).unwrap()[at] =
                        "NULL".to_owned();
                }
            }
            assert_eq!(outcome.after, expected);
        }

        fn act() -> Outcome {
            let mut seeded = setup();
            let owned = owned_rows(&seeded, seeded.doomed);
            let global = global_rows(&seeded, seeded.doomed);
            let kept_owned = owned_rows(&seeded, seeded.kept);
            let before = snapshot(seeded.store.connection());
            let deleted = workspace::delete(&mut seeded.store, "doomed").unwrap();
            let after = snapshot(seeded.store.connection());
            Outcome {
                seeded,
                deleted,
                owned,
                global,
                kept_owned,
                before,
                after,
            }
        }

        #[test]
        fn then_no_owned_row_of_it_is_left() {
            let outcome = act();
            let left: Vec<String> = outcome
                .owned
                .iter()
                .flat_map(|(table, rowids)| {
                    rowids
                        .iter()
                        .filter(|rowid| outcome.after[*table].contains_key(rowid))
                        .map(move |rowid| format!("{table} {rowid}"))
                })
                .collect();
            assert!(left.is_empty(), "left: {left:?}");
        }

        #[test]
        fn then_its_session_references_in_global_rows_are_null() {
            let outcome = act();
            for ((table, column), rowids) in &outcome.global {
                for rowid in rowids {
                    let value: Option<i64> = outcome
                        .seeded
                        .store
                        .connection()
                        .query_row(
                            &format!("SELECT {column} FROM {table} WHERE rowid = ?1"),
                            [rowid],
                            |row| row.get(0),
                        )
                        .unwrap();
                    assert_eq!(value, None, "{table}.{column} of row {rowid}");
                }
            }
        }

        #[test]
        fn then_the_global_rows_are_otherwise_unchanged() {
            let outcome = act();
            for ((table, column), rowids) in &outcome.global {
                let at = column_index(outcome.seeded.store.connection(), table, column);
                for rowid in rowids {
                    let mut before = outcome.before[*table][rowid].clone();
                    before[at] = "NULL".to_owned();
                    assert_eq!(outcome.after[*table][rowid], before, "{table} row {rowid}");
                }
            }
        }

        #[test]
        fn then_the_other_workspaces_rows_are_unchanged() {
            let outcome = act();
            for (table, rowids) in &outcome.kept_owned {
                for rowid in rowids {
                    assert_eq!(
                        outcome.after[*table].get(rowid),
                        outcome.before[*table].get(rowid),
                        "{table} row {rowid}"
                    );
                }
            }
        }

        #[test]
        fn then_the_machines_own_rows_are_unchanged() {
            let outcome = act();
            for group in MAP
                .iter()
                .filter(|g| matches!(g.kind, Kind::MachineLocal | Kind::MachineLevel))
            {
                for rowid in rows_of(
                    outcome.seeded.store.connection(),
                    group,
                    outcome.seeded.kept,
                ) {
                    assert_eq!(
                        outcome.after[group.table].get(&rowid),
                        outcome.before[group.table].get(&rowid),
                        "{} row {rowid}",
                        group.table
                    );
                }
            }
        }

        #[test]
        fn then_no_backup_file_is_written() {
            let outcome = act();
            let backups: Vec<String> = std::fs::read_dir(outcome.seeded.dir.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.contains(".backup-"))
                .collect();
            assert!(backups.is_empty(), "backups: {backups:?}");
        }

        #[test]
        fn then_the_record_of_deletions_names_it_with_its_repository() {
            let outcome = act();
            let record = deletion::record(outcome.seeded.dir.path()).unwrap();
            assert!(record.iter().any(|d| d.workspace == "doomed"
                && d.repo_root.as_deref() == Some("/repos/doomed")
                && d.gid.as_deref() == Some("gid-ws-doomed")));
        }

        #[test]
        fn then_it_reports_the_checkpoint_completed() {
            assert!(act().deleted.checkpointed);
        }

        #[cfg(unix)]
        #[test]
        fn then_the_record_is_readable_only_by_the_user() {
            use std::os::unix::fs::PermissionsExt;
            let outcome = act();
            let mode = std::fs::metadata(outcome.seeded.dir.path().join(deletion::RECORD_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn when_it_is_previewed_then_it_counts_what_goes() {
        let seeded = setup();
        let preview = deletion::preview(seeded.store.connection(), "doomed").unwrap();
        assert_eq!(
            preview,
            Preview {
                workspace: "doomed".into(),
                repo_root: Some("/repos/doomed".into()),
                sessions: 2,
                open_sessions: vec!["s1".into()],
                entries: 2,
                unfinished_entries: 1,
                fog_items: 1,
                log_lines: 1,
                workspace_instructions: 1,
            }
        );
    }
}

/// Issue #309: sync replaces and removes a workspace's rows with a list of
/// its own, which a foreign key added later must not break either.
mod given_rows_outside_a_workspace_naming_it_in_every_column_that_can {
    use super::*;
    use orcnotes_core::sync::snapshot as share;

    /// Points each nullable foreign key of the rows no workspace owns at a
    /// row of `doomed`, by the schema's own list. One in `workspace_id` would
    /// make the row the workspace's.
    fn setup() -> Seeded {
        let seeded = Seeded::new();
        let conn = seeded.store.connection();
        let doomed = owned_rows(&seeded, seeded.doomed);
        let kept = owned_rows(&seeded, seeded.kept);
        for table in tables(conn) {
            let owned: Vec<String> = [&doomed, &kept]
                .iter()
                .filter_map(|rows| rows.get(table.as_str()))
                .flatten()
                .map(i64::to_string)
                .collect();
            for (column, target) in nullable_references(conn, &table) {
                if let Some(row) = doomed.get(target.as_str()).and_then(BTreeSet::first) {
                    let sql = format!(
                        "UPDATE {table} SET {column} = {row} WHERE rowid NOT IN ({})",
                        owned.join(", ")
                    );
                    conn.execute(&sql, []).unwrap();
                }
            }
        }
        seeded
    }

    fn nullable_references(conn: &Connection, table: &str) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare(
                "SELECT f.\"from\", f.\"table\" FROM pragma_foreign_key_list(?1) f
                   JOIN pragma_table_info(?1) c ON c.name = f.\"from\"
                  WHERE c.\"notnull\" = 0 AND c.name != 'workspace_id'",
            )
            .unwrap();
        stmt.query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn when_a_newer_snapshot_replaces_it_in_a_copy_then_no_foreign_key_refuses_it() {
        let mut seeded = setup();
        let conn = seeded.store.connection();
        conn.execute(
            "UPDATE workspaces SET received_at = 't' WHERE id = ?1",
            [seeded.doomed.0],
        )
        .unwrap();
        let snapshot = share::take(conn, seeded.doomed.0).unwrap();

        let replaced = seeded
            .store
            .write(|tx| share::replace_received(tx, &snapshot));

        assert!(replaced.is_ok(), "{replaced:?}");
    }
}

mod given_a_workspace_from_another_machine {
    use super::*;

    fn setup() -> Seeded {
        let seeded = Seeded::new();
        seeded
            .store
            .connection()
            .execute(
                "UPDATE workspaces SET received_at = '2026-12-01T00:00:00.000Z' WHERE name = 'doomed'",
                [],
            )
            .unwrap();
        seeded
    }

    mod when_it_is_deleted {
        use super::*;

        fn act() -> (Error, Snapshot, Snapshot) {
            let mut seeded = setup();
            let before = snapshot(seeded.store.connection());
            let error = workspace::delete(&mut seeded.store, "doomed").unwrap_err();
            let after = snapshot(seeded.store.connection());
            (error, before, after)
        }

        #[test]
        fn then_it_is_refused_as_on_another_machine() {
            assert_eq!(act().0.code, ErrorCode::WorkspaceOnOtherMachine);
        }

        #[test]
        fn then_its_details_name_the_workspace_and_its_machine() {
            assert_eq!(
                act().0.details,
                Some(serde_json::json!({"workspace": "doomed", "machine": "arch-laptop"}))
            );
        }

        #[test]
        fn then_nothing_changes() {
            let (_, before, after) = act();
            assert_eq!(before, after);
        }
    }
}

mod given_a_workspace_shared_on_a_machine_that_writes_to_no_service {
    use super::*;

    fn setup() -> Seeded {
        let seeded = Seeded::new();
        seeded
            .store
            .connection()
            .execute_batch(
                "INSERT INTO sync_state (key, value) VALUES ('shared:svc-1:gid-ws-doomed', '2026-12-01T00:00:00.000Z');
                 INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at, sent_at, seq)
                 VALUES ('op-doomed', 'gid-machine', 9, 'gid-ws-doomed', 'entry.add', '{\"kind\": \"entry.add\", \"body\": {\"title\": \"Secret\"}}', '2026-12-01T00:00:00.000Z', '2026-12-01T00:00:01.000Z', 41);",
            )
            .unwrap();
        seeded
    }

    mod when_it_is_deleted {
        use super::*;

        fn act() -> Seeded {
            let mut seeded = setup();
            workspace::delete(&mut seeded.store, "doomed").unwrap();
            seeded
        }

        #[test]
        fn then_it_is_gone() {
            assert!(!workspace_exists(act().store.connection(), "doomed"));
        }

        #[test]
        fn then_its_shared_keys_are_gone() {
            let seeded = act();
            let keys: i64 = seeded
                .store
                .connection()
                .query_row(
                    "SELECT COUNT(*) FROM sync_state WHERE key LIKE 'shared:%:gid-ws-doomed'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(keys, 0);
        }

        #[test]
        fn then_its_outbox_row_is_an_erased_operation_keeping_its_ids_and_sequence_numbers() {
            let seeded = act();
            let row: (String, String, i64, String, String, i64) = seeded
                .store
                .connection()
                .query_row(
                    "SELECT op, machine, machine_seq, kind, sent_at, seq FROM sync_outbox WHERE workspace = 'gid-ws-doomed'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
                )
                .unwrap();
            assert_eq!(
                row,
                (
                    "op-doomed".to_owned(),
                    "gid-machine".to_owned(),
                    9,
                    "operation.erased".to_owned(),
                    "2026-12-01T00:00:01.000Z".to_owned(),
                    41
                )
            );
        }

        #[test]
        fn then_its_outbox_row_holds_none_of_its_work() {
            let seeded = act();
            let envelope: String = seeded
                .store
                .connection()
                .query_row(
                    "SELECT envelope FROM sync_outbox WHERE workspace = 'gid-ws-doomed'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(!envelope.contains("Secret"), "{envelope}");
        }

        #[test]
        fn then_it_records_no_delete_to_send() {
            let seeded = act();
            let deletes: i64 = seeded
                .store
                .connection()
                .query_row(
                    "SELECT COUNT(*) FROM sync_outbox WHERE kind = 'workspace.delete'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(deletes, 0);
        }
    }
}

/// Writes `sync.json` in `seeded`'s data folder: connected to the service
/// `svc-1` as the identity `I4`, removed by the admin when `removed`.
fn connect_as_i4(seeded: &Seeded, removed: bool) {
    let settings = serde_json::json!({
        "connection": {
            "service": {"url": "http://localhost:9", "id": "svc-1"},
            "machine": {"id": "I4", "name": "mac", "slot": 1},
            "machines": [],
            "connected_at": AT,
            "removed_at": if removed { serde_json::json!(AT) } else { serde_json::Value::Null },
        }
    });
    std::fs::write(seeded.dir.path().join("sync.json"), settings.to_string()).unwrap();
}

/// Adds to `seeded`'s outbox a row of the doomed workspace written by the
/// identity `machine`, after any already there.
fn outbox_row_by(seeded: &Seeded, machine: &str) {
    seeded
        .store
        .connection()
        .execute(
            "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
             VALUES ('op-' || ?1 || '-' || (SELECT COUNT(*) FROM sync_outbox), ?1, 1 + (SELECT COUNT(*) FROM sync_outbox), 'gid-ws-doomed', 'entry.add', '{}', ?2)",
            params![machine, AT],
        )
        .unwrap();
}

/// Records that the identity `machine` belongs to the service `service`.
fn identity(seeded: &Seeded, machine: &str, service: &str) {
    seeded
        .store
        .connection()
        .execute(
            "INSERT INTO sync_state (key, value) VALUES ('identity:' || ?1, ?2)",
            params![machine, service],
        )
        .unwrap();
}

mod given_a_workspace_made_on_another_service_then_first_sent_to_this_one_by_an_earlier_identity {
    use super::*;

    /// Made on svc-2 as I2, sent first to svc-1 as I3 after a switch, and
    /// now held by I4 after the admin removed the machine and added it again.
    fn setup() -> Seeded {
        let seeded = Seeded::new();
        connect_as_i4(&seeded, false);
        identity(&seeded, "I2", "svc-2");
        identity(&seeded, "I3", "svc-1");
        outbox_row_by(&seeded, "I2");
        outbox_row_by(&seeded, "I3");
        outbox_row_by(&seeded, "I4");
        seeded
    }

    mod when_it_is_deleted {
        use super::*;

        fn act() -> (Seeded, Error) {
            let mut seeded = setup();
            let error = workspace::delete(&mut seeded.store, "doomed").unwrap_err();
            (seeded, error)
        }

        #[test]
        fn then_it_is_refused_as_on_another_machine() {
            assert_eq!(act().1.code, ErrorCode::WorkspaceOnOtherMachine);
        }

        #[test]
        fn then_its_details_name_the_earlier_identity() {
            assert_eq!(act().1.details.unwrap()["earlier_identity"], "I3");
        }

        #[test]
        fn then_it_is_still_there() {
            let (seeded, _) = act();
            assert!(workspace_exists(seeded.store.connection(), "doomed"));
        }
    }

    #[test]
    fn when_it_is_previewed_then_it_is_refused_as_on_another_machine() {
        let seeded = setup();
        let files = orcnotes_core::sync::settings::Files::in_dir(seeded.dir.path());
        let error =
            deletion::preview_checked(seeded.store.connection(), &files, "doomed").unwrap_err();
        assert_eq!(error.code, ErrorCode::WorkspaceOnOtherMachine);
    }
}

mod given_a_workspace_this_identity_sent_first_to_this_service_after_a_switch {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_it_is_deleted() {
        let mut seeded = Seeded::new();
        connect_as_i4(&seeded, false);
        identity(&seeded, "I2", "svc-2");
        identity(&seeded, "I4", "svc-1");
        outbox_row_by(&seeded, "I2");
        outbox_row_by(&seeded, "I4");
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        assert!(!workspace_exists(seeded.store.connection(), "doomed"));
    }
}

mod given_a_workspace_first_sent_by_an_identity_with_no_record {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_the_identity_counts_as_this_services_and_it_is_refused() {
        let mut seeded = Seeded::new();
        connect_as_i4(&seeded, false);
        outbox_row_by(&seeded, "I3");
        outbox_row_by(&seeded, "I4");
        let error = workspace::delete(&mut seeded.store, "doomed").unwrap_err();
        assert_eq!(error.code, ErrorCode::WorkspaceOnOtherMachine);
    }
}

mod given_a_connection_from_before_identities_were_recorded {
    use super::*;

    #[test]
    fn when_a_workspace_is_deleted_then_the_current_identity_is_recorded_under_its_service() {
        let mut seeded = Seeded::new();
        connect_as_i4(&seeded, false);
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        let service: String = seeded
            .store
            .connection()
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'identity:I4'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(service, "svc-1");
    }
}

mod given_a_machine_the_admin_removed {
    use super::*;

    #[test]
    fn when_a_shared_workspace_is_deleted_then_it_is_refused_as_removed() {
        let mut seeded = Seeded::new();
        connect_as_i4(&seeded, true);
        outbox_row_by(&seeded, "I4");
        let error = workspace::delete(&mut seeded.store, "doomed").unwrap_err();
        assert_eq!(error.code, ErrorCode::SyncMachineRemoved);
    }

    #[test]
    fn when_a_workspace_it_never_shared_is_deleted_then_it_is_deleted() {
        let mut seeded = Seeded::new();
        connect_as_i4(&seeded, true);
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        assert!(!workspace_exists(seeded.store.connection(), "doomed"));
    }
}

mod given_a_workspace_a_live_workspace_was_copied_from {
    use super::*;

    /// `doomed`, shared as I4, which `kept` was copied from on `mac`.
    fn setup() -> Seeded {
        let seeded = Seeded::new();
        connect_as_i4(&seeded, false);
        outbox_row_by(&seeded, "I4");
        let envelope = serde_json::json!({
            "kind": "workspace.create",
            "body": {"source": {"copy_from": {"gid": "gid-ws-doomed", "was": "doomed"}}, "writer": {"name": "mac"}}
        });
        seeded
            .store
            .connection()
            .execute(
                "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
                 VALUES ('op-copy', 'I4', 99, 'gid-ws-kept', 'workspace.create', ?1, ?2)",
                params![envelope.to_string(), AT],
            )
            .unwrap();
        seeded
    }

    #[test]
    fn when_it_is_previewed_then_it_is_refused_as_a_copy_source() {
        let seeded = setup();
        let files = orcnotes_core::sync::settings::Files::in_dir(seeded.dir.path());
        let error =
            deletion::preview_checked(seeded.store.connection(), &files, "doomed").unwrap_err();
        assert_eq!(error.code, ErrorCode::WorkspaceCopySource);
    }

    #[test]
    fn when_it_is_deleted_then_its_details_name_each_copy_and_its_machine() {
        let mut seeded = setup();
        let error = workspace::delete(&mut seeded.store, "doomed").unwrap_err();
        assert_eq!(
            (error.code, error.details),
            (
                ErrorCode::WorkspaceCopySource,
                Some(serde_json::json!({
                    "workspace": "doomed",
                    "copies": [{"workspace": "kept", "machine": "mac"}]
                }))
            )
        );
    }
}

/// `seeded`'s store writing as the connected machine `gid-machine`.
fn connected(mut seeded: Seeded) -> Seeded {
    use orcnotes_core::sync::scope::{Machine, Writer};
    seeded.store.set_writer(Some(Writer {
        this: Machine {
            gid: "gid-machine".to_owned(),
            name: "mac".to_owned(),
            slot: 1,
        },
        known: Vec::new(),
        service: None,
    }));
    seeded
}

/// The global ID of the doomed workspace's session `name`.
fn doomed_session(seeded: &Seeded, name: &str) -> String {
    seeded
        .store
        .connection()
        .query_row(
            "SELECT s.gid FROM sessions s JOIN workspaces w ON w.id = s.workspace_id
              WHERE w.name = 'doomed' AND s.name = ?1",
            [name],
            |row| row.get(0),
        )
        .unwrap()
}

/// An `instructions.add` of a global instruction with `text`, written in
/// the session `session`, raising `holds` pending instructions there.
fn global_add(
    machine_seq: i64,
    workspace: Option<&str>,
    session: &str,
    text: &str,
    holds: usize,
) -> serde_json::Value {
    use orcnotes_core::sync::operation::*;
    let pending = |n: usize| PendingEffect {
        session: Ref {
            gid: session.to_owned(),
            was: "s1".to_owned(),
        },
        instruction: Ref {
            gid: format!("gid-held-{n}"),
            was: format!("i{n}"),
        },
        moment: "start".to_owned(),
        write_count: n as i64,
        due_at: AT.to_owned(),
    };
    let envelope = Envelope {
        v: ENVELOPE_VERSION,
        op: format!("op-big-{machine_seq}"),
        machine: "gid-machine".to_owned(),
        machine_seq,
        workspace: workspace.map(str::to_owned),
        schema: orcnotes_core::schema::SCHEMA_VERSION,
        written_by: "0.5.0".to_owned(),
        written_at: AT.to_owned(),
        base_seq: 0,
        operation: Operation::InstructionAdd(Body {
            v: BODY_VERSION,
            session: Some(Ref {
                gid: session.to_owned(),
                was: "s1".to_owned(),
            }),
            carry_out: Vec::new(),
            args: InstructionAdd {
                text: text.to_owned(),
                layer: "global".to_owned(),
                harness: None,
                machine: None,
                cadence: "start".to_owned(),
            },
            new: New {
                gids: vec![format!("gid-new-{machine_seq}")],
                numbers: vec![machine_seq],
            },
            writer: Writer {
                name: "mac".to_owned(),
                slot: 1,
                known: Vec::new(),
            },
            expect: Expect::Nothing,
            effects: Effects {
                pending: (0..holds).map(pending).collect(),
                ..Default::default()
            },
            scrubbed: None,
        }),
    };
    serde_json::to_value(envelope).unwrap()
}

/// Adds `envelope` to `seeded`'s outbox, unsent, and moves the machine's
/// count past it.
fn queue(seeded: &Seeded, envelope: &serde_json::Value) {
    let conn = seeded.store.connection();
    conn.execute(
        "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
         VALUES (?1, 'gid-machine', ?2, ?3, ?4, ?5, ?6)",
        params![
            envelope["op"].as_str().unwrap(),
            envelope["machine_seq"].as_i64().unwrap(),
            envelope["workspace"].as_str(),
            envelope["kind"].as_str().unwrap(),
            envelope.to_string(),
            AT
        ],
    )
    .unwrap();
    conn.execute(
        "UPDATE sync_state SET value = ?1 WHERE key = 'machine_seq:gid-machine'",
        [envelope["machine_seq"].as_i64().unwrap().to_string()],
    )
    .unwrap();
}

/// Splits `seeded`'s unsent operations over the limit into parts, as a
/// send does, and marks every operation sent.
fn send_in_parts(seeded: &mut Seeded) {
    seeded
        .store
        .write(|tx| orcnotes_core::sync::outbox::split_oversized(tx, "gid-machine").map(|_| ()))
        .unwrap();
    seeded
        .store
        .connection()
        .execute(
            "UPDATE sync_outbox SET sent_at = ?1, seq = id WHERE sent_at IS NULL",
            [AT],
        )
        .unwrap();
}

/// An outbox row: its op, `machine_seq`, kind, workspace, and envelope.
type OutboxRow = (String, i64, String, Option<String>, serde_json::Value);

/// Every outbox row, oldest first, as `(op, machine_seq, kind, workspace, envelope)`.
fn outbox_rows(seeded: &Seeded) -> Vec<OutboxRow> {
    let mut stmt = seeded
        .store
        .connection()
        .prepare("SELECT op, machine_seq, kind, workspace, envelope FROM sync_outbox ORDER BY id")
        .unwrap();
    stmt.query_map([], |row| {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            serde_json::from_str(&row.get::<_, String>(4)?).unwrap(),
        ))
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

/// The `workspace.delete` the delete recorded.
fn recorded_delete(seeded: &Seeded) -> serde_json::Value {
    outbox_rows(seeded)
        .into_iter()
        .find(|row| row.2 == "workspace.delete")
        .unwrap()
        .4
}

mod given_a_global_instruction_sent_in_parts_whose_holds_scrubbing_removes {
    use super::*;

    /// Over 256 KiB in all, sent in parts, nearly all of it holds.
    fn act() -> Seeded {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        queue(&seeded, &global_add(10, None, &session, "Keep it.", 3_000));
        send_in_parts(&mut seeded);
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        seeded
    }

    #[test]
    fn then_its_first_part_is_rewritten_as_the_whole_scrubbed_add() {
        let seeded = act();
        let parts: Vec<_> = outbox_rows(&seeded)
            .into_iter()
            .filter(|row| row.2 == "operation.part")
            .collect();
        assert_eq!(
            (parts.len(), parts[0].4["body"]["parts"].as_u64()),
            (1, Some(1))
        );
    }

    #[test]
    fn then_the_part_left_over_is_erased_and_listed() {
        let seeded = act();
        let erased: Vec<String> = outbox_rows(&seeded)
            .into_iter()
            .filter(|row| row.2 == "operation.erased" && row.3.is_none())
            .map(|row| row.0)
            .collect();
        assert_eq!(
            (
                erased.is_empty(),
                recorded_delete(&seeded)["body"]["erased"].clone()
            ),
            (false, serde_json::json!(erased))
        );
    }
}

/// Marks the doomed workspace shared with the service `svc-1`.
fn shared(seeded: &Seeded) {
    seeded
        .store
        .connection()
        .execute(
            "INSERT INTO sync_state (key, value) VALUES ('shared:svc-1:gid-ws-doomed', ?1)",
            [AT],
        )
        .unwrap();
}

/// Whether each envelope the recorded delete carries has the
/// `machine_seq` its outbox row has, as `(op, carried, row)` for each that
/// doesn't.
fn misplaced_carried(seeded: &Seeded) -> Vec<(String, Option<i64>, i64)> {
    let rows = outbox_rows(seeded);
    let delete = recorded_delete(seeded);
    delete["body"]["scrubbed_operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|carried| {
            let op = carried["op"].as_str().unwrap();
            let row = rows.iter().find(|row| row.0 == op).unwrap();
            (carried["machine_seq"].as_i64() != Some(row.1))
                .then(|| (op.to_owned(), carried["machine_seq"].as_i64(), row.1))
        })
        .collect()
}

/// The text that makes a global instruction's envelope `size` bytes long.
fn text_for_size(session: &str, size: usize) -> String {
    let base = global_add(10, None, session, "", 0).to_string().len();
    "a".repeat(size - base)
}

mod given_a_paused_machine_with_a_large_unsent_global_instruction_and_a_later_one {
    use super::*;

    /// About 300 KiB, then a small one, both in the session and unsent;
    /// after the delete, a send splits what's over the limit.
    fn act() -> Seeded {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        let text = "Keep it. ".repeat(300 * 1024 / 9);
        queue(&seeded, &global_add(10, None, &session, &text, 0));
        queue(&seeded, &global_add(11, None, &session, "Small.", 0));
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        send_in_parts(&mut seeded);
        seeded
    }

    #[test]
    fn when_it_is_deleted_then_the_large_one_is_split_in_the_delete() {
        let seeded = act();
        let kinds: Vec<String> = outbox_rows(&seeded)
            .into_iter()
            .filter(|row| row.3.is_none() && row.1 >= 10 && row.0 != "op-big-11")
            .filter(|row| row.2 != "workspace.delete")
            .map(|row| row.2)
            .collect();
        assert!(
            kinds.len() >= 2 && kinds.iter().all(|kind| kind == "operation.part"),
            "{kinds:?}"
        );
    }

    #[test]
    fn when_a_send_follows_then_each_carried_envelope_keeps_its_rows_sequence_number() {
        assert_eq!(misplaced_carried(&act()), Vec::new());
    }
}

mod given_an_unsent_global_instruction_the_marker_takes_over_the_limit {
    use super::*;

    /// Ten bytes under the limit, then a small one, both in the session and
    /// unsent: scrubbing adds the marker, so the delete splits the first.
    fn act() -> Seeded {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        let text = text_for_size(&session, orcnotes_core::sync::outbox::SPLIT_OVER - 10);
        queue(&seeded, &global_add(10, None, &session, &text, 0));
        queue(&seeded, &global_add(11, None, &session, "Small.", 0));
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        send_in_parts(&mut seeded);
        seeded
    }

    #[test]
    fn then_it_was_under_the_limit_before_the_marker() {
        let seeded = connected(Seeded::new());
        let session = doomed_session(&seeded, "s1");
        let text = text_for_size(&session, orcnotes_core::sync::outbox::SPLIT_OVER - 10);
        let size = global_add(10, None, &session, &text, 0).to_string().len();
        assert!(size <= orcnotes_core::sync::outbox::SPLIT_OVER);
    }

    #[test]
    fn when_a_send_follows_then_each_carried_envelope_keeps_its_rows_sequence_number() {
        assert_eq!(misplaced_carried(&act()), Vec::new());
    }
}

mod given_a_global_instruction_in_two_nearly_full_parts {
    use super::*;

    /// Sent in two parts, its text about as long as two parts hold, so the
    /// scrubbed form's marker would need a third at the usual slice size.
    fn act() -> Seeded {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        let escaped = |envelope: &serde_json::Value| {
            serde_json::to_string(&envelope.to_string()).unwrap().len() - 2
        };
        let base = escaped(&global_add(10, None, &session, "", 0));
        let target = 2 * (orcnotes_core::sync::outbox::PART_TEXT - 2) - 20;
        queue(
            &seeded,
            &global_add(10, None, &session, &"a".repeat(target - base), 0),
        );
        send_in_parts(&mut seeded);
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        seeded
    }

    #[test]
    fn then_it_was_sent_in_two_parts() {
        let seeded = act();
        let parts = outbox_rows(&seeded)
            .into_iter()
            .filter(|row| row.2 == "operation.part" && row.3.is_none())
            .count();
        assert_eq!(parts, 2);
    }

    #[test]
    fn when_it_is_deleted_then_every_part_and_delete_stays_within_the_limit() {
        let seeded = act();
        let over: Vec<(String, usize)> = outbox_rows(&seeded)
            .into_iter()
            .map(|row| (row.2, row.4.to_string().len()))
            .filter(|(_, size)| *size > orcnotes_core::sync::outbox::SPLIT_OVER)
            .collect();
        assert_eq!(over, Vec::new());
    }
}

mod given_an_unsent_machine_snapshot_the_marker_takes_over_the_limit {
    use super::*;

    /// A snapshot ten bytes under the limit whose instruction events name a
    /// session only the workspace has, then a small global instruction in
    /// the session, both unsent.
    fn act() -> Seeded {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        seeded
            .store
            .connection()
            .execute(
                "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid, machine_id)
                 SELECT id, 'z', 'codex', ?1, ?1, 'gid-z', 1 FROM workspaces WHERE name = 'doomed'",
                [AT],
            )
            .unwrap();
        let snapshot = |filler: &str| {
            serde_json::json!({
                "v": 1, "op": "op-snapshot", "machine": "gid-machine", "machine_seq": 10,
                "workspace": null, "schema": orcnotes_core::schema::SCHEMA_VERSION,
                "written_by": "0.5.0", "written_at": AT, "base_seq": 0,
                "kind": "machine.snapshot",
                "body": {
                    "v": 1, "session": null, "carry_out": [],
                    "tables": [{"table": "instruction_events", "columns": ["id", "details", "note"],
                                "rows": [[1, "{\"sessions\":[\"z\"]}", filler]]}],
                    "new": {"gids": [], "numbers": []},
                    "writer": {"name": "mac", "slot": 1, "known": []},
                    "expect": {"check": "nothing"},
                    "effects": {"pending": [], "checkpoints": [], "friction_pending": []}
                }
            })
        };
        let base = snapshot("").to_string().len();
        let size = orcnotes_core::sync::outbox::SPLIT_OVER - 10;
        queue(&seeded, &snapshot(&"a".repeat(size - base)));
        let session = doomed_session(&seeded, "s1");
        queue(&seeded, &global_add(11, None, &session, "Small.", 0));
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        send_in_parts(&mut seeded);
        seeded
    }

    #[test]
    fn when_a_send_follows_then_each_carried_envelope_keeps_its_rows_sequence_number() {
        assert_eq!(misplaced_carried(&act()), Vec::new());
    }
}

/// A global instruction in the session, kept whole, `under` bytes under
/// the service's limit, sent or not; then the workspace is deleted. The
/// delete's result, and every row still to send over the limit for its
/// kind: a `workspace.delete` holding one scrubbed envelope alone, and a row
/// kept scrubbed, may be up to `LONE_DELETE_OVER`, and every other row up to
/// `SPLIT_OVER`. A sent
/// row kept scrubbed isn't sent again: the delete carries it.
fn near_the_limit(under: usize, sent: bool) -> (bool, Vec<(String, usize)>) {
    use orcnotes_core::sync::delete::LONE_DELETE_OVER;
    use orcnotes_core::sync::outbox::SPLIT_OVER;
    let mut seeded = connected(Seeded::new());
    shared(&seeded);
    let session = doomed_session(&seeded, "s1");
    let text = text_for_size(&session, SPLIT_OVER - under);
    queue(&seeded, &global_add(10, None, &session, &text, 0));
    if sent {
        send_in_parts(&mut seeded);
    }
    let deleted = workspace::delete(&mut seeded.store, "doomed").is_ok();
    let unsent: Vec<String> = seeded
        .store
        .connection()
        .prepare("SELECT op FROM sync_outbox WHERE sent_at IS NULL")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let over = outbox_rows(&seeded)
        .into_iter()
        .filter(|row| unsent.contains(&row.0))
        .filter_map(|row| {
            let size = row.4.to_string().len();
            let body = &row.4["body"];
            let lone = row.2 == "workspace.delete"
                && body["scrubbed_operations"].as_array().map(Vec::len) == Some(1)
                && body["erased"].as_array().is_some_and(Vec::is_empty)
                && body["parted"].as_array().is_some_and(Vec::is_empty);
            // A row kept scrubbed goes whole within the lone allowance too.
            let marked = body["scrubbed"].is_object();
            let limit = if lone || marked {
                LONE_DELETE_OVER
            } else {
                SPLIT_OVER
            };
            (size > limit).then_some((row.2, size))
        })
        .collect();
    (deleted, over)
}

mod given_a_global_instruction_kept_whole_near_the_limit {
    use super::*;

    #[test]
    fn when_it_is_10_bytes_under_and_unsent_then_the_delete_is_recorded_within_the_limits() {
        assert_eq!(near_the_limit(10, false), (true, Vec::new()));
    }

    #[test]
    fn when_it_is_10_bytes_under_and_sent_then_the_delete_is_recorded_within_the_limits() {
        assert_eq!(near_the_limit(10, true), (true, Vec::new()));
    }

    #[test]
    fn when_it_is_100_bytes_under_and_unsent_then_the_delete_is_recorded_within_the_limits() {
        assert_eq!(near_the_limit(100, false), (true, Vec::new()));
    }

    #[test]
    fn when_it_is_100_bytes_under_and_sent_then_the_delete_is_recorded_within_the_limits() {
        assert_eq!(near_the_limit(100, true), (true, Vec::new()));
    }

    #[test]
    fn when_it_is_300_bytes_under_and_unsent_then_the_delete_is_recorded_within_the_limits() {
        assert_eq!(near_the_limit(300, false), (true, Vec::new()));
    }

    #[test]
    fn when_it_is_300_bytes_under_and_sent_then_the_delete_is_recorded_within_the_limits() {
        assert_eq!(near_the_limit(300, true), (true, Vec::new()));
    }

    #[test]
    fn when_it_is_600_bytes_under_and_unsent_then_the_delete_is_recorded_within_the_limits() {
        assert_eq!(near_the_limit(600, false), (true, Vec::new()));
    }

    #[test]
    fn when_it_is_600_bytes_under_and_sent_then_the_delete_is_recorded_within_the_limits() {
        assert_eq!(near_the_limit(600, true), (true, Vec::new()));
    }
}

mod given_an_unsent_global_instruction_too_large_to_share_a_delete {
    use super::*;

    /// Over `DELETE_SHARE` but under the limit, unsent, in the session: a
    /// service may hold it after a send that timed out, so it keeps its
    /// `machine_seq` whole and is carried, to be replaced by op ID.
    #[test]
    fn when_it_is_deleted_then_it_stays_whole_and_is_carried_alone() {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        let text = text_for_size(&session, orcnotes_core::sync::outbox::SPLIT_OVER - 300);
        queue(&seeded, &global_add(10, None, &session, &text, 0));
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        let kind = outbox_rows(&seeded)
            .into_iter()
            .find(|row| row.0 == "op-big-10")
            .map(|row| row.2);
        let shares: Vec<usize> = outbox_rows(&seeded)
            .into_iter()
            .filter(|row| row.2 == "workspace.delete")
            .map(|row| {
                row.4["body"]["scrubbed_operations"]
                    .as_array()
                    .unwrap()
                    .len()
            })
            .collect();
        assert_eq!(
            (kind.as_deref(), shares.contains(&1)),
            (Some("instructions.add"), true)
        );
    }
}

// Review of #184, L2: `instructions.add` is at body version 2 already.
mod given_an_unsent_global_instruction_in_the_doomed_workspaces_session {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_it_is_kept_scrubbed_at_body_version_3() {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        queue(&seeded, &global_add(10, None, &session, "Keep it.", 0));
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        let version = outbox_rows(&seeded)
            .into_iter()
            .find(|row| row.0 == "op-big-10")
            .map(|row| row.4["body"]["v"].clone());
        assert_eq!(version, Some(serde_json::json!(3)));
    }
}

mod given_a_sent_global_instruction_near_the_limit_carried_by_a_delete {
    use super::*;

    /// Ten bytes under the limit, sent, kept scrubbed by the delete, then a
    /// restored service asks for everything again and a send splits.
    fn act() -> (Seeded, Vec<OutboxRow>) {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        let text = text_for_size(&session, orcnotes_core::sync::outbox::SPLIT_OVER - 10);
        queue(&seeded, &global_add(10, None, &session, &text, 0));
        send_in_parts(&mut seeded);
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        let before = outbox_rows(&seeded);
        seeded
            .store
            .write(|tx| orcnotes_core::sync::outbox::resend_from(tx, "gid-machine", 1).map(|_| ()))
            .unwrap();
        seeded
            .store
            .write(|tx| orcnotes_core::sync::outbox::split_oversized(tx, "gid-machine").map(|_| ()))
            .unwrap();
        (seeded, before)
    }

    #[test]
    fn then_its_scrubbed_form_is_over_the_limit() {
        let (_, before) = act();
        let row = before.iter().find(|row| row.0 == "op-big-10").unwrap();
        assert!(row.4.to_string().len() > orcnotes_core::sync::outbox::SPLIT_OVER);
    }

    #[test]
    fn when_a_restored_service_asks_again_then_it_goes_again_whole_under_its_own_op_id() {
        let (seeded, before) = act();
        let row = |rows: &[OutboxRow]| {
            rows.iter()
                .find(|row| row.0 == "op-big-10")
                .map(|row| (row.1, row.2.clone()))
        };
        assert_eq!(row(&outbox_rows(&seeded)), row(&before));
    }
}

mod given_an_unsent_global_instruction_the_marker_takes_past_the_limit {
    use super::*;

    /// Ten bytes under the limit, unsent: a service may have stored it after
    /// a send that timed out, so the delete never renumbers it.
    fn act() -> Seeded {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        let text = text_for_size(&session, orcnotes_core::sync::outbox::SPLIT_OVER - 10);
        queue(&seeded, &global_add(10, None, &session, &text, 0));
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        seeded
    }

    #[test]
    fn when_it_is_deleted_then_it_stays_whole_at_its_op_id_and_machine_seq() {
        let row = outbox_rows(&act())
            .into_iter()
            .find(|row| row.0 == "op-big-10")
            .map(|row| {
                (
                    row.1,
                    row.2,
                    row.4.to_string().len() > orcnotes_core::sync::outbox::SPLIT_OVER,
                )
            });
        assert_eq!(row, Some((10, "instructions.add".to_owned(), true)));
    }

    #[test]
    fn when_a_send_splits_what_is_over_the_limit_then_it_is_left_whole() {
        let mut seeded = act();
        seeded
            .store
            .write(|tx| orcnotes_core::sync::outbox::split_oversized(tx, "gid-machine").map(|_| ()))
            .unwrap();
        let row = outbox_rows(&seeded)
            .into_iter()
            .find(|row| row.0 == "op-big-10")
            .map(|row| (row.1, row.2));
        assert_eq!(row, Some((10, "instructions.add".to_owned())));
    }

    #[test]
    fn when_it_is_deleted_then_a_delete_of_its_own_carries_it() {
        let shares: Vec<Vec<String>> = outbox_rows(&act())
            .into_iter()
            .filter(|row| row.2 == "workspace.delete")
            .map(|row| {
                row.4["body"]["scrubbed_operations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|carried| carried["op"].as_str().unwrap().to_owned())
                    .collect()
            })
            .collect();
        assert!(shares.contains(&vec!["op-big-10".to_owned()]), "{shares:?}");
    }
}

mod given_parts_left_without_the_rest_naming_a_session {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_they_are_erased_and_listed() {
        let mut seeded = connected(Seeded::new());
        shared(&seeded);
        let session = doomed_session(&seeded, "s1");
        let text = "Keep it. ".repeat(300 * 1024 / 9);
        queue(&seeded, &global_add(10, None, &session, &text, 0));
        send_in_parts(&mut seeded);
        // A fresh connect dropped the unsent last part.
        seeded
            .store
            .connection()
            .execute(
                "DELETE FROM sync_outbox WHERE id = (SELECT MAX(id) FROM sync_outbox WHERE kind = 'operation.part')",
                [],
            )
            .unwrap();
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        let left: Vec<String> = outbox_rows(&seeded)
            .into_iter()
            .filter(|row| row.3.is_none() && row.1 >= 10 && row.2 != "workspace.delete")
            .map(|row| row.2)
            .collect();
        assert_eq!(
            (
                left,
                recorded_delete(&seeded)["body"]["erased"]
                    .as_array()
                    .unwrap()
                    .len()
            ),
            (vec!["operation.erased".to_owned()], 1)
        );
    }
}

/// `seeded`, shared and connected, with its global instruction events'
/// `details` and a queued `machine.snapshot` naming the sessions `names`.
fn naming_sessions(names: &[&str]) -> Seeded {
    let seeded = connected(Seeded::new());
    shared(&seeded);
    let details = serde_json::json!({ "sessions": names }).to_string();
    seeded
        .store
        .connection()
        .execute(
            "UPDATE instruction_events SET details = ?1
              WHERE instruction_id IN (SELECT id FROM instructions WHERE workspace_id IS NULL)",
            [&details],
        )
        .unwrap();
    let snapshot = serde_json::json!({
        "v": 1, "op": "op-snapshot", "machine": "gid-machine", "machine_seq": 10,
        "workspace": null, "schema": orcnotes_core::schema::SCHEMA_VERSION,
        "written_by": "0.5.0", "written_at": AT, "base_seq": 0,
        "kind": "machine.snapshot",
        "body": {
            "v": 1, "session": null, "carry_out": [],
            "tables": [{"table": "instruction_events", "columns": ["id", "details"],
                        "rows": [[1, details]]}],
            "new": {"gids": [], "numbers": []},
            "writer": {"name": "mac", "slot": 1, "known": []},
            "expect": {"check": "nothing"},
            "effects": {"pending": [], "checkpoints": [], "friction_pending": []}
        }
    });
    queue(&seeded, &snapshot);
    seeded
}

/// The `details` of the global instruction events.
fn global_details(seeded: &Seeded) -> Vec<String> {
    seeded
        .store
        .connection()
        .prepare(
            "SELECT details FROM instruction_events
              WHERE instruction_id IN (SELECT id FROM instructions WHERE workspace_id IS NULL)",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The queued `machine.snapshot`.
fn queued_snapshot(seeded: &Seeded) -> serde_json::Value {
    outbox_rows(seeded)
        .into_iter()
        .find(|row| row.0 == "op-snapshot")
        .unwrap()
        .4
}

mod given_instruction_events_naming_a_session_only_the_workspace_has {
    use super::*;

    fn act() -> Seeded {
        let mut seeded = naming_sessions(&["only-doomed", "elsewhere"]);
        seeded
            .store
            .connection()
            .execute(
                "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid, machine_id)
                 SELECT id, 'only-doomed', 'codex', ?1, ?1, 'gid-only-doomed', 1 FROM workspaces WHERE name = 'doomed'",
                [AT],
            )
            .unwrap();
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        seeded
    }

    #[test]
    fn when_it_is_deleted_then_the_events_no_longer_name_it() {
        let seeded = act();
        let details = global_details(&seeded);
        assert!(
            details
                .iter()
                .all(|details| details == "{\"sessions\":[\"elsewhere\"]}"),
            "{details:?}"
        );
    }

    #[test]
    fn when_it_is_deleted_then_the_machine_snapshot_no_longer_names_it() {
        let snapshot = queued_snapshot(&act());
        assert_eq!(
            (
                snapshot["body"]["tables"][0]["rows"][0][1].as_str(),
                snapshot["body"]["scrubbed"]["workspace"].as_str()
            ),
            (
                Some("{\"sessions\":[\"elsewhere\"]}"),
                Some("gid-ws-doomed")
            )
        );
    }
}

mod given_instruction_events_naming_a_session_name_two_workspaces_share {
    use super::*;

    /// Both seeded workspaces have a session `s1`.
    fn act() -> Seeded {
        let mut seeded = naming_sessions(&["s1", "elsewhere"]);
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        seeded
    }

    #[test]
    fn when_one_is_deleted_then_the_events_still_name_it() {
        let seeded = act();
        let details = global_details(&seeded);
        assert!(
            details
                .iter()
                .all(|details| details == "{\"sessions\":[\"s1\",\"elsewhere\"]}"),
            "{details:?}"
        );
    }

    #[test]
    fn when_one_is_deleted_then_the_machine_snapshot_is_left_as_it_was() {
        let snapshot = queued_snapshot(&act());
        assert_eq!(
            (
                snapshot["body"]["tables"][0]["rows"][0][1].as_str(),
                snapshot["body"].get("scrubbed").is_none()
            ),
            (Some("{\"sessions\":[\"s1\",\"elsewhere\"]}"), true)
        );
    }
}

mod given_a_shared_workspace_on_a_machine_that_left_its_service {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_it_reports_the_service_keeps_it() {
        let mut seeded = Seeded::new();
        shared(&seeded);
        let deleted = workspace::delete(&mut seeded.store, "doomed").unwrap();
        assert!(deleted.left_service);
    }
}

mod given_no_workspace_of_that_name {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_it_is_refused_as_not_found() {
        let mut seeded = Seeded::new();
        let error = workspace::delete(&mut seeded.store, "nowhere").unwrap_err();
        assert_eq!(error.code, ErrorCode::WorkspaceNotFound);
    }
}

mod given_a_deleted_workspace {
    use super::*;

    fn setup() -> Seeded {
        let mut seeded = Seeded::new();
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        seeded
    }

    mod when_its_repository_is_located {
        use super::*;

        fn act() -> Error {
            let mut seeded = setup();
            locate(&mut seeded, Locator::Repository("/repos/doomed".into()))
        }

        #[test]
        fn then_it_is_refused_as_deleted() {
            assert_eq!(act().code, ErrorCode::WorkspaceDeleted);
        }

        #[test]
        fn then_the_message_tells_the_agent_to_ask_the_user_before_init() {
            let message = act().message;
            assert!(
                message.contains("The user deleted the workspace 'doomed' for /repos/doomed on ")
            );
            assert!(message.contains(
                "ask the user whether to start a new one, then run `orcnotes init` if they agree"
            ));
        }

        #[test]
        fn then_its_details_name_the_workspace_and_its_repository() {
            let details = act().details.unwrap();
            assert_eq!(details["workspace"], "doomed");
            assert_eq!(details["repo_root"], "/repos/doomed");
            assert!(details["deleted_at"].is_string());
            assert!(details.get("deleted_on").is_some());
        }
    }

    #[test]
    fn when_its_name_is_located_then_it_is_refused_as_deleted() {
        let mut seeded = setup();
        let error = locate(&mut seeded, Locator::Named("doomed".into()));
        assert_eq!(error.code, ErrorCode::WorkspaceDeleted);
    }

    #[test]
    fn when_its_former_name_is_located_then_no_workspace_is_found() {
        let mut seeded = setup();
        let error = locate(&mut seeded, Locator::Named("doomed-before".into()));
        assert_eq!(error.code, ErrorCode::WorkspaceNotFound);
    }

    #[test]
    fn when_a_new_workspace_takes_its_former_name_then_it_is_made() {
        let mut seeded = setup();
        let made = seeded.store.write(|tx| {
            workspace::init(
                tx,
                &Locator::Repository("/repos/fresh".into()),
                Some("doomed-before"),
                &InitSource::Empty,
            )
        });
        assert_eq!(made.unwrap().name, "doomed-before");
    }

    #[test]
    fn when_the_other_workspaces_former_name_is_located_then_it_points_to_the_other() {
        let mut seeded = setup();
        let error = locate(&mut seeded, Locator::Named("kept-before".into()));
        assert_eq!(error.code, ErrorCode::WorkspaceRenamed);
    }

    #[test]
    fn when_the_other_workspaces_former_name_is_located_then_it_names_the_other_as_now() {
        let mut seeded = setup();
        let error = locate(&mut seeded, Locator::Named("kept-before".into()));
        assert_eq!(error.details.unwrap()["now"], "kept");
    }

    #[test]
    fn when_a_new_workspace_is_made_for_its_repository_then_the_repository_finds_it() {
        let mut seeded = setup();
        let locator = Locator::Repository("/repos/doomed".into());
        seeded
            .store
            .write(|tx| workspace::init(tx, &locator, Some("fresh"), &InitSource::Empty))
            .unwrap();
        let found = seeded
            .store
            .read(|tx| workspace::find(tx, &locator))
            .unwrap();
        assert_eq!(found.name, "fresh");
    }

    #[test]
    fn when_another_repository_is_located_then_it_is_refused_as_not_initialised() {
        let mut seeded = setup();
        let error = locate(&mut seeded, Locator::Repository("/repos/elsewhere".into()));
        assert_eq!(error.code, ErrorCode::WorkspaceNotInitialised);
    }

    #[test]
    fn when_its_record_is_gone_then_its_repository_is_refused_as_not_initialised() {
        let mut seeded = setup();
        std::fs::remove_file(seeded.dir.path().join(deletion::RECORD_FILE)).unwrap();
        let error = locate(&mut seeded, Locator::Repository("/repos/doomed".into()));
        assert_eq!(error.code, ErrorCode::WorkspaceNotInitialised);
    }

    #[test]
    fn when_its_record_is_gone_then_its_name_is_refused_as_not_found() {
        let mut seeded = setup();
        std::fs::remove_file(seeded.dir.path().join(deletion::RECORD_FILE)).unwrap();
        let error = locate(&mut seeded, Locator::Named("doomed".into()));
        assert_eq!(error.code, ErrorCode::WorkspaceNotFound);
    }
}

mod given_a_record_that_cannot_be_written {
    use super::*;

    fn setup() -> Seeded {
        let seeded = Seeded::new();
        // A folder where the record's file would go, so writing it fails.
        std::fs::create_dir(seeded.dir.path().join(deletion::RECORD_FILE)).unwrap();
        seeded
    }

    mod when_a_workspace_is_deleted {
        use super::*;

        fn act() -> (Seeded, Deleted) {
            let mut seeded = setup();
            let deleted = workspace::delete(&mut seeded.store, "doomed").unwrap();
            (seeded, deleted)
        }

        #[test]
        fn then_the_delete_still_stands() {
            let (seeded, _) = act();
            assert!(!workspace_exists(seeded.store.connection(), "doomed"));
        }

        #[test]
        fn then_it_reports_the_record_unwritten() {
            assert!(!act().1.record_written);
        }
    }
}

mod given_a_malformed_record {
    use super::*;

    fn setup() -> TempDir {
        let seeded = Seeded::new();
        std::fs::write(seeded.dir.path().join(deletion::RECORD_FILE), "not json").unwrap();
        seeded.dir
    }

    #[test]
    fn when_the_store_opens_then_it_opens() {
        let dir = setup();
        assert!(Store::open(dir.path()).is_ok());
    }

    #[test]
    fn when_a_workspace_is_made_then_it_is_made() {
        let dir = setup();
        let mut store = Store::open(dir.path()).unwrap();
        let locator = Locator::Repository("/repos/fresh".into());
        store
            .write(|tx| workspace::init(tx, &locator, Some("fresh"), &InitSource::Empty))
            .unwrap();
        assert!(workspace_exists(store.connection(), "fresh"));
    }

    #[test]
    fn when_a_repository_without_a_workspace_is_located_then_it_is_refused_as_not_initialised() {
        let dir = setup();
        let mut store = Store::open(dir.path()).unwrap();
        let error = store
            .read(|tx| workspace::find(tx, &Locator::Repository("/repos/elsewhere".into())))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::WorkspaceNotInitialised);
    }

    mod when_a_workspace_is_deleted {
        use super::*;

        fn act() -> (TempDir, Deleted) {
            let dir = setup();
            let mut store = Store::open(dir.path()).unwrap();
            let deleted = workspace::delete(&mut store, "doomed").unwrap();
            (dir, deleted)
        }

        #[test]
        fn then_it_reports_the_record_unwritten() {
            assert!(!act().1.record_written);
        }

        #[test]
        fn then_it_reports_the_record_unreadable_at_its_path() {
            let (dir, deleted) = act();
            let path = dir.path().join(deletion::RECORD_FILE).display().to_string();
            assert!(matches!(
                deleted.record_failure,
                Some(RecordFailure::Unreadable { path: ref at, .. }) if *at == path
            ));
        }

        #[test]
        fn then_the_record_is_left_as_it_was() {
            let (dir, _) = act();
            let text = std::fs::read_to_string(dir.path().join(deletion::RECORD_FILE)).unwrap();
            assert_eq!(text, "not json");
        }
    }
}

#[cfg(unix)]
mod given_a_data_folder_that_cannot_be_written {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn when_a_workspace_is_deleted_then_it_reports_the_record_unwritable_at_its_path() {
        let mut seeded = Seeded::new();
        let dir = seeded.dir.path().to_owned();
        std::fs::write(dir.join(deletion::RECORD_FILE), "[]\n").unwrap();
        std::fs::write(dir.join(deletion::RECORD_LOCK), "").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let deleted = workspace::delete(&mut seeded.store, "doomed");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.join(deletion::RECORD_FILE).display().to_string();
        assert!(matches!(
            deleted.unwrap().record_failure,
            Some(RecordFailure::Unwritable { path: ref at, .. }) if *at == path
        ));
    }
}

mod given_the_record_locked_by_another_holder {
    use super::*;

    #[test]
    fn when_a_workspace_is_deleted_then_its_entry_waits_for_the_lock() {
        let seeded = Seeded::new();
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(seeded.dir.path().join(deletion::RECORD_LOCK))
            .unwrap();
        #[cfg(unix)]
        let held = nix::fcntl::Flock::lock(lock, nix::fcntl::FlockArg::LockExclusive).unwrap();
        #[cfg(not(unix))]
        let held = {
            lock.lock().unwrap();
            lock
        };
        let Seeded { dir, mut store, .. } = seeded;
        let watcher = Connection::open(dir.path().join("orcnotes.db")).unwrap();
        let deleting = std::thread::spawn(move || workspace::delete(&mut store, "doomed").unwrap());
        // Once the delete has committed, give it time to reach the record.
        let started = std::time::Instant::now();
        while workspace_exists(&watcher, "doomed") {
            assert!(
                started.elapsed().as_secs() < 30,
                "the delete never committed"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        drop(watcher);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let while_held = deletion::record(dir.path()).unwrap();
        drop(held);
        deleting.join().unwrap();
        let after = deletion::record(dir.path()).unwrap();
        assert_eq!(
            (
                while_held.len(),
                after.iter().filter(|d| d.workspace == "doomed").count()
            ),
            (0, 1)
        );
    }
}

mod given_a_received_workspace_with_no_sessions {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_its_details_name_no_machine() {
        let mut seeded = Seeded::new();
        let locator = Locator::Named("bare".into());
        seeded
            .store
            .write(|tx| workspace::init(tx, &locator, Some("bare"), &InitSource::Empty))
            .unwrap();
        seeded
            .store
            .connection()
            .execute(
                "UPDATE workspaces SET received_at = ?1 WHERE name = 'bare'",
                [AT],
            )
            .unwrap();
        let error = workspace::delete(&mut seeded.store, "bare").unwrap_err();
        assert_eq!(
            error.details,
            Some(serde_json::json!({"workspace": "bare", "machine": null}))
        );
    }
}

#[cfg(feature = "sharing")]
mod given_a_deleted_checkout_whose_remote_a_synced_workspace_shares {
    use super::*;

    #[test]
    fn when_the_checkout_is_located_then_it_is_refused_as_not_linked() {
        let mut seeded = Seeded::new();
        let repos = tempfile::tempdir().unwrap();
        let mut roots = Vec::new();
        for name in ["checkout", "elsewhere"] {
            let root = repos.path().join(name);
            support::git::init_repository(&root);
            support::git::git(
                &root,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://example.invalid/shared.git",
                ],
            );
            roots.push(root.canonicalize().unwrap());
        }
        for (root, name) in roots.iter().zip(["checkout", "synced"]) {
            let locator = Locator::Repository(root.clone());
            seeded
                .store
                .write(|tx| workspace::init(tx, &locator, Some(name), &InitSource::Empty))
                .unwrap();
        }
        seeded
            .store
            .connection()
            .execute(
                "UPDATE workspaces SET repo_root = NULL, received_at = ?1 WHERE name = 'synced'",
                [AT],
            )
            .unwrap();
        workspace::delete(&mut seeded.store, "checkout").unwrap();
        let error = locate(&mut seeded, Locator::Repository(roots[0].clone()));
        assert_eq!(error.code, ErrorCode::WorkspaceNotLinked);
    }
}

mod given_a_reader_holding_the_write_ahead_log {
    use super::*;

    fn setup() -> (Seeded, Connection) {
        let seeded = Seeded::new();
        let reader = Connection::open(seeded.dir.path().join("orcnotes.db")).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM machines;")
            .unwrap();
        (seeded, reader)
    }

    mod when_a_workspace_is_deleted {
        use super::*;

        fn act() -> (Seeded, Connection, Deleted) {
            let (mut seeded, reader) = setup();
            let deleted = workspace::delete(&mut seeded.store, "doomed").unwrap();
            (seeded, reader, deleted)
        }

        #[test]
        fn then_it_reports_the_checkpoint_owed() {
            assert!(!act().2.checkpointed);
        }

        #[test]
        fn then_it_reports_no_checkpoint_failure() {
            assert_eq!(act().2.checkpoint_failure, None);
        }

        #[test]
        fn then_the_record_marks_its_checkpoint_owed() {
            let (seeded, _reader, _) = act();
            let record = deletion::record(seeded.dir.path()).unwrap();
            assert!(
                record
                    .iter()
                    .any(|d| d.workspace == "doomed" && !d.checkpointed)
            );
        }
    }

    #[test]
    fn when_the_reader_ends_and_the_store_opens_again_then_the_record_marks_its_checkpoint_done() {
        let (mut seeded, reader) = setup();
        workspace::delete(&mut seeded.store, "doomed").unwrap();
        drop(reader);
        let dir = seeded.dir.path().to_owned();
        drop(seeded.store);
        let _store = Store::open(&dir).unwrap();
        let record = deletion::record(&dir).unwrap();
        assert!(
            record
                .iter()
                .any(|d| d.workspace == "doomed" && d.checkpointed)
        );
    }
}

mod given_the_reference_workspace {
    use super::*;

    /// NFR-005: `task bench`'s reference workspace, 1,000 entries, 10,000
    /// versions, and 20 sessions, deletes in under 2 seconds, `secure_delete`
    /// and the checkpoint included. A timing, so it runs by hand:
    /// `cargo test -p orcnotes-core --test workspace_delete -- --ignored`.
    #[test]
    #[ignore = "timing: run by hand and record the result"]
    fn when_it_is_deleted_then_it_takes_under_two_seconds() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        store.write(seed_reference).unwrap();
        let started = std::time::Instant::now();
        workspace::delete(&mut store, "bench").unwrap();
        let took = started.elapsed();
        eprintln!("deleted the reference workspace in {took:?}");
        assert!(took < std::time::Duration::from_secs(2), "took {took:?}");
    }
}

// --- Utilities ---

/// The kind of a group of a table's rows (FR-006).
#[derive(Debug, Clone, Copy)]
enum Kind {
    /// Rows the workspace owns, which a delete removes.
    Owned,
    /// Global rows. Those that name one of the workspace's sessions in this
    /// column have it set to NULL by a delete; the rest is unchanged.
    Global(&'static str),
    /// The machine's own rows, which a delete leaves alone.
    MachineLocal,
    /// Operations that name no workspace: the machine's global history.
    MachineLevel,
    /// Sync bookkeeping keyed by the workspace's global ID, which a delete
    /// removes: its `shared:` keys (FR-010).
    SyncBookkeeping,
    /// The workspace's outbox rows, which a delete keeps as erased
    /// operations, with their IDs and sequence numbers (FR-010).
    Erased,
}

/// One group of a table's rows: `rows` selects the group's rows, for the
/// workspace with id ?1 and global ID ?2 where the group belongs to one
/// workspace (owned rows and sync bookkeeping). Every row of every table is
/// in exactly one group (FR-006).
struct Group {
    table: &'static str,
    kind: Kind,
    rows: &'static str,
}

macro_rules! sessions {
    () => {
        "(SELECT id FROM sessions WHERE workspace_id = ?1)"
    };
}
macro_rules! entries {
    () => {
        "(SELECT id FROM entries WHERE workspace_id = ?1)"
    };
}

/// Every table, or every group of a mixed table's rows (FR-006). A table
/// added later fails `then_every_table_is_in_the_map` until it is placed.
const MAP: &[Group] = &[
    Group {
        table: "workspaces",
        kind: Kind::Owned,
        rows: "id = ?1",
    },
    Group {
        table: "sessions",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "session_events",
        kind: Kind::Owned,
        rows: concat!("session_id IN ", sessions!()),
    },
    Group {
        table: "session_check_prints",
        kind: Kind::Owned,
        rows: concat!("session_id IN ", sessions!()),
    },
    Group {
        table: "workflows",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "statuses",
        kind: Kind::Owned,
        rows: "workflow_id IN (SELECT id FROM workflows WHERE workspace_id = ?1)",
    },
    Group {
        table: "transitions",
        kind: Kind::Owned,
        rows: "workflow_id IN (SELECT id FROM workflows WHERE workspace_id = ?1)",
    },
    Group {
        table: "workflow_changes",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "entries",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "entry_versions",
        kind: Kind::Owned,
        rows: concat!("entry_id IN ", entries!()),
    },
    Group {
        table: "links",
        kind: Kind::Owned,
        rows: concat!("entry_id IN ", entries!()),
    },
    Group {
        table: "entry_checklist_items",
        kind: Kind::Owned,
        rows: concat!("entry_id IN ", entries!()),
    },
    Group {
        table: "log_lines",
        kind: Kind::Owned,
        rows: concat!("session_id IN ", sessions!()),
    },
    Group {
        table: "log_line_entries",
        kind: Kind::Owned,
        rows: concat!("entry_id IN ", entries!()),
    },
    Group {
        table: "log_line_follow_ups",
        kind: Kind::Owned,
        rows: concat!("entry_id IN ", entries!()),
    },
    Group {
        table: "fog_items",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "fog_events",
        kind: Kind::Owned,
        rows: "fog_id IN (SELECT id FROM fog_items WHERE workspace_id = ?1)",
    },
    Group {
        table: "checkpoints",
        kind: Kind::Owned,
        rows: concat!("session_id IN ", sessions!()),
    },
    Group {
        table: "checkpoint_items",
        kind: Kind::Owned,
        rows: concat!(
            "checkpoint_id IN (SELECT id FROM checkpoints WHERE session_id IN ",
            sessions!(),
            ")"
        ),
    },
    Group {
        table: "friction_keys",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "friction_occurrences",
        kind: Kind::Owned,
        rows: "key_id IN (SELECT id FROM friction_keys WHERE workspace_id = ?1)",
    },
    Group {
        table: "friction_settlements",
        kind: Kind::Owned,
        rows: "key_id IN (SELECT id FROM friction_keys WHERE workspace_id = ?1)",
    },
    Group {
        table: "friction_policies",
        kind: Kind::Owned,
        rows: "scope = 'workspace' AND workspace_id = ?1",
    },
    Group {
        table: "friction_policies",
        kind: Kind::Global("session_id"),
        rows: "scope = 'global'",
    },
    Group {
        table: "friction_policy_events",
        kind: Kind::Owned,
        rows: "scope = 'workspace' AND workspace_id = ?1",
    },
    Group {
        table: "friction_policy_events",
        kind: Kind::Global("session_id"),
        rows: "scope = 'global'",
    },
    Group {
        table: "instructions",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "instructions",
        kind: Kind::Global("removed_session_id"),
        rows: "workspace_id IS NULL",
    },
    Group {
        table: "instruction_events",
        kind: Kind::Owned,
        rows: "instruction_id IN (SELECT id FROM instructions WHERE workspace_id = ?1)",
    },
    Group {
        table: "instruction_events",
        kind: Kind::Global("session_id"),
        rows: "instruction_id IN (SELECT id FROM instructions WHERE workspace_id IS NULL)",
    },
    Group {
        table: "instruction_acks",
        kind: Kind::Owned,
        rows: concat!(
            "session_id IN ",
            sessions!(),
            " OR instruction_id IN (SELECT id FROM instructions WHERE workspace_id = ?1)"
        ),
    },
    Group {
        table: "pending_instructions",
        kind: Kind::Owned,
        rows: concat!(
            "session_id IN ",
            sessions!(),
            " OR instruction_id IN (SELECT id FROM instructions WHERE workspace_id = ?1)"
        ),
    },
    Group {
        table: "instruction_renumbers",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "instruction_renumbers",
        kind: Kind::MachineLocal,
        rows: "workspace_id IS NULL",
    },
    Group {
        table: "workspace_setting_events",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "workspace_renames",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "retros",
        kind: Kind::Owned,
        rows: concat!("session_id IN ", sessions!()),
    },
    Group {
        table: "retro_links",
        kind: Kind::Owned,
        rows: concat!(
            "retro_id IN (SELECT id FROM retros WHERE session_id IN ",
            sessions!(),
            ")"
        ),
    },
    Group {
        table: "refusals",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "workspace_links",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "sync_conflicts",
        kind: Kind::Owned,
        rows: "workspace_id = ?1",
    },
    Group {
        table: "sync_applied",
        kind: Kind::Owned,
        rows: "workspace = ?2",
    },
    Group {
        table: "sync_undo",
        kind: Kind::Owned,
        rows: "op IN (SELECT op FROM sync_applied WHERE workspace = ?2)",
    },
    Group {
        table: "refusals",
        kind: Kind::MachineLocal,
        rows: "workspace_id IS NULL",
    },
    Group {
        table: "sync_outbox",
        kind: Kind::Erased,
        rows: "workspace = ?2",
    },
    Group {
        table: "sync_outbox",
        kind: Kind::MachineLevel,
        rows: "workspace IS NULL",
    },
    Group {
        table: "sync_state",
        kind: Kind::SyncBookkeeping,
        rows: "key LIKE 'shared:%:' || ?2",
    },
    Group {
        table: "sync_state",
        kind: Kind::Owned,
        rows: "key IN ('folder:' || ?2, 'located:' || ?2, 'location:' || ?2, 'linked_cursor:' || ?2)",
    },
    Group {
        table: "sync_state",
        kind: Kind::MachineLocal,
        rows: "key NOT LIKE 'shared:%' AND key NOT LIKE 'folder:%'
           AND key NOT LIKE 'located:%' AND key NOT LIKE 'location:%'
           AND key NOT LIKE 'linked_cursor:%' AND key NOT LIKE 'finished_hold:%'
           AND key NOT LIKE 'finished_kept:%' AND key NOT LIKE 'context_left_out:%'
           AND key NOT LIKE 'session_kept:%'",
    },
    Group {
        table: "sync_state",
        kind: Kind::Owned,
        rows: "key IN (SELECT kept.key || ':' || s.gid FROM sessions s,
                (SELECT 'finished_hold' AS key UNION ALL SELECT 'finished_kept'
                 UNION ALL SELECT 'context_left_out' UNION ALL SELECT 'session_kept') kept
                WHERE s.workspace_id = ?1)",
    },
    Group {
        table: "machines",
        kind: Kind::MachineLocal,
        rows: "1",
    },
    Group {
        table: "skill_acks",
        kind: Kind::MachineLocal,
        rows: "1",
    },
    Group {
        table: "received_machine_shares",
        kind: Kind::MachineLocal,
        rows: "1",
    },
    Group {
        table: "harnesses",
        kind: Kind::MachineLocal,
        rows: "1",
    },
];

/// A store holding two workspaces, `doomed` and `kept`, seeded alike across
/// every table, with global rows naming each one's sessions, and the
/// machine's own rows.
struct Seeded {
    dir: TempDir,
    store: Store,
    doomed: (i64, &'static str),
    kept: (i64, &'static str),
}

impl Seeded {
    fn new() -> Seeded {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        let (doomed, kept) = store
            .write(|tx| {
                seed_machine(tx)?;
                let doomed = seed_workspace(tx, "doomed")?;
                let kept = seed_workspace(tx, "kept")?;
                Ok((doomed, kept))
            })
            .unwrap();
        Seeded {
            dir,
            store,
            doomed: (doomed, "gid-ws-doomed"),
            kept: (kept, "gid-ws-kept"),
        }
    }
}

struct Outcome {
    seeded: Seeded,
    deleted: Deleted,
    owned: BTreeMap<&'static str, BTreeSet<i64>>,
    global: BTreeMap<(&'static str, &'static str), BTreeSet<i64>>,
    kept_owned: BTreeMap<&'static str, BTreeSet<i64>>,
    before: Snapshot,
    after: Snapshot,
}

/// Every table's rows, by rowid, each as its columns' values in text.
type Snapshot = BTreeMap<String, BTreeMap<i64, Vec<String>>>;

fn tables(conn: &Connection) -> BTreeSet<String> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn snapshot(conn: &Connection) -> Snapshot {
    let mut out = Snapshot::new();
    for table in tables(conn) {
        let mut stmt = conn
            .prepare(&format!("SELECT rowid, * FROM {table}"))
            .unwrap();
        let count = stmt.column_count();
        let rows = stmt
            .query_map([], |row| {
                let rowid: i64 = row.get(0)?;
                let mut values = Vec::new();
                for at in 1..count {
                    let value: rusqlite::types::Value = row.get(at)?;
                    values.push(match value {
                        rusqlite::types::Value::Null => "NULL".to_owned(),
                        other => format!("{other:?}"),
                    });
                }
                Ok((rowid, values))
            })
            .unwrap()
            .collect::<rusqlite::Result<BTreeMap<_, _>>>()
            .unwrap();
        out.insert(table, rows);
    }
    out
}

fn column_index(conn: &Connection, table: &str, column: &str) -> usize {
    let stmt = conn
        .prepare(&format!("SELECT * FROM {table} LIMIT 0"))
        .unwrap();
    stmt.column_index(column).unwrap()
}

fn rows_of(conn: &Connection, group: &Group, (id, gid): (i64, &str)) -> BTreeSet<i64> {
    let sql = format!("SELECT rowid FROM {} WHERE {}", group.table, group.rows);
    let mut stmt = conn.prepare(&sql).unwrap();
    let wanted = stmt.parameter_count();
    let read = |row: &rusqlite::Row<'_>| row.get::<_, i64>(0);
    let rows: rusqlite::Result<BTreeSet<i64>> = match wanted {
        0 => stmt.query_map([], read).unwrap().collect(),
        1 => stmt.query_map([id], read).unwrap().collect(),
        _ => stmt.query_map(params![id, gid], read).unwrap().collect(),
    };
    rows.unwrap()
}

/// The rows of every group a delete removes (and, for the other workspace,
/// its sync bookkeeping), by table.
fn owned_rows(seeded: &Seeded, workspace: (i64, &str)) -> BTreeMap<&'static str, BTreeSet<i64>> {
    let mut out: BTreeMap<&'static str, BTreeSet<i64>> = BTreeMap::new();
    for group in MAP
        .iter()
        .filter(|g| matches!(g.kind, Kind::Owned | Kind::SyncBookkeeping))
    {
        out.entry(group.table).or_default().extend(rows_of(
            seeded.store.connection(),
            group,
            workspace,
        ));
    }
    out
}

/// The global rows that name the workspace's sessions, by table and the
/// column a delete clears.
fn global_rows(
    seeded: &Seeded,
    workspace: (i64, &str),
) -> BTreeMap<(&'static str, &'static str), BTreeSet<i64>> {
    let mut out: BTreeMap<(&'static str, &'static str), BTreeSet<i64>> = BTreeMap::new();
    for group in MAP.iter() {
        if let Kind::Global(column) = group.kind {
            out.entry((group.table, column))
                .or_default()
                .extend(named_rows(
                    seeded.store.connection(),
                    group,
                    column,
                    workspace,
                ));
        }
    }
    out
}

/// The rows of a global group whose `column` names one of the workspace's
/// sessions.
fn named_rows(
    conn: &Connection,
    group: &Group,
    column: &str,
    (id, _): (i64, &str),
) -> BTreeSet<i64> {
    let sql = format!(
        "SELECT rowid FROM {} WHERE ({}) AND {column} IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
        group.table, group.rows
    );
    let mut stmt = conn.prepare(&sql).unwrap();
    stmt.query_map([id], |row| row.get::<_, i64>(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn workspace_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM workspaces WHERE name = ?1",
        [name],
        |row| row.get::<_, i64>(0),
    )
    .unwrap()
        > 0
}

fn locate(seeded: &mut Seeded, locator: Locator) -> Error {
    seeded
        .store
        .read(|tx| workspace::find(tx, &locator))
        .unwrap_err()
}

const AT: &str = "2026-12-01T00:00:00.000Z";

/// The machine's own rows: a machine, a skill acknowledgement, another
/// machine's share, a machine-level operation, a sync setting, and a
/// global renumber.
fn seed_machine(tx: &Connection) -> orcnotes_core::Result<()> {
    tx.execute_batch(&format!(
        "INSERT INTO machines (id, gid, name, slot, kind, added_at) VALUES (1, 'gid-machine', 'arch-laptop', 1, 'connected', '{AT}');
         INSERT INTO skill_acks (version, content_hash, acked_at) VALUES ('0.4.0', 'abc', '{AT}');
         INSERT INTO received_machine_shares (machine, received_at, tables) VALUES ('gid-other', '{AT}', '[]');
         INSERT INTO harnesses (slug, name, added_at) VALUES ('pi', 'Pi', '{AT}');
         INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
             VALUES ('op-machine', 'gid-machine', 1, NULL, 'machine.add', '{{}}', '{AT}');
         INSERT INTO sync_state (key, value) VALUES ('machine_seq:gid-machine', '1');"
    ))?;
    Ok(())
}

/// Seeds the workspace `name` across every table it owns, with global and
/// harness instructions and global friction policies naming its sessions,
/// and a refusal; `kept` also gets an outbox row and a `shared:` key, which
/// would refuse `doomed`'s delete. Returns its id.
fn seed_workspace(tx: &Connection, name: &str) -> orcnotes_core::Result<i64> {
    tx.execute(
        "INSERT INTO workspaces (name, repo_root, created_at, gid) VALUES (?1, ?2, ?3, ?4)",
        params![name, format!("/repos/{name}"), AT, format!("gid-ws-{name}")],
    )?;
    let w = tx.last_insert_rowid();
    let g = |what: &str| format!("gid-{name}-{what}");
    let id = |sql: &str, values: &[&dyn rusqlite::ToSql]| -> orcnotes_core::Result<i64> {
        tx.execute(sql, values)?;
        Ok(tx.last_insert_rowid())
    };
    let s1 = id(
        "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid, machine_id) VALUES (?1, 's1', 'claude-code', ?2, ?2, ?3, 1)",
        &[&w, &AT, &g("s1")],
    )?;
    let s2 = id(
        "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, closed_at, gid, machine_id) VALUES (?1, 's2', 'codex', ?2, ?2, ?2, ?3, 1)",
        &[&w, &AT, &g("s2")],
    )?;
    // What this machine keeps of its session's holds and of why it was kept
    // (prune-old-work FR-008, FR-009, FR-011).
    for key in [
        "finished_hold",
        "finished_kept",
        "context_left_out",
        "session_kept",
    ] {
        id(
            "INSERT INTO sync_state (key, value) VALUES (?1, '1:1')",
            &[&format!("{key}:{}", g("s1"))],
        )?;
    }
    let wf = id(
        "INSERT INTO workflows (workspace_id, name, created_at, gid) VALUES (?1, 'work', ?2, ?3)",
        &[&w, &AT, &g("wf")],
    )?;
    let todo = id(
        "INSERT INTO statuses (workflow_id, name, status_group, position, gid) VALUES (?1, 'todo', 'todo', 1, ?2)",
        &[&wf, &g("todo")],
    )?;
    let done = id(
        "INSERT INTO statuses (workflow_id, name, status_group, position, gid) VALUES (?1, 'done', 'done', 2, ?2)",
        &[&wf, &g("done")],
    )?;
    id(
        "INSERT INTO transitions (workflow_id, from_status_id, to_status_id, gid) VALUES (?1, ?2, ?3, ?4)",
        &[&wf, &todo, &done, &g("t")],
    )?;
    id(
        "INSERT INTO workflow_changes (workspace_id, workflow_id, workflow_name, session_id, change, changed_at) VALUES (?1, ?2, 'work', ?3, 'created', ?4)",
        &[&w, &wf, &s1, &AT],
    )?;
    let l1 = id(
        "INSERT INTO log_lines (session_id, text, written_at, gid) VALUES (?1, 'did a thing', ?2, ?3)",
        &[&s1, &AT, &g("l1")],
    )?;
    let e1 = id(
        "INSERT INTO entries (workspace_id, number, session_id, workflow_id, status_id, title, version, created_at, updated_at, next_step_log_mark, gid) VALUES (?1, 1, ?2, ?3, ?4, 'open work', 1, ?5, ?5, ?6, ?7)",
        &[&w, &s1, &wf, &todo, &AT, &l1, &g("e1")],
    )?;
    let e2 = id(
        "INSERT INTO entries (workspace_id, number, session_id, workflow_id, status_id, title, parent_id, version, created_at, updated_at, gid) VALUES (?1, 2, ?2, ?3, ?4, 'done work', ?5, 1, ?6, ?6, ?7)",
        &[&w, &s1, &wf, &done, &e1, &AT, &g("e2")],
    )?;
    let v1 = id(
        "INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot) VALUES (?1, 1, ?2, ?3, '[]', '{}')",
        &[&e1, &s1, &AT],
    )?;
    id(
        "INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot) VALUES (?1, 1, ?2, ?3, '[]', '{}')",
        &[&e2, &s1, &AT],
    )?;
    id(
        "INSERT INTO links (entry_id, kind, target_id) VALUES (?1, 'blocked_by', ?2)",
        &[&e1, &e2],
    )?;
    id(
        "INSERT INTO entry_checklist_items (gid, entry_id, number, text, state, added_at, added_session_id) VALUES (?1, ?2, 1, 'check it', 'open', ?3, ?4)",
        &[&g("cl"), &e1, &AT, &s1],
    )?;
    id(
        "INSERT INTO log_line_entries (log_line_id, entry_id) VALUES (?1, ?2)",
        &[&l1, &e1],
    )?;
    id(
        "INSERT INTO log_line_follow_ups (log_line_id, entry_id) VALUES (?1, ?2)",
        &[&l1, &e2],
    )?;
    let f1 = id(
        "INSERT INTO fog_items (workspace_id, number, session_id, entry_id, title, created_at, updated_at, resolution, resolved_at, promoted_entry_id, gid) VALUES (?1, 1, ?2, ?3, 'unknown', ?4, ?4, 'promoted', ?4, ?5, ?6)",
        &[&w, &s1, &e1, &AT, &e2, &g("f1")],
    )?;
    let fe1 = id(
        "INSERT INTO fog_events (fog_id, session_id, kind, at) VALUES (?1, ?2, 'added', ?3)",
        &[&f1, &s1, &AT],
    )?;
    let c1 = id(
        "INSERT INTO checkpoints (session_id, number, opened_at, opened_by, opened_write_count, opened_log_mark, gid) VALUES (?1, 1, ?2, 'run', 0, ?3, ?4)",
        &[&s1, &AT, &l1, &g("c1")],
    )?;
    id(
        "INSERT INTO checkpoint_items (checkpoint_id, number, kind, entry_id, details, gid) VALUES (?1, 1, 'blocker_finished', ?2, '{\"title\":\"done work\"}', ?3)",
        &[&c1, &e1, &g("ci1")],
    )?;
    id(
        "INSERT INTO checkpoint_items (checkpoint_id, number, kind, fog_id, gid) VALUES (?1, 2, 'open_fog', ?2, ?3)",
        &[&c1, &f1, &g("ci2")],
    )?;
    id(
        "INSERT INTO checkpoint_items (checkpoint_id, number, kind, log_line_id, outcome, settled_version_id, settled_fog_event_id, settled_at, gid) VALUES (?1, 3, 'log_line', ?2, 'recorded', ?3, ?4, ?5, ?6)",
        &[&c1, &l1, &v1, &fe1, &AT, &g("ci3")],
    )?;
    let wi = id(
        "INSERT INTO instructions (layer, workspace_id, cadence, text, created_at, updated_at, gid, number) VALUES ('workspace', ?1, 'start', 'record every commitment', ?2, ?2, ?3, 1)",
        &[&w, &AT, &g("wi")],
    )?;
    let gi = id(
        "INSERT INTO instructions (layer, cadence, text, created_at, updated_at, removed_at, removed_reason, removed_session_id, gid, number) VALUES ('global', 'start', 'a global rule', ?1, ?1, ?1, 'old', ?2, ?3, ?4)",
        &[
            &AT,
            &s1,
            &g("gi"),
            &(if name == "doomed" { 10 } else { 20 }),
        ],
    )?;
    let hi = id(
        "INSERT INTO instructions (layer, harness, cadence, text, created_at, updated_at, gid, number) VALUES ('harness', 'claude-code', 'start', 'a harness rule', ?1, ?1, ?2, ?3)",
        &[&AT, &g("hi"), &(if name == "doomed" { 30 } else { 40 })],
    )?;
    for instruction in [wi, gi, hi] {
        id(
            "INSERT INTO instruction_events (instruction_id, kind, new_text, session_id, at) VALUES (?1, 'added', 'text', ?2, ?3)",
            &[&instruction, &s1, &AT],
        )?;
    }
    id(
        "INSERT INTO instruction_acks (session_id, instruction_id, moment, acked_at, gid) VALUES (?1, ?2, 'start', ?3, ?4)",
        &[&s1, &gi, &AT, &g("ack")],
    )?;
    id(
        "INSERT INTO pending_instructions (session_id, instruction_id, moment, write_count, due_at) VALUES (?1, ?2, 'write', 1, ?3)",
        &[&s1, &wi, &AT],
    )?;
    id(
        "INSERT INTO instruction_renumbers (workspace_id, from_number, instruction_id, renumbered_at) VALUES (?1, 5, ?2, ?3)",
        &[&w, &wi, &AT],
    )?;
    id(
        "INSERT INTO instruction_renumbers (workspace_id, from_number, instruction_id, renumbered_at) VALUES (NULL, ?1, ?2, ?3)",
        &[&(if name == "doomed" { 6 } else { 7 }), &gi, &AT],
    )?;
    let k = id(
        "INSERT INTO friction_keys (workspace_id, key, kind, created_at, pending_session_id, gid) VALUES (?1, 'retry', 'retry', ?2, ?3, ?4)",
        &[&w, &AT, &s1, &g("k")],
    )?;
    let occ = id(
        "INSERT INTO friction_occurrences (key_id, session_id, note, recorded_at, gid) VALUES (?1, ?2, 'again', ?3, ?4)",
        &[&k, &s1, &AT, &g("occ")],
    )?;
    id(
        "INSERT INTO friction_settlements (key_id, session_id, outcome, instruction_id, covers_occurrence_id, settled_at, gid) VALUES (?1, ?2, 'instruction', ?3, ?4, ?5, ?6)",
        &[&k, &s1, &gi, &occ, &AT, &g("settle")],
    )?;
    id(
        "INSERT INTO friction_policies (scope, workspace_id, kind, mode, user_said, session_id, set_at, gid) VALUES ('workspace', ?1, 'retry', 'fix', 'fix it', ?2, ?3, ?4)",
        &[&w, &s1, &AT, &g("wpol")],
    )?;
    id(
        "INSERT INTO friction_policies (scope, kind, mode, user_said, session_id, set_at, gid) VALUES ('global', ?1, 'surface', 'tell me', ?2, ?3, ?4)",
        &[&format!("kind-{name}"), &s1, &AT, &g("gpol")],
    )?;
    id(
        "INSERT INTO friction_policy_events (scope, workspace_id, kind, new_mode, user_said, session_id, at) VALUES ('workspace', ?1, 'retry', 'fix', 'fix it', ?2, ?3)",
        &[&w, &s1, &AT],
    )?;
    id(
        "INSERT INTO friction_policy_events (scope, kind, new_mode, user_said, session_id, at) VALUES ('global', ?1, 'surface', 'tell me', ?2, ?3)",
        &[&format!("kind-{name}"), &s1, &AT],
    )?;
    id(
        "INSERT INTO workspace_setting_events (workspace_id, setting, new_value, session_id, at) VALUES (?1, 'drift_after', 3, ?2, ?3)",
        &[&w, &s1, &AT],
    )?;
    id(
        "INSERT INTO workspace_renames (workspace_id, from_name, to_name, reason, session_id, renamed_at) VALUES (?1, ?2, ?3, 'a clearer name', ?4, ?5)",
        &[&w, &format!("{name}-before"), &name, &s1, &AT],
    )?;
    // The machines that link it, its operations applied here with what
    // undoes them, and a sync conflict (sync-service phase 6).
    id(
        "INSERT INTO workspace_links (workspace_id, machine, first, reason, linked_at, op) VALUES (?1, 'gid-machine-other', 1, NULL, ?2, NULL)",
        &[&w, &AT],
    )?;
    id(
        "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at) VALUES (?1, ?2, ?3, 'gid-machine-other', 'entry.add', 'applied', ?4)",
        &[
            &w,
            &format!("op-applied-{name}"),
            &format!("gid-ws-{name}"),
            &AT,
        ],
    )?;
    id(
        "INSERT INTO sync_undo (op, undo) VALUES (?1, '[]')",
        &[&format!("op-applied-{name}")],
    )?;
    id(
        "INSERT INTO sync_conflicts (number, seq, op, workspace_id, session_id, code, message, raised_at) VALUES (?1, ?1, ?2, ?1, ?3, 'ENTRY_NOT_FOUND', 'gone', ?4)",
        &[&w, &format!("op-conflict-{name}"), &s1, &AT],
    )?;
    id(
        "INSERT INTO sync_state (key, value) VALUES (?1, '1')",
        &[&format!("linked_cursor:gid-ws-{name}")],
    )?;
    // Where it lives here, where this machine last said it lives, and where
    // its sending machine said it lives (workspace-locations).
    for (key, value) in [
        ("folder", format!("/folders/{name}")),
        ("located", format!("repository:/repos/{name}")),
        (
            "location",
            format!(r#"{{"path":"/elsewhere/{name}","kind":"repository"}}"#),
        ),
    ] {
        id(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
            &[&format!("{key}:gid-ws-{name}"), &value],
        )?;
    }
    let r = id(
        "INSERT INTO retros (gid, session_id, number, summary, since, recorded_at) VALUES (?1, ?2, 1, 'went fine', ?3, ?3)",
        &[&g("retro"), &s1, &AT],
    )?;
    id(
        "INSERT INTO retro_links (retro_id, kind, entry_id) VALUES (?1, 'entry', ?2)",
        &[&r, &e1],
    )?;
    id(
        "INSERT INTO retro_links (retro_id, kind, instruction_id) VALUES (?1, 'instruction', ?2)",
        &[&r, &wi],
    )?;
    id(
        "INSERT INTO session_check_prints (session_id, printed_at) VALUES (?1, ?2)",
        &[&s1, &AT],
    )?;
    id(
        "INSERT INTO session_events (session_id, kind, at) VALUES (?1, 'started', ?2)",
        &[&s1, &AT],
    )?;
    id(
        "INSERT INTO session_events (session_id, kind, acting_session_id, at) VALUES (?1, 'closed', ?2, ?3)",
        &[&s2, &s1, &AT],
    )?;
    id(
        "INSERT INTO refusals (code, command, workspace_id, session, refused_at) VALUES ('NO_CHANGE', 'entry edit', ?1, 's1', ?2)",
        &[&w, &AT],
    )?;
    id(
        "INSERT INTO refusals (code, command, refused_at) VALUES ('HUMAN_ONLY', 'workspace delete', ?1)",
        &[&AT],
    )?;
    if name == "kept" {
        id(
            "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at) VALUES ('op-kept', 'gid-machine', 2, 'gid-ws-kept', 'entry.add', '{}', ?1)",
            &[&AT],
        )?;
        id(
            "INSERT INTO sync_state (key, value) VALUES ('shared:svc-1:gid-ws-kept', ?1)",
            &[&AT],
        )?;
    }
    Ok(w)
}

/// `task bench`'s reference workspace: 20 sessions, 1,000 entries, and 10
/// versions of each, 10,000 in all.
fn seed_reference(tx: &Connection) -> orcnotes_core::Result<()> {
    tx.execute(
        "INSERT INTO workspaces (name, repo_root, created_at, gid) VALUES ('bench', '/repos/bench', ?1, 'gid-bench')",
        [AT],
    )?;
    let w = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO workflows (workspace_id, name, created_at, gid) VALUES (?1, 'work', ?2, 'gid-bench-wf')",
        params![w, AT],
    )?;
    let wf = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO statuses (workflow_id, name, status_group, position, gid) VALUES (?1, 'todo', 'todo', 1, 'gid-bench-todo')",
        [wf],
    )?;
    let todo = tx.last_insert_rowid();
    let mut sessions = Vec::new();
    for n in 0..20 {
        tx.execute(
            "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid) VALUES (?1, ?2, 'claude-code', ?3, ?3, ?4)",
            params![w, format!("s{n:02}"), AT, format!("gid-bench-s{n}")],
        )?;
        sessions.push(tx.last_insert_rowid());
    }
    let mut entry = tx.prepare(
        "INSERT INTO entries (workspace_id, number, session_id, workflow_id, status_id, title, body, version, created_at, updated_at, gid)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 10, ?8, ?8, ?9)",
    )?;
    let mut version = tx.prepare(
        "INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot) VALUES (?1, ?2, ?3, ?4, '[]', ?5)",
    )?;
    let body = "A body long enough to fill a page now and then. ".repeat(8);
    for n in 1..=1000_i64 {
        let session = sessions[(n % 20) as usize];
        entry.execute(params![
            w,
            n,
            session,
            wf,
            todo,
            format!("entry {n}"),
            body,
            AT,
            format!("gid-bench-e{n}")
        ])?;
        let e = tx.last_insert_rowid();
        for v in 1..=10 {
            version.execute(params![e, v, session, AT, body])?;
        }
    }
    Ok(())
}

/// A data folder whose record of deletions names `scratch`, deleted by
/// another machine and applied to that machine's copy `machine-a`, and the
/// copy's store, in `sync/machines/machine-a` of the data folder.
fn copy_with_a_deletion_recorded(copy_machine: &str) -> (TempDir, Store) {
    let data = tempfile::tempdir().unwrap();
    std::fs::write(
        data.path().join("deleted-workspaces.json"),
        serde_json::json!([{
            "workspace": "scratch",
            "gid": "gid-scratch",
            "repo_root": null,
            "deleted_at": AT,
            "deleted_on": "mac",
            "checkpointed": true,
            "copy": copy_machine,
        }])
        .to_string(),
    )
    .unwrap();
    let copy = data.path().join("sync").join("machines").join("machine-a");
    std::fs::create_dir_all(&copy).unwrap();
    let store = Store::open(&copy).unwrap();
    (data, store)
}

mod given_a_copy_whose_machine_deleted_a_workspace {
    use super::*;

    #[test]
    fn when_its_name_is_looked_up_in_the_copy_then_it_is_refused_as_deleted() {
        let (_data, mut store) = copy_with_a_deletion_recorded("machine-a");
        let error = store
            .read(|tx| workspace::find(tx, &Locator::Named("scratch".into())))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::WorkspaceDeleted);
    }

    #[test]
    fn when_another_copys_deletion_names_it_then_it_is_refused_as_not_found() {
        let (_data, mut store) = copy_with_a_deletion_recorded("machine-b");
        let error = store
            .read(|tx| workspace::find(tx, &Locator::Named("scratch".into())))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::WorkspaceNotFound);
    }
}
