//! Refusals from before next steps whose advice moves an entry into an
//! unfinished status, or promotes a fog item, give `--next-step` and
//! `--next-by` too, so following the advice as written works (spec FR-008,
//! the actionable-refusals pattern). Every test here runs with
//! [`Env::fill_next_steps`] off, so only the advice gives the next step.

mod support;

use support::{Env, Run};

mod given_a_session_holding_only_an_open_fog_item {
    use super::*;

    #[test]
    fn when_its_close_is_refused_as_not_empty_then_the_advised_promote_succeeds() {
        let env = setup();
        env.write(&["fog", "add", "Which DB?"]);
        let refused = env.run(&["--json", "session", "close", "s1"]);
        assert_refused(&refused, "SESSION_NOT_EMPTY");
        let promote = advised_starting(&refused, "orcnotes fog promote ");

        let run = follow(&env, &promote, &[("<fog>", "f1")]);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_an_entry_in_doing_holding_an_open_fog_item {
    use super::*;

    #[test]
    fn when_finishing_it_is_refused_as_holding_fog_then_the_advised_promote_succeeds() {
        let env = setup();
        add(&env, "Ship", "doing");
        env.write(&["fog", "add", "Which DB?", "--entry", "e1"]);
        let refused = s1(&env, &["entry", "status", "e1", "done"]);
        assert_refused(&refused, "ENTRY_HOLDS_FOG");
        let promote = advised_starting(&refused, "orcnotes fog promote ");

        let run = follow(&env, &promote, &[("<fog>", "f1")]);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_a_finished_entry_and_an_unfinished_one {
    use super::*;

    /// e1 "Ship" finished in `work`/`done`, and e2 "Test" in `work`/`todo`.
    fn setup_finished() -> Env {
        let env = setup();
        add(&env, "Ship", "doing");
        env.write(&["entry", "status", "e1", "done"]);
        add(&env, "Test", "todo");
        env
    }

    #[test]
    fn when_the_unfinished_one_is_put_under_it_after_the_advised_reopen_then_the_link_succeeds() {
        let env = setup_finished();
        let link = ["entry", "link", "e2", "--part-of", "e1"];
        let refused = s1(&env, &link);
        assert_refused(&refused, "ENTRY_HAS_UNFINISHED_CHILDREN");
        let reopen = advised_starting(&refused, "orcnotes entry status e1 ");
        follow_ok(&env, &reopen, &[]);

        let run = s1(&env, &link);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_it_is_blocked_by_the_unfinished_one_after_the_advised_reopen_then_the_link_succeeds() {
        let env = setup_finished();
        let link = ["entry", "link", "e1", "--blocked-by", "e2"];
        let refused = s1(&env, &link);
        assert_refused(&refused, "ENTRY_BLOCKED");
        let reopen = advised_starting(&refused, "orcnotes entry status e1 ");
        follow_ok(&env, &reopen, &[]);

        let run = s1(&env, &link);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_it_is_reopened_without_a_reason_then_the_advised_command_reopens_it() {
        let env = setup_finished();
        let refused = s1(&env, &["entry", "status", "e1", "doing"]);
        assert_refused(&refused, "REASON_REQUIRED");
        let reopen = advised_starting(&refused, "orcnotes entry status e1 ");

        let run = follow(&env, &reopen, &[]);

        assert_eq!(run.json()["data"]["entry"]["status"], "doing");
    }

    #[test]
    fn when_it_moves_to_another_workflow_without_a_reason_then_the_advised_command_moves_it() {
        let env = setup_finished();
        let refused = s1(
            &env,
            &["entry", "workflow", "e1", "check", "--status", "todo"],
        );
        assert_refused(&refused, "REASON_REQUIRED");
        let moved = advised_starting(&refused, "orcnotes entry workflow e1 ");

        let run = follow(&env, &moved, &[]);

        assert_eq!(run.json()["data"]["entry"]["workflow"], "check");
    }
}

mod given_a_finished_parent_with_a_finished_child {
    use super::*;

    #[test]
    fn when_the_child_is_reopened_after_the_advised_reopen_of_the_parent_then_it_succeeds() {
        let env = setup();
        add(&env, "Ship", "doing");
        env.write(&[
            "entry",
            "add",
            "Test",
            "--workflow",
            "work",
            "--status",
            "doing",
            "--part-of",
            "e1",
            "--next-step",
            "Test it.",
            "--next-by",
            "agent",
        ]);
        env.write(&["entry", "status", "e2", "done"]);
        env.write(&["entry", "status", "e1", "done"]);
        let reopen_child = [
            "entry",
            "status",
            "e2",
            "doing",
            "--reason",
            "found a bug",
            "--next-step",
            "Fix it.",
            "--next-by",
            "agent",
        ];
        let refused = s1(&env, &reopen_child);
        assert_refused(&refused, "ENTRY_HAS_UNFINISHED_CHILDREN");
        let reopen_parent = advised_starting(&refused, "orcnotes entry status e1 ");
        follow_ok(&env, &reopen_parent, &[]);

        let run = s1(&env, &reopen_child);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_an_entry_in_todo {
    use super::*;

    #[test]
    fn when_it_moves_within_its_workflow_with_entry_workflow_then_the_advised_command_moves_it() {
        let env = setup();
        add(&env, "Ship", "todo");
        let refused = s1(
            &env,
            &["entry", "workflow", "e1", "work", "--status", "doing"],
        );
        assert_refused(&refused, "INVALID_INPUT");
        let moved = advised_starting(&refused, "orcnotes entry status e1 ");

        let run = follow(&env, &moved, &[]);

        assert_eq!(run.json()["data"]["entry"]["status"], "doing");
    }
}

mod given_an_overdue_entry {
    use super::*;

    #[test]
    fn when_a_write_is_refused_as_overdue_then_after_the_advised_move_it_succeeds() {
        let env = setup();
        add(&env, "Ship", "todo");
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "todo",
            "--check-within",
            "1d",
        ]);
        env.sql(&format!(
            "UPDATE entries SET updated_at = '{0}', checked_at = '{0}' WHERE number = 1",
            orcnotes_core::clock::seconds_ago(2 * 86_400)
        ));
        let log = ["log", "add", "Still here."];
        let refused = s1(&env, &log);
        assert_refused(&refused, "ENTRIES_OVERDUE");
        let moved = advised_starting(&refused, "orcnotes entry status ");
        follow_ok(&env, &moved, &[("<entry>", "e1")]);

        let run = s1(&env, &log);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

/// Session s1, with the next step left for each command to give.
fn setup() -> Env {
    let mut env = Env::with_session();
    env.fill_next_steps = false;
    env
}

/// Adds an entry to s1 in `work`/`status`, with a next step.
fn add(env: &Env, title: &str, status: &str) {
    env.write(&[
        "entry",
        "add",
        title,
        "--workflow",
        "work",
        "--status",
        status,
        "--next-step",
        "Start it.",
        "--next-by",
        "agent",
    ]);
}

/// Runs `args` as s1 with `--json`, whatever its outcome.
fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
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

/// The one `orcnotes …` command `run`'s refusal quotes in backticks that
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

/// Runs an advised command as s1 with `--json`, with each of `values`
/// standing in for its placeholder, then `work` for `<workflow>`, `doing`
/// for `<status>`, a reason for `<text>`, and `agent` for `<owner>`.
fn follow(env: &Env, command: &str, values: &[(&str, &str)]) -> Run {
    let words: Vec<&str> = command
        .split_whitespace()
        .skip(1)
        .map(|word| {
            values
                .iter()
                .find(|(placeholder, _)| *placeholder == word)
                .map(|(_, value)| *value)
                .unwrap_or(match word {
                    "<workflow>" => "work",
                    "<status>" => "doing",
                    "<text>" => "following the advice",
                    "<owner>" => "agent",
                    word => word,
                })
        })
        .collect();
    s1(env, &words)
}

/// [`follow`], requiring success.
fn follow_ok(env: &Env, command: &str, values: &[(&str, &str)]) {
    let run = follow(env, command, values);
    assert_eq!(
        run.code, 0,
        "advised `{command}` failed: {}{}",
        run.stdout, run.stderr
    );
}
