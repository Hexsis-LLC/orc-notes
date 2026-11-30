//! `orcnotes workspace set` changes the tracking thresholds only with the
//! user's words, and `orcnotes workspace show` prints each effective value and
//! whether it is the default (spec FR-016, FR-028, FR-039, AC-017).

mod support;

use support::{Env, Run};

/// The user's words the threshold changes in these tests record.
const WORDS: &str = "let entries drift for five lines";

mod given_a_workspace_with_the_session_s1 {
    use super::*;

    fn setup() -> Env {
        Env::with_session()
    }

    #[test]
    fn when_the_workspace_is_shown_then_the_text_prints_the_default_drift_after() {
        let env = setup();

        let run = env.ok(&["workspace", "show"]);

        assert!(
            run.stdout.contains("drift after: 3 log lines (default)"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_workspace_is_shown_then_the_text_prints_the_default_checkpoint_interval() {
        let env = setup();

        let run = env.ok(&["workspace", "show"]);

        assert!(
            run.stdout
                .contains("checkpoint min interval: 20m (default)"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_workspace_is_shown_as_json_then_drift_after_is_3_and_the_default() {
        let env = setup();

        let shown = env.json(&["workspace", "show"]);

        let drift = &shown["data"]["settings"]["drift_after"];
        assert_eq!(
            (drift["value"].clone(), drift["default"].clone()),
            (3.into(), true.into())
        );
    }

    mod when_drift_after_is_set_to_5_with_the_users_words {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "workspace",
                "set",
                "--drift-after",
                "5",
                "--user-said",
                WORDS,
            ]);
            (env, run)
        }

        #[test]
        fn then_it_exits_0() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_its_setting_event_records_the_users_words() {
            let (_, run) = act();
            let events = &run.json()["data"]["setting_events"];
            assert_eq!(
                (events[0]["setting"].clone(), events[0]["user_said"].clone()),
                ("drift_after".into(), WORDS.into())
            );
        }

        #[test]
        fn then_workspace_show_reports_5_and_not_the_default() {
            let (env, _) = act();
            let shown = env.json(&["workspace", "show"]);
            let drift = &shown["data"]["settings"]["drift_after"];
            assert_eq!(
                (drift["value"].clone(), drift["default"].clone()),
                (5.into(), false.into())
            );
        }

        #[test]
        fn then_workspace_show_prints_the_users_words() {
            let (env, _) = act();
            let run = env.ok(&["workspace", "show"]);
            assert!(run.stdout.contains(WORDS), "{}", run.stdout);
        }
    }

    #[test]
    fn when_drift_after_is_set_in_text_then_it_says_what_changed() {
        let env = setup();

        let run = env.ok(&[
            "--session",
            "s1",
            "workspace",
            "set",
            "--drift-after",
            "5",
            "--user-said",
            WORDS,
        ]);

        assert!(
            run.stdout
                .contains("drift after: 5 log lines (was 3, the default)"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_drift_after_is_set_without_the_users_words_then_it_exits_2() {
        let env = setup();

        let run = env.run(&["--session", "s1", "workspace", "set", "--drift-after", "5"]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_the_users_words_are_given_without_a_threshold_then_it_exits_2() {
        let env = setup();

        let run = env.run(&[
            "--session",
            "s1",
            "workspace",
            "set",
            "--idle-after",
            "3d",
            "--user-said",
            WORDS,
        ]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_drift_after_is_both_set_and_cleared_then_it_exits_2() {
        let env = setup();

        let run = env.run(&[
            "--session",
            "s1",
            "workspace",
            "set",
            "--drift-after",
            "5",
            "--clear-drift-after",
            "--user-said",
            WORDS,
        ]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_the_users_words_are_blank_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = set_json(&env, &["--friction-after", "4", "--user-said", "  "]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_checkpoint_every_is_set_to_0_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = set_json(&env, &["--checkpoint-every", "0", "--user-said", WORDS]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_drift_after_is_set_to_minus_1_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = set_json(&env, &["--drift-after", "-1", "--user-said", WORDS]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_the_checkpoint_interval_is_set_to_0s_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = set_json(
            &env,
            &["--checkpoint-min-interval", "0s", "--user-said", WORDS],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_the_checkpoint_interval_is_set_to_30m_then_workspace_show_reports_1800_seconds() {
        let env = setup();
        set_json(
            &env,
            &["--checkpoint-min-interval", "30m", "--user-said", WORDS],
        );

        let shown = env.json(&["workspace", "show"]);

        assert_eq!(
            shown["data"]["settings"]["checkpoint_min_interval_secs"]["value"],
            1_800
        );
    }

    #[test]
    fn when_the_default_drift_after_is_cleared_then_it_is_refused_as_no_change() {
        let env = setup();

        let run = set_json(&env, &["--clear-drift-after", "--user-said", WORDS]);

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    #[test]
    fn when_friction_after_is_set_to_its_default_of_3_then_it_is_refused_as_no_change() {
        let env = setup();

        let run = set_json(&env, &["--friction-after", "3", "--user-said", WORDS]);

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    #[test]
    fn when_the_idle_after_rule_is_set_without_the_users_words_then_it_exits_0() {
        let env = setup();

        let run = env.run(&["--session", "s1", "workspace", "set", "--idle-after", "3d"]);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_drift_after_set_to_5 {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workspace",
            "set",
            "--drift-after",
            "5",
            "--user-said",
            WORDS,
        ]);
        env
    }

    mod when_it_is_cleared {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = set_json(
                &env,
                &["--clear-drift-after", "--user-said", "back to the default"],
            );
            (env, run)
        }

        #[test]
        fn then_its_setting_event_records_5_as_old_and_null_as_new() {
            let (_, run) = act();
            let event = &run.json()["data"]["setting_events"][0];
            assert_eq!(
                (event["old"].clone(), event["new"].clone()),
                (5.into(), serde_json::Value::Null)
            );
        }

        #[test]
        fn then_workspace_show_reports_the_default_again() {
            let (env, _) = act();
            let shown = env.json(&["workspace", "show"]);
            assert_eq!(shown["data"]["settings"]["drift_after"]["default"], true);
        }
    }

    #[test]
    fn when_it_is_set_to_5_again_then_it_is_refused_as_no_change() {
        let env = setup();

        let run = set_json(&env, &["--drift-after", "5", "--user-said", WORDS]);

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }
}

mod given_an_idle_after_rule_of_3_days {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&["workspace", "set", "--idle-after", "3d"]);
        env
    }

    mod when_it_is_set_to_3d_again_with_a_checkpoint_every_change {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = set_json(
                &env,
                &[
                    "--idle-after",
                    "3d",
                    "--checkpoint-every",
                    "20",
                    "--user-said",
                    WORDS,
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_no_change() {
            assert_eq!(refusal(&act().1), (1, "NO_CHANGE".to_owned()));
        }

        #[test]
        fn then_the_refusal_names_the_idle_after_flag() {
            let (_, run) = act();
            assert_eq!(
                run.json()["error"]["details"]["flags"],
                serde_json::json!(["--idle-after"])
            );
        }

        #[test]
        fn then_checkpoint_every_stays_the_default() {
            let (env, _) = act();
            let shown = env.json(&["workspace", "show"]);
            assert_eq!(
                shown["data"]["settings"]["checkpoint_every"]["default"],
                true
            );
        }
    }
}

/// Runs `workspace set` with `args` in the session s1, as JSON.
fn set_json(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1", "workspace", "set"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and error code of a refused run.
fn refusal(run: &Run) -> (i32, String) {
    (
        run.code,
        run.json()["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    )
}
