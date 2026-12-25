//! Where each workspace lives (workspace-locations FR-001 to FR-004): a
//! named workspace keeps the folder it was made in, a connected machine sends
//! every workspace's location in `workspace.locate`, and the other machines
//! keep it in their read-only copies of it.

mod support;

use orcnotes::copies::{self, Relayed};
use orcnotes_core::sync::operation::{Envelope, Operation};
use orcnotes_core::workspace::{self, Location, LocationKind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use support::Env;
use support::sync_service::SyncService;

/// Machine B's ID, for copies it applies another machine's operations into.
const B: &str = "0193a1b2-0000-7000-8000-00000000000b";

mod given_a_folder_outside_any_repository {
    use super::*;

    mod when_a_workspace_is_made_there_with_workspace {
        use super::*;

        fn act() -> Env {
            let env = Env::new();
            run_ok(&env, &env.outside(), &["init", "--workspace", "q"]);
            env
        }

        #[test]
        fn then_its_location_is_that_folder() {
            let env = act();
            assert_eq!(
                location_in(&env.data, "q"),
                Some(folder(
                    &orcnotes_core::detect::canonical(&env.outside()).unwrap()
                ))
            );
        }

        #[test]
        fn then_an_unconnected_machine_records_no_operation() {
            let env = act();
            assert_eq!(outbox(&env).len(), 0);
        }
    }
}

#[test]
fn given_a_repository_when_its_workspace_is_made_then_its_location_is_the_repository() {
    let env = Env::new();
    env.ok(&["init"]);
    let root = orcnotes_core::detect::canonical(&env.repo).unwrap();
    assert_eq!(
        location_in(&env.data, "repo"),
        Some(Location {
            path: root.to_string_lossy().into_owned(),
            kind: LocationKind::Repository,
        })
    );
}

#[test]
fn given_a_repository_when_a_session_starts_in_it_then_no_folder_is_recorded() {
    let env = Env::with_session();
    let store = orcnotes_core::Store::open(&env.data).unwrap();
    let folders: i64 = store
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE key LIKE 'folder:%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(folders, 0);
}

/// A named workspace from before 0.5.1, which recorded no folder.
mod given_a_named_workspace_with_no_folder {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        run_ok(&env, &env.outside(), &["init", "--workspace", "q"]);
        env.sql("DELETE FROM sync_state WHERE key LIKE 'folder:%'");
        env
    }

    #[test]
    fn when_a_session_starts_in_it_from_a_folder_then_that_folder_is_its_location() {
        let env = setup();
        let here = another_folder(&env, "work");

        start_in(&env, &here, "s1");

        assert_eq!(location_in(&env.data, "q"), Some(folder(&here)));
    }

    #[test]
    fn when_a_session_resumes_in_it_from_a_folder_then_that_folder_is_its_location() {
        let env = setup();
        let here = another_folder(&env, "work");
        start_in(&env, &here, "s1");
        env.sql("DELETE FROM sync_state WHERE key LIKE 'folder:%'");

        run_ok(
            &env,
            &here,
            &[
                "--workspace",
                "q",
                "session",
                "resume",
                "s1",
                "--harness",
                "claude-code",
            ],
        );

        assert_eq!(location_in(&env.data, "q"), Some(folder(&here)));
    }

    #[test]
    fn when_a_later_session_starts_from_another_folder_then_the_first_folder_stays() {
        let env = setup();
        let first = another_folder(&env, "first");
        let second = another_folder(&env, "second");
        start_in(&env, &first, "s1");

        start_in(&env, &second, "s2");

        assert_eq!(location_in(&env.data, "q"), Some(folder(&first)));
    }
}

mod given_a_connected_machine {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let env = Env::new();
        env.ok(&["init"]);
        connect(&service, &env, "mac");
        (service, env)
    }

    #[test]
    fn when_it_connects_then_each_workspace_snapshot_is_followed_by_its_location() {
        let (_service, env) = setup();
        let kinds: Vec<String> = outbox(&env)
            .iter()
            .filter(|envelope| envelope.workspace.is_some())
            .map(|envelope| envelope.operation.kind())
            .collect();
        assert_eq!(kinds, ["workspace.snapshot", "workspace.locate"]);
    }

    mod when_a_workspace_is_made_outside_any_repository {
        use super::*;

        fn act() -> (SyncService, Env, Vec<Envelope>) {
            let (service, env) = setup();
            let before = outbox(&env).len();
            run_ok(&env, &env.outside(), &["init", "--workspace", "q"]);
            let recorded = outbox(&env).split_off(before);
            (service, env, recorded)
        }

        #[test]
        fn then_its_create_is_followed_by_its_location() {
            let (_service, _env, recorded) = act();
            let kinds: Vec<String> = recorded.iter().map(|op| op.operation.kind()).collect();
            assert_eq!(kinds, ["workspace.create", "workspace.locate"]);
        }

        #[test]
        fn then_the_location_it_sends_is_the_folder() {
            let (_service, env, recorded) = act();
            let sent = located(&recorded).pop().unwrap();
            assert_eq!(
                sent,
                folder(&orcnotes_core::detect::canonical(&env.outside()).unwrap())
            );
        }
    }

    #[test]
    fn when_it_writes_again_then_it_sends_no_location_twice() {
        let (_service, env) = setup();
        let before = located(&outbox(&env)).len();

        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);

        assert_eq!(located(&outbox(&env)).len(), before);
    }

    /// As a machine connected before 0.5.1 is: it holds no record of a
    /// location sent.
    mod when_it_holds_no_record_of_a_location_sent {
        use super::*;

        fn setup_unlocated() -> (SyncService, Env, usize) {
            let (service, env) = setup();
            env.sql("DELETE FROM sync_state WHERE key LIKE 'located:%'");
            let before = located(&outbox(&env)).len();
            (service, env, before)
        }

        #[test]
        fn then_its_next_write_sends_each_workspaces_location() {
            let (_service, env, before) = setup_unlocated();

            env.ok(&["session", "start", "s1", "--harness", "claude-code"]);

            assert_eq!(located(&outbox(&env)).len(), before + 1);
        }

        #[test]
        fn then_sync_now_sends_each_workspaces_location() {
            let (_service, env, before) = setup_unlocated();

            env.ok(&["sync", "now"]);

            assert_eq!(located(&outbox(&env)).len(), before + 1);
        }
    }
}

#[cfg(feature = "sharing")]
#[test]
/// A received workspace's location is sync phase 4's to send (#115).
fn given_a_connected_machine_with_a_synced_workspace_when_a_checkout_is_linked_to_it_then_it_sends_no_location()
 {
    let service = SyncService::start();
    let env = Env::new();
    std::fs::write(
        env.repo.join(".git/config"),
        "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://github.com/acme/app\n",
    )
    .unwrap();
    env.ok(&["workspace", "list"]);
    connect(&service, &env, "mac");
    env.sql(
        "INSERT INTO workspaces (gid, name, created_at, remote_url, received_at)
             VALUES ('0193b000-0000-7000-8000-000000000001', 'shared', 't', 'github.com/acme/app', 't')",
    );

    let before = located(&outbox(&env)).len();

    env.ok(&["workspace", "link", "shared", "--reason", "Shared"]);

    assert_eq!(located(&outbox(&env)).len(), before);
}

/// Machine A, connected, with its repository's workspace and a named one,
/// and its operations as the service would number them.
fn machine_a() -> (SyncService, Env, String, Vec<Relayed>) {
    let service = SyncService::start();
    let env = Env::new();
    env.ok(&["init"]);
    let uid = connect(&service, &env, "mac");
    run_ok(&env, &env.outside(), &["init", "--workspace", "q"]);
    let ops = relayed(&outbox(&env));
    (service, env, uid, ops)
}

mod given_machine_as_operations_on_machine_b {
    use super::*;

    fn act() -> (Env, Env, String) {
        let (_service, a, uid, ops) = machine_a();
        let b = Env::new();
        b.ok(&["init"]);
        copies::apply(&b.data, B, &ops).unwrap();
        (a, b, uid)
    }

    #[test]
    fn when_b_applies_them_then_its_copy_holds_as_repository() {
        let (a, b, uid) = act();
        assert_eq!(
            location_in(&copies::copy_dir(&b.data, &uid), "repo"),
            location_in(&a.data, "repo")
        );
    }

    /// A sender's checkout never stands for one on the machine that keeps
    /// it, so a checkout linked there later isn't refused as linked.
    #[test]
    fn when_b_applies_them_then_its_copy_sets_no_checkout_of_its_own() {
        let (_a, b, uid) = act();
        let store = orcnotes_core::Store::open(&copies::copy_dir(&b.data, &uid)).unwrap();
        let root: Option<String> = store
            .connection()
            .query_row(
                "SELECT repo_root FROM workspaces WHERE name = 'repo'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(root, None);
    }

    #[test]
    fn when_b_applies_them_then_its_copy_holds_as_folder() {
        let (a, b, uid) = act();
        assert_eq!(
            location_in(&copies::copy_dir(&b.data, &uid), "q"),
            Some(folder(
                &orcnotes_core::detect::canonical(&a.outside()).unwrap()
            ))
        );
    }

    #[test]
    fn when_b_applies_them_then_bs_own_workspace_keeps_its_own_location() {
        let (_a, b, _uid) = act();
        assert_eq!(
            location_in(&b.data, "repo"),
            Some(Location {
                path: orcnotes_core::detect::canonical(&b.repo)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                kind: LocationKind::Repository,
            })
        );
    }
}

#[test]
fn given_a_location_for_a_workspace_a_copy_lacks_when_b_applies_it_then_the_copy_goes_on() {
    let (_service, a, _uid, ops) = machine_a();
    let locate: Vec<Relayed> = ops
        .into_iter()
        .filter(|op| op.envelope.operation.kind() == "workspace.locate")
        .collect();
    let b = Env::new();
    b.ok(&["init"]);
    drop(a);

    let applied = copies::apply(&b.data, B, &locate).unwrap();

    assert_eq!(applied.stopped, Vec::new());
}

/// AC-004: a newer snapshot replaces the copy's workspace without its
/// location, and the location that follows it puts it back.
#[test]
fn given_a_copy_with_a_location_when_a_newer_snapshot_and_its_location_come_then_it_keeps_the_location()
 {
    let (_service, a, uid, ops) = machine_a();
    let b = Env::new();
    b.ok(&["init"]);
    copies::apply(&b.data, B, &ops).unwrap();
    let again: Vec<Envelope> = ops
        .iter()
        .map(|op| op.envelope.clone())
        .filter(|envelope| {
            envelope.workspace.is_some()
                && matches!(
                    envelope.operation.kind().as_str(),
                    "workspace.snapshot" | "workspace.locate"
                )
        })
        .collect();
    let next: Vec<Relayed> = relayed(&again)
        .into_iter()
        .map(|op| Relayed {
            seq: op.seq + ops.len() as i64,
            ..op
        })
        .collect();

    let applied = copies::apply(&b.data, B, &next).unwrap();

    assert_eq!(
        (
            applied.stopped,
            location_in(&copies::copy_dir(&b.data, &uid), "repo")
        ),
        (Vec::new(), location_in(&a.data, "repo"))
    );
}

/// Replaying another machine's writes records no folder from this one's.
#[test]
fn given_machine_as_writes_without_their_locations_when_b_applies_them_then_its_copy_records_no_folder()
 {
    let (_service, _a, uid, ops) = machine_a();
    let without: Vec<Relayed> = ops
        .into_iter()
        .filter(|op| op.envelope.operation.kind() != "workspace.locate")
        .collect();
    let b = Env::new();
    b.ok(&["init"]);

    copies::apply(&b.data, B, &without).unwrap();

    assert_eq!(location_in(&copies::copy_dir(&b.data, &uid), "q"), None);
}

/// AC-004: two machines through the service in process.
mod given_two_machines_on_one_service {
    use super::*;

    fn act() -> (SyncService, Env, String, Env, String) {
        let service = SyncService::start();
        let mac = Env::new();
        mac.ok(&["init"]);
        let mac_id = connect(&service, &mac, "mac");
        let omarchy = Env::new();
        run_ok(
            &omarchy,
            &omarchy.outside(),
            &["init", "--workspace", "notes"],
        );
        let omarchy_id = connect(&service, &omarchy, "omarchy");
        omarchy.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        omarchy.ok(&["sync", "now"]);
        (service, mac, mac_id, omarchy, omarchy_id)
    }

    #[test]
    fn when_both_sync_now_then_the_mac_holds_omarchys_folder() {
        let (_service, mac, _, omarchy, omarchy_id) = act();
        assert_eq!(
            location_in(&copies::copy_dir(&mac.data, &omarchy_id), "notes"),
            Some(folder(
                &orcnotes_core::detect::canonical(&omarchy.outside()).unwrap()
            ))
        );
    }

    #[test]
    fn when_both_sync_now_then_omarchy_holds_the_macs_repository() {
        let (_service, mac, mac_id, omarchy, _) = act();
        assert_eq!(
            location_in(&copies::copy_dir(&omarchy.data, &mac_id), "repo"),
            location_in(&mac.data, "repo")
        );
    }
}

/// `orcnotes workspace list` names where each workspace lives
/// (review L2 of PR #122): a folder outside any repository, or a repository.
mod given_a_repository_workspace_and_a_folder_workspace {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        run_ok(&env, &env.outside(), &["init", "--workspace", "q"]);
        env
    }

    /// The `workspace list` JSON entry for `name`.
    fn listed(env: &Env, name: &str) -> Value {
        env.json(&["workspace", "list"])["data"]["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|workspace| workspace["name"] == name)
            .unwrap()
            .clone()
    }

    #[test]
    fn when_they_are_listed_then_the_folder_workspaces_json_gives_its_folder() {
        let env = setup();
        let folder = orcnotes_core::detect::canonical(&env.outside()).unwrap();
        assert_eq!(
            listed(&env, "q")["location"],
            serde_json::json!({"path": folder.display().to_string(), "kind": "folder"})
        );
    }

    #[test]
    fn when_they_are_listed_then_the_repository_workspaces_json_gives_its_root() {
        let env = setup();
        let root = orcnotes_core::detect::canonical(&env.repo).unwrap();
        assert_eq!(
            listed(&env, "repo")["location"],
            serde_json::json!({"path": root.display().to_string(), "kind": "repository"})
        );
    }

    #[test]
    fn when_they_are_listed_then_the_folder_workspaces_line_names_its_folder() {
        let env = setup();
        let folder = orcnotes_core::detect::canonical(&env.outside()).unwrap();
        let text = env.ok(&["workspace", "list"]).stdout;
        let line = text.lines().find(|line| line.starts_with("q ")).unwrap();
        assert!(line.contains(&folder.display().to_string()), "{line}");
    }

    #[test]
    fn when_they_are_listed_then_the_repository_workspaces_line_names_its_root() {
        let env = setup();
        let root = orcnotes_core::detect::canonical(&env.repo).unwrap();
        let text = env.ok(&["workspace", "list"]).stdout;
        let line = text.lines().find(|line| line.starts_with("repo ")).unwrap();
        assert!(line.contains(&root.display().to_string()), "{line}");
    }
}

#[test]
fn given_a_folder_workspace_when_its_reference_is_shown_then_its_line_names_its_folder() {
    let env = Env::new();
    run_ok(&env, &env.outside(), &["init", "--workspace", "q"]);
    let folder = orcnotes_core::detect::canonical(&env.outside()).unwrap();

    let text = env.ok(&["show", "orcnotes://q"]).stdout;

    let first = text.lines().next().unwrap();
    assert!(first.contains(&folder.display().to_string()), "{first}");
}

/// Two locations from one sender for one workspace, the second moving it
/// from a folder to a repository (review L3 of PR #122): the copy keeps the
/// second.
#[test]
fn given_two_locations_from_one_machine_when_b_applies_them_then_its_copy_holds_the_second() {
    let (_service, _a, uid, ops) = machine_a();
    let first = ops
        .iter()
        .find(|op| match &op.envelope.operation {
            Operation::WorkspaceLocate(body) => body.args.workspace.was == "q",
            _ => false,
        })
        .unwrap()
        .clone();
    let mut second = first.clone();
    second.seq = ops.len() as i64 + 1;
    second.envelope.op = "0193a1b2-0000-7000-8000-0000000000f2".to_owned();
    second.envelope.machine_seq += 1000;
    if let Operation::WorkspaceLocate(body) = &mut second.envelope.operation {
        body.args.path = "/home/someone/code/q".to_owned();
        body.args.kind = LocationKind::Repository;
    }
    let mut all = ops.clone();
    all.push(second);
    let b = Env::new();
    b.ok(&["init"]);

    copies::apply(&b.data, B, &all).unwrap();

    assert_eq!(
        location_in(&copies::copy_dir(&b.data, &uid), "q"),
        Some(Location {
            path: "/home/someone/code/q".to_owned(),
            kind: LocationKind::Repository,
        })
    );
}

// Utilities ----------------------------------------------------------------

/// A machine added and connected, sharing its workspaces: its ID.
fn connect(service: &SyncService, env: &Env, name: &str) -> String {
    let (uid, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    uid
}

/// Runs the CLI in `dir`, requiring success.
fn run_ok(env: &Env, dir: &Path, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run_with(dir, &all, &[]);
    assert_eq!(
        run.code, 0,
        "orcnotes {all:?} failed: {}{}",
        run.stdout, run.stderr
    );
    run.json()
}

/// Starts the session `name` in the workspace `q` from `dir`.
fn start_in(env: &Env, dir: &Path, name: &str) {
    run_ok(
        env,
        dir,
        &[
            "--workspace",
            "q",
            "session",
            "start",
            name,
            "--harness",
            "claude-code",
        ],
    );
}

/// A new folder outside any repository, other than [`Env::outside`], by
/// its canonical path.
fn another_folder(env: &Env, name: &str) -> PathBuf {
    let dir = env.root.path().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    orcnotes_core::detect::canonical(&dir).unwrap()
}

fn folder(path: &Path) -> Location {
    Location {
        path: path.to_string_lossy().into_owned(),
        kind: LocationKind::Folder,
    }
}

/// The location of the workspace `name` in the database in `dir`.
fn location_in(dir: &Path, name: &str) -> Option<Location> {
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store
        .read(|tx| {
            let found = workspace::find_by_name(tx, name)?;
            workspace::location(tx, &found)
        })
        .unwrap()
}

/// Every operation in `env`'s outbox, in order.
fn outbox(env: &Env) -> Vec<Envelope> {
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    store.read(orcnotes_core::sync::outbox::all).unwrap()
}

/// The locations `envelopes` send, in order.
fn located(envelopes: &[Envelope]) -> Vec<Location> {
    envelopes
        .iter()
        .filter_map(|envelope| match &envelope.operation {
            Operation::WorkspaceLocate(body) => Some(Location {
                path: body.args.path.clone(),
                kind: body.args.kind,
            }),
            _ => None,
        })
        .collect()
}

/// `envelopes` numbered from 1 in order, as the service would relay them.
fn relayed(envelopes: &[Envelope]) -> Vec<Relayed> {
    envelopes
        .iter()
        .enumerate()
        .map(|(index, envelope)| Relayed {
            seq: index as i64 + 1,
            received_at: "2026-12-04T10:00:00.000Z".to_owned(),
            envelope: envelope.clone(),
        })
        .collect()
}
