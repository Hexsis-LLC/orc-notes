//! A machine whose database is restored from an earlier backup, while the
//! sync service and the other machines hold what it wrote after it (issue
//! #287).

mod support;

use rusqlite::Connection;
use serde_json::Value;
use support::sync_service::SyncService;
use support::terminal::{Stdout, run_at_terminal};
use support::{Env, Run};

mod given_a_machine_restored_from_a_backup_taken_before_it_logged_a_line {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::start();
        machines.log("Lost.");
        machines.read();
        machines.restore();
        machines
    }

    #[test]
    fn when_it_logs_another_then_the_write_names_the_command_that_syncs_it() {
        let written = setup().log("After.");

        let reason = written.json()["sync"]["reason"].to_string();
        assert!(reason.contains("`orcnotes sync now`"), "{reason}");
    }

    mod when_it_syncs {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = setup();
            let synced = machines.sync();
            (machines, synced)
        }

        #[test]
        fn then_it_says_which_line_it_no_longer_has() {
            let (_, synced) = act();

            assert_eq!(lost(&synced), ["Lost."], "{synced}");
        }

        #[test]
        fn then_it_names_the_workspace_it_shared_again() {
            let (_, synced) = act();

            assert_eq!(synced["data"]["restored"]["shared"][0], "app", "{synced}");
        }

        #[test]
        fn then_its_shares_have_version_1_bodies_as_a_first_share_has() {
            let (machines, _) = act();

            let shares = machines.service_rows(
                "SELECT DISTINCT json_extract(envelope, '$.body.v') || ' ' ||
                        (json_type(envelope, '$.body.linked') IS NULL
                         AND json_type(envelope, '$.body.prior') IS NULL
                         AND json_type(envelope, '$.body.left') IS NULL)
                   FROM operations WHERE kind = 'workspace.snapshot'",
            );
            assert_eq!(shares, ["1 1"]);
        }

        #[test]
        fn then_its_next_sync_says_nothing_of_it() {
            let (machines, _) = act();

            assert!(machines.sync()["data"]["restored"].is_null());
        }
    }

    mod when_it_syncs_and_logs_another {
        use super::*;

        fn act() -> (Machines, Run) {
            let machines = setup();
            machines.sync();
            let written = machines.log("After.");
            machines.read();
            (machines, written)
        }

        #[test]
        fn then_the_write_is_sent() {
            let (_, written) = act();

            assert_eq!(written.json()["sync"]["state"], "sent", "{written:?}");
        }

        #[test]
        fn then_the_other_machines_copy_holds_what_it_has() {
            let (machines, _) = act();

            assert_eq!(machines.copied_lines(), ["After."]);
        }
    }

    #[test]
    fn when_the_service_fails_after_it_shares_again_then_the_next_sync_says_what_it_lost() {
        let machines = setup();
        machines.service.execute(
            "CREATE TRIGGER full BEFORE INSERT ON operations
             BEGIN SELECT RAISE(ABORT, 'full'); END;",
        );
        let failed = machines.mac.run(&["sync", "now"]);
        machines.service.execute("DROP TRIGGER full;");

        let synced = machines.sync();

        assert!(failed.code != 0 && lost(&synced) == ["Lost."], "{synced}");
    }
}

mod given_a_machine_that_wrote_offline_after_it_was_restored {
    use super::*;

    /// It wrote more since than it lost, so its count is past the service's.
    fn setup() -> Machines {
        let machines = Machines::start();
        machines.log("Lost.");
        machines.read();
        machines.restore();
        machines.offline(|machines| {
            for text in ["One.", "Two.", "Three."] {
                machines.log(text);
            }
        });
        machines
    }

    mod when_it_syncs {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = setup();
            let synced = machines.sync();
            machines.read();
            (machines, synced)
        }

        #[test]
        fn then_the_other_machines_copy_holds_its_offline_writes() {
            let (machines, _) = act();

            assert_eq!(machines.copied_lines(), ["One.", "Two.", "Three."]);
        }

        #[test]
        fn then_it_says_which_line_it_no_longer_has() {
            let (_, synced) = act();

            assert_eq!(lost(&synced), ["Lost."], "{synced}");
        }

        #[test]
        fn then_nothing_waits() {
            let (_, synced) = act();

            assert_eq!(synced["data"]["waiting"], 0, "{synced}");
        }
    }
}

mod given_a_machine_restored_from_a_backup_holding_a_write_it_sent_later {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::start();
        machines.offline(|machines| {
            machines.log("Kept.");
            machines.back_up();
        });
        machines.sync();
        machines.log("Lost.");
        machines.read();
        machines.restore();
        machines
    }

    #[test]
    fn when_it_syncs_then_it_says_only_the_later_line_is_lost() {
        let synced = setup().sync();

        assert_eq!(lost(&synced), ["Lost."], "{synced}");
    }

    #[test]
    fn when_it_syncs_then_the_other_machines_copy_keeps_the_write_once() {
        let machines = setup();
        machines.sync();
        machines.read();

        assert_eq!(machines.copied_lines(), ["Kept."]);
    }
}

mod given_a_machine_restored_twice_from_the_same_backup {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::start();
        machines.log("Lost first.");
        machines.restore();
        machines.log("Lost second, in the share.");
        machines.sync();
        machines.log("Lost second.");
        machines.read();
        machines.restore();
        machines
    }

    #[test]
    fn when_it_syncs_then_it_says_only_what_the_second_restore_lost() {
        let synced = setup().sync();

        assert_eq!(
            lost(&synced),
            ["Lost second, in the share.", "Lost second."],
            "{synced}"
        );
    }

    #[test]
    fn when_it_syncs_and_logs_another_then_the_other_machines_copy_holds_what_it_has() {
        let machines = setup();
        machines.sync();
        machines.log("After.");
        machines.read();

        assert_eq!(machines.copied_lines(), ["After."]);
    }
}

mod given_a_restored_machine_that_moved_to_another_service_and_came_back {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::start();
        let other = SyncService::start();
        machines.log("Lost.");
        machines.log("Lost too.");
        machines.read();
        machines.restore();
        machines.disconnect();
        let (_, token) = other.add_machine("mac");
        connect(&machines.mac, &other, &token);
        machines.log("On the other service.");
        machines.sync();
        machines.disconnect();
        let token = machines.service.new_token(&machines.uid);
        connect(&machines.mac, &machines.service, &token);
        machines
    }

    #[test]
    fn when_it_syncs_then_it_says_what_it_no_longer_has() {
        let synced = setup().sync();

        assert_eq!(lost(&synced), ["Lost.", "Lost too."], "{synced}");
    }

    #[test]
    fn when_it_syncs_and_logs_another_then_the_other_machines_copy_holds_what_it_has() {
        let machines = setup();
        machines.sync();
        machines.log("Back.");
        machines.read();

        assert_eq!(machines.copied_lines(), ["On the other service.", "Back."]);
    }
}

mod given_a_restored_machine_the_admin_removed {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::start();
        machines.log("Lost.");
        machines.read();
        machines.restore();
        machines.service.remove(&machines.uid);
        machines
    }

    mod when_it_is_added_again {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = setup();
            // Its first request since tells it the admin removed it.
            machines.mac.run(&["sync", "now"]);
            let connected = machines.add_again();
            (machines, connected)
        }

        #[test]
        fn then_connecting_says_which_line_it_no_longer_has() {
            let (_, connected) = act();

            assert_eq!(lost(&connected), ["Lost."], "{connected}");
        }

        #[test]
        fn then_the_other_machines_copy_holds_its_next_write_once_it_syncs() {
            let (machines, _) = act();
            machines.log("After.");
            machines.sync();
            machines.read();

            assert_eq!(machines.copied_lines(), ["After."]);
        }
    }

    mod when_it_leaves_sync_and_is_added_again {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = setup();
            machines.mac.run(&["sync", "now"]);
            machines.disconnect();
            machines.log("While it was out.");
            let connected = machines.add_again();
            (machines, connected)
        }

        #[test]
        fn then_connecting_says_which_line_it_no_longer_has() {
            let (_, connected) = act();

            assert_eq!(lost(&connected), ["Lost."], "{connected}");
        }

        #[test]
        fn then_the_other_machines_copy_holds_what_it_wrote_meanwhile() {
            let (machines, _) = act();
            machines.sync();
            machines.read();

            assert_eq!(machines.copied_lines(), ["While it was out."]);
        }
    }
}

mod given_a_machine_the_admin_removed_that_lost_nothing {
    use super::*;

    #[test]
    fn when_it_is_added_again_then_connecting_says_nothing_of_a_restore() {
        let machines = Machines::start();
        machines.log("Kept.");
        machines.service.remove(&machines.uid);
        machines.mac.run(&["sync", "now"]);

        let connected = machines.add_again();

        assert!(connected["data"]["restored"].is_null(), "{connected}");
    }
}

mod given_a_machine_restored_from_before_it_added_a_global_instruction {
    use super::*;

    /// Its session acknowledged the instruction, in a workspace the backup
    /// doesn't hold either, which the other machine keeps.
    fn setup() -> Machines {
        let machines = Machines::start();
        machines.mac.write(&[
            "instructions",
            "add",
            "Read the plan.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        machines.mac.ack_pending("s1");
        machines.add_workspace();
        machines.read();
        machines.restore();
        machines
    }

    mod when_it_syncs {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = setup();
            let synced = machines.sync();
            machines.read();
            (machines, synced)
        }

        #[test]
        fn then_it_keeps_the_instruction_as_removed() {
            let (machines, _) = act();

            assert_eq!(
                rows(
                    &machines.mac.data,
                    "SELECT text FROM instructions WHERE removed_at IS NOT NULL"
                ),
                ["Read the plan."]
            );
        }

        #[test]
        fn then_it_says_the_instruction_stops_applying() {
            let (_, synced) = act();

            let removed = &synced["data"]["restored"]["removed_instructions"];
            assert_eq!(removed.as_array().map(Vec::len), Some(1), "{synced}");
        }

        #[test]
        fn then_the_other_machine_holds_it_as_removed() {
            let (machines, _) = act();

            assert_eq!(
                rows(
                    &machines.reader.data,
                    "SELECT text FROM instructions WHERE removed_at IS NOT NULL"
                ),
                ["Read the plan."]
            );
        }

        #[test]
        fn then_the_other_machines_copy_goes_on() {
            let (machines, _) = act();
            let read = machines.reader.json(&["sync", "now"]);

            assert_eq!(read["data"]["stopped"], serde_json::json!([]), "{read}");
        }
    }
}

mod given_a_machine_restored_from_before_a_workspace_was_made {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::start();
        machines.add_workspace();
        machines.read();
        machines.restore();
        machines
    }

    #[test]
    fn when_it_syncs_then_it_says_the_others_keep_the_workspace() {
        let synced = setup().sync();

        let kept = &synced["data"]["restored"]["kept_by_others"];
        assert_eq!(*kept, serde_json::json!(["second"]), "{synced}");
    }

    #[test]
    fn when_it_syncs_then_the_other_machines_copy_keeps_the_workspace() {
        let machines = setup();
        machines.sync();
        machines.read();

        let copied = machines.copied("SELECT name FROM workspaces");
        assert!(copied.contains(&"second".to_owned()), "{copied:?}");
    }
}

mod given_a_machine_restored_from_before_its_workspace_was_deleted {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::start();
        machines.delete_workspace();
        machines.read();
        machines.restore();
        machines
    }

    #[test]
    fn when_it_syncs_then_it_says_the_workspace_is_back_here() {
        let synced = setup().sync();

        let back = &synced["data"]["restored"]["deleted"];
        assert_eq!(*back, serde_json::json!(["app"]), "{synced}");
    }

    #[test]
    fn when_it_syncs_then_the_workspace_stays_deleted_on_the_other_machine() {
        let machines = setup();
        machines.sync();
        machines.log("After.");
        machines.read();

        let copied = machines.copied("SELECT name FROM workspaces");
        assert!(copied.is_empty(), "{copied:?}");
    }
}

mod given_a_restored_machine_whose_workspace_a_person_deletes_before_it_syncs {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::start();
        machines.log("Lost.");
        machines.restore();
        machines.offline(Machines::delete_workspace);
        machines
    }

    #[test]
    fn when_it_syncs_then_the_other_machine_deletes_the_workspace() {
        let machines = setup();
        machines.sync();
        machines.read();

        let copied = machines.copied("SELECT name FROM workspaces");
        assert!(copied.is_empty(), "{copied:?}");
    }

    #[test]
    fn when_it_syncs_then_it_doesnt_say_the_others_keep_the_workspace() {
        let synced = setup().sync();

        assert!(synced["data"]["restored"].is_null(), "{synced}");
    }
}

/// A sync service, the machine `mac`, whose workspace `app` is backed up
/// once it's shared, and `reader`, which holds a read-only copy of it.
struct Machines {
    service: SyncService,
    mac: Env,
    uid: String,
    reader: Env,
}

impl Machines {
    fn start() -> Machines {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let mac = Env::new();
        std::fs::write(
            mac.repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:Acme/app.git\n",
        )
        .unwrap();
        mac.ok(&["init", "--name", "app"]);
        mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        mac.ack_pending("s1");
        connect(&mac, &service, &token);
        mac.ok(&["sync", "now"]);
        let (_, token) = service.add_machine("reader");
        let reader = Env::new();
        reader.ok(&["init", "--name", "reader"]);
        connect(&reader, &service, &token);
        let machines = Machines {
            service,
            mac,
            uid,
            reader,
        };
        machines.read();
        machines.back_up();
        machines
    }

    fn log(&self, text: &str) -> Run {
        self.mac
            .run(&["--json", "--session", "s1", "log", "add", text])
    }

    fn sync(&self) -> Value {
        let run = self.mac.ok(&["--json", "sync", "now"]);
        run.json()
    }

    /// The reader fetches the mac's work, and its next command takes in the
    /// mac's instructions.
    fn read(&self) {
        self.reader.ok(&["sync", "now"]);
        self.reader.ok(&["instructions", "list"]);
    }

    fn disconnect(&self) {
        self.mac.ok(&["sync", "disconnect", "--reason", "Moving."]);
    }

    fn add_again(&self) -> Value {
        let (_, token) = self.service.add_machine("mac");
        connect(&self.mac, &self.service, &token)
    }

    /// Runs `f` while the service doesn't answer the mac.
    fn offline(&self, f: impl Fn(&Machines)) {
        let path = self.mac.data.join("sync.json");
        let online = std::fs::read_to_string(&path).unwrap();
        let offline = online.replace(&self.service.url(), "http://127.0.0.1:9");
        std::fs::write(&path, offline).unwrap();
        f(self);
        std::fs::write(&path, online).unwrap();
    }

    fn backup(&self) -> std::path::PathBuf {
        self.mac.root.path().join("backup.db")
    }

    fn back_up(&self) {
        let _ = std::fs::remove_file(self.backup());
        Connection::open(self.mac.data.join("orcnotes.db"))
            .unwrap()
            .execute("VACUUM INTO ?1", [self.backup().to_str().unwrap()])
            .unwrap();
    }

    fn restore(&self) {
        for tail in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(self.mac.data.join(format!("orcnotes.db{tail}")));
        }
        std::fs::copy(self.backup(), self.mac.data.join("orcnotes.db")).unwrap();
    }

    fn add_workspace(&self) {
        let dir = self.mac.root.path().join("second");
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        for args in [
            &["init", "--name", "second"][..],
            &["session", "start", "s2", "--harness", "claude-code"],
        ] {
            let run = self.mac.run_with(&dir, args, &[]);
            assert_eq!(run.code, 0, "{run:?}");
        }
    }

    fn delete_workspace(&self) {
        let run = run_at_terminal(
            &self.mac,
            &self.mac.repo,
            &["workspace", "delete", "app"],
            b"app\n",
            Stdout::Terminal,
        );
        assert_eq!(run.code, 0, "{run:?}");
    }

    /// The first column of `sql` in the reader's copy of the mac's newest
    /// identity that holds any.
    fn copied(&self, sql: &str) -> Vec<String> {
        let copies = std::fs::read_dir(self.reader.data.join("sync/machines")).unwrap();
        copies
            .flat_map(|copy| rows(&copy.unwrap().path(), sql))
            .collect()
    }

    fn copied_lines(&self) -> Vec<String> {
        self.copied("SELECT text FROM log_lines ORDER BY id")
    }

    fn service_rows(&self, sql: &str) -> Vec<String> {
        query(&Connection::open(self.service.database()).unwrap(), sql)
    }
}

fn connect(env: &Env, service: &SyncService, token: &str) -> Value {
    let url = service.url();
    let run = env.ok(&[
        "--json",
        "sync",
        "connect",
        &url,
        "--token",
        token,
        "--share-workspaces",
    ]);
    run.json()
}

/// The words of the log lines `answer` says the machine no longer has.
fn lost(answer: &Value) -> Vec<&str> {
    let changes = answer["data"]["restored"]["changes"].as_array();
    changes
        .into_iter()
        .flatten()
        .filter(|change| ["log.add", "log line"].contains(&change["kind"].as_str().unwrap()))
        .map(|change| change["text"].as_str().unwrap())
        .collect()
}

fn rows(dir: &std::path::Path, sql: &str) -> Vec<String> {
    query(orcnotes_core::Store::open(dir).unwrap().connection(), sql)
}

fn query(conn: &Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(sql).unwrap();
    let rows = stmt.query_map([], |row| row.get(0)).unwrap();
    rows.collect::<rusqlite::Result<_>>().unwrap()
}
