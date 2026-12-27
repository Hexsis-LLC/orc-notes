//! Registered harnesses (ADR 0026; session-overview-harness FR-001, FR-002,
//! FR-005 to FR-008, FR-012): an agent registers a harness once, and every
//! command that takes a harness then accepts it; any other is refused with
//! advice that registers it. `session resume` needs the harness it runs in.

mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::harness;
use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::session::{self, EventKind};
use orcnotes_core::sync::scope::{self, Recorded};
use support::TestWorkspace;

/// A store with the harness `pi` registered as Pi.
fn with_pi() -> TestWorkspace {
    let mut test = TestWorkspace::new();
    test.write(|tx| harness::add(tx, "pi", "Pi"));
    test
}

/// Keeps the harness `id` as `name` from the machine `owner`, as the CLI
/// keeps other machines' registrations from their copies.
fn keep(test: &mut TestWorkspace, id: &str, name: &str, owner: &str) {
    test.write(|tx| {
        tx.execute(
            "INSERT INTO harnesses (slug, name, added_at, owner_machine) VALUES (?1, ?2, 't', ?3)",
            [id, name, owner],
        )?;
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES ('machine_name:' || ?1, 'Linux desktop')",
            [owner],
        )?;
        Ok(())
    });
}

fn ids(list: &[harness::Harness]) -> Vec<&str> {
    list.iter().map(|harness| harness.id.as_str()).collect()
}

mod given_a_store_without_registrations {
    use super::*;

    #[test]
    fn when_listed_then_only_the_built_in_harnesses_are_listed() {
        let mut test = TestWorkspace::new();

        let list = test.read(harness::list);

        assert_eq!(
            ids(&list),
            [
                "claude-code",
                "codex",
                "antigravity",
                "grok-build",
                "t3-code"
            ]
        );
    }

    #[test]
    fn when_a_built_in_harness_is_named_then_its_display_name_is_given() {
        let mut test = TestWorkspace::new();

        let name = test.read(|tx| harness::display_name(tx, "t3-code"));

        assert_eq!(name, "T3 Code");
    }

    #[test]
    fn when_antigravity_is_named_then_its_display_name_is_given() {
        let mut test = TestWorkspace::new();

        let name = test.read(|tx| harness::display_name(tx, "antigravity"));

        assert_eq!(name, "Antigravity");
    }

    #[test]
    fn when_grok_build_is_named_then_its_display_name_is_given() {
        let mut test = TestWorkspace::new();

        let name = test.read(|tx| harness::display_name(tx, "grok-build"));

        assert_eq!(name, "Grok Build");
    }

    #[test]
    fn when_an_unknown_harness_is_named_then_its_id_stands_for_its_name() {
        let mut test = TestWorkspace::new();

        let name = test.read(|tx| harness::display_name(tx, "pi"));

        assert_eq!(name, "pi");
    }

    mod when_a_harness_is_registered {
        use super::*;

        fn act() -> (TestWorkspace, harness::Harness) {
            let mut test = TestWorkspace::new();
            let added = test.write(|tx| harness::add(tx, "pi", "Pi"));
            (test, added)
        }

        #[test]
        fn then_it_is_this_machines_own() {
            let (_, added) = act();
            assert_eq!(added.machine, None);
        }

        #[test]
        fn then_it_is_not_built_in() {
            let (_, added) = act();
            assert!(!added.built_in);
        }

        #[test]
        fn then_it_is_listed_after_the_built_in_harnesses() {
            let (mut test, _) = act();
            let list = test.read(harness::list);
            assert_eq!(
                ids(&list),
                [
                    "claude-code",
                    "codex",
                    "antigravity",
                    "grok-build",
                    "t3-code",
                    "pi"
                ]
            );
        }

        #[test]
        fn then_its_display_name_is_the_one_given() {
            let (mut test, _) = act();
            let name = test.read(|tx| harness::display_name(tx, "pi"));
            assert_eq!(name, "Pi");
        }

        #[test]
        fn then_it_gets_a_global_id() {
            let (mut test, _) = act();
            let gid: Option<String> = test.read(|tx| {
                Ok(
                    tx.query_row("SELECT gid FROM harnesses WHERE slug = 'pi'", [], |row| {
                        row.get(0)
                    })?,
                )
            });
            assert!(gid.is_some());
        }
    }

    #[test]
    fn when_a_built_in_id_is_registered_then_it_is_refused_as_a_repeat() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| harness::add(tx, "codex", "Codex CLI"));

        assert_eq!((error.code, error.repeat), (ErrorCode::NoChange, true));
    }

    #[test]
    fn when_an_id_that_isnt_kebab_case_is_registered_then_it_is_refused_as_an_invalid_name() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| harness::add(tx, "Pi_Agent", "Pi"));

        assert_eq!(error.code, ErrorCode::InvalidName);
    }

    #[test]
    fn when_an_id_of_64_characters_is_registered_then_it_is_added() {
        let mut test = TestWorkspace::new();
        let id = "a".repeat(64);

        let added = test.write(|tx| harness::add(tx, &id, "Long"));

        assert_eq!(added.id, id);
    }

    #[test]
    fn when_an_id_of_65_characters_is_registered_then_it_is_refused_as_an_invalid_name() {
        let mut test = TestWorkspace::new();
        let id = "a".repeat(65);

        let error = test.write_err(|tx| harness::add(tx, &id, "Long"));

        assert_eq!(error.code, ErrorCode::InvalidName);
    }

    #[test]
    fn when_a_name_of_two_lines_is_registered_then_it_is_refused_as_invalid_input() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| harness::add(tx, "pi", "Pi\nAgent"));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_name_of_65_characters_is_registered_then_it_is_refused_as_invalid_input() {
        let mut test = TestWorkspace::new();
        let name = "P".repeat(65);

        let error = test.write_err(|tx| harness::add(tx, "pi", &name));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_name_with_a_character_the_shell_reads_in_double_quotes_is_registered_then_it_is_refused_as_invalid_input()
     {
        let mut test = TestWorkspace::new();

        let codes: Vec<ErrorCode> = ["Pi \"2\"", "Pi `2`", "Pi $2", "Pi \\2"]
            .iter()
            .map(|name| test.write_err(|tx| harness::add(tx, "pi", name)).code)
            .collect();

        assert_eq!(codes, [ErrorCode::InvalidInput; 4]);
    }

    #[test]
    fn when_an_empty_name_is_registered_then_it_is_refused_as_invalid_input() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| harness::add(tx, "pi", ""));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_new_id_is_registered_with_a_built_in_harness_name_then_it_is_refused_as_existing() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| harness::add(tx, "claude", "Claude Code"));

        assert_eq!(error.code, ErrorCode::HarnessExists);
    }

    mod when_a_session_starts_in_an_unregistered_harness {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let mut test = with_pi();
            let workspace = test.workspace.clone();
            let error = test.write_err(|tx| session::start(tx, &workspace, "s1", "pie"));
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_an_unknown_harness() {
            let (_, error) = act();
            assert_eq!(error.code, ErrorCode::HarnessUnknown);
        }

        #[test]
        fn then_its_advice_registers_the_harness() {
            let (_, error) = act();
            assert!(
                error
                    .message
                    .contains("`orcnotes harness add pie --name <display name>`"),
                "{}",
                error.message
            );
        }

        #[test]
        fn then_its_advice_says_to_check_for_a_typo() {
            let (_, error) = act();
            assert!(error.message.contains("typo"), "{}", error.message);
        }

        #[test]
        fn then_its_details_list_the_accepted_harnesses() {
            let (_, error) = act();
            assert_eq!(
                error.details.unwrap()["harnesses"],
                serde_json::json!([
                    "claude-code",
                    "codex",
                    "antigravity",
                    "grok-build",
                    "t3-code",
                    "pi"
                ])
            );
        }
    }
}

mod given_a_registered_harness {
    use super::*;

    #[test]
    fn when_registered_again_with_the_same_name_then_it_is_refused_as_a_repeat() {
        let mut test = with_pi();

        let error = test.write_err(|tx| harness::add(tx, "pi", "Pi"));

        assert_eq!((error.code, error.repeat), (ErrorCode::NoChange, true));
    }

    mod when_registered_again_with_another_name {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let mut test = with_pi();
            test.write_err(|tx| harness::add(tx, "pi", "Pi Agent"))
        }

        #[test]
        fn then_it_is_refused_as_existing() {
            assert_eq!(act().code, ErrorCode::HarnessExists);
        }

        #[test]
        fn then_the_refusal_names_the_name_it_has() {
            assert_eq!(act().details.unwrap()["name"], "Pi");
        }

        #[test]
        fn then_the_refusal_names_this_machine_as_where_it_came_from() {
            let error = act();
            assert!(error.message.contains("this machine"), "{}", error.message);
        }
    }

    mod when_another_id_is_registered_with_its_name_in_another_case {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let mut test = with_pi();
            test.write_err(|tx| harness::add(tx, "pi-agent", "PI"))
        }

        #[test]
        fn then_it_is_refused_as_existing() {
            assert_eq!(act().code, ErrorCode::HarnessExists);
        }

        #[test]
        fn then_the_refusal_names_the_harness_that_has_the_name() {
            assert_eq!(act().details.unwrap()["id"], "pi");
        }
    }

    #[test]
    fn when_a_session_starts_in_it_then_it_records_that_harness() {
        let mut test = with_pi();
        let workspace = test.workspace.clone();

        let started = test.write(|tx| session::start(tx, &workspace, "s1", "pi"));

        assert_eq!(started.harness, "pi");
    }

    #[test]
    fn when_a_session_resumes_in_it_then_it_records_that_harness() {
        let mut test = with_pi();
        let workspace = test.workspace.clone();
        test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));

        let (resumed, _) = test.write(|tx| session::resume(tx, &workspace, "s1", Some("pi")));

        assert_eq!(resumed.harness, "pi");
    }

    #[test]
    fn when_a_harness_instruction_is_added_for_it_then_it_holds_that_harness() {
        let mut test = with_pi();

        let added = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("pi"),
                None,
                Cadence::Start,
                "Read the notes",
                None,
            )
        });

        assert_eq!(added.harness.as_deref(), Some("pi"));
    }

    #[test]
    fn when_instructions_are_listed_for_it_then_it_isnt_refused() {
        let mut test = with_pi();

        let listed = test
            .test
            .store
            .read(|tx| instruction::list(tx, None, None, Some("pi"), false));

        assert!(listed.is_ok(), "{listed:?}");
    }
}

mod given_a_harness_kept_from_another_machine {
    use super::*;

    const OWNER: &str = "0193a1b2-0000-7000-8000-000000000002";

    #[test]
    fn when_a_session_starts_in_it_then_it_records_that_harness() {
        let mut test = TestWorkspace::new();
        keep(&mut test, "pi", "Pi", OWNER);
        let workspace = test.workspace.clone();

        let started = test.write(|tx| session::start(tx, &workspace, "s1", "pi"));

        assert_eq!(started.harness, "pi");
    }

    #[test]
    fn when_listed_then_it_names_the_machine_it_came_from() {
        let mut test = TestWorkspace::new();
        keep(&mut test, "pi", "Pi", OWNER);

        let list = test.read(harness::list);

        let machine = list[5].machine.clone().unwrap();
        assert_eq!(
            (machine.id.as_str(), machine.name.as_str()),
            (OWNER, "Linux desktop")
        );
    }

    #[test]
    fn when_registered_here_with_the_same_name_then_it_is_refused_as_a_repeat() {
        let mut test = TestWorkspace::new();
        keep(&mut test, "pi", "Pi", OWNER);

        let error = test.write_err(|tx| harness::add(tx, "pi", "Pi"));

        assert_eq!((error.code, error.repeat), (ErrorCode::NoChange, true));
    }

    #[test]
    fn when_registered_here_with_another_name_then_the_refusal_names_its_machine() {
        let mut test = TestWorkspace::new();
        keep(&mut test, "pi", "Pi", OWNER);

        let error = test.write_err(|tx| harness::add(tx, "pi", "Pi Agent"));

        assert!(error.message.contains("Linux desktop"), "{}", error.message);
    }

    #[test]
    fn when_another_id_is_registered_here_with_its_name_then_it_is_refused_as_existing() {
        let mut test = TestWorkspace::new();
        keep(&mut test, "pi", "Pi", OWNER);

        let error = test.write_err(|tx| harness::add(tx, "pi-agent", "Pi"));

        assert_eq!(error.code, ErrorCode::HarnessExists);
    }

    #[test]
    fn when_this_machine_also_holds_it_then_this_machines_name_is_shown() {
        let mut test = TestWorkspace::new();
        test.write(|tx| {
            tx.execute(
                "INSERT INTO harnesses (slug, name, added_at) VALUES ('pi', 'Pi here', 'u')",
                [],
            )?;
            Ok(())
        });
        keep(&mut test, "pi", "Pi there", OWNER);

        let name = test.read(|tx| harness::display_name(tx, "pi"));

        assert_eq!(name, "Pi here");
    }
}

mod given_an_open_session {
    use super::*;

    fn setup() -> (TestWorkspace, orcnotes_core::workspace::Workspace) {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        test.write(|tx| session::start(tx, &workspace, "s1", "codex"));
        (test, workspace)
    }

    mod when_it_resumes_without_a_harness {
        use super::*;

        fn act() -> (
            TestWorkspace,
            orcnotes_core::workspace::Workspace,
            orcnotes_core::Error,
        ) {
            let (mut test, workspace) = setup();
            let error = test.write_err(|tx| session::resume(tx, &workspace, "s1", None));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_needing_a_harness() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::HarnessRequired);
        }

        #[test]
        fn then_its_advice_is_the_resume_with_the_recorded_harness() {
            let (_, _, error) = act();
            assert!(
                error
                    .message
                    .contains("`orcnotes session resume s1 --harness codex`"),
                "{}",
                error.message
            );
        }

        #[test]
        fn then_its_message_names_the_harness_set() {
            let (_, _, error) = act();
            assert!(
                [
                    "claude-code",
                    "codex",
                    "antigravity",
                    "grok-build",
                    "t3-code"
                ]
                .iter()
                .all(|harness| error.message.contains(harness)),
                "{}",
                error.message
            );
        }

        #[test]
        fn then_its_details_name_the_session_its_harness_and_the_set() {
            let (_, _, error) = act();
            assert_eq!(
                error.details.unwrap(),
                serde_json::json!({
                    "session": "s1",
                    "recorded": "codex",
                    "harnesses": ["claude-code", "codex", "antigravity", "grok-build", "t3-code"],
                })
            );
        }

        #[test]
        fn then_no_resume_is_recorded() {
            let (mut test, workspace, _) = act();
            let events = test.read(|tx| {
                let found = session::find(tx, &workspace, "s1")?;
                session::recent_events(tx, &found, 50)
            });
            assert!(!events.iter().any(|event| event.kind == EventKind::Resumed));
        }
    }
}

// 0.10.0 and older let a machine register Antigravity and Grok Build, which
// later releases build in (harness-agent-skills FR-006, FR-008).
mod given_antigravity_and_grok_build_registered_by_an_older_version {
    use super::*;

    /// Both registered on this machine, each under a name of its own.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        test.write(|tx| {
            tx.execute(
                "INSERT INTO harnesses (slug, name, added_at)
                 VALUES ('antigravity', 'Gravity', 't'), ('grok-build', 'Grok Build', 't')",
                [],
            )?;
            Ok(())
        });
        test
    }

    #[test]
    fn when_harnesses_are_listed_then_each_is_listed_once() {
        let mut test = setup();

        let list = test.read(harness::list);

        assert_eq!(
            ids(&list),
            [
                "claude-code",
                "codex",
                "antigravity",
                "grok-build",
                "t3-code"
            ]
        );
    }

    #[test]
    fn when_antigravity_is_named_then_its_built_in_name_is_given() {
        let mut test = setup();

        let name = test.read(|tx| harness::display_name(tx, "antigravity"));

        assert_eq!(name, "Antigravity");
    }
}

mod given_a_replay {
    use super::*;

    fn replaying<T>(f: impl FnOnce() -> orcnotes_core::Result<T>) -> orcnotes_core::Result<T> {
        scope::replay(
            "op".to_owned(),
            "t".to_owned(),
            "t".to_owned(),
            None,
            Recorded::default(),
            f,
        )
    }

    #[test]
    fn when_it_names_a_well_formed_harness_this_machine_doesnt_hold_then_it_is_accepted() {
        let mut test = TestWorkspace::new();

        let checked = test
            .test
            .store
            .read(|tx| replaying(|| harness::check(tx, "pi")));

        assert!(checked.is_ok(), "{checked:?}");
    }

    #[test]
    fn when_it_names_a_harness_that_isnt_well_formed_then_it_is_refused_as_an_invalid_name() {
        let mut test = TestWorkspace::new();

        let error = test
            .test
            .store
            .read(|tx| replaying(|| harness::check(tx, "Pi Agent")))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidName);
    }

    /// Replays a registration that recorded one new row.
    fn replaying_one_row<T>(
        f: impl FnOnce() -> orcnotes_core::Result<T>,
    ) -> orcnotes_core::Result<T> {
        scope::replay(
            "op".to_owned(),
            "t".to_owned(),
            "t".to_owned(),
            None,
            Recorded {
                gids: vec!["0193a1b2-0000-7000-8000-0000000000d1".to_owned()],
                numbers: Vec::new(),
            },
            f,
        )
    }

    // A later release may build in a harness under a name an earlier one
    // let a machine register: the writer checked the name, so the replay
    // doesn't, or the copy would stop for good.
    #[test]
    fn when_a_harness_add_with_a_built_in_harness_s_name_is_replayed_then_it_is_accepted() {
        let mut test = TestWorkspace::new();

        let added = test
            .test
            .store
            .write(|tx| replaying_one_row(|| harness::add(tx, "claude", "Claude Code")));

        assert!(added.is_ok(), "{added:?}");
    }

    #[test]
    fn when_a_harness_add_with_another_registered_harness_s_name_is_replayed_then_it_is_accepted() {
        let mut test = with_pi();

        let added = test
            .test
            .store
            .write(|tx| replaying_one_row(|| harness::add(tx, "pi-agent", "Pi")));

        assert!(added.is_ok(), "{added:?}");
    }

    // A later release may build in an ID an earlier one let a machine
    // register: the writer registered it, so the replay writes its row with
    // the recorded gid, or the copy would stop for good (issue #217).
    mod when_a_harness_add_for_a_built_in_id_is_replayed {
        use super::*;

        fn act() -> TestWorkspace {
            let mut test = TestWorkspace::new();
            test.test
                .store
                .write(|tx| replaying_one_row(|| harness::add(tx, "t3-code", "T3 Code")))
                .expect("the replayed registration is accepted");
            test
        }

        #[test]
        fn then_its_registration_is_written_with_the_recorded_gid() {
            let mut test = act();

            let registrations = test.read(harness::own_for_others);

            assert!(
                registrations
                    .iter()
                    .any(|registration| registration.id == "t3-code"
                        && registration.gid == "0193a1b2-0000-7000-8000-0000000000d1"),
                "{registrations:?}"
            );
        }

        #[test]
        fn then_the_built_in_harness_still_answers_for_the_id() {
            let mut test = act();

            let found = test.read(|tx| harness::find(tx, "t3-code"));

            assert!(found.is_some_and(|harness| harness.built_in));
        }
    }

    #[test]
    fn when_a_session_resumes_without_a_harness_then_it_keeps_its_harness() {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        test.write(|tx| session::start(tx, &workspace, "s1", "codex"));

        let (resumed, _) =
            test.write(|tx| replaying(|| session::resume(tx, &workspace, "s1", None)));

        assert_eq!(resumed.harness, "codex");
    }
}
