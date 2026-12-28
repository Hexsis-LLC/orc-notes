//! Advice that gets the agent out when a pending instruction and an open
//! checkpoint or pending friction hold each other: the settle commands
//! aren't writes, so they can't carry an instruction out, and the write that
//! would is held until the settling is done, so the way out is to
//! acknowledge first, then settle, then do what the instruction asked (spec
//! FR-042, FR-043; review finding `instruction-hold-advice-loop`).
//!
//! Every test here turns off the helpers that fill in next steps and settle
//! a session's first checkpoint, so the advice is followed as written.

mod support;

use serde_json::Value;
use support::{Env, Run};

const KEY: &str = "shell:quote";

/// Settles the key [`KEY`] pending in s1 as surfaced.
const SETTLE_FRICTION: &str =
    "orcnotes friction settle shell:quote --outcome surfaced --note <text> --session s1";

mod given_an_open_checkpoint_and_an_instruction_a_subject_write_made_pending {
    use super::*;

    fn setup() -> Env {
        open_c2_with_pending_instruction()
    }

    mod when_s1_settles_a_checkpoint_item {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(&env, &["checkpoint", "settle", "c2.3", "--outcome", "none"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(code(&act().1), "INSTRUCTIONS_PENDING");
        }

        #[test]
        fn then_its_message_doesnt_call_settling_a_write() {
            let message = message(&act().1);
            assert!(!message.contains("write again"), "{message}");
        }

        #[test]
        fn then_its_first_advice_acknowledges_the_instruction_with_its_session() {
            let advice = advised(&act().1);
            assert_eq!(
                advice.first().map(String::as_str),
                Some("orcnotes instructions ack i3 --session s1")
            );
        }

        #[test]
        fn then_following_its_advice_settles_the_checkpoint_and_then_the_asked_line_is_written() {
            let (env, run) = act();
            follow(&env, &advised(&run));
            settle_the_rest(&env);
            let settled = checkpoint_settled(&env, "c2");
            let acknowledged = acknowledged(&env, "i3");

            let line = attempt(&env, &["log", "add", "Here is where I am."]);

            assert_eq!(
                (settled, acknowledged, line.code),
                (true, true, 0),
                "{}",
                line.stdout
            );
        }
    }

    mod when_s1_writes_the_asked_line_naming_the_instruction_with_for {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(&env, &["--for", "i3", "log", "add", "Here is where I am."]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_checkpoint_pending() {
            assert_eq!(code(&act().1), "CHECKPOINT_PENDING");
        }

        #[test]
        fn then_its_advice_acknowledges_the_instruction_with_its_session() {
            let advice = advised(&act().1);
            assert!(
                advice.contains(&"orcnotes instructions ack i3 --session s1".to_owned()),
                "{advice:?}"
            );
        }

        #[test]
        fn then_acknowledging_settling_and_writing_without_for_succeeds() {
            let (env, run) = act();
            follow(&env, &acks(&run));
            follow(&env, &first_ways(&run));

            let line = attempt(&env, &["log", "add", "Here is where I am."]);

            assert_eq!(
                (checkpoint_settled(&env, "c2"), line.code),
                (true, 0),
                "{}",
                line.stdout
            );
        }
    }
}

mod given_pending_friction_and_a_pending_instruction {
    use super::*;

    /// s1 with the friction key pending, then a global `every:1`
    /// instruction that `friction add`, the one write the friction lets
    /// through before it is pending, made pending.
    fn setup() -> Env {
        let env = session_without_helpers();
        settle_first_checkpoint(&env);
        env.ok(&["--session", "s1", "friction", "add", "shell", "--key", KEY]);
        env.ok(&["--session", "s1", "friction", "add", "shell", "--key", KEY]);
        add_every_write_instruction(&env);
        env.ok(&["--session", "s1", "friction", "add", "shell", "--key", KEY]);
        env
    }

    mod when_s1_settles_the_friction {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(&env, &settle_friction_args());
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(code(&act().1), "INSTRUCTIONS_PENDING");
        }

        #[test]
        fn then_its_message_doesnt_call_settling_a_write() {
            let message = message(&act().1);
            assert!(!message.contains("write again"), "{message}");
        }

        #[test]
        fn then_following_its_advice_lets_the_friction_be_settled() {
            let (env, run) = act();
            follow(&env, &advised(&run));

            let settled = attempt(&env, &settle_friction_args());

            assert_eq!(settled.code, 0, "{}", settled.stdout);
        }
    }

    mod when_s1_writes_the_asked_line_naming_the_instruction_with_for {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(&env, &["--for", "i3", "log", "add", "Here is where I am."]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_friction_pending() {
            assert_eq!(code(&act().1), "FRICTION_PENDING");
        }

        #[test]
        fn then_acknowledging_settling_and_writing_without_for_succeeds() {
            let (env, run) = act();
            follow(&env, &acks(&run));
            follow(&env, &[SETTLE_FRICTION.to_owned()]);

            let line = attempt(&env, &["log", "add", "Here is where I am."]);

            assert_eq!(line.code, 0, "{}", line.stdout);
        }
    }
}

mod given_a_pending_instruction_and_no_open_checkpoint {
    use super::*;

    fn setup() -> Env {
        let env = session_without_helpers();
        settle_first_checkpoint(&env);
        add_every_write_instruction(&env);
        env.ok(&["--session", "s1", "log", "add", "A line."]);
        env
    }

    mod when_s1_runs_a_checkpoint {
        use super::*;

        fn act() -> Run {
            let env = setup();
            attempt(&env, &["checkpoint", "run"])
        }

        #[test]
        fn then_its_message_doesnt_call_opening_one_a_write() {
            let message = message(&act());
            assert!(!message.contains("write again"), "{message}");
        }

        #[test]
        fn then_its_first_advice_acknowledges_the_instruction_with_its_session() {
            let advice = advised(&act());
            assert_eq!(
                advice.first().map(String::as_str),
                Some("orcnotes instructions ack i3 --session s1")
            );
        }
    }
}

/// `init` and the session s1, its start instructions acknowledged, with
/// neither helper on: runs give only the flags a test gives, and s1's first
/// write opens its first checkpoint.
fn session_without_helpers() -> Env {
    let mut env = Env::new();
    env.fill_next_steps = false;
    env.settle_first_checkpoints = false;
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    env
}

/// Opens s1's first checkpoint with `checkpoint run` and settles its one
/// item, the friction question, as `none`.
fn settle_first_checkpoint(env: &Env) {
    env.ok(&["--session", "s1", "checkpoint", "run"]);
    env.ok(&[
        "--session",
        "s1",
        "checkpoint",
        "settle",
        "c1.1",
        "--outcome",
        "none",
    ]);
}

/// Adds the global instruction i3, asking for a log line after every write.
fn add_every_write_instruction(env: &Env) {
    let added = env.json(&[
        "instructions",
        "add",
        "Write a log line saying where you are.",
        "--layer",
        "global",
        "--cadence",
        "every:1",
    ]);
    assert_eq!(added["data"]["instruction"]["id"], "i3", "{added}");
}

/// The reviewer's state: s1 with e1, its next step older than the settled
/// first checkpoint, named by a line since it last changed
/// and i3 every:1, then `checkpoint run` opens c2 (c2.1 entry_not_updated
/// for e1, c2.2 the line, c2.3 the friction question), and `entry edit` on
/// e1, which the checkpoint lets through, settles c2.1 and makes i3 pending.
fn open_c2_with_pending_instruction() -> Env {
    let env = session_without_helpers();
    settle_first_checkpoint(&env);
    env.ok(&[
        "--session",
        "s1",
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--next-step",
        "Write it",
        "--next-by",
        "agent",
    ]);
    add_every_write_instruction(&env);
    env.sql(&format!(
        "UPDATE entries SET checked_at = '{0}', updated_at = '{0}', next_step_changed_at = '{0}'
          WHERE number = 1",
        orcnotes_core::clock::seconds_ago(60)
    ));
    env.ok(&[
        "--session",
        "s1",
        "log",
        "add",
        "Looked at e1",
        "--entry",
        "e1",
    ]);
    env.ack_pending("s1");
    let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
    assert_eq!(opened["checkpoint"]["id"], "c2", "{opened}");
    env.ok(&[
        "--session",
        "s1",
        "entry",
        "edit",
        "e1",
        "--append",
        "Checked again.",
    ]);
    env
}

/// Settles every item of s1's open checkpoint still pending with its first
/// way, as `checkpoint show` gives it.
fn settle_the_rest(env: &Env) {
    let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
    let ways: Vec<String> = shown["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["state"] == "pending")
        .map(|item| item["settle"].as_str().unwrap().to_owned())
        .collect();
    follow(env, &ways);
}

fn settle_friction_args() -> Vec<&'static str> {
    vec![
        "friction",
        "settle",
        KEY,
        "--outcome",
        "surfaced",
        "--note",
        "Told the user",
    ]
}

/// Runs a command as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn code(run: &Run) -> String {
    run.json()["error"]["code"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

fn message(run: &Run) -> String {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

/// Each `orcnotes ...` command quoted in a refusal's message, in order.
fn advised(run: &Run) -> Vec<String> {
    message(run)
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

/// The `instructions ack` commands a refusal's message advises.
fn acks(run: &Run) -> Vec<String> {
    advised(run)
        .into_iter()
        .filter(|command| command.starts_with("orcnotes instructions ack "))
        .collect()
}

/// The first way to settle each item a `CHECKPOINT_PENDING` refusal lists.
fn first_ways(run: &Run) -> Vec<String> {
    run.json()["error"]["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["settle"].as_str().unwrap().to_owned())
        .collect()
}

/// Runs each command, requiring success, with a value for each placeholder.
fn follow(env: &Env, commands: &[String]) {
    assert!(!commands.is_empty(), "the refusal gave no advice");
    for command in commands {
        let mut words = vec!["--json"];
        words.extend(command.split_whitespace().skip(1).map(|word| match word {
            "<text>" => "following the advice",
            "<owner>" => "agent",
            "<title>" => "Follow the advice up",
            "<workflow>" => "check",
            "<status>" => "todo",
            word => word,
        }));
        let run = env.run(&words);
        assert_eq!(
            run.code, 0,
            "`{command}` failed: {}{}",
            run.stdout, run.stderr
        );
    }
}

fn checkpoint_settled(env: &Env, id: &str) -> bool {
    env.json(&["--session", "s1", "checkpoint", "show", id])["data"]["checkpoint"]["settled_at"]
        .is_string()
}

/// Whether s1 has acknowledged `id` and it isn't pending.
fn acknowledged(env: &Env, id: &str) -> bool {
    let pending = env.json(&["--session", "s1", "instructions", "pending"]);
    let still: Vec<Value> = pending["data"]["pending_instructions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|instruction| instruction["id"] == id)
        .cloned()
        .collect();
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let acks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM instruction_acks a JOIN sessions s ON s.id = a.session_id
              WHERE s.name = 's1' AND 'i' || a.instruction_id = ?1",
            [id],
            |row| row.get(0),
        )
        .unwrap();
    still.is_empty() && acks > 0
}
