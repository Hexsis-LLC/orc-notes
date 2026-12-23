//! History in a linked workspace (sync-service FR-019, AC-018; ADR 0028),
//! through the in-process sync service: the mac, whose workspace `repo` is,
//! with the session s1 and its entry e1; and the pc, a checkout of the same
//! repository that links it, with the session p1.
//!
//! History is rebuilt by replay, so version numbers follow the service's
//! order. A version whose operation, or one before it, isn't confirmed yet
//! reads `final: false`. `changes --since` and `log --since` select by the
//! time this machine received a change, and show the time it was written.
// Only a build that shares workspaces between machines runs these.
#![cfg(feature = "sharing")]

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

const ORIGIN: &str = "git@github.com:Acme/App.git";

/// A time long before any test runs, to stand for a writer whose clock is
/// far behind, or a change written long before this machine received it.
const LONG_AGO: &str = "2020-01-01T00:00:00Z";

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

/// Runs a command in `session` with `--json`, requiring success.
fn json_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()
}

/// Runs a read with `--json`, requiring success, and returns its data.
fn json(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()["data"].clone()
}

fn one<T: rusqlite::types::FromSql>(env: &Env, sql: &str) -> T {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

/// The ID of `env`'s latest operation in its outbox.
fn last_op(env: &Env) -> String {
    one(env, "SELECT op FROM sync_outbox ORDER BY id DESC LIMIT 1")
}

/// Makes the operation `op`, as the service holds it, written at
/// [`LONG_AGO`], as a machine whose clock is far behind would have.
fn written_long_ago(service: &SyncService, op: &str) {
    service.execute(&format!(
        "UPDATE operations SET envelope = json_set(envelope, '$.written_at', '{LONG_AGO}')
          WHERE op = '{op}'"
    ));
}

/// Makes every version of e1 that `env` holds written at [`LONG_AGO`], so
/// its history's text shows an age that doesn't change while a test runs.
fn written_here_long_ago(env: &Env) {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .execute(
            "UPDATE entry_versions SET written_at = ?1",
            [orcnotes_core::clock::parse_rfc3339(LONG_AGO).unwrap()],
        )
        .unwrap();
}

fn versions(env: &Env) -> Vec<Value> {
    json(env, &["entry", "history", "e1"])["versions"]
        .as_array()
        .unwrap()
        .clone()
}

/// The mac renames e1 and catches up; the pc, before catching up, takes e1
/// over into p1.
fn both_write_e1() -> (SyncService, Env, Env) {
    let (service, mac, pc) = setup();
    json_in(
        &mac,
        "s1",
        &["entry", "edit", "e1", "--title", "Parse every file"],
    );
    mac.ok(&["sync", "now"]);
    json_in(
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
    (service, mac, pc)
}

mod given_the_pc_took_e1_over_before_receiving_the_macs_rename {
    use super::*;

    mod when_the_pc_reads_e1s_history_before_syncing {
        use super::*;

        #[test]
        fn then_its_own_version_isnt_final() {
            let (_service, _mac, pc) = both_write_e1();

            assert_eq!(versions(&pc)[1]["final"], false);
        }

        #[test]
        fn then_the_version_before_it_is_final() {
            let (_service, _mac, pc) = both_write_e1();

            assert_eq!(versions(&pc)[0]["final"], true);
        }

        #[test]
        fn then_its_own_version_was_written_on_the_pc() {
            let (_service, _mac, pc) = both_write_e1();

            assert_eq!(versions(&pc)[1]["written_on"], "pc");
        }

        #[test]
        fn then_the_text_says_its_own_version_isnt_final() {
            let (_service, _mac, pc) = both_write_e1();

            let text = pc.ok(&["entry", "history", "e1"]).stdout;

            assert!(text.lines().nth(1).unwrap().contains("not final"), "{text}");
        }
    }

    mod when_the_pc_syncs {
        use super::*;

        fn act() -> (SyncService, Env, Env) {
            let (service, mac, pc) = both_write_e1();
            pc.ok(&["sync", "now"]);
            (service, mac, pc)
        }

        #[test]
        fn then_the_macs_rename_is_version_2() {
            let (_service, _mac, pc) = act();

            let version = &versions(&pc)[1];

            assert_eq!(
                (&version["version"], &version["written_on"]),
                (&Value::from(2), &Value::from("mac"))
            );
        }

        #[test]
        fn then_the_pcs_takeover_is_version_3() {
            let (_service, _mac, pc) = act();

            let version = &versions(&pc)[2];

            assert_eq!(
                (&version["version"], &version["written_on"]),
                (&Value::from(3), &Value::from("pc"))
            );
        }

        #[test]
        fn then_every_version_is_final() {
            let (_service, _mac, pc) = act();

            assert!(versions(&pc).iter().all(|version| version["final"] == true));
        }

        #[test]
        fn then_the_text_marks_no_version_not_final() {
            let (_service, _mac, pc) = act();

            let text = pc.ok(&["entry", "history", "e1"]).stdout;

            assert!(!text.contains("not final"), "{text}");
        }

        #[test]
        fn then_both_machines_hold_the_same_history_once_the_mac_syncs() {
            let (_service, mac, pc) = act();
            mac.ok(&["sync", "now"]);

            assert_eq!(versions(&mac), versions(&pc));
        }
    }
}

mod given_the_pc_took_e1_over_and_wrote_its_body_in_parts_before_receiving_the_macs_rename {
    use super::*;

    /// Over the 256 KiB past which an operation goes in parts.
    const BIG: usize = 300 * 1024;

    fn body_length(env: &Env) -> i64 {
        one(env, "SELECT length(body) FROM entries WHERE number = 1")
    }

    mod when_both_machines_sync {
        use super::*;

        fn act() -> (SyncService, Env, Env) {
            let (service, mac, pc) = setup();
            json_in(
                &mac,
                "s1",
                &["entry", "edit", "e1", "--title", "Parse every file"],
            );
            mac.ok(&["sync", "now"]);
            json_in(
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
            let path = pc.root.path().join("big.md");
            std::fs::write(&path, "x".repeat(BIG)).unwrap();
            json_in(
                &pc,
                "p1",
                &["entry", "edit", "e1", "--body-file", path.to_str().unwrap()],
            );
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            (service, mac, pc)
        }

        #[test]
        fn then_both_machines_hold_the_whole_body() {
            let (_service, mac, pc) = act();

            assert_eq!(
                (body_length(&mac), body_length(&pc)),
                (BIG as i64, BIG as i64)
            );
        }

        #[test]
        fn then_both_machines_hold_four_versions() {
            let (_service, mac, pc) = act();

            assert_eq!((versions(&mac).len(), versions(&pc).len()), (4, 4));
        }

        #[test]
        fn then_every_version_on_the_pc_is_final() {
            let (_service, _mac, pc) = act();

            assert!(versions(&pc).iter().all(|version| version["final"] == true));
        }

        #[test]
        fn then_every_version_on_the_mac_is_final() {
            let (_service, mac, _pc) = act();

            assert!(
                versions(&mac)
                    .iter()
                    .all(|version| version["final"] == true)
            );
        }
    }
}

mod given_the_mac_edited_e1_many_times_since_the_pc_last_synced {
    use super::*;

    mod when_the_pc_syncs {
        use super::*;

        #[test]
        fn then_each_version_it_receives_is_stamped_later_than_the_one_before() {
            let (_service, mac, pc) = setup();
            for number in 0..10 {
                json_in(
                    &mac,
                    "s1",
                    &[
                        "entry",
                        "edit",
                        "e1",
                        "--title",
                        &format!("Parse file {number}"),
                    ],
                );
            }
            mac.ok(&["sync", "now"]);
            pc.ok(&["sync", "now"]);

            let conn = rusqlite::Connection::open(pc.data.join("orcnotes.db")).unwrap();
            let mut stmt = conn
                .prepare(
                    "SELECT applied_at FROM entry_versions
                      WHERE version > 1 ORDER BY version",
                )
                .unwrap();
            let stamps: Vec<String> = stmt
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert!(
                stamps.len() == 10 && stamps.windows(2).all(|pair| pair[0] < pair[1]),
                "{stamps:?}"
            );
        }
    }
}

mod given_a_workspace_no_other_machine_links_on_a_connected_machine {
    use super::*;

    /// The mac alone, connected, its workspace linked by no other machine,
    /// with e1 renamed since its last sync.
    fn act() -> (SyncService, Env) {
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
        json_in(
            &mac,
            "s1",
            &["entry", "edit", "e1", "--title", "Parse every file"],
        );
        (service, mac)
    }

    mod when_it_reads_e1s_history {
        use super::*;

        #[test]
        fn then_the_text_is_what_0_6_0_prints() {
            let (_service, mac) = act();
            written_here_long_ago(&mac);
            let age = orcnotes_core::clock::age(LONG_AGO);

            let text = mac.ok(&["entry", "history", "e1"]).stdout;

            assert_eq!(
                text.trim_end(),
                format!(
                    "v1  {age}  by s1  created  (no reason recorded)\n\
                     v2  {age}  by s1  retitled  (no reason recorded)"
                )
            );
        }

        #[test]
        fn then_the_json_still_says_its_latest_version_isnt_final() {
            let (_service, mac) = act();

            assert_eq!(versions(&mac)[1]["final"], false);
        }
    }
}

mod given_the_mac_wrote_long_before_the_pc_received_it {
    use super::*;

    /// The mac renames e1, logs a line, and starts the session s2, each
    /// written, as the service holds them, at [`LONG_AGO`]; the pc then
    /// catches up. Returns the time just before the mac wrote, which every
    /// row the pc held before was received before.
    fn act() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let before = orcnotes_core::clock::system_now();
        std::thread::sleep(std::time::Duration::from_millis(20));
        json_in(
            &mac,
            "s1",
            &["entry", "edit", "e1", "--title", "Parse every file"],
        );
        let rename = last_op(&mac);
        json_in(&mac, "s1", &["log", "add", "Parsed on the mac."]);
        let line = last_op(&mac);
        mac.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        let start = last_op(&mac);
        mac.ok(&["sync", "now"]);
        for op in [&rename, &line, &start] {
            written_long_ago(&service, op);
        }
        pc.ok(&["sync", "now"]);
        (service, mac, pc, before)
    }

    mod when_the_pc_lists_changes_since_then {
        use super::*;

        fn changes(pc: &Env, since: &str) -> Value {
            json(pc, &["changes", "--since", since])
        }

        #[test]
        fn then_e1_is_listed() {
            let (_service, _mac, pc, before) = act();

            let listed = changes(&pc, &before);
            let ids: Vec<&Value> = listed["changes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|change| &change["id"])
                .collect();

            assert_eq!(ids, [&Value::from("e1")]);
        }

        #[test]
        fn then_e1_shows_the_time_its_version_was_written() {
            let (_service, _mac, pc, before) = act();

            assert_eq!(changes(&pc, &before)["changes"][0]["written_at"], LONG_AGO);
        }

        #[test]
        fn then_s2s_start_is_listed() {
            let (_service, _mac, pc, before) = act();

            let listed = changes(&pc, &before);
            let sessions: Vec<&Value> = listed["session_events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|event| &event["session"])
                .collect();

            assert!(sessions.contains(&&Value::from("s2")), "{sessions:?}");
        }
    }

    mod when_the_pc_lists_log_lines_since_then {
        use super::*;

        fn lines(pc: &Env, since: &str) -> Vec<Value> {
            json(pc, &["log", "--since", since])["log_lines"]
                .as_array()
                .unwrap()
                .clone()
        }

        #[test]
        fn then_the_macs_line_is_listed() {
            let (_service, _mac, pc, before) = act();

            let texts: Vec<Value> = lines(&pc, &before)
                .iter()
                .map(|line| line["text"].clone())
                .collect();

            assert_eq!(texts, [Value::from("Parsed on the mac.")]);
        }

        #[test]
        fn then_it_shows_the_time_it_was_written() {
            let (_service, _mac, pc, before) = act();

            assert_eq!(lines(&pc, &before)[0]["written_at"], LONG_AGO);
        }
    }
}

mod given_the_pc_logged_a_line_before_receiving_the_macs_older_rename {
    use super::*;

    /// The mac renames e1, written long ago as the service holds it; the pc
    /// logs a line before catching up, then catches up: the rename is e1's
    /// version 2, received here after the pc's line.
    fn act() -> (SyncService, Env, Env) {
        let (service, mac, pc) = setup();
        json_in(
            &mac,
            "s1",
            &["entry", "edit", "e1", "--title", "Parse every file"],
        );
        let rename = last_op(&mac);
        mac.ok(&["sync", "now"]);
        written_long_ago(&service, &rename);
        json_in(&pc, "p1", &["log", "add", "Logged on the pc first."]);
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    mod when_the_pc_lists_log_lines_since_e1s_version_2 {
        use super::*;

        #[test]
        fn then_its_own_earlier_line_isnt_listed() {
            let (_service, _mac, pc) = act();

            let lines = json(&pc, &["log", "--since", "e1@2"]);

            assert_eq!(lines["log_lines"], Value::Array(Vec::new()));
        }
    }
}

mod given_the_pcs_clock_stepped_back_since_it_received_e1s_version_5 {
    use super::*;

    /// A time after any test runs, to stand for every time the pc stamped
    /// so far once its clock has stepped back behind them.
    const LATER: &str = "2099-01-01T00:00:00Z";

    /// The mac edits e1 up to version 5 and the pc receives them; the pc's
    /// clock then steps back behind every time it stamped, and the mac's
    /// next line arrives in a later catch-up.
    fn act() -> (SyncService, Env, Env) {
        let (service, mac, pc) = setup();
        for title in ["Parse two", "Parse three", "Parse four", "Parse five"] {
            json_in(&mac, "s1", &["entry", "edit", "e1", "--title", title]);
        }
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        let later = orcnotes_core::clock::parse_rfc3339(LATER).unwrap();
        let conn = rusqlite::Connection::open(pc.data.join("orcnotes.db")).unwrap();
        conn.execute("UPDATE sync_applied SET applied_at = ?1", [&later])
            .unwrap();
        conn.execute("UPDATE entry_versions SET applied_at = ?1", [&later])
            .unwrap();
        json_in(&mac, "s1", &["log", "add", "Parsed after version 5."]);
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    mod when_the_pc_lists_log_lines_since_e1s_version_5 {
        use super::*;

        #[test]
        fn then_the_macs_later_line_is_listed() {
            let (_service, _mac, pc) = act();

            let texts: Vec<Value> = json(&pc, &["log", "--since", "e1@5"])["log_lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| line["text"].clone())
                .collect();

            assert_eq!(texts, [Value::from("Parsed after version 5.")]);
        }
    }
}
