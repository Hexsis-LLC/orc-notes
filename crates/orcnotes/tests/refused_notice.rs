//! A session's next command that succeeds says, once, that writes in it
//! were refused and changed nothing, so an agent that discarded a refusal's
//! output still learns of it (agent-paper-cuts FR-012, FR-013, AC-011).

mod support;

use orcnotes_core::Store;
use serde_json::Value;
use support::machines::Machine;
use support::sync_service::SyncService;
use support::{Env, Run, full_copy};

const REFUSED: [&str; 5] = ["entry", "touch", "e99", "--note", "secret words"];

mod given_a_session {
    use super::*;

    fn setup() -> Env {
        Env::with_session()
    }

    mod when_two_writes_are_refused_and_two_commands_succeed_after {
        use super::*;

        fn act() -> (Vec<String>, Vec<String>) {
            let env = setup();
            s1(&env, &["log", "add", "One.", "--entry", "e99"]);
            s1(&env, &REFUSED);
            let next = notices(&s1(&env, &["log", "add", "Two."]));
            let after = notices(&s1(&env, &["log", "add", "Three."]));
            (next, after)
        }

        #[test]
        fn then_the_first_says_how_many_were_refused_and_the_last() {
            assert_eq!(
                act().0,
                [
                    "2 writes in this session were refused and changed nothing, the last of them entry touch (ENTRY_NOT_FOUND)."
                ]
            );
        }

        #[test]
        fn then_the_second_says_nothing() {
            assert_eq!(act().1, Vec::<String>::new());
        }
    }

    #[test]
    fn when_one_write_is_refused_then_the_next_read_names_it() {
        let env = setup();
        s1(&env, &REFUSED);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            [
                "1 write in this session was refused and changed nothing: entry touch (ENTRY_NOT_FOUND)."
            ]
        );
    }

    #[test]
    fn when_a_write_is_refused_then_the_next_command_with_json_has_the_notice() {
        let env = setup();
        s1(&env, &REFUSED);
        let next = env.json(&["--session", "s1", "entry", "list"]);
        assert!(
            next["notices"]
                .to_string()
                .contains("1 write in this session was refused"),
            "{next}"
        );
    }

    #[test]
    fn when_a_write_is_refused_then_a_read_that_names_the_session_as_its_argument_says_so() {
        let env = setup();
        s1(&env, &REFUSED);
        assert!(told(&env.run(&["session", "show", "s1"])));
    }

    #[test]
    fn when_a_write_is_refused_then_a_command_that_names_no_session_says_nothing() {
        let env = setup();
        s1(&env, &REFUSED);
        assert!(!told(&env.run(&["entry", "list"])));
    }

    #[test]
    fn when_a_write_is_refused_then_a_command_in_another_session_says_nothing() {
        let env = setup();
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        s1(&env, &REFUSED);
        assert!(!told(&env.run(&["session", "show", "s2"])));
    }

    #[test]
    fn when_a_write_and_then_a_read_are_refused_then_the_next_command_that_succeeds_says_so() {
        let env = setup();
        s1(&env, &REFUSED);
        s1(&env, &["entry", "show", "e99"]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            [
                "1 write in this session was refused and changed nothing: entry touch (ENTRY_NOT_FOUND)."
            ]
        );
    }

    #[test]
    fn when_a_write_is_a_usage_error_then_the_next_command_names_it() {
        let env = setup();
        s1(&env, &["entry", "delete", "e1"]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            ["1 write in this session was refused and changed nothing: entry delete (USAGE)."]
        );
    }

    // `entry stats` may have been `entry status`, so it's still counted.
    #[test]
    fn when_a_subcommand_is_misspelt_then_the_next_command_says_a_write_was_refused() {
        let env = setup();
        s1(&env, &["entry", "stats", "e1", "done"]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            ["1 write in this session was refused and changed nothing: entry (USAGE)."]
        );
    }

    #[test]
    fn when_a_read_is_a_usage_error_then_the_next_command_says_nothing() {
        let env = setup();
        s1(&env, &["entry", "list", "--bogus"]);
        assert!(!told(&s1(&env, &["entry", "list"])));
    }

    #[test]
    fn when_a_write_is_refused_and_then_a_read_is_a_usage_error_then_the_next_command_names_only_the_write()
     {
        let env = setup();
        s1(&env, &REFUSED);
        s1(&env, &["entry", "list", "--bogus"]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            [
                "1 write in this session was refused and changed nothing: entry touch (ENTRY_NOT_FOUND)."
            ]
        );
    }

    #[test]
    fn when_an_unknown_command_is_refused_then_the_next_command_quotes_none_of_it() {
        let env = setup();
        s1(&env, &["secret-words"]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            [
                "1 write in this session was refused and changed nothing: an unknown command (USAGE)."
            ]
        );
    }

    #[test]
    fn when_a_usage_error_names_no_session_then_the_next_command_says_nothing() {
        let env = setup();
        env.run(&["entry", "delete", "e1"]);
        assert!(!told(&s1(&env, &["entry", "list"])));
    }

    #[test]
    fn when_a_write_is_refused_before_it_runs_then_the_next_command_names_it() {
        let env = setup();
        s1(&env, &["--for", "i1", "session", "check", "--reload"]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            [
                "1 write in this session was refused and changed nothing: session check (INVALID_INPUT)."
            ]
        );
    }

    // It stored its close instructions as pending, so it changed something.
    #[test]
    fn when_its_first_close_is_refused_over_a_close_instruction_then_the_next_command_says_nothing()
    {
        let env = setup();
        env.run(&["session", "close", "s1"]);
        assert!(!told(&s1(&env, &["entry", "list"])));
    }

    #[test]
    fn when_a_close_is_refused_again_over_it_then_the_next_command_says_so() {
        let env = setup();
        env.run(&["session", "close", "s1"]);
        env.run(&["session", "close", "s1"]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            [
                "1 write in this session was refused and changed nothing: session close (INSTRUCTIONS_PENDING)."
            ]
        );
    }

    #[test]
    fn when_a_write_is_refused_then_the_marker_holds_only_a_count_a_code_a_command_and_a_time() {
        let env = setup();
        s1(&env, &REFUSED);
        let marker: Value = serde_json::from_str(&markers(&env)[0]).unwrap();
        // The whole list is pinned: nothing an agent typed may join it.
        let fields: Vec<&String> = marker.as_object().unwrap().keys().collect();
        assert_eq!(fields, ["at", "code", "command", "count"]);
    }
}

mod given_a_session_of_a_renamed_workspace {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&["workspace", "rename", "renamed", "--reason", "Clearer."]);
        env
    }

    #[test]
    fn when_a_write_naming_its_former_name_is_refused_then_the_next_command_says_so() {
        let env = setup();
        env.run_with(
            &env.outside(),
            &[
                "--workspace",
                "repo",
                "--session",
                "s1",
                "log",
                "add",
                "One.",
            ],
            &[],
        );
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            [
                "1 write in this session was refused and changed nothing: log add (WORKSPACE_RENAMED)."
            ]
        );
    }

    #[test]
    fn when_a_write_naming_its_former_name_is_refused_in_its_repository_then_the_next_command_says_so()
     {
        let env = setup();
        s1(&env, &["--workspace", "repo", "log", "add", "One."]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            [
                "1 write in this session was refused and changed nothing: log add (WORKSPACE_RENAMED)."
            ]
        );
    }

    #[test]
    fn when_a_write_naming_its_former_name_is_a_usage_error_then_the_next_command_says_so() {
        let env = setup();
        s1(&env, &["--workspace", "repo", "log", "add"]);
        assert_eq!(
            notices(&s1(&env, &["entry", "list"])),
            ["1 write in this session was refused and changed nothing: log add (USAGE)."]
        );
    }
}

mod given_a_database_that_cant_keep_the_marker {
    use super::*;

    mod when_a_write_is_refused {
        use super::*;

        fn act() -> (Run, Run, Run) {
            let refused = s1(&Env::with_session(), &REFUSED);
            let env = Env::with_session();
            env.sql(
                "CREATE TRIGGER no_marker BEFORE INSERT ON sync_state
                 WHEN NEW.key LIKE 'refused_write:%'
                 BEGIN SELECT RAISE(ABORT, 'no'); END;",
            );
            let without = s1(&env, &REFUSED);
            (refused, without, s1(&env, &["entry", "list"]))
        }

        #[test]
        fn then_the_refusal_prints_and_exits_as_it_would() {
            let (with, without, _) = act();
            assert_eq!((with.code, with.stderr), (without.code, without.stderr));
        }

        #[test]
        fn then_the_next_command_says_nothing() {
            assert!(!told(&act().2));
        }
    }
}

mod given_a_marker_that_cant_be_cleared {
    use super::*;

    mod when_two_commands_succeed {
        use super::*;

        fn act() -> [Run; 2] {
            let env = Env::with_session();
            s1(&env, &REFUSED);
            env.sql(
                "CREATE TRIGGER no_clear BEFORE DELETE ON sync_state
                 BEGIN SELECT RAISE(ABORT, 'no'); END;",
            );
            [(); 2].map(|()| s1(&env, &["entry", "list"]))
        }

        #[test]
        fn then_each_exits_0() {
            assert_eq!(act().map(|run| run.code), [0, 0]);
        }

        #[test]
        fn then_each_says_a_write_was_refused() {
            assert_eq!(act().map(|run| told(&run)), [true, true]);
        }
    }
}

mod given_a_database_another_program_is_writing {
    use super::*;

    #[test]
    fn when_a_usage_error_is_refused_then_it_exits_2() {
        let env = Env::with_session();
        let mut other = Store::open(&env.data).unwrap();
        other.begin_catch_up().unwrap();
        assert_eq!(s1(&env, &["entry", "delete", "e1"]).code, 2);
    }

    #[test]
    fn when_a_read_follows_a_refused_write_then_it_exits_0_and_says_so() {
        let env = Env::with_session();
        s1(&env, &REFUSED);
        let mut other = Store::open(&env.data).unwrap();
        other.begin_catch_up().unwrap();
        let run = s1(&env, &["entry", "list"]);
        assert_eq!((run.code, told(&run)), (0, true), "{}", run.stderr);
    }
}

mod given_a_connected_machine {
    use super::*;

    mod when_a_write_is_refused_and_a_full_copy_is_recorded {
        use super::*;

        /// The operations recorded before the refusal, after it, and with
        /// the full copy, as JSON.
        fn act() -> [Vec<String>; 3] {
            let service = SyncService::start();
            let mac = Machine::working(&service, "mac");
            let before = operations(&mac.env);
            s1(&mac.env, &REFUSED);
            assert_eq!(markers(&mac.env).len(), 1);
            let after = operations(&mac.env);
            full_copy::record(&mac.env);
            [before, after, operations(&mac.env)]
        }

        #[test]
        fn then_the_refusal_records_no_operation() {
            let [before, after, _] = act();
            assert_eq!(before, after);
        }

        #[test]
        fn then_no_operation_holds_the_marker() {
            let [_, _, all] = act();
            let holding: Vec<&String> = all
                .iter()
                .filter(|operation| {
                    operation.contains("refused_write") || operation.contains("ENTRY_NOT_FOUND")
                })
                .collect();
            assert!(holding.is_empty(), "{holding:?}");
        }
    }
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The notices a run printed as text, without `notice: `.
fn notices(run: &Run) -> Vec<String> {
    run.stdout
        .lines()
        .filter_map(|line| line.strip_prefix("notice: "))
        .map(str::to_owned)
        .collect()
}

/// Whether a run says that writes were refused.
fn told(run: &Run) -> bool {
    notices(run)
        .iter()
        .any(|notice| notice.contains("in this session w") && notice.contains("refused"))
}

/// The refused-write markers `env`'s database holds.
fn markers(env: &Env) -> Vec<String> {
    let store = Store::open(&env.data).unwrap();
    store
        .connection()
        .prepare("SELECT value FROM sync_state WHERE key LIKE 'refused_write:%'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn operations(env: &Env) -> Vec<String> {
    support::recorded_operations(env)
        .iter()
        .map(|relayed| serde_json::to_string(&relayed.envelope).unwrap())
        .collect()
}
