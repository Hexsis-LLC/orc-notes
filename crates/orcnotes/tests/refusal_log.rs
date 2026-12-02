//! The refusal log (retro-findings FR-058 to FR-062, AC-014): each CLI
//! refusal leaves one machine-local row with its code, its command's name,
//! its workspace, and the session it named, holding no argument, and never
//! changes the refusal itself.

mod support;

use support::{Env, Run};

/// The refusal log's rows, oldest first, as `(code, command, session,
/// whether a workspace was found)`.
fn logged(env: &Env) -> Vec<(String, String, Option<String>, bool)> {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT code, command, session, workspace_id IS NOT NULL FROM refusals ORDER BY id",
        )
        .unwrap();
    stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

/// Every value the refusal log holds, as text.
fn logged_text(env: &Env) -> String {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT code || '|' || command || '|' || IFNULL(session, '') || '|' ||
                    IFNULL(hold, '') || '|' || IFNULL(workspace_id, '') FROM refusals",
        )
        .unwrap();
    let rows: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    rows.join("\n")
}

mod given_a_session {
    use super::*;

    fn setup() -> Env {
        Env::with_session()
    }

    mod when_a_write_names_an_entry_that_doesnt_exist {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "entry",
                "touch",
                "e999",
                "--note",
                "secret words",
            ]);
            (env, run)
        }

        #[test]
        fn then_the_log_holds_its_code_command_and_session() {
            let (env, _run) = act();
            assert!(logged(&env).contains(&(
                "ENTRY_NOT_FOUND".to_owned(),
                "entry touch".to_owned(),
                Some("s1".to_owned()),
                true
            )));
        }

        #[test]
        fn then_the_log_holds_none_of_its_arguments() {
            let (env, _run) = act();
            let text = logged_text(&env);
            assert!(!text.contains("e999") && !text.contains("secret"), "{text}");
        }

        #[test]
        fn then_the_refusal_is_still_entry_not_found() {
            let (_env, run) = act();
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, serde_json::json!("ENTRY_NOT_FOUND"))
            );
        }
    }

    mod when_a_command_is_a_usage_error {
        use super::*;

        fn act() -> Env {
            let env = setup();
            let run = env.run(&["--session", "s1", "entry", "touch", "e1"]);
            assert_eq!(run.code, 2, "{}", run.stderr);
            env
        }

        #[test]
        fn then_the_log_holds_it_as_usage_with_its_command_and_session() {
            assert!(logged(&act()).contains(&(
                "USAGE".to_owned(),
                "entry touch".to_owned(),
                Some("s1".to_owned()),
                true
            )));
        }
    }

    mod when_a_command_succeeds {
        use super::*;

        fn act() -> (Env, usize) {
            let env = setup();
            let before = logged(&env).len();
            env.ok(&["entry", "list"]);
            (env, before)
        }

        #[test]
        fn then_the_log_gains_no_row() {
            let (env, before) = act();
            assert_eq!(logged(&env).len(), before);
        }
    }

    mod when_the_refusal_log_cant_be_written {
        use super::*;

        fn act() -> (Run, Run) {
            let env = setup();
            let args = [
                "--json",
                "--session",
                "s1",
                "entry",
                "touch",
                "e999",
                "--note",
                "x",
            ];
            let with_log = env.run(&args);
            env.sql("DROP TABLE refusals;");
            let without_log = env.run(&args);
            (with_log, without_log)
        }

        #[test]
        fn then_the_refusal_prints_and_exits_as_it_did() {
            let (with_log, without_log) = act();
            assert_eq!(
                (with_log.code, with_log.stdout),
                (without_log.code, without_log.stdout)
            );
        }
    }
}

mod given_a_build_that_isnt_the_installed_cli {
    use super::*;

    mod when_it_is_refused_with_not_installed_cli {
        use super::*;

        fn act() -> (Env, usize, Run) {
            let env = Env::with_session();
            let before = logged(&env).len();
            let empty = env.root.path().join("empty-bin");
            std::fs::create_dir_all(&empty).unwrap();
            let output = env
                .command(&env.repo)
                .env("PATH", &empty)
                .env_remove("CLAUDE_CONFIG_DIR")
                .args(["--json", "entry", "list"])
                .output()
                .unwrap();
            let run = Run {
                code: output.status.code().unwrap_or(-1),
                stdout: String::from_utf8(output.stdout).unwrap(),
                stderr: String::from_utf8(output.stderr).unwrap(),
            };
            (env, before, run)
        }

        #[test]
        fn then_it_is_refused() {
            let (_env, _before, run) = act();
            assert_eq!(run.json()["error"]["code"], "NOT_INSTALLED_CLI");
        }

        #[test]
        fn then_the_log_gains_no_row() {
            let (env, before, _run) = act();
            assert_eq!(logged(&env).len(), before);
        }
    }
}
