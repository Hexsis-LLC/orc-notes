//! An exact copy of a live instruction that applies here isn't added again:
//! the same layer, harness, machine, workspace, cadence, and text, as each
//! is stored (agent-paper-cuts FR-030, FR-031, AC-030). Whatever differs in
//! one of the six is another instruction. A replay is never refused.
//!
//! Copies come all the same, by sync or by an edit. Each live one names
//! another, and which of the two to remove (FR-032).

mod support;

use orcnotes_core::friction::{self, FrictionKey, NewInstruction, Outcome, Scope};
use orcnotes_core::instruction::{self, Instruction, Layer};
use orcnotes_core::session::Session;
use orcnotes_core::sync::scope::{self, Machine, Recorded, Writer};
use orcnotes_core::workspace::{self, InitSource, SettingsChange, Threshold, ThresholdChange};
use orcnotes_core::{Error, ErrorCode, Result};
use rusqlite::Connection;
use support::{TestWorkspace, reason, set_friction_policy, start_session, words};

const MAC: &str = "0193a1b2-0000-7000-8000-000000000001";
const PC: &str = "0193a1b2-0000-7000-8000-000000000002";
const OMARCHY: &str = "0193a1b2-0000-7000-8000-000000000003";

/// Every instruction two of which differ in one of the six parts at least.
/// The cadences and texts hold the near misses: one duration in two units,
/// a letter's case, a full stop, and a space inside the text.
mod given_every_combination_of_layer_harness_machine_workspace_cadence_and_text {
    use super::*;

    /// The instructions added, each once and all accepted, and then what
    /// adding each again gave.
    struct Added {
        first: Vec<(New, Instruction)>,
        again: Vec<(New, Result<Instruction>)>,
    }

    fn act(ways: &[New], add: impl Fn(&mut Setup, &New) -> Result<Instruction>) -> Added {
        let mut setup = setup();
        let first = ways
            .iter()
            .map(|new| (new.clone(), add(&mut setup, new).unwrap()))
            .collect();
        let again = ways
            .iter()
            .map(|new| (new.clone(), add(&mut setup, new)))
            .collect();
        Added { first, again }
    }

    fn assert_each_refused_naming_its_first(added: &Added) {
        for ((new, first), (_, again)) in added.first.iter().zip(&added.again) {
            let refused = again.as_ref().unwrap_err();
            assert_eq!(refused.code, ErrorCode::InstructionExists, "{new:?}");
            let named = &refused.details.as_ref().unwrap()["instruction"];
            assert_eq!(named, &first.id, "{new:?}");
        }
    }

    #[test]
    fn when_each_is_added_twice_then_only_the_second_is_refused_and_it_names_the_first() {
        let added = act(&here(), add);

        assert_each_refused_naming_its_first(&added);
    }

    #[test]
    fn when_a_friction_settlement_adds_each_twice_then_only_the_second_is_refused() {
        let settled: Vec<New> = here()
            .into_iter()
            .filter(|new| new.machine.is_none() && !new.second_workspace)
            .collect();

        let added = act(&settled, settle);

        assert_each_refused_naming_its_first(&added);
    }

    #[test]
    fn when_each_for_another_machine_is_added_twice_then_none_is_refused() {
        let elsewhere: Vec<New> = every()
            .into_iter()
            .filter(|new| new.machine == Some(PC))
            .collect();

        let added = act(&elsewhere, add);

        for (new, again) in &added.again {
            assert!(again.is_ok(), "{new:?}: {again:?}");
        }
    }

    #[test]
    fn when_a_replay_adds_each_again_then_none_is_refused() {
        let mut setup = setup();
        for new in here() {
            add(&mut setup, &new).unwrap();
        }

        for (nth, new) in here().iter().enumerate() {
            let replayed = replay(&mut setup, new, 100_000 + nth as i64);

            assert!(replayed.is_ok(), "{new:?}: {replayed:?}");
        }
    }
}

mod given_a_global_instruction {
    use super::*;

    fn say(cadence: &'static str, text: &'static str) -> New {
        New {
            cadence,
            text,
            ..super::say()
        }
    }

    fn setup_said() -> (Setup, Instruction) {
        let mut setup = setup();
        let said = add(&mut setup, &say("every:10/30m", "Say why.")).unwrap();
        (setup, said)
    }

    /// Adds it once more, spelled `cadence` and `text`.
    fn again(cadence: &'static str, text: &'static str) -> Result<Instruction> {
        let (mut setup, _) = setup_said();
        add(&mut setup, &say(cadence, text))
    }

    fn code(added: Result<Instruction>) -> ErrorCode {
        added.unwrap_err().code
    }

    #[test]
    fn when_it_is_added_again_with_space_around_its_text_then_it_is_refused() {
        assert_eq!(
            code(again("every:10/30m", "  Say why.\n")),
            ErrorCode::InstructionExists
        );
    }

    #[test]
    fn when_it_is_added_again_with_zeros_before_its_cadences_numbers_then_it_is_refused() {
        assert_eq!(
            code(again("every:010/030m", "Say why.")),
            ErrorCode::InstructionExists
        );
    }

    #[test]
    fn when_it_is_added_with_the_same_time_in_another_unit_then_it_is_added() {
        assert!(again("every:10/1800s", "Say why.").is_ok());
    }

    #[test]
    fn when_a_copy_is_refused_then_no_instruction_or_event_is_added() {
        let (mut setup, _) = setup_said();
        let before = rows(&mut setup.test);

        let refused = add(&mut setup, &say("every:10/30m", "Say why."));

        assert_eq!((refused.is_err(), rows(&mut setup.test)), (true, before));
    }

    #[test]
    fn when_it_was_removed_then_it_can_be_added_again() {
        let (mut setup, said) = setup_said();
        let why = reason("Not now.");
        setup
            .test
            .write(|tx| instruction::remove(tx, &said.id, None, &why, None));

        assert!(add(&mut setup, &say("every:10/30m", "Say why.")).is_ok());
    }

    #[test]
    fn when_it_is_edited_into_a_copy_of_another_then_it_isnt_refused() {
        let (mut setup, said) = setup_said();
        let other = add(&mut setup, &say("start", "Say why.")).unwrap();
        let cadence = Some(said.cadence);

        let edited = setup
            .test
            .test
            .store
            .write(|tx| instruction::edit(tx, &other.id, None, None, cadence, None));

        assert!(edited.is_ok(), "{edited:?}");
    }
}

mod given_another_machines_global_instruction_kept_here {
    use super::*;

    /// The PC's instruction, as this machine keeps it from the PC's copy.
    fn setup_kept() -> (Setup, String) {
        let mut setup = setup();
        let kept = add(&mut setup, &say()).unwrap();
        setup.test.write(|tx| {
            tx.execute("UPDATE instructions SET owner_machine = ?1", [PC])?;
            Ok(())
        });
        (setup, kept.id)
    }

    fn refused() -> (Error, String) {
        let (mut setup, id) = setup_kept();
        (add(&mut setup, &say()).unwrap_err(), id)
    }

    #[test]
    fn when_it_is_added_here_then_the_refusal_names_it_and_its_machine() {
        let (refused, id) = refused();

        assert!(
            refused.message.starts_with(&format!("{id} from pc ")),
            "{}",
            refused.message
        );
    }

    #[test]
    fn when_it_is_added_here_then_the_details_name_it_and_its_machine() {
        let (refused, id) = refused();

        assert_eq!(
            refused.details.unwrap(),
            serde_json::json!({"instruction": id, "machine": {"id": PC, "name": "pc"}})
        );
    }

    #[test]
    fn when_the_sync_service_no_longer_lists_its_machine_then_it_can_be_added_here() {
        let (mut setup, _) = setup_kept();
        run(
            &mut setup,
            &format!("INSERT INTO sync_state (key, value) VALUES ('unlisted_owner:{PC}', 't')"),
        );

        assert!(add(&mut setup, &say()).is_ok());
    }

    #[test]
    fn when_its_update_is_held_back_then_it_can_be_added_here() {
        let (mut setup, _) = setup_kept();
        run(
            &mut setup,
            "INSERT INTO sync_state (key, value)
             SELECT 'held_instruction:' || gid, 't' FROM instructions",
        );

        assert!(add(&mut setup, &say()).is_ok());
    }
}

mod given_a_friction_key_pending_under_an_instruct_policy {
    use super::*;

    fn refused() -> (Setup, Error) {
        let mut setup = setup();
        let new = every().remove(0);
        settle(&mut setup, &new).unwrap();
        let refused = settle(&mut setup, &new).unwrap_err();
        (setup, refused)
    }

    #[test]
    fn when_its_settlement_adds_a_copy_then_the_refusal_says_how_to_dismiss_the_friction() {
        let (_, refused) = refused();

        assert!(
            refused.message.contains(
                "`orcnotes friction settle k2 --outcome dismissed --reason <text> --session s1`"
            ),
            "{}",
            refused.message
        );
    }

    #[test]
    fn when_its_settlement_adds_a_copy_then_it_stays_pending() {
        let (mut setup, _) = refused();
        let (workspace, session) = (setup.test.workspace.clone(), setup.session.clone());

        let pending = setup
            .test
            .read(|tx| friction::pending(tx, &workspace, &session));

        assert_eq!(pending.len(), 1);
    }
}

mod given_two_live_copies_of_an_instruction_one_kept_from_another_machine {
    use super::*;

    /// The mac's own, and the pc's, which came by sync.
    fn setup_pair() -> (Setup, String, String) {
        let mut setup = setup();
        let own = add(&mut setup, &say()).unwrap().id;
        let theirs = receive(&mut setup, &say(), 20, PC);
        (setup, own, theirs)
    }

    #[test]
    fn when_they_are_listed_then_each_names_the_other() {
        let (mut setup, own, theirs) = setup_pair();

        assert_eq!(
            same_as(&mut setup),
            vec![(own.clone(), Some(theirs.clone())), (theirs, Some(own))]
        );
    }

    #[test]
    fn when_they_are_listed_then_both_say_to_remove_the_one_with_the_higher_number() {
        let (mut setup, _, theirs) = setup_pair();

        assert_eq!(to_remove(&mut setup), vec![theirs.clone(), theirs]);
    }

    /// The IDs marked once `sql` has run.
    fn marked_after(sql: &str) -> Vec<(String, Option<String>)> {
        let (mut setup, ..) = setup_pair();
        run(&mut setup, sql);
        let mut marks = same_as(&mut setup);
        marks.retain(|(_, same)| same.is_some());
        marks
    }

    #[test]
    fn when_one_is_removed_then_neither_is_marked() {
        assert_eq!(
            marked_after("UPDATE instructions SET removed_at = 't' WHERE number = 20"),
            vec![]
        );
    }

    #[test]
    fn when_ones_update_is_held_back_then_neither_is_marked() {
        assert_eq!(
            marked_after(
                "INSERT INTO sync_state (key, value)
                 SELECT 'held_instruction:' || gid, 't' FROM instructions WHERE number = 20"
            ),
            vec![]
        );
    }

    #[test]
    fn when_the_service_no_longer_lists_ones_machine_then_neither_is_marked() {
        assert_eq!(
            marked_after(&format!(
                "INSERT INTO sync_state (key, value) VALUES ('unlisted_owner:{PC}', 't')"
            )),
            vec![]
        );
    }

    #[test]
    fn when_both_are_kept_to_the_other_machine_then_neither_is_marked() {
        assert_eq!(
            marked_after(&format!("UPDATE instructions SET scope_machine = '{PC}'")),
            vec![]
        );
    }

    #[test]
    fn when_a_third_comes_by_sync_then_each_names_another_of_the_three() {
        let (mut setup, own, theirs) = setup_pair();
        let third = receive(&mut setup, &say(), 30, OMARCHY);

        assert_eq!(
            same_as(&mut setup),
            vec![
                (own.clone(), Some(theirs.clone())),
                (theirs, Some(own.clone())),
                (third, Some(own)),
            ]
        );
    }

    #[test]
    fn when_a_third_comes_by_sync_then_all_but_the_lowest_number_are_to_be_removed() {
        let (mut setup, _, theirs) = setup_pair();
        let third = receive(&mut setup, &say(), 30, OMARCHY);

        assert_eq!(to_remove(&mut setup), vec![theirs.clone(), theirs, third]);
    }

    #[test]
    fn when_the_lowest_of_three_is_removed_then_the_other_two_name_each_other() {
        let (mut setup, own, theirs) = setup_pair();
        let third = receive(&mut setup, &say(), 30, OMARCHY);
        let why = reason("Said twice.");
        setup
            .test
            .write(|tx| instruction::remove(tx, &own, None, &why, None));

        assert_eq!(
            same_as(&mut setup),
            vec![(theirs.clone(), Some(third.clone())), (third, Some(theirs))]
        );
    }
}

mod given_every_combination_added_once {
    use super::*;

    #[test]
    fn when_they_are_listed_then_none_is_marked() {
        let mut setup = setup();
        for new in every() {
            add(&mut setup, &new).unwrap();
        }

        let marked = same_as(&mut setup);
        let marked = marked.iter().filter(|(_, same)| same.is_some()).count();

        assert_eq!(marked, 0);
    }
}

mod given_an_instruction_edited_into_a_copy_of_another {
    use super::*;

    #[test]
    fn when_they_are_listed_then_each_names_the_other() {
        let mut setup = setup();
        let first = add(&mut setup, &say()).unwrap();
        let close = New {
            cadence: "close",
            ..say()
        };
        let second = add(&mut setup, &close).unwrap().id;
        let cadence = Some(first.cadence);
        setup
            .test
            .write(|tx| instruction::edit(tx, &second, None, None, cadence, None));

        assert_eq!(
            same_as(&mut setup),
            vec![
                (first.id.clone(), Some(second.clone())),
                (second, Some(first.id))
            ]
        );
    }
}

/// An instruction to add.
#[derive(Debug, Clone)]
struct New {
    layer: Layer,
    harness: Option<&'static str>,
    machine: Option<&'static str>,
    second_workspace: bool,
    cadence: &'static str,
    text: &'static str,
}

/// A global one, due at the start.
fn say() -> New {
    New {
        layer: Layer::Global,
        harness: None,
        machine: None,
        second_workspace: false,
        cadence: "start",
        text: "Say why.",
    }
}

/// Every combination, no two of which are the same instruction.
fn every() -> Vec<New> {
    let places = [
        (Layer::Global, None, None, false),
        (Layer::Harness, Some("claude-code"), None, false),
        (Layer::Harness, Some("codex"), None, false),
        (Layer::Harness, Some("claude-code"), Some(MAC), false),
        (Layer::Harness, Some("claude-code"), Some(PC), false),
        (Layer::Harness, Some("codex"), Some(MAC), false),
        (Layer::Machine, None, Some(MAC), false),
        (Layer::Machine, None, Some(PC), false),
        (Layer::Workspace, None, None, false),
        (Layer::Workspace, None, None, true),
    ];
    let cadences = [
        "start",
        "close",
        "every:10",
        "every:11",
        "every:10/30m",
        "every:10/1800s",
        "every:11/30m",
        "every:10/31m",
    ];
    let texts = ["Say why.", "Say why", "say why.", "Say  why."];
    let mut all = Vec::new();
    for (layer, harness, machine, second_workspace) in places {
        for cadence in cadences {
            for text in texts {
                all.push(New {
                    layer,
                    harness,
                    machine,
                    second_workspace,
                    cadence,
                    text,
                });
            }
        }
    }
    all
}

/// The ones that apply on this machine, the mac.
fn here() -> Vec<New> {
    let mut all = every();
    all.retain(|new| new.machine != Some(PC));
    all
}

/// The mac, connected, knowing the pc, with two workspaces and the session
/// `s1`, whose friction settles by an instruction at its first occurrence.
struct Setup {
    test: TestWorkspace,
    second: workspace::Workspace,
    session: Session,
    keys: std::cell::Cell<u32>,
}

fn setup() -> Setup {
    let mut test = TestWorkspace::with_source(InitSource::Empty);
    let session = start_session(&mut test, "s1");
    let first = test.workspace.clone();
    let second = test.write(|tx| {
        let threshold = ThresholdChange::new(Threshold::FrictionAfter, Some(1));
        let change = SettingsChange {
            thresholds: vec![threshold],
            user_said: Some(words("ask me at once")),
            ..SettingsChange::default()
        };
        workspace::set_settings(tx, &first, &session, &change)?;
        for (gid, name) in [(MAC, "mac"), (PC, "pc")] {
            orcnotes_core::machine::remember(tx, &machine(gid, name))?;
        }
        instruction::record_this_machine(tx, MAC, "mac")?;
        let folder = orcnotes_core::detect::Locator::Named("second".to_owned());
        workspace::init(tx, &folder, None, &InitSource::Empty)
    });
    let said = "add rules for yourself";
    set_friction_policy(&mut test, Scope::Workspace, None, Some("instruct"), said).unwrap();
    Setup {
        test,
        second,
        session,
        keys: std::cell::Cell::new(0),
    }
}

fn machine(gid: &str, name: &str) -> Machine {
    Machine {
        gid: gid.to_owned(),
        name: name.to_owned(),
        slot: 1,
    }
}

fn add_in(tx: &Connection, new: &New, workspace: &workspace::Workspace) -> Result<Instruction> {
    instruction::add_scoped(
        tx,
        new.layer,
        new.harness,
        new.machine,
        Some(workspace),
        new.cadence.parse()?,
        new.text,
        None,
    )
}

fn workspace_of(setup: &Setup, new: &New) -> workspace::Workspace {
    if new.second_workspace {
        setup.second.clone()
    } else {
        setup.test.workspace.clone()
    }
}

/// Adds `new` as `instructions add` does.
fn add(setup: &mut Setup, new: &New) -> Result<Instruction> {
    let workspace = workspace_of(setup, new);
    setup
        .test
        .test
        .store
        .write(|tx| add_in(tx, new, &workspace))
}

/// Settles a new friction key, pending in `s1`, by adding `new`.
fn settle(setup: &mut Setup, new: &New) -> Result<Instruction> {
    let nth = setup.keys.get() + 1;
    setup.keys.set(nth);
    let workspace = workspace_of(setup, new);
    let session = setup.session.clone();
    let key = FrictionKey::new(&format!("k{nth}")).unwrap();
    let outcome = Outcome::Instruction(NewInstruction {
        text: new.text.to_owned(),
        layer: new.layer,
        harness: new.harness.map(str::to_owned),
        cadence: new.cadence.parse().unwrap(),
    });
    setup
        .test
        .write(|tx| friction::add(tx, &workspace, &session, "shell".parse()?, &key, None));
    let settled = setup
        .test
        .test
        .store
        .write(|tx| friction::settle(tx, &workspace, &session, &key, &outcome))?;
    Ok(settled.instruction.unwrap())
}

/// Adds `new` as a replay of the mac's operation does, numbered `number`.
fn replay(setup: &mut Setup, new: &New, number: i64) -> Result<Instruction> {
    let workspace = workspace_of(setup, new);
    let this = machine(MAC, "mac");
    let writer = Writer {
        known: vec![this.clone()],
        service: None,
        this,
    };
    let recorded = Recorded {
        gids: vec![scope::new_gid()],
        numbers: vec![number],
    };
    let at = || "2026-01-01T00:00:00Z".to_owned();
    setup.test.test.store.write(|tx| {
        scope::replay("op".to_owned(), at(), at(), Some(writer), recorded, || {
            add_in(tx, new, &workspace)
        })
    })
}

/// Keeps `new`, numbered `number`, as `machine`'s own from its copy, and
/// gives its ID.
fn receive(setup: &mut Setup, new: &New, number: i64, machine: &str) -> String {
    setup.test.write(|tx| {
        tx.execute(
            "INSERT INTO instructions
                 (gid, number, layer, cadence, text, created_at, updated_at, owner_machine)
             VALUES (?1, ?2, 'global', ?3, ?4, 't', 't', ?5)",
            rusqlite::params![scope::new_gid(), number, new.cadence, new.text, machine],
        )?;
        Ok(())
    });
    format!("i{number}")
}

fn run(setup: &mut Setup, sql: &str) {
    setup.test.write(|tx| {
        tx.execute(sql, [])?;
        Ok(())
    });
}

/// Every live instruction, marked.
fn marked(setup: &mut Setup) -> Vec<Instruction> {
    let workspace = setup.test.workspace.clone();
    setup.test.read(|tx| {
        let mut listed = instruction::list(tx, Some(&workspace), None, None, false)?;
        instruction::mark_copies(tx, &mut listed, None)?;
        Ok(listed)
    })
}

/// Each live instruction's ID, and that of the copy it names.
fn same_as(setup: &mut Setup) -> Vec<(String, Option<String>)> {
    let listed = marked(setup).into_iter();
    let same = |listed: &Instruction| Some(listed.same_as.as_ref()?.as_ref()?.id.clone());
    listed.map(|it| (it.id.clone(), same(&it))).collect()
}

/// The ID each marked instruction says to remove.
fn to_remove(setup: &mut Setup) -> Vec<String> {
    let listed = marked(setup).into_iter();
    listed
        .filter_map(|it| Some(it.same_as??.spare.id))
        .collect()
}

/// How many instructions and instruction events there are.
fn rows(test: &mut TestWorkspace) -> (i64, i64) {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT (SELECT COUNT(*) FROM instructions),
                    (SELECT COUNT(*) FROM instruction_events)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    })
}
