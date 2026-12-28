//! A refusal repeated under the same hold prints one line naming the hold
//! and the read that lists it, while the first prints the full advice
//! (retro-findings FR-041 to FR-043, FR-046, AC-010).

mod support;

use serde_json::json;
use support::{Env, Run};

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn s1_json(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// A session s1 whose checkpoint c2 is open, holding its writes.
fn with_open_checkpoint() -> Env {
    let env = Env::with_session();
    env.ok(&["--session", "s1", "checkpoint", "run"]);
    env
}

/// The stderr line count of a text refusal.
fn lines(run: &Run) -> usize {
    run.stderr.trim_end().lines().count()
}

mod given_an_open_checkpoint {
    use super::*;

    mod when_five_writes_run_in_a_row {
        use super::*;

        fn act() -> Vec<Run> {
            let env = with_open_checkpoint();
            (1..=5)
                .map(|n| s1(&env, &["log", "add", &format!("Line {n}.")]))
                .collect()
        }

        #[test]
        fn then_the_first_prints_the_full_advice() {
            let runs = act();
            assert!(lines(&runs[0]) > 1, "{}", runs[0].stderr);
        }

        #[test]
        fn then_each_later_one_prints_one_line_naming_checkpoint_show() {
            let runs = act();
            let later: Vec<(usize, bool)> = runs[1..]
                .iter()
                .map(|run| {
                    (
                        lines(run),
                        run.stderr
                            .contains("`orcnotes checkpoint show --session s1`"),
                    )
                })
                .collect();
            assert_eq!(later, vec![(1, true); 4]);
        }

        #[test]
        fn then_each_exits_1() {
            let codes: Vec<i32> = act().iter().map(|run| run.code).collect();
            assert_eq!(codes, vec![1; 5]);
        }
    }

    mod when_two_writes_run_with_json {
        use super::*;

        fn act() -> (Run, Run) {
            let env = with_open_checkpoint();
            let first = s1_json(&env, &["log", "add", "One."]);
            let second = s1_json(&env, &["log", "add", "Two."]);
            (first, second)
        }

        #[test]
        fn then_the_first_is_not_marked_repeated() {
            assert_eq!(act().0.json()["error"]["details"]["repeated"], json!(false));
        }

        #[test]
        fn then_the_second_is_marked_repeated() {
            assert_eq!(act().1.json()["error"]["details"]["repeated"], json!(true));
        }

        #[test]
        fn then_the_second_keeps_its_full_details() {
            let (first, second) = act();
            assert_eq!(
                second.json()["error"]["details"]["items"],
                first.json()["error"]["details"]["items"]
            );
        }

        // In text the last line's `REFUSED` says it instead.
        #[test]
        fn then_the_seconds_message_starts_with_refused() {
            let run = act().1.json();
            let message = run["error"]["message"].as_str().unwrap();
            assert!(message.starts_with("Refused: checkpoint "), "{message}");
        }

        #[test]
        fn then_the_second_keeps_its_code() {
            assert_eq!(act().1.json()["error"]["code"], json!("CHECKPOINT_PENDING"));
        }
    }

    #[test]
    fn when_a_new_checkpoint_holds_the_writes_then_its_first_refusal_prints_in_full() {
        let env = with_open_checkpoint();
        s1(&env, &["log", "add", "One."]);
        s1(&env, &["log", "add", "Two."]);
        env.ok(&[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            "c2.1",
            "--outcome",
            "none",
        ]);
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        let run = s1(&env, &["log", "add", "Three."]);
        assert!(lines(&run) > 1, "{}", run.stderr);
    }

    #[test]
    fn when_the_refusal_log_cant_be_read_then_a_repeat_prints_in_full() {
        let env = with_open_checkpoint();
        s1(&env, &["log", "add", "One."]);
        env.sql("DROP TABLE refusals;");
        let run = s1(&env, &["log", "add", "Two."]);
        assert!(lines(&run) > 1, "{}", run.stderr);
    }
}

mod given_a_pending_instruction {
    use super::*;

    #[test]
    fn when_two_writes_run_then_the_second_prints_one_line_naming_instructions_pending() {
        let env = Env::with_session();
        env.ok(&[
            "instructions",
            "add",
            "Note it.",
            "--layer",
            "global",
            "--cadence",
            "every:1",
        ]);
        env.write(&["log", "add", "Brings it due."]);
        s1(&env, &["log", "add", "One."]);
        let run = s1(&env, &["log", "add", "Two."]);
        assert_eq!(
            (
                lines(&run),
                run.stderr
                    .contains("`orcnotes instructions pending --session s1`")
            ),
            (1, true),
            "{}",
            run.stderr
        );
    }
}

mod given_a_pending_friction_key {
    use super::*;

    #[test]
    fn when_two_writes_run_then_the_second_prints_one_line_naming_friction_list() {
        let env = Env::with_session();
        for _ in 0..3 {
            env.write(&["friction", "add", "shell", "--key", "shell:quotes"]);
        }
        s1(&env, &["log", "add", "One."]);
        let run = s1(&env, &["log", "add", "Two."]);
        assert_eq!(
            (
                lines(&run),
                run.stderr.contains("`orcnotes friction list --pending`")
            ),
            (1, true),
            "{}",
            run.stderr
        );
    }
}

mod given_an_overdue_entry {
    use super::*;

    #[test]
    fn when_two_writes_run_then_the_second_prints_one_line_naming_the_overdue_list() {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "todo",
            "--check-within",
            "1h",
        ]);
        env.write(&[
            "entry",
            "add",
            "late",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.sql(
            "UPDATE entries SET checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-2 hours');",
        );
        s1(&env, &["log", "add", "One."]);
        let run = s1(&env, &["log", "add", "Two."]);
        assert_eq!(
            (
                lines(&run),
                run.stderr
                    .contains("`orcnotes entry list --overdue --session s1`")
            ),
            (1, true),
            "{}",
            run.stderr
        );
    }
}

mod given_a_refusal_that_isnt_a_hold {
    use super::*;

    #[test]
    fn when_it_repeats_then_it_prints_its_full_message_again() {
        let env = Env::with_session();
        let first = s1(&env, &["entry", "touch", "e99", "--note", "x"]);
        let second = s1(&env, &["entry", "touch", "e99", "--note", "x"]);
        assert_eq!(first.stderr, second.stderr);
    }
}
