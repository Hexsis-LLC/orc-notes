//! The whole strict loop, run once with the built binary against isolated
//! folders: an agent installs and acknowledges the skill, starts a session,
//! acknowledges its instructions, adds, finishes, and drops entries with
//! reasons, writes a human note, meets and clears every refusal the loop can
//! hit, dismisses fog, keeps a stale session, and closes its session (spec
//! FR-044, AC-047).

mod support;

use ornotes_core::clock;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;
use support::{Env, Run};

mod given_a_fresh_install {
    use super::*;

    mod when_an_agent_runs_the_strict_loop {
        use super::*;

        fn act() -> &'static Transcript {
            static TRANSCRIPT: OnceLock<Transcript> = OnceLock::new();
            TRANSCRIPT.get_or_init(run_the_loop)
        }

        #[test]
        fn then_the_skill_installs() {
            assert_eq!(act().code("skills install"), 0);
        }

        #[test]
        fn then_a_write_before_the_skill_is_acknowledged_is_refused_as_skill_ack_required() {
            assert_eq!(
                act().refusal("init before skills ack"),
                (1, "SKILL_ACK_REQUIRED".to_owned())
            );
        }

        #[test]
        fn then_the_skill_is_acknowledged() {
            assert_eq!(act().code("skills ack"), 0);
        }

        #[test]
        fn then_the_workspace_initialises_after_the_acknowledgement() {
            assert_eq!(act().code("init"), 0);
        }

        #[test]
        fn then_starting_the_session_brings_its_start_instruction_due() {
            assert!(instruction_ids(act().json("session start s1")).contains(&START.to_owned()));
        }

        #[test]
        fn then_a_write_while_the_start_instruction_is_pending_is_refused_as_instructions_pending()
        {
            assert_eq!(
                act().refusal("entry add while start pending"),
                (1, "INSTRUCTIONS_PENDING".to_owned())
            );
        }

        #[test]
        fn then_the_start_instruction_is_acknowledged() {
            assert_eq!(act().code("instructions ack start"), 0);
        }

        #[test]
        fn then_an_entry_is_added_with_its_status_after_the_acknowledgement() {
            assert_eq!(
                act().json("entry add e1")["data"]["entry"]["status"],
                "todo"
            );
        }

        #[test]
        fn then_a_drop_without_a_reason_is_refused_as_reason_required() {
            assert_eq!(
                act().refusal("drop e2 without a reason"),
                (1, "REASON_REQUIRED".to_owned())
            );
        }

        #[test]
        fn then_the_drop_reason_is_in_the_history() {
            let reasons: Vec<Value> = act().json("history e2")["data"]["versions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|version| version["reason"].clone())
                .collect();
            assert!(reasons.contains(&Value::from("not needed")), "{reasons:?}");
        }

        #[test]
        fn then_moving_into_needs_human_without_a_human_note_is_refused_as_human_note_required() {
            assert_eq!(
                act().refusal("needs-human without a note"),
                (1, "HUMAN_NOTE_REQUIRED".to_owned())
            );
        }

        #[test]
        fn then_moving_into_needs_human_with_a_human_note_succeeds() {
            assert_eq!(
                act().json("needs-human with a note")["data"]["entry"]["status"],
                "needs-human"
            );
        }

        #[test]
        fn then_the_human_note_reads_back() {
            assert_eq!(
                act().json("human-note e3")["data"]["human_note"],
                HUMAN_NOTE
            );
        }

        #[test]
        fn then_the_every_n_instruction_comes_due_on_its_write() {
            let transcript = act();
            let id = transcript.json("instructions add every-n")["data"]["instruction"]["id"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(instruction_ids(transcript.json("fog add")).contains(&id));
        }

        #[test]
        fn then_a_write_while_the_every_n_instruction_is_pending_is_refused_as_instructions_pending()
         {
            assert_eq!(
                act().refusal("dismiss while every-n pending"),
                (1, "INSTRUCTIONS_PENDING".to_owned())
            );
        }

        #[test]
        fn then_the_fog_is_dismissed_with_its_reason() {
            let fog = &act().json("fog list")["data"]["fog"][0];
            assert_eq!(
                (fog["resolution"].clone(), fog["reason"].clone()),
                ("dismissed".into(), "answered in the README".into())
            );
        }

        #[test]
        fn then_a_write_while_an_entry_is_overdue_is_refused_as_entries_overdue() {
            assert_eq!(
                act().refusal("entry add while e1 overdue"),
                (1, "ENTRIES_OVERDUE".to_owned())
            );
        }

        #[test]
        fn then_the_overdue_refusal_lists_e1() {
            assert_eq!(
                act().json("entry add while e1 overdue")["error"]["details"]["entries"][0]["id"],
                "e1"
            );
        }

        #[test]
        fn then_touching_the_overdue_entry_succeeds() {
            assert_eq!(act().code("touch e1"), 0);
        }

        #[test]
        fn then_the_entry_finishes_after_the_touch() {
            assert_eq!(act().json("finish e1")["data"]["entry"]["status"], "done");
        }

        #[test]
        fn then_starting_a_session_while_another_is_stale_is_refused_as_stale_sessions() {
            assert_eq!(
                act().refusal("start new while old is stale"),
                (1, "STALE_SESSIONS".to_owned())
            );
        }

        #[test]
        fn then_the_stale_refusal_lists_old() {
            assert_eq!(
                act().json("start new while old is stale")["error"]["details"]["sessions"][0]["name"],
                "old"
            );
        }

        #[test]
        fn then_the_session_starts_after_old_is_kept() {
            assert_eq!(act().code("start new after keep"), 0);
        }

        #[test]
        fn then_closing_before_the_close_instruction_is_acknowledged_is_refused_as_instructions_pending()
         {
            assert_eq!(
                act().refusal("close before ack"),
                (1, "INSTRUCTIONS_PENDING".to_owned())
            );
        }

        #[test]
        fn then_the_session_closes_after_its_close_instruction_is_acknowledged() {
            assert_eq!(act().code("close"), 0);
        }

        #[test]
        fn then_the_closed_session_has_a_closing_time() {
            let listed = act().json("session list --all");
            let s1 = listed["data"]["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|session| session["name"] == "s1")
                .unwrap();
            assert!(s1["closed_at"].is_string(), "{s1}");
        }
    }
}

/// The human note e3 gets when it moves into needs-human.
const HUMAN_NOTE: &str = "\
## What this is

Entry e3 is the release of version 1.2.

## What I need from you

Pick the channel for the release.

## Why it needs you

The channel decides who gets the release first. Only you decide that.

## Options

1. The stable channel. Every person gets the release.
2. The beta channel. Only people who opted in get the release.

## My recommendation

Option 1. The release passed every test.

## How to answer

Tell me in the chat: \"stable\" or \"beta\".
";

/// The baseline's start instruction.
const START: &str = "i1";

/// The baseline's every:10 instruction, which the loop removes so the
/// every-N instruction it adds comes due on a known write.
const EVERY_10: &str = "i2";

/// The baseline's close instruction.
const CLOSE: &str = "i3";

const FOUR_DAYS: i64 = 4 * 86_400;

const TWO_DAYS: i64 = 2 * 86_400;

/// The named runs of one strict loop, kept after its folders are removed.
struct Transcript {
    runs: HashMap<&'static str, Run>,
}

impl Transcript {
    fn run(&self, step: &str) -> &Run {
        self.runs
            .get(step)
            .unwrap_or_else(|| panic!("the loop has no step {step:?}"))
    }

    fn code(&self, step: &str) -> i32 {
        self.run(step).code
    }

    fn json(&self, step: &str) -> Value {
        self.run(step).json()
    }

    /// The exit code and the envelope's error code.
    fn refusal(&self, step: &str) -> (i32, String) {
        let run = self.run(step);
        (
            run.code,
            run.json()["error"]["code"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
        )
    }
}

/// Runs the loop once in a fresh environment and records each step. Every
/// command runs with `--json`. A step the loop needs to go on must succeed;
/// the steps the tests check are recorded whatever their outcome.
fn run_the_loop() -> Transcript {
    let env = Env::without_skill();
    let mut runs = HashMap::new();
    let mut step = |name: &'static str, args: &[&str]| -> Value {
        let run = attempt(&env, args);
        let envelope = run.json();
        runs.insert(name, run);
        envelope
    };

    step("skills install", &["skills", "install"]);
    step("init before skills ack", &["init"]);
    step("skills ack", &["skills", "ack"]);
    step("init", &["init"]);
    must(&env, &["session", "start", "old", "--harness", "codex"]);
    step(
        "session start s1",
        &["session", "start", "s1", "--harness", "claude-code"],
    );
    step(
        "entry add while start pending",
        &s1(&[
            "entry",
            "add",
            "Ship the CLI",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]),
    );
    step(
        "instructions ack start",
        &s1(&["instructions", "ack", START, "--note", "recorded"]),
    );

    // Entries, a drop with a reason, and a human note.
    step(
        "entry add e1",
        &s1(&[
            "entry",
            "add",
            "Ship the CLI",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]),
    );
    must(
        &env,
        &s1(&[
            "entry",
            "add",
            "Try another host",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]),
    );
    must(&env, &s1(&["entry", "status", "e1", "doing"]));
    step(
        "drop e2 without a reason",
        &s1(&["entry", "status", "e2", "dropped"]),
    );
    must(
        &env,
        &s1(&["entry", "status", "e2", "dropped", "--reason", "not needed"]),
    );
    step("history e2", &["entry", "history", "e2"]);
    must(
        &env,
        &s1(&[
            "entry",
            "add",
            "Pick the release channel",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]),
    );
    step(
        "needs-human without a note",
        &s1(&["entry", "status", "e3", "needs-human"]),
    );
    step(
        "needs-human with a note",
        &s1(&[
            "entry",
            "status",
            "e3",
            "needs-human",
            "--human-note",
            HUMAN_NOTE,
        ]),
    );
    step("human-note e3", &["entry", "human-note", "e3"]);

    // An every-N instruction that comes due on the next write.
    must(
        &env,
        &s1(&[
            "instructions",
            "remove",
            EVERY_10,
            "--reason",
            "the loop adds its own",
        ]),
    );
    let every = write_count(&env, "s1") + 2;
    let cadence = format!("every:{every}");
    let added = step(
        "instructions add every-n",
        &s1(&[
            "instructions",
            "add",
            "List the open fog.",
            "--layer",
            "workspace",
            "--cadence",
            &cadence,
        ]),
    );
    let every_id = added["data"]["instruction"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    step(
        "fog add",
        &s1(&["fog", "add", "Which host serves the docs?"]),
    );
    step(
        "dismiss while every-n pending",
        &s1(&["fog", "dismiss", "f1", "--reason", "answered in the README"]),
    );
    must(
        &env,
        &s1(&["instructions", "ack", &every_id, "--note", "listed"]),
    );
    must(
        &env,
        &s1(&["fog", "dismiss", "f1", "--reason", "answered in the README"]),
    );
    step("fog list", &["fog", "list"]);

    // An overdue entry, touched and then finished.
    must(
        &env,
        &s1(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1d",
        ]),
    );
    let two_days_ago = clock::seconds_ago(TWO_DAYS);
    env.sql(&format!(
        "UPDATE entries SET updated_at = '{two_days_ago}', checked_at = '{two_days_ago}' WHERE number = 1"
    ));
    step(
        "entry add while e1 overdue",
        &s1(&[
            "entry",
            "add",
            "Write the notes",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]),
    );
    step(
        "touch e1",
        &s1(&["entry", "touch", "e1", "--note", "still going"]),
    );
    step(
        "finish e1",
        &s1(&["entry", "status", "e1", "done", "--reason", "shipped"]),
    );

    // A stale session, kept with a reason.
    must(&env, &s1(&["workspace", "set", "--idle-after", "3d"]));
    env.sql(&format!(
        "UPDATE sessions SET last_activity_at = '{}' WHERE name = 'old'",
        clock::seconds_ago(FOUR_DAYS)
    ));
    step(
        "start new while old is stale",
        &["session", "start", "new", "--harness", "t3-code"],
    );
    must(
        &env,
        &["session", "keep", "old", "--reason", "parked for review"],
    );
    step(
        "start new after keep",
        &["session", "start", "new", "--harness", "t3-code"],
    );

    // Settle e3, then close s1 after acknowledging its close instruction.
    must(
        &env,
        &s1(&[
            "entry",
            "status",
            "e3",
            "dropped",
            "--reason",
            "the owner chose the stable channel",
        ]),
    );
    step("close before ack", &["session", "close", "s1"]);
    must(
        &env,
        &s1(&["instructions", "ack", CLOSE, "--note", "nothing left open"]),
    );
    step("close", &["session", "close", "s1"]);
    step("session list --all", &["session", "list", "--all"]);

    Transcript { runs }
}

/// The arguments with `--session s1` in front.
fn s1<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut all = vec!["--session", "s1"];
    all.extend_from_slice(args);
    all
}

/// Runs a command with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// Runs a step the loop needs to go on, requiring success.
fn must(env: &Env, args: &[&str]) {
    let run = attempt(env, args);
    assert_eq!(run.code, 0, "ornotes {args:?} failed: {}", run.stdout);
}

/// A session's write count.
fn write_count(env: &Env, session: &str) -> i64 {
    attempt(env, &["session", "list"]).json()["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == session)
        .unwrap()["write_count"]
        .as_i64()
        .unwrap()
}

/// The IDs of an envelope's due instructions.
fn instruction_ids(envelope: Value) -> Vec<String> {
    envelope["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|instruction| instruction["id"].as_str().unwrap().to_owned())
        .collect()
}
