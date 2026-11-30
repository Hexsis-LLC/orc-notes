//! `entry unlink` works on a deleted entry of the acting session, so a link
//! that blocks restoring the entry can be removed first, as the restore's
//! refusal advises (spec FR-027, FR-020, AC-065).

mod support;

use support::{Env, Run};

/// Session s1 with e1 and e2 in `work`, e2 blocked by e1, both done, then e2
/// deleted and e1 reopened, which leaves e2's blocker unfinished.
fn setup() -> Env {
    let env = Env::with_session();
    for title in ["blocker", "dependent"] {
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
    env.write(&["entry", "link", "e2", "--blocked-by", "e1"]);
    for id in ["e1", "e2"] {
        env.write(&["entry", "status", id, "doing"]);
        env.write(&["entry", "status", id, "done"]);
    }
    env.write(&["entry", "delete", "e2", "--reason", "obsolete"]);
    env.write(&["entry", "status", "e1", "doing", "--reason", "found a bug"]);
    env
}

mod given_a_deleted_entry_whose_blocker_was_reopened {
    use super::*;

    mod when_it_is_restored {
        use super::*;

        fn act() -> Run {
            attempt(
                &setup(),
                &["entry", "restore", "e2", "--reason", "still needed"],
            )
        }

        #[test]
        fn then_it_exits_1_as_entry_blocked() {
            assert_eq!(refusal(&act()), (1, "ENTRY_BLOCKED".to_owned()));
        }

        #[test]
        fn then_the_advice_names_the_unlink() {
            let run = act();
            assert_eq!(
                advised(&run),
                vec!["orcnotes entry unlink e2 --blocked-by e1 --reason <text>"]
            );
        }
    }

    mod when_the_unlink_the_restore_refusal_advises_runs {
        use super::*;

        const REASON: &str = "the bug is separate work";

        fn act() -> (Env, Run) {
            let env = setup();
            let refused = attempt(
                &env,
                &["entry", "restore", "e2", "--reason", "still needed"],
            );
            let run = run_advice(&env, &advised(&refused)[0], REASON);
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_entry_is_no_longer_blocked_by_the_blocker() {
            let (env, _) = act();
            let shown = env.json(&["entry", "show", "e2"]);
            assert!(
                !shown["data"]["entry"]["blocked_by"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|id| id == "e1")
            );
        }

        #[test]
        fn then_the_version_it_writes_carries_the_reason() {
            let (env, _) = act();
            let history = env.json(&["entry", "history", "e2"]);
            let latest = history["data"]["versions"]
                .as_array()
                .unwrap()
                .last()
                .cloned();
            assert_eq!(latest.unwrap()["reason"], REASON);
        }

        #[test]
        fn then_the_entry_stays_deleted() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["entry", "show", "e2"])["data"]["entry"]["deleted"],
                true
            );
        }
    }

    mod when_it_is_restored_after_the_advised_unlink {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let refused = attempt(
                &env,
                &["entry", "restore", "e2", "--reason", "still needed"],
            );
            run_advice(&env, &advised(&refused)[0], "the bug is separate work");
            env.ack_pending("s1");
            let run = attempt(
                &env,
                &["entry", "restore", "e2", "--reason", "still needed"],
            );
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_entry_is_live_again() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["entry", "show", "e2"])["data"]["entry"]["deleted"],
                false
            );
        }
    }

    #[test]
    fn when_it_is_linked_then_it_exits_1_as_entry_deleted() {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "three",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.ack_pending("s1");

        let run = attempt(&env, &["entry", "link", "e2", "--related-to", "e3"]);

        assert_eq!(refusal(&run), (1, "ENTRY_DELETED".to_owned()));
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

/// Each `orcnotes ...` command quoted in a refusal's message, in order.
fn advised(run: &Run) -> Vec<String> {
    let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

/// Runs an advised command as s1 with `--json`, with `reason` for its
/// `<text>`.
fn run_advice(env: &Env, command: &str, reason: &str) -> Run {
    let words: Vec<&str> = command
        .split_whitespace()
        .skip(1)
        .map(|word| if word == "<text>" { reason } else { word })
        .collect();
    attempt(env, &words)
}
