//! `entry restore` requires a reason, stored on the version it writes, as
//! `entry delete` does (spec FR-023, FR-026, AC-069).

mod support;

use support::{Env, Run};

/// Session s1 with e1 in `work`, finished and deleted.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "ship",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env.write(&["entry", "status", "e1", "done"]);
    env.write(&["entry", "delete", "e1", "--reason", "obsolete"]);
    env
}

mod given_a_deleted_entry {
    use super::*;

    mod when_it_is_restored_without_a_reason {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(&env, &["entry", "restore", "e1"]);
            (env, run)
        }

        #[test]
        fn then_it_exits_2_as_a_usage_error() {
            assert_eq!(refusal(&act().1), (2, "USAGE".to_owned()));
        }

        #[test]
        fn then_the_entry_stays_deleted() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["entry", "show", "e1"])["data"]["entry"]["deleted"],
                true
            );
        }
    }

    #[test]
    fn when_it_is_restored_with_a_blank_reason_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(&env, &["entry", "restore", "e1", "--reason", "  "]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_it_is_restored_with_a_reason_then_the_version_it_writes_carries_the_reason() {
        let env = setup();

        env.write(&["entry", "restore", "e1", "--reason", "still needed"]);

        let history = env.json(&["entry", "history", "e1"]);
        let latest = history["data"]["versions"]
            .as_array()
            .unwrap()
            .last()
            .cloned();
        assert_eq!(latest.unwrap()["reason"], "still needed");
    }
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
