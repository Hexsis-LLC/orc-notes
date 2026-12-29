mod support;

use support::{Env, instruction_texts, internal_fields_in};

const START_INSTRUCTION: &str = "Record every commitment as an entry before you act on it: work, a question you owe the user, or something to check, test, research, or prototype.";

mod given_a_repository_without_a_workspace {
    use super::*;

    mod when_sessions_are_listed {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = Env::new();
            let run = env.run(&["--json", "session", "list"]);
            (env, run)
        }

        fn message(run: &support::Run) -> String {
            run.json()["error"]["message"].as_str().unwrap().to_owned()
        }

        #[test]
        fn then_it_exits_1_as_workspace_not_initialised() {
            let (_, run) = act();
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, "WORKSPACE_NOT_INITIALISED".into())
            );
        }

        #[test]
        fn then_the_message_says_there_is_no_workspace_yet() {
            let (_, run) = act();
            let message = message(&run);
            assert!(message.contains("no Orc Notes workspace yet"), "{message}");
        }

        #[test]
        fn then_the_message_names_the_repository() {
            let (env, run) = act();
            let message = message(&run);
            let root = orcnotes_core::detect::canonical(&env.repo)
                .unwrap()
                .display()
                .to_string();
            assert!(message.contains(&root), "{message}");
        }

        #[test]
        fn then_the_message_says_to_run_init() {
            let (_, run) = act();
            let message = message(&run);
            assert!(message.contains("`orcnotes init`"), "{message}");
        }
    }
}

mod given_an_initialised_workspace {
    use super::*;

    mod when_a_session_starts {
        use super::*;

        fn act() -> serde_json::Value {
            let env = Env::new();
            env.ok(&["init"]);
            env.json(&["session", "start", "s1", "--harness", "claude-code"])
        }

        #[test]
        fn then_it_records_its_harness() {
            assert_eq!(act()["data"]["session"]["harness"], "claude-code");
        }

        #[test]
        fn then_the_start_instructions_are_due() {
            assert!(instruction_texts(&act()).contains(&START_INSTRUCTION.to_owned()));
        }
    }

    /// The line that says what to pass on every write, after starting `name`.
    fn passed(name: &str) -> String {
        let mut env = Env::new();
        env.settle_first_checkpoints = false;
        env.ok(&["init"]);
        let start = ["session", "start", "--harness", "claude-code", "--", name];
        let text = env.ok(&start).stdout;
        text.lines().nth(1).unwrap().to_owned()
    }

    #[test]
    fn when_a_session_with_a_plain_name_starts_then_it_says_which_flag_to_pass() {
        assert_eq!(passed("demo"), "Pass --session demo on every write.");
    }

    #[test]
    fn when_a_session_whose_name_needs_quoting_starts_then_the_flag_to_pass_quotes_it() {
        assert_eq!(
            passed("-Release 0.9"),
            "Pass --session='-Release 0.9' on every write."
        );
    }
}

// The resume summary's recent versions use the same plain words as `changes`
// (issue #16).
mod given_a_session_with_an_entry_moved_to_doing {
    use super::*;

    mod when_it_is_resumed_in_text_mode {
        use super::*;

        fn act() -> String {
            let env = Env::with_session();
            env.write(&[
                "entry",
                "add",
                "first",
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);
            env.write(&["entry", "status", "e1", "doing"]);
            env.ok(&["session", "resume", "s1", "--harness", "claude-code"])
                .stdout
        }

        #[test]
        fn then_the_recent_status_change_names_the_new_status() {
            let text = act();
            assert!(
                recent_versions(&text).contains("e1 v2  first  status now doing"),
                "{text}"
            );
        }

        #[test]
        fn then_the_recent_versions_name_no_internal_field() {
            let text = act();
            assert_eq!(
                internal_fields_in(recent_versions(&text)),
                Vec::<&str>::new(),
                "{text}"
            );
        }
    }
}

mod given_a_started_session {
    use super::*;

    mod when_it_is_resumed_holding_an_unfinished_entry_and_a_fog_item {
        use super::*;

        fn act() -> serde_json::Value {
            let env = Env::with_session();
            env.write(&[
                "entry",
                "add",
                "Unfinished",
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);
            env.write(&["fog", "add", "Unknown"]);
            env.json(&["session", "resume", "s1", "--harness", "claude-code"])
        }

        fn ids(envelope: &serde_json::Value, list: &str, key: &str) -> Vec<String> {
            envelope["data"][list]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item[key].as_str().unwrap().to_owned())
                .collect()
        }

        #[test]
        fn then_the_start_instructions_are_due() {
            assert!(instruction_texts(&act()).contains(&START_INSTRUCTION.to_owned()));
        }

        #[test]
        fn then_its_unfinished_entries_include_the_entry() {
            assert!(ids(&act(), "unfinished", "id").contains(&"e1".to_owned()));
        }

        #[test]
        fn then_its_fog_includes_the_fog_item() {
            assert!(ids(&act(), "fog", "id").contains(&"f1".to_owned()));
        }

        #[test]
        fn then_its_recent_versions_include_the_entrys_version() {
            assert!(ids(&act(), "recent", "entry").contains(&"e1".to_owned()));
        }
    }

    #[test]
    fn when_it_is_resumed_in_another_harness_then_it_records_that_harness() {
        let env = Env::with_session();

        let envelope = env.json(&["session", "resume", "s1", "--harness", "codex"]);

        assert_eq!(envelope["data"]["session"]["harness"], "codex");
    }

    #[test]
    fn when_a_session_with_its_name_starts_then_it_exits_1_as_existing() {
        let env = Env::with_session();

        let run = env.run(&["--json", "session", "start", "s1", "--harness", "codex"]);

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "SESSION_EXISTS".into())
        );
    }

    mod when_it_is_closed {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = Env::with_session();
            env.ack_close("s1");
            let envelope = env.json(&["session", "close", "s1"]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_closed() {
            let (_, envelope) = act();
            assert_eq!(envelope["data"]["session"]["state"], "closed");
        }

        #[test]
        fn then_no_instruction_is_printed() {
            let (_, envelope) = act();
            assert!(instruction_texts(&envelope).is_empty());
        }

        #[test]
        fn then_it_is_left_out_of_the_open_sessions() {
            let (env, _) = act();
            assert!(
                env.json(&["session", "list"])["data"]["sessions"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
        }

        #[test]
        fn then_resuming_it_exits_1_as_closed() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["session", "resume", "s1", "--harness", "claude-code"])["error"]["code"],
                "SESSION_CLOSED"
            );
        }

        #[test]
        fn then_it_can_be_reopened() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["session", "reopen", "s1", "--reason", "tidying up"])["data"]["session"]
                    ["state"],
                "open"
            );
        }
    }

    mod when_it_is_closed_deleted_and_restored {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = Env::with_session();
            env.ack_close("s1");
            env.ok(&["session", "close", "s1"]);
            env.ok(&[
                "session",
                "delete",
                "s1",
                "--user-said",
                "Yes, delete it.",
                "--reason",
                "tidying up",
            ]);
            let listed = env.json(&["session", "list", "--all"]);
            (env, listed)
        }

        #[test]
        fn then_deleting_it_hides_it_from_every_list() {
            let (_, listed) = act();
            assert!(listed["data"]["sessions"].as_array().unwrap().is_empty());
        }

        #[test]
        fn then_restoring_it_brings_it_back() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["session", "restore", "s1", "--reason", "tidying up"])["data"]["session"]
                    ["state"],
                "closed"
            );
        }
    }

    #[test]
    fn when_it_is_deleted_while_open_then_it_exits_1() {
        let env = Env::with_session();

        assert_eq!(
            env.run(&[
                "session",
                "delete",
                "s1",
                "--user-said",
                "Yes, delete it.",
                "--reason",
                "tidying up"
            ])
            .code,
            1
        );
    }
}

mod given_a_deleted_session_a1 {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "a1", "--harness", "claude-code"]);
        env.ack_pending("a1");
        env.ack_close("a1");
        env.ok(&["session", "close", "a1"]);
        env.ok(&[
            "session",
            "delete",
            "a1",
            "--user-said",
            "Yes, delete it.",
            "--reason",
            "tidying up",
        ]);
        env
    }

    mod when_a_session_starts_as_a1_in_another_case {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let refused = env.json(&["session", "start", "A1", "--harness", "codex"]);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_as_existing() {
            let (_, refused) = act();
            assert_eq!(refused["error"]["code"], "SESSION_EXISTS");
        }

        #[test]
        fn then_the_refusal_names_a1() {
            let (_, refused) = act();
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(message.contains("'a1'"), "{message}");
        }

        #[test]
        fn then_restoring_a1_as_the_refusal_says_brings_it_back() {
            let (env, refused) = act();
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(
                message.contains("orcnotes session restore a1 --reason <text>"),
                "{message}"
            );
            let restored = env.json(&["session", "restore", "a1", "--reason", "back"]);
            assert_eq!(restored["data"]["session"]["name"], "a1");
        }
    }
}

/// Two deleted sessions named `a1`, which only a database from before
/// `session start` refused a deleted session's name can hold: the older in
/// `codex`, deleted at [`OLDER`], and the newer in `claude-code`, deleted at
/// [`NEWER`].
mod given_two_deleted_sessions_named_a1 {
    use super::*;

    const OLDER: &str = "2026-01-01T00:00:00.000Z";
    const NEWER: &str = "2026-02-01T00:00:00.000Z";

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "a1", "--harness", "codex"]);
        env.ok(&["session", "start", "b1", "--harness", "claude-code"]);
        env.sql(&format!(
            "UPDATE sessions SET closed_at = '{OLDER}', deleted_at = '{OLDER}' WHERE name = 'a1';
             UPDATE sessions SET name = 'a1', closed_at = '{NEWER}', deleted_at = '{NEWER}' WHERE name = 'b1';"
        ));
        env
    }

    mod when_a_session_starts_as_a1 {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let refused = env.json(&["session", "start", "a1", "--harness", "codex"]);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_as_existing() {
            let (_, refused) = act();
            assert_eq!(refused["error"]["code"], "SESSION_EXISTS");
        }

        #[test]
        fn then_the_refusal_lists_both_deletion_times_oldest_first() {
            let (_, refused) = act();
            assert_eq!(
                listed(&refused, "deleted_sessions", "deleted_at"),
                [OLDER, NEWER]
            );
        }

        #[test]
        fn then_restoring_the_older_as_the_refusal_says_brings_it_back() {
            let (env, refused) = act();
            let advice = advised_restore(&refused, OLDER);

            let restored = env.json(&advice.iter().map(String::as_str).collect::<Vec<_>>());

            assert_eq!(restored["data"]["session"]["harness"], "codex");
        }
    }

    mod when_a1_is_restored {
        use super::*;

        fn act() -> serde_json::Value {
            setup().json(&["session", "restore", "a1", "--reason", "back"])
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act()["error"]["code"], "INVALID_INPUT");
        }

        #[test]
        fn then_the_refusal_lists_both_deletion_times() {
            let times = deletion_times(&act());
            assert!(
                times.contains(&OLDER.to_owned()) && times.contains(&NEWER.to_owned()),
                "{times:?}"
            );
        }
    }

    #[test]
    fn when_a1_is_restored_with_the_older_deletion_time_then_the_older_is_restored() {
        let env = setup();

        let restored = env.json(&[
            "session",
            "restore",
            "a1",
            "--deleted-at",
            OLDER,
            "--reason",
            "back",
        ]);

        assert_eq!(restored["data"]["session"]["harness"], "codex");
    }

    #[test]
    fn when_a1_is_restored_with_a_deletion_time_that_matches_neither_then_it_is_refused_as_not_found()
     {
        let env = setup();

        let refused = env.json(&[
            "session",
            "restore",
            "a1",
            "--deleted-at",
            "2026-03-01T00:00:00.000Z",
            "--reason",
            "back",
        ]);

        assert_eq!(refused["error"]["code"], "SESSION_NOT_FOUND");
    }

    #[test]
    fn when_each_is_restored_in_turn_as_the_refusals_say_then_the_newer_is_restored_last() {
        let env = setup();
        let refused = env.json(&["session", "restore", "a1", "--reason", "back"]);
        assert!(deletion_times(&refused).contains(&OLDER.to_owned()));
        env.ok(&[
            "session",
            "restore",
            "a1",
            "--deleted-at",
            OLDER,
            "--reason",
            "back",
        ]);
        let refused = env.json(&[
            "session",
            "restore",
            "a1",
            "--deleted-at",
            NEWER,
            "--reason",
            "back",
        ]);
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(
                "orcnotes session delete a1 --user-said \"<their words>\" --reason <text>"
            ),
            "{message}"
        );
        env.ok(&[
            "session",
            "delete",
            "a1",
            "--user-said",
            "Yes, delete it.",
            "--reason",
            "swap",
        ]);

        let restored = env.json(&[
            "session",
            "restore",
            "a1",
            "--deleted-at",
            NEWER,
            "--reason",
            "back",
        ]);

        assert_eq!(restored["data"]["session"]["harness"], "claude-code");
    }
}

/// Three deleted sessions whose names match `a1` ignoring case, which only a
/// database from before `session start` refused a deleted session's name can
/// hold: `a1` in `codex`, deleted at [`OLDER`], `a1` in `claude-code`, deleted
/// at [`NEWER`], and `A1` in `t3-code`, deleted at [`NEWEST`].
mod given_deleted_sessions_named_a1_in_two_cases {
    use super::*;

    const OLDER: &str = "2026-01-01T00:00:00.000Z";
    const NEWER: &str = "2026-02-01T00:00:00.000Z";
    const NEWEST: &str = "2026-03-01T00:00:00.000Z";

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "a1", "--harness", "codex"]);
        env.ok(&["session", "start", "b1", "--harness", "claude-code"]);
        env.ok(&["session", "start", "c1", "--harness", "t3-code"]);
        env.sql(&format!(
            "UPDATE sessions SET closed_at = '{OLDER}', deleted_at = '{OLDER}' WHERE name = 'a1';
             UPDATE sessions SET name = 'a1', closed_at = '{NEWER}', deleted_at = '{NEWER}' WHERE name = 'b1';
             UPDATE sessions SET name = 'A1', closed_at = '{NEWEST}', deleted_at = '{NEWEST}' WHERE name = 'c1';"
        ));
        env
    }

    mod when_a_session_starts_as_a1 {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let refused = env.json(&["session", "start", "a1", "--harness", "codex"]);
            (env, refused)
        }

        #[test]
        fn then_the_refusal_lists_all_three_deletion_times_oldest_first() {
            let (_, refused) = act();
            assert_eq!(
                listed(&refused, "deleted_sessions", "deleted_at"),
                [OLDER, NEWER, NEWEST]
            );
        }

        #[test]
        fn then_each_listed_session_has_its_stored_name() {
            let (_, refused) = act();
            assert_eq!(
                listed(&refused, "deleted_sessions", "session"),
                ["a1", "a1", "A1"]
            );
        }

        #[test]
        fn then_restoring_the_newer_a1_as_the_refusal_says_brings_it_back() {
            let (env, refused) = act();
            let advice = advised_restore(&refused, NEWER);

            let restored = env.json(&advice.iter().map(String::as_str).collect::<Vec<_>>());

            assert_eq!(restored["data"]["session"]["harness"], "claude-code");
        }

        #[test]
        fn then_restoring_the_upper_case_a1_as_the_refusal_says_brings_it_back() {
            let (env, refused) = act();
            let advice = advised_restore(&refused, NEWEST);

            let restored = env.json(&advice.iter().map(String::as_str).collect::<Vec<_>>());

            assert_eq!(restored["data"]["session"]["harness"], "t3-code");
        }
    }
}

/// Three deleted sessions named `t`: two deleted in the same millisecond,
/// [`TIED`], in `codex` and `claude-code`, and one in `t3-code` deleted at
/// [`LATER`].
mod given_three_deleted_sessions_named_t_two_with_one_deletion_time {
    use super::*;

    const TIED: &str = "2026-01-01T00:00:00.000Z";
    const LATER: &str = "2026-02-01T00:00:00.000Z";

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "t", "--harness", "codex"]);
        env.ok(&["session", "start", "u", "--harness", "claude-code"]);
        env.ok(&["session", "start", "v", "--harness", "t3-code"]);
        env.sql(&format!(
            "UPDATE sessions SET name = 't', closed_at = '{TIED}', deleted_at = '{TIED}'
               WHERE name IN ('t', 'u');
             UPDATE sessions SET name = 't', closed_at = '{LATER}', deleted_at = '{LATER}'
               WHERE name = 'v';"
        ));
        env
    }

    mod when_a_session_starts_as_t {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let refused = env.json(&["session", "start", "t", "--harness", "codex"]);
            (env, refused)
        }

        #[test]
        fn then_the_refusal_quotes_no_restore_for_the_tied_time() {
            let (_, refused) = act();
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(
                !message.contains(&format!("--deleted-at {TIED} ")),
                "{message}"
            );
        }

        #[test]
        fn then_the_refusal_says_restoring_a_tied_session_needs_the_user() {
            let (_, refused) = act();
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(
                message.contains(&format!(
                    "2 of them, named 't', were deleted at {TIED} together"
                )) && message.contains("needs the user"),
                "{message}"
            );
        }

        #[test]
        fn then_restoring_the_later_as_the_refusal_says_brings_it_back() {
            let (env, refused) = act();
            let advice = advised_restore(&refused, LATER);

            let restored = env.json(&advice.iter().map(String::as_str).collect::<Vec<_>>());

            assert_eq!(restored["data"]["session"]["harness"], "t3-code");
        }
    }
}

/// Two deleted sessions named `t` that were deleted in the same millisecond,
/// [`TIED`]: one in `codex` and one in `claude-code`.
mod given_two_deleted_sessions_named_t_with_one_deletion_time {
    use super::*;

    const TIED: &str = "2026-01-01T00:00:00.000Z";

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "t", "--harness", "codex"]);
        env.ok(&["session", "start", "u", "--harness", "claude-code"]);
        env.sql(&format!(
            "UPDATE sessions SET name = 't', closed_at = '{TIED}', deleted_at = '{TIED}'
               WHERE name IN ('t', 'u');"
        ));
        env
    }

    mod when_t_is_restored_with_that_deletion_time {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let refused = env.json(&[
                "session",
                "restore",
                "t",
                "--deleted-at",
                TIED,
                "--reason",
                "back",
            ]);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            let (_, refused) = act();
            assert_eq!(refused["error"]["code"], "INVALID_INPUT");
        }

        #[test]
        fn then_the_refusal_lists_both_sessions_by_harness() {
            let (_, refused) = act();
            assert_eq!(
                listed(&refused, "tied_sessions", "harness"),
                ["codex", "claude-code"]
            );
        }

        #[test]
        fn then_the_refusal_says_it_needs_the_user() {
            let (_, refused) = act();
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(message.contains("needs the user"), "{message}");
        }

        #[test]
        fn then_neither_session_is_restored() {
            let (env, _) = act();
            let sessions = env.json(&["session", "list", "--all"]);
            let names: Vec<&str> = sessions["data"]["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|session| session["name"].as_str().unwrap())
                .collect();
            assert!(!names.contains(&"t"), "{names:?}");
        }
    }
}

/// The deletion times a refused restore lists in `details.deleted`.
fn deletion_times(refused: &serde_json::Value) -> Vec<String> {
    refused["error"]["details"]["deleted"]
        .as_array()
        .unwrap_or_else(|| panic!("no deleted sessions listed: {refused}"))
        .iter()
        .map(|deleted| deleted["deleted_at"].as_str().unwrap().to_owned())
        .collect()
}

/// The arguments of the one `orcnotes session restore` command a refusal's
/// message quotes for the session deleted at `deleted_at`, with a reason for
/// `<text>`.
fn advised_restore(refused: &serde_json::Value, deleted_at: &str) -> Vec<String> {
    let message = refused["error"]["message"].as_str().unwrap();
    let restores: Vec<&str> = message
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| {
            quoted.starts_with("orcnotes session restore ")
                && quoted.contains(&format!("--deleted-at {deleted_at} "))
        })
        .collect();
    assert_eq!(restores.len(), 1, "{message}");
    restores[0]
        .split_whitespace()
        .skip(1)
        .map(|word| match word {
            "<text>" => "following the advice".to_owned(),
            word => word.to_owned(),
        })
        .collect()
}

/// The items of a refusal's `details.<key>` list, each reduced to `field`.
fn listed(refused: &serde_json::Value, key: &str, field: &str) -> Vec<String> {
    refused["error"]["details"][key]
        .as_array()
        .unwrap_or_else(|| panic!("no {key} listed: {refused}"))
        .iter()
        .map(|item| item[field].as_str().unwrap().to_owned())
        .collect()
}

/// The "Recent versions" section of a resume summary.
fn recent_versions(summary: &str) -> &str {
    let start = summary
        .find("Recent versions")
        .unwrap_or_else(|| panic!("no recent versions in:\n{summary}"));
    &summary[start..]
}
