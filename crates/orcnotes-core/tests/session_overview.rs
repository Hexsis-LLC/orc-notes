//! A session's Overview, the read behind the app's Overview tab (the track
//! `session-overview-harness`, FR-017 to FR-022).

mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::instruction::{self, Cadence, Instruction, Layer};
use orcnotes_core::session;
use orcnotes_core::session_overview::{self, CheckView, SessionOverview};
use support::{TestWorkspace, close_session, start_session};

fn read(test: &mut TestWorkspace, name: &str) -> SessionOverview {
    let workspace = test.workspace.clone();
    test.read(|tx| session_overview::read(tx, &workspace, name))
}

fn ids(instructions: &[session_overview::OverviewInstruction]) -> Vec<String> {
    instructions
        .iter()
        .map(|i| i.instruction.id.clone())
        .collect()
}

fn add(test: &mut TestWorkspace, layer: Layer, harness: Option<&str>, text: &str) -> Instruction {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        instruction::add_scoped(
            tx,
            layer,
            harness,
            None,
            (layer == Layer::Workspace).then_some(&workspace),
            Cadence::Start,
            text,
            None,
        )
    })
}

fn resume_in(test: &mut TestWorkspace, name: &str, harness: &str) {
    let workspace = test.workspace.clone();
    test.write(|tx| session::resume(tx, &workspace, name, Some(harness)));
}

fn ack_all(test: &mut TestWorkspace, name: &str) {
    support::ack_all(test, name);
}

mod given_a_session_that_moved_from_claude_code_to_t3_code {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "lead");
        resume_in(&mut test, "lead", "t3-code");
        test
    }

    #[test]
    fn when_its_overview_is_read_then_its_harness_is_t3_code() {
        let mut test = setup();

        let overview = read(&mut test, "lead");

        assert_eq!(overview.session.harness, "t3-code");
    }

    #[test]
    fn when_its_overview_is_read_then_it_started_in_claude_code() {
        let mut test = setup();

        let overview = read(&mut test, "lead");

        assert_eq!(overview.started_in, "claude-code");
    }

    #[test]
    fn when_its_overview_is_read_then_its_one_move_is_from_claude_code_to_t3_code() {
        let mut test = setup();

        let overview = read(&mut test, "lead");

        let moves: Vec<(&str, &str)> = overview
            .moves
            .iter()
            .map(|m| (m.from.as_str(), m.to.as_str()))
            .collect();
        assert_eq!(moves, [("claude-code", "t3-code")]);
    }

    #[test]
    fn when_it_moves_on_to_codex_then_its_moves_come_newest_first() {
        let mut test = setup();
        resume_in(&mut test, "lead", "codex");

        let overview = read(&mut test, "lead");

        let moves: Vec<(&str, &str)> = overview
            .moves
            .iter()
            .map(|m| (m.from.as_str(), m.to.as_str()))
            .collect();
        assert_eq!(moves, [("t3-code", "codex"), ("claude-code", "t3-code")]);
    }
}

mod given_a_session_that_never_moved {
    use super::*;

    #[test]
    fn when_its_overview_is_read_then_it_has_no_moves_and_started_in_its_harness() {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "lead");

        let overview = read(&mut test, "lead");

        assert_eq!(
            (overview.moves.len(), overview.started_in.as_str()),
            (0, "claude-code")
        );
    }
}

mod given_instructions_in_every_layer {
    use super::*;

    // Added before the session starts, so each start one comes due in it.
    fn setup() -> (TestWorkspace, [Instruction; 4]) {
        let mut test = TestWorkspace::new();
        let global = add(&mut test, Layer::Global, None, "Track every commitment.");
        let ours = add(
            &mut test,
            Layer::Harness,
            Some("claude-code"),
            "Link each PR.",
        );
        let theirs = add(
            &mut test,
            Layer::Harness,
            Some("codex"),
            "Keep replies short.",
        );
        let workspace = add(&mut test, Layer::Workspace, None, "Use the glossary.");
        let found = test.workspace.clone();
        test.write(|tx| session::start(tx, &found, "lead", "claude-code"));
        (test, [global, ours, theirs, workspace])
    }

    #[test]
    fn when_its_overview_is_read_then_each_layer_holds_what_applies() {
        let (mut test, [global, ours, _, workspace]) = setup();

        let overview = read(&mut test, "lead");

        // The Baseline adds workspace instructions of its own before ours.
        let groups = &overview.instructions;
        assert_eq!(
            (
                ids(&groups.global),
                ids(&groups.harness),
                ids(&groups.machine),
                ids(&groups.workspace).last().cloned()
            ),
            (vec![global.id], vec![ours.id], vec![], Some(workspace.id))
        );
    }

    #[test]
    fn when_its_overview_is_read_then_a_start_instruction_is_pending_at_start() {
        let (mut test, _) = setup();

        let overview = read(&mut test, "lead");

        let pending = overview.instructions.global[0].pending.as_ref().unwrap();
        assert_eq!(pending.moment, "start");
    }

    #[test]
    fn when_they_are_acknowledged_then_none_is_pending() {
        let (mut test, _) = setup();
        ack_all(&mut test, "lead");

        let overview = read(&mut test, "lead");

        let groups = &overview.instructions;
        let pending = [
            &groups.global,
            &groups.harness,
            &groups.machine,
            &groups.workspace,
        ]
        .iter()
        .flat_map(|group| group.iter())
        .filter(|i| i.pending.is_some())
        .count();
        assert_eq!(pending, 0);
    }
}

mod given_a_machine_instruction_for_one_machine {
    use super::*;

    const MAC: &str = "0193a1b2-0000-7000-8000-0000000000aa";
    const PC: &str = "0193a1b2-0000-7000-8000-0000000000bb";

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        test.write(|tx| {
            instruction::add_scoped(
                tx,
                Layer::Machine,
                None,
                Some(MAC),
                None,
                Cadence::Start,
                "Run the tests through the script.",
                None,
            )
        });
        add(&mut test, Layer::Global, None, "Track every commitment.");
        test
    }

    #[test]
    fn when_what_applies_on_that_machine_is_read_then_it_is_there() {
        let mut test = setup();

        let applies = test.read(|tx| instruction::applicable_on(tx, "claude-code", Some(MAC)));

        let layers: Vec<Layer> = applies.iter().map(|i| i.layer).collect();
        assert_eq!(layers, [Layer::Global, Layer::Machine]);
    }

    #[test]
    fn when_what_applies_on_another_machine_is_read_then_it_is_not() {
        let mut test = setup();

        let applies = test.read(|tx| instruction::applicable_on(tx, "claude-code", Some(PC)));

        let layers: Vec<Layer> = applies.iter().map(|i| i.layer).collect();
        assert_eq!(layers, [Layer::Global]);
    }
}

mod given_a_session_with_work {
    use super::*;

    // One question asks the human, one task is to do, and one fog item is
    // open.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let lead = start_session(&mut test, "lead");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            orcnotes_core::entry::add(
                tx,
                &workspace,
                &lead,
                &orcnotes_core::entry::NewEntry {
                    title: "Pick a design".to_owned(),
                    workflow: "question".to_owned(),
                    status: "asked".to_owned(),
                    human_note: Some(support::human_note("Pick one.")),
                    next_step: Some(support::next_step()),
                    ..Default::default()
                },
            )
        });
        support::add_entry(&mut test, &lead, "Build it", "work", "todo");
        test.write(|tx| orcnotes_core::fog::add(tx, &workspace, &lead, "Does it scale?", None));
        test
    }

    #[test]
    fn when_its_overview_is_read_then_one_entry_waits_on_the_human() {
        let mut test = setup();

        let overview = read(&mut test, "lead");

        assert_eq!(overview.waiting_count, 1);
    }

    #[test]
    fn when_its_overview_is_read_then_its_unfinished_and_fog_are_counted() {
        let mut test = setup();

        let overview = read(&mut test, "lead");

        assert_eq!(
            (
                overview.session.unfinished_count,
                overview.session.fog_count
            ),
            (2, 1)
        );
    }
}

mod given_its_context_check {
    use super::*;

    #[test]
    fn when_a_fresh_session_is_read_then_its_check_is_not_due_with_every_write_left() {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "lead");

        let overview = read(&mut test, "lead");

        match overview.check {
            CheckView::NotDue {
                writes_left, every, ..
            } => assert_eq!(writes_left, every),
            other => panic!("expected not due, got {other:?}"),
        }
    }

    #[test]
    fn when_the_session_has_written_its_every_then_its_check_is_due() {
        let mut test = TestWorkspace::new();
        let lead = start_session(&mut test, "lead");
        test.write(|tx| {
            tx.execute(
                "UPDATE sessions SET write_count = write_count + 100 WHERE id = ?1",
                [lead.id],
            )?;
            Ok(())
        });

        let overview = read(&mut test, "lead");

        assert!(matches!(overview.check, CheckView::Due { .. }));
    }

    #[test]
    fn when_the_session_is_closed_then_its_check_does_not_run() {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "lead");
        ack_all(&mut test, "lead");
        close_session(&mut test, "lead").unwrap();

        let overview = read(&mut test, "lead");

        assert_eq!(overview.check, CheckView::Closed);
    }

    #[test]
    fn when_a_copy_holds_no_event_to_count_from_then_its_check_is_unknown() {
        let mut test = TestWorkspace::new();
        let lead = start_session(&mut test, "lead");
        test.write(|tx| {
            tx.execute(
                "DELETE FROM session_events WHERE session_id = ?1",
                [lead.id],
            )?;
            Ok(())
        });
        let workspace = test.workspace.clone();

        let overview = test.read(|tx| session_overview::read_copy(tx, &workspace, "lead"));

        assert_eq!(overview.check, CheckView::Unknown);
    }
}

mod given_no_such_session {
    use super::*;

    #[test]
    fn when_its_overview_is_read_then_it_is_refused_as_not_found() {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();

        let error = test
            .test
            .store
            .read(|tx| session_overview::read(tx, &workspace, "lead"))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }

    #[test]
    fn when_a_deleted_sessions_overview_is_read_then_it_is_refused_as_not_found() {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "lead");
        ack_all(&mut test, "lead");
        close_session(&mut test, "lead").unwrap();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            session::delete(
                tx,
                &workspace,
                "lead",
                &support::reason("gone"),
                Some(&support::words("Yes, delete it.")),
            )
            .map(|_| ())
        });

        let error = test
            .test
            .store
            .read(|tx| session_overview::read(tx, &workspace, "lead"))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }
}
