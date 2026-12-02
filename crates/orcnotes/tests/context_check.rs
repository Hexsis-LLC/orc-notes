//! The context check (retro-findings FR-070 to FR-076, AC-018): a session
//! not resumed for 40 writes or 60 minutes has its session writes held with
//! a one-line `CONTEXT_CHECK` until `session resume`, which leaves every
//! instruction's cadence alone; the thresholds change only on the user's
//! word.

mod support;

use serde_json::{Value, json};
use support::{Env, Run};

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn s1_json(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all).json()
}

fn log(env: &Env, text: &str) -> Run {
    s1(env, &["log", "add", text])
}

/// Counts `writes` more writes in s1 since its latest resume, as if it had
/// made them.
fn add_writes(env: &Env, writes: i64) {
    env.sql(&format!(
        "UPDATE sessions SET write_count = write_count + {writes} WHERE name = 's1';"
    ));
}

/// Moves s1's start, resumes, and reopens back by `offset`, such as
/// `-61 minutes`.
fn age_start(env: &Env, offset: &str) {
    env.sql(&format!(
        "UPDATE session_events SET at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{offset}')
          WHERE kind IN ('started', 'resumed', 'reopened');"
    ));
}

fn code(run: &Run) -> Value {
    serde_json::from_str::<Value>(&run.stdout)
        .map(|envelope| envelope["error"]["code"].clone())
        .unwrap_or(Value::Null)
}

fn json_code(env: &Env, args: &[&str]) -> Value {
    s1_json(env, args)["error"]["code"].clone()
}

mod given_a_session_resumed_40_writes_ago {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        add_writes(&env, 40);
        env
    }

    #[test]
    fn when_it_writes_then_it_is_refused_with_context_check() {
        assert_eq!(
            json_code(&setup(), &["log", "add", "Line."]),
            json!("CONTEXT_CHECK")
        );
    }

    #[test]
    fn when_it_writes_then_the_refusal_is_one_line() {
        let run = log(&setup(), "Line.");
        assert_eq!(run.stderr.lines().count(), 1, "{}", run.stderr);
    }

    #[test]
    fn when_it_writes_again_then_the_refusal_is_still_one_line() {
        let env = setup();
        log(&env, "Line.");
        let run = log(&env, "Line.");
        assert_eq!(run.stderr.lines().count(), 1, "{}", run.stderr);
    }

    #[test]
    fn when_it_writes_then_the_refusal_names_its_writes_and_says_to_resume() {
        let run = log(&setup(), "Line.");
        assert!(
            run.stderr.contains("hasn't been resumed for 40 writes")
                && run.stderr.contains("Run `orcnotes session resume s1`"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_it_writes_then_the_refusal_details_give_its_writes_and_thresholds() {
        let details = s1_json(&setup(), &["log", "add", "Line."])["error"]["details"].clone();
        assert_eq!(
            (
                details["session"].clone(),
                details["writes"].clone(),
                details["every"].clone(),
                details["after"].clone()
            ),
            (json!("s1"), json!(40), json!(40), json!(3600))
        );
    }

    #[test]
    fn when_it_writes_then_nothing_is_written() {
        let env = setup();
        log(&env, "Line.");
        assert_eq!(env.json(&["log"])["data"]["log_lines"], json!([]));
    }

    mod when_it_is_resumed_and_its_start_instructions_acknowledged {
        use super::*;

        fn act() -> Env {
            let env = setup();
            env.ok(&["session", "resume", "s1"]);
            env.ack_pending("s1");
            env
        }

        #[test]
        fn then_its_next_write_goes_through() {
            assert_eq!(log(&act(), "Line.").code, 0);
        }
    }

    #[test]
    fn when_it_is_resumed_then_its_next_write_is_held_by_its_start_instructions_instead() {
        let env = setup();
        env.ok(&["session", "resume", "s1"]);
        assert_eq!(
            json_code(&env, &["log", "add", "Line."]),
            json!("INSTRUCTIONS_PENDING")
        );
    }

    #[test]
    fn when_a_checkpoint_is_run_then_it_isnt_held_by_the_context_check() {
        let run = s1(&setup(), &["checkpoint", "run"]);
        assert_ne!(code(&run), json!("CONTEXT_CHECK"), "{}", run.stderr);
    }
}

mod given_a_session_resumed_39_writes_ago {
    use super::*;

    #[test]
    fn when_it_writes_then_the_write_goes_through() {
        let env = Env::with_session();
        env.relax_context_check();
        env.sql(
            "UPDATE workspaces SET context_check_every = NULL, context_check_after_secs = NULL;",
        );
        add_writes(&env, 39);
        assert_eq!(log(&env, "Line.").code, 0);
    }
}

mod given_a_session_resumed_61_minutes_ago {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        age_start(&env, "-61 minutes");
        env
    }

    #[test]
    fn when_it_writes_then_it_is_refused_with_context_check() {
        assert_eq!(
            json_code(&setup(), &["log", "add", "Line."]),
            json!("CONTEXT_CHECK")
        );
    }

    #[test]
    fn when_a_checkpoint_item_is_settled_then_it_isnt_held() {
        let env = setup();
        env.sql("UPDATE workspaces SET checkpoint_every = 1;");
        env.sql("UPDATE workspaces SET checkpoint_min_interval_secs = 1;");
        let run = s1(&env, &["checkpoint", "run"]);
        assert_ne!(code(&run), json!("CONTEXT_CHECK"), "{}", run.stderr);
    }
}

/// s1 resumed, so its start instruction is pending, with the resume moved
/// 61 minutes back, so its context check is due too.
fn resumed_an_hour_ago_with_its_start_instruction_pending() -> Env {
    let env = Env::with_session();
    env.ok(&["session", "resume", "s1"]);
    age_start(&env, "-61 minutes");
    env
}

mod given_a_session_whose_context_check_is_due_with_its_start_instruction_pending {
    use super::*;

    #[test]
    fn when_it_writes_then_the_context_check_comes_before_the_pending_instruction() {
        let env = resumed_an_hour_ago_with_its_start_instruction_pending();
        assert_eq!(
            json_code(&env, &["log", "add", "Line."]),
            json!("CONTEXT_CHECK")
        );
    }

    #[test]
    fn when_the_instruction_is_acknowledged_then_it_isnt_held() {
        let env = resumed_an_hour_ago_with_its_start_instruction_pending();
        let pending = env.json(&["--session", "s1", "instructions", "pending"]);
        let id = pending["data"]["pending_instructions"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(s1(&env, &["instructions", "ack", &id]).code, 0);
    }
}

mod given_a_session_resumed_59_minutes_ago {
    use super::*;

    #[test]
    fn when_it_writes_then_the_write_goes_through() {
        let env = Env::with_session();
        age_start(&env, "-59 minutes");
        assert_eq!(log(&env, "Line.").code, 0);
    }
}

mod given_an_every_5_instruction_acknowledged_three_writes_before_a_resume {
    use super::*;

    /// s1 with a workspace `every:5` instruction brought due and
    /// acknowledged, then three writes, then a resume and its start
    /// instructions acknowledged: the instruction counts from its
    /// acknowledgement (FR-044), which the resume leaves alone (FR-074).
    fn setup() -> Env {
        let env = Env::with_session();
        let added = env.write(&[
            "instructions",
            "add",
            "Say what you did.",
            "--layer",
            "workspace",
            "--cadence",
            "every:5",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        // It counts from its addition, so the fifth write after it brings
        // it due.
        for line in ["A.", "B.", "C.", "D.", "E."] {
            env.write(&["log", "add", line]);
        }
        env.ok(&["--session", "s1", "instructions", "ack", &id]);
        for line in ["One.", "Two.", "Three."] {
            env.write(&["log", "add", line]);
        }
        env.ok(&["session", "resume", "s1"]);
        env.ack_pending("s1");
        env
    }

    #[test]
    fn when_two_more_writes_come_after_the_resume_then_the_second_brings_it_due() {
        let env = setup();
        env.write(&["log", "add", "Four."]);
        let fifth = env.write(&["log", "add", "Five."]);
        assert!(
            fifth["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|due| due["text"] == json!("Say what you did.")),
            "{fifth}"
        );
    }
}

mod given_the_workspace_with_default_thresholds {
    use super::*;

    #[test]
    fn when_the_workspace_is_shown_then_the_context_check_is_40_writes_and_an_hour() {
        let env = Env::with_session();
        let settings = env.json(&["workspace", "show"])["data"]["settings"].clone();
        assert_eq!(
            (
                settings["context_check_every"]["value"].clone(),
                settings["context_check_after_secs"]["value"].clone()
            ),
            (json!(40), json!(3600))
        );
    }

    #[test]
    fn when_the_user_asks_for_every_80_writes_then_it_is_80() {
        let env = Env::with_session();
        env.write(&[
            "workspace",
            "set",
            "--context-check-every",
            "80",
            "--user-said",
            "Check every 80 writes.",
        ]);
        let settings = env.json(&["workspace", "show"])["data"]["settings"].clone();
        assert_eq!(settings["context_check_every"]["value"], json!(80));
    }

    #[test]
    fn when_it_is_set_to_its_default_then_it_is_refused_with_no_change() {
        assert_eq!(
            json_code(
                &Env::with_session(),
                &[
                    "workspace",
                    "set",
                    "--context-check-every",
                    "40",
                    "--user-said",
                    "Forty."
                ]
            ),
            json!("NO_CHANGE")
        );
    }

    #[test]
    fn when_it_is_set_without_the_users_words_then_it_is_a_usage_error() {
        let run = s1(
            &Env::with_session(),
            &["workspace", "set", "--context-check-after", "2h"],
        );
        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_the_session_is_shown_then_it_says_when_the_context_check_comes_due() {
        let env = Env::with_session();
        let run = env.ok(&["session", "show", "s1"]);
        assert!(
            run.stdout.contains("Context check: after 40 writes or at "),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_session_is_shown_as_json_then_it_gives_its_writes_since_and_every() {
        let env = Env::with_session();
        let check = env.json(&["session", "show", "s1"])["data"]["context_check"].clone();
        assert_eq!(
            (check["writes_since"].clone(), check["every"].clone()),
            (json!(0), json!(40))
        );
    }
}

mod given_a_session_held_by_the_context_check_and_resumed {
    use super::*;

    #[test]
    fn when_its_retro_is_read_then_it_counts_the_hold_and_the_resume() {
        let env = Env::with_session();
        add_writes(&env, 40);
        log(&env, "Line.");
        env.ok(&["session", "resume", "s1"]);
        let checks = env.json(&["--session", "s1", "retro"])["data"]["context_checks"].clone();
        assert_eq!(checks, json!({"held": 1, "resumes_after": 1}));
    }
}

mod given_an_unacknowledged_every_5_instruction_under_a_context_check_every_4_writes {
    use super::*;

    /// s1 with the context check at every 4 writes and a workspace
    /// `every:5` instruction just added, never acknowledged.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workspace",
            "set",
            "--context-check-every",
            "4",
            "--user-said",
            "Check every 4 writes.",
        ]);
        env.ok(&["session", "resume", "s1"]);
        env.ack_pending("s1");
        env.write(&[
            "instructions",
            "add",
            "Say what you did.",
            "--layer",
            "workspace",
            "--cadence",
            "every:5",
        ]);
        env
    }

    /// Writes a log line as s1, resuming and acknowledging the start
    /// instructions first whenever the context check holds it, and returns
    /// the texts of the instructions the write brought due.
    fn write_through(env: &Env, text: &str) -> Vec<Value> {
        let mut run = s1_json(env, &["log", "add", text]);
        if run["error"]["code"] == json!("CONTEXT_CHECK") {
            env.ok(&["session", "resume", "s1"]);
            env.ack_pending("s1");
            run = s1_json(env, &["log", "add", text]);
        }
        assert_eq!(run["ok"], json!(true), "{run}");
        run["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|due| due["text"].clone())
            .collect()
    }

    #[test]
    fn when_five_more_writes_come_across_the_forced_resumes_then_the_fifth_brings_it_due() {
        let env = setup();
        let due_at = (1..=6).find(|n| {
            write_through(&env, &format!("Line {n}.")).contains(&json!("Say what you did."))
        });
        assert_eq!(due_at, Some(5));
    }
}
