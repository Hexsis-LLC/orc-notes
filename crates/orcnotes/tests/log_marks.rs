//! An entry's next step and a checkpoint each keep how far the log was then:
//! its last line, which may be another workspace's. Deleting that workspace
//! leaves them as they are, at the line of their own before it.

// Deleting a workspace needs a terminal.
#![cfg(unix)]

mod support;

use support::Env;
use support::terminal::{Stdout, TerminalRun, run_at_terminal};

mod given_work_that_followed_another_workspaces_log_line {
    use super::*;

    /// `repo` has a line of its own, then `second` has one, then `repo` gets
    /// an entry and a checkpoint, and `second` is deleted.
    fn act() -> (Env, TerminalRun) {
        let env = Env::with_session();
        env.write(&["log", "add", "Its own."]);
        let second = env.root.path().join("second");
        std::fs::create_dir_all(second.join(".git")).unwrap();
        for args in [
            &["init"][..],
            &["session", "start", "s1", "--harness", "codex"],
        ] {
            let run = env.run_with(&second, args, &[]);
            assert_eq!(run.code, 0, "{run:?}");
        }
        env.sql(
            "INSERT INTO log_lines (session_id, text, written_at, gid)
             SELECT id, 'The other one''s.', created_at, 'line-of-second' FROM sessions
              WHERE workspace_id = (SELECT id FROM workspaces WHERE name = 'second')",
        );
        let add = ["entry", "add", "Follow it", "--workflow", "work"];
        env.write(&[&add[..], &["--status", "todo"]].concat());
        env.write(&["checkpoint", "run"]);
        let delete = ["workspace", "delete", "second"];
        let deleted = run_at_terminal(&env, &env.repo, &delete, b"second\n", Stdout::Terminal);
        (env, deleted)
    }

    #[test]
    fn when_the_other_workspace_is_deleted_then_it_goes() {
        let (_env, deleted) = act();
        assert_eq!(deleted.code, 0, "{deleted:?}");
    }

    #[test]
    fn when_the_other_workspace_is_deleted_then_the_next_step_keeps_its_place_in_its_own_log() {
        let (env, _) = act();
        let mark = "SELECT next_step_log_mark FROM entries WHERE title = 'Follow it'";
        assert_eq!(line(&env, mark), "Its own.");
    }

    #[test]
    fn when_the_other_workspace_is_deleted_then_the_checkpoint_keeps_its_place_in_its_own_log() {
        let (env, _) = act();
        let mark = "SELECT opened_log_mark FROM checkpoints ORDER BY id DESC LIMIT 1";
        assert_eq!(line(&env, mark), "Its own.");
    }

    /// The text of the log line `mark` names.
    fn line(env: &Env, mark: &str) -> String {
        let store = orcnotes_core::Store::open(&env.data).unwrap();
        let text = format!("SELECT text FROM log_lines WHERE id = ({mark})");
        let conn = store.connection();
        conn.query_row(&text, [], |row| row.get(0)).unwrap()
    }
}
