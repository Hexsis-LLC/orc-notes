//! Revisit times (retro-findings FR-032 to FR-037, AC-008): an entry parked
//! with `--revisit` isn't overdue and raises no `next_step_stale` item
//! until then; from then its staleness rule counts from the revisit time.

mod support;

use serde_json::{Value, json};
use support::{Env, Run};

/// Session s1 holding e1 "wait for the AUR account" in `work`/`doing`,
/// whose `doing` status has a one-hour check-within rule.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "workflow",
        "status",
        "set",
        "work",
        "doing",
        "--check-within",
        "1h",
    ]);
    env.write(&[
        "entry",
        "add",
        "wait for the AUR account",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and the error code `run` printed, if it printed JSON.
fn error_code(run: &Run) -> (i32, Option<String>) {
    let code = serde_json::from_str::<Value>(&run.stdout)
        .ok()
        .and_then(|out| out["error"]["code"].as_str().map(str::to_owned));
    (run.code, code)
}

fn revisit_at(env: &Env) -> Value {
    env.json(&["entry", "show", "e1"])["data"]["entry"]["revisit_at"].clone()
}

fn park(env: &Env, when: &str) -> Run {
    s1(
        env,
        &[
            "entry",
            "next",
            "e1",
            "--next-step",
            "Wait for the account.",
            "--next-by",
            "agent",
            "--revisit",
            when,
            "--reason",
            "Waits on the account.",
        ],
    )
}

fn overdue(env: &Env) -> Vec<Value> {
    env.json(&["entry", "list", "--overdue"])["data"]["entries"]
        .as_array()
        .unwrap()
        .clone()
}

/// Ages the entry's last check and its revisit time by SQL offsets.
fn age(env: &Env, checked: &str, revisit: &str) {
    env.sql(&format!(
        "UPDATE entries SET checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{checked}'),
                revisit_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{revisit}') WHERE number = 1;"
    ));
}

mod given_an_entry_in_doing {
    use super::*;

    #[test]
    fn when_it_is_parked_for_3_days_then_its_revisit_time_is_set() {
        let env = setup();
        park(&env, "3d");
        assert!(revisit_at(&env).is_string());
    }

    #[test]
    fn when_it_is_parked_until_a_date_then_its_revisit_time_is_that_midnight() {
        let env = setup();
        park(&env, "2999-01-31");
        assert_eq!(revisit_at(&env), json!("2999-01-31T00:00:00.000Z"));
    }

    #[test]
    fn when_it_is_parked_until_a_past_time_then_it_is_refused_as_invalid_input() {
        let run = park(&setup(), "2001-01-01");
        assert_eq!(run.json()["error"]["code"], json!("INVALID_INPUT"));
    }

    #[test]
    fn when_it_is_parked_for_a_duration_past_the_last_storable_time_then_it_is_refused_as_invalid_input()
     {
        let run = park(&setup(), "99999999d");
        assert_eq!(error_code(&run), (1, Some("INVALID_INPUT".to_owned())));
    }

    #[test]
    fn when_it_is_finished_with_a_revisit_time_then_it_is_refused_as_invalid_input() {
        let run = s1(
            &setup(),
            &["entry", "status", "e1", "done", "--revisit", "3d"],
        );
        assert_eq!(run.json()["error"]["code"], json!("INVALID_INPUT"));
    }

    #[test]
    fn when_it_is_touched_with_a_revisit_time_then_its_revisit_time_is_set() {
        let env = setup();
        s1(
            &env,
            &[
                "entry",
                "touch",
                "e1",
                "--note",
                "Still waiting.",
                "--revisit",
                "2d",
            ],
        );
        assert!(revisit_at(&env).is_string());
    }
}

mod given_a_parked_entry {
    use super::*;

    fn parked() -> Env {
        let env = setup();
        park(&env, "3d");
        env
    }

    #[test]
    fn when_its_next_step_changes_without_a_revisit_time_then_it_is_no_longer_parked() {
        let env = parked();
        s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Ask again.",
                "--next-by",
                "agent",
            ],
        );
        assert_eq!(revisit_at(&env), Value::Null);
    }

    #[test]
    fn when_it_is_finished_then_it_is_no_longer_parked() {
        let env = parked();
        s1(&env, &["entry", "status", "e1", "done"]);
        assert_eq!(revisit_at(&env), Value::Null);
    }

    #[test]
    fn when_it_is_edited_then_it_stays_parked() {
        let env = parked();
        s1(&env, &["entry", "edit", "e1", "--append", "More detail."]);
        assert!(revisit_at(&env).is_string());
    }

    #[test]
    fn when_its_last_check_is_two_hours_old_then_it_isnt_overdue() {
        let env = parked();
        age(&env, "-2 hours", "+3 days");
        assert_eq!(overdue(&env), Vec::<Value>::new());
    }

    // It said "(in 2d)" only until the first second had gone by (#90).
    #[test]
    fn when_shown_seconds_after_it_was_parked_for_3_days_then_it_says_in_3_days() {
        let env = parked();
        age(&env, "-1 seconds", "+259198 seconds");
        let shown = env.ok(&["entry", "show", "e1"]).stdout;
        assert!(shown.contains(" (in 3d)"), "{shown}");
    }

    #[test]
    fn when_shown_then_its_line_names_the_revisit_time() {
        let env = parked();
        assert!(env.ok(&["entry", "show", "e1"]).stdout.contains(&format!(
            "parked until {}",
            revisit_at(&env).as_str().unwrap()
        )));
    }

    #[test]
    fn when_a_checkpoint_runs_after_it_changed_then_it_raises_no_next_step_stale_item() {
        let env = parked();
        s1(&env, &["entry", "edit", "e1", "--append", "More detail."]);
        let run = s1(&env, &["checkpoint", "run"]);
        let kinds: Vec<Value> = run.json()["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["kind"].clone())
            .collect();
        assert!(!kinds.contains(&json!("next_step_stale")), "{kinds:?}");
    }
}

mod given_an_entry_whose_revisit_time_has_passed {
    use super::*;

    #[test]
    fn when_it_was_30_minutes_ago_under_a_1_hour_rule_then_it_isnt_overdue() {
        let env = setup();
        park(&env, "3d");
        age(&env, "-3 hours", "-30 minutes");
        assert_eq!(overdue(&env), Vec::<Value>::new());
    }

    #[test]
    fn when_it_was_2_hours_ago_under_a_1_hour_rule_then_it_is_overdue() {
        let env = setup();
        park(&env, "3d");
        age(&env, "-3 hours", "-2 hours");
        assert_eq!(overdue(&env).len(), 1);
    }
}
