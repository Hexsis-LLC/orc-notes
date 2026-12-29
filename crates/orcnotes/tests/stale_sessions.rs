//! The CLI sets the workspace's idle-after rule, marks stale sessions, keeps
//! one with a reason, and refuses starting or resuming a session while
//! another is stale (spec FR-029, FR-033, FR-041, AC-047). Without a rule, 14
//! idle days apply, closed sessions count, and every way the refusal gives
//! to settle them works (prune-old-work FR-010, FR-011, AC-008).

mod support;

use orcnotes_core::clock;
use serde_json::{Value, json};
use support::sync_service::SyncService;
use support::{Env, Run, shell_words};

const FOUR_DAYS: i64 = 4 * 86_400;

/// The baseline with the sessions `old` and `fresh`, an idle-after rule of
/// 3d set in `old`, and `old` last active four days ago.
fn setup() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    for name in ["old", "fresh"] {
        env.ok(&["session", "start", name, "--harness", "claude-code"]);
        env.ack_pending(name);
    }
    env.ok(&["--session", "old", "workspace", "set", "--idle-after", "3d"]);
    age_session(&env, "old", FOUR_DAYS);
    env
}

mod given_a_workspace_with_a_session {
    use super::*;

    #[test]
    fn when_a_zero_rule_is_set_then_it_exits_1_as_invalid_input() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &["--session", "s1", "workspace", "set", "--idle-after", "0d"],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_a_rule_is_set_without_a_session_then_it_exits_1_as_session_required() {
        let env = Env::with_session();

        let run = attempt(&env, &["workspace", "set", "--idle-after", "3d"]);

        assert_eq!(refusal(&run), (1, "SESSION_REQUIRED".to_owned()));
    }

    #[test]
    fn when_neither_flag_is_given_then_it_exits_2_as_usage() {
        let env = Env::with_session();

        let run = attempt(&env, &["--session", "s1", "workspace", "set"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_a_rule_is_set_and_cleared_at_once_then_it_exits_2_as_usage() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &[
                "--session",
                "s1",
                "workspace",
                "set",
                "--idle-after",
                "3d",
                "--clear-idle-after",
            ],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_a_rule_is_set_then_the_workspace_shows_it_as_a_duration() {
        let env = Env::with_session();
        env.write(&["workspace", "set", "--idle-after", "72h"]);

        let envelope = env.json(&["workspace", "show"]);

        assert_eq!(envelope["data"]["workspace"]["idle_after"], "3d");
    }

    #[test]
    fn when_the_workspace_is_shown_then_it_says_the_default_applies() {
        let env = Env::with_session();

        let run = env.ok(&["workspace", "show"]);

        assert!(
            run.stdout
                .contains("sessions stale after 14d idle (the default)"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_workspace_is_shown_as_json_then_it_gives_the_default() {
        let env = Env::with_session();

        let envelope = env.json(&["workspace", "show"]);

        assert_eq!(
            envelope["data"]["idle_after"],
            json!({"value": "14d", "default": true})
        );
    }

    #[test]
    fn when_a_rule_is_set_then_the_workspace_shows_it_isnt_the_default() {
        let env = Env::with_session();
        env.write(&["workspace", "set", "--idle-after", "3d"]);

        let envelope = env.json(&["workspace", "show"]);

        assert_eq!(
            envelope["data"]["idle_after"],
            json!({"value": "3d", "default": false})
        );
    }
}

mod given_old_idle_past_a_three_day_rule {
    use super::*;

    mod when_a_new_session_starts {
        use super::*;

        fn act() -> (Run, Env) {
            let env = setup();
            let run = attempt(
                &env,
                &["session", "start", "new", "--harness", "claude-code"],
            );
            (run, env)
        }

        #[test]
        fn then_it_exits_1_as_stale_sessions() {
            assert_eq!(refusal(&act().0), (1, "STALE_SESSIONS".to_owned()));
        }

        #[test]
        fn then_the_refusal_lists_old() {
            assert_eq!(
                act().0.json()["error"]["details"]["sessions"][0]["name"],
                "old"
            );
        }

        #[test]
        fn then_the_refusal_leaves_out_fresh() {
            let sessions = act().0.json()["error"]["details"]["sessions"].clone();

            assert!(!names(&sessions).contains(&"fresh".to_owned()));
        }

        #[test]
        fn then_no_session_is_created() {
            let (_, env) = act();

            let all = env.json(&["session", "list", "--all"]);

            assert!(!names(&all["data"]["sessions"]).contains(&"new".to_owned()));
        }
    }

    #[test]
    fn when_a_new_session_starts_as_text_then_the_refusal_lists_old_by_name_and_idle_time() {
        let env = setup();

        let run = env.run(&["session", "start", "new", "--harness", "claude-code"]);

        assert!(
            run.stderr.contains("\n  old (open, idle 4d)\n"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_fresh_is_resumed_then_it_exits_1_as_stale_sessions() {
        let env = setup();

        let run = attempt(
            &env,
            &["session", "resume", "fresh", "--harness", "claude-code"],
        );

        assert_eq!(refusal(&run), (1, "STALE_SESSIONS".to_owned()));
    }

    #[test]
    fn when_old_itself_is_resumed_then_it_succeeds() {
        let env = setup();

        let run = attempt(
            &env,
            &["session", "resume", "old", "--harness", "claude-code"],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_the_sessions_are_listed_as_json_then_old_is_stale() {
        let env = setup();

        let envelope = env.json(&["session", "list"]);

        assert_eq!(session(&envelope, "old")["stale"], true);
    }

    #[test]
    fn when_the_sessions_are_listed_as_json_then_fresh_isnt_stale() {
        let env = setup();

        let envelope = env.json(&["session", "list"]);

        assert_eq!(session(&envelope, "fresh")["stale"], false);
    }

    #[test]
    fn when_the_sessions_are_listed_then_olds_line_is_marked_stale() {
        let env = setup();

        let run = env.ok(&["session", "list"]);

        let old = run
            .stdout
            .lines()
            .find(|line| line.starts_with("old "))
            .unwrap();
        assert!(old.ends_with("  stale"), "{old}");
    }

    #[test]
    fn when_old_is_kept_with_a_reason_then_a_new_session_starts() {
        let env = setup();
        env.ok(&["session", "keep", "old", "--reason", "parked for review"]);

        let run = attempt(
            &env,
            &["session", "start", "new", "--harness", "claude-code"],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_old_is_kept_then_its_events_show_the_reason() {
        let env = setup();
        env.ok(&["session", "keep", "old", "--reason", "parked for review"]);

        let run = env.ok(&["session", "resume", "old", "--harness", "claude-code"]);

        assert!(run.stdout.contains("kept: parked for review"));
    }

    #[test]
    fn when_old_is_closed_then_a_new_session_starts() {
        let env = setup();
        env.ack_close("old");
        env.ok(&["session", "close", "old"]);

        let run = attempt(
            &env,
            &["session", "start", "new", "--harness", "claude-code"],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_old_is_kept_with_a_blank_reason_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(&env, &["session", "keep", "old", "--reason", " "]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_fresh_is_kept_then_it_exits_1_as_no_change() {
        let env = setup();

        let run = attempt(&env, &["session", "keep", "fresh", "--reason", "why"]);

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    #[test]
    fn when_the_same_rule_is_set_then_it_exits_1_as_no_change() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "--session",
                "fresh",
                "workspace",
                "set",
                "--idle-after",
                "3d",
            ],
        );

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    #[test]
    fn when_the_rule_is_cleared_then_old_isnt_stale() {
        let env = setup();
        env.ok(&[
            "--session",
            "fresh",
            "workspace",
            "set",
            "--clear-idle-after",
        ]);

        let envelope = env.json(&["session", "list"]);

        assert_eq!(session(&envelope, "old")["stale"], false);
    }
}

/// The first command after an update that brings the default, in a workspace
/// whose sessions are all old: `lead`, open, and `api` and `Release 0.9`,
/// closed. No rule was ever set.
mod given_old_sessions_in_a_workspace_with_no_rule {
    use super::*;

    const DAY: i64 = 86_400;
    const START: [&str; 5] = ["session", "start", "new", "--harness", "claude-code"];

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        for name in ["lead", "api", "Release 0.9"] {
            env.ok(&["session", "start", name, "--harness", "claude-code"]);
            env.ack_pending(name);
        }
        for name in ["api", "Release 0.9"] {
            env.ack_close(name);
            env.ok(&["session", "close", name]);
        }
        age_session(&env, "lead", 20 * DAY);
        age_session(&env, "api", 40 * DAY);
        age_session(&env, "Release 0.9", 30 * DAY);
        env
    }

    fn starts(env: &Env) -> bool {
        env.run(&START).code == 0
    }

    #[test]
    fn when_a_session_starts_then_the_refusal_lists_each_and_every_way_to_settle_it() {
        let run = setup().run(&START);

        let (message, _) = run.stderr.split_once("REFUSED ").unwrap();
        assert_eq!(
            message,
            "error: these 3 sessions have been idle longer than 14d, the default, so no session starts or resumes until each is settled:
  api (closed, idle 40d)
  'Release 0.9' (closed, idle 30d)
  lead (open, idle 20d)
Open: close each with `orcnotes session close <name>`, or keep it with `orcnotes session keep <name>... --reason <text>`, which restarts its idle time.
Closed: ask the user whether to delete each, then run `orcnotes session delete <name> --user-said \"<their words>\" --reason <text>`. Keep the others, and any the user hasn't answered about yet, with `orcnotes session keep <name>... --reason <text>`: a kept closed session isn't listed here again unless it's reopened.
Then run the command again.
"
        );
    }

    #[test]
    fn when_a_session_starts_as_json_then_the_details_give_each_ones_state() {
        let run = attempt(&setup(), &START);

        let states: Vec<Value> = run.json()["error"]["details"]["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|session| json!([session["name"], session["state"]]))
            .collect();
        assert_eq!(
            states,
            [
                json!(["api", "closed"]),
                json!(["Release 0.9", "closed"]),
                json!(["lead", "open"]),
            ]
        );
    }

    #[test]
    fn when_only_closed_ones_are_stale_then_the_refusal_doesnt_say_to_close_any() {
        let env = setup();
        env.ok(&["session", "keep", "lead", "--reason", "Still used."]);

        let run = env.run(&START);

        assert!(!run.stderr.contains("Open:"), "{}", run.stderr);
    }

    #[test]
    fn when_only_an_open_one_is_stale_then_the_refusal_doesnt_say_to_delete_any() {
        let env = setup();
        env.ok(&[
            "session",
            "keep",
            "api",
            "Release 0.9",
            "--reason",
            "Audit.",
        ]);

        let run = env.run(&START);

        assert!(!run.stderr.contains("Closed:"), "{}", run.stderr);
    }

    #[test]
    fn when_all_are_kept_in_one_command_then_a_session_starts() {
        let env = setup();

        env.ok(&[
            "session",
            "keep",
            "lead",
            "api",
            "Release 0.9",
            "--reason",
            "The user hasn't answered yet.",
        ]);

        assert!(starts(&env));
    }

    #[test]
    fn when_the_closed_are_deleted_as_the_user_said_and_the_open_closed_then_a_session_starts() {
        let env = setup();
        for name in ["api", "Release 0.9"] {
            delete(&env, name);
        }
        env.ack_close("lead");
        env.ok(&["session", "close", "lead"]);

        assert!(starts(&env));
    }

    #[test]
    fn when_one_of_several_isnt_stale_then_none_is_kept() {
        let env = setup();
        env.ok(&["session", "keep", "lead", "--reason", "Still used."]);

        let run = attempt(
            &env,
            &["session", "keep", "api", "lead", "--reason", "Audit."],
        );

        assert_eq!(
            (refusal(&run).1.as_str(), listed_stale(&env)),
            (
                "NO_CHANGE",
                vec!["Release 0.9".to_owned(), "api".to_owned()]
            )
        );
    }

    mod when_one_is_named_twice_in_a_keep {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(
                &env,
                &[
                    "session", "keep", "api", "lead", "api", "--reason", "Audit.",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_invalid_input() {
            assert_eq!(refusal(&act().1), (1, "INVALID_INPUT".to_owned()));
        }

        #[test]
        fn then_the_refusal_names_it() {
            let error = &act().1.json()["error"];
            assert_eq!(
                (&error["message"], &error["details"]["session"]),
                (
                    &"the session 'api' is named twice; name each session once".into(),
                    &"api".into()
                )
            );
        }

        #[test]
        fn then_none_is_kept() {
            assert_eq!(listed_stale(&act().0), ["Release 0.9", "api", "lead"]);
        }
    }

    #[test]
    fn when_several_are_kept_then_the_output_has_a_line_for_each() {
        let env = setup();

        let run = env.ok(&["session", "keep", "lead", "api", "--reason", "Audit."]);

        assert_eq!(
            run.stdout,
            "Kept the session lead: it is no longer stale, and its idle clock restarts now.
Kept the closed session api: it isn't stale again unless it's reopened.
"
        );
    }

    #[test]
    fn when_the_open_one_is_kept_then_the_session_list_says_why() {
        let env = setup();
        env.ok(&["session", "keep", "lead", "--reason", "Still used."]);

        let run = env.ok(&["session", "list"]);

        let lead = run.stdout.lines().find(|line| line.starts_with("lead "));
        assert!(
            lead.unwrap().ends_with("  kept: Still used."),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_a_closed_one_is_kept_then_the_session_list_says_why() {
        let env = setup();
        env.ok(&["session", "keep", "api", "--reason", "For the audit."]);

        let run = env.ok(&["session", "list", "--all"]);

        let api = run.stdout.lines().find(|line| line.starts_with("api "));
        assert!(
            api.unwrap().ends_with("  kept: For the audit."),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_sessions_are_listed_then_every_one_is_still_there() {
        let env = setup();
        env.run(&START);

        let envelope = env.json(&["session", "list", "--all"]);

        assert_eq!(names(&envelope["data"]["sessions"]).len(), 3);
    }

    #[test]
    fn when_an_open_checkpoint_holds_the_open_one_then_it_is_still_kept() {
        let env = setup();
        env.ok(&["--session", "lead", "checkpoint", "run"]);

        let run = env.run(&["session", "keep", "lead", "--reason", "Still used."]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }

    /// Deletes the closed session `name` with the refusal's command.
    fn delete(env: &Env, name: &str) {
        env.ok(&[
            "session",
            "delete",
            name,
            "--user-said",
            "Yes, delete the old ones.",
            "--reason",
            "Obsolete.",
        ]);
    }

    fn listed_stale(env: &Env) -> Vec<String> {
        let envelope = env.json(&["session", "list", "--all"]);
        let mut stale: Vec<String> = envelope["data"]["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|session| session["stale"] == true)
            .map(|session| session["name"].as_str().unwrap().to_owned())
            .collect();
        stale.sort();
        stale
    }
}

/// The box reads the mac's sessions from its copy. Only the mac knows which
/// of them it kept without recording it, so the box marks none of those that
/// it could have.
mod given_a_copy_of_a_machine_whose_session_is_idle_for_15_days {
    use super::*;

    /// Whether the box marks the mac's session `old` stale, once `prepare`
    /// ran on the mac.
    fn marked_stale(prepare: impl FnOnce(&Env)) -> Value {
        let service = SyncService::start();
        let mac = Env::with_session();
        mac.ok(&["session", "start", "old", "--harness", "claude-code"]);
        mac.ack_pending("old");
        prepare(&mac);
        age_session(&mac, "old", 15 * 86_400);
        connect(&mac, &service, "mac");
        let bx = Env::new();
        connect(&bx, &service, "box");
        mac.ok(&["sync", "now"]);
        bx.ok(&["sync", "now"]);

        let envelope = bx.json(&[
            "session",
            "list",
            "--all",
            "--machine",
            "mac",
            "--workspace",
            "repo",
        ]);
        session(&envelope, "old")["stale"].clone()
    }

    fn connect(env: &Env, service: &SyncService, name: &str) {
        let (_, token) = service.add_machine(name);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
    }

    fn close(mac: &Env) {
        mac.ack_close("old");
        mac.ok(&["session", "close", "old"]);
    }

    fn set_rule(mac: &Env) {
        mac.ok(&["--session", "s1", "workspace", "set", "--idle-after", "3d"]);
    }

    #[test]
    fn when_it_is_closed_then_it_isnt_marked_stale() {
        assert_eq!(marked_stale(close), false);
    }

    #[test]
    fn when_it_is_closed_under_a_rule_then_it_isnt_marked_stale() {
        let stale = marked_stale(|mac| {
            close(mac);
            set_rule(mac);
        });
        assert_eq!(stale, false);
    }

    #[test]
    fn when_it_is_open_without_a_rule_then_it_isnt_marked_stale() {
        assert_eq!(marked_stale(|_| ()), false);
    }

    #[test]
    fn when_it_is_open_under_a_rule_then_it_is_marked_stale() {
        assert_eq!(marked_stale(set_rule), true);
    }
}

/// A name that starts with `-` reads as a flag, so the commands that take it
/// need their `--` (agent-paper-cuts FR-023, AC-067).
mod given_an_open_and_a_closed_stale_session_whose_names_start_with_a_dash {
    use super::*;

    const OPEN: &str = "-Release";
    const CLOSED: &str = "-Old";

    fn setup() -> Env {
        let mut env = Env::new();
        env.settle_first_checkpoints = false;
        env.ok(&["init"]);
        for name in [OPEN, CLOSED] {
            env.ok(&["session", "start", "--harness", "claude-code", "--", name]);
            env.settle_first_checkpoint(name);
        }
        // No instruction holds a close.
        env.sql(
            "UPDATE instructions SET removed_at = '2026-01-01T00:00:00Z', removed_reason = 'x';
             DELETE FROM pending_instructions;",
        );
        env.ok(&["session", "close", "--", CLOSED]);
        for name in [OPEN, CLOSED] {
            age_session(&env, name, 20 * 86_400);
        }
        env
    }

    /// The commands the refusal of a new session prints, but for that one's
    /// own.
    fn printed(env: &Env) -> Vec<String> {
        let start = ["session", "start", "new", "--harness", "claude-code"];
        let stderr = env.run(&start).stderr;
        assert!(stderr.ends_with("REFUSED STALE_SESSIONS: nothing was changed.\n"));
        let quoted = stderr.split('`').skip(1).step_by(2);
        let commands = quoted.filter(|quoted| quoted.starts_with("orcnotes "));
        commands.map(str::to_owned).collect()
    }

    #[test]
    fn when_a_session_starts_then_the_refusal_prints_the_ways_to_keep_close_and_delete_with_their_dashes()
     {
        assert_eq!(
            printed(&setup()),
            [
                "orcnotes session close -- <name>",
                "orcnotes session keep --reason <text> -- <name>...",
                "orcnotes session delete --user-said \"<their words>\" --reason <text> -- <name>",
                "orcnotes session keep --reason <text> -- <name>...",
            ]
        );
    }

    #[test]
    fn when_each_command_is_run_with_the_names_filled_in_then_it_succeeds() {
        for command in printed(&setup()) {
            let env = setup();
            let name = if command.contains(" delete ") {
                CLOSED
            } else {
                OPEN
            };
            let command = command
                .replace("<name>...", &format!("{OPEN} {CLOSED}"))
                .replace("<name>", name)
                .replace("\"<their words>\"", "'Delete it.'");
            let words = shell_words(&command);
            let args: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
            let run = env.run(&args);
            assert_eq!(run.code, 0, "{command}: {}", run.stderr);
        }
    }
}

/// Sets the session `name`'s last activity to `seconds` ago.
fn age_session(env: &Env, name: &str, seconds: i64) {
    env.sql(&format!(
        "UPDATE sessions SET last_activity_at = '{}' WHERE name = '{name}'",
        clock::seconds_ago(seconds)
    ));
}

/// Runs a command with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json"];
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

/// The names in a JSON list of sessions.
fn names(sessions: &Value) -> Vec<String> {
    sessions
        .as_array()
        .unwrap()
        .iter()
        .map(|found| found["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The session `name` of a `session list` envelope.
fn session(envelope: &Value, name: &str) -> Value {
    envelope["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == name)
        .unwrap_or_else(|| panic!("no session {name} in {envelope}"))
        .clone()
}
