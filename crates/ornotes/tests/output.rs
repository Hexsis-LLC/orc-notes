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
    fn when_it_runs_with_neither_flag_nor_variable_then_it_is_refused_as_needing_a_session() {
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

    #[test]
    fn when_it_runs_with_ornotes_session_set_then_the_write_counts_in_that_session() {
        let env = Env::with_session();
        env.run_with(
            &env.repo,
            &[
                "instructions",
                "add",
                "note",
                "--layer",
                "workspace",
                "--cadence",
                "start",
            ],
            &[("ORNOTES_SESSION", "s1")],
        );

        let sessions = env.json(&["session", "list"]);

        assert_eq!(sessions["data"]["sessions"][0]["write_count"], 1);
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
