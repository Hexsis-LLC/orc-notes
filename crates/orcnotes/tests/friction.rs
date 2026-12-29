//! `orcnotes friction`: recording friction, the `Friction due:` block and
//! the envelope's `friction_due`, the `FRICTION_PENDING` hold, settling
//! under the user's policy, policies, the lists, and the `Friction` section
//! of `changes`, with every new refusal's advice run as written (spec
//! FR-022 to FR-030, FR-040, AC-022 to AC-030, AC-040, AC-045).

mod support;

use serde_json::Value;
use support::{Env, Run};

const KEY: &str = "shell:quote-in-log-text";
const WORDS: &str = "fix shell friction, don't just tell me";

mod given_a_session_s1 {
    use super::*;

    fn setup() -> Env {
        Env::with_session()
    }

    #[test]
    fn when_a_shell_key_is_recorded_twice_then_the_second_makes_nothing_due() {
        let env = setup();
        record(&env);

        let second = record(&env);

        assert_eq!(second["friction_due"], serde_json::json!([]));
    }

    mod when_a_shell_key_is_recorded_a_third_time {
        use super::*;

        fn act() -> Value {
            let env = setup();
            record(&env);
            record(&env);
            record(&env)
        }

        #[test]
        fn then_friction_due_names_the_key() {
            assert_eq!(act()["friction_due"][0]["key"], KEY);
        }

        #[test]
        fn then_friction_due_gives_the_surface_policy() {
            assert_eq!(act()["friction_due"][0]["policy"]["mode"], "surface");
        }

        #[test]
        fn then_friction_due_gives_the_settle_command() {
            assert_eq!(
                act()["friction_due"][0]["settle"],
                format!(
                    "orcnotes friction settle {KEY} --outcome surfaced --note <text> --session s1"
                )
            );
        }
    }

    mod when_the_third_occurrence_runs_as_text {
        use super::*;

        fn act() -> Run {
            let env = setup();
            record(&env);
            record(&env);
            env.ok(&["--session", "s1", "friction", "add", "shell", "--key", KEY])
        }

        #[test]
        fn then_it_prints_friction_due() {
            assert!(
                act().stdout.contains("\nFriction due:\n"),
                "{}",
                act().stdout
            );
        }

        #[test]
        fn then_it_prints_the_settle_command() {
            let stdout = act().stdout;
            assert!(
                stdout.contains(&format!(
                    "`orcnotes friction settle {KEY} --outcome surfaced --note <text> --session s1`"
                )),
                "{stdout}"
            );
        }
    }

    mod when_an_unknown_kind_is_recorded {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "friction",
                "add",
                "teleport",
                "--key",
                "x",
            ]);
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_friction_kind_unknown() {
            let (_, run) = act();
            assert_eq!(refusal(&run), (1, "FRICTION_KIND_UNKNOWN".to_owned()));
        }

        #[test]
        fn then_the_details_list_the_six_kinds() {
            let (_, run) = act();
            assert_eq!(
                run.json()["error"]["details"]["kinds"],
                serde_json::json!([
                    "error",
                    "slow-command",
                    "ignored-warning",
                    "shell",
                    "process-gap",
                    "tool-gap"
                ])
            );
        }

        #[test]
        fn then_no_key_is_recorded() {
            let (env, _) = act();
            assert_eq!(keys(&env, &["friction", "list"]), Vec::<String>::new());
        }

        #[test]
        fn then_a_listed_kind_succeeds() {
            let (env, run) = act();
            let kind = run.json()["error"]["details"]["kinds"][0]
                .as_str()
                .unwrap()
                .to_owned();
            let retried = env.run(&["--session", "s1", "friction", "add", &kind, "--key", "x"]);
            assert_eq!(retried.code, 0, "{}{}", retried.stdout, retried.stderr);
        }
    }

    #[test]
    fn when_a_recorded_key_is_recorded_with_another_kind_then_the_refusal_names_its_stored_kind() {
        let env = setup();
        record(&env);

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "friction",
            "add",
            "error",
            "--key",
            KEY,
        ]);

        let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
        assert!(message.contains("'shell'"), "{message}");
    }

    #[test]
    fn when_a_policy_is_set_without_the_users_words_then_it_exits_2() {
        let env = setup();

        let run = env.run(&[
            "--session",
            "s1",
            "friction",
            "policy",
            "set",
            "shell",
            "fix",
            "--scope",
            "workspace",
        ]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_a_surfaced_settlement_has_no_note_then_it_exits_2() {
        let env = setup();

        let run = env.run(&[
            "--session",
            "s1",
            "friction",
            "settle",
            KEY,
            "--outcome",
            "surfaced",
        ]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_a_surfaced_settlement_gives_a_link_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "friction",
            "settle",
            KEY,
            "--outcome",
            "surfaced",
            "--note",
            "told",
            "--link",
            "https://example.com",
        ]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_friction_settle_help_runs_then_cadence_names_the_combined_cadence() {
        let env = setup();

        let help = env.ok(&["friction", "settle", "--help"]).stdout;

        assert!(help.contains("every:<N>/<duration>"), "{help}");
    }

    #[test]
    fn when_the_list_filters_an_unknown_kind_then_it_is_refused_as_friction_kind_unknown() {
        let env = setup();

        let run = env.run(&["--json", "friction", "list", "--kind", "teleport"]);

        assert_eq!(refusal(&run), (1, "FRICTION_KIND_UNKNOWN".to_owned()));
    }
}

mod given_a_shell_key_recorded_twice_in_s1 {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        record(&env);
        record(&env);
        env
    }

    const SETTLE: &[&str] = &[
        "friction",
        "settle",
        KEY,
        "--outcome",
        "surfaced",
        "--note",
        "told",
    ];

    #[test]
    fn when_it_is_settled_then_it_exits_1_as_friction_not_pending() {
        let env = setup();

        assert_eq!(
            refusal(&attempt(&env, SETTLE)),
            (1, "FRICTION_NOT_PENDING".to_owned())
        );
    }

    #[test]
    fn when_it_is_settled_after_the_advised_occurrence_then_it_succeeds() {
        let env = setup();
        let advice = advised(&attempt(&env, SETTLE));

        let run = after(&env, &advice, SETTLE);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_a_shell_key_recorded_twice_in_s1_and_friction_after_lowered_to_1 {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        record(&env);
        record(&env);
        env.write(&[
            "workspace",
            "set",
            "--friction-after",
            "1",
            "--user-said",
            "one is enough",
        ]);
        env
    }

    mod when_friction_list_runs {
        use super::*;

        fn act() -> Run {
            setup().ok(&["friction", "list"])
        }

        #[test]
        fn then_it_doesnt_label_the_key_below_threshold() {
            let stdout = act().stdout;
            assert!(!stdout.contains("below threshold"), "{stdout}");
        }

        #[test]
        fn then_it_says_the_next_occurrence_makes_it_pending() {
            let stdout = act().stdout;
            assert!(
                stdout.contains("the next occurrence makes it pending"),
                "{stdout}"
            );
        }
    }

    #[test]
    fn when_friction_list_runs_as_json_then_its_state_is_threshold_reached() {
        let env = setup();

        let listed = env.json(&["friction", "list"]);

        assert_eq!(listed["data"]["keys"][0]["state"], "threshold_reached");
    }

    #[test]
    fn when_it_is_settled_after_the_advised_occurrence_then_it_succeeds() {
        let env = setup();
        let settle = &[
            "friction",
            "settle",
            KEY,
            "--outcome",
            "surfaced",
            "--note",
            "told",
        ];
        let advice = advised(&attempt(&env, settle));

        let run = after(&env, &advice, settle);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_a_shell_key_pending_in_s1 {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        make_pending(&env);
        env
    }

    const ADD: &[&str] = &[
        "entry",
        "add",
        "Held",
        "--workflow",
        "work",
        "--status",
        "todo",
    ];
    const FILED: &[&str] = &[
        "friction",
        "settle",
        KEY,
        "--outcome",
        "filed",
        "--link",
        "https://github.com/Hexsis-LLC/orc-notes/issues/40",
    ];

    mod when_s1_adds_an_entry {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(&env, ADD);
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_friction_pending() {
            let (_, run) = act();
            assert_eq!(refusal(&run), (1, "FRICTION_PENDING".to_owned()));
        }

        #[test]
        fn then_the_details_list_the_key() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["details"]["friction"][0]["key"], KEY);
        }

        #[test]
        fn then_no_entry_is_written() {
            let (env, _) = act();
            let listed = env.json(&["entry", "list", "--all"]);
            assert_eq!(listed["data"]["entries"], serde_json::json!([]));
        }
    }

    #[test]
    fn when_s1_adds_an_entry_after_the_advised_settlement_then_it_succeeds() {
        let env = setup();
        let advice = advised(&attempt(&env, ADD));

        let run = after(&env, &advice, ADD);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_s2_adds_an_entry_then_it_succeeds() {
        let env = setup();
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env.ack_pending("s2");

        let run = env.run(&[
            "--session",
            "s2",
            "entry",
            "add",
            "Free",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_s1_closes_then_it_exits_1_as_friction_pending() {
        let env = setup();

        let run = env.run(&["--json", "session", "close", "s1"]);

        assert_eq!(refusal(&run), (1, "FRICTION_PENDING".to_owned()));
    }

    mod when_it_is_settled_as_filed {
        use super::*;

        fn act() -> Run {
            attempt(&setup(), FILED)
        }

        #[test]
        fn then_it_exits_1_as_friction_outcome_not_allowed() {
            assert_eq!(
                refusal(&act()),
                (1, "FRICTION_OUTCOME_NOT_ALLOWED".to_owned())
            );
        }

        #[test]
        fn then_the_message_names_the_surface_mode_and_its_source() {
            let message = act().json()["error"]["message"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(message.contains("`surface`, from the default"), "{message}");
        }

        #[test]
        fn then_the_details_give_the_commands_as_a_shell_runs_them() {
            let details = act().json()["error"]["details"].clone();
            assert_eq!(
                [&details["settle"], &details["dismiss"]],
                [
                    "orcnotes friction settle shell:quote-in-log-text --outcome surfaced --note <text> --session s1",
                    "orcnotes friction settle shell:quote-in-log-text --outcome dismissed --reason <text> --session s1",
                ]
            );
        }
    }

    #[test]
    fn when_the_first_choice_a_refused_filed_settlement_advises_runs_then_it_succeeds() {
        let env = setup();
        let advice = advised(&attempt(&env, FILED));

        let run = run_advised(&env, &advice[0]);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_the_dismissal_a_refused_filed_settlement_advises_runs_then_it_succeeds() {
        let env = setup();
        let advice = advised(&attempt(&env, FILED));

        let run = run_advised(&env, &advice[1]);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    mod when_it_is_settled_as_surfaced {
        use super::*;

        fn act() -> Env {
            let env = setup();
            env.write(&[
                "friction",
                "settle",
                KEY,
                "--outcome",
                "surfaced",
                "--note",
                "told the user",
            ]);
            env
        }

        #[test]
        fn then_s1_can_add_an_entry_again() {
            let run = attempt(&act(), ADD);
            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_next_occurrence_starts_the_count_at_1() {
            let env = act();
            let recorded = record(&env);
            assert_eq!(recorded["data"]["key"]["count"], 1);
        }
    }

    #[test]
    fn when_it_is_settled_as_dismissed_then_it_succeeds() {
        let env = setup();

        let settled = env.write(&[
            "friction",
            "settle",
            KEY,
            "--outcome",
            "dismissed",
            "--reason",
            "one-off",
        ]);

        assert_eq!(settled["data"]["settlement"]["outcome"], "dismissed");
    }

    mod when_the_list_shows_only_pending_keys {
        use super::*;

        fn act() -> Value {
            let env = setup();
            env.write(&[
                "friction",
                "settle",
                KEY,
                "--outcome",
                "surfaced",
                "--note",
                "told",
            ]);
            env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
            env.ack_pending("s2");
            // error:once goes first: once tool-gap:no-flag is pending, it
            // holds s2's writes.
            env.ok(&[
                "--session",
                "s2",
                "friction",
                "add",
                "error",
                "--key",
                "error:once",
            ]);
            for _ in 0..3 {
                env.ok(&[
                    "--session",
                    "s2",
                    "friction",
                    "add",
                    "tool-gap",
                    "--key",
                    "tool-gap:no-flag",
                ]);
            }
            env.json(&["friction", "list", "--pending"])
        }

        #[test]
        fn then_it_lists_only_the_pending_key() {
            let listed = act();
            let keys: Vec<&str> = listed["data"]["keys"]
                .as_array()
                .unwrap()
                .iter()
                .map(|key| key["key"].as_str().unwrap())
                .collect();
            assert_eq!(keys, ["tool-gap:no-flag"]);
        }

        #[test]
        fn then_it_names_the_session_the_key_is_pending_in() {
            assert_eq!(act()["data"]["keys"][0]["pending_session"], "s2");
        }
    }

    mod when_it_is_settled_and_shown {
        use super::*;

        fn act() -> Value {
            let env = setup();
            env.write(&[
                "friction",
                "settle",
                KEY,
                "--outcome",
                "surfaced",
                "--note",
                "told",
            ]);
            env.json(&["friction", "show", KEY])
        }

        #[test]
        fn then_it_lists_its_three_occurrences() {
            assert_eq!(act()["data"]["occurrences"].as_array().unwrap().len(), 3);
        }

        #[test]
        fn then_it_lists_its_settlement() {
            assert_eq!(act()["data"]["settlements"][0]["outcome"], "surfaced");
        }
    }

    mod when_it_is_settled_and_changes_are_listed {
        use super::*;

        fn act() -> (Value, Run) {
            let env = setup();
            env.write(&[
                "friction",
                "settle",
                KEY,
                "--outcome",
                "surfaced",
                "--note",
                "told",
            ]);
            env.write(&[
                "friction",
                "policy",
                "set",
                "shell",
                "fix",
                "--scope",
                "workspace",
                "--user-said",
                WORDS,
            ]);
            (
                env.json(&["changes", "--since", "1h"]),
                env.ok(&["changes", "--since", "1h"]),
            )
        }

        #[test]
        fn then_the_json_lists_the_occurrences() {
            let (json, _) = act();
            assert_eq!(
                json["data"]["friction"]["occurrences"]
                    .as_array()
                    .unwrap()
                    .len(),
                3
            );
        }

        #[test]
        fn then_the_json_lists_the_settlement() {
            let (json, _) = act();
            assert_eq!(json["data"]["friction"]["settlements"][0]["key"], KEY);
        }

        #[test]
        fn then_the_json_lists_the_policy_event() {
            let (json, _) = act();
            assert_eq!(
                json["data"]["friction"]["policy_events"][0]["user_said"],
                WORDS
            );
        }

        #[test]
        fn then_the_text_lists_them_under_friction() {
            let (_, text) = act();
            assert!(text.stdout.contains("\nFriction:\n"), "{}", text.stdout);
        }
    }
}

mod given_a_workspace_fix_policy_for_shell_and_a_shell_key_pending_in_s1 {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "friction",
            "policy",
            "set",
            "shell",
            "fix",
            "--scope",
            "workspace",
            "--user-said",
            WORDS,
        ]);
        make_pending(&env);
        env
    }

    #[test]
    fn when_it_is_settled_as_filed_then_the_settlement_records_the_link() {
        let env = setup();

        let settled = env.write(&[
            "friction",
            "settle",
            KEY,
            "--outcome",
            "filed",
            "--link",
            "https://github.com/Hexsis-LLC/orc-notes/issues/40",
        ]);

        assert_eq!(
            settled["data"]["settlement"]["link"],
            "https://github.com/Hexsis-LLC/orc-notes/issues/40"
        );
    }

    #[test]
    fn when_it_is_settled_as_surfaced_then_it_exits_1_as_friction_outcome_not_allowed() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "friction",
                "settle",
                KEY,
                "--outcome",
                "surfaced",
                "--note",
                "told",
            ],
        );

        assert_eq!(
            refusal(&run),
            (1, "FRICTION_OUTCOME_NOT_ALLOWED".to_owned())
        );
    }
}

mod given_a_workspace_fix_policy_for_shell_and_a_global_instruct_policy_for_every_kind {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "friction",
            "policy",
            "set",
            "shell",
            "fix",
            "--scope",
            "workspace",
            "--user-said",
            WORDS,
        ]);
        env.ok(&[
            "friction",
            "policy",
            "set",
            "all",
            "instruct",
            "--scope",
            "global",
            "--user-said",
            WORDS,
        ]);
        env
    }

    #[test]
    fn when_the_same_policy_is_set_again_then_it_exits_1_as_no_change() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "friction",
                "policy",
                "set",
                "shell",
                "fix",
                "--scope",
                "workspace",
                "--user-said",
                WORDS,
            ],
        );

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    #[test]
    fn then_the_policy_view_gives_shell_the_workspaces_policy_for_shell() {
        let env = setup();

        let shell = policy_of(&env, "shell");

        assert_eq!(
            (shell["mode"].as_str(), shell["source"].as_str()),
            (Some("fix"), Some("workspace_kind"))
        );
    }

    #[test]
    fn then_the_policy_view_gives_another_kind_the_global_policy_for_every_kind() {
        let env = setup();

        let error = policy_of(&env, "error");

        assert_eq!(
            (error["mode"].as_str(), error["source"].as_str()),
            (Some("instruct"), Some("global_all"))
        );
    }

    #[test]
    fn then_the_history_lists_both_changes() {
        let env = setup();

        let history = env.json(&["friction", "policy", "history"]);

        assert_eq!(history["data"]["events"].as_array().unwrap().len(), 2);
    }
}

mod given_a_global_instruct_policy_and_a_shell_key_pending_in_s1 {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&[
            "friction",
            "policy",
            "set",
            "all",
            "instruct",
            "--scope",
            "global",
            "--user-said",
            WORDS,
        ]);
        make_pending(&env);
        env
    }

    mod when_it_is_settled_with_an_instruction {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let settled = env.write(&[
                "friction",
                "settle",
                KEY,
                "--outcome",
                "instruction",
                "--add-instruction",
                "Quote log text with single quotes",
                "--layer",
                "global",
                "--cadence",
                "start",
            ]);
            (env, settled)
        }

        #[test]
        fn then_instructions_list_shows_it() {
            let (env, settled) = act();
            let id = settled["data"]["instruction"]["id"].clone();
            let listed = env.json(&["instructions", "list"]);
            assert!(
                listed["data"]["instructions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|instruction| instruction["id"] == id)
            );
        }

        #[test]
        fn then_the_settlement_records_its_id() {
            let (_, settled) = act();
            assert_eq!(
                settled["data"]["settlement"]["instruction"],
                settled["data"]["instruction"]["id"]
            );
        }
    }
}

/// Records one occurrence of [`KEY`] in s1, returning the envelope.
fn record(env: &Env) -> Value {
    env.write(&["friction", "add", "shell", "--key", KEY])
}

/// Records [`KEY`] three times in s1, making it pending there.
fn make_pending(env: &Env) {
    for _ in 0..3 {
        record(env);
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

/// Runs each advised command, requiring success, with text for each
/// `<text>` and a URL for each `<link>`, then runs `args` as s1.
fn after(env: &Env, advice: &[String], args: &[&str]) -> Run {
    for command in advice {
        let mut words = vec!["--json"];
        words.extend(command.split_whitespace().skip(1).map(|word| match word {
            "<text>" => "following the advice",
            "<link>" => "https://github.com/Hexsis-LLC/orc-notes/issues/40",
            word => word,
        }));
        let run = env.run(&words);
        assert_eq!(
            run.code, 0,
            "advised `{command}` failed: {}{}",
            run.stdout, run.stderr
        );
    }
    attempt(env, args)
}

/// Runs one advised command with `--json`, with text for each `<text>`.
fn run_advised(env: &Env, command: &str) -> Run {
    let mut words = vec!["--json"];
    words.extend(command.split_whitespace().skip(1).map(|word| match word {
        "<text>" => "following the advice",
        word => word,
    }));
    env.run(&words)
}

/// The keys `friction list` with `args` lists.
fn keys(env: &Env, args: &[&str]) -> Vec<String> {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run(&all).json()["data"]["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| key["key"].as_str().unwrap().to_owned())
        .collect()
}

/// The effective policy `friction policy` gives `kind`.
fn policy_of(env: &Env, kind: &str) -> Value {
    env.json(&["friction", "policy"])["data"]["policies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|policy| policy["kind"] == kind)
        .unwrap()
        .clone()
}
