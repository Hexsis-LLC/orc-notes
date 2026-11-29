//! The CLI refuses each finish check, every way into a done-group status
//! but `entry status`, and each delete guard with exit 1 and its error code
//! (spec FR-020 to FR-023).

mod support;

use support::{Env, Run};

/// Session s1 with e1 "ship" and e2 "review", both in `work`/`doing`.
fn setup() -> Env {
    let env = Env::with_session();
    for title in ["ship", "review"] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
    }
    env
}

/// Runs a write as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and the envelope's error code.
fn refusal(run: &Run) -> (i32, String) {
    (
        run.code,
        run.json()["error"]["code"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
    )
}

mod given_an_entry_blocked_by_an_unfinished_entry {
    use super::*;

    #[test]
    fn when_it_moves_to_done_then_it_exits_1_as_blocked() {
        let env = setup();
        env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);

        let run = attempt(&env, &["entry", "status", "e1", "done"]);

        assert_eq!(refusal(&run), (1, "ENTRY_BLOCKED".to_owned()));
    }
}

mod given_an_entry_with_an_unfinished_child {
    use super::*;

    #[test]
    fn when_it_moves_to_dropped_then_it_exits_1_as_having_unfinished_children() {
        let env = setup();
        env.write(&["entry", "link", "e2", "--part-of", "e1"]);

        let run = attempt(
            &env,
            &["entry", "status", "e1", "dropped", "--reason", "not needed"],
        );

        assert_eq!(
            refusal(&run),
            (1, "ENTRY_HAS_UNFINISHED_CHILDREN".to_owned())
        );
    }
}

mod given_a_finished_entry_and_an_unfinished_one {
    use super::*;

    /// e1 finished in `done`; e2 in `doing`.
    fn setup_finished() -> Env {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);
        env
    }

    #[test]
    fn when_the_finished_entry_is_linked_as_blocked_by_it_then_it_exits_1_as_blocked() {
        let env = setup_finished();

        let run = attempt(&env, &["entry", "link", "e1", "--blocked-by", "e2"]);

        assert_eq!(refusal(&run), (1, "ENTRY_BLOCKED".to_owned()));
    }

    #[test]
    fn when_it_is_linked_as_part_of_the_finished_entry_then_it_exits_1_as_having_unfinished_children()
     {
        let env = setup_finished();

        let run = attempt(&env, &["entry", "link", "e2", "--part-of", "e1"]);

        assert_eq!(
            refusal(&run),
            (1, "ENTRY_HAS_UNFINISHED_CHILDREN".to_owned())
        );
    }

    #[test]
    fn when_a_child_is_added_under_the_finished_entry_then_it_exits_1_as_having_unfinished_children()
     {
        let env = setup_finished();

        let run = attempt(
            &env,
            &[
                "entry",
                "add",
                "Child",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--part-of",
                "e1",
            ],
        );

        assert_eq!(
            refusal(&run),
            (1, "ENTRY_HAS_UNFINISHED_CHILDREN".to_owned())
        );
    }
}

mod given_a_baseline_workspace {
    use super::*;

    #[test]
    fn when_an_entry_is_added_without_a_status_then_it_exits_2_as_a_usage_error() {
        let env = Env::with_session();

        let run = attempt(&env, &["entry", "add", "x", "--workflow", "work"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_an_entry_is_added_in_done_then_it_exits_1_as_a_done_status() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &[
                "entry",
                "add",
                "x",
                "--workflow",
                "work",
                "--status",
                "done",
            ],
        );

        assert_eq!(refusal(&run), (1, "STATUS_DONE_NOT_ALLOWED".to_owned()));
    }
}

mod given_a_fog_item {
    use super::*;

    fn setup_fog() -> Env {
        let env = Env::with_session();
        env.write(&["fog", "add", "which API?"]);
        env
    }

    #[test]
    fn when_it_is_promoted_without_a_status_then_it_exits_2_as_a_usage_error() {
        let env = setup_fog();

        let run = attempt(&env, &["fog", "promote", "f1", "--workflow", "work"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_is_promoted_into_dropped_then_it_exits_1_as_a_done_status() {
        let env = setup_fog();

        let run = attempt(
            &env,
            &[
                "fog",
                "promote",
                "f1",
                "--workflow",
                "work",
                "--status",
                "dropped",
            ],
        );

        assert_eq!(refusal(&run), (1, "STATUS_DONE_NOT_ALLOWED".to_owned()));
    }
}

mod given_an_entry_in_work {
    use super::*;

    #[test]
    fn when_it_moves_to_checks_done_status_then_it_exits_1_as_a_done_status() {
        let env = setup();

        let run = attempt(
            &env,
            &["entry", "workflow", "e1", "check", "--status", "done"],
        );

        assert_eq!(refusal(&run), (1, "STATUS_DONE_NOT_ALLOWED".to_owned()));
    }
}

mod given_an_unfinished_entry {
    use super::*;

    #[test]
    fn when_it_is_deleted_without_a_reason_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(&env, &["entry", "delete", "e1"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_is_deleted_with_a_blank_reason_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(&env, &["entry", "delete", "e1", "--reason", "  "]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_it_is_deleted_then_it_exits_1_as_unfinished() {
        let env = setup();

        let run = attempt(&env, &["entry", "delete", "e1", "--reason", "tidy"]);

        assert_eq!(refusal(&run), (1, "ENTRY_UNFINISHED".to_owned()));
    }
}

mod given_a_finished_entry_with_a_live_child {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_it_exits_1_as_having_children() {
        let env = setup();
        env.write(&["entry", "link", "e2", "--part-of", "e1"]);
        env.write(&["entry", "status", "e2", "done"]);
        env.write(&["entry", "status", "e1", "done"]);

        let run = attempt(&env, &["entry", "delete", "e1", "--reason", "tidy"]);

        assert_eq!(refusal(&run), (1, "ENTRY_HAS_CHILDREN".to_owned()));
    }
}

mod given_a_finished_entry_that_an_unfinished_entry_is_blocked_by {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_it_exits_1_as_having_dependents() {
        let env = setup();
        env.write(&["entry", "link", "e2", "--blocked-by", "e1"]);
        env.write(&["entry", "status", "e1", "done"]);

        let run = attempt(&env, &["entry", "delete", "e1", "--reason", "tidy"]);

        assert_eq!(refusal(&run), (1, "ENTRY_HAS_DEPENDENTS".to_owned()));
    }
}

mod given_a_finished_entry_holding_open_fog {
    use super::*;

    // Fog can't be added to a finished entry or let one finish, so the fog
    // item is attached directly, as older data may hold it.
    #[test]
    fn when_it_is_deleted_then_it_exits_1_as_holding_fog() {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);
        env.write(&["fog", "add", "who reviews?"]);
        env.sql("UPDATE fog_items SET entry_id = (SELECT id FROM entries WHERE number = 1)");

        let run = attempt(&env, &["entry", "delete", "e1", "--reason", "tidy"]);

        assert_eq!(refusal(&run), (1, "ENTRY_HOLDS_FOG".to_owned()));
    }
}
