//! A finished entry of a deleted session still holds back reopening its
//! child or blocker, and a child of a deleted session still holds back
//! deleting its parent, but the refusal names the deleted session and gives
//! a sequence that works from the acting session: restore the session, take
//! the entry over, then reopen it, remove the link, or delete the child
//! (spec FR-020, FR-023, AC-066). Session s1 is the acting session B, and
//! session `a` is the session A that gets deleted.

mod support;

use support::{Env, Run};

mod given_a_blocker_whose_finished_dependent_is_in_a_deleted_session {
    use super::*;

    /// e1 in s1 blocks e2 in `a`, both done, then `a` closed and deleted.
    fn setup() -> Env {
        let env = with_session_a();
        add(&env, "s1", "blocker");
        add(&env, "a", "dependent");
        as_session(&env, "a", &["entry", "link", "e2", "--blocked-by", "e1"]);
        finish(&env, "s1", "e1");
        finish(&env, "a", "e2");
        close_and_delete_a(&env);
        env
    }

    const REOPEN: &[&str] = &["entry", "status", "e1", "doing", "--reason", "regression"];

    #[test]
    fn when_the_deleted_sessions_name_has_a_space_then_the_advised_restore_quotes_it() {
        let env = setup();
        env.sql("UPDATE sessions SET name = 'Release 0.9' WHERE name = 'a'");

        let advice = advised(&attempt(&env, REOPEN));

        assert_eq!(
            advice[0],
            "orcnotes session restore 'Release 0.9' --reason <text>"
        );
    }

    mod when_the_blocker_is_reopened {
        use super::*;

        fn act() -> Run {
            attempt(&setup(), REOPEN)
        }

        #[test]
        fn then_it_exits_1_as_entry_blocked() {
            assert_eq!(refusal(&act()), (1, "ENTRY_BLOCKED".to_owned()));
        }

        #[test]
        fn then_the_details_name_the_deleted_session() {
            assert_eq!(deleted_names(&act()), ["a"]);
        }

        #[test]
        fn then_the_message_names_the_deleted_session() {
            let run = act();
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains("deleted session 'a'"), "{message}");
        }
    }

    #[test]
    fn when_the_blocker_is_reopened_after_the_advised_restore_take_over_reopen_and_hide_then_it_succeeds()
     {
        let env = setup();
        let advice = advised(&attempt(&env, REOPEN));

        let run = after(
            &env,
            &[&advice[0], &advice[1], &advice[2], &advice[4]],
            REOPEN,
        );

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_the_blocker_is_reopened_after_the_advised_restore_take_over_unlink_and_hide_then_it_succeeds()
     {
        let env = setup();
        let advice = advised(&attempt(&env, REOPEN));

        let run = after(
            &env,
            &[&advice[0], &advice[1], &advice[3], &advice[4]],
            REOPEN,
        );

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    mod when_the_whole_advised_sequence_has_run {
        use super::*;

        fn act() -> Env {
            let env = setup();
            let advice = advised(&attempt(&env, REOPEN));
            after(
                &env,
                &[&advice[0], &advice[1], &advice[2], &advice[4]],
                REOPEN,
            );
            env
        }

        #[test]
        fn then_the_deleted_session_is_hidden_again() {
            assert!(!listed_sessions(&act()).contains(&"a".to_owned()));
        }

        #[test]
        fn then_the_taken_over_entry_stays_in_the_acting_session() {
            assert_eq!(session_of(&act(), "e2"), "s1");
        }
    }
}

/// The blocker case, where a second deleted session is also named `a`,
/// which only a database from before `session start` refused a deleted
/// session's name can hold: `a`, which holds e2, was deleted at [`OLDER`],
/// and the other `a` at [`NEWER`].
mod given_a_blocker_whose_finished_dependent_is_in_a_deleted_session_whose_name_is_shared {
    use super::*;

    const OLDER: &str = "2026-01-01T00:00:00.000Z";
    const NEWER: &str = "2026-02-01T00:00:00.000Z";

    /// e1 in s1 blocks e2 in `a`, both done, then `a` closed and deleted, and
    /// an empty session renamed to `a` after it was deleted.
    fn setup() -> Env {
        let env = with_session_a();
        env.ok(&["session", "start", "b", "--harness", "claude-code"]);
        env.ack_pending("b");
        add(&env, "s1", "blocker");
        add(&env, "a", "dependent");
        as_session(&env, "a", &["entry", "link", "e2", "--blocked-by", "e1"]);
        finish(&env, "s1", "e1");
        finish(&env, "a", "e2");
        close_and_delete_a(&env);
        env.ack_close("b");
        env.ok(&["session", "close", "b"]);
        env.ok(&[
            "session",
            "delete",
            "b",
            "--user-said",
            "Yes, delete it.",
            "--reason",
            "done with it",
        ]);
        env.sql(&format!(
            "UPDATE sessions SET deleted_at = '{OLDER}' WHERE name = 'a';
             UPDATE sessions SET name = 'a', deleted_at = '{NEWER}' WHERE name = 'b';"
        ));
        env
    }

    const REOPEN: &[&str] = &["entry", "status", "e1", "doing", "--reason", "regression"];

    #[test]
    fn when_the_shared_name_has_a_space_then_the_advised_restore_quotes_it() {
        let env = setup();
        env.sql("UPDATE sessions SET name = 'Release 0.9' WHERE name = 'a'");

        let advice = advised(&attempt(&env, REOPEN));

        assert_eq!(
            advice[0],
            format!("orcnotes session restore 'Release 0.9' --deleted-at {OLDER} --reason <text>")
        );
    }

    mod when_the_blocker_is_reopened {
        use super::*;

        fn act() -> Run {
            attempt(&setup(), REOPEN)
        }

        #[test]
        fn then_the_details_give_the_deleted_sessions_deletion_time() {
            assert_eq!(
                act().json()["error"]["details"]["deleted_sessions"],
                serde_json::json!([{"session": "a", "deleted_at": OLDER}])
            );
        }

        #[test]
        fn then_the_advised_restore_picks_the_session_by_its_deletion_time() {
            assert_eq!(
                advised(&act())[0],
                format!("orcnotes session restore a --deleted-at {OLDER} --reason <text>")
            );
        }
    }

    #[test]
    fn when_the_blocker_is_reopened_after_the_advised_restore_take_over_reopen_and_hide_then_it_succeeds()
     {
        let env = setup();
        let advice = advised(&attempt(&env, REOPEN));

        let run = after(
            &env,
            &[&advice[0], &advice[1], &advice[2], &advice[4]],
            REOPEN,
        );

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_a_child_whose_finished_parent_is_in_a_deleted_session {
    use super::*;

    /// e2 in s1 is part of e1 in `a`, both done, then `a` closed and
    /// deleted.
    fn setup() -> Env {
        let env = with_session_a();
        add(&env, "a", "parent");
        add(&env, "s1", "child");
        as_session(&env, "s1", &["entry", "link", "e2", "--part-of", "e1"]);
        finish(&env, "s1", "e2");
        finish(&env, "a", "e1");
        close_and_delete_a(&env);
        env
    }

    const REOPEN: &[&str] = &["entry", "status", "e2", "doing", "--reason", "regression"];

    mod when_the_child_is_reopened {
        use super::*;

        fn act() -> Run {
            attempt(&setup(), REOPEN)
        }

        #[test]
        fn then_it_exits_1_as_entry_has_unfinished_children() {
            assert_eq!(
                refusal(&act()),
                (1, "ENTRY_HAS_UNFINISHED_CHILDREN".to_owned())
            );
        }

        #[test]
        fn then_the_details_name_the_deleted_session() {
            assert_eq!(deleted_names(&act()), ["a"]);
        }
    }

    #[test]
    fn when_the_child_is_reopened_after_the_advised_restore_take_over_reopen_and_hide_then_it_succeeds()
     {
        let env = setup();
        let advice = advised(&attempt(&env, REOPEN));

        let run = after(
            &env,
            &[&advice[0], &advice[1], &advice[2], &advice[4]],
            REOPEN,
        );

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    mod when_the_whole_advised_sequence_has_run {
        use super::*;

        fn act() -> Env {
            let env = setup();
            let advice = advised(&attempt(&env, REOPEN));
            after(
                &env,
                &[&advice[0], &advice[1], &advice[2], &advice[4]],
                REOPEN,
            );
            env
        }

        #[test]
        fn then_the_deleted_session_is_hidden_again() {
            assert!(!listed_sessions(&act()).contains(&"a".to_owned()));
        }

        #[test]
        fn then_the_taken_over_entry_stays_in_the_acting_session() {
            assert_eq!(session_of(&act(), "e1"), "s1");
        }
    }

    #[test]
    fn when_the_child_is_reopened_after_the_advised_unlink_then_it_succeeds() {
        let env = setup();
        let advice = advised(&attempt(&env, REOPEN));

        let run = after(&env, &[&advice[3]], REOPEN);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_a_parent_whose_done_child_is_in_a_deleted_session {
    use super::*;

    /// e2 in `a` is part of e1 in s1, both done, then `a` closed and
    /// deleted.
    fn setup() -> Env {
        let env = with_session_a();
        add(&env, "s1", "parent");
        add(&env, "a", "child");
        as_session(&env, "a", &["entry", "link", "e2", "--part-of", "e1"]);
        finish(&env, "a", "e2");
        finish(&env, "s1", "e1");
        close_and_delete_a(&env);
        env
    }

    const DELETE: &[&str] = &["entry", "delete", "e1", "--reason", "cleanup"];

    mod when_the_parent_is_deleted {
        use super::*;

        fn act() -> Run {
            attempt(&setup(), DELETE)
        }

        #[test]
        fn then_it_exits_1_as_entry_has_children() {
            assert_eq!(refusal(&act()), (1, "ENTRY_HAS_CHILDREN".to_owned()));
        }

        #[test]
        fn then_the_details_name_the_deleted_session() {
            assert_eq!(deleted_names(&act()), ["a"]);
        }

        #[test]
        fn then_the_message_names_the_deleted_session() {
            let run = act();
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains("deleted session 'a'"), "{message}");
        }
    }

    #[test]
    fn when_the_parent_is_deleted_after_the_advised_restore_take_over_child_delete_and_hide_then_it_succeeds()
     {
        let env = setup();
        let advice = advised(&attempt(&env, DELETE));

        let run = after(
            &env,
            &[&advice[0], &advice[1], &advice[2], &advice[4]],
            DELETE,
        );

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_the_parent_is_deleted_after_the_advised_restore_take_over_unlink_and_hide_then_it_succeeds()
     {
        let env = setup();
        let advice = advised(&attempt(&env, DELETE));

        let run = after(
            &env,
            &[&advice[0], &advice[1], &advice[3], &advice[4]],
            DELETE,
        );

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    mod when_the_whole_advised_sequence_has_run {
        use super::*;

        fn act() -> Env {
            let env = setup();
            let advice = advised(&attempt(&env, DELETE));
            after(
                &env,
                &[&advice[0], &advice[1], &advice[3], &advice[4]],
                DELETE,
            );
            env
        }

        #[test]
        fn then_the_deleted_session_is_hidden_again() {
            assert!(!listed_sessions(&act()).contains(&"a".to_owned()));
        }

        #[test]
        fn then_the_taken_over_entry_stays_in_the_acting_session() {
            assert_eq!(session_of(&act(), "e2"), "s1");
        }
    }
}

mod given_a_parent_whose_done_child_is_in_a_live_session {
    use super::*;

    #[test]
    fn when_the_parent_is_deleted_then_the_details_name_no_deleted_session() {
        let env = Env::with_session();
        add(&env, "s1", "parent");
        add(&env, "s1", "child");
        as_session(&env, "s1", &["entry", "link", "e2", "--part-of", "e1"]);
        finish(&env, "s1", "e2");
        finish(&env, "s1", "e1");

        let run = attempt(&env, &["entry", "delete", "e1", "--reason", "cleanup"]);

        assert_eq!(
            run.json()["error"]["details"]["deleted_sessions"],
            serde_json::json!([])
        );
    }
}

/// The environment of [`Env::with_session`] with a second session, `a`,
/// whose start instructions are acknowledged.
fn with_session_a() -> Env {
    let env = Env::with_session();
    env.ok(&["session", "start", "a", "--harness", "claude-code"]);
    env.ack_pending("a");
    env
}

/// Runs a write as `session` with `--json`, requiring success.
fn as_session(env: &Env, session: &str, args: &[&str]) {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(
        run.code, 0,
        "orcnotes {all:?} failed: {}{}",
        run.stdout, run.stderr
    );
}

/// Adds an entry titled `title` to `session` in `work`/`todo`.
fn add(env: &Env, session: &str, title: &str) {
    as_session(
        env,
        session,
        &[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
}

/// Moves `id` of `session` from `todo` to `done`.
fn finish(env: &Env, session: &str, id: &str) {
    as_session(env, session, &["entry", "status", id, "doing"]);
    as_session(env, session, &["entry", "status", id, "done"]);
}

/// Closes and deletes the session `a`.
fn close_and_delete_a(env: &Env) {
    env.ack_close("a");
    env.ok(&["session", "close", "a"]);
    env.ok(&[
        "session",
        "delete",
        "a",
        "--user-said",
        "Yes, delete it.",
        "--reason",
        "done with it",
    ]);
}

/// Runs a command as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and the envelope's error code.
fn refusal(run: &Run) -> (i32, String) {
    (
        run.code,
        run.json()["error"]["code"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
    )
}

/// The names of the sessions `session list --all` shows, which leaves out
/// deleted sessions.
fn listed_sessions(env: &Env) -> Vec<String> {
    env.json(&["session", "list", "--all"])["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|session| session["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The session `id` belongs to.
fn session_of(env: &Env, id: &str) -> String {
    env.json(&["entry", "show", id])["data"]["entry"]["session"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The names in a refusal's `details.deleted_sessions`, in order.
fn deleted_names(run: &Run) -> Vec<String> {
    run.json()["error"]["details"]["deleted_sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|deleted| deleted["session"].as_str().unwrap().to_owned())
        .collect()
}

/// Each `orcnotes ...` command quoted in a refusal's message, in order.
fn advised(run: &Run) -> Vec<String> {
    let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

/// Runs each advised command from s1, requiring success, with a reason for
/// each `<text>`, `doing` for each `<status>`, `agent` for each `<owner>`,
/// and `Yes` for the user's words, then runs `args` as s1. A `session`
/// command names its session, so it runs without `--session`.
fn after(env: &Env, advice: &[&String], args: &[&str]) -> Run {
    for command in advice {
        let answered = command.replace("\"<their words>\"", "Yes");
        let words: Vec<&str> = answered
            .split_whitespace()
            .skip(1)
            .map(|word| match word {
                "<text>" => "following the advice",
                "<status>" => "doing",
                "<owner>" => "agent",
                word => word,
            })
            .collect();
        let run = if words[0] == "session" {
            let mut all = vec!["--json"];
            all.extend_from_slice(&words);
            env.run(&all)
        } else {
            attempt(env, &words)
        };
        assert_eq!(
            run.code, 0,
            "`{command}` failed: {}{}",
            run.stdout, run.stderr
        );
    }
    env.ack_pending("s1");
    attempt(env, args)
}
