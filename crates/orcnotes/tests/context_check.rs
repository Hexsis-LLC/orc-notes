//! The context check (retro-findings FR-120 to FR-125, AC-034 to AC-037): a
//! session that has made 25 session writes, or written for 60 minutes of
//! active time, since its latest start, resume, reopen, or check has its
//! session writes held with `CONTEXT_CHECK` until the agent answers
//! `orcnotes session check`, which lists a cue for each standing
//! instruction, counts no write, makes nothing pending, and goes through
//! every hold; the thresholds change only on the user's word. The refusal
//! prints that list itself and counts as the print, so `--have-all`
//! answers it next (agent-friction FR-009, AC-006).

mod support;

use orcnotes_core::clock;
use serde_json::{Value, json};
use support::{Env, Run, strs};

/// The instruction every test here adds: a global `every:1000` one, long
/// enough to be cut to a cue, that applies to every session.
const LONG: &str = "Report every delegated pull request with its full URL and head.";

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

fn json_code(env: &Env, args: &[&str]) -> Value {
    s1_json(env, args)["error"]["code"].clone()
}

/// Counts `writes` more writes in s1 since its latest check, as if it had
/// made them.
fn add_writes(env: &Env, writes: i64) {
    env.sql(&format!(
        "UPDATE sessions SET write_count = write_count + {writes} WHERE name = 's1';"
    ));
}

/// Gives s1 `secs` of active time, its last counted write `ago` seconds
/// back.
fn set_active(env: &Env, secs: i64, ago: i64) {
    let at = clock::seconds_ago(ago);
    env.sql(&format!(
        "UPDATE sessions SET context_active_secs = {secs}, context_last_write_at = '{at}'
          WHERE name = 's1';"
    ));
}

/// s1's context check as `session show` gives it.
fn context_check(env: &Env) -> Value {
    env.json(&["session", "show", "s1"])["data"]["context_check"].clone()
}

/// The global instruction [`LONG`] added and acknowledged in s1; returns its
/// ID.
fn add_long_instruction(env: &Env) -> String {
    let added = env.write(&[
        "instructions",
        "add",
        LONG,
        "--layer",
        "global",
        "--cadence",
        "every:1000",
    ]);
    added["data"]["instruction"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// s1 with [`LONG`] added and 25 writes since its start, so its context
/// check is due; returns the instruction's ID too.
fn due_with_long_instruction() -> (Env, String) {
    let env = Env::with_session();
    let id = add_long_instruction(&env);
    add_writes(&env, 25);
    (env, id)
}

/// Answers s1's context check as an agent must: prints the instructions with
/// a plain `session check`, then answers `--have-all`.
fn have_all(env: &Env) {
    env.have_all("s1");
}

/// The `--have-all` that answers a refusal with nothing printed between: what
/// it asks for comes from a write refused again.
fn straight_after(env: &Env) -> Vec<String> {
    let refused = s1_json(env, &["log", "add", "Line."]);
    env.have_all_args("s1", &refused["error"]["details"]["prove"])
}

fn pending_count(env: &Env) -> usize {
    env.json(&["--session", "s1", "instructions", "pending"])["data"]["pending_instructions"]
        .as_array()
        .unwrap()
        .len()
}

mod given_a_session_started_25_writes_ago {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        add_writes(&env, 25);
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
    fn when_it_writes_then_the_refusal_names_its_writes_and_session_check() {
        let run = log(&setup(), "Line.");
        assert!(
            run.stderr
                .contains("hasn't had a context check for 25 writes and 0s of writing")
                && run
                    .stderr
                    .contains("what `orcnotes session check --session s1` prints"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_it_writes_then_the_refusal_details_give_its_writes_time_and_thresholds() {
        let mut details = s1_json(&setup(), &["log", "add", "Line."])["error"]["details"].clone();
        let details_map = details.as_object_mut().unwrap();
        details_map.remove("repeated");
        details_map.remove("instructions");
        details_map.remove("prove");
        details_map.remove("prove_words");
        assert_eq!(
            details,
            json!({"session": "s1", "writes": 25, "active_secs": 0, "every": 25, "after": 3600})
        );
    }

    #[test]
    fn when_it_writes_then_nothing_is_written() {
        let env = setup();
        log(&env, "Line.");
        assert_eq!(env.json(&["log"])["data"]["log_lines"], json!([]));
    }

    #[test]
    fn when_it_is_checked_with_have_all_then_its_next_write_goes_through() {
        let env = setup();
        have_all(&env);
        assert_eq!(log(&env, "Line.").code, 0);
    }

    #[test]
    fn when_it_is_checked_with_no_answer_then_its_next_write_is_still_refused() {
        let env = setup();
        env.ok(&["--session", "s1", "session", "check"]);
        assert_eq!(
            json_code(&env, &["log", "add", "Line."]),
            json!("CONTEXT_CHECK")
        );
    }

    #[test]
    fn when_it_is_resumed_and_its_start_instructions_acknowledged_then_its_next_write_goes_through()
    {
        let env = setup();
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        assert_eq!(log(&env, "Line.").code, 0);
    }

    #[test]
    fn when_a_checkpoint_is_run_then_it_isnt_held_by_the_context_check() {
        let run = s1(&setup(), &["--json", "checkpoint", "run"]);
        assert_ne!(
            run.json()["error"]["code"],
            json!("CONTEXT_CHECK"),
            "{}",
            run.stdout
        );
    }
}

mod given_a_session_started_24_writes_ago {
    use super::*;

    #[test]
    fn when_it_writes_then_the_write_goes_through() {
        let env = Env::with_session();
        add_writes(&env, 24);
        assert_eq!(log(&env, "Line.").code, 0);
    }
}

mod given_59_minutes_of_writing_the_last_a_minute_ago {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        set_active(&env, 59 * 60, 60);
        env
    }

    #[test]
    fn when_it_writes_then_the_write_goes_through() {
        assert_eq!(log(&setup(), "Line.").code, 0);
    }

    #[test]
    fn when_it_writes_twice_then_the_second_is_refused_with_context_check() {
        let env = setup();
        log(&env, "Line.");
        assert_eq!(
            json_code(&env, &["log", "add", "Line."]),
            json!("CONTEXT_CHECK")
        );
    }
}

mod given_a_session_whose_last_write_was_3_hours_ago {
    use super::*;

    fn act() -> Env {
        let env = Env::with_session();
        set_active(&env, 0, 3 * 3600);
        log(&env, "Line.");
        env
    }

    #[test]
    fn when_it_writes_then_the_gap_adds_5_minutes_of_active_time() {
        assert_eq!(context_check(&act())["active_secs"], json!(300));
    }

    #[test]
    fn when_it_writes_then_the_context_check_isnt_due() {
        assert_eq!(log(&act(), "Line.").code, 0);
    }
}

mod given_a_session_started_3_hours_ago {
    use super::*;

    #[test]
    fn when_it_first_writes_then_the_gap_since_the_start_adds_5_minutes() {
        let env = Env::with_session();
        env.sql(&format!(
            "UPDATE session_events SET at = '{}' WHERE kind = 'started';",
            clock::seconds_ago(3 * 3600)
        ));
        log(&env, "Line.");
        assert_eq!(context_check(&env)["active_secs"], json!(300));
    }
}

mod given_a_due_session_with_a_long_global_instruction {
    use super::*;

    #[test]
    fn when_it_is_checked_then_the_instruction_is_listed_with_its_first_five_words() {
        let (env, id) = due_with_long_instruction();
        let run = env.ok(&["--session", "s1", "session", "check"]);
        assert!(
            run.stdout
                .contains(&format!("  {id}  Report every delegated pull request…\n")),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_is_checked_then_it_says_how_many_instructions_it_should_have() {
        let (env, _) = due_with_long_instruction();
        let listed = env.json(&["--session", "s1", "session", "check"])["data"]["instructions"]
            .as_array()
            .unwrap()
            .len();
        let run = env.ok(&["--session", "s1", "session", "check"]);
        assert!(
            run.stdout.contains(&format!(
                "You should have {listed} standing instructions in your context:"
            )),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_is_checked_then_it_says_when_to_answer_have_all_and_when_to_reload() {
        let (env, _) = due_with_long_instruction();
        let run = env.ok(&["--session", "s1", "session", "check"]);
        assert!(
            run.stdout.contains(
                "If every one is in your context in full, not only these first words, prove it with the last 5 words of "
            ) && run.stdout.contains(
                "If your context was compacted since you last read them, run `orcnotes session check --session s1 --reload`."
            ),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_is_checked_with_no_answer_then_it_isnt_cleared() {
        let (env, _) = due_with_long_instruction();
        let checked = env.json(&["--session", "s1", "session", "check"]);
        assert_eq!(checked["data"]["cleared"], json!(false));
    }

    #[test]
    fn when_it_is_checked_with_no_answer_then_no_text_is_given_in_full() {
        let (env, _) = due_with_long_instruction();
        let checked = env.json(&["--session", "s1", "session", "check"]);
        assert!(
            checked["data"]["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|listed| listed["text"].is_null()),
            "{checked}"
        );
    }

    #[test]
    fn when_it_is_checked_with_missing_then_that_instruction_is_printed_in_full() {
        let (env, id) = due_with_long_instruction();
        let run = env.ok(&["--session", "s1", "session", "check", "--missing", &id]);
        assert!(
            run.stdout.contains(&format!("  {id}  {LONG}")),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_is_checked_with_missing_then_its_next_write_goes_through() {
        let (env, id) = due_with_long_instruction();
        env.ok(&["--session", "s1", "session", "check", "--missing", &id]);
        assert_eq!(log(&env, "Line.").code, 0);
    }

    #[test]
    fn when_it_is_checked_with_reload_then_every_instruction_is_given_in_full() {
        let (env, _) = due_with_long_instruction();
        let checked = env.json(&["--session", "s1", "session", "check", "--reload"]);
        assert!(
            checked["data"]["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|listed| listed["text"].is_string()),
            "{checked}"
        );
    }

    #[test]
    fn when_it_is_checked_with_reload_then_its_next_write_goes_through() {
        let (env, _) = due_with_long_instruction();
        env.ok(&["--session", "s1", "session", "check", "--reload"]);
        assert_eq!(log(&env, "Line.").code, 0);
    }

    #[test]
    fn when_it_is_checked_with_have_all_then_no_instruction_becomes_pending() {
        let (env, _) = due_with_long_instruction();
        have_all(&env);
        assert_eq!(pending_count(&env), 0);
    }

    #[test]
    fn when_it_is_checked_with_reload_then_no_instruction_becomes_pending() {
        let (env, _) = due_with_long_instruction();
        env.ok(&["--session", "s1", "session", "check", "--reload"]);
        assert_eq!(pending_count(&env), 0);
    }

    #[test]
    fn when_it_is_checked_with_have_all_then_it_counts_no_write() {
        let (env, _) = due_with_long_instruction();
        let before = env.json(&["session", "show", "s1"])["data"]["session"]["write_count"].clone();
        have_all(&env);
        let after = env.json(&["session", "show", "s1"])["data"]["session"]["write_count"].clone();
        assert_eq!(after, before);
    }

    #[test]
    fn when_it_is_checked_with_have_all_then_it_records_a_context_checked_event() {
        let (env, _) = due_with_long_instruction();
        have_all(&env);
        let events = env.json(&["session", "show", "s1"])["data"]["events"].clone();
        assert_eq!(events[0]["kind"], json!("context_checked"), "{events}");
    }

    #[test]
    fn when_it_is_checked_with_have_all_then_its_active_time_restarts() {
        let (env, _) = due_with_long_instruction();
        set_active(&env, 1200, 60);
        have_all(&env);
        assert_eq!(context_check(&env)["active_secs"], json!(0));
    }
}

mod given_a_due_session_with_a_long_global_instruction_refused_a_write {
    use super::*;

    fn setup() -> (Env, String, Run) {
        let (env, id) = due_with_long_instruction();
        let refused = log(&env, "Line.");
        (env, id, refused)
    }

    #[test]
    fn then_the_refusal_lists_the_instruction_with_its_first_five_words() {
        let (_, id, refused) = setup();
        assert!(
            refused
                .stderr
                .contains(&format!("  {id}  Report every delegated pull request…\n")),
            "{}",
            refused.stderr
        );
    }

    #[test]
    fn then_the_refusal_says_how_many_instructions_it_should_have() {
        let (env, _, refused) = setup();
        let listed = env.json(&["--session", "s1", "session", "check"])["data"]["instructions"]
            .as_array()
            .unwrap()
            .len();
        assert!(
            refused.stderr.contains(&format!(
                "You should have {listed} standing instructions in your context:"
            )),
            "{}",
            refused.stderr
        );
    }

    #[test]
    fn then_the_refusal_names_have_all_missing_and_reload() {
        let (_, _, refused) = setup();
        let stderr = &refused.stderr;
        assert!(
            stderr.contains("`orcnotes session check --session s1 --have-all --last-words ")
                && stderr.contains("`orcnotes session check --session s1 --missing <ids>`")
                && stderr.contains("`orcnotes session check --session s1 --reload`"),
            "{stderr}"
        );
    }

    #[test]
    fn then_its_details_give_the_instruction_with_its_layer_cadence_and_cue() {
        let (env, id, _) = setup();
        let refused = s1_json(&env, &["log", "add", "Line."]);
        let listed = refused["error"]["details"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|listed| listed["id"] == json!(id))
            .cloned();
        assert_eq!(
            listed,
            Some(json!({
                "id": id,
                "layer": "global",
                "cadence": "every:1000",
                "cue": "Report every delegated pull request…"
            })),
            "{refused}"
        );
    }

    #[test]
    fn when_it_writes_again_then_the_second_refusal_lists_the_instruction_too() {
        let (env, id, _) = setup();
        let again = log(&env, "Line.");
        assert!(
            again
                .stderr
                .contains(&format!("  {id}  Report every delegated pull request…")),
            "{}",
            again.stderr
        );
    }

    #[test]
    fn when_it_answers_have_all_straight_after_then_the_answer_succeeds() {
        let (env, _, _) = setup();
        let answered = env.run(&strs(&straight_after(&env)));
        assert_eq!(answered.code, 0, "{}", answered.stderr);
    }

    #[test]
    fn when_it_answers_have_all_straight_after_then_its_next_write_goes_through() {
        let (env, _, _) = setup();
        env.ok(&strs(&straight_after(&env)));
        assert_eq!(log(&env, "Line.").code, 0);
    }

    #[test]
    fn when_it_answers_reload_then_its_next_write_goes_through() {
        let (env, _, _) = setup();
        env.ok(&["--session", "s1", "session", "check", "--reload"]);
        assert_eq!(log(&env, "Line.").code, 0);
    }

    #[test]
    fn when_a_write_is_counted_after_the_refusal_then_have_all_is_refused_with_context_check() {
        let (env, _, _) = setup();
        let later = clock::seconds_ago(-5);
        env.sql(&format!(
            "UPDATE sessions SET context_last_write_at = '{later}' WHERE name = 's1';"
        ));
        assert_eq!(
            json_code(&env, &["session", "check", "--have-all"]),
            json!("CONTEXT_CHECK")
        );
    }
}

mod given_a_due_session_checked_with_a_missing_id_no_instruction_has {
    use super::*;

    fn act() -> (Env, Value) {
        let (env, _) = due_with_long_instruction();
        let refused = env.json(&["--session", "s1", "session", "check", "--missing", "i99"]);
        (env, refused)
    }

    #[test]
    fn then_it_is_refused_with_instruction_not_found() {
        assert_eq!(act().1["error"]["code"], json!("INSTRUCTION_NOT_FOUND"));
    }

    #[test]
    fn then_the_refusal_lists_the_ids_that_apply() {
        let (env, refused) = act();
        let applicable: Vec<Value> =
            env.json(&["--session", "s1", "session", "check"])["data"]["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|listed| listed["id"].clone())
                .collect();
        assert_eq!(refused["error"]["details"]["applicable"], json!(applicable));
    }

    #[test]
    fn then_the_check_stays_due() {
        let (env, _) = act();
        assert_eq!(
            json_code(&env, &["log", "add", "Line."]),
            json!("CONTEXT_CHECK")
        );
    }
}

mod given_a_due_claude_code_session_checked_with_a_codex_instruction_missing {
    use super::*;

    fn act() -> Value {
        let env = Env::with_session();
        let added = env.json(&[
            "--session",
            "s1",
            "instructions",
            "add",
            "Codex only.",
            "--layer",
            "harness",
            "--harness",
            "codex",
            "--cadence",
            "start",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        add_writes(&env, 25);
        env.json(&["--session", "s1", "session", "check", "--missing", &id])
    }

    #[test]
    fn then_it_is_refused_with_invalid_input() {
        assert_eq!(act()["error"]["code"], json!("INVALID_INPUT"));
    }

    #[test]
    fn then_the_refusal_says_it_doesnt_apply_and_lists_the_ids_that_do() {
        let message = act()["error"]["message"].as_str().unwrap().to_owned();
        assert!(
            message.contains("doesn't apply to this session; the instructions that apply are"),
            "{message}"
        );
    }
}

mod given_a_due_session_held_by_another_hold_too {
    use super::*;

    /// Runs `session check`, then `session check --have-all`, in s1, and
    /// returns the second.
    fn check(env: &Env) -> Run {
        let printed = s1_json(env, &["session", "check"]);
        env.run(&strs(&env.have_all_args("s1", &printed["data"]["prove"])))
    }

    #[test]
    fn when_its_start_instructions_are_pending_then_it_is_checked() {
        let env = Env::with_session();
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
        add_writes(&env, 25);
        assert_eq!(check(&env).code, 0);
    }

    #[test]
    fn when_a_checkpoint_is_open_then_it_is_checked() {
        let env = Env::with_session();
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        add_writes(&env, 25);
        assert_eq!(check(&env).code, 0);
    }

    #[test]
    fn when_a_friction_key_is_pending_then_it_is_checked() {
        let env = Env::with_session();
        for _ in 0..3 {
            env.run(&[
                "--session",
                "s1",
                "friction",
                "add",
                "shell",
                "--key",
                "shell:quote",
            ]);
        }
        add_writes(&env, 25);
        assert_eq!(check(&env).code, 0);
    }

    #[test]
    fn when_an_entry_is_overdue_then_it_is_checked() {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1d",
        ]);
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        let ago = clock::seconds_ago(2 * 86_400);
        env.sql(&format!(
            "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}' WHERE number = 1"
        ));
        add_writes(&env, 25);
        assert_eq!(check(&env).code, 0);
    }
}

mod given_its_start_instructions_pending_and_its_context_check_due {
    use super::*;

    #[test]
    fn when_it_writes_then_the_context_check_comes_before_the_pending_instruction() {
        let env = Env::with_session();
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
        add_writes(&env, 25);
        assert_eq!(
            json_code(&env, &["log", "add", "Line."]),
            json!("CONTEXT_CHECK")
        );
    }
}

/// The test support settles s1's first checkpoint, c1, so `checkpoint run`
/// opens c2.
mod given_a_session_with_an_open_checkpoint_and_one_unfinished_entry {
    use super::*;

    #[test]
    fn when_it_is_checked_as_json_then_it_gives_the_session_state_instructions_and_cleared() {
        let env = Env::with_session();
        let id = add_long_instruction(&env);
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        let checked =
            env.json(&["--session", "s1", "session", "check", "--missing", &id])["data"].clone();
        let ours = checked["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|listed| listed["id"] == json!(id))
            .cloned()
            .unwrap();
        assert_eq!(
            (
                checked["session"].clone(),
                checked["state"].clone(),
                ours,
                checked["cleared"].clone(),
                checked.as_object().unwrap().len()
            ),
            (
                json!("s1"),
                json!({"unfinished": 1, "needs_human": 0, "checkpoint": "c2"}),
                json!({
                    "id": id,
                    "layer": "global",
                    "cadence": "every:1000",
                    "cue": "Report every delegated pull request…",
                    "text": LONG
                }),
                json!(true),
                6
            )
        );
    }
}

mod given_an_every_5_instruction_acknowledged_three_writes_before_a_resume {
    use super::*;

    /// s1 with a workspace `every:5` instruction brought due and
    /// acknowledged, then three writes, then a resume and its start
    /// instructions acknowledged: the instruction counts from its
    /// acknowledgement (FR-044), which the resume leaves alone (FR-125).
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
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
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
    fn when_the_workspace_is_shown_then_the_context_check_is_25_writes_and_an_hour() {
        let env = Env::with_session();
        let settings = env.json(&["workspace", "show"])["data"]["settings"].clone();
        assert_eq!(
            (
                settings["context_check_every"]["value"].clone(),
                settings["context_check_after_secs"]["value"].clone()
            ),
            (json!(25), json!(3600))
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
                    "25",
                    "--user-said",
                    "Twenty-five."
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
            run.stdout
                .contains("Context check: after 25 writes or 1h of writing."),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_session_is_shown_as_json_then_it_gives_its_writes_and_active_time() {
        let check = context_check(&Env::with_session());
        assert_eq!(
            check,
            json!({"writes_since": 0, "every": 25, "active_secs": 0, "after_secs": 3600})
        );
    }
}

mod given_a_session_held_by_the_context_check_and_checked {
    use super::*;

    #[test]
    fn when_its_retro_is_read_then_it_counts_the_hold_and_the_check() {
        let env = Env::with_session();
        add_writes(&env, 25);
        log(&env, "Line.");
        have_all(&env);
        let checks = env.json(&["--session", "s1", "retro"])["data"]["context_checks"].clone();
        assert_eq!(checks, json!({"held": 1, "cleared_after": 1}));
    }
}

/// Writes run again while a hold stands are the same hold (#90).
mod given_a_session_held_twice_with_several_writes_refused_each_time {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        for refused in [3, 2] {
            add_writes(&env, 25);
            for _ in 0..refused {
                log(&env, "Line.");
            }
            have_all(&env);
        }
        env
    }

    #[test]
    fn when_its_retro_is_read_then_it_counts_two_holds() {
        let checks = setup().json(&["--session", "s1", "retro"])["data"]["context_checks"].clone();
        assert_eq!(checks, json!({"held": 2, "cleared_after": 2}));
    }

    #[test]
    fn when_its_retro_is_read_as_text_then_it_says_held_2_times() {
        let run = setup().ok(&["--session", "s1", "retro"]);
        assert!(
            run.stdout
                .contains("Context checks:\n  held 2 times, 2 checks or resumes after"),
            "{}",
            run.stdout
        );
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
        have_all(&env);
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

    /// Writes a log line as s1, answering the context check first whenever
    /// it holds the write, and returns the texts of the instructions the
    /// write brought due.
    fn write_through(env: &Env, text: &str) -> Vec<Value> {
        let mut run = s1_json(env, &["log", "add", text]);
        if run["error"]["code"] == json!("CONTEXT_CHECK") {
            have_all(env);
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
    fn when_five_more_writes_come_across_the_forced_checks_then_the_fifth_brings_it_due() {
        let env = setup();
        let due_at = (1..=6).find(|n| {
            write_through(&env, &format!("Line {n}.")).contains(&json!("Say what you did."))
        });
        assert_eq!(due_at, Some(5));
    }
}

mod given_a_due_session_whose_instructions_werent_printed {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        add_writes(&env, 25);
        env
    }

    #[test]
    fn when_it_answers_have_all_then_it_is_refused_with_context_check() {
        assert_eq!(
            json_code(&setup(), &["session", "check", "--have-all"]),
            json!("CONTEXT_CHECK")
        );
    }

    #[test]
    fn when_it_answers_have_all_then_the_refusal_names_the_plain_check_and_reload() {
        let run = s1(&setup(), &["session", "check", "--have-all"]);
        assert_eq!(
            run.stderr.lines().next().unwrap_or_default(),
            "error: Refused: print the instructions first with `orcnotes session check --session s1`, then answer, or answer with `orcnotes session check --session s1 --reload`."
        );
    }

    #[test]
    fn when_it_prints_them_and_then_answers_have_all_then_its_next_write_goes_through() {
        let env = setup();
        have_all(&env);
        assert_eq!(log(&env, "Line.").code, 0);
    }

    #[test]
    fn when_it_answers_reload_then_its_next_write_goes_through() {
        let env = setup();
        env.ok(&["--session", "s1", "session", "check", "--reload"]);
        assert_eq!(log(&env, "Line.").code, 0);
    }
}

mod given_instructions_printed_before_a_write {
    use super::*;

    #[test]
    fn when_it_answers_have_all_then_it_is_refused_with_context_check() {
        let env = Env::with_session();
        env.ok(&["--session", "s1", "session", "check"]);
        log(&env, "Line.");
        assert_eq!(
            json_code(&env, &["session", "check", "--have-all"]),
            json!("CONTEXT_CHECK")
        );
    }
}

mod given_a_due_session_with_two_start_instructions_pending {
    use super::*;

    /// s1 resumed with the baseline's start instruction and a second one
    /// pending, and 25 writes since, so its context check is due; returns
    /// the second's ID.
    fn setup() -> (Env, String) {
        let env = Env::with_session();
        let added = env.write(&[
            "instructions",
            "add",
            "Say where you are.",
            "--layer",
            "workspace",
            "--cadence",
            "start",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
        add_writes(&env, 25);
        (env, id)
    }

    #[test]
    fn when_a_write_names_only_one_with_for_then_it_is_refused_with_context_check() {
        let (env, id) = setup();
        assert_eq!(
            json_code(&env, &["--for", &id, "log", "add", "Here."]),
            json!("CONTEXT_CHECK")
        );
    }

    #[test]
    fn when_a_write_names_an_instruction_that_isnt_pending_then_it_is_refused_with_context_check() {
        let (env, _) = setup();
        let close =
            env.json(&["instructions", "list", "--layer", "workspace"])["data"]["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|listed| listed["cadence"] == json!("close"))
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_owned();
        assert_eq!(
            json_code(&env, &["--for", &close, "log", "add", "Here."]),
            json!("CONTEXT_CHECK")
        );
    }
}

mod given_a_due_session_checked_with_a_removed_instruction_missing {
    use super::*;

    fn act() -> Value {
        let env = Env::with_session();
        let id = add_long_instruction(&env);
        env.write(&["instructions", "remove", &id, "--reason", "Done with it."]);
        add_writes(&env, 25);
        env.json(&["--session", "s1", "session", "check", "--missing", &id])
    }

    #[test]
    fn then_it_is_refused_with_instruction_not_found() {
        assert_eq!(act()["error"]["code"], json!("INSTRUCTION_NOT_FOUND"));
    }

    #[test]
    fn then_the_refusal_says_it_was_removed() {
        let message = act()["error"]["message"].as_str().unwrap().to_owned();
        assert!(message.contains("was removed"), "{message}");
    }
}

mod given_a_context_check_after_30_seconds {
    use super::*;

    #[test]
    fn when_the_session_is_shown_then_it_prints_the_time_in_seconds() {
        let env = Env::with_session();
        env.write(&[
            "workspace",
            "set",
            "--context-check-after",
            "30s",
            "--user-said",
            "Thirty seconds.",
        ]);
        // The setting is a session write, which adds the time since the
        // start to the active time; clear it so the full 30s is left
        // however slowly the commands ran (issue #117).
        set_active(&env, 0, 0);
        let run = env.ok(&["session", "show", "s1"]);
        assert!(run.stdout.contains("or 30s of writing."), "{}", run.stdout);
    }
}

mod given_a_resume_recorded_after_a_start_but_stamped_3_hours_before_it {
    use super::*;

    #[test]
    fn when_it_first_writes_then_the_gap_is_measured_from_the_resume() {
        let env = Env::with_session();
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        env.sql(&format!(
            "UPDATE session_events SET at = '{}' WHERE kind = 'resumed';
             UPDATE session_events SET at = '{}' WHERE kind = 'started';
             UPDATE sessions SET context_active_secs = 0, context_last_write_at = NULL;",
            clock::seconds_ago(3 * 3600),
            clock::seconds_ago(0)
        ));
        log(&env, "Line.");
        assert_eq!(context_check(&env)["active_secs"], json!(300));
    }
}

mod given_an_unacknowledged_every_5_instruction_and_a_resume_after_two_writes {
    use super::*;

    #[test]
    fn when_three_more_writes_come_then_the_fifth_brings_it_due() {
        let env = Env::with_session();
        env.write(&[
            "instructions",
            "add",
            "Say what you did.",
            "--layer",
            "workspace",
            "--cadence",
            "every:5",
        ]);
        env.write(&["log", "add", "One."]);
        env.write(&["log", "add", "Two."]);
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        env.write(&["log", "add", "Three."]);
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

mod given_a_session_never_held_that_answers_have_all_without_a_print {
    use super::*;

    #[test]
    fn when_its_retro_is_read_then_the_refusal_isnt_counted_as_a_hold() {
        let env = Env::with_session();
        s1(&env, &["session", "check", "--have-all"]);
        have_all(&env);
        let checks = env.json(&["--session", "s1", "retro"])["data"]["context_checks"].clone();
        assert_eq!(checks, json!({"held": 0, "cleared_after": 0}));
    }
}
