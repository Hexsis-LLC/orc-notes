//! A write that asks for exactly the state its subject is already in is a
//! harmless repeat (issue #141): it exits 0, says nothing changed, and
//! writes, counts, settles, and acknowledges nothing, so an agent can re-run
//! a batch that a checkpoint or the context check refused partway. A write
//! with any other value still changes its subject or is refused as before.

mod support;

use serde_json::Value;
use support::{Env, Run, noted};

/// The session s1 holding e1 "Ship it" in `work`/`todo`, with the next step
/// "Write it." taken by the agent, the body "Notes.", and the human note
/// "For you.", and the fog item f1 "Which API?" on e1.
fn setup() -> Env {
    let env = Env::with_session();
    env.relax_context_check();
    env.write(&[
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--body",
        "Notes.",
        "--human-note",
        &noted("For you."),
        "--next-step",
        "Write it.",
        "--next-by",
        "agent",
    ]);
    env.write(&["fog", "add", "Which API?", "--entry", "e1"]);
    env
}

mod given_an_entry_and_a_fog_item {
    use super::*;

    mod when_entry_next_gives_the_next_step_it_has {
        use super::*;

        fn act() -> (Env, i64, Run) {
            let env = setup();
            let count = write_count(&env);
            let run = s1(&env, &NEXT_E1);
            (env, count, run)
        }

        #[test]
        fn then_it_exits_0() {
            assert_eq!(act().2.code, 0);
        }

        #[test]
        fn then_its_data_says_nothing_changed() {
            assert_eq!(act().2.json()["data"]["changed"], false);
        }

        #[test]
        fn then_its_version_is_unchanged() {
            let (env, _, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env), count);
        }
    }

    #[test]
    fn when_entry_next_gives_the_next_step_it_has_then_its_text_says_nothing_changed() {
        let env = setup();

        let run = env.run(&[&["--session", "s1"][..], &NEXT_E1].concat());

        assert!(run.stdout.contains("nothing changed"), "{}", run.stdout);
    }

    #[test]
    fn when_entry_next_gives_a_new_next_step_then_its_data_says_it_changed() {
        let env = setup();

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Test it.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(run.json()["data"]["changed"], true);
    }

    /// Declares a module for a repeat of `args` run as s1 after
    /// [`setup`]: it exits 0, and `$then` (a test of the env after it) holds.
    macro_rules! repeat {
        ($name:ident, $args:expr, $then:ident, $check:expr) => {
            mod $name {
                use super::*;

                fn act() -> (Env, Run) {
                    let env = setup();
                    let run = s1(&env, $args);
                    (env, run)
                }

                #[test]
                fn then_it_exits_0() {
                    let run = act().1;
                    assert_eq!(run.code, 0, "{}", run.stdout);
                }

                #[test]
                fn $then() {
                    let (env, _) = act();
                    let check: fn(&Env) = $check;
                    check(&env);
                }
            }
        };
    }

    repeat!(
        when_the_entry_is_edited_with_its_own_title_and_body,
        &[
            "entry", "edit", "e1", "--title", "Ship it", "--body", "Notes.",
        ],
        then_its_version_is_unchanged,
        |env| assert_eq!(version(env, "e1"), 1)
    );

    repeat!(
        when_the_entry_is_given_its_own_human_note,
        &[
            "entry",
            "human-note",
            "set",
            "e1",
            "--text",
            &noted("For you."),
        ],
        then_its_version_is_unchanged,
        |env| assert_eq!(version(env, "e1"), 1)
    );

    repeat!(
        when_the_entry_moves_to_its_own_status_with_its_own_next_step,
        &[
            "entry",
            "status",
            "e1",
            "todo",
            "--next-step",
            "Write it.",
            "--next-by",
            "agent",
        ],
        then_its_version_is_unchanged,
        |env| assert_eq!(version(env, "e1"), 1)
    );

    repeat!(
        when_the_entry_moves_to_its_own_workflow_and_status,
        &[
            "entry",
            "workflow",
            "e1",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Write it.",
            "--next-by",
            "agent",
        ],
        then_its_version_is_unchanged,
        |env| assert_eq!(version(env, "e1"), 1)
    );

    repeat!(
        when_the_entry_moves_to_its_own_session,
        &["entry", "move", "e1", "--to-session", "s1", "--reason", "x"],
        then_its_version_is_unchanged,
        |env| assert_eq!(version(env, "e1"), 1)
    );

    repeat!(
        when_the_fog_item_is_retitled_with_its_own_title,
        &["fog", "edit", "f1", "--title", "Which API?"],
        then_it_records_no_event,
        |env| assert_eq!(fog_events(env, "f1"), 1)
    );

    repeat!(
        when_the_fog_item_moves_to_where_it_is,
        &[
            "fog",
            "move",
            "f1",
            "--to-session",
            "s1",
            "--entry",
            "e1",
            "--reason",
            "x",
        ],
        then_it_records_no_event,
        |env| assert_eq!(fog_events(env, "f1"), 1)
    );

    #[test]
    fn when_the_fog_item_moves_to_its_sessions_top_level_then_it_leaves_the_entry() {
        let env = setup();

        let moved = env.write(&["fog", "move", "f1", "--to-session", "s1", "--reason", "x"]);

        assert_eq!(moved["data"]["fog_item"]["entry"], Value::Null);
    }

    // A repeat counts only when every value matches: the status alone
    // doesn't say the change asked for was already made.
    #[test]
    fn when_the_entry_moves_to_its_own_status_with_a_new_next_step_then_it_is_refused_with_no_change()
     {
        let env = setup();

        let run = s1(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "todo",
                "--next-step",
                "Test it.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(code(&run), "NO_CHANGE");
    }
}

// A touch is how an agent says it checked an entry, so even the same note
// restarts the clock, and a touch is never a repeat.
#[test]
fn given_an_entry_touched_with_a_note_when_it_is_touched_again_with_the_same_note_then_it_writes_a_version()
 {
    let env = setup();
    env.write(&["entry", "touch", "e1", "--note", "Waiting on CI."]);
    let before = version(&env, "e1");

    env.write(&["entry", "touch", "e1", "--note", "Waiting on CI."]);

    assert_eq!(version(&env, "e1"), before + 1);
}

mod given_an_overdue_entry {
    use super::*;

    /// [`setup`] with `todo`'s check-within rule at 1 hour and e1 last
    /// checked 2 hours ago, so e1 is overdue.
    fn setup_overdue() -> Env {
        let env = setup();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "todo",
            "--check-within",
            "1h",
        ]);
        env.sql(&format!(
            "UPDATE entries SET checked_at = '{}' WHERE number = 1",
            orcnotes_core::clock::seconds_ago(2 * 3600)
        ));
        assert_eq!(overdue(&env), ["e1"]);
        env
    }

    // A repeat of a write that resolves an overdue entry counts as a check
    // of it, as a touch does, so it never exits 0 and leaves it overdue.
    mod when_entry_next_gives_it_the_next_step_it_has {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_overdue();
            let run = s1(&env, &NEXT_E1);
            (env, run)
        }

        #[test]
        fn then_it_exits_0() {
            let run = act().1;
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_it_is_no_longer_overdue() {
            let (env, _) = act();
            assert!(overdue(&env).is_empty());
        }

        #[test]
        fn then_its_new_version_changes_only_touched() {
            let (env, _) = act();
            assert_eq!(latest_changed(&env, "e1"), ["touched"]);
        }

        #[test]
        fn then_its_data_says_it_changed() {
            assert_eq!(act().1.json()["data"]["changed"], true);
        }
    }

    #[test]
    fn when_it_moves_to_its_own_status_with_its_own_next_step_then_it_is_no_longer_overdue() {
        let env = setup_overdue();

        s1(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "todo",
                "--next-step",
                "Write it.",
                "--next-by",
                "agent",
            ],
        );

        assert!(overdue(&env).is_empty());
    }

    // A check changes nothing the command asked for, so, like a repeat, it
    // carries out no instruction, and `--for` refuses it.
    mod when_a_repeat_names_a_pending_instruction_with_for {
        use super::*;

        fn act() -> (Env, String, Run) {
            let env = setup();
            env.write(&[
                "workflow",
                "status",
                "set",
                "work",
                "todo",
                "--check-within",
                "1h",
            ]);
            let id = due_instruction(&env);
            env.sql(&format!(
                "UPDATE entries SET checked_at = '{}' WHERE number = 1",
                orcnotes_core::clock::seconds_ago(2 * 3600)
            ));
            assert_eq!(overdue(&env), ["e1"]);
            let run = s1(&env, &[&["--for", &id][..], &NEXT_E1].concat());
            (env, id, run)
        }

        #[test]
        fn then_the_instruction_stays_pending() {
            let (env, id, _) = act();
            assert_eq!(pending_ids(&env), [id]);
        }

        #[test]
        fn then_no_version_is_written() {
            let (env, _, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }
    }
}

mod given_an_entry_parked_by_a_touch_after_its_status_changed {
    use super::*;

    /// `entry status` moving e1 to `doing` with the next step "Write it.".
    const DOING_E1: [&str; 8] = [
        "entry",
        "status",
        "e1",
        "doing",
        "--next-step",
        "Write it.",
        "--next-by",
        "agent",
    ];

    /// [`setup`] after a batch that moved e1 to `doing`, then parked it with
    /// a separate `entry touch --revisit`.
    fn setup_parked() -> Env {
        let env = setup();
        env.ok(&[&["--session", "s1"][..], &DOING_E1].concat());
        env.write(&[
            "entry",
            "touch",
            "e1",
            "--note",
            "Parked.",
            "--revisit",
            PARKED,
        ]);
        env
    }

    // The status change would clear the revisit time, so it isn't a repeat.
    mod when_the_status_change_runs_again {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_parked();
            let run = s1(&env, &DOING_E1);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(code(&act().1), "NO_CHANGE");
        }

        #[test]
        fn then_the_refusal_says_how_to_keep_the_revisit_time() {
            let (env, run) = act();
            let keep = format!("give `--revisit {}`", revisit_at(&env, "e1"));
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains(&keep), "{message}");
        }
    }

    // A revisit time that has passed is refused as `--revisit`, so the
    // refusal points to `entry next` instead.
    #[test]
    fn when_its_revisit_time_has_passed_and_the_status_change_runs_again_then_the_refusal_points_to_entry_next()
     {
        let env = setup_parked();
        env.sql(&format!(
            "UPDATE entries SET revisit_at = '{}' WHERE number = 1",
            orcnotes_core::clock::seconds_ago(60)
        ));

        let run = s1(&env, &DOING_E1);

        let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
        assert!(
            message.contains("That time has passed: run `orcnotes entry next e1"),
            "{message}"
        );
    }
}

mod given_an_entry_parked_by_a_touch_after_its_next_step_changed {
    use super::*;

    /// [`setup`] after a batch that gave e1 the next step it has, then
    /// parked it with a separate `entry touch --revisit`.
    fn setup_parked() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "touch",
            "e1",
            "--note",
            "Parked.",
            "--revisit",
            PARKED,
        ]);
        env
    }

    // Without `--revisit`, `entry next` clears the revisit time, so it isn't
    // a repeat: it writes again, which is why a batch parks an entry in the
    // same command.
    mod when_the_next_step_change_runs_again {
        use super::*;

        fn act() -> (Env, i64, Run) {
            let env = setup_parked();
            let before = version(&env, "e1");
            let run = s1(&env, &NEXT_E1);
            (env, before, run)
        }

        #[test]
        fn then_it_writes_a_version() {
            let (env, before, _) = act();
            assert_eq!(version(&env, "e1"), before + 1);
        }

        #[test]
        fn then_it_clears_the_revisit_time() {
            let (env, _, _) = act();
            assert_eq!(revisit_at(&env, "e1"), "");
        }
    }
}

#[test]
fn given_an_entry_parked_by_entry_next_when_it_runs_again_then_its_version_is_unchanged() {
    let env = setup();
    let park = [
        &NEXT_E1[..],
        &["--revisit", PARKED, "--reason", "Waits on the account."],
    ]
    .concat();
    s1(&env, &park);
    let before = version(&env, "e1");

    s1(&env, &park);

    assert_eq!(version(&env, "e1"), before);
}

mod given_a_batch_the_context_check_refused_partway {
    use super::*;

    /// The batch: give e1 a new next step, give e2 one and park it, and move
    /// e3 to `doing`.
    const BATCH: [&[&str]; 3] = [
        &[
            "entry",
            "next",
            "e1",
            "--next-step",
            "Wait for CI.",
            "--next-by",
            "agent",
        ],
        &[
            "entry",
            "next",
            "e2",
            "--next-step",
            "Wait for the review.",
            "--next-by",
            "agent",
            "--revisit",
            PARKED,
            "--reason",
            "Waits on the account.",
        ],
        &[
            "entry",
            "status",
            "e3",
            "doing",
            "--next-step",
            "Write it.",
            "--next-by",
            "agent",
        ],
    ];

    /// s1 with e1, e2, and e3 in `work`/`todo`, after the batch's first two
    /// writes applied and its third was refused with `CONTEXT_CHECK`, and
    /// the agent answered the check; returns each entry's version then.
    fn setup() -> (Env, Vec<i64>) {
        let env = Env::with_session();
        env.relax_context_check();
        for title in ["One", "Two", "Three"] {
            env.write(&[
                "entry",
                "add",
                title,
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);
        }
        s1(&env, BATCH[0]);
        s1(&env, BATCH[1]);
        env.sql(
            "UPDATE workspaces SET context_check_every = 25;
             UPDATE sessions SET write_count = write_count + 25 WHERE name = 's1';",
        );
        let refused = s1(&env, BATCH[2]);
        assert_eq!(code(&refused), "CONTEXT_CHECK", "{}", refused.stdout);
        env.ok(&["--session", "s1", "session", "check"]);
        env.ok(&["--session", "s1", "session", "check", "--have-all"]);
        let versions = ["e1", "e2", "e3"].map(|id| version(&env, id)).to_vec();
        (env, versions)
    }

    mod when_the_whole_batch_is_run_again {
        use super::*;

        fn act() -> (Env, Vec<i64>, Vec<Run>) {
            let (env, versions) = setup();
            let runs = BATCH.iter().map(|args| s1(&env, args)).collect();
            (env, versions, runs)
        }

        #[test]
        fn then_every_write_exits_0() {
            let (_, _, runs) = act();
            let codes: Vec<i32> = runs.iter().map(|run| run.code).collect();
            assert_eq!(
                codes,
                [0, 0, 0],
                "{:?}",
                runs.iter().map(|r| &r.stdout).collect::<Vec<_>>()
            );
        }

        #[test]
        fn then_the_writes_that_had_applied_write_no_new_versions() {
            let (env, versions, _) = act();
            assert_eq!(
                [version(&env, "e1"), version(&env, "e2")],
                [versions[0], versions[1]]
            );
        }

        #[test]
        fn then_the_write_that_was_refused_applies() {
            let (env, _, _) = act();
            assert_eq!(
                env.json(&["entry", "show", "e3"])["data"]["entry"]["status"],
                "doing"
            );
        }
    }
}

mod given_an_open_checkpoint_with_an_item_about_e1 {
    use super::*;

    /// [`setup`] with e1's next step older than the first checkpoint and a
    /// line naming e1 since it last changed, then
    /// `checkpoint run`, which opens c2 with c2.1, `entry_not_updated` for
    /// e1, as its first item.
    fn setup_open() -> Env {
        let env = setup();
        env.sql(&format!(
            "UPDATE entries SET checked_at = '{0}', updated_at = '{0}', next_step_changed_at = '{0}'
              WHERE number = 1",
            orcnotes_core::clock::seconds_ago(60)
        ));
        env.write(&["log", "add", "Looked at e1", "--entry", "e1"]);
        let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
        let first = &opened["checkpoint"]["items"][0];
        assert_eq!(
            (first["id"].clone(), first["kind"].clone()),
            (Value::from("c2.1"), Value::from("entry_not_updated")),
            "{opened}"
        );
        env
    }

    mod when_entry_next_gives_e1_the_next_step_it_has {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_open();
            let run = s1(&env, &NEXT_E1);
            (env, run)
        }

        #[test]
        fn then_it_exits_0() {
            assert_eq!(act().1.code, 0);
        }

        #[test]
        fn then_the_item_is_still_pending() {
            let (env, _) = act();
            assert_eq!(item_state(&env, "c2.1"), "pending");
        }
    }

    #[test]
    fn when_entry_next_gives_e1_a_new_next_step_then_the_item_is_settled() {
        let env = setup_open();

        env.write(&[
            "entry",
            "next",
            "e1",
            "--next-step",
            "Test it.",
            "--next-by",
            "agent",
        ]);

        assert_ne!(item_state(&env, "c2.1"), "pending");
    }
}

// Only a new next step settles drift, so a drifting entry given the one it
// has is still refused.
#[test]
fn given_a_drifting_entry_when_entry_next_gives_it_the_next_step_it_has_then_it_is_refused_as_drifting()
 {
    let env = setup();
    for line in ["One e1", "Two e1", "Three e1"] {
        env.write(&["log", "add", line, "--entry", "e1"]);
    }

    let run = s1(&env, &NEXT_E1);

    assert_eq!(code(&run), "ENTRY_DRIFTING");
}

// A write that changes nothing carries out no instruction, so `--for` keeps
// the refusal.
#[test]
fn given_a_pending_instruction_when_a_repeat_names_it_with_for_then_it_is_refused_with_no_change() {
    let env = setup();
    let id = due_instruction(&env);

    let run = s1(&env, &[&["--for", &id][..], &NEXT_E1].concat());

    assert_eq!(code(&run), "NO_CHANGE");
}

/// `entry next` giving e1 the next step [`setup`] gave it.
const NEXT_E1: [&str; 7] = [
    "entry",
    "next",
    "e1",
    "--next-step",
    "Write it.",
    "--next-by",
    "agent",
];

/// An absolute revisit time, so a re-run gives the same one.
const PARKED: &str = "2099-01-01";

/// Runs a command as s1 with `--json`, whatever its outcome.
fn s1(env: &Env, args: &[&str]) -> Run {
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

/// The session s1's write count.
fn write_count(env: &Env) -> i64 {
    let listed = env.json(&["session", "list"]);
    listed["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == "s1")
        .unwrap()["write_count"]
        .as_i64()
        .unwrap()
}

/// The entry's latest version.
fn version(env: &Env, entry: &str) -> i64 {
    env.json(&["entry", "show", entry])["data"]["entry"]["version"]
        .as_i64()
        .unwrap()
}

/// How many events the fog item has.
fn fog_events(env: &Env, fog: &str) -> usize {
    env.json(&["fog", "history", fog])["data"]["events"]
        .as_array()
        .unwrap()
        .len()
}

/// The state of the checkpoint item `id` of s1's c2.
fn item_state(env: &Env, id: &str) -> String {
    let shown = env.json(&["--session", "s1", "checkpoint", "show", "c2"]);
    shown["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .unwrap()["state"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The ids of the overdue entries.
fn overdue(env: &Env) -> Vec<String> {
    env.json(&["entry", "list", "--overdue"])["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The fields the entry's latest version changed.
fn latest_changed(env: &Env, entry: &str) -> Vec<String> {
    let history = env.json(&["entry", "history", entry]);
    serde_json::from_value(
        history["data"]["versions"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["changed"]
            .clone(),
    )
    .unwrap()
}

/// The entry's revisit time, or "" when it has none.
fn revisit_at(env: &Env, entry: &str) -> String {
    env.json(&["entry", "show", entry])["data"]["entry"]["revisit_at"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

/// Adds the workspace instruction "Check the map." at every:1 and writes a
/// log line, which brings it due, so it is pending for s1; returns its id.
fn due_instruction(env: &Env) -> String {
    let added = env.write(&[
        "instructions",
        "add",
        "Check the map.",
        "--layer",
        "workspace",
        "--cadence",
        "every:1",
    ]);
    env.write(&["log", "add", "Brings it due."]);
    added["data"]["instruction"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The ids of the instructions pending for s1.
fn pending_ids(env: &Env) -> Vec<String> {
    let listed = env.json(&["--session", "s1", "instructions", "pending"]);
    listed["data"]["pending_instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pending| pending["id"].as_str().unwrap().to_owned())
        .collect()
}
