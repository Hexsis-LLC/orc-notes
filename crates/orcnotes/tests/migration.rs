//! The built CLI opens a database that an Orc Notes before 0.2.0 left at
//! schema version 2: it backs it up, migrates it through every later version
//! to the newest, and reads every old row back (spec FR-004, FR-044, AC-004,
//! AC-050). A database Orc Notes 0.2.0 left at version 3 keeps its pending
//! instructions and can then store a close instruction as pending (FR-017).

mod support;

use orcnotes_core::clock;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use orcnotes_core::types::StatusGroup;
use orcnotes_core::version::Snapshot;
use rusqlite::Connection;
use serde_json::Value;
use support::{Env, Run};

mod given_a_version_2_database_holding_work {
    use super::*;

    /// A data folder whose database is at schema version 2 and holds the
    /// repository's workspace `kept`: the open session s1 and the closed
    /// session s0, a workflow, the entries e1 (two versions) and e2, the fog
    /// item f1, a global instruction, and a log line naming e1.
    fn setup() -> Env {
        let env = Env::without_skill();
        std::fs::create_dir_all(&env.data).unwrap();
        let conn = Connection::open(env.data.join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        create_at_version(&conn, 2).unwrap();
        let repo = orcnotes_core::detect::canonical(&env.repo).unwrap();
        let hour_ago = clock::seconds_ago(3_600);
        let minute_ago = clock::seconds_ago(60);
        conn.execute_batch(&format!(
            "INSERT INTO workspaces (id, name, repo_root, created_at, next_entry_number, next_fog_number)
                 VALUES (1, 'kept', '{repo}', '{hour_ago}', 3, 2);
             INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at, closed_at)
                 VALUES (1, 1, 's1', 'claude-code', 4, '{hour_ago}', '{minute_ago}', NULL),
                        (2, 1, 's0', 'claude', 0, '{hour_ago}', '{hour_ago}', '{hour_ago}');
             INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', '{hour_ago}');
             INSERT INTO statuses (id, workflow_id, name, status_group, position)
                 VALUES (1, 1, 'todo', 'todo', 1), (2, 1, 'doing', 'in_progress', 2), (3, 1, 'done', 'done', 3);
             INSERT INTO transitions (workflow_id, from_status_id, to_status_id)
                 VALUES (1, 1, 2), (1, 2, 3);
             INSERT INTO workflow_changes (workspace_id, workflow_id, workflow_name, change, changed_at)
                 VALUES (1, 1, 'work', '{{}}', '{hour_ago}');
             INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id,
                                  title, version, created_at, updated_at)
                 VALUES (1, 1, 1, 1, 1, 2, 'Kept entry', 2, '{hour_ago}', '{minute_ago}'),
                        (2, 1, 2, 1, 1, 1, 'Second kept entry', 1, '{hour_ago}', '{hour_ago}');
             INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot)
                 VALUES (1, 1, 1, '{hour_ago}', '[\"created\"]', '{todo}'),
                        (1, 2, 1, '{minute_ago}', '[\"status\", \"status_group\"]', '{doing}'),
                        (2, 1, 1, '{hour_ago}', '[\"created\"]', '{second}');
             INSERT INTO fog_items (workspace_id, number, session_id, title, created_at, updated_at)
                 VALUES (1, 1, 1, 'Kept fog', '{hour_ago}', '{hour_ago}');
             INSERT INTO instructions (layer, cadence, text, created_at, updated_at)
                 VALUES ('global', 'start', 'Kept instruction', '{hour_ago}', '{hour_ago}');
             INSERT INTO log_lines (id, session_id, text, written_at)
                 VALUES (1, 1, 'Kept line', '{minute_ago}');
             INSERT INTO log_line_entries (log_line_id, entry_id) VALUES (1, 1);",
            repo = repo.display(),
            todo = snapshot("Kept entry", "todo", StatusGroup::Todo),
            doing = snapshot("Kept entry", "doing", StatusGroup::InProgress),
            second = snapshot("Second kept entry", "todo", StatusGroup::Todo),
        ))
        .unwrap();
        env
    }

    mod when_the_cli_first_lists_the_entries {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&["--json", "entry", "list"]);
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_a_backup_named_for_version_2_is_written() {
            let (env, _) = act();
            let backups: Vec<String> = std::fs::read_dir(&env.data)
                .unwrap()
                .map(|found| found.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(&format!("{DATABASE_FILE}.backup-v2-")))
                .collect();
            assert_eq!(backups.len(), 1, "{backups:?}");
        }

        #[test]
        fn then_the_database_reaches_the_newest_version() {
            let (env, _) = act();
            let conn = Connection::open(env.data.join(DATABASE_FILE)).unwrap();
            let version: i64 = conn
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, SCHEMA_VERSION);
        }

        #[test]
        fn then_the_old_entries_are_listed() {
            let (_, run) = act();
            let titles = strings(&run.json()["data"]["entries"], "title");
            assert!(
                titles.contains(&"Kept entry".to_owned())
                    && titles.contains(&"Second kept entry".to_owned()),
                "{titles:?}"
            );
        }

        #[test]
        fn then_the_old_entry_versions_read_back() {
            let (env, _) = act();
            let history = env.json(&["entry", "history", "e1"]);
            let versions: Vec<i64> = history["data"]["versions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|version| version["version"].as_i64().unwrap())
                .collect();
            assert_eq!(versions, [1, 2]);
        }

        #[test]
        fn then_the_old_versions_carry_no_reason() {
            let (env, _) = act();
            let history = env.json(&["entry", "history", "e1"]);
            let reasons: Vec<Value> = history["data"]["versions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|version| version["reason"].clone())
                .collect();
            assert!(reasons.iter().all(Value::is_null), "{reasons:?}");
        }

        #[test]
        fn then_the_old_sessions_are_listed() {
            let (env, _) = act();
            let listed = env.json(&["session", "list", "--all"]);
            let names = strings(&listed["data"]["sessions"], "name");
            assert!(
                names.contains(&"s1".to_owned()) && names.contains(&"s0".to_owned()),
                "{names:?}"
            );
        }

        #[test]
        fn then_the_old_log_line_is_listed() {
            let (env, _) = act();
            let log = env.json(&["log"]);
            assert!(strings(&log["data"]["log_lines"], "text").contains(&"Kept line".to_owned()));
        }

        #[test]
        fn then_the_old_fog_is_open() {
            let (env, _) = act();
            let fog = env.json(&["fog", "list"]);
            let open: Vec<&Value> = fog["data"]["fog"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| item["title"] == "Kept fog" && item["resolution"].is_null())
                .collect();
            assert_eq!(open.len(), 1, "{fog}");
        }

        #[test]
        fn then_the_old_instruction_is_listed() {
            let (env, _) = act();
            let listed = env.json(&["instructions", "list"]);
            assert!(listed.to_string().contains("Kept instruction"), "{listed}");
        }
    }
}

mod given_a_version_3_database_holding_a_pending_instruction {
    use super::*;

    /// A data folder whose database is at schema version 3 and holds the
    /// repository's workspace `kept`: the empty open sessions s1 and s2, the
    /// global start instruction i1, pending in s1, and the global close
    /// instruction i2. The skill is installed and acknowledged afterwards,
    /// which migrates the database.
    fn setup() -> Env {
        let env = Env::without_skill();
        std::fs::create_dir_all(&env.data).unwrap();
        let conn = Connection::open(env.data.join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        create_at_version(&conn, 3).unwrap();
        let repo = orcnotes_core::detect::canonical(&env.repo).unwrap();
        let hour_ago = clock::seconds_ago(3_600);
        conn.execute_batch(&format!(
            "INSERT INTO workspaces (id, name, repo_root, created_at) VALUES (1, 'kept', '{repo}', '{hour_ago}');
             INSERT INTO sessions (id, workspace_id, name, harness, created_at, last_activity_at)
                 VALUES (1, 1, 's1', 'claude-code', '{hour_ago}', '{hour_ago}'),
                        (2, 1, 's2', 'claude-code', '{hour_ago}', '{hour_ago}');
             INSERT INTO instructions (id, layer, cadence, text, created_at, updated_at)
                 VALUES (1, 'global', 'start', 'Kept start instruction', '{hour_ago}', '{hour_ago}'),
                        (2, 'global', 'close', 'Kept close instruction', '{hour_ago}', '{hour_ago}');
             INSERT INTO pending_instructions (session_id, instruction_id, moment, write_count, due_at)
                 VALUES (1, 1, 'start', 0, '{hour_ago}');",
            repo = repo.display(),
        ))
        .unwrap();
        drop(conn);
        env.ok(&["skills", "install", "--all"]);
        env.ok(&["skills", "ack"]);
        env
    }

    #[test]
    fn when_the_cli_lists_the_instructions_pending_in_s1_then_its_start_instruction_is_still_pending()
     {
        let env = setup();

        let listed = env.json(&["--session", "s1", "instructions", "pending"]);

        assert_eq!(
            moments(&listed["data"]["pending_instructions"]),
            [("i1".to_owned(), "start".to_owned())]
        );
    }

    #[test]
    fn when_s2_is_closed_then_its_close_instruction_is_pending_at_the_close() {
        let env = setup();
        env.run(&["session", "close", "s2"]);

        let listed = env.json(&["--session", "s2", "instructions", "pending"]);

        assert_eq!(
            moments(&listed["data"]["pending_instructions"]),
            [("i2".to_owned(), "close".to_owned())]
        );
    }
}

/// The `id` and `moment` of each pending instruction in a JSON list.
fn moments(list: &Value) -> Vec<(String, String)> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["id"].as_str().unwrap().to_owned(),
                item["moment"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// An entry's version snapshot in the `work` workflow of session s1.
fn snapshot(title: &str, status: &str, group: StatusGroup) -> String {
    serde_json::to_string(&Snapshot {
        title: title.to_owned(),
        body: String::new(),
        workflow: "work".to_owned(),
        status: status.to_owned(),
        status_group: group,
        needs_human: false,
        session: "s1".to_owned(),
        parent: None,
        blocked_by: Vec::new(),
        related_to: Vec::new(),
        deleted: false,
        next_step: None,
        next_by: None,
        checklist: Vec::new(),
        revisit_at: None,
        wake_on: None,
        park_reason: None,
        deadline_at: None,
    })
    .unwrap()
}

/// The string field `key` of each item in a JSON list.
fn strings(list: &Value, key: &str) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item[key].as_str().map(str::to_owned))
        .collect()
}
