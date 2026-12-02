mod support;

use serde_json::Value;
use support::Env;

/// The baseline's start instruction, pending in a session that just started.
const START: &str = "i1";

/// The baseline's close instruction, not pending in a new session.
const CLOSE: &str = "i2";

/// A baseline workspace with the session s1 just started, so its start
/// instruction is pending.
fn started() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env
}

mod given_a_session_with_its_start_instruction_pending {
    use super::*;

    mod when_a_log_line_is_written_for_it {
        use super::*;

        fn act() -> (Env, Value) {
            let env = started();
            let envelope = env.json(&[
                "--session",
                "s1",
                "log",
                "add",
                "DB is 4 MB",
                "--for",
                START,
            ]);
            (env, envelope)
        }

        #[test]
        fn then_it_succeeds() {
            assert_eq!(act().1["ok"], true);
        }

        #[test]
        fn then_the_line_is_written() {
            let (env, _) = act();
            let log = env.json(&["log"]);
            assert_eq!(log["data"]["log_lines"][0]["text"], "DB is 4 MB");
        }

        #[test]
        fn then_the_start_instruction_is_no_longer_pending() {
            let (env, _) = act();
            assert!(pending_ids(&env).is_empty());
        }

        #[test]
        fn then_its_acknowledgement_names_the_line_as_evidence() {
            let (env, _) = act();
            assert_eq!(evidence(&env)["log_lines"][0]["text"], "DB is 4 MB");
        }

        #[test]
        fn then_its_acknowledgement_names_the_command_as_evidence() {
            let (env, _) = act();
            assert_eq!(evidence(&env)["command"], "log add");
        }
    }

    #[test]
    fn when_a_workflow_is_created_for_it_then_its_acknowledgement_names_the_command_as_evidence() {
        let env = started();
        env.ok(&[
            "--session",
            "s1",
            "workflow",
            "create",
            "research",
            "--for",
            START,
        ]);

        assert_eq!(evidence(&env)["command"], "workflow create");
    }

    #[test]
    fn when_a_workspace_friction_policy_is_set_for_it_then_its_acknowledgement_names_the_command_as_evidence()
     {
        let env = started();
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "policy",
            "set",
            "shell",
            "fix",
            "--scope",
            "workspace",
            "--user-said",
            "Fix shell issues yourself",
            "--for",
            START,
        ]);

        assert_eq!(evidence(&env)["command"], "friction policy set");
    }

    #[test]
    fn when_a_workspace_friction_policy_is_set_for_it_then_its_acknowledgement_names_the_policy_set()
     {
        let env = started();
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "policy",
            "set",
            "shell",
            "fix",
            "--scope",
            "workspace",
            "--user-said",
            "Fix shell issues yourself",
            "--for",
            START,
        ]);

        assert_eq!(
            evidence(&env)["friction_policies"],
            serde_json::json!([{"scope": "workspace", "kind": "shell", "mode": "fix"}])
        );
    }

    #[test]
    fn when_friction_is_recorded_for_it_then_its_acknowledgement_names_the_occurrence() {
        let env = started();
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "add",
            "shell",
            "--key",
            "shell:quote",
            "--for",
            START,
        ]);

        assert_eq!(
            evidence(&env)["friction"],
            serde_json::json!([{"key": "shell:quote", "occurrence": 1}])
        );
    }

    #[test]
    fn when_a_retro_is_recorded_for_it_then_its_acknowledgement_names_the_retro() {
        let env = started();
        env.ok(&[
            "--session",
            "s1",
            "retro",
            "record",
            "--summary",
            "Nothing slipped.",
            "--for",
            START,
        ]);

        assert_eq!(
            evidence(&env)["retros"],
            serde_json::json!([{"retro": "r1"}])
        );
    }

    #[test]
    fn when_friction_settle_is_given_it_then_it_is_refused_as_invalid_input() {
        let env = started();

        let envelope = env.json(&[
            "--session",
            "s1",
            "friction",
            "settle",
            "shell:quote",
            "--outcome",
            "dismissed",
            "--reason",
            "Not friction",
            "--for",
            START,
        ]);

        assert_eq!(envelope["error"]["code"], "INVALID_INPUT");
    }

    mod when_a_log_line_is_written_for_an_instruction_that_isnt_pending {
        use super::*;

        fn act() -> (Env, Value) {
            let env = started();
            let envelope = env.json(&[
                "--session",
                "s1",
                "log",
                "add",
                "DB is 4 MB",
                "--for",
                START,
                "--for",
                CLOSE,
            ]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_not_pending() {
            assert_eq!(act().1["error"]["code"], "INSTRUCTION_NOT_PENDING");
        }

        #[test]
        fn then_no_line_is_written() {
            let (env, _) = act();
            let log = env.json(&["log"]);
            assert!(log["data"]["log_lines"].as_array().unwrap().is_empty());
        }

        #[test]
        fn then_the_start_instruction_stays_pending() {
            let (env, _) = act();
            assert_eq!(pending_ids(&env), [START]);
        }
    }

    #[test]
    fn when_a_log_line_is_written_without_naming_it_then_the_refusal_says_it_can_be_named_with_for()
    {
        let env = started();

        let refused = env.json(&["--session", "s1", "log", "add", "DB is 4 MB"]);

        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("`--for <id>`"), "{message}");
    }

    #[test]
    fn when_entries_are_listed_for_it_then_it_is_refused_as_invalid_input() {
        let env = started();

        let refused = env.json(&["entry", "list", "--for", START]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_it_is_acknowledged_with_for_then_it_is_refused_as_invalid_input() {
        let env = started();

        let refused = env.json(&[
            "--session",
            "s1",
            "instructions",
            "ack",
            START,
            "--for",
            START,
        ]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_session_is_closed_for_it_then_it_is_refused_as_invalid_input() {
        let env = started();

        let refused = env.json(&["session", "close", "s1", "--for", START]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_a_global_instruction_is_added_for_it_without_a_session_then_it_is_refused_as_session_required()
     {
        let env = started();

        let refused = env.json(&[
            "instructions",
            "add",
            "Check twice.",
            "--layer",
            "global",
            "--cadence",
            "start",
            "--for",
            START,
        ]);

        assert_eq!(refused["error"]["code"], "SESSION_REQUIRED");
    }
}

mod given_a_session_with_two_start_instructions_pending {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&[
            "instructions",
            "add",
            "Read the plan.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env
    }

    mod when_a_log_line_is_written_for_only_one_of_them {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let envelope = env.json(&[
                "--session",
                "s1",
                "log",
                "add",
                "DB is 4 MB",
                "--for",
                START,
            ]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().1["error"]["code"], "INSTRUCTIONS_PENDING");
        }

        #[test]
        fn then_no_line_is_written() {
            let (env, _) = act();
            let log = env.json(&["log"]);
            assert!(log["data"]["log_lines"].as_array().unwrap().is_empty());
        }

        #[test]
        fn then_both_stay_pending() {
            let (env, _) = act();
            assert_eq!(pending_ids(&env).len(), 2);
        }
    }
}

fn pending_ids(env: &Env) -> Vec<String> {
    let listed = env.json(&["--session", "s1", "instructions", "pending"]);
    listed["data"]["pending_instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pending| pending["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The evidence of the latest acknowledgement, read from the database,
/// since no command prints it.
fn evidence(env: &Env) -> Value {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let text: String = conn
        .query_row(
            "SELECT evidence FROM instruction_acks ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str(&text).unwrap()
}
