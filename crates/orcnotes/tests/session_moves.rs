//! Sessions across machines (sync-service FR-021, AC-018, AC-020), through
//! the in-process sync service: the mac, whose workspace `repo` is, with
//! the session s1; the pc, a checkout of the same repository that links it,
//! with the session p1 and the harness `pi` registered only there; and the
//! box, which doesn't link `repo` and holds the mac's work in its copy.
//!
//! A session runs on one machine. `session resume --reason --harness` on a
//! machine that links its workspace moves it there; a write in it, and
//! `session keep` or `close` on it, from any other machine is refused with
//! `SESSION_ON_OTHER_MACHINE`, and a write the old machine queued before it
//! learned of the move becomes a sync conflict.

mod support;

use orcnotes_core::clock;
use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

const ORIGIN: &str = "git@github.com:Acme/App.git";
const MOVED: &str = "The mac is off for the night; the pc carries on.";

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

/// The three machines, caught up.
struct Machines {
    _service: SyncService,
    mac: Env,
    pc: Env,
    bx: Env,
}

impl Machines {
    /// Each machine syncs, in the order mac, pc, box, and the mac and pc
    /// once more, so every machine has received every operation.
    fn sync_all(&self) {
        for env in [&self.mac, &self.pc, &self.bx, &self.mac, &self.pc] {
            env.ok(&["sync", "now"]);
        }
    }
}

/// The mac, with the workspace `repo`, its session s1 and the entry e1; the
/// pc, linked to it, with its session p1 and the harness `pi`; and the box;
/// all caught up.
fn setup() -> Machines {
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
    pc.ok(&["harness", "add", "pi", "--name", "Pi"]);
    pc.ok(&["session", "start", "p1", "--harness", "codex"]);
    pc.ack_pending("p1");
    pc.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("box");
    let bx = Env::new();
    connect(&bx, &service, &token);
    let machines = Machines {
        _service: service,
        mac,
        pc,
        bx,
    };
    machines.sync_all();
    machines
}

/// Runs a command with `--json`, whatever its outcome, and returns its
/// envelope.
fn envelope(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run(&all).json()
}

/// Runs a command with `--json`, requiring success, and returns its data.
fn data(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()["data"].clone()
}

/// The error of a command that must be refused.
fn refused(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_ne!(run.code, 0, "{all:?} succeeded: {}", run.stdout);
    run.json()["error"].clone()
}

/// `session resume s1 --reason MOVED --harness pi` on `env`.
fn move_s1(env: &Env) -> Value {
    envelope(
        env,
        &[
            "session",
            "resume",
            "s1",
            "--reason",
            MOVED,
            "--harness",
            "pi",
        ],
    )
}

/// The machine `env` shows the session `name` running on.
fn machine_of(env: &Env, name: &str) -> Value {
    data(env, &["session", "show", name])["session"]["machine"]["name"].clone()
}

/// The texts of the log lines `env` holds of the workspace.
fn log_texts(env: &Env) -> Vec<String> {
    data(env, &["log"])["log_lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap().to_owned())
        .collect()
}

/// The sync conflicts `env` lists.
fn conflicts(env: &Env) -> Vec<Value> {
    data(env, &["sync", "show"])["conflicts"]
        .as_array()
        .unwrap()
        .clone()
}

/// Runs on `env` the first command in a refusal's `message` that holds
/// `needle`, as the message prints it in backquotes, with `<why>` and
/// `<harness>` filled in, and returns its envelope.
fn follow(env: &Env, message: &Value, needle: &str, harness: &str) -> Value {
    let message = message.as_str().unwrap();
    let advised = message
        .split('`')
        .skip(1)
        .step_by(2)
        .find(|span| span.contains(needle))
        .unwrap_or_else(|| panic!("no `{needle}` in {message}"));
    let filled = advised
        .replace("<why>", "'Following the advice.'")
        .replace("<harness>", harness);
    let words = support::shell_words(&filled);
    let mut all = vec!["--json"];
    all.extend(words.iter().skip(1).map(String::as_str));
    env.run(&all).json()
}

/// The IDs of the sync conflicts `env` lists.
fn ids(env: &Env) -> Vec<Value> {
    conflicts(env)
        .iter()
        .map(|conflict| conflict["id"].clone())
        .collect()
}

/// The ID of the one sync conflict the mac lists.
fn the_macs_conflict(machines: &Machines) -> Value {
    let listed = ids(&machines.mac);
    assert_eq!(listed.len(), 1, "{listed:?}");
    listed[0].clone()
}

/// How many operations `env`'s outbox holds.
fn outbox_len(env: &Env) -> i64 {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM sync_outbox", [], |row| row.get(0))
        .unwrap()
}

/// Marks `env`'s last send failed just now, so its next writes queue
/// rather than send, as an offline machine's do.
fn go_offline(env: &Env) {
    env.sql(&format!(
        "INSERT INTO sync_state (key, value) VALUES ('{}', '{}')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        orcnotes_core::sync::outbox::SEND_FAILED_KEY,
        clock::now()
    ));
}

/// Marks `env`'s session `name` last active `seconds` ago.
fn age_session(env: &Env, name: &str, seconds: i64) {
    env.sql(&format!(
        "UPDATE sessions SET last_activity_at = '{}' WHERE name = '{name}'",
        clock::seconds_ago(seconds)
    ));
}

mod given_the_macs_session_s1_on_the_pc {
    use super::*;

    mod when_the_pc_resumes_it_with_a_reason_and_a_harness {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = setup();
            let resumed = move_s1(&machines.pc);
            (machines, resumed)
        }

        #[test]
        fn then_it_resumes() {
            let (_machines, resumed) = act();

            assert_eq!(resumed["ok"], true, "{resumed}");
        }

        #[test]
        fn then_it_runs_on_the_pc() {
            let (machines, _) = act();

            assert_eq!(machine_of(&machines.pc, "s1"), "pc");
        }

        #[test]
        fn then_it_runs_in_the_harness_registered_on_the_pc() {
            let (machines, _) = act();

            let shown = data(&machines.pc, &["session", "show", "s1"]);

            assert_eq!(shown["session"]["harness"], "pi");
        }

        #[test]
        fn then_its_resume_event_keeps_the_reason() {
            let (machines, _) = act();

            let events = data(&machines.pc, &["session", "show", "s1"])["events"].clone();

            assert!(
                events
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|event| event["kind"] == "resumed" && event["reason"] == MOVED),
                "{events}"
            );
        }

        #[test]
        fn then_the_mac_shows_it_on_the_pc() {
            let (machines, _) = act();
            machines.sync_all();

            assert_eq!(machine_of(&machines.mac, "s1"), "pc");
        }

        #[test]
        fn then_a_write_in_it_on_the_pc_is_applied() {
            let (machines, _) = act();
            machines.pc.ack_pending("s1");

            let logged = envelope(
                &machines.pc,
                &["--session", "s1", "log", "add", "Picked up on the pc."],
            );

            assert_eq!(logged["ok"], true, "{logged}");
        }

        #[test]
        fn then_a_write_in_it_on_the_mac_is_refused_as_on_another_machine() {
            let (machines, _) = act();
            machines.sync_all();

            let error = refused(
                &machines.mac,
                &["--session", "s1", "log", "add", "Still here."],
            );

            assert_eq!(error["code"], "SESSION_ON_OTHER_MACHINE");
        }

        #[test]
        fn then_the_macs_refusal_names_the_pc() {
            let (machines, _) = act();
            machines.sync_all();

            let error = refused(
                &machines.mac,
                &["--session", "s1", "log", "add", "Still here."],
            );

            assert_eq!(error["details"]["machine"], "pc");
        }

        #[test]
        fn then_the_mac_holds_no_conflict() {
            let (machines, _) = act();
            machines.sync_all();

            assert_eq!(conflicts(&machines.mac), Vec::<Value>::new());
        }
    }

    mod when_the_pc_resumes_it_without_a_reason {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = setup();
            let resumed = envelope(
                &machines.pc,
                &["session", "resume", "s1", "--harness", "pi"],
            );
            (machines, resumed)
        }

        #[test]
        fn then_it_is_refused_as_reason_required() {
            let (_machines, resumed) = act();

            assert_eq!(resumed["error"]["code"], "REASON_REQUIRED");
        }

        #[test]
        fn then_it_still_runs_on_the_mac() {
            let (machines, _) = act();

            assert_eq!(machine_of(&machines.pc, "s1"), "mac");
        }
    }

    mod when_the_pc_writes_in_it {
        use super::*;

        #[test]
        fn then_it_is_refused_as_on_another_machine() {
            let machines = setup();

            let error = refused(
                &machines.pc,
                &["--session", "s1", "log", "add", "From the pc."],
            );

            assert_eq!(error["code"], "SESSION_ON_OTHER_MACHINE");
        }

        #[test]
        fn then_the_refusal_names_the_mac() {
            let machines = setup();

            let error = refused(
                &machines.pc,
                &["--session", "s1", "log", "add", "From the pc."],
            );

            assert_eq!(error["details"]["machine"], "mac");
        }

        #[test]
        fn then_the_refusal_gives_the_resume_command_that_moves_it() {
            let machines = setup();

            let error = refused(
                &machines.pc,
                &["--session", "s1", "log", "add", "From the pc."],
            );

            assert!(
                error["message"]
                    .as_str()
                    .unwrap()
                    .contains("`orcnotes session resume s1 --reason <why> --harness <harness>`"),
                "{error}"
            );
        }
    }

    mod when_the_pc_keeps_it {
        use super::*;

        #[test]
        fn then_it_is_refused_as_on_another_machine() {
            let machines = setup();

            let error = refused(
                &machines.pc,
                &["session", "keep", "s1", "--reason", "Still in use."],
            );

            assert_eq!(error["code"], "SESSION_ON_OTHER_MACHINE");
        }
    }

    mod when_the_pc_closes_it {
        use super::*;

        #[test]
        fn then_it_is_refused_as_on_another_machine() {
            let machines = setup();

            let error = refused(&machines.pc, &["session", "close", "s1"]);

            assert_eq!(error["code"], "SESSION_ON_OTHER_MACHINE");
        }
    }

    mod when_the_pc_reopens_it {
        use super::*;

        #[test]
        fn then_it_is_refused_as_on_another_machine() {
            let machines = setup();

            let error = refused(
                &machines.pc,
                &["session", "reopen", "s1", "--reason", "Back to it."],
            );

            assert_eq!(error["code"], "SESSION_ON_OTHER_MACHINE");
        }
    }

    mod when_the_pc_deletes_it {
        use super::*;

        #[test]
        fn then_it_is_refused_as_on_another_machine() {
            let machines = setup();

            let error = refused(
                &machines.pc,
                &["session", "delete", "s1", "--reason", "Not needed."],
            );

            assert_eq!(error["code"], "SESSION_ON_OTHER_MACHINE");
        }
    }

    mod when_the_pcs_write_in_it_is_refused {
        use super::*;

        #[test]
        fn then_the_pc_records_no_operation() {
            let machines = setup();
            let before = outbox_len(&machines.pc);

            refused(
                &machines.pc,
                &["--session", "s1", "log", "add", "From the pc."],
            );

            assert_eq!(outbox_len(&machines.pc), before);
        }

        #[test]
        fn then_the_pc_holds_no_line_of_it() {
            let machines = setup();

            refused(
                &machines.pc,
                &["--session", "s1", "log", "add", "From the pc."],
            );

            assert!(!log_texts(&machines.pc).contains(&"From the pc.".to_owned()));
        }
    }
}

mod given_the_mac_queued_a_write_in_s1_before_the_pc_moved_it {
    use super::*;

    const QUEUED: &str = "Written on the mac, offline.";

    /// The mac logs a line in s1 offline; the pc moves s1 and sends it;
    /// then every machine catches up.
    fn act() -> Machines {
        let machines = setup();
        go_offline(&machines.mac);
        machines.mac.write(&["log", "add", QUEUED]);
        let moved = move_s1(&machines.pc);
        assert_eq!(moved["ok"], true, "{moved}");
        machines.pc.ok(&["sync", "now"]);
        machines.sync_all();
        machines
    }

    #[test]
    fn then_the_mac_lists_a_conflict_over_the_session_on_another_machine() {
        let machines = act();

        let codes: Vec<Value> = conflicts(&machines.mac)
            .iter()
            .map(|conflict| conflict["code"].clone())
            .collect();

        assert_eq!(codes, vec![Value::from("SESSION_ON_OTHER_MACHINE")]);
    }

    #[test]
    fn then_the_pc_lists_the_same_conflict() {
        let machines = act();

        assert_eq!(ids(&machines.pc), vec![the_macs_conflict(&machines)]);
    }

    #[test]
    fn then_the_boxs_copy_lists_the_same_conflict() {
        let machines = act();

        assert_eq!(ids(&machines.bx), vec![the_macs_conflict(&machines)]);
    }

    #[test]
    fn then_the_mac_holds_no_queued_line() {
        let machines = act();

        assert!(!log_texts(&machines.mac).contains(&QUEUED.to_owned()));
    }

    #[test]
    fn then_the_pc_holds_no_queued_line() {
        let machines = act();

        assert!(!log_texts(&machines.pc).contains(&QUEUED.to_owned()));
    }
}

mod given_s1_is_stale_on_the_mac {
    use super::*;

    const FOUR_DAYS: i64 = 4 * 86_400;

    /// The workspace's idle-after rule of 3d, and s1 last active four days
    /// ago on the pc.
    fn stale() -> Machines {
        let machines = setup();
        machines
            .mac
            .ok(&["--session", "s1", "workspace", "set", "--idle-after", "3d"]);
        machines.sync_all();
        age_session(&machines.pc, "s1", FOUR_DAYS);
        machines
    }

    #[test]
    fn when_the_pc_starts_a_session_then_it_starts() {
        let machines = stale();

        let started = envelope(
            &machines.pc,
            &["session", "start", "p2", "--harness", "codex"],
        );

        assert_eq!(started["ok"], true, "{started}");
    }

    #[test]
    fn when_the_pc_resumes_its_own_session_then_it_resumes() {
        let machines = stale();

        let resumed = envelope(
            &machines.pc,
            &["session", "resume", "p1", "--harness", "codex"],
        );

        assert_eq!(resumed["ok"], true, "{resumed}");
    }

    #[test]
    fn when_a_pc_session_is_stale_too_then_the_pcs_start_is_refused_as_stale_sessions() {
        let machines = stale();
        age_session(&machines.pc, "p1", FOUR_DAYS);

        let started = envelope(
            &machines.pc,
            &["session", "start", "p2", "--harness", "codex"],
        );

        assert_eq!(started["error"]["code"], "STALE_SESSIONS");
    }

    #[test]
    fn when_the_pc_lists_its_sessions_then_s1_is_shown_stale_on_the_mac() {
        let machines = stale();

        let listed = machines.pc.ok(&["session", "list"]).stdout;
        let line = listed
            .lines()
            .find(|line| line.starts_with("s1 "))
            .unwrap_or_default();

        assert!(
            line.contains(", on mac)") && line.ends_with("  stale"),
            "{listed}"
        );
    }
}

mod given_more_than_one_connected_machine {
    use super::*;

    const STEP: &str = "Review the parser in a subagent";

    #[test]
    fn when_an_entry_gets_a_subagents_next_step_on_no_machine_then_it_is_refused_as_invalid_input()
    {
        let machines = setup();

        let error = refused(
            &machines.pc,
            &[
                "--session",
                "p1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                STEP,
                "--next-by",
                "subagent",
            ],
        );

        assert_eq!(error["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_refusal_lists_the_connected_machines_then_it_names_each() {
        let machines = setup();

        let error = refused(
            &machines.pc,
            &[
                "--session",
                "p1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                STEP,
                "--next-by",
                "subagent",
            ],
        );

        assert_eq!(
            error["details"]["machines"],
            serde_json::json!(["box", "mac", "pc"])
        );
    }

    #[test]
    fn when_an_entrys_next_step_moves_to_a_subagent_on_no_machine_then_it_is_refused_as_invalid_input()
     {
        let machines = setup();
        let added = data(
            &machines.pc,
            &[
                "--session",
                "p1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Read it",
                "--next-by",
                "agent",
            ],
        );
        let id = added["entry"]["id"].as_str().unwrap().to_owned();

        let error = refused(
            &machines.pc,
            &[
                "--session",
                "p1",
                "entry",
                "next",
                &id,
                "--next-step",
                STEP,
                "--next-by",
                "subagent",
            ],
        );

        assert_eq!(error["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_an_entry_gets_a_subagents_next_step_on_a_named_machine_then_it_is_added() {
        let machines = setup();

        let added = envelope(
            &machines.pc,
            &[
                "--session",
                "p1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                STEP,
                "--next-by",
                "subagent",
                "--runs-on",
                "pc",
            ],
        );

        assert_eq!(added["ok"], true, "{added}");
    }
}

mod given_one_connected_machine {
    use super::*;

    #[test]
    fn when_an_entry_gets_a_subagents_next_step_on_no_machine_then_it_is_added() {
        let service = SyncService::start();
        let (_, token) = service.add_machine("mac");
        let mac = Env::with_session();
        connect(&mac, &service, &token);
        mac.ok(&["sync", "now"]);

        let added = envelope(
            &mac,
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Review the parser in a subagent",
                "--next-by",
                "subagent",
            ],
        );

        assert_eq!(added["ok"], true, "{added}");
    }
}

mod given_the_box_which_doesnt_link_repo {
    use super::*;

    #[test]
    fn when_it_resumes_s1_in_repo_then_it_is_refused_as_workspace_on_other_machine() {
        let machines = setup();

        let resumed = machines
            .bx
            .run_with(
                &machines.bx.outside(),
                &[
                    "--json",
                    "--workspace",
                    "repo",
                    "session",
                    "resume",
                    "s1",
                    "--reason",
                    MOVED,
                    "--harness",
                    "claude-code",
                ],
                &[],
            )
            .json();

        assert_eq!(resumed["error"]["code"], "WORKSPACE_ON_OTHER_MACHINE");
    }
}

/// A machine removed and added again writes under a new identity, so its
/// sessions name its earlier one everywhere else: as on the pc here, where
/// s1 names an earlier identity of the mac, which no resume moved it to.
mod given_s1_names_an_earlier_identity_of_the_mac_on_the_pc {
    use super::*;

    const LINE: &str = "Written under the mac's new identity.";

    fn act() -> Machines {
        let machines = setup();
        machines.pc.sql(&format!(
            "INSERT INTO machines (gid, name, kind, added_at)
                 VALUES ('0193b000-0000-7000-8000-0000000000aa', 'mac-before', 'connected', '{now}');
             UPDATE sessions SET machine_id = last_insert_rowid() WHERE name = 's1';",
            now = clock::now()
        ));
        machines.mac.write(&["log", "add", LINE]);
        machines.sync_all();
        machines
    }

    #[test]
    fn when_the_mac_writes_in_it_then_the_pc_applies_the_write() {
        let machines = act();

        assert!(log_texts(&machines.pc).contains(&LINE.to_owned()));
    }

    #[test]
    fn when_the_mac_writes_in_it_then_the_pc_lists_no_conflict() {
        let machines = act();

        assert_eq!(conflicts(&machines.pc), Vec::<Value>::new());
    }
}

/// Review round 1 of #234, H1 and M1: the mac logs two lines in s1
/// offline; the pc moves s1, then logs a line in it offline too; the mac's
/// lines reach the service before the pc's, so the mac's first line
/// conflicts and the pc's line is numbered after both.
mod given_the_pc_wrote_in_s1_after_moving_it_and_the_macs_queued_lines_conflict {
    use super::*;

    const QUEUED: [&str; 2] = ["The mac's first line.", "The mac's second line."];
    const PCS: &str = "The pc's line after the move.";

    fn act() -> Machines {
        let machines = setup();
        go_offline(&machines.mac);
        for line in QUEUED {
            machines.mac.write(&["log", "add", line]);
        }
        let moved = move_s1(&machines.pc);
        assert_eq!(moved["ok"], true, "{moved}");
        machines.pc.ack_pending("s1");
        machines.pc.ok(&["sync", "now"]);
        go_offline(&machines.pc);
        data(&machines.pc, &["--session", "s1", "log", "add", PCS]);
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        machines.sync_all();
        machines
    }

    /// The mac drops its conflict, and every machine catches up.
    fn dropped() -> Machines {
        let machines = act();
        let id = the_macs_conflict(&machines);
        machines.mac.ok(&[
            "sync",
            "settle",
            id.as_str().unwrap(),
            "--drop",
            "--reason",
            "s1 runs on the pc now.",
        ]);
        machines.sync_all();
        machines
    }

    #[test]
    fn then_the_conflict_holds_only_the_macs_two_lines() {
        let machines = act();

        let held = conflicts(&machines.pc)[0]["held"].as_array().unwrap().len();

        assert_eq!(held, 2);
    }

    #[test]
    fn then_the_pc_holds_its_line() {
        let machines = act();

        assert!(log_texts(&machines.pc).contains(&PCS.to_owned()));
    }

    #[test]
    fn then_the_mac_holds_the_pcs_line() {
        let machines = act();

        assert!(log_texts(&machines.mac).contains(&PCS.to_owned()));
    }

    #[test]
    fn then_the_boxs_copy_holds_the_pcs_line() {
        let machines = act();

        assert!(mac_copy_texts(&machines).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_mac_drops_it_then_the_pc_still_holds_its_line() {
        let machines = dropped();

        assert!(log_texts(&machines.pc).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_mac_drops_it_then_the_mac_still_holds_the_pcs_line() {
        let machines = dropped();

        assert!(log_texts(&machines.mac).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_mac_drops_it_then_the_boxs_copy_still_holds_the_pcs_line() {
        let machines = dropped();

        assert!(mac_copy_texts(&machines).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_mac_drops_it_then_no_machine_holds_the_macs_lines() {
        let machines = dropped();

        let texts: Vec<String> = [&machines.mac, &machines.pc]
            .into_iter()
            .flat_map(log_texts)
            .chain(mac_copy_texts(&machines))
            .collect();

        assert!(
            QUEUED
                .iter()
                .all(|line| !texts.contains(&(*line).to_owned())),
            "{texts:?}"
        );
    }

    #[test]
    fn then_the_mac_is_offered_only_the_drop() {
        let machines = act();
        let id = the_macs_conflict(&machines);

        assert_eq!(
            conflicts(&machines.mac)[0]["commands"],
            serde_json::json!([format!(
                "orcnotes sync settle {} --drop --reason <why>",
                id.as_str().unwrap()
            )])
        );
    }

    #[test]
    fn when_the_mac_redoes_it_then_it_is_refused_as_invalid_input() {
        let machines = act();
        let id = the_macs_conflict(&machines);

        let error = refused(
            &machines.mac,
            &[
                "sync",
                "settle",
                id.as_str().unwrap(),
                "--redo",
                "--reason",
                "Try again.",
            ],
        );

        assert_eq!(error["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_pc_settles_the_macs_conflict_then_it_is_refused_as_invalid_input() {
        let machines = act();
        let id = the_macs_conflict(&machines);

        let error = refused(
            &machines.pc,
            &[
                "sync",
                "settle",
                id.as_str().unwrap(),
                "--drop",
                "--reason",
                "s1 runs here now.",
            ],
        );

        assert_eq!(error["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_pc_settles_the_macs_conflict_then_the_refusal_offers_only_the_drop_on_the_mac() {
        let machines = act();
        let id = the_macs_conflict(&machines);
        let id = id.as_str().unwrap();

        let error = refused(
            &machines.pc,
            &[
                "sync",
                "settle",
                id,
                "--drop",
                "--reason",
                "s1 runs here now.",
            ],
        );

        assert!(
            error["message"].as_str().unwrap().ends_with(&format!(
                ": run `orcnotes sync settle {id} --drop --reason <why>` on mac"
            )),
            "{error}"
        );
    }

    #[test]
    fn when_the_mac_follows_its_held_refusals_advice_then_it_lists_no_conflict() {
        let machines = act();
        let error = refused(
            &machines.mac,
            &["--session", "s1", "log", "add", "Still the mac."],
        );

        follow(
            &machines.mac,
            &error["message"],
            "sync settle",
            "claude-code",
        );

        assert_eq!(conflicts(&machines.mac), Vec::<Value>::new(), "{error}");
    }

    #[test]
    fn when_the_mac_follows_its_refusals_advice_after_the_drop_then_s1_runs_on_the_mac() {
        let machines = dropped();
        let error = refused(
            &machines.mac,
            &["--session", "s1", "log", "add", "Still the mac."],
        );

        follow(
            &machines.mac,
            &error["message"],
            "session resume",
            "claude-code",
        );

        assert_eq!(machine_of(&machines.mac, "s1"), "mac");
    }

    #[test]
    fn when_the_mac_writes_in_s1_again_then_it_is_refused_as_held() {
        let machines = act();

        let error = refused(
            &machines.mac,
            &["--session", "s1", "log", "add", "Still the mac."],
        );

        assert_eq!(error["code"], "SYNC_CONFLICT_PENDING");
    }

    #[test]
    fn when_the_pc_writes_in_s1_again_then_it_is_applied() {
        let machines = act();

        let logged = envelope(
            &machines.pc,
            &["--session", "s1", "log", "add", "The pc carries on."],
        );

        assert_eq!(logged["ok"], true, "{logged}");
    }

    #[test]
    fn when_the_pc_closes_s1_then_it_closes() {
        let machines = act();
        data(
            &machines.pc,
            &[
                "--session",
                "s1",
                "entry",
                "status",
                "e1",
                "dropped",
                "--reason",
                "Shipped elsewhere.",
            ],
        );
        machines.pc.ack_close("s1");

        let closed = envelope(&machines.pc, &["session", "close", "s1"]);

        assert_eq!(closed["ok"], true, "{closed}");
    }

    #[test]
    fn when_s1_goes_stale_on_the_pc_then_keeping_it_lets_the_pc_start_a_session() {
        let machines = act();
        data(
            &machines.pc,
            &["--session", "p1", "workspace", "set", "--idle-after", "3d"],
        );
        age_session(&machines.pc, "s1", 4 * 86_400);
        machines
            .pc
            .ok(&["session", "keep", "s1", "--reason", "Still in use."]);

        let started = envelope(
            &machines.pc,
            &["session", "start", "p2", "--harness", "codex"],
        );

        assert_eq!(started["ok"], true, "{started}");
    }
}

/// Adds an entry in `env`'s session `session`, syncs, and returns its ID.
fn add_entry(env: &Env, session: &str) -> String {
    let added = data(
        env,
        &[
            "--session",
            session,
            "entry",
            "add",
            "Ship the lexer",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    env.ok(&["sync", "now"]);
    added["entry"]["id"].as_str().unwrap().to_owned()
}

/// Drops and deletes the entry `id` in `env`'s session `session`, and
/// syncs.
fn delete_entry(env: &Env, session: &str, id: &str) {
    data(
        env,
        &[
            "--session",
            session,
            "entry",
            "status",
            id,
            "dropped",
            "--reason",
            "Shipped elsewhere.",
        ],
    );
    data(
        env,
        &[
            "--session",
            session,
            "entry",
            "delete",
            id,
            "--reason",
            "Shipped.",
        ],
    );
    env.ok(&["sync", "now"]);
}

/// The conflict with `code` that `env` lists.
fn conflict_coded(env: &Env, code: &str) -> Value {
    conflicts(env)
        .into_iter()
        .find(|conflict| conflict["code"] == code)
        .unwrap_or_else(|| panic!("{env:?} lists no {code} conflict", env = conflicts(env)))
}

/// The texts of the log lines the box's copy of the mac holds.
fn mac_copy_texts(machines: &Machines) -> Vec<String> {
    data(
        &machines.bx,
        &["--machine", "mac", "--workspace", "repo", "log"],
    )["log_lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap().to_owned())
        .collect()
}

/// Review round 2 of #234, H1, scenario A: the pc deletes an entry of its
/// own; the mac, offline, logs about it in s1; the pc, offline, moves s1 and logs a
/// line in it. The mac's line, numbered before the move, is refused as
/// `ENTRY_DELETED`.
mod given_the_mac_logged_about_an_entry_the_pc_deleted_before_the_pc_moved_s1 {
    use super::*;

    const MACS: &str = "The mac's line about the parser.";
    const PCS: &str = "The pc's line after the move.";

    fn act() -> Machines {
        act_with_entry().0
    }

    /// The machines, and the ID of the pc's deleted entry.
    fn act_with_entry() -> (Machines, String) {
        let machines = setup();
        let id = add_entry(&machines.pc, "p1");
        machines.sync_all();
        delete_entry(&machines.pc, "p1", &id);
        go_offline(&machines.mac);
        data(
            &machines.mac,
            &["--session", "s1", "log", "add", MACS, "--entry", &id],
        );
        go_offline(&machines.pc);
        let moved = move_s1(&machines.pc);
        assert_eq!(moved["ok"], true, "{moved}");
        machines.pc.ack_pending("s1");
        data(&machines.pc, &["--session", "s1", "log", "add", PCS]);
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        machines.sync_all();
        (machines, id)
    }

    /// The pc restores its entry, and every machine catches up (review
    /// round 3 of #234, L1).
    fn restored() -> Machines {
        let (machines, id) = act_with_entry();
        data(
            &machines.pc,
            &[
                "--session",
                "p1",
                "entry",
                "restore",
                &id,
                "--reason",
                "The mac still logs it.",
            ],
        );
        machines.sync_all();
        machines
    }

    /// The mac drops its conflict, and every machine catches up.
    fn dropped() -> Machines {
        let machines = act();
        let id = the_macs_conflict(&machines);
        machines.mac.ok(&[
            "sync",
            "settle",
            id.as_str().unwrap(),
            "--drop",
            "--reason",
            "The entry is gone.",
        ]);
        machines.sync_all();
        machines
    }

    #[test]
    fn then_the_conflict_holds_only_the_macs_line() {
        let machines = act();

        let held = conflict_coded(&machines.pc, "ENTRY_DELETED")["held"]
            .as_array()
            .unwrap()
            .len();

        assert_eq!(held, 1);
    }

    #[test]
    fn then_the_pc_holds_its_line() {
        let machines = act();

        assert!(log_texts(&machines.pc).contains(&PCS.to_owned()));
    }

    #[test]
    fn then_the_mac_holds_the_pcs_line() {
        let machines = act();

        assert!(log_texts(&machines.mac).contains(&PCS.to_owned()));
    }

    #[test]
    fn then_the_boxs_copy_holds_the_pcs_line() {
        let machines = act();

        assert!(mac_copy_texts(&machines).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_pc_writes_in_s1_again_then_it_is_applied() {
        let machines = act();

        let logged = envelope(
            &machines.pc,
            &["--session", "s1", "log", "add", "The pc carries on."],
        );

        assert_eq!(logged["ok"], true, "{logged}");
    }

    #[test]
    fn when_the_mac_drops_it_then_the_pc_still_holds_its_line() {
        let machines = dropped();

        assert!(log_texts(&machines.pc).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_mac_drops_it_then_the_mac_still_holds_the_pcs_line() {
        let machines = dropped();

        assert!(log_texts(&machines.mac).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_mac_drops_it_then_the_boxs_copy_still_holds_the_pcs_line() {
        let machines = dropped();

        assert!(mac_copy_texts(&machines).contains(&PCS.to_owned()));
    }
    #[test]
    fn when_the_pc_restores_the_entry_then_the_mac_is_offered_only_the_drop() {
        let machines = restored();
        let id = the_macs_conflict(&machines);

        assert_eq!(
            conflicts(&machines.mac)[0]["commands"],
            serde_json::json!([format!(
                "orcnotes sync settle {} --drop --reason <why>",
                id.as_str().unwrap()
            )])
        );
    }

    #[test]
    fn when_the_pc_restores_the_entry_then_the_macs_redo_is_refused_as_invalid_input() {
        let machines = restored();
        let id = the_macs_conflict(&machines);

        let error = refused(
            &machines.mac,
            &[
                "sync",
                "settle",
                id.as_str().unwrap(),
                "--redo",
                "--reason",
                "The entry is back.",
            ],
        );

        assert_eq!(error["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_pc_restores_the_entry_then_the_macs_held_refusals_advice_settles_it() {
        let machines = restored();
        let error = refused(
            &machines.mac,
            &["--session", "s1", "log", "add", "Still the mac."],
        );

        follow(
            &machines.mac,
            &error["message"],
            "sync settle",
            "claude-code",
        );

        assert_eq!(conflicts(&machines.mac), Vec::<Value>::new(), "{error}");
    }
}

/// Review round 2 of #234, H1, scenario B: the pc, offline, moves s1; the
/// mac deletes an entry of its session s2, then, offline, logs a line in
/// s1; the pc logs about the entry in s1 and sends first. The pc's line is
/// refused as `ENTRY_DELETED`, and the mac's, numbered after it, as
/// `SESSION_ON_OTHER_MACHINE`.
mod given_the_pc_logged_about_an_entry_the_mac_deleted_after_moving_s1 {
    use super::*;

    const PCS: &str = "The pc's line about the parser.";
    const MACS: &str = "The mac's line after the move.";

    /// The machines, and the ID of the mac's deleted entry.
    fn act() -> (Machines, String) {
        let machines = setup();
        machines
            .mac
            .ok(&["session", "start", "s2", "--harness", "claude-code"]);
        machines.mac.ack_pending("s2");
        let id = add_entry(&machines.mac, "s2");
        machines.sync_all();
        go_offline(&machines.pc);
        let moved = move_s1(&machines.pc);
        assert_eq!(moved["ok"], true, "{moved}");
        machines.pc.ack_pending("s1");
        delete_entry(&machines.mac, "s2", &id);
        go_offline(&machines.mac);
        data(&machines.mac, &["--session", "s1", "log", "add", MACS]);
        data(
            &machines.pc,
            &["--session", "s1", "log", "add", PCS, "--entry", &id],
        );
        machines.pc.ok(&["sync", "now"]);
        machines.mac.ok(&["sync", "now"]);
        machines.sync_all();
        (machines, id)
    }

    /// The mac restores the entry, then the pc redoes its conflict, and every
    /// machine catches up; returns the redo's envelope.
    fn redone() -> (Machines, Value) {
        let (machines, entry) = act();
        data(
            &machines.mac,
            &[
                "--session",
                "s2",
                "entry",
                "restore",
                &entry,
                "--reason",
                "The pc still logs it.",
            ],
        );
        machines.sync_all();
        let id = conflict_coded(&machines.pc, "ENTRY_DELETED")["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let settled = envelope(
            &machines.pc,
            &[
                "sync",
                "settle",
                &id,
                "--redo",
                "--reason",
                "The entry is back.",
            ],
        );
        machines.sync_all();
        (machines, settled)
    }

    #[test]
    fn then_the_pcs_conflict_holds_only_its_line() {
        let (machines, _) = act();

        let held = conflict_coded(&machines.pc, "ENTRY_DELETED")["held"]
            .as_array()
            .unwrap()
            .len();

        assert_eq!(held, 1);
    }

    #[test]
    fn then_the_mac_lists_a_conflict_over_its_line_in_the_moved_session() {
        let (machines, _) = act();

        let conflict = conflict_coded(&machines.mac, "SESSION_ON_OTHER_MACHINE");

        assert_eq!(conflict["machine"], "mac", "{conflict}");
    }

    #[test]
    fn when_the_mac_restores_the_entry_and_the_pc_redoes_its_conflict_then_it_is_settled() {
        let (_machines, settled) = redone();

        assert_eq!(settled["ok"], true, "{settled}");
    }

    #[test]
    fn when_the_pc_redoes_its_conflict_then_the_pc_holds_its_line() {
        let (machines, _) = redone();

        assert!(log_texts(&machines.pc).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_pc_redoes_its_conflict_then_the_mac_holds_the_pcs_line() {
        let (machines, _) = redone();

        assert!(log_texts(&machines.mac).contains(&PCS.to_owned()));
    }

    #[test]
    fn when_the_pc_redoes_its_conflict_then_the_boxs_copy_holds_the_pcs_line() {
        let (machines, _) = redone();

        assert!(mac_copy_texts(&machines).contains(&PCS.to_owned()));
    }
}

/// Review round 1 of #234, M2: the mac, offline, resumes its own s1 with
/// a reason; the pc moves s1 and sends the move first.
mod given_the_mac_queued_a_resume_of_s1_with_a_reason_before_the_pc_moved_it {
    use super::*;

    fn act() -> Machines {
        let machines = setup();
        go_offline(&machines.mac);
        machines.mac.ok(&[
            "session",
            "resume",
            "s1",
            "--reason",
            "Back after compaction.",
            "--harness",
            "claude-code",
        ]);
        let moved = move_s1(&machines.pc);
        assert_eq!(moved["ok"], true, "{moved}");
        machines.pc.ok(&["sync", "now"]);
        machines.sync_all();
        machines
    }

    #[test]
    fn then_s1_runs_on_the_pc_there() {
        let machines = act();

        assert_eq!(machine_of(&machines.pc, "s1"), "pc");
    }

    #[test]
    fn then_s1_runs_on_the_pc_on_the_mac() {
        let machines = act();

        assert_eq!(machine_of(&machines.mac, "s1"), "pc");
    }

    #[test]
    fn then_the_mac_lists_a_conflict_over_its_resume() {
        let machines = act();

        let listed: Vec<(Value, Value)> = conflicts(&machines.mac)
            .iter()
            .map(|conflict| (conflict["kind"].clone(), conflict["code"].clone()))
            .collect();

        assert_eq!(
            listed,
            vec![(
                Value::from("session.resume"),
                Value::from("SESSION_ON_OTHER_MACHINE")
            )]
        );
    }
}

/// Review round 1 of #234, L1: the mac's session `night shift`, whose name
/// is two shell words.
mod given_the_macs_session_night_shift_on_the_pc {
    use super::*;

    const NAME: &str = "night shift";

    fn night_shift() -> Machines {
        let machines = setup();
        machines
            .mac
            .ok(&["session", "start", NAME, "--harness", "claude-code"]);
        machines.mac.ack_pending(NAME);
        machines.sync_all();
        machines
    }

    #[test]
    fn when_the_pc_resumes_it_without_a_reason_then_the_advised_resume_runs_as_printed() {
        let machines = night_shift();
        let error = refused(
            &machines.pc,
            &["session", "resume", NAME, "--harness", "pi"],
        );

        let resumed = follow(&machines.pc, &error["message"], "session resume", "pi");

        assert_eq!(resumed["ok"], true, "{resumed}");
    }

    #[test]
    fn when_the_pc_writes_in_it_then_the_advised_resume_runs_as_printed() {
        let machines = night_shift();
        let error = refused(
            &machines.pc,
            &["--session", NAME, "log", "add", "From the pc."],
        );

        let resumed = follow(&machines.pc, &error["message"], "session resume", "pi");

        assert_eq!(resumed["ok"], true, "{resumed}");
    }
}
