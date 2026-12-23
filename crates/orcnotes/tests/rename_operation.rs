//! A workspace's rename as a sync operation (workspace-rename FR-010 to
//! FR-012, AC-003, AC-006): `workspace.rename` recorded in the rename's own
//! transaction, the sync line, replay by global ID with no ownership check,
//! the snapshot carrying renames, and `was` names left as they were.

mod support;

use orcnotes_core::Store;
use orcnotes_core::sync::operation::{Envelope, Expect, Operation};
use serde_json::Value;
use support::sync_service::SyncService;
use support::{Env, Run};

const REASON: &str = "The repository was renamed";

fn ok(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(
        run.code, 0,
        "orcnotes {all:?} failed: {}{}",
        run.stdout, run.stderr
    );
    run.json()
}

/// A machine connected to `service`, with the session s1 in its
/// repository's workspace `repo`. Its first checkpoint is run and settled
/// through the CLI, as replay tests do, so every write it made is recorded.
fn connected(service: &SyncService, machine: &str) -> Env {
    let (_, token) = service.add_machine(machine);
    let mut env = Env::new();
    env.settle_first_checkpoints = false;
    ok(
        &env,
        &["sync", "connect", &service.url(), "--token", &token],
    );
    ok(&env, &["init"]);
    ok(
        &env,
        &["session", "start", "s1", "--harness", "claude-code"],
    );
    env.ack_pending("s1");
    ok(&env, &["--session", "s1", "checkpoint", "run"]);
    ok(
        &env,
        &[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            "c1.1",
            "--outcome",
            "none",
        ],
    );
    env
}

fn outbox(env: &Env) -> Vec<Envelope> {
    let mut store = Store::open(&env.data).unwrap();
    store.read(orcnotes::operations::outbox).unwrap()
}

fn renames_of(operations: &[Envelope]) -> Vec<&Envelope> {
    operations
        .iter()
        .filter(|envelope| envelope.operation.kind() == "workspace.rename")
        .collect()
}

/// Replays `operations` into the store in `data`, in order.
fn replay_into(data: &std::path::Path, operations: &[Envelope]) -> Result<(), String> {
    let mut store = Store::open(data).unwrap();
    for (index, operation) in operations.iter().enumerate() {
        let (back, result) =
            orcnotes::operations::replay(store, operation, "2026-12-04T12:00:00.000Z");
        store = back;
        result.map_err(|error| {
            format!(
                "operation {index} ({}): {error}",
                operation.operation.kind()
            )
        })?;
    }
    Ok(())
}

/// The renames a database holds, as `from|to|reason|op|written_on`.
fn rename_rows(data: &std::path::Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(data.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT from_name || '|' || to_name || '|' || reason || '|' || IFNULL(op, '')
                    || '|' || IFNULL(written_on, '')
               FROM workspace_renames ORDER BY id",
        )
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn workspace_names(data: &std::path::Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(data.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare("SELECT name FROM workspaces ORDER BY id")
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

mod given_a_connected_machine {
    use super::*;

    mod when_it_renames_its_workspace {
        use super::*;

        fn act() -> (SyncService, Env, Value) {
            let service = SyncService::start();
            let env = connected(&service, "mac");
            let out = env.write(&["workspace", "rename", "renamed", "--reason", REASON]);
            (service, env, out)
        }

        #[test]
        fn then_it_records_one_workspace_rename() {
            let (_service, env, _) = act();
            assert_eq!(renames_of(&outbox(&env)).len(), 1);
        }

        #[test]
        fn then_the_operation_holds_from_to_and_reason() {
            let (_service, env, _) = act();
            let operations = outbox(&env);
            let Operation::WorkspaceRename(body) = &renames_of(&operations)[0].operation else {
                panic!("not a rename");
            };
            assert_eq!(
                (
                    body.args.from.as_str(),
                    body.args.to.as_str(),
                    body.args.reason.as_str(),
                    body.v
                ),
                ("repo", "renamed", REASON, 1)
            );
        }

        #[test]
        fn then_its_envelope_and_expect_name_the_workspace_by_global_id() {
            let (_service, env, _) = act();
            let gid: String = rusqlite::Connection::open(env.data.join("orcnotes.db"))
                .unwrap()
                .query_row("SELECT gid FROM workspaces", [], |row| row.get(0))
                .unwrap();
            let operations = outbox(&env);
            let rename = renames_of(&operations)[0];
            let expect = rename.operation.common(|common| common.expect.clone());
            let Expect::WorkspaceRename { workspace } = expect else {
                panic!("expect is {expect:?}");
            };
            assert_eq!(
                (
                    rename.workspace.as_deref(),
                    workspace.gid.as_str(),
                    workspace.was.as_str()
                ),
                (Some(gid.as_str()), gid.as_str(), "repo")
            );
        }

        #[test]
        fn then_its_json_says_what_became_of_the_send() {
            let (_service, _env, out) = act();
            assert!(out["sync"]["state"].is_string(), "{out}");
        }
    }

    mod when_it_renames_its_workspace_in_text {
        use super::*;

        #[test]
        fn then_the_last_line_is_the_sync_line() {
            let service = SyncService::start();
            let env = connected(&service, "mac");
            let run: Run = env.ok(&[
                "--session",
                "s1",
                "workspace",
                "rename",
                "renamed",
                "--reason",
                REASON,
            ]);
            let last = run.stdout.trim_end().lines().last().unwrap_or_default();
            assert!(last.starts_with("Sync: "), "{}", run.stdout);
        }
    }

    mod when_its_stream_with_two_renames_is_replayed_into_an_empty_database {
        use super::*;

        fn act() -> (SyncService, Env, tempfile::TempDir, Result<(), String>) {
            let service = SyncService::start();
            let env = connected(&service, "mac");
            env.write(&["workspace", "rename", "first", "--reason", REASON]);
            env.write(&["workspace", "rename", "second", "--reason", "Again"]);
            let dir = tempfile::tempdir().unwrap();
            let result = replay_into(dir.path(), &outbox(&env));
            (service, env, dir, result)
        }

        #[test]
        fn then_every_operation_applies() {
            assert_eq!(act().3, Ok(()));
        }

        #[test]
        fn then_the_workspace_has_the_writers_name() {
            let (_service, _env, dir, _) = act();
            assert_eq!(workspace_names(dir.path()), ["second"]);
        }

        #[test]
        fn then_its_renames_are_the_writers() {
            let (_service, env, dir, _) = act();
            assert_eq!(rename_rows(dir.path()), rename_rows(&env.data));
        }
    }
}

mod given_another_machines_workspace_received_here {
    use super::*;

    /// Machine B, which replayed machine A's workspace `repo`, created and
    /// then renamed to `renamed` on A, into its own database.
    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let a = connected(&service, "mac");
        a.write(&["workspace", "rename", "renamed", "--reason", REASON]);
        let b = Env::new();
        replay_into(&b.data, &outbox(&a)).unwrap();
        (service, a, b)
    }

    #[test]
    fn when_the_rename_is_replayed_into_it_then_it_applies() {
        let (_service, _a, b) = setup();
        assert_eq!(workspace_names(&b.data), ["renamed"]);
    }

    #[test]
    fn when_the_same_rename_is_run_from_the_cli_there_then_it_is_refused_as_another_machines() {
        let (_service, _a, b) = setup();
        let run = b.run_with(
            &b.outside(),
            &[
                "--json",
                "--workspace",
                "renamed",
                "--session",
                "s1",
                "workspace",
                "rename",
                "again",
                "--reason",
                REASON,
            ],
            &[],
        );
        assert_eq!(run.json()["error"]["code"], "WORKSPACE_ON_OTHER_MACHINE");
    }

    #[cfg(feature = "sharing")]
    mod when_its_former_name_is_linked_in_a_checkout {
        use super::*;

        fn act() -> (SyncService, Env, Run) {
            let (service, _a, b) = setup();
            let run = b.run(&["--json", "workspace", "link", "repo", "--reason", "Shared"]);
            (service, b, run)
        }

        #[test]
        fn then_it_is_refused_with_workspace_renamed() {
            let (_service, _b, run) = act();
            assert_eq!(run.json()["error"]["code"], "WORKSPACE_RENAMED");
        }

        #[test]
        fn then_its_advice_links_the_new_name() {
            let (_service, b, run) = act();
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            let advice: Vec<&str> = message.split('`').skip(1).step_by(2).collect();
            assert_eq!(advice, ["orcnotes workspace link renamed --reason Shared"]);
            let words: Vec<&str> = advice[0].split(' ').skip(1).collect();
            assert_eq!(b.run(&words).code, 0);
        }
    }
}

mod given_a_workspace_renamed_before_its_machine_connected {
    use super::*;

    mod when_its_snapshot_is_replayed_into_an_empty_database {
        use super::*;

        fn act() -> (SyncService, Env, tempfile::TempDir, Result<(), String>) {
            let service = SyncService::start();
            let (_, token) = service.add_machine("mac");
            let env = Env::with_session();
            env.write(&["workspace", "rename", "renamed", "--reason", REASON]);
            ok(
                &env,
                &[
                    "sync",
                    "connect",
                    &service.url(),
                    "--token",
                    &token,
                    "--share-workspaces",
                ],
            );
            let dir = tempfile::tempdir().unwrap();
            let operations = outbox(&env);
            assert_eq!(operations[0].operation.kind(), "workspace.snapshot");
            let result = replay_into(dir.path(), &operations[..1]);
            (service, env, dir, result)
        }

        #[test]
        fn then_it_applies() {
            assert_eq!(act().3, Ok(()));
        }

        #[test]
        fn then_it_carries_the_renames() {
            let (_service, env, dir, _) = act();
            assert_eq!(rename_rows(dir.path()), rename_rows(&env.data));
        }
    }
}

mod given_a_workspace_copied_from_repo_before_repo_was_renamed {
    use super::*;

    #[test]
    fn when_repo_is_renamed_then_the_copys_recorded_source_keeps_its_was_name() {
        let service = SyncService::start();
        let env = connected(&service, "mac");
        let _ = env.run_with(
            &env.outside(),
            &["--json", "--workspace", "copy", "init", "--from", "repo"],
            &[],
        );
        env.write(&["workspace", "rename", "renamed", "--reason", REASON]);

        let sources: Vec<String> = outbox(&env)
            .into_iter()
            .filter_map(|envelope| match envelope.operation {
                Operation::WorkspaceCreate(body) => match body.args.source {
                    orcnotes_core::sync::operation::InitSource::CopyFrom(source) => {
                        Some(source.was)
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(sources, ["repo"]);
    }
}
