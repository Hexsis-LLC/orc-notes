//! `entry unlink` takes a reason for every kind of link, and `entry link
//! --part-of` replaces a parent only with `--replace --reason` (spec FR-027,
//! AC-034).

mod support;

use support::{Env, Run};

/// Session s1 with e1 to e4 in `work`/`todo`, e1 part of e2 and blocked by
/// e4.
fn setup() -> Env {
    let env = Env::with_session();
    for title in ["one", "two", "three", "four"] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
    }
    env.write(&["entry", "link", "e1", "--part-of", "e2"]);
    env.write(&["entry", "link", "e1", "--blocked-by", "e4"]);
    env
}

/// Runs a command as s1 with `--json`, whatever its outcome.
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

mod given_an_entry_with_a_parent {
    use super::*;

    mod when_it_is_linked_as_part_of_another_entry {
        use super::*;

        fn act() -> Run {
            attempt(&setup(), &["entry", "link", "e1", "--part-of", "e3"])
        }

        #[test]
        fn then_it_exits_1_as_link_exists() {
            assert_eq!(refusal(&act()), (1, "LINK_EXISTS".to_owned()));
        }

        #[test]
        fn then_the_details_name_the_current_parent() {
            assert_eq!(act().json()["error"]["details"]["parent"], "e2");
        }
    }

    #[test]
    fn when_its_parent_is_replaced_with_a_reason_then_the_new_entry_is_its_parent() {
        let env = setup();

        let envelope = env.write(&[
            "entry",
            "link",
            "e1",
            "--part-of",
            "e3",
            "--replace",
            "--reason",
            "belongs under e3",
        ]);

        assert_eq!(envelope["data"]["entry"]["parent"], "e3");
    }

    #[test]
    fn when_its_parent_is_replaced_without_a_reason_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(
            &env,
            &["entry", "link", "e1", "--part-of", "e3", "--replace"],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_is_linked_with_a_reason_but_no_replace_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(
            &env,
            &["entry", "link", "e1", "--part-of", "e3", "--reason", "why"],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_a_blocked_by_link_is_added_with_replace_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "entry",
                "link",
                "e3",
                "--blocked-by",
                "e4",
                "--replace",
                "--reason",
                "why",
            ],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }
}

mod given_an_entry_blocked_by_another {
    use super::*;

    #[test]
    fn when_it_is_unlinked_without_a_reason_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(&env, &["entry", "unlink", "e1", "--blocked-by", "e4"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_is_unlinked_with_a_blank_reason_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "entry",
                "unlink",
                "e1",
                "--blocked-by",
                "e4",
                "--reason",
                " ",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_it_is_unlinked_with_a_reason_then_its_history_shows_the_reason() {
        let env = setup();
        env.write(&[
            "entry",
            "unlink",
            "e1",
            "--blocked-by",
            "e4",
            "--reason",
            "e4 no longer blocks it",
        ]);

        let run = env.ok(&["entry", "history", "e1"]);

        assert!(run.stdout.contains("reason: e4 no longer blocks it"));
    }
}
