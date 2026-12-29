//! The place the running command was given, its `--workspace` and
//! `--machine`, on the commands the `renamed` helpers build
//! (agent-paper-cuts FR-020, FR-021).

use orcnotes_core::place::{self, Place, Takes};
use orcnotes_core::renamed::{advised, advised_span};
use orcnotes_core::sync::scope::{self, Recorded};

mod given_a_command_told_to_read_a_workspace_of_another_machine {
    use super::*;

    fn act(template: &str, values: &[&dyn std::fmt::Display]) -> String {
        given_place(Some("repo"), Some("pc"), || advised(template, values))
    }

    #[test]
    fn when_it_advises_a_read_then_the_read_has_both_flags() {
        assert_eq!(
            act("orcnotes entry show {}", &[&"e1"]),
            "orcnotes entry show e1 --workspace repo --machine pc"
        );
    }

    #[test]
    fn when_it_advises_a_write_then_the_write_has_only_the_workspace() {
        assert_eq!(
            act("orcnotes entry touch {} --reason <text>", &[&"e1"]),
            "orcnotes entry touch e1 --reason <text> --workspace repo"
        );
    }

    #[test]
    fn when_it_advises_a_command_of_no_workspace_then_that_has_neither() {
        assert_eq!(act("orcnotes sync now", &[]), "orcnotes sync now");
    }

    #[test]
    fn when_a_name_starts_with_a_dash_then_the_flags_come_before_the_first_two_dashes() {
        assert_eq!(
            act("orcnotes entry show {}", &[&"-x"]),
            "orcnotes entry show --workspace repo --machine pc -- -x"
        );
    }

    #[test]
    fn when_the_advised_command_names_a_workspace_then_it_keeps_its_own() {
        assert_eq!(
            act("orcnotes entry list --workspace {}", &[&"other"]),
            "orcnotes entry list --workspace other --machine pc"
        );
    }

    #[test]
    fn when_the_advised_command_names_a_machine_then_it_keeps_its_own() {
        assert_eq!(
            act("orcnotes entry list --machine {}", &[&"mac"]),
            "orcnotes entry list --machine mac --workspace repo"
        );
    }

    #[test]
    fn when_a_value_only_looks_like_the_flag_then_the_flag_is_added() {
        assert_eq!(
            act("orcnotes entry touch e1 --reason {}", &[&"a --workspace b"]),
            "orcnotes entry touch e1 --reason 'a --workspace b' --workspace repo"
        );
    }

    #[test]
    fn when_the_advised_command_reads_every_machine_then_it_names_none() {
        assert_eq!(
            act("orcnotes entry list --all-machines", &[]),
            "orcnotes entry list --all-machines --workspace repo"
        );
    }

    #[test]
    fn when_the_advised_command_writes_a_file_then_the_flags_come_before_it() {
        assert_eq!(
            act("orcnotes entry show {} > <path>", &[&"e1"]),
            "orcnotes entry show e1 --workspace repo --machine pc > <path>"
        );
    }

    #[test]
    fn when_the_command_is_for_elsewhere_then_it_has_neither() {
        let built = given_place(Some("repo"), Some("pc"), || {
            place::elsewhere(|| advised_span("orcnotes entry show {}", &[&"e1"]))
        });
        assert_eq!(built, "`orcnotes entry show e1`");
    }

    #[test]
    fn when_one_was_for_elsewhere_then_the_next_has_both_again() {
        let built = given_place(Some("repo"), Some("pc"), || {
            place::elsewhere(|| ());
            advised("orcnotes entry show {}", &[&"e1"])
        });
        assert_eq!(
            built,
            "orcnotes entry show e1 --workspace repo --machine pc"
        );
    }

    // What a replay builds could be stored, by this machine or for another.
    #[test]
    fn when_it_replays_an_operation_then_the_replays_command_has_neither() {
        let at = || "2026-10-01T10:00:00.000Z".to_owned();
        let built = given_place(Some("repo"), Some("pc"), || {
            scope::replay("op".into(), at(), at(), None, Recorded::default(), || {
                Ok(advised("orcnotes entry show {}", &[&"e1"]))
            })
        });
        assert_eq!(built.unwrap(), "orcnotes entry show e1");
    }

    #[test]
    fn when_it_renamed_the_workspace_then_the_next_command_has_the_new_name() {
        let built = given_place(Some("repo"), None, || {
            place::renamed_to("new name");
            advised("orcnotes entry show {}", &[&"e1"])
        });
        assert_eq!(built, "orcnotes entry show e1 --workspace 'new name'");
    }
}

mod given_a_command_told_no_place {
    use super::*;

    #[test]
    fn when_it_advises_a_read_then_the_read_has_no_flag() {
        let built = given_place(None, None, || advised("orcnotes entry show {}", &[&"e1"]));
        assert_eq!(built, "orcnotes entry show e1");
    }

    #[test]
    fn when_it_renamed_the_workspace_then_the_next_command_has_no_flag() {
        let built = given_place(None, None, || {
            place::renamed_to("new");
            advised("orcnotes entry show {}", &[&"e1"])
        });
        assert_eq!(built, "orcnotes entry show e1");
    }
}

/// Runs `f` as the CLI runs a command given `workspace` and `machine`.
fn given_place<T>(workspace: Option<&str>, machine: Option<&str>, f: impl FnOnce() -> T) -> T {
    place::set(Some(Place {
        workspace: workspace.map(str::to_owned),
        machine: machine.map(str::to_owned),
        takes: |words| Takes {
            workspace: words[0] == "entry",
            machine: matches!(words, ["entry", "show" | "list", ..]),
        },
    }));
    let done = f();
    place::set(None);
    done
}
