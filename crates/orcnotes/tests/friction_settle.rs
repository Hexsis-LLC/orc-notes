//! `orcnotes checkpoint settle <friction item> --outcome recorded
//! --friction-kind --friction-key [--friction-note]`: one command records
//! each friction occurrence as `friction add` would and settles the
//! checkpoint's friction item, or refuses and changes nothing; and the
//! friction item gives that form among its ways, which runs as written
//! (agent-friction FR-002 to FR-005, AC-002, AC-003).

mod support;

use serde_json::Value;
use support::{Env, Run};

const QUOTE: &str = "shell:quote";
const SLOW: &str = "build:slow";

mod given_an_open_checkpoint_whose_only_item_is_the_friction_question {
    use super::*;

    fn setup() -> Env {
        open_friction_checkpoint()
    }

    mod when_s1_settles_it_recording_two_occurrences_with_notes {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let settled = env.json(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                QUOTE,
                "--friction-note",
                "Quoted a backtick.",
                "--friction-kind",
                "slow-command",
                "--friction-key",
                SLOW,
                "--friction-note",
                "The build took 9 minutes.",
            ]);
            (env, settled)
        }

        #[test]
        fn then_it_settles_the_item_as_recorded() {
            let (_, settled) = act();
            assert_eq!(
                settled["data"]["settled"][0]["outcome"], "recorded",
                "{settled}"
            );
        }

        #[test]
        fn then_friction_show_lists_the_first_occurrence_with_its_note() {
            let (env, _) = act();
            let shown = env.json(&["friction", "show", QUOTE]);
            assert_eq!(occurrence_notes(&shown), ["Quoted a backtick."], "{shown}");
        }

        #[test]
        fn then_friction_show_lists_the_second_occurrence_under_its_kind() {
            let (env, _) = act();
            let shown = env.json(&["friction", "show", SLOW]);
            assert_eq!(
                (
                    shown["data"]["key"]["kind"].as_str(),
                    occurrence_notes(&shown)
                ),
                (Some("slow-command"), vec!["The build took 9 minutes."]),
                "{shown}"
            );
        }

        #[test]
        fn then_each_occurrence_counts_as_a_write() {
            let env = setup();
            let before = write_count(&env);
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                QUOTE,
                "--friction-kind",
                "slow-command",
                "--friction-key",
                SLOW,
            ]);
            assert_eq!(write_count(&env), before + 2);
        }
    }

    mod when_s1_settles_it_in_text {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                QUOTE,
            ])
        }

        #[test]
        fn then_it_prints_the_occurrence_it_recorded() {
            let stdout = act().stdout;
            assert!(
                stdout.contains(&format!("Recorded friction {QUOTE} [shell]: 1 of 3")),
                "{stdout}"
            );
        }
    }

    mod when_one_kind_is_unknown {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                QUOTE,
                "--friction-kind",
                "grumble",
                "--friction-key",
                SLOW,
            ]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_friction_kind_unknown() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "FRICTION_KIND_UNKNOWN");
        }

        #[test]
        fn then_it_records_no_occurrence() {
            let (env, _) = act();
            let listed = env.json(&["friction", "list"]);
            assert_eq!(listed["data"]["keys"], serde_json::json!([]), "{listed}");
        }

        #[test]
        fn then_the_item_stays_pending() {
            let (env, _) = act();
            assert_eq!(item_state(&env, "c2.1"), "pending");
        }
    }

    // Review round 1 of #222, L3.
    mod when_a_key_has_the_wrong_shape {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                "Not A Key",
            ]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_naming_the_key_rule() {
            let (_, run) = act();
            let message = run.json()["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            assert!(message.contains("isn't a friction key"), "{message}");
        }

        #[test]
        fn then_it_records_no_occurrence() {
            let (env, _) = act();
            let listed = env.json(&["friction", "list"]);
            assert_eq!(listed["data"]["keys"], serde_json::json!([]), "{listed}");
        }

        #[test]
        fn then_the_item_stays_pending() {
            let (env, _) = act();
            assert_eq!(item_state(&env, "c2.1"), "pending");
        }
    }

    mod when_it_is_given_with_another_outcome {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "none",
                "--friction-kind",
                "shell",
                "--friction-key",
                QUOTE,
            ]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_invalid_input() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "INVALID_INPUT");
        }

        #[test]
        fn then_the_item_stays_pending() {
            let (env, _) = act();
            assert_eq!(item_state(&env, "c2.1"), "pending");
        }
    }

    mod when_the_kinds_and_keys_differ_in_number {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                QUOTE,
                "--friction-key",
                SLOW,
            ])
        }

        // Review round 1 of #222, L3: an unknown flag exits 2 too, so the
        // message shows it is the pairing rule that refused it.
        #[test]
        fn then_it_exits_2_saying_the_flags_pair_by_order() {
            let run = act();
            assert_eq!(
                (run.code, run.stderr.contains("pair by order")),
                (2, true),
                "{}",
                run.stderr
            );
        }
    }

    mod when_one_note_is_given_for_two_occurrences {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                QUOTE,
                "--friction-note",
                "One note.",
                "--friction-kind",
                "slow-command",
                "--friction-key",
                SLOW,
            ])
        }

        // Review round 1 of #222, L3: an unknown flag exits 2 too, so the
        // message shows it is the pairing rule that refused it.
        #[test]
        fn then_it_exits_2_saying_the_flags_pair_by_order() {
            let run = act();
            assert_eq!(
                (run.code, run.stderr.contains("pair by order")),
                (2, true),
                "{}",
                run.stderr
            );
        }
    }

    mod when_s1_runs_the_items_one_command_way_as_given {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
            let way = shown["data"]["checkpoint"]["items"][0]["alternatives"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .find(|way| way.contains("--friction-kind"))
                .unwrap_or_default()
                .replace("<kind>", "shell")
                .replace("<key>", QUOTE);
            let words: Vec<&str> = way.split(' ').skip(1).collect();
            let run = env.run(&words);
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}", run.stderr);
        }

        #[test]
        fn then_the_item_is_settled() {
            let (env, _) = act();
            assert_eq!(item_state(&env, "c2.1"), "settled");
        }
    }
}

mod given_the_friction_question_and_a_line_item_open {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&["--session", "s1", "log", "add", "Looked around."]);
        let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
        assert_eq!(
            item_kinds(&opened["data"]["checkpoint"]),
            ["log_line", "friction"],
            "{opened}"
        );
        env
    }

    mod when_s1_settles_both_recording_friction {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let refused = env
                .run(&[
                    "--json",
                    "--session",
                    "s1",
                    "checkpoint",
                    "settle",
                    "c2.1",
                    "c2.2",
                    "--outcome",
                    "recorded",
                    "--friction-kind",
                    "shell",
                    "--friction-key",
                    QUOTE,
                ])
                .json();
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_with_invalid_input() {
            let (_, refused) = act();
            assert_eq!(refused["error"]["code"], "INVALID_INPUT");
        }

        #[test]
        fn then_it_names_the_line_item_and_the_outcomes_it_takes() {
            let (_, refused) = act();
            let message = refused["error"]["message"].as_str().unwrap_or_default();
            assert!(
                message.contains("c2.1 is a log_line item, which takes no-promise or follow-up"),
                "{message}"
            );
        }

        #[test]
        fn then_it_records_no_occurrence() {
            let (env, _) = act();
            let listed = env.json(&["friction", "list"]);
            assert_eq!(listed["data"]["keys"], serde_json::json!([]), "{listed}");
        }

        // Review round 1 of #222, L3.
        #[test]
        fn then_both_items_stay_pending() {
            let (env, _) = act();
            assert_eq!(
                (item_state(&env, "c2.1"), item_state(&env, "c2.2")),
                ("pending".to_owned(), "pending".to_owned())
            );
        }
    }
}

// Review round 1 of #222, L3: a refusal partway through the occurrences,
// once the first is recorded, rolls the whole command back.
mod given_shell_quote_recorded_as_shell_and_the_friction_question_open {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "add",
            "shell",
            "--key",
            QUOTE,
        ]);
        let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
        assert_eq!(
            item_kinds(&opened["data"]["checkpoint"]),
            ["friction"],
            "{opened}"
        );
        env
    }

    mod when_its_second_occurrence_gives_the_key_another_kind {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "slow-command",
                "--friction-key",
                SLOW,
                "--friction-kind",
                "error",
                "--friction-key",
                QUOTE,
            ]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_saying_a_key_keeps_its_kind() {
            let (_, run) = act();
            let message = run.json()["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            assert!(message.contains("keeps its kind"), "{message}");
        }

        #[test]
        fn then_the_first_occurrence_is_not_recorded() {
            let (env, _) = act();
            let keys: Vec<String> = env.json(&["friction", "list"])["data"]["keys"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|key| key["key"].as_str().map(str::to_owned))
                .collect();
            assert!(!keys.iter().any(|key| key == SLOW), "{keys:?}");
        }

        #[test]
        fn then_the_item_stays_pending() {
            let (env, _) = act();
            assert_eq!(item_state(&env, "c2.1"), "pending");
        }
    }
}

mod given_a_shell_key_recorded_twice_and_the_friction_question_open {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        for _ in 0..2 {
            env.ok(&[
                "--session",
                "s1",
                "friction",
                "add",
                "shell",
                "--key",
                QUOTE,
            ]);
        }
        let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
        assert_eq!(
            item_kinds(&opened["data"]["checkpoint"]),
            ["friction"],
            "{opened}"
        );
        env
    }

    mod when_s1_records_a_third_with_the_settle {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "shell",
                "--friction-key",
                QUOTE,
            ]);
            (env, run)
        }

        #[test]
        fn then_it_prints_the_key_as_due() {
            let (_, run) = act();
            assert!(run.stdout.contains("Friction due:"), "{}", run.stdout);
        }

        #[test]
        fn then_the_sessions_next_write_is_refused_with_friction_pending() {
            let (env, _) = act();
            let next = env.run(&["--json", "--session", "s1", "log", "add", "Next."]);
            assert_eq!(next.json()["error"]["code"], "FRICTION_PENDING");
        }
    }
}

mod given_a_shell_key_pending_in_s1_and_the_friction_question_open {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        for _ in 0..3 {
            env.ok(&[
                "--session",
                "s1",
                "friction",
                "add",
                "shell",
                "--key",
                QUOTE,
            ]);
        }
        env
    }

    mod when_s1_records_another_with_the_settle {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "recorded",
                "--friction-kind",
                "slow-command",
                "--friction-key",
                SLOW,
            ]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_friction_pending() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "FRICTION_PENDING");
        }

        #[test]
        fn then_it_records_nothing_under_the_new_key() {
            let (env, _) = act();
            let listed = env.json(&["friction", "list"]);
            let keys: Vec<&str> = listed["data"]["keys"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|key| key["key"].as_str())
                .collect();
            assert_eq!(keys, [QUOTE], "{listed}");
        }

        #[test]
        fn then_the_item_stays_pending() {
            let (env, _) = act();
            assert_eq!(item_state(&env, "c2.1"), "pending");
        }
    }
}

/// s1, whose first checkpoint the helper settles, then `checkpoint run` opens c2, whose
/// one item, c2.1, is the friction question.
fn open_friction_checkpoint() -> Env {
    let env = Env::with_session();
    let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
    assert_eq!(
        item_kinds(&opened["data"]["checkpoint"]),
        ["friction"],
        "{opened}"
    );
    env
}

fn item_kinds(checkpoint: &Value) -> Vec<&str> {
    checkpoint["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["kind"].as_str())
        .collect()
}

fn item_state(env: &Env, id: &str) -> String {
    let shown = env.json(&["--session", "s1", "checkpoint", "show", "c2"]);
    shown["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .and_then(|item| item["state"].as_str())
        .unwrap_or_default()
        .to_owned()
}

fn occurrence_notes(shown: &Value) -> Vec<&str> {
    shown["data"]["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|occurrence| occurrence["note"].as_str())
        .collect()
}

fn write_count(env: &Env) -> i64 {
    env.json(&["session", "list"])["data"]["sessions"][0]["write_count"]
        .as_i64()
        .unwrap()
}
