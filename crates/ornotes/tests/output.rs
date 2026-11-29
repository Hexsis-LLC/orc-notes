mod support;

use support::Env;

mod given_a_workspace {
    use super::*;

    mod when_a_command_runs_with_json {
        use super::*;

        fn act() -> support::Run {
            Env::with_session().run(&["--json", "session", "list"])
        }

        #[test]
        fn then_stdout_is_one_success_envelope() {
            let envelope = act().json();
            assert_eq!(envelope["ok"], true);
        }

        #[test]
        fn then_the_envelope_carries_data_instructions_and_notices() {
            let envelope = act().json();
            assert!(
                envelope["data"].is_object()
                    && envelope["instructions"].is_array()
                    && envelope["notices"].is_array()
            );
        }

        #[test]
        fn then_it_exits_0() {
            assert_eq!(act().code, 0);
        }
    }

    mod when_a_refused_command_runs_with_json {
        use super::*;

        fn act() -> support::Run {
            Env::with_session().run(&["--json", "session", "resume", "missing"])
        }

        #[test]
        fn then_stdout_is_an_error_envelope_with_its_code() {
            let envelope = act().json();
            assert_eq!(
                (envelope["ok"].clone(), envelope["error"]["code"].clone()),
                (false.into(), "SESSION_NOT_FOUND".into())
            );
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }
    }

    mod when_a_refused_command_runs_as_text {
        use super::*;

        fn act() -> support::Run {
            Env::with_session().run(&["session", "resume", "missing"])
        }

        #[test]
        fn then_the_error_goes_to_standard_error() {
            assert!(act().stderr.starts_with("error: "));
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }
    }
}

mod given_a_usage_error {
    use super::*;

    mod when_it_runs_with_json {
        use super::*;

        fn act() -> support::Run {
            Env::new().run(&["--json", "no-such-command"])
        }

        #[test]
        fn then_stdout_is_an_error_envelope_with_code_usage() {
            assert_eq!(act().json()["error"]["code"], "USAGE");
        }

        #[test]
        fn then_it_exits_2() {
            assert_eq!(act().code, 2);
        }
    }

    #[test]
    fn when_it_runs_as_text_then_it_exits_2() {
        assert_eq!(Env::new().run(&["session", "start"]).code, 2);
    }
}

mod given_a_write_that_names_a_session {
    use super::*;

    #[test]
    fn when_it_runs_with_no_session_flag_then_it_is_refused_as_needing_a_session() {
        let env = Env::with_session();

        let envelope = env.json(&[
            "instructions",
            "add",
            "note",
            "--layer",
            "workspace",
            "--cadence",
            "start",
        ]);

        assert_eq!(envelope["error"]["code"], "SESSION_REQUIRED");
    }
}

mod given_ornotes_session_set_and_no_session_flag {
    use super::*;

    mod when_an_entry_is_added {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = Env::with_session();
            let run = env.run_with(
                &env.repo,
                &[
                    "--json",
                    "entry",
                    "add",
                    "Ship",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ],
                &[("ORNOTES_SESSION", "s1")],
            );
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_needing_a_session() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "SESSION_REQUIRED");
        }

        #[test]
        fn then_the_message_says_ornotes_session_was_removed() {
            let (_, run) = act();
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains("ORNOTES_SESSION was removed"), "{message}");
        }

        #[test]
        fn then_no_entry_is_written() {
            let (env, _) = act();
            let listed = env.json(&["entry", "list", "--all"]);
            assert!(listed["data"]["entries"].as_array().unwrap().is_empty());
        }
    }
}

mod given_an_open_session_s1 {
    use super::*;

    const ADD: [&str; 7] = [
        "entry",
        "add",
        "Ship",
        "--workflow",
        "work",
        "--status",
        "todo",
    ];

    #[test]
    fn when_a_session_write_runs_as_text_then_its_text_ends_with_the_session_line() {
        let env = Env::with_session();
        let mut args = vec!["--session", "s1"];
        args.extend(ADD);

        let run = env.ok(&args);

        assert!(
            run.stdout.trim_end().ends_with("Session: s1."),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_a_session_write_runs_with_json_then_the_envelope_names_the_session() {
        let env = Env::with_session();

        let envelope = env.write(&ADD);

        assert_eq!(envelope["session"], "s1");
    }

    #[test]
    fn when_a_session_write_names_the_session_in_other_case_then_the_envelope_names_it_as_stored() {
        let env = Env::with_session();
        let mut args = vec!["--json", "--session", "S1"];
        args.extend(ADD);

        let envelope = env.run(&args).json();

        assert_eq!(envelope["session"], "s1");
    }

    #[test]
    fn when_a_session_write_is_refused_by_a_rule_then_the_envelope_names_the_session() {
        let env = Env::with_session();
        env.write(&ADD);

        let envelope = env
            .run(&["--json", "--session", "s1", "entry", "status", "e1", "done"])
            .json();

        assert_eq!(
            (
                envelope["error"]["code"].clone(),
                envelope["session"].clone()
            ),
            ("TRANSITION_NOT_ALLOWED".into(), "s1".into())
        );
    }

    #[test]
    fn when_a_session_write_names_a_missing_session_then_the_envelope_names_no_session() {
        let env = Env::with_session();
        let mut args = vec!["--json", "--session", "missing"];
        args.extend(ADD);

        let envelope = env.run(&args).json();

        assert!(envelope["session"].is_null());
    }

    #[test]
    fn when_a_read_runs_with_json_then_the_envelope_names_no_session() {
        let env = Env::with_session();

        let envelope = env.json(&["--session", "s1", "entry", "list"]);

        assert!(envelope["session"].is_null());
    }

    #[test]
    fn when_a_read_runs_as_text_then_it_prints_no_session_line() {
        let env = Env::with_session();

        let run = env.ok(&["--session", "s1", "entry", "list"]);

        assert!(!run.stdout.contains("Session: "), "{}", run.stdout);
    }

    #[test]
    fn when_it_is_resumed_then_the_envelope_names_it() {
        let env = Env::with_session();

        let envelope = env.json(&["session", "resume", "s1"]);

        assert_eq!(envelope["session"], "s1");
    }

    #[test]
    fn when_it_is_resumed_as_text_then_its_text_ends_with_the_session_line() {
        let env = Env::with_session();

        let run = env.ok(&["session", "resume", "s1"]);

        assert!(
            run.stdout.trim_end().ends_with("Session: s1."),
            "{}",
            run.stdout
        );
    }
}

mod given_a_workspace_with_no_sessions {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env
    }

    #[test]
    fn when_a_session_starts_then_the_envelope_names_it() {
        let env = setup();

        let envelope = env.json(&["session", "start", "s1", "--harness", "claude-code"]);

        assert_eq!(envelope["session"], "s1");
    }

    #[test]
    fn when_a_session_starts_as_text_then_it_doesnt_mention_ornotes_session() {
        let env = setup();

        let run = env.ok(&["session", "start", "s1", "--harness", "claude-code"]);

        assert!(!run.stdout.contains("ORNOTES_SESSION"), "{}", run.stdout);
    }
}

mod given_verbose_logging {
    use super::*;

    #[test]
    fn when_a_command_runs_then_diagnostics_go_to_standard_error() {
        let env = Env::with_session();

        let run = env.run(&["--verbose", "session", "list"]);

        assert!(run.stderr.contains("database:"));
    }
}
