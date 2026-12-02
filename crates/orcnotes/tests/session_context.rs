//! `orcnotes session context` (retro-findings FR-091 to FR-094, FR-098,
//! FR-099, AC-021): after compaction, a conversation bound to a session gets
//! its summary under 10,000 characters and the session is re-armed; an
//! unknown conversation gets the open sessions and nothing is armed;
//! `--pre-compact` prints what the summary must keep and records nothing.

mod support;

use serde_json::{Value, json};
use support::{Env, Run};

const CONVERSATION: &str = "x";

/// Runs `session context` with `input` on standard input and extra
/// environment variables.
fn context(env: &Env, args: &[&str], input: &str, vars: &[(&str, &str)]) -> Run {
    let mut command = env.command(&env.repo);
    command.args(args).write_stdin(input.as_bytes().to_vec());
    for (key, value) in vars {
        command.env(key, value);
    }
    let output = command.output().unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

fn hook_input(env: &Env, id: &str, source: &str) -> String {
    json!({"session_id": id, "source": source, "cwd": env.repo}).to_string()
}

/// s1 resumed in the conversation `x`, so `x` is bound to it, with its start
/// instructions acknowledged.
fn bound() -> Env {
    let env = Env::with_session();
    env.run_with(
        &env.repo,
        &["session", "resume", "s1"],
        &[("ORCNOTES_HARNESS_SESSION", CONVERSATION)],
    );
    env.ack_pending("s1");
    env
}

fn pending(env: &Env) -> Vec<Value> {
    env.json(&["--session", "s1", "instructions", "pending"])["data"]["pending_instructions"]
        .as_array()
        .unwrap()
        .clone()
}

fn reloads(env: &Env) -> i64 {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM session_events WHERE kind = 'context_reloaded'",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

mod given_a_conversation_bound_to_s1 {
    use super::*;

    mod when_it_was_compacted {
        use super::*;

        fn act() -> (Env, Run) {
            let env = bound();
            let input = hook_input(&env, CONVERSATION, "compact");
            let run = context(
                &env,
                &["session", "context", "--harness", "claude-code"],
                &input,
                &[],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_0() {
            assert_eq!(act().1.code, 0);
        }

        #[test]
        fn then_it_says_the_context_was_compacted_and_names_the_session() {
            let (_, run) = act();
            assert!(
                run.stdout.contains("Your context was compacted")
                    && run.stdout.contains("session s1"),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_prints_under_10000_characters() {
            assert!(act().1.stdout.chars().count() <= 10_000);
        }

        #[test]
        fn then_the_start_instructions_are_pending_again() {
            let (env, _) = act();
            assert!(!pending(&env).is_empty());
        }

        #[test]
        fn then_it_records_a_context_reloaded_event() {
            let (env, _) = act();
            assert_eq!(reloads(&env), 1);
        }

        #[test]
        fn then_the_context_check_restarts() {
            let (env, _) = act();
            let check = env.json(&["session", "show", "s1"])["data"]["context_check"].clone();
            assert_eq!(check["writes_since"], json!(0));
        }
    }

    #[test]
    fn when_it_is_compacted_with_json_then_it_says_it_was_bound_and_rearmed() {
        let env = bound();
        let input = hook_input(&env, CONVERSATION, "compact");
        let run = context(
            &env,
            &["--json", "session", "context", "--harness", "claude-code"],
            &input,
            &[],
        );
        let data = run.json()["data"].clone();
        assert_eq!(
            (
                data["session"].clone(),
                data["bound"].clone(),
                data["rearmed"].clone()
            ),
            (json!("s1"), json!(true), json!(true))
        );
    }

    #[test]
    fn when_a_new_conversation_starts_then_nothing_is_rearmed() {
        let env = bound();
        let input = hook_input(&env, CONVERSATION, "startup");
        context(
            &env,
            &["session", "context", "--harness", "claude-code"],
            &input,
            &[],
        );
        assert_eq!(reloads(&env), 0);
    }

    mod when_compaction_is_about_to_happen {
        use super::*;

        fn act() -> (Env, Run) {
            let env = bound();
            let input = json!({"session_id": CONVERSATION, "cwd": env.repo}).to_string();
            let run = context(
                &env,
                &[
                    "session",
                    "context",
                    "--harness",
                    "claude-code",
                    "--pre-compact",
                ],
                &input,
                &[],
            );
            (env, run)
        }

        #[test]
        fn then_it_says_to_resume_the_session_after_compaction() {
            let (_, run) = act();
            assert!(
                run.stdout.contains(
                    "After compaction, run `orcnotes session resume s1` before your next write."
                ),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_records_nothing() {
            let (env, _) = act();
            assert_eq!((reloads(&env), pending(&env).len()), (0, 0));
        }
    }
}

mod given_a_codex_conversation_bound_to_s1 {
    use super::*;

    /// Codex's `SessionStart` input after compaction, with the fields it
    /// adds beside those Claude Code gives.
    fn codex_input(env: &Env) -> String {
        json!({
            "session_id": CONVERSATION,
            "source": "compact",
            "cwd": env.repo,
            "hook_event_name": "SessionStart",
            "model": "gpt-5-codex",
            "transcript_path": null
        })
        .to_string()
    }

    #[test]
    fn when_codex_compacted_it_then_the_session_is_reinjected_and_rearmed() {
        let env = bound();
        let run = context(
            &env,
            &["--json", "session", "context", "--harness", "codex"],
            &codex_input(&env),
            &[],
        );
        let data = run.json()["data"].clone();
        assert_eq!(
            (data["session"].clone(), data["rearmed"].clone()),
            (json!("s1"), json!(true))
        );
    }
}

mod given_an_unknown_conversation {
    use super::*;

    mod when_it_was_compacted {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::with_session();
            let input = hook_input(&env, "unknown", "compact");
            let run = context(
                &env,
                &["session", "context", "--harness", "claude-code"],
                &input,
                &[],
            );
            (env, run)
        }

        #[test]
        fn then_it_lists_the_open_sessions_and_says_to_resume() {
            let (_, run) = act();
            assert!(
                run.stdout.contains("s1  (claude-code, open)")
                    && run.stdout.contains("Run `orcnotes session resume <name>`"),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_nothing_is_made_pending() {
            let (env, _) = act();
            assert_eq!(pending(&env), Vec::<Value>::new());
        }
    }

    #[test]
    fn when_claude_code_gives_an_env_file_then_the_conversation_is_exported_to_it() {
        let env = Env::with_session();
        let file = env.root.path().join("claude-env");
        let input = hook_input(&env, "conv-9", "startup");
        context(
            &env,
            &["session", "context", "--harness", "claude-code"],
            &input,
            &[("CLAUDE_ENV_FILE", file.to_str().unwrap())],
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "export ORCNOTES_HARNESS_SESSION='conv-9'\n"
        );
    }
}

mod given_input_that_isnt_json {
    use super::*;

    #[test]
    fn when_the_hook_runs_then_it_exits_0() {
        let env = Env::with_session();
        let run = context(
            &env,
            &["session", "context", "--harness", "claude-code"],
            "garbage",
            &[],
        );
        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

mod given_no_harness {
    use super::*;

    #[test]
    fn when_it_runs_by_hand_then_it_is_a_usage_error() {
        let env = Env::with_session();
        assert_eq!(context(&env, &["session", "context"], "", &[]).code, 2);
    }

    #[test]
    fn when_the_harness_is_unknown_then_it_is_refused_as_harness_unknown() {
        let env = Env::with_session();
        let run = context(
            &env,
            &["--json", "session", "context", "--harness", "nope"],
            "",
            &[],
        );
        assert_eq!(run.json()["error"]["code"], json!("HARNESS_UNKNOWN"));
    }
}
