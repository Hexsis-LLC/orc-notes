//! What a machine does with what an earlier build left in its database: its
//! work at each schema `main` has had, rows a development build linked a
//! workspace with, and a copy an older version stopped; and that every version
//! of an entry is final at once, as no build rewinds one.
mod support;

use orcnotes::copies;
use support::Env;
use support::sync_service::SyncService;

mod given_a_connected_machine_with_a_workspace {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let mac = writer(&service, "mac");
        (service, mac)
    }

    #[test]
    fn when_an_entrys_history_is_read_then_each_version_is_final_at_once() {
        let (_service, mac) = setup();
        let added = mac.write(&[
            "entry",
            "add",
            "Ship it",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        let id = added["data"]["entry"]["id"].as_str().unwrap();
        let history = mac.json(&["entry", "history", id]);
        assert_eq!(history["data"]["versions"][0]["final"], true, "{history}");
    }
}

/// A database at an earlier schema: 0.6.0 left one at 9, and 0.7.0 and 0.8.0
/// at 15 (sync-service AC-046).
mod given_a_database_at_each_earlier_schema {
    use super::*;
    use orcnotes_core::clock;
    use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};

    /// A machine whose database is at `schema` and holds the workspace
    /// `kept` with the session s1, its entry e1, and, from schema 2, which
    /// made the session log, a log line.
    fn setup(schema: i64) -> Env {
        let env = Env::without_skill();
        std::fs::create_dir_all(&env.data).unwrap();
        let conn = open(&env);
        orcnotes_core::sync::scope::register(&conn).unwrap();
        create_at_version(&conn, schema).unwrap();
        let repo = orcnotes_core::detect::canonical(&env.repo).unwrap();
        let at = clock::seconds_ago(60);
        conn.execute_batch(&format!(
            "INSERT INTO workspaces (id, name, repo_root, created_at, next_entry_number)
                 VALUES (1, 'kept', '{repo}', '{at}', 2);
             INSERT INTO sessions (id, workspace_id, name, harness, created_at, last_activity_at)
                 VALUES (1, 1, 's1', 'claude-code', '{at}', '{at}');
             INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', '{at}');
             INSERT INTO statuses (id, workflow_id, name, status_group, position)
                 VALUES (1, 1, 'todo', 'todo', 1), (2, 1, 'done', 'done', 2);
             INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id,
                                  title, version, created_at, updated_at)
                 VALUES (1, 1, 1, 1, 1, 1, 'Kept entry', 1, '{at}', '{at}');",
            repo = repo.display(),
        ))
        .unwrap();
        if schema > 1 {
            conn.execute(
                "INSERT INTO log_lines (id, session_id, text, written_at)
                     VALUES (1, 1, 'Kept line', ?1)",
                [&at],
            )
            .unwrap();
        }
        drop(conn);
        env.ok(&["skills", "install"]);
        env.ok(&["skills", "ack"]);
        env
    }

    #[test]
    fn when_this_build_reads_it_then_its_entry_session_and_log_are_there() {
        for schema in 1..SCHEMA_VERSION {
            let env = setup(schema);

            let read = [&["entry", "list"][..], &["session", "list"], &["log"]]
                .map(|args| env.json(args)["data"].to_string());

            assert!(
                read[0].contains("Kept entry")
                    && read[1].contains(r#""name":"s1""#)
                    && (schema == 1 || read[2].contains("Kept line")),
                "schema {schema}: {read:?}"
            );
        }
    }

    #[test]
    fn when_its_machine_connects_then_another_machine_reads_its_entry() {
        let schemas: Vec<i64> = (1..SCHEMA_VERSION).collect();
        // A service takes nine machines, the reader among them.
        for schemas in schemas.chunks(8) {
            let service = SyncService::start();
            let reader = Env::new();
            connect(&reader, &service, "reader");
            for schema in schemas {
                let env = setup(*schema);
                let name = format!("at-{schema}");
                connect(&env, &service, &name);
                env.ok(&["sync", "now"]);

                reader.ok(&["sync", "now"]);

                let on = ["--machine", &name, "--workspace", "kept"];
                let list = [&["entry", "list"], &on[..]].concat();
                let listed = reader.run_with(&reader.outside(), &list, &[]);
                assert!(listed.stdout.contains("Kept entry"), "{name}: {listed:?}");
            }
        }
    }
}

/// A database a development build linked a workspace in. No release did, so
/// its rows go with their tables, after a backup, and the machine's own work
/// stays (sync-service FR-052).
mod given_a_workspace_a_development_build_linked {
    use super::*;

    /// The four tables schema 16 drops.
    const FIRST_BUILDS: &str = "'workspace_links', 'sync_applied', 'sync_undo', 'sync_conflicts'";

    /// A connected machine with a log line, its database back at schema 15
    /// with the four tables and the rows of a link.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let mac = writer(&service, "mac");
        mac.write(&["log", "add", "Written before the update."]);
        let conn = open(&mac);
        for sql in first_builds_tables() {
            conn.execute_batch(&sql).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO workspace_links (workspace_id, machine, first, linked_at)
                 SELECT id, '0193a1b2-0000-7000-8000-00000000000b', 1, 't' FROM workspaces;
             INSERT INTO sync_conflicts
                 (number, seq, op, workspace_id, session_id, code, message, raised_at)
                 SELECT 1, 1, 'o', workspace_id, id, 'ENTRY_DELETED', 'm', 't' FROM sessions;
             PRAGMA user_version = 15;",
        )
        .unwrap();
        (service, mac)
    }

    /// The SQL that makes the four tables, as schema 15 has them.
    fn first_builds_tables() -> Vec<String> {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        orcnotes_core::sync::scope::register(&conn).unwrap();
        orcnotes_core::schema::create_at_version(&conn, 15).unwrap();
        conn.prepare(&format!(
            "SELECT sql FROM sqlite_master WHERE tbl_name IN ({FIRST_BUILDS}) AND sql IS NOT NULL
              ORDER BY rowid"
        ))
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    #[test]
    fn when_its_session_writes_then_the_write_is_sent() {
        let (_service, mac) = setup();
        let written = mac.write(&["log", "add", "Still at work."]);
        assert_eq!(written["sync"]["state"], "sent", "{written}");
    }

    #[test]
    fn when_its_log_is_read_then_what_it_wrote_before_is_there() {
        let (_service, mac) = setup();
        let log = mac.json(&["log"]);
        assert!(
            log.to_string().contains("Written before the update."),
            "{log}"
        );
    }

    #[test]
    fn when_the_machine_syncs_then_the_rows_stay_in_the_backup() {
        let (_service, mac) = setup();
        mac.ok(&["sync", "now"]);
        let backup = std::fs::read_dir(&mac.data)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_string_lossy().contains("orcnotes.db.backup-v15-"))
            .expect("a backup of schema 15");
        let rows: i64 = rusqlite::Connection::open(backup)
            .unwrap()
            .query_row(
                "SELECT (SELECT COUNT(*) FROM workspace_links)
                      + (SELECT COUNT(*) FROM sync_conflicts)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(rows, 2);
    }
}

/// A copy 0.6.0 stopped at an operation it couldn't read, in a machine since
/// updated to this build.
mod given_a_copy_an_older_version_stopped {
    use super::*;

    /// The reader's `sync now`, after the update.
    fn act() -> (SyncService, Env, serde_json::Value) {
        let service = SyncService::start();
        let mac = writer(&service, "mac");
        mac.ok(&["sync", "now"]);
        let reader = Env::new();
        connect(&reader, &service, "box");
        reader.ok(&["sync", "now"]);
        let uid = mac.json(&["sync", "status"])["data"]["connection"]["machine"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let stopped = serde_json::json!({
            "machine": uid,
            "seq": service.last_seq() + 1,
            "why": "the operation's kind is one this version doesn't know",
            "version": "0.5.0",
        });
        rusqlite::Connection::open(copies::copy_dir(&reader.data, &uid).join("orcnotes.db"))
            .unwrap()
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                [copies::STOPPED, &stopped.to_string()],
            )
            .unwrap();
        // What the older version passed by, stopped as the copy was.
        mac.write(&["log", "add", "Written while it was stopped."]);
        rusqlite::Connection::open(reader.data.join("orcnotes.db"))
            .unwrap()
            .execute(
                "UPDATE sync_state SET value = ?1 WHERE key = 'cursor'",
                [service.last_seq().to_string()],
            )
            .unwrap();

        let synced = reader.json(&["sync", "now"]);

        (service, reader, synced)
    }

    #[test]
    fn when_the_machine_syncs_then_the_copy_is_no_longer_stopped() {
        let (_service, _reader, synced) = act();
        assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
    }

    #[test]
    fn when_the_machine_syncs_then_the_copy_holds_what_was_written_while_it_was_stopped() {
        let (_service, reader, _synced) = act();
        let log = reader
            .run_with(
                &reader.outside(),
                &["log", "--machine", "mac", "--workspace", "repo"],
                &[],
            )
            .stdout;
        assert!(log.contains("Written while it was stopped."), "{log}");
    }
}

fn set_origin(env: &Env) {
    std::fs::write(
        env.repo.join(".git/config"),
        "[remote \"origin\"]\n\turl = git@github.com:Acme/App.git\n",
    )
    .unwrap();
}

/// A machine whose workspace `repo` holds the session s1, connected.
fn writer(service: &SyncService, name: &str) -> Env {
    let env = Env::new();
    set_origin(&env);
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    connect(&env, service, name);
    env
}

fn connect(env: &Env, service: &SyncService, name: &str) {
    let (_, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
}

fn open(env: &Env) -> rusqlite::Connection {
    rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap()
}
