//! Every refusal tracking health added leaves the database as it was (spec
//! NFR-003, AC-046): each test snapshots the contents of every table, runs a
//! command the refusal stops, and compares. Before each one, the session is
//! armed so a write that went through would show: a global `every:1`
//! instruction would become pending, and its last checkpoint is aged so the
//! write would open the next one. The commands chosen touch as many tables
//! as their refusal allows: a `log add` with a follow-up and a named entry
//! would write a line, its entry link, a follow-up entry and its version,
//! and the follow-up row; a settlement would settle items or keys and add an
//! instruction; a `session close` would store its close instruction.

mod support;

use std::collections::BTreeMap;
use support::{Env, Run};

const KEY: &str = "shell:quote-in-log-text";

mod given_an_entry_in_todo {
    use super::*;

    #[test]
    fn when_moving_it_to_doing_without_a_next_step_is_refused_then_no_table_changes() {
        let mut env = with_entry();
        env.fill_next_steps = false;

        let changed = changed_by(
            &env,
            &["entry", "status", "e1", "doing"],
            "NEXT_STEP_REQUIRED",
        );

        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

mod given_an_entry_with_no_next_step {
    use super::*;

    #[test]
    fn when_a_log_line_naming_it_with_a_follow_up_is_refused_then_no_table_changes() {
        let env = with_entry();
        env.sql("UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 1");

        let changed = changed_by(&env, &log_with_follow_up(), "NEXT_STEP_REQUIRED");

        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

mod given_a_drifting_entry {
    use super::*;

    fn setup() -> Env {
        let env = with_entry();
        for n in 1..=3 {
            let text = format!("Line {n}.");
            env.write(&["log", "add", &text, "--entry", "e1"]);
        }
        env
    }

    #[test]
    fn when_a_log_line_naming_it_with_a_follow_up_is_refused_then_no_table_changes() {
        let env = setup();

        let changed = changed_by(&env, &log_with_follow_up(), "ENTRY_DRIFTING");

        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_touching_it_is_refused_then_no_table_changes() {
        let env = setup();

        let changed = changed_by(
            &env,
            &["entry", "touch", "e1", "--note", "Still going."],
            "ENTRY_DRIFTING",
        );

        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

mod given_an_entry {
    use super::*;

    // A follow-up is a promise, so a line can't also declare that it
    // promises nothing (agent-friction FR-018).
    #[test]
    fn when_a_log_line_with_no_promise_and_a_follow_up_is_refused_then_no_table_changes() {
        let env = with_entry();
        let mut args = log_with_follow_up();
        args.push("--no-promise");

        let changed = changed_by(&env, &args, "INVALID_INPUT");

        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

mod given_an_open_checkpoint {
    use super::*;

    /// [`with_entry`], then a line without a follow-up and `checkpoint
    /// run`, which opens c2: c2.1 for the line, c2.2 the friction question.
    fn setup() -> Env {
        let env = with_entry();
        env.write(&["log", "add", "Will look at CI later."]);
        env.write(&["checkpoint", "run"]);
        env
    }

    // A line with a follow-up declares its promise, so it goes through an
    // open checkpoint (agent-friction FR-019); one that declares nothing is
    // still refused.
    #[test]
    fn when_a_log_line_that_declares_nothing_is_refused_then_no_table_changes() {
        let env = setup();

        let changed = changed_by(&env, &["log", "add", "Merged #212."], "CHECKPOINT_PENDING");

        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_closing_the_session_is_refused_then_no_table_changes() {
        let env = setup();

        let changed = changed_by_close(&env, "CHECKPOINT_PENDING");

        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_a_settled_item_and_a_pending_one_are_settled_together_then_no_table_changes() {
        let env = setup();
        env.write(&["checkpoint", "settle", "c2.2", "--outcome", "none"]);

        let changed = changed_by(
            &env,
            &[
                "checkpoint",
                "settle",
                "c2.2",
                "c2.1",
                "--outcome",
                "no-promise",
            ],
            "CHECKPOINT_ITEM_NOT_PENDING",
        );

        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_an_unknown_item_is_settled_with_a_follow_up_then_no_table_changes() {
        let env = setup();

        let changed = changed_by(
            &env,
            &[
                "checkpoint",
                "settle",
                "c2.9",
                "--outcome",
                "follow-up",
                "--follow-up",
                "Check CI",
                "--follow-up-next",
                "Read the CI run",
                "--follow-up-by",
                "agent",
                "--follow-up-workflow",
                "check",
                "--follow-up-status",
                "todo",
            ],
            "CHECKPOINT_ITEM_NOT_PENDING",
        );

        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

mod given_a_friction_key_pending_in_s1 {
    use super::*;

    fn setup() -> Env {
        let env = with_entry();
        for _ in 0..3 {
            env.write(&["friction", "add", "shell", "--key", KEY]);
        }
        env
    }

    #[test]
    fn when_recording_another_key_is_refused_then_no_table_changes() {
        let env = setup();

        let changed = changed_by(
            &env,
            &[
                "friction",
                "add",
                "error",
                "--key",
                "error:other",
                "--note",
                "failed",
            ],
            "FRICTION_PENDING",
        );

        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_a_log_line_with_a_follow_up_is_refused_then_no_table_changes() {
        let env = setup();

        let changed = changed_by(&env, &log_with_follow_up(), "FRICTION_PENDING");

        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_closing_the_session_is_refused_then_no_table_changes() {
        let env = setup();

        let changed = changed_by_close(&env, "FRICTION_PENDING");

        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_settling_it_with_an_instruction_the_surface_policy_doesnt_allow_then_no_table_changes()
    {
        let env = setup();

        let changed = changed_by(
            &env,
            &settle_with_instruction(),
            "FRICTION_OUTCOME_NOT_ALLOWED",
        );

        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

mod given_a_friction_key_below_its_threshold {
    use super::*;

    #[test]
    fn when_settling_it_is_refused_then_no_table_changes() {
        let env = with_entry();
        env.write(&["friction", "add", "shell", "--key", KEY]);

        let changed = changed_by(
            &env,
            &[
                "friction",
                "settle",
                KEY,
                "--outcome",
                "surfaced",
                "--note",
                "told the user",
            ],
            "FRICTION_NOT_PENDING",
        );

        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

mod given_a_session_s1 {
    use super::*;

    // A control for the tests above: once armed, a write that goes through
    // makes the instruction pending and opens a checkpoint, so a refused
    // command that left those tables equal really wrote nothing there.
    #[test]
    fn when_an_armed_write_goes_through_then_pending_instructions_and_checkpoints_change() {
        let env = with_entry();
        arm(&env);
        let before = tables(&env);

        env.write(&["log", "add", "Went through."]);

        let after = tables(&env);
        let changed: Vec<&str> = ["pending_instructions", "checkpoints"]
            .into_iter()
            .filter(|table| before[*table] != after[*table])
            .collect();
        assert_eq!(changed, ["pending_instructions", "checkpoints"]);
    }

    #[test]
    fn when_recording_an_unknown_kind_is_refused_then_no_table_changes() {
        let env = with_entry();

        let changed = changed_by(
            &env,
            &["friction", "add", "teleport", "--key", "x", "--note", "odd"],
            "FRICTION_KIND_UNKNOWN",
        );

        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

/// Session s1, its first checkpoint settled, holding e1 "Ship" in
/// `work`/`todo` with a next step.
fn with_entry() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--next-step",
        "Start it.",
        "--next-by",
        "agent",
    ]);
    env
}

/// A `log add` naming e1 with one follow-up in `check`/`todo`.
fn log_with_follow_up() -> Vec<&'static str> {
    vec![
        "log",
        "add",
        "Will check CI later.",
        "--entry",
        "e1",
        "--follow-up",
        "Check CI",
        "--follow-up-next",
        "Read the CI run",
        "--follow-up-by",
        "agent",
        "--follow-up-workflow",
        "check",
        "--follow-up-status",
        "todo",
    ]
}

/// A settlement of [`KEY`] that adds a global instruction.
fn settle_with_instruction() -> Vec<&'static str> {
    vec![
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
    ]
}

/// Arms s1 so a session write that went through would change more: adds a
/// global `every:1` instruction, which the next counted write would make
/// pending, and ages every settled checkpoint of s1 past the cadence, so
/// the next counted write would open a checkpoint.
fn arm(env: &Env) {
    env.ok(&[
        "instructions",
        "add",
        "Say where you are.",
        "--layer",
        "global",
        "--cadence",
        "every:1",
    ]);
    env.sql(&format!(
        "UPDATE checkpoints SET opened_write_count = -1000, settled_at = '{}'
          WHERE settled_at IS NOT NULL",
        orcnotes_core::clock::seconds_ago(25 * 60)
    ));
}

/// Arms s1, then runs `args` as s1 with `--json`, requiring it to be
/// refused with `code`, and returns the tables whose contents it changed.
fn changed_by(env: &Env, args: &[&str], code: &str) -> Vec<String> {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    changed_by_run(env, &all, code)
}

/// [`changed_by`] for `session close s1`, which names its session itself.
fn changed_by_close(env: &Env, code: &str) -> Vec<String> {
    changed_by_run(env, &["--json", "session", "close", "s1"], code)
}

fn changed_by_run(env: &Env, args: &[&str], code: &str) -> Vec<String> {
    arm(env);
    let before = tables(env);
    let run = env.run(args);
    assert_refused(&run, code);
    let after = tables(env);
    before
        .keys()
        .chain(after.keys())
        .filter(|table| before.get(*table) != after.get(*table))
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Requires `run` to be refused with `code`.
fn assert_refused(run: &Run, code: &str) {
    assert_eq!(
        (run.code, run.json()["error"]["code"].as_str()),
        (1, Some(code)),
        "{}",
        run.stdout
    );
}

/// Every table of the environment's database, by name, with each row's
/// values in row order, but the two records a refused command does make: its
/// row in the refusal log (retro-findings FR-062), with the log's counter in
/// `sqlite_sequence`, and the session's count of refused writes
/// (agent-paper-cuts FR-012).
fn tables(env: &Env) -> BTreeMap<String, Vec<String>> {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let names: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table'
              AND name != 'refusals' ORDER BY name",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    names
        .into_iter()
        .map(|name| {
            let filter = match name.as_str() {
                "sqlite_sequence" => " WHERE name != 'refusals'",
                "sync_state" => " WHERE key NOT LIKE 'refused_write:%'",
                _ => "",
            };
            let mut stmt = conn
                .prepare(&format!("SELECT * FROM \"{name}\"{filter} ORDER BY rowid"))
                .unwrap();
            let columns = stmt.column_count();
            let rows: Vec<String> = stmt
                .query_map([], |row| {
                    let values: Vec<String> = (0..columns)
                        .map(|index| format!("{:?}", row.get_ref(index).unwrap()))
                        .collect();
                    Ok(values.join("|"))
                })
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            (name, rows)
        })
        .collect()
}
