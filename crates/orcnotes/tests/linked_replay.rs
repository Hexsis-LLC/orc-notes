//! Replaying a linked workspace in the service's order (sync-service
//! FR-019, NFR-005; ADR 0028), through the in-process sync service: the
//! mac, whose workspace `repo` is, with the session s1; and the pc, a
//! checkout of the same repository that links it, with the session p1.
//!
//! A machine applies its own write at once, as an unconfirmed operation,
//! keeping an undo log of it. When an operation arrives that the service
//! ordered before own operations already applied, the machine rewinds them,
//! applies it, and applies them again on top, all in one transaction with
//! the cursor. Holds are facts the writer recorded, never judged again.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

const ORIGIN: &str = "git@github.com:Acme/App.git";

fn set_origin(env: &Env) {
    std::fs::write(
        env.repo.join(".git/config"),
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {ORIGIN}\n"),
    )
    .unwrap();
}

fn connect(env: &Env, service: &SyncService, token: &str) {
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        token,
        "--share-workspaces",
    ]);
}

/// The mac, with the workspace `repo`, its session s1 and the entry e1;
/// and the pc, linked to it, with its session p1; both caught up.
fn setup() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mac = Env::new();
    set_origin(&mac);
    mac.ok(&["init"]);
    mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    mac.ack_pending("s1");
    mac.write(&[
        "entry",
        "add",
        "Ship the parser",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    connect(&mac, &service, &token);
    mac.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("pc");
    let pc = Env::new();
    set_origin(&pc);
    connect(&pc, &service, &token);
    pc.ok(&["sync", "now"]);
    pc.ok(&[
        "workspace",
        "link",
        "repo",
        "--reason",
        "Work on the parser from the pc too.",
    ]);
    pc.ok(&["session", "start", "p1", "--harness", "codex"]);
    pc.ack_pending("p1");
    pc.ok(&["sync", "now"]);
    mac.ok(&["sync", "now"]);
    (service, mac, pc)
}

/// Runs a write in `session` with `--json`, requiring success.
fn write_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()
}

/// Writes `lines` log lines in `session`, `prefix` and a number each,
/// queued rather than sent one by one: `env`'s last send is marked failed
/// just now, every 100 lines, so each write skips the network for its 30
/// seconds, as an offline machine's does. Sent one a write, hundreds of
/// writes go past the 20 requests a second the service lets each machine
/// make, and it refuses them with `RATE_LIMITED` (#213).
fn log_queued(env: &Env, session: &str, prefix: &str, lines: usize) {
    for number in 0..lines {
        if number % 100 == 0 {
            env.sql(&format!(
                "INSERT INTO sync_state (key, value) VALUES ('{}', '{}')
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                orcnotes_core::sync::outbox::SEND_FAILED_KEY,
                orcnotes_core::clock::now()
            ));
        }
        write_in(env, session, &["log", "add", &format!("{prefix} {number}")]);
    }
}

fn add_entry(env: &Env, session: &str, title: &str) {
    write_in(
        env,
        session,
        &[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
}

fn connection(env: &Env) -> rusqlite::Connection {
    rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap()
}

fn one<T: rusqlite::types::FromSql>(env: &Env, sql: &str) -> T {
    connection(env)
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

/// The ID of `env`'s latest operation in its outbox.
fn last_op(env: &Env) -> String {
    one(env, "SELECT op FROM sync_outbox ORDER BY id DESC LIMIT 1")
}

/// The state `env` logs the operation `op` as applied with, and its `seq`.
fn applied(env: &Env, op: &str) -> (String, Option<i64>) {
    connection(env)
        .query_row(
            "SELECT state, seq FROM sync_applied WHERE op = ?1",
            [op],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap_or_else(|_| panic!("{op} isn't logged"))
}

fn undo_logs(env: &Env, op: &str) -> i64 {
    connection(env)
        .query_row(
            "SELECT COUNT(*) FROM sync_undo WHERE op = ?1",
            [op],
            |row| row.get(0),
        )
        .unwrap()
}

/// Every entry of the workspace, by global ID, with its number, title,
/// status, and session's global ID, sorted: what two machines hold alike,
/// local IDs aside.
fn entries(env: &Env) -> Vec<(String, i64, String, String, String)> {
    let conn = connection(env);
    let mut stmt = conn
        .prepare(
            "SELECT e.gid, e.number, e.title, st.name, s.gid FROM entries e
               JOIN statuses st ON st.id = e.status_id
               JOIN sessions s ON s.id = e.session_id
              ORDER BY e.gid",
        )
        .unwrap();
    stmt.query_map([], |row| {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
        ))
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

/// The local row ID of the entry titled `title`.
fn row_of(env: &Env, title: &str) -> i64 {
    connection(env)
        .query_row("SELECT id FROM entries WHERE title = ?1", [title], |row| {
            row.get(0)
        })
        .unwrap()
}

fn cursor(env: &Env) -> i64 {
    one(
        env,
        "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = 'cursor'",
    )
}

mod given_the_pcs_own_write_to_the_linked_workspace {
    use super::*;

    mod when_it_writes {
        use super::*;

        fn act() -> (SyncService, Env, String) {
            let (service, _mac, pc) = setup();
            add_entry(&pc, "p1", "From the pc");
            let op = last_op(&pc);
            (service, pc, op)
        }

        #[test]
        fn then_its_operation_is_logged_unconfirmed_with_no_seq() {
            let (_service, pc, op) = act();

            assert_eq!(applied(&pc, &op), ("unconfirmed".to_owned(), None));
        }

        #[test]
        fn then_it_keeps_an_undo_log_of_it() {
            let (_service, pc, op) = act();

            assert_eq!(undo_logs(&pc, &op), 1);
        }
    }

    mod when_it_syncs_with_nothing_ordered_before_it {
        use super::*;

        fn act() -> (SyncService, Env, String) {
            let (service, _mac, pc) = setup();
            add_entry(&pc, "p1", "From the pc");
            let op = last_op(&pc);
            pc.ok(&["sync", "now"]);
            (service, pc, op)
        }

        #[test]
        fn then_its_operation_is_confirmed_with_the_seq_the_service_gave_it() {
            let (_service, pc, op) = act();
            let seq: i64 = connection(&pc)
                .query_row("SELECT seq FROM sync_outbox WHERE op = ?1", [&op], |row| {
                    row.get(0)
                })
                .unwrap();

            assert_eq!(applied(&pc, &op), ("applied".to_owned(), Some(seq)));
        }

        #[test]
        fn then_its_undo_log_is_dropped() {
            let (_service, pc, op) = act();

            assert_eq!(undo_logs(&pc, &op), 0);
        }
    }
}

mod given_the_mac_wrote_first_and_the_pc_wrote_before_catching_up {
    use super::*;

    mod when_the_pc_syncs {
        use super::*;

        fn act() -> (SyncService, Env, Env, String) {
            let (service, mac, pc) = setup();
            add_entry(&mac, "s1", "From the mac");
            mac.ok(&["sync", "now"]);
            add_entry(&pc, "p1", "From the pc");
            let op = last_op(&pc);
            pc.ok(&["sync", "now"]);
            (service, mac, pc, op)
        }

        #[test]
        fn then_the_pc_holds_the_macs_entry() {
            let (_service, _mac, pc, _op) = act();

            assert_eq!(
                one::<i64>(
                    &pc,
                    "SELECT COUNT(*) FROM entries WHERE title = 'From the mac'"
                ),
                1
            );
        }

        #[test]
        fn then_the_pcs_entry_is_applied_again_after_the_macs() {
            let (_service, _mac, pc, _op) = act();

            assert!(row_of(&pc, "From the pc") > row_of(&pc, "From the mac"));
        }

        #[test]
        fn then_the_pcs_operation_is_confirmed() {
            let (_service, _mac, pc, op) = act();

            assert_eq!(applied(&pc, &op).0, "applied");
        }

        #[test]
        fn then_no_undo_log_is_left() {
            let (_service, _mac, pc, _op) = act();

            assert_eq!(one::<i64>(&pc, "SELECT COUNT(*) FROM sync_undo"), 0);
        }

        #[test]
        fn then_both_machines_hold_the_same_entries_once_the_mac_syncs() {
            let (_service, mac, pc, _op) = act();
            mac.ok(&["sync", "now"]);

            assert_eq!(entries(&mac), entries(&pc));
        }
    }

    mod when_the_pc_wrote_twice_and_syncs {
        use super::*;

        fn act() -> (SyncService, Env, Env) {
            let (service, mac, pc) = setup();
            add_entry(&mac, "s1", "From the mac");
            mac.ok(&["sync", "now"]);
            add_entry(&pc, "p1", "First from the pc");
            write_in(&pc, "p1", &["log", "add", "Parsed the first file."]);
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            (service, mac, pc)
        }

        #[test]
        fn then_both_machines_hold_the_same_entries() {
            let (_service, mac, pc) = act();

            assert_eq!(entries(&mac), entries(&pc));
        }

        #[test]
        fn then_the_pc_holds_its_log_line_once() {
            let (_service, _mac, pc) = act();

            assert_eq!(
                one::<i64>(
                    &pc,
                    "SELECT COUNT(*) FROM log_lines WHERE text = 'Parsed the first file.'"
                ),
                1
            );
        }

        #[test]
        fn then_every_operation_of_the_pc_is_confirmed() {
            let (_service, _mac, pc) = act();

            assert_eq!(
                one::<i64>(
                    &pc,
                    "SELECT COUNT(*) FROM sync_applied WHERE state = 'unconfirmed'"
                ),
                0
            );
        }
    }
}

/// The command `run`'s refusal advises, from `starting`, as its words,
/// `<why>` filled in: what an agent following it runs.
fn advised(run: &support::Run, starting: &str) -> Vec<String> {
    let message = run.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let at = message
        .find(&format!("`{starting}"))
        .unwrap_or_else(|| panic!("no `{starting}` advised in: {message}"));
    let rest = &message[at + 1..];
    let command = rest[..rest.find('`').unwrap()].replace("<why>", "The undo log is mended.");
    let mut words = vec![String::new()];
    let mut quoted = false;
    for c in command.chars() {
        match c {
            '\'' => quoted = !quoted,
            ' ' if !quoted => words.push(String::new()),
            c => words.last_mut().unwrap().push(c),
        }
    }
    words.into_iter().skip(1).collect()
}

/// How many sessions named `name` the pc's copies of other machines hold.
fn in_copies(env: &Env, name: &str) -> i64 {
    let mut found = 0;
    for entry in std::fs::read_dir(env.data.join("sync").join("machines")).unwrap() {
        let db = entry.unwrap().path().join("orcnotes.db");
        if db.exists() {
            found += rusqlite::Connection::open(db)
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM sessions WHERE name = ?1",
                    [name],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap();
        }
    }
    found
}

/// A rewind that can't be made stops the workspace's sync here, rather
/// than dropping the arrival or applying it on top (sync-service FR-019,
/// AC-045; orchestrator's answer on PR #210).
mod given_a_broken_undo_log_of_the_pcs_write {
    use super::*;

    /// The mac's entry, ordered before the pc's, meets the pc's own entry,
    /// whose undo log can't be read: the mac's operation, and the pc's
    /// undo log as it was.
    fn stopped() -> (SyncService, Env, Env, String, String, i64, support::Run) {
        let (service, mac, pc) = setup();
        add_entry(&mac, "s1", "From the mac");
        let theirs = last_op(&mac);
        mac.ok(&["sync", "now"]);
        add_entry(&pc, "p1", "From the pc");
        let undo: String = one(&pc, "SELECT undo FROM sync_undo");
        pc.sql("UPDATE sync_undo SET undo = 'not an undo log'");
        let before = cursor(&pc);
        let run = pc.run(&["--json", "sync", "now"]);
        (service, mac, pc, theirs, undo, before, run)
    }

    mod when_the_pc_syncs_after_the_macs_earlier_write {
        use super::*;

        #[test]
        fn then_the_sync_succeeds() {
            let (_service, _mac, _pc, _theirs, _undo, _before, run) = stopped();

            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_macs_operation_isnt_logged_as_applied_here() {
            let (_service, _mac, pc, theirs, _undo, _before, _run) = stopped();

            assert_eq!(
                connection(&pc)
                    .query_row(
                        "SELECT COUNT(*) FROM sync_applied WHERE op = ?1",
                        [&theirs],
                        |row| row.get::<_, i64>(0),
                    )
                    .unwrap(),
                0
            );
        }

        #[test]
        fn then_the_pcs_entry_is_still_there() {
            let (_service, _mac, pc, _theirs, _undo, _before, _run) = stopped();

            assert_eq!(
                one::<i64>(
                    &pc,
                    "SELECT COUNT(*) FROM entries WHERE title = 'From the pc'"
                ),
                1
            );
        }

        #[test]
        fn then_the_cursor_moves_past_the_macs_operation() {
            let (_service, _mac, pc, _theirs, _undo, before, _run) = stopped();

            assert!(cursor(&pc) > before);
        }

        #[test]
        fn then_a_write_to_the_workspace_is_refused_with_sync_workspace_stopped() {
            let (_service, _mac, pc, _theirs, _undo, _before, _run) = stopped();

            let refused = pc.run(&[
                "--json",
                "--session",
                "p1",
                "entry",
                "add",
                "Another from the pc",
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);

            assert_eq!(
                refused.json()["error"]["code"],
                "SYNC_WORKSPACE_STOPPED",
                "{}",
                refused.stdout
            );
        }

        #[test]
        fn then_sync_status_shows_the_workspace_stopped_with_the_command_that_recovers_it() {
            let (_service, _mac, pc, _theirs, _undo, _before, _run) = stopped();

            let status = pc.json(&["sync", "status"]);

            let stopped = &status["data"]["stopped_workspaces"][0];
            assert_eq!(
                (
                    stopped["workspace"].as_str(),
                    stopped["command"]
                        .as_str()
                        .is_some_and(|command| command.starts_with("orcnotes sync rebuild repo "))
                ),
                (Some("repo"), true),
                "{status}"
            );
        }

        #[test]
        fn then_another_workspace_goes_on_syncing() {
            let (_service, mac, pc, _theirs, _undo, _before, _run) = stopped();
            let other = mac.root.path().join("elsewhere").join("other");
            std::fs::create_dir_all(other.join(".git")).unwrap();
            mac.run_with(&other, &["init"], &[]);
            mac.run_with(
                &other,
                &["session", "start", "o1", "--harness", "claude-code"],
                &[],
            );
            mac.ok(&["sync", "now"]);

            pc.ok(&["sync", "now"]);

            assert_eq!(in_copies(&pc, "o1"), 1);
        }
    }

    mod when_the_undo_log_is_mended_and_the_pc_follows_the_refusals_advice {
        use super::*;

        fn act() -> (SyncService, Env, Env, support::Run) {
            let (service, mac, pc, _theirs, undo, _before, _run) = stopped();
            let refused = pc.run(&[
                "--json",
                "--session",
                "p1",
                "entry",
                "add",
                "Another from the pc",
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);
            connection(&pc)
                .execute("UPDATE sync_undo SET undo = ?1", [&undo])
                .unwrap();
            let command = advised(&refused, "orcnotes sync rebuild");
            let mut args = vec!["--json"];
            args.extend(command.iter().map(String::as_str));
            let run = pc.run(&args);
            (service, mac, pc, run)
        }

        #[test]
        fn then_the_rebuild_succeeds() {
            let (_service, _mac, _pc, run) = act();

            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_macs_entry_is_on_the_pc() {
            let (_service, _mac, pc, _run) = act();

            assert_eq!(
                one::<i64>(
                    &pc,
                    "SELECT COUNT(*) FROM entries WHERE title = 'From the mac'"
                ),
                1
            );
        }

        #[test]
        fn then_sync_status_shows_no_workspace_stopped() {
            let (_service, _mac, pc, _run) = act();

            let status = pc.json(&["sync", "status"]);

            assert_eq!(status["data"]["stopped_workspaces"], serde_json::json!([]));
        }

        #[test]
        fn then_the_pcs_later_write_reaches_the_mac() {
            let (_service, mac, pc, _run) = act();
            add_entry(&pc, "p1", "Later from the pc");
            pc.ok(&["sync", "now"]);

            mac.ok(&["sync", "now"]);

            assert_eq!(
                one::<i64>(
                    &mac,
                    "SELECT COUNT(*) FROM entries WHERE title IN ('From the pc', 'Later from the pc')"
                ),
                2
            );
        }

        #[test]
        fn then_both_machines_hold_the_same_entries() {
            let (_service, mac, pc, _run) = act();
            pc.ok(&["sync", "now"]);

            mac.ok(&["sync", "now"]);

            assert_eq!(entries(&pc), entries(&mac));
        }
    }

    /// The stopped workspace with its undo log mended, and the `sync
    /// rebuild` that a refused write advises, its arguments with `--json`.
    fn mended() -> (SyncService, Env, Env, Vec<String>) {
        let (service, mac, pc, _theirs, undo, _before, _run) = stopped();
        let refused = pc.run(&[
            "--json",
            "--session",
            "p1",
            "entry",
            "add",
            "Another from the pc",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        connection(&pc)
            .execute("UPDATE sync_undo SET undo = ?1", [&undo])
            .unwrap();
        let mut args = vec!["--json".to_owned()];
        args.extend(advised(&refused, "orcnotes sync rebuild"));
        (service, mac, pc, args)
    }

    fn refused_write(pc: &Env) -> support::Run {
        pc.run(&[
            "--json",
            "--session",
            "p1",
            "entry",
            "add",
            "Written during the rebuild",
            "--workflow",
            "work",
            "--status",
            "todo",
        ])
    }

    fn stopped_workspaces(pc: &Env) -> Value {
        pc.json(&["sync", "status"])["data"]["stopped_workspaces"].clone()
    }

    /// Review round 2 of PR #210, H: the rebuild can't reach the service, so
    /// it fails before it has caught the workspace up.
    mod when_the_undo_log_is_mended_and_the_rebuild_fails_to_reach_the_service {
        use super::*;

        fn act() -> (Env, support::Run) {
            let (mut service, _mac, pc, args) = mended();
            service.stop();
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let run = pc.run(&args);
            (pc, run)
        }

        #[test]
        fn then_the_rebuild_fails() {
            let (_pc, run) = act();

            assert_ne!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_sync_status_still_shows_the_workspace_stopped() {
            let (pc, _run) = act();

            let stopped = stopped_workspaces(&pc);

            assert_eq!(stopped[0]["workspace"], "repo", "{stopped}");
        }

        #[test]
        fn then_a_write_to_the_workspace_is_still_refused_with_sync_workspace_stopped() {
            let (pc, _run) = act();

            let refused = refused_write(&pc);

            assert_eq!(
                refused.json()["error"]["code"],
                "SYNC_WORKSPACE_STOPPED",
                "{}",
                refused.stdout
            );
        }
    }

    /// Review round 2 of PR #210, H: another command runs while the
    /// rebuild, which has the service's answer, waits for the workspace,
    /// another applier holding it.
    mod when_another_command_runs_while_the_rebuild_waits_for_the_workspace {
        use super::*;

        /// The pc's write and its `sync status` while the rebuild waits,
        /// and the rebuild once it has the workspace.
        fn act() -> (SyncService, Env, Env, support::Run, Value, support::Run) {
            let (service, mac, pc, args) = mended();
            let lock_dir = pc.data.join("sync").join("linked");
            std::fs::create_dir_all(&lock_dir).unwrap();
            let lock = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(lock_dir.join("apply.lock"))
                .unwrap();
            lock.lock().unwrap();
            let seen = || -> Option<String> {
                rusqlite::Connection::open(service.database())
                    .unwrap()
                    .query_row(
                        "SELECT last_seen_at FROM machines WHERE name = 'pc'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap()
            };
            let before = seen();
            let (write, stopped, rebuilt) = std::thread::scope(|scope| {
                let rebuilding = scope.spawn(|| {
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    pc.run(&args)
                });
                let waited = std::time::Instant::now();
                while seen() == before {
                    assert!(
                        waited.elapsed() < std::time::Duration::from_secs(30),
                        "the rebuild never asked the service"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                let write = refused_write(&pc);
                let stopped = stopped_workspaces(&pc);
                lock.unlock().unwrap();
                (write, stopped, rebuilding.join().unwrap())
            });
            (service, mac, pc, write, stopped, rebuilt)
        }

        #[test]
        fn then_the_write_is_refused_with_sync_workspace_stopped() {
            let (_service, _mac, _pc, write, _stopped, _rebuilt) = act();

            assert_eq!(
                write.json()["error"]["code"],
                "SYNC_WORKSPACE_STOPPED",
                "{}",
                write.stdout
            );
        }

        #[test]
        fn then_sync_status_still_shows_the_workspace_stopped() {
            let (_service, _mac, _pc, _write, stopped, _rebuilt) = act();

            assert_eq!(stopped[0]["workspace"], "repo", "{stopped}");
        }

        #[test]
        fn then_the_rebuild_succeeds_once_it_has_the_workspace() {
            let (_service, _mac, _pc, _write, _stopped, rebuilt) = act();

            assert_eq!(rebuilt.code, 0, "{}{}", rebuilt.stdout, rebuilt.stderr);
        }

        #[test]
        fn then_both_machines_hold_the_same_entries() {
            let (_service, mac, pc, _write, _stopped, _rebuilt) = act();
            pc.ok(&["sync", "now"]);

            mac.ok(&["sync", "now"]);

            assert_eq!(entries(&pc), entries(&mac));
        }
    }

    mod when_the_pc_rebuilds_a_workspace_whose_sync_hasnt_stopped {
        use super::*;

        #[test]
        fn then_it_is_refused_with_no_change() {
            let (_service, _mac, pc) = setup();

            let run = pc.run(&[
                "--json",
                "sync",
                "rebuild",
                "repo",
                "--reason",
                "Just in case.",
            ]);

            assert_eq!(run.json()["error"]["code"], "NO_CHANGE", "{}", run.stdout);
        }
    }
}

/// Review round 2 of PR #209, L: an operation of the mac's in the linked
/// workspace that this build can't read.
mod given_an_unreadable_operation_of_the_linked_workspace {
    use super::*;

    fn act() -> (SyncService, Env, Env) {
        let (service, mac, pc) = setup();
        service.execute(
            "INSERT INTO operations
               (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
             SELECT '0193a1b2-0000-7000-8000-00000000ffff', machine_id, 100000, workspace,
                    'entry.teleport',
                    json_set(envelope, '$.op', '0193a1b2-0000-7000-8000-00000000ffff',
                             '$.machine_seq', 100000, '$.kind', 'entry.teleport'),
                    100, received_at
               FROM operations
              WHERE workspace IS NOT NULL
                AND machine_id = (SELECT id FROM machines WHERE name = 'mac')
              ORDER BY seq DESC LIMIT 1;",
        );
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_the_pc_syncs_then_sync_status_shows_the_workspace_stopped() {
        let (_service, _mac, pc) = act();

        let status = pc.json(&["sync", "status"]);

        assert_eq!(
            status["data"]["stopped_workspaces"][0]["workspace"], "repo",
            "{status}"
        );
    }

    #[test]
    fn when_the_pc_syncs_then_a_write_to_the_workspace_is_refused_with_sync_workspace_stopped() {
        let (_service, _mac, pc) = act();

        let refused = pc.run(&[
            "--json",
            "--session",
            "p1",
            "entry",
            "add",
            "After the teleport",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        assert_eq!(
            refused.json()["error"]["code"],
            "SYNC_WORKSPACE_STOPPED",
            "{}",
            refused.stdout
        );
    }
}

/// A row outside the pc's rewound operations that names a row they take
/// back is set aside and put back by its global ID (sync-service FR-019,
/// AC-045; review of PR #210, M1).
mod given_a_global_instruction_added_in_a_session_the_pc_started_offline {
    use super::*;

    /// The pc's `session start p2`, rewound, takes p2's row back, which the
    /// global instruction's history, written in p2 by an operation of no
    /// workspace and never rewound, still names.
    fn started_offline(mac_first: &[&str]) -> (SyncService, Env, Env, String, support::Run) {
        let (service, mac, mut pc) = setup();
        pc.settle_first_checkpoints = false;
        mac.ok(mac_first);
        let theirs = last_op(&mac);
        mac.ok(&["sync", "now"]);
        pc.ok(&["session", "start", "p2", "--harness", "codex"]);
        pc.ack_pending("p2");
        pc.ok(&[
            "--session",
            "p2",
            "instructions",
            "add",
            "Read the plan first.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        let run = pc.run(&["--json", "sync", "now"]);
        (service, mac, pc, theirs, run)
    }

    /// How many of the global instruction's history rows name the pc's
    /// session `name`.
    fn added_in(env: &Env, name: &str) -> i64 {
        connection(env)
            .query_row(
                "SELECT COUNT(*) FROM instruction_events e
                   JOIN sessions s ON s.id = e.session_id
                   JOIN instructions i ON i.id = e.instruction_id
                  WHERE s.name = ?1 AND i.text = 'Read the plan first.'",
                [name],
                |row| row.get(0),
            )
            .unwrap()
    }

    mod when_the_pc_syncs_after_the_macs_earlier_write {
        use super::*;

        fn act() -> (SyncService, Env, Env, String, support::Run) {
            started_offline(&[
                "--session",
                "s1",
                "entry",
                "add",
                "From the mac",
                "--workflow",
                "work",
                "--status",
                "todo",
            ])
        }

        #[test]
        fn then_the_sync_succeeds() {
            let (_service, _mac, _pc, _theirs, run) = act();

            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_macs_operation_is_applied_on_the_pc() {
            let (_service, _mac, pc, theirs, _run) = act();

            assert_eq!(applied(&pc, &theirs).0, "applied");
        }

        #[test]
        fn then_the_pc_keeps_its_session() {
            let (_service, _mac, pc, _theirs, _run) = act();

            assert_eq!(
                one::<i64>(&pc, "SELECT COUNT(*) FROM sessions WHERE name = 'p2'"),
                1
            );
        }

        #[test]
        fn then_the_instructions_history_still_names_the_pcs_session() {
            let (_service, _mac, pc, _theirs, _run) = act();

            assert_eq!(added_in(&pc, "p2"), 1);
        }

        #[test]
        fn then_the_pc_goes_on_receiving_the_macs_later_writes() {
            let (_service, mac, pc, _theirs, _run) = act();
            add_entry(&mac, "s1", "Later from the mac");
            mac.ok(&["sync", "now"]);
            pc.ok(&["sync", "now"]);

            assert_eq!(
                one::<i64>(
                    &pc,
                    "SELECT COUNT(*) FROM entries WHERE title = 'Later from the mac'"
                ),
                1
            );
        }
    }

    /// The mac's session takes the row ID p2 had while p2 is rewound.
    mod when_the_macs_earlier_write_starts_a_session_and_the_pc_syncs {
        use super::*;

        fn act() -> (SyncService, Env, Env, String, support::Run) {
            started_offline(&["session", "start", "s2", "--harness", "claude-code"])
        }

        #[test]
        fn then_the_sync_succeeds() {
            let (_service, _mac, _pc, _theirs, run) = act();

            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_instructions_history_still_names_the_pcs_session() {
            let (_service, _mac, pc, _theirs, _run) = act();

            assert_eq!(added_in(&pc, "p2"), 1);
        }
    }
}

mod given_the_pcs_write_sent_in_parts {
    use super::*;

    /// Every entry's title and body length, sorted.
    fn bodies(env: &Env) -> Vec<(String, i64)> {
        let conn = connection(env);
        let mut stmt = conn
            .prepare("SELECT title, length(body) FROM entries ORDER BY title")
            .unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// The `seq` the service gave the last part of the operation `op`.
    fn last_part_seq(env: &Env, op: &str) -> i64 {
        connection(env)
            .query_row(
                "SELECT seq FROM sync_outbox
                  WHERE kind = 'operation.part'
                    AND json_extract(envelope, '$.body.of') = ?1
                  ORDER BY machine_seq DESC LIMIT 1",
                [op],
                |row| row.get(0),
            )
            .unwrap()
    }

    mod when_the_pc_syncs_after_the_macs_earlier_write {
        use super::*;

        const BIG: usize = 300 * 1024;

        fn act() -> (SyncService, Env, Env, String) {
            let (service, mac, pc) = setup();
            add_entry(&mac, "s1", "From the mac");
            mac.ok(&["sync", "now"]);
            let path = pc.root.path().join("big.md");
            std::fs::write(&path, "x".repeat(BIG)).unwrap();
            write_in(
                &pc,
                "p1",
                &[
                    "entry",
                    "add",
                    "Big from the pc",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                    "--body-file",
                    path.to_str().unwrap(),
                ],
            );
            // The write went out at once, in parts, the first under its op ID.
            let op = one(
                &pc,
                "SELECT op FROM sync_applied WHERE kind = 'entry.add' ORDER BY id DESC LIMIT 1",
            );
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            (service, mac, pc, op)
        }

        #[test]
        fn then_the_pc_holds_its_entry_with_the_whole_body() {
            let (_service, _mac, pc, _op) = act();

            assert_eq!(
                one::<i64>(
                    &pc,
                    "SELECT length(body) FROM entries WHERE title = 'Big from the pc'"
                ),
                BIG as i64
            );
        }

        #[test]
        fn then_both_machines_hold_the_same_entries_and_bodies() {
            let (_service, mac, pc, _op) = act();

            assert_eq!((entries(&mac), bodies(&mac)), (entries(&pc), bodies(&pc)));
        }

        #[test]
        fn then_the_pcs_operation_is_confirmed_at_its_last_parts_seq() {
            let (_service, _mac, pc, op) = act();
            let seq = last_part_seq(&pc, &op);

            assert_eq!(applied(&pc, &op), ("applied".to_owned(), Some(seq)));
        }
    }
}

mod given_more_of_the_macs_writes_than_one_transaction_applies {
    use super::*;

    /// More than the 50 operations one transaction of a catch-up applies,
    /// so the pc commits partway, its own write applied again on top.
    const MANY: usize = 60;

    mod when_the_pc_wrote_before_catching_up_and_syncs {
        use super::*;

        fn act() -> (SyncService, Env, Env) {
            let (service, mac, pc) = setup();
            mac.relax_context_check();
            for number in 0..MANY {
                add_entry(&mac, "s1", &format!("From the mac {number}"));
            }
            mac.ok(&["sync", "now"]);
            add_entry(&pc, "p1", "From the pc");
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            (service, mac, pc)
        }

        #[test]
        fn then_both_machines_hold_the_same_entries() {
            let (_service, mac, pc) = act();

            assert_eq!(entries(&mac), entries(&pc));
        }

        #[test]
        fn then_the_pcs_entry_is_applied_again_after_every_one_of_the_macs() {
            let (_service, _mac, pc) = act();
            let last_of_the_macs: i64 = one(
                &pc,
                "SELECT MAX(id) FROM entries WHERE title LIKE 'From the mac %'",
            );

            assert!(row_of(&pc, "From the pc") > last_of_the_macs);
        }
    }
}

mod given_the_macs_writes_arriving_over_a_backlog_of_the_pcs_unconfirmed_ones {
    use super::*;

    /// More of the mac's operations than one page of a catch-up, and more of
    /// the pc's unconfirmed ones than one transaction applies.
    const ARRIVALS: usize = 500;
    const BACKLOG: usize = 300;

    /// The mac logs [`ARRIVALS`] lines and sends them; the pc then logs
    /// [`BACKLOG`] lines of its own, unsent and so unconfirmed, and catches
    /// up.
    fn act() -> orcnotes::copies::CaughtUp {
        let (_service, mac, pc) = setup();
        mac.relax_context_check();
        pc.relax_context_check();
        log_queued(&mac, "s1", "From the mac", ARRIVALS);
        mac.ok(&["sync", "now"]);
        log_queued(&pc, "p1", "From the pc", BACKLOG);
        let files = orcnotes_core::sync::settings::Files::in_dir(&pc.data);
        orcnotes::copies::catch_up(&files, orcnotes_sync_client::INTERACTIVE).unwrap()
    }

    mod when_the_pc_catches_up {
        use super::*;

        /// Each transaction takes at least as many arrivals as the
        /// operations it rewound, so what it applies again stays in
        /// proportion (review round 2 of PR #210, M).
        #[test]
        fn then_it_replays_at_most_three_times_the_arrivals_and_its_backlog() {
            let caught = act();

            assert!(
                caught.replays <= 3 * (ARRIVALS + BACKLOG),
                "{} replays",
                caught.replays
            );
        }
    }
}

mod given_the_macs_lines_alternating_with_a_copys_over_the_pcs_backlog {
    use super::*;

    /// How many lines the mac and the box each log, in turn, so the pc
    /// receives twice as many arrivals, alternating between the workspace
    /// linked here and the box's, which the pc holds in a copy.
    const TURNS: usize = 40;
    const ARRIVALS: usize = 2 * TURNS;
    const BACKLOG: usize = 100;

    /// The mac and the box log [`TURNS`] lines each, in turn, each sent as
    /// it's written; the pc then logs [`BACKLOG`] lines of its own, unsent
    /// and so unconfirmed, and catches up.
    fn act() -> orcnotes::copies::CaughtUp {
        let (service, mac, pc) = setup();
        let (_, token) = service.add_machine("box");
        let boxed = Env::new();
        boxed.ok(&["init"]);
        boxed.ok(&["session", "start", "b1", "--harness", "codex"]);
        boxed.ack_pending("b1");
        connect(&boxed, &service, &token);
        boxed.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        for env in [&mac, &pc, &boxed] {
            env.relax_context_check();
        }
        for number in 0..TURNS {
            write_in(
                &mac,
                "s1",
                &["log", "add", &format!("From the mac {number}")],
            );
            write_in(
                &boxed,
                "b1",
                &["log", "add", &format!("From the box {number}")],
            );
        }
        log_queued(&pc, "p1", "From the pc", BACKLOG);
        let files = orcnotes_core::sync::settings::Files::in_dir(&pc.data);
        orcnotes::copies::catch_up(&files, orcnotes_sync_client::INTERACTIVE).unwrap()
    }

    mod when_the_pc_catches_up {
        use super::*;

        /// An operation applied into a copy whose lock is free commits
        /// nothing first, so the next arrival here doesn't rewind the
        /// backlog again (round 3 of PR #210's review, M).
        #[test]
        fn then_it_replays_at_most_three_times_the_arrivals_and_its_backlog() {
            let caught = act();

            assert!(
                caught.replays <= 3 * (ARRIVALS + BACKLOG),
                "{} replays",
                caught.replays
            );
        }
    }
}

mod given_the_macs_entry_and_then_a_line_of_a_workspace_the_pc_holds_in_a_copy {
    use super::*;

    /// Whether the pc's own database held the mac's entry while the box's
    /// line, after it, waited for the pc's copy of the box: the mac adds an
    /// entry to the workspace linked here, the box then logs a line in its
    /// own, and the pc syncs while the copy's `apply.lock` is held.
    fn act() -> bool {
        let (service, mac, pc) = setup();
        let (_, token) = service.add_machine("box");
        let boxed = Env::new();
        boxed.ok(&["init"]);
        boxed.ok(&["session", "start", "b1", "--harness", "codex"]);
        boxed.ack_pending("b1");
        connect(&boxed, &service, &token);
        boxed.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        add_entry(&mac, "s1", "From the mac");
        mac.ok(&["sync", "now"]);
        write_in(&boxed, "b1", &["log", "add", "From the box"]);
        boxed.ok(&["sync", "now"]);
        let box_id: String = serde_json::from_str::<Value>(
            &std::fs::read_to_string(boxed.data.join("sync.json")).unwrap(),
        )
        .unwrap()["connection"]["machine"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(
                pc.data
                    .join("sync")
                    .join("machines")
                    .join(box_id)
                    .join("apply.lock"),
            )
            .unwrap();
        lock.lock().unwrap();
        std::thread::scope(|scope| {
            let syncing = scope.spawn(|| pc.run(&["sync", "now"]));
            let waited = std::time::Instant::now();
            let mut held = false;
            while !held && waited.elapsed() < std::time::Duration::from_secs(20) {
                held = connection(&pc)
                    .query_row(
                        "SELECT COUNT(*) FROM entries WHERE title = 'From the mac'",
                        [],
                        |row| row.get::<_, i64>(0),
                    )
                    .unwrap()
                    == 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            lock.unlock().unwrap();
            syncing.join().unwrap();
            held
        })
    }

    mod when_the_pc_syncs {
        use super::*;

        /// What the catch-up applied here commits before an operation
        /// applies into a copy, so this database's write lock isn't held
        /// while it waits for the copy.
        #[test]
        fn then_its_database_holds_the_macs_entry_while_the_boxs_line_waits_for_the_copy() {
            assert!(act());
        }
    }
}

mod given_a_session_the_pcs_clock_finds_stale {
    use super::*;

    mod when_the_mac_starts_another_session_and_the_pc_syncs {
        use super::*;

        fn act() -> (SyncService, Env, String) {
            let (service, mac, pc) = setup();
            pc.sql(
                "UPDATE workspaces SET session_idle_after_secs = 3600;
                 UPDATE sessions SET last_activity_at = '2026-01-01T00:00:00Z' WHERE name = 's1';",
            );
            mac.ok(&["session", "start", "s2", "--harness", "claude-code"]);
            let op = last_op(&mac);
            mac.ok(&["sync", "now"]);
            pc.ok(&["sync", "now"]);
            (service, pc, op)
        }

        #[test]
        fn then_the_pc_applies_it() {
            let (_service, pc, op) = act();

            assert_eq!(applied(&pc, &op).0, "applied");
        }

        #[test]
        fn then_the_pc_holds_the_session() {
            let (_service, pc, _op) = act();

            assert_eq!(
                one::<i64>(&pc, "SELECT COUNT(*) FROM sessions WHERE name = 's2'"),
                1
            );
        }
    }
}

mod given_both_machines_move_the_entry_to_the_pcs_session {
    use super::*;

    mod when_the_pc_moved_it_before_catching_up_and_syncs {
        use super::*;

        fn act() -> (SyncService, Env, Env, String) {
            let (service, mac, pc) = setup();
            write_in(
                &mac,
                "s1",
                &[
                    "entry",
                    "move",
                    "e1",
                    "--to-session",
                    "p1",
                    "--reason",
                    "The pc works on it now.",
                ],
            );
            mac.ok(&["sync", "now"]);
            write_in(
                &pc,
                "p1",
                &[
                    "entry",
                    "move",
                    "e1",
                    "--to-session",
                    "p1",
                    "--reason",
                    "Taking the parser over.",
                ],
            );
            let op = last_op(&pc);
            pc.ok(&["sync", "now"]);
            (service, mac, pc, op)
        }

        #[test]
        fn then_the_pcs_move_is_logged_as_already_so() {
            let (_service, _mac, pc, op) = act();

            assert_eq!(applied(&pc, &op).0, "noop");
        }

        #[test]
        fn then_the_mac_logs_it_as_already_so_too() {
            let (_service, mac, _pc, op) = act();
            mac.ok(&["sync", "now"]);

            assert_eq!(applied(&mac, &op).0, "noop");
        }

        #[test]
        fn then_both_machines_hold_the_same_entries() {
            let (_service, mac, pc, _op) = act();
            mac.ok(&["sync", "now"]);

            assert_eq!(entries(&mac), entries(&pc));
        }
    }
}

mod given_the_instruction_an_ack_clears_is_no_longer_pending_on_the_pc {
    use super::*;

    mod when_the_macs_ack_arrives {
        use super::*;

        fn act() -> (SyncService, Env, String) {
            let (service, mac, pc) = setup();
            mac.ok(&[
                "--session",
                "s1",
                "instructions",
                "add",
                "Read the parser notes.",
                "--layer",
                "workspace",
                "--cadence",
                "every:1",
            ]);
            write_in(&mac, "s1", &["log", "add", "Read the grammar."]);
            mac.ok(&["sync", "now"]);
            pc.ok(&["sync", "now"]);
            pc.sql(
                "DELETE FROM pending_instructions
                  WHERE session_id = (SELECT id FROM sessions WHERE name = 's1')",
            );
            mac.ack_pending("s1");
            let op = last_op(&mac);
            mac.ok(&["sync", "now"]);
            pc.ok(&["sync", "now"]);
            (service, pc, op)
        }

        #[test]
        fn then_the_pc_logs_it_as_moot() {
            let (_service, pc, op) = act();

            assert_eq!(applied(&pc, &op).0, "moot");
        }
    }
}

mod given_another_machines_session_with_a_harness_this_build_doesnt_know {
    use super::*;

    fn act(harness: &str) -> (SyncService, Env, String) {
        let (service, mac, pc) = setup();
        mac.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        let op = last_op(&mac);
        mac.ok(&["sync", "now"]);
        // As a newer build that knows the harness would have written it.
        service.execute(&format!(
            "UPDATE operations SET envelope = replace(envelope, '\"claude-code\"', '\"{harness}\"')
              WHERE op = '{op}'"
        ));
        pc.ok(&["sync", "now"]);
        (service, pc, op)
    }

    mod when_its_name_is_well_formed {
        use super::*;

        #[test]
        fn then_the_pc_applies_its_start() {
            let (_service, pc, op) = act("zed-agent");

            assert_eq!(applied(&pc, &op).0, "applied");
        }

        #[test]
        fn then_the_pc_holds_the_session_with_that_harness() {
            let (_service, pc, _op) = act("zed-agent");

            assert_eq!(
                one::<String>(&pc, "SELECT harness FROM sessions WHERE name = 's2'"),
                "zed-agent"
            );
        }
    }

    mod when_its_name_isnt_well_formed {
        use super::*;

        #[test]
        fn then_the_pc_doesnt_apply_its_start() {
            let (_service, pc, op) = act("Not A Harness");

            assert_ne!(applied(&pc, &op).0, "applied");
        }
    }
}

mod given_the_pc_logs_a_line_that_gives_its_entry_a_new_next_step {
    use super::*;

    /// The pc adds "Parse the flags" in p1, then logs a line about it with
    /// `--next-step` (`log.add` at body version 2, agent-friction FR-006),
    /// and both machines sync.
    fn act() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let added = write_in(
            &pc,
            "p1",
            &[
                "entry",
                "add",
                "Parse the flags",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );
        let entry = added["data"]["entry"]["id"].as_str().unwrap().to_owned();
        write_in(
            &pc,
            "p1",
            &[
                "log",
                "add",
                "Parsing them now.",
                "--entry",
                &entry,
                "--next-step",
                "Parse them today.",
                "--next-by",
                "agent",
            ],
        );
        let op = last_op(&pc);
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        (service, mac, pc, op)
    }

    #[test]
    fn then_the_mac_applies_it() {
        let (_service, mac, _pc, op) = act();

        assert_eq!(applied(&mac, &op).0, "applied");
    }

    #[test]
    fn then_the_mac_holds_the_entrys_new_next_step() {
        let (_service, mac, _pc, _op) = act();

        assert_eq!(
            one::<String>(
                &mac,
                "SELECT next_step FROM entries WHERE title = 'Parse the flags'"
            ),
            "Parse them today."
        );
    }

    #[test]
    fn then_the_mac_holds_the_line() {
        let (_service, mac, _pc, _op) = act();

        assert_eq!(
            one::<i64>(
                &mac,
                "SELECT COUNT(*) FROM log_lines WHERE text = 'Parsing them now.'"
            ),
            1
        );
    }
}

mod given_the_pc_settles_a_friction_item_recording_its_friction {
    use super::*;

    /// The pc runs a checkpoint in p1 and settles its friction item with
    /// `--friction-kind`, `--friction-key`, and `--friction-note`
    /// (`checkpoint.settle` at body version 2, agent-friction FR-002), and
    /// both machines sync.
    fn act() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let opened = write_in(&pc, "p1", &["checkpoint", "run"]);
        let item = opened["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == "friction")
            .unwrap_or_else(|| panic!("no friction item: {opened}"))["id"]
            .as_str()
            .unwrap()
            .to_owned();
        write_in(
            &pc,
            "p1",
            &[
                "checkpoint",
                "settle",
                &item,
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                "shell:quote",
                "--friction-note",
                "Quoted a backtick.",
            ],
        );
        let op = last_op(&pc);
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        (service, mac, pc, op)
    }

    #[test]
    fn then_the_mac_applies_it() {
        let (_service, mac, _pc, op) = act();

        assert_eq!(applied(&mac, &op).0, "applied");
    }

    #[test]
    fn then_the_mac_holds_the_friction_occurrence_with_its_note() {
        let (_service, mac, _pc, _op) = act();

        assert_eq!(
            one::<String>(
                &mac,
                "SELECT o.note FROM friction_occurrences o
                   JOIN friction_keys k ON k.id = o.key_id
                  WHERE k.key = 'shell:quote'"
            ),
            "Quoted a backtick."
        );
    }
}

/// The pc's entry `title` in p1, added and returned by its ID.
fn add_pc_entry(pc: &Env, title: &str) -> String {
    let added = write_in(
        pc,
        "p1",
        &[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    added["data"]["entry"]["id"].as_str().unwrap().to_owned()
}

/// Parks `entry` in p1 until `trigger` finishes (`entry.next` at body
/// version 3, wake-triggers-deadlines FR-032).
fn park_until(pc: &Env, entry: &str, trigger: &str) {
    write_in(
        pc,
        "p1",
        &[
            "entry",
            "next",
            entry,
            "--next-step",
            "Test it once the parser ships.",
            "--next-by",
            "agent",
            "--wake-on",
            trigger,
            "--reason",
            "Waits on the parser.",
        ],
    );
}

/// The global ID of the trigger of the entry titled `title`, or null.
fn trigger_gid(env: &Env, title: &str) -> Option<String> {
    one(
        env,
        &format!(
            "SELECT k.gid FROM entries e LEFT JOIN entries k ON k.id = e.wake_on_id
              WHERE e.title = '{title}'"
        ),
    )
}

mod given_the_pc_parks_its_entry_until_the_macs_finishes {
    use super::*;

    /// The pc adds "Test the parser", parks it until the mac's e1 finishes,
    /// and both machines sync.
    fn act() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let entry = add_pc_entry(&pc, "Test the parser");
        park_until(&pc, &entry, "e1");
        let op = last_op(&pc);
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        (service, mac, pc, op)
    }

    #[test]
    fn then_the_mac_applies_it() {
        let (_service, mac, _pc, op) = act();

        assert_eq!(applied(&mac, &op).0, "applied");
    }

    #[test]
    fn then_the_mac_holds_the_trigger_by_its_global_id() {
        let (_service, mac, pc, _op) = act();

        assert_eq!(
            trigger_gid(&mac, "Test the parser"),
            trigger_gid(&pc, "Test the parser")
        );
    }

    #[test]
    fn then_the_mac_holds_the_park_reason() {
        let (_service, mac, _pc, _op) = act();

        assert_eq!(
            one::<String>(
                &mac,
                "SELECT park_reason FROM entries WHERE title = 'Test the parser'"
            ),
            "Waits on the parser."
        );
    }

    #[test]
    fn then_the_mac_holds_the_blocked_by_link_the_park_added() {
        let (_service, mac, _pc, _op) = act();

        assert_eq!(
            one::<i64>(
                &mac,
                "SELECT COUNT(*) FROM links l JOIN entries e ON e.id = l.entry_id
                   JOIN entries t ON t.id = l.target_id
                  WHERE e.title = 'Test the parser' AND t.title = 'Ship the parser'
                    AND l.kind = 'blocked_by'"
            ),
            1
        );
    }
}

mod given_the_mac_finished_the_trigger_before_the_pc_parked_on_it {
    use super::*;

    /// The pc adds "Test the parser" and both catch up; the mac drops e1
    /// and syncs; the pc, before receiving it, parks its entry until e1
    /// finishes, and syncs, so its park is ordered after the finish.
    fn act() -> (SyncService, Env, Env, String, String) {
        let (service, mac, pc) = setup();
        let entry = add_pc_entry(&pc, "Test the parser");
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        write_in(
            &mac,
            "s1",
            &[
                "entry",
                "status",
                "e1",
                "dropped",
                "--reason",
                "Shipped elsewhere.",
            ],
        );
        mac.ok(&["sync", "now"]);
        park_until(&pc, &entry, "e1");
        let op = last_op(&pc);
        pc.ok(&["sync", "now"]);
        (service, mac, pc, op, entry)
    }

    #[test]
    fn then_the_pcs_park_is_applied() {
        let (_service, _mac, pc, op, _entry) = act();

        assert_eq!(applied(&pc, &op).0, "applied");
    }

    #[test]
    fn then_its_park_has_already_ended_on_the_pc() {
        let (_service, _mac, pc, _op, entry) = act();

        let shown = pc.json(&["entry", "show", &entry]);

        assert_eq!(shown["data"]["entry"]["parked"], false, "{shown}");
    }

    #[test]
    fn then_the_pcs_next_checkpoint_raises_blocker_finished_for_it() {
        let (_service, _mac, pc, _op, entry) = act();

        let run = write_in(&pc, "p1", &["checkpoint", "run"]);
        let kinds: Vec<&Value> = run["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["subject"] == entry.as_str())
            .map(|item| &item["kind"])
            .collect();

        assert_eq!(kinds, vec!["blocker_finished"], "{run}");
    }

    #[test]
    fn then_the_mac_applies_it_too() {
        let (_service, mac, _pc, op, _entry) = act();
        mac.ok(&["sync", "now"]);

        assert_eq!(applied(&mac, &op).0, "applied");
    }
}

mod given_the_pc_added_a_trigger_and_parked_on_it_before_catching_up {
    use super::*;

    /// The mac logs a line and syncs; the pc, before receiving it, adds
    /// "Review the parser" and parks its "Test the parser" until it
    /// finishes, then syncs, so both are rewound under the mac's line and
    /// applied again.
    fn act() -> (SyncService, Env, Env) {
        let (service, mac, pc) = setup();
        let entry = add_pc_entry(&pc, "Test the parser");
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        write_in(&mac, "s1", &["log", "add", "Parsed the first file."]);
        mac.ok(&["sync", "now"]);
        let trigger = add_pc_entry(&pc, "Review the parser");
        park_until(&pc, &entry, &trigger);
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn then_the_pcs_park_names_its_trigger_after_the_rewind() {
        let (_service, _mac, pc) = act();

        assert_eq!(
            trigger_gid(&pc, "Test the parser"),
            Some(one::<String>(
                &pc,
                "SELECT gid FROM entries WHERE title = 'Review the parser'"
            ))
        );
    }

    #[test]
    fn then_both_machines_name_the_same_trigger_once_the_mac_syncs() {
        let (_service, mac, pc) = act();
        mac.ok(&["sync", "now"]);

        assert_eq!(
            trigger_gid(&mac, "Test the parser"),
            trigger_gid(&pc, "Test the parser")
        );
    }

    #[test]
    fn then_no_undo_log_is_left() {
        let (_service, _mac, pc) = act();

        assert_eq!(one::<i64>(&pc, "SELECT COUNT(*) FROM sync_undo"), 0);
    }
}

/// A park at body version 3 reaches a machine that reads only version 2 of
/// `entry.next`, simulated by raising the body to one past this build's
/// version, 5 since agent-friction's confirmation took 4: the machine
/// refuses it, as it refuses any body it doesn't read
/// (wake-triggers-deadlines FR-033, ADR 0028). It is logged as a conflict
/// and listed as ignored while the workspace goes on syncing: that is phase
/// 6's behaviour, and sync-service T6.8 makes the machine stop at the first
/// operation it can't read, with SYNC_UPDATE_REQUIRED, and updates these
/// tests.
mod given_the_pcs_park_at_a_body_version_the_mac_doesnt_read {
    use super::*;

    fn act() -> (SyncService, Env, Value) {
        let (service, mac, pc) = setup();
        let entry = add_pc_entry(&pc, "Test the parser");
        park_until(&pc, &entry, "e1");
        let op = last_op(&pc);
        pc.ok(&["sync", "now"]);
        service.execute(&format!(
            "UPDATE operations SET envelope = json_set(envelope, '$.body.v', 5)
              WHERE op = '{op}';"
        ));
        let synced = mac.json(&["sync", "now"]);
        (service, mac, synced)
    }

    #[test]
    fn when_the_mac_syncs_then_it_says_it_doesnt_read_the_body() {
        let (_service, _mac, synced) = act();

        assert!(
            synced["data"]["ignored"][0]
                .as_str()
                .is_some_and(|why| why.contains("body is version 5, which this build doesn't read")),
            "{synced}"
        );
    }

    #[test]
    fn when_the_mac_syncs_then_it_holds_no_park_of_the_entry() {
        let (_service, mac, _synced) = act();

        assert_eq!(trigger_gid(&mac, "Test the parser"), None);
    }
}

/// The body version the operation `op` was written at, in `env`'s outbox.
fn body_version_of(env: &Env, op: &str) -> i64 {
    one(
        env,
        &format!("SELECT json_extract(envelope, '$.body.v') FROM sync_outbox WHERE op = '{op}'"),
    )
}

/// Each entry of the workspace in `conn`, by global ID: its title, next
/// step, park reason, trigger's global ID, and its latest version's changed
/// fields and reason, sorted: a park and a confirmation, local IDs aside.
type Held = Vec<(
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
)>;

fn held(conn: &rusqlite::Connection) -> Held {
    let mut stmt = conn
        .prepare(
            "SELECT e.gid, e.title, e.next_step, e.park_reason, k.gid, v.changed, v.reason
               FROM entries e
               LEFT JOIN entries k ON k.id = e.wake_on_id
               JOIN entry_versions v ON v.entry_id = e.id AND v.version = e.version
              ORDER BY e.gid",
        )
        .unwrap();
    stmt.query_map([], |row| {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
            row.get(6)?,
        ))
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

/// The copy `env` holds of another machine's workspace with the session
/// `session`.
fn copy_with(env: &Env, session: &str) -> rusqlite::Connection {
    for entry in std::fs::read_dir(env.data.join("sync").join("machines")).unwrap() {
        let db = entry.unwrap().path().join("orcnotes.db");
        if db.exists() {
            let conn = rusqlite::Connection::open(&db).unwrap();
            let found: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sessions WHERE name = ?1",
                    [session],
                    |row| row.get(0),
                )
                .unwrap();
            if found > 0 {
                return conn;
            }
        }
    }
    panic!("no copy holds the session {session}")
}

const STILL_RIGHT: &str = "Still waiting on the review.";

/// #228's park, `entry.next` at body version 3, and agent-friction's
/// confirmation, at 4, written on two machines of one linked workspace,
/// with a third machine holding the workspace in a copy (agent-friction
/// NFR-003, wake-triggers-deadlines FR-032; the owner's
/// `thirteen-now-renumber` decision).
mod given_the_pcs_park_at_body_version_3_and_the_macs_confirmation_at_4 {
    use super::*;

    /// The box connects, sharing its own workspace and holding `repo` in a
    /// copy; the pc adds "Test the parser" and parks it until e1 finishes;
    /// the mac logs a line naming e1 and confirms e1's next step; then
    /// every machine syncs.
    fn act() -> (SyncService, Env, Env, Env, String, String) {
        let (service, mac, pc) = setup();
        let (_, token) = service.add_machine("box");
        let boxed = Env::new();
        boxed.ok(&["init"]);
        boxed.ok(&["session", "start", "b1", "--harness", "codex"]);
        boxed.ack_pending("b1");
        connect(&boxed, &service, &token);
        boxed.ok(&["sync", "now"]);
        let entry = add_pc_entry(&pc, "Test the parser");
        park_until(&pc, &entry, "e1");
        let park = last_op(&pc);
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        write_in(
            &mac,
            "s1",
            &["log", "add", "On the parser.", "--entry", "e1"],
        );
        write_in(
            &mac,
            "s1",
            &[
                "entry",
                "next",
                "e1",
                "--still-current",
                "--note",
                STILL_RIGHT,
            ],
        );
        let confirmation = last_op(&mac);
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        boxed.ok(&["sync", "now"]);
        (service, mac, pc, boxed, park, confirmation)
    }

    #[test]
    fn then_the_park_is_written_at_body_version_3() {
        let (_service, _mac, pc, _boxed, park, _) = act();

        assert_eq!(body_version_of(&pc, &park), 3);
    }

    #[test]
    fn then_the_confirmation_is_written_at_body_version_4() {
        let (_service, mac, _pc, _boxed, _, confirmation) = act();

        assert_eq!(body_version_of(&mac, &confirmation), 4);
    }

    #[test]
    fn then_the_mac_holds_the_park_and_the_confirmation() {
        let (_service, mac, _pc, _boxed, _, _) = act();

        let held = held(&connection(&mac));
        let trigger = one::<String>(&mac, "SELECT gid FROM entries WHERE number = 1");
        let mut found: Vec<_> = held
            .into_iter()
            .map(|(_, title, step, reason, wake, changed, why)| {
                (title, step, reason, wake, changed, why)
            })
            .collect();
        found.sort();
        assert_eq!(
            found,
            vec![
                (
                    "Ship the parser".to_owned(),
                    Some(one::<String>(
                        &mac,
                        "SELECT next_step FROM entries WHERE number = 1"
                    )),
                    None,
                    None,
                    "[\"next_step_confirmed\"]".to_owned(),
                    Some(STILL_RIGHT.to_owned()),
                ),
                (
                    "Test the parser".to_owned(),
                    Some("Test it once the parser ships.".to_owned()),
                    Some("Waits on the parser.".to_owned()),
                    Some(trigger),
                    one::<String>(
                        &mac,
                        "SELECT v.changed FROM entries e JOIN entry_versions v
                           ON v.entry_id = e.id AND v.version = e.version
                          WHERE e.title = 'Test the parser'"
                    ),
                    None,
                ),
            ]
        );
    }

    #[test]
    fn then_the_pc_holds_what_the_mac_holds() {
        let (_service, mac, pc, _boxed, _, _) = act();

        assert_eq!(held(&connection(&pc)), held(&connection(&mac)));
    }

    #[test]
    fn then_the_boxs_copy_holds_what_the_mac_holds() {
        let (_service, mac, _pc, boxed, _, _) = act();

        assert_eq!(held(&copy_with(&boxed, "s1")), held(&connection(&mac)));
    }
}

/// A confirmation raised to body version 5, one past this build's
/// `entry.next` version: this build's own version check refuses it, as it
/// refuses any body it doesn't read, logs it as a conflict, and lists it as
/// ignored while the workspace goes on syncing. That is all this tests. A
/// real build that reads only up to version 3, such as `main` at cffc5a37,
/// never reaches that check for a version 4 confirmation: its `EntryNext`
/// requires `next_step`, which a confirmation lacks, so it can't parse the
/// body and stops the workspace's sync with SYNC_WORKSPACE_STOPPED.
/// sync-service T6.10 makes a machine stop at the first operation it can't
/// read, with SYNC_UPDATE_REQUIRED, and updates these tests.
mod given_the_macs_confirmation_at_a_body_version_the_pc_doesnt_read {
    use super::*;

    fn act() -> (SyncService, Env, Value) {
        let (service, mac, pc) = setup();
        write_in(
            &mac,
            "s1",
            &["log", "add", "On the parser.", "--entry", "e1"],
        );
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        write_in(
            &mac,
            "s1",
            &[
                "entry",
                "next",
                "e1",
                "--still-current",
                "--note",
                STILL_RIGHT,
            ],
        );
        let op = last_op(&mac);
        mac.ok(&["sync", "now"]);
        service.execute(&format!(
            "UPDATE operations SET envelope = json_set(envelope, '$.body.v', 5)
              WHERE op = '{op}';"
        ));
        let synced = pc.json(&["sync", "now"]);
        (service, pc, synced)
    }

    #[test]
    fn when_the_pc_syncs_then_it_says_it_doesnt_read_the_body() {
        let (_service, _pc, synced) = act();

        assert!(
            synced["data"]["ignored"]
                .as_array()
                .is_some_and(
                    |ignored| ignored.iter().any(|why| why.as_str().is_some_and(
                        |why| why.contains("body is version 5, which this build doesn't read")
                    ))
                ),
            "{synced}"
        );
    }

    #[test]
    fn when_the_pc_syncs_then_it_holds_no_confirmation_of_the_entry() {
        let (_service, pc, _synced) = act();

        assert_eq!(
            one::<i64>(
                &pc,
                "SELECT COUNT(*) FROM entry_versions v JOIN entries e ON e.id = v.entry_id
                  WHERE e.number = 1 AND v.changed = '[\"next_step_confirmed\"]'"
            ),
            0
        );
    }
}

/// Both machines record friction on one key of the linked workspace, each
/// before it has the other's (#224, FR-020, AC-017).
mod friction_on_one_key {
    use super::*;

    pub const KEY: &str = "shell:quote";

    /// A key's global ID from before #224, made fresh rather than derived.
    pub const OLD_GID: &str = "01900000-0000-7000-8000-000000000224";

    #[derive(Clone, Copy)]
    pub enum Recording {
        /// `friction add`, at body version 1.
        FrictionAdd,
        /// `checkpoint settle --friction-kind --friction-key
        /// --friction-note`, `checkpoint.settle` at body version 2.
        CheckpointSettle,
    }

    #[derive(Clone, Copy)]
    pub enum First {
        Mac,
        Pc,
    }

    /// Records friction on [`KEY`] in `session` on `env`, with `note`, and
    /// returns its operation.
    pub fn record(env: &Env, session: &str, how: Recording, note: &str) -> String {
        record_as(env, session, how, "shell", note)
    }

    /// [`record`], as friction of `kind`.
    pub fn record_as(env: &Env, session: &str, how: Recording, kind: &str, note: &str) -> String {
        match how {
            Recording::FrictionAdd => {
                write_in(
                    env,
                    session,
                    &["friction", "add", kind, "--key", KEY, "--note", note],
                );
            }
            Recording::CheckpointSettle => {
                let opened = write_in(env, session, &["checkpoint", "run"]);
                let item = opened["data"]["checkpoint"]["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|item| item["kind"] == "friction")
                    .unwrap_or_else(|| panic!("no friction item: {opened}"))["id"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                write_in(
                    env,
                    session,
                    &[
                        "checkpoint",
                        "settle",
                        &item,
                        "--outcome",
                        "recorded",
                        "--friction-kind",
                        kind,
                        "--friction-key",
                        KEY,
                        "--friction-note",
                        note,
                    ],
                );
            }
        }
        last_op(env)
    }

    /// What a race left: the service, the mac, and the pc, then the key's
    /// global ID on the machine that recorded first, as it recorded it, and
    /// the other machine's operation.
    pub struct Raced {
        /// Kept running until the race is dropped.
        pub _service: SyncService,
        pub mac: Env,
        pub pc: Env,
        pub first_key_gid: String,
        pub second_op: String,
    }

    /// The mac and the pc each record friction on [`KEY`] the way `how`
    /// says: `first` records and syncs, then the other records friction of
    /// `second_kind` before it has caught up, and both sync.
    pub fn race_as(
        (service, mac, pc): (SyncService, Env, Env),
        first: First,
        how: Recording,
        second_kind: &str,
    ) -> Raced {
        let (one, one_session, one_note, other, other_session, other_note) = match first {
            First::Mac => (&mac, "s1", "From the mac.", &pc, "p1", "From the pc."),
            First::Pc => (&pc, "p1", "From the pc.", &mac, "s1", "From the mac."),
        };
        record(one, one_session, how, one_note);
        let first_key_gid = key_gid(one);
        one.ok(&["sync", "now"]);
        let second_op = record_as(other, other_session, how, second_kind, other_note);
        other.ok(&["sync", "now"]);
        one.ok(&["sync", "now"]);
        other.ok(&["sync", "now"]);
        Raced {
            _service: service,
            mac,
            pc,
            first_key_gid,
            second_op,
        }
    }

    /// [`race_as`], both machines recording shell friction.
    pub fn race(machines: (SyncService, Env, Env), first: First, how: Recording) -> Raced {
        race_as(machines, first, how, "shell")
    }

    /// The first global ID `op`, on `env`, records for a new row.
    pub fn first_new_gid(env: &Env, op: &str) -> String {
        let envelope: String = one(
            env,
            &format!("SELECT envelope FROM sync_outbox WHERE op = '{op}'"),
        );
        let envelope: Value = serde_json::from_str(&envelope).unwrap();
        envelope["body"]["new"]["gids"][0]
            .as_str()
            .unwrap_or_else(|| panic!("no new global ID: {envelope}"))
            .to_owned()
    }

    pub fn conflicts(env: &Env) -> i64 {
        one(env, "SELECT COUNT(*) FROM sync_conflicts")
    }

    /// The notes of `env`'s occurrences on [`KEY`], sorted.
    pub fn notes(env: &Env) -> Vec<String> {
        let conn = connection(env);
        let mut stmt = conn
            .prepare(
                "SELECT o.note FROM friction_occurrences o
                   JOIN friction_keys k ON k.id = o.key_id
                  WHERE k.key = ?1",
            )
            .unwrap();
        let mut notes: Vec<String> = stmt
            .query_map([KEY], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        notes.sort();
        notes
    }

    pub fn key_gid(env: &Env) -> String {
        one(
            env,
            &format!("SELECT gid FROM friction_keys WHERE key = '{KEY}'"),
        )
    }

    macro_rules! when_both_record {
        ($name:ident, $first:expr, $how:expr) => {
            mod $name {
                use super::*;

                fn act() -> Raced {
                    race(setup(), $first, $how)
                }

                #[test]
                fn then_neither_machine_records_a_sync_conflict() {
                    let raced = act();

                    assert_eq!((conflicts(&raced.mac), conflicts(&raced.pc)), (0, 0));
                }

                // Fails without #224's fix only once a replay that makes
                // fewer rows than it recorded leaves none of them (#227):
                // until then the conflicting replay keeps the occurrence.
                #[test]
                fn then_both_machines_hold_both_occurrences_on_the_key() {
                    let raced = act();

                    let both = ["From the mac.", "From the pc."];
                    assert_eq!(
                        (notes(&raced.mac), notes(&raced.pc)),
                        (
                            both.map(String::from).to_vec(),
                            both.map(String::from).to_vec()
                        )
                    );
                }

                #[test]
                fn then_the_second_operation_names_the_key_by_the_first_machines_global_id() {
                    let raced = act();
                    let second = match $first {
                        First::Mac => &raced.pc,
                        First::Pc => &raced.mac,
                    };

                    assert_eq!(first_new_gid(second, &raced.second_op), raced.first_key_gid);
                }
            }
        };
    }

    mod given_a_key_neither_machine_holds_yet {
        use super::*;

        when_both_record!(
            when_the_macs_friction_add_reaches_the_service_first,
            First::Mac,
            Recording::FrictionAdd
        );
        when_both_record!(
            when_the_pcs_friction_add_reaches_the_service_first,
            First::Pc,
            Recording::FrictionAdd
        );
        when_both_record!(
            when_the_macs_friction_settle_reaches_the_service_first,
            First::Mac,
            Recording::CheckpointSettle
        );
        when_both_record!(
            when_the_pcs_friction_settle_reaches_the_service_first,
            First::Pc,
            Recording::CheckpointSettle
        );
    }

    // These guard #224's fix rather than reproduce its bug, which a key
    // both machines already hold never had: they fail when a replay passes
    // over a recorded global ID the key here doesn't have.
    mod given_a_key_both_machines_hold_with_a_global_id_from_before_the_change {
        use super::*;

        /// The mac records friction on [`KEY`] and both machines catch up;
        /// the key's global ID is then set to [`OLD_GID`] on both, as one
        /// made fresh before #224, and both record on it again, the mac
        /// first.
        fn act() -> Raced {
            let (service, mac, pc) = setup();
            record(&mac, "s1", Recording::FrictionAdd, "Before.");
            mac.ok(&["sync", "now"]);
            pc.ok(&["sync", "now"]);
            let old = format!("UPDATE friction_keys SET gid = '{OLD_GID}' WHERE key = '{KEY}'");
            mac.sql(&old);
            pc.sql(&old);
            race((service, mac, pc), First::Mac, Recording::FrictionAdd)
        }

        #[test]
        fn then_neither_machine_records_a_sync_conflict() {
            let Raced { mac, pc, .. } = act();

            assert_eq!((conflicts(&mac), conflicts(&pc)), (0, 0));
        }

        #[test]
        fn then_both_machines_hold_all_three_occurrences_on_that_key() {
            let Raced { mac, pc, .. } = act();

            let all = ["Before.", "From the mac.", "From the pc."].map(String::from);
            assert_eq!(
                (notes(&mac), key_gid(&mac), notes(&pc), key_gid(&pc)),
                (
                    all.to_vec(),
                    OLD_GID.to_owned(),
                    all.to_vec(),
                    OLD_GID.to_owned()
                )
            );
        }
    }

    // A guard too: it fails when a replay passes over a recorded global ID
    // whatever the key here is named by.
    mod given_the_mac_holds_the_key_under_another_global_id_than_the_pcs_write_records {
        use super::*;

        /// The mac records friction on [`KEY`] and sends it, then holds the
        /// key under [`OLD_GID`]; the pc, before it has the mac's, records
        /// friction on the key too, so its operation records the key's
        /// derived global ID, and both sync.
        fn act() -> (SyncService, Env, Env, String) {
            let (service, mac, pc) = setup();
            record(&mac, "s1", Recording::FrictionAdd, "From the mac.");
            mac.ok(&["sync", "now"]);
            mac.sql(&format!(
                "UPDATE friction_keys SET gid = '{OLD_GID}' WHERE key = '{KEY}'"
            ));
            let op = record(&pc, "p1", Recording::FrictionAdd, "From the pc.");
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            (service, mac, pc, op)
        }

        #[test]
        fn when_the_mac_applies_the_pcs_operation_then_it_records_a_sync_conflict() {
            let (_service, mac, _pc, op) = act();

            assert_eq!(
                one::<i64>(
                    &mac,
                    &format!("SELECT COUNT(*) FROM sync_conflicts WHERE op = '{op}'")
                ),
                1
            );
        }
    }

    // What #224's fix keeps, with or without it: a key keeps its kind, so
    // another kind recorded on it still conflicts (T6.7).
    mod given_a_key_neither_machine_holds_yet_when_the_second_records_it_as_another_kind {
        use super::*;

        /// The mac records shell friction on [`KEY`] and sends it; the pc,
        /// before it has the mac's, records it as a tool gap, and both sync.
        fn act() -> Raced {
            race_as(setup(), First::Mac, Recording::FrictionAdd, "tool-gap")
        }

        #[test]
        fn then_each_machine_records_one_sync_conflict() {
            let raced = act();

            assert_eq!((conflicts(&raced.mac), conflicts(&raced.pc)), (1, 1));
        }

        #[test]
        fn then_the_conflict_on_each_machine_is_the_pcs_operation() {
            let raced = act();
            let of = |env: &Env| -> String { one(env, "SELECT op FROM sync_conflicts") };

            assert_eq!(
                (of(&raced.mac), of(&raced.pc)),
                (raced.second_op.clone(), raced.second_op.clone())
            );
        }
    }
}

mod given_a_needs_human_entry_whose_note_has_no_trailing_line_break {
    use super::*;

    /// Both machines caught up, and the pc's "Ask about the parser" in p1,
    /// in `needs-human` with a note that has no line break at its end.
    /// Returns the entry's ID and its note.
    fn setup() -> (SyncService, Env, Env, String, String) {
        let (service, mac, pc) = super::setup();
        let note = support::noted("Pick a parser.").trim_end().to_owned();
        let first = pc.root.path().join("first.md");
        std::fs::write(&first, &note).unwrap();
        let added = write_in(
            &pc,
            "p1",
            &[
                "entry",
                "add",
                "Ask about the parser",
                "--workflow",
                "work",
                "--status",
                "needs-human",
                "--body",
                "Waiting on the user.",
                "--human-note-file",
                first.to_str().unwrap(),
                "--next-step",
                "Pick one.",
                "--next-by",
                "human",
            ],
        );
        let entry = added["data"]["entry"]["id"].as_str().unwrap().to_owned();
        (service, mac, pc, entry, note)
    }

    mod when_the_pc_appends_to_the_body_keeping_the_printed_note_and_both_sync {
        use super::*;

        /// The pc prints the note to a file with `entry human-note`, which
        /// ends it with a line break, and appends to the body giving that
        /// file (agent-friction FR-012; review round 1 of #223, M4); both
        /// machines sync.
        fn act() -> (SyncService, Env, Env, String, String) {
            let (service, mac, pc, entry, note) = setup();
            let kept = pc.root.path().join("kept.md");
            std::fs::write(&kept, pc.ok(&["entry", "human-note", &entry]).stdout).unwrap();
            write_in(
                &pc,
                "p1",
                &[
                    "entry",
                    "edit",
                    &entry,
                    "--append",
                    "Asked again.",
                    "--human-note-file",
                    kept.to_str().unwrap(),
                ],
            );
            let op = last_op(&pc);
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            (service, mac, pc, op, note)
        }

        #[test]
        fn then_the_mac_applies_it() {
            let (_service, mac, _pc, op, _note) = act();

            assert_eq!(applied(&mac, &op).0, "applied");
        }

        #[test]
        fn then_the_mac_holds_the_note_byte_for_byte() {
            let (_service, mac, _pc, _op, note) = act();

            assert_eq!(
                one::<String>(
                    &mac,
                    "SELECT human_note FROM entries WHERE title = 'Ask about the parser'"
                ),
                note
            );
        }

        #[test]
        fn then_the_mac_holds_the_appended_body() {
            let (_service, mac, _pc, _op, _note) = act();

            assert_eq!(
                one::<String>(
                    &mac,
                    "SELECT body FROM entries WHERE title = 'Ask about the parser'"
                ),
                "Waiting on the user.\n\nAsked again."
            );
        }
    }
}

/// Phase 3 of agent-friction (FR-025, NFR-003, AC-016): each new flag rides
/// on its kind's next body version, and the machine that replays it holds
/// the same declaration, confirmation, and kept note the writer did; the
/// bodies of the versions before still replay.
mod given_the_pcs_agent_friction_writes {
    use super::*;

    const NOTE: &str = "Still waiting on the review.";

    /// Both machines caught up, and the pc's "Watch the build" in p1 with
    /// the next step "Carry on." taken by the agent, then the pc's
    /// "Ask the user" in `needs-human` with a note.
    fn setup() -> (SyncService, Env, Env, String, String) {
        let (service, mac, pc) = super::setup();
        let watch = write_in(
            &pc,
            "p1",
            &[
                "entry",
                "add",
                "Watch the build",
                "--workflow",
                "work",
                "--status",
                "doing",
                "--next-step",
                "Carry on.",
                "--next-by",
                "agent",
            ],
        )["data"]["entry"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let ask = write_in(
            &pc,
            "p1",
            &[
                "entry",
                "add",
                "Ask the user",
                "--workflow",
                "work",
                "--status",
                "needs-human",
                "--body",
                "Waiting on the user.",
                "--human-note",
                &support::noted("Please decide."),
                "--next-step",
                "Pick one.",
                "--next-by",
                "human",
            ],
        )["data"]["entry"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        (service, mac, pc, watch, ask)
    }

    /// The drift count of the entry titled `title` on `env`: its lines above
    /// its log mark.
    fn drift_of(env: &Env, title: &str) -> i64 {
        one(
            env,
            &format!(
                "SELECT COUNT(*) FROM entries e JOIN log_line_entries le ON le.entry_id = e.id
                  WHERE e.title = '{title}' AND le.log_line_id > COALESCE(e.next_step_log_mark, 0)"
            ),
        )
    }

    /// The latest version of the entry titled `title` on `env`: its
    /// changed fields, reason, and whether it kept the human note.
    fn latest_version(env: &Env, title: &str) -> (String, Option<String>, bool) {
        connection(env)
            .query_row(
                "SELECT v.changed, v.reason, v.human_note_unchanged FROM entry_versions v
                   JOIN entries e ON e.id = v.entry_id
                  WHERE e.title = ?1 ORDER BY v.version DESC LIMIT 1",
                [title],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    }

    mod when_the_pc_writes_each_new_form_and_both_sync {
        use super::*;

        /// The pc declares a line promises nothing, names "Watch the build"
        /// in three lines, which makes it drift, confirms its next step,
        /// and appends to "Ask the user" keeping the note; both sync.
        fn act() -> (SyncService, Env, Env, Vec<String>) {
            let (service, mac, pc, watch, ask) = setup();
            let mut ops = Vec::new();
            write_in(&pc, "p1", &["log", "add", "Read the logs.", "--no-promise"]);
            ops.push(last_op(&pc));
            for number in 1..=3 {
                write_in(
                    &pc,
                    "p1",
                    &[
                        "log",
                        "add",
                        &format!("On the build, {number}."),
                        "--entry",
                        &watch,
                    ],
                );
            }
            write_in(
                &pc,
                "p1",
                &["entry", "next", &watch, "--still-current", "--note", NOTE],
            );
            ops.push(last_op(&pc));
            write_in(
                &pc,
                "p1",
                &[
                    "entry",
                    "edit",
                    &ask,
                    "--append",
                    "Asked again.",
                    "--human-note-unchanged",
                ],
            );
            ops.push(last_op(&pc));
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            (service, mac, pc, ops)
        }

        #[test]
        fn then_the_mac_applies_each_of_them() {
            let (_service, mac, _pc, ops) = act();
            let states: Vec<String> = ops.iter().map(|op| applied(&mac, op).0).collect();
            assert_eq!(states, ["applied", "applied", "applied"]);
        }

        #[test]
        fn then_the_mac_holds_the_line_as_declaring_no_promise() {
            let (_service, mac, _pc, _ops) = act();
            assert!(one::<bool>(
                &mac,
                "SELECT no_promise FROM log_lines WHERE text = 'Read the logs.'"
            ));
        }

        #[test]
        fn then_the_mac_holds_the_confirmation_with_its_note() {
            let (_service, mac, _pc, _ops) = act();
            let (changed, reason, _) = latest_version(&mac, "Watch the build");
            assert_eq!(
                (changed, reason),
                (
                    "[\"next_step_confirmed\"]".to_owned(),
                    Some(NOTE.to_owned())
                )
            );
        }

        #[test]
        fn then_the_mac_keeps_the_next_step_as_it_was() {
            let (_service, mac, _pc, _ops) = act();
            assert_eq!(
                one::<String>(
                    &mac,
                    "SELECT next_step FROM entries WHERE title = 'Watch the build'"
                ),
                "Carry on."
            );
        }

        #[test]
        fn then_the_drift_count_restarts_on_the_mac() {
            let (_service, mac, _pc, _ops) = act();
            assert_eq!(drift_of(&mac, "Watch the build"), 0);
        }

        #[test]
        fn then_the_mac_holds_the_version_as_keeping_the_note() {
            let (_service, mac, _pc, _ops) = act();
            assert!(latest_version(&mac, "Ask the user").2);
        }

        #[test]
        fn then_the_mac_holds_the_appended_body() {
            let (_service, mac, _pc, _ops) = act();
            assert_eq!(
                one::<String>(
                    &mac,
                    "SELECT body FROM entries WHERE title = 'Ask the user'"
                ),
                "Waiting on the user.\n\nAsked again."
            );
        }

        #[test]
        fn then_the_mac_holds_the_note_as_it_was() {
            let (_service, mac, pc, _ops) = act();
            let note = "SELECT human_note FROM entries WHERE title = 'Ask the user'";
            assert_eq!(one::<String>(&mac, note), one::<String>(&pc, note));
        }
    }

    mod when_the_pc_writes_each_kind_without_its_new_flag_and_both_sync {
        use super::*;

        /// The pc writes a plain line naming "Watch the build", gives it a
        /// new next step, and edits "Watch the build" without a note: each
        /// at its kind's body version before, which the mac replays.
        fn act() -> (SyncService, Env, Env, Vec<String>) {
            let (service, mac, pc, watch, _ask) = setup();
            let mut ops = Vec::new();
            write_in(&pc, "p1", &["log", "add", "Plain.", "--entry", &watch]);
            ops.push(last_op(&pc));
            write_in(
                &pc,
                "p1",
                &[
                    "entry",
                    "next",
                    &watch,
                    "--next-step",
                    "Ship it.",
                    "--next-by",
                    "agent",
                ],
            );
            ops.push(last_op(&pc));
            write_in(&pc, "p1", &["entry", "edit", &watch, "--append", "More."]);
            ops.push(last_op(&pc));
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            (service, mac, pc, ops)
        }

        #[test]
        fn then_each_is_written_at_the_body_version_before() {
            let (_service, _mac, pc, ops) = act();
            let versions: Vec<i64> = ops
                .iter()
                .map(|op| {
                    one(
                        &pc,
                        &format!(
                            "SELECT json_extract(envelope, '$.body.v') FROM sync_outbox WHERE op = '{op}'"
                        ),
                    )
                })
                .collect();
            assert_eq!(versions, [1, 2, 1]);
        }

        #[test]
        fn then_the_mac_applies_each_of_them() {
            let (_service, mac, _pc, ops) = act();
            let states: Vec<String> = ops.iter().map(|op| applied(&mac, op).0).collect();
            assert_eq!(states, ["applied", "applied", "applied"]);
        }

        #[test]
        fn then_the_mac_holds_the_plain_line_as_declaring_nothing() {
            let (_service, mac, _pc, _ops) = act();
            assert!(!one::<bool>(
                &mac,
                "SELECT no_promise FROM log_lines WHERE text = 'Plain.'"
            ));
        }

        #[test]
        fn then_the_mac_holds_the_new_next_step() {
            let (_service, mac, _pc, _ops) = act();
            assert_eq!(
                one::<String>(
                    &mac,
                    "SELECT next_step FROM entries WHERE title = 'Watch the build'"
                ),
                "Ship it."
            );
        }
    }
}
