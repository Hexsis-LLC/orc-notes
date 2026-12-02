//! Every refusal retro-findings added changes no work, and its advice works
//! (NFR-003, NFR-004, AC-017; the actionable-refusals pattern): each
//! no-change test snapshots every table but the refusal log, runs the
//! refused command, and compares; each advice test runs the backticked
//! command the refusal gives, then the original command, or, where only the
//! person can act, pins that the advice names what they must fix.

mod support;

use serde_json::json;
use std::collections::BTreeMap;
use support::{Env, Run, noted};

/// Session s1 with e1 "build" in `work`/`doing`.
fn with_entry() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "build",
        "--workflow",
        "work",
        "--status",
        "doing",
        "--next-step",
        "Build it.",
        "--next-by",
        "agent",
    ]);
    env
}

/// [`with_entry`] with e1 holding the open checklist item 1.
fn with_checklist() -> Env {
    let env = with_entry();
    env.write(&["entry", "checklist", "add", "e1", "Run the tests"]);
    env
}

/// s1 with a workflow `w` whose only transition leads into its done status
/// `shut`, and e1 in `w`, finished.
fn finished_with_no_way_back() -> Env {
    let env = Env::with_session();
    env.write(&["workflow", "create", "w"]);
    env.write(&["workflow", "status", "add", "w", "shut", "--group", "done"]);
    env.write(&[
        "workflow",
        "transition",
        "add",
        "w",
        "--from",
        "any",
        "--to",
        "shut",
    ]);
    env.write(&["workflow", "status", "add", "w", "open", "--group", "todo"]);
    env.write(&[
        "entry",
        "add",
        "thing",
        "--workflow",
        "w",
        "--status",
        "open",
        "--next-step",
        "Do it.",
        "--next-by",
        "agent",
    ]);
    env.write(&["entry", "status", "e1", "shut"]);
    env
}

/// s1 with e1 "parent" and e2, part of e1.
fn parent_and_child() -> Env {
    let env = with_entry();
    env.write(&[
        "entry",
        "add",
        "child",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--part-of",
        "e1",
        "--next-step",
        "Do it.",
        "--next-by",
        "agent",
    ]);
    env
}

const REOPEN: [&str; 9] = [
    "entry",
    "reopen",
    "e1",
    "--reason",
    "It failed.",
    "--next-step",
    "Redo it.",
    "--next-by",
    "agent",
];

mod changes_nothing {
    use super::*;

    #[test]
    fn when_finishing_an_entry_with_an_open_checklist_item_is_refused_then_no_table_changes() {
        let env = with_checklist();
        let changed = changed_by(&env, &["entry", "status", "e1", "done"], "CHECKLIST_OPEN");
        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_ticking_an_item_that_doesnt_exist_is_refused_then_no_table_changes() {
        let env = with_checklist();
        let changed = changed_by(
            &env,
            &[
                "entry",
                "checklist",
                "tick",
                "e1",
                "9",
                "--evidence",
                "Ran it.",
            ],
            "CHECKLIST_ITEM_NOT_FOUND",
        );
        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_ticking_an_item_again_is_refused_then_no_table_changes() {
        let env = with_checklist();
        env.write(&[
            "entry",
            "checklist",
            "tick",
            "e1",
            "1",
            "--evidence",
            "Ran it.",
        ]);
        let changed = changed_by(
            &env,
            &[
                "entry",
                "checklist",
                "tick",
                "e1",
                "1",
                "--evidence",
                "Ran it.",
            ],
            "CHECKLIST_ITEM_NOT_OPEN",
        );
        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_reopening_with_no_way_back_is_refused_then_no_table_changes() {
        let env = finished_with_no_way_back();
        let changed = changed_by(&env, &REOPEN, "REOPEN_NOT_ALLOWED");
        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_a_human_step_outside_a_human_status_is_refused_then_no_table_changes() {
        let env = with_entry();
        let changed = changed_by(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Approve it.",
                "--next-by",
                "human",
            ],
            "HUMAN_STEP_NEEDS_HUMAN_STATUS",
        );
        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_a_child_blocked_by_its_parent_is_refused_then_no_table_changes() {
        let env = parent_and_child();
        let changed = changed_by(
            &env,
            &["entry", "link", "e2", "--blocked-by", "e1"],
            "LINK_LOOP",
        );
        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_a_write_held_by_the_context_check_is_refused_then_no_table_changes() {
        let env = with_entry();
        env.sql("UPDATE sessions SET write_count = write_count + 40 WHERE name = 's1';");
        let changed = changed_by(&env, &["log", "add", "A line."], "CONTEXT_CHECK");
        assert!(changed.is_empty(), "changed: {changed:?}");
    }

    #[test]
    fn when_a_write_held_by_an_edited_block_is_refused_then_no_table_changes() {
        let env = with_entry();
        let path = env.claude.join("CLAUDE.md");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("before your next write", "later")).unwrap();
        let changed = changed_by(&env, &["log", "add", "A line."], "INSTRUCTION_BLOCK_EDITED");
        assert!(changed.is_empty(), "changed: {changed:?}");
    }
}

mod advice {
    use super::*;

    #[test]
    fn when_finishing_with_an_open_item_is_refused_then_after_the_advised_tick_it_finishes() {
        let env = with_checklist();
        let refused = s1(&env, &["entry", "status", "e1", "done"]);
        assert_refused(&refused, "CHECKLIST_OPEN");
        let tick = advised_starting(&refused, "orcnotes entry checklist tick ");
        follow_ok(&env, &tick, &[("<n>", "1"), ("<text>", "All passed.")]);
        let run = s1(&env, &["entry", "status", "e1", "done"]);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_finishing_with_an_open_item_is_refused_then_after_the_advised_waiver_it_finishes() {
        let env = with_checklist();
        let refused = s1(&env, &["entry", "status", "e1", "done"]);
        let waive = advised_starting(&refused, "orcnotes entry checklist waive ");
        follow_ok(&env, &waive, &[("<n>...", "1"), ("<text>", "Not needed.")]);
        let run = s1(&env, &["entry", "status", "e1", "done"]);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_reopening_with_no_way_back_is_refused_then_after_the_advised_transition_it_reopens() {
        let env = finished_with_no_way_back();
        let refused = s1(&env, &REOPEN);
        assert_refused(&refused, "REOPEN_NOT_ALLOWED");
        let add = advised_starting(&refused, "orcnotes workflow transition add ");
        follow_ok(&env, &add, &[]);
        let run = s1(&env, &REOPEN);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_human_step_outside_a_human_status_is_refused_then_the_advised_move_takes_it() {
        let env = with_entry();
        let refused = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Approve it.",
                "--next-by",
                "human",
            ],
        );
        assert_refused(&refused, "HUMAN_STEP_NEEDS_HUMAN_STATUS");
        let moved = advised_starting(&refused, "orcnotes entry status ");
        let note = env.root.path().join("note.md");
        std::fs::write(&note, noted("Approve the build.")).unwrap();
        let run = follow(
            &env,
            &moved,
            &[
                ("<path>", note.to_str().unwrap()),
                ("<text>", "Approve it."),
            ],
        );
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_write_is_held_by_the_context_check_then_after_the_advised_resume_and_its_acks_it_goes_through()
     {
        let env = with_entry();
        env.sql("UPDATE sessions SET write_count = write_count + 40 WHERE name = 's1';");
        let refused = s1(&env, &["log", "add", "A line."]);
        assert_refused(&refused, "CONTEXT_CHECK");
        let resume = advised_starting(&refused, "orcnotes session resume ");
        let words: Vec<&str> = resume.split_whitespace().skip(1).collect();
        env.ok(&words);
        env.ack_pending("s1");
        let run = s1(&env, &["log", "add", "A line."]);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_child_blocked_by_its_parent_is_refused_then_the_advice_names_entry_unlink() {
        let env = parent_and_child();
        let refused = s1(&env, &["entry", "link", "e2", "--blocked-by", "e1"]);
        assert_refused(&refused, "LINK_LOOP");
        advised_starting(&refused, "orcnotes entry unlink");
    }

    // Only the person can mend an edited block or invalid settings, so the
    // advice names the file to mend and the command to run after.
    #[test]
    fn when_a_write_is_held_by_an_edited_block_then_the_advice_names_the_file_and_skills_install() {
        let env = with_entry();
        let path = env.claude.join("CLAUDE.md");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("before your next write", "later")).unwrap();
        let refused = s1(&env, &["log", "add", "A line."]);
        let message = refused.json()["error"]["message"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            message.contains(path.to_str().unwrap())
                && message.contains("`orcnotes skills install`"),
            "{message}"
        );
    }

    #[test]
    fn when_settings_arent_valid_json_then_the_advice_names_the_file_and_the_parse_error() {
        let env = Env::without_skill();
        let path = env.claude.join("settings.json");
        std::fs::write(&path, "{\"model\": ").unwrap();
        let refused = env.run(&["--json", "skills", "install"]);
        assert_eq!(
            (
                refused.json()["error"]["code"].clone(),
                refused.json()["error"]["details"]["path"].clone(),
                refused.json()["error"]["details"]["error"].is_string()
            ),
            (
                json!("HARNESS_SETTINGS_INVALID"),
                json!(path.to_str().unwrap()),
                true
            )
        );
    }
}

/// Runs `args` as s1 with `--json`, whatever its outcome.
fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn assert_refused(run: &Run, code: &str) {
    assert_eq!(
        (run.code, run.json()["error"]["code"].as_str()),
        (1, Some(code)),
        "{}",
        run.stdout
    );
}

/// The one backticked `orcnotes …` command `run`'s refusal gives that
/// starts with `prefix`.
fn advised_starting(run: &Run, prefix: &str) -> String {
    let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
    let found: Vec<&str> = message
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with(prefix))
        .collect();
    assert_eq!(found.len(), 1, "{message}");
    found[0].to_owned()
}

/// Runs an advised command with `--json`, each of `values` standing in for
/// its placeholder, and `agent` for `<owner>`.
fn follow(env: &Env, command: &str, values: &[(&str, &str)]) -> Run {
    let mut words: Vec<&str> = vec!["--json"];
    words.extend(command.split_whitespace().skip(1).map(|word| {
        values
            .iter()
            .find(|(placeholder, _)| *placeholder == word)
            .map(|(_, value)| *value)
            .unwrap_or(match word {
                "<owner>" => "agent",
                word => word,
            })
    }));
    env.run(&words)
}

fn follow_ok(env: &Env, command: &str, values: &[(&str, &str)]) {
    let run = follow(env, command, values);
    assert_eq!(
        run.code, 0,
        "advised `{command}` failed: {}{}",
        run.stdout, run.stderr
    );
}

/// Runs `args` as s1, requiring the refusal `code`, and returns the tables
/// whose contents changed, the refusal log aside (retro-findings FR-062).
fn changed_by(env: &Env, args: &[&str], code: &str) -> Vec<String> {
    let before = tables(env);
    let run = s1(env, args);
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
            let filter = if name == "sqlite_sequence" {
                " WHERE name != 'refusals'"
            } else {
                ""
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
