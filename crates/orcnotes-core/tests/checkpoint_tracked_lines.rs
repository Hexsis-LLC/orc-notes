//! A checkpoint leaves out a log line that an unfinished entry already
//! tracks: one the line names, whose next step was set or confirmed at or
//! after the line (agent-paper-cuts FR-004, AC-004). Every mix of the
//! entries a line can name is tried.

mod support;

use orcnotes_core::checkpoint::{self, ItemKind};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Result, entry, log};
use rusqlite::Connection;
use support::{add_entry, reason, session_without_checkpoint, set_status, start_session};

use Named::{
    Deleted, FinishedAfter, FinishedBefore, NoStep, StepAfter, StepBefore, StepConfirmedAfter,
    StepWith,
};

/// What a line can name, by how the entry stands once the checkpoint opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    /// Finished before the line.
    FinishedBefore,
    /// Finished after the line.
    FinishedAfter,
    /// Unfinished, with a step newer than the line, and deleted.
    Deleted,
    /// Unfinished, with no next step.
    NoStep,
    /// Unfinished, its step set before the line.
    StepBefore,
    /// Unfinished, its step set with the line, as `log add --next-step`
    /// does.
    StepWith,
    /// Unfinished, its step set after a later line.
    StepAfter,
    /// Unfinished, its step confirmed after the line.
    StepConfirmedAfter,
}

impl Named {
    const ALL: [Named; 8] = [
        FinishedBefore,
        FinishedAfter,
        Deleted,
        NoStep,
        StepBefore,
        StepWith,
        StepAfter,
        StepConfirmedAfter,
    ];

    /// Whether such an entry tracks what the line says.
    fn tracks(self) -> bool {
        matches!(self, StepWith | StepAfter | StepConfirmedAfter)
    }
}

mod given_a_line_naming_every_mix_of_entries {
    use super::*;

    #[test]
    fn when_a_checkpoint_opens_then_it_raises_the_line_unless_an_entry_tracks_it() {
        let (mut test, session) = session_without_checkpoint("s1");
        for named in Named::ALL {
            add_entry(&mut test, &session, &format!("{named:?}"), "work", "doing");
        }
        let workspace = test.workspace.clone();
        test.write(|tx| settled_checkpoint(tx, &workspace, &session));

        let wrong: Vec<String> = test.write(|tx| {
            let mut wrong = Vec::new();
            for mix in 0..1_u32 << Named::ALL.len() {
                let names: Vec<Named> = Named::ALL
                    .into_iter()
                    .enumerate()
                    .filter(|(index, _)| mix & (1 << index) != 0)
                    .map(|(_, named)| named)
                    .collect();
                tx.execute_batch("SAVEPOINT mix")?;
                let raised = raises(tx, &workspace, &session, &names)?;
                tx.execute_batch("ROLLBACK TO mix; RELEASE mix")?;
                if raised == names.iter().any(|named| named.tracks()) {
                    wrong.push(format!("{names:?}: raised is {raised}"));
                }
            }
            Ok(wrong)
        });

        assert_eq!(wrong, Vec::<String>::new());
    }
}

mod given_a_line_naming_another_sessions_entry {
    use super::*;

    #[test]
    fn when_that_entrys_step_is_set_after_the_line_then_the_line_isnt_raised() {
        let (mut test, s1) = session_without_checkpoint("s1");
        let s2 = start_session(&mut test, "s2");
        add_entry(&mut test, &s2, "ship", "work", "doing");
        let workspace = test.workspace.clone();

        let lines = test.write(|tx| {
            settled_checkpoint(tx, &workspace, &s1)?;
            log::add(tx, &workspace, &s1, LINE, &["e1".to_owned()])?;
            set_step(tx, &workspace, &s2, "e1")?;
            lines_raised(tx, &workspace, &s1)
        });

        assert_eq!(lines, Vec::<String>::new());
    }
}

mod given_a_line_an_entrys_step_was_set_after {
    use super::*;

    #[test]
    fn when_a_later_line_names_the_entry_then_only_the_later_line_is_raised() {
        let (mut test, session) = session_without_checkpoint("s1");
        add_entry(&mut test, &session, "ship", "work", "doing");
        let workspace = test.workspace.clone();

        let lines = test.write(|tx| {
            settled_checkpoint(tx, &workspace, &session)?;
            log::add(tx, &workspace, &session, LINE, &["e1".to_owned()])?;
            set_step(tx, &workspace, &session, "e1")?;
            log::add(tx, &workspace, &session, "Later", &["e1".to_owned()])?;
            lines_raised(tx, &workspace, &session)
        });

        assert_eq!(lines, vec!["Later".to_owned()]);
    }
}

const LINE: &str = "Will check the build";

/// Whether the next checkpoint raises a line naming `names`, once each
/// entry stands as its kind says. The entries were added in the order of
/// [`Named::ALL`], each with a step from before the line.
fn raises(
    tx: &Connection,
    workspace: &Workspace,
    session: &Session,
    names: &[Named],
) -> Result<bool> {
    let id = |named: Named| {
        let index = Named::ALL.iter().position(|other| *other == named);
        format!("e{}", index.unwrap() + 1)
    };
    set_status(tx, workspace, session, &id(FinishedBefore), "done")?;
    let ids: Vec<String> = names.iter().map(|named| id(*named)).collect();
    log::add(tx, workspace, session, LINE, &ids)?;
    set_step(tx, workspace, session, &id(StepWith))?;
    if names.contains(&StepConfirmedAfter) {
        let why = reason("still right");
        entry::confirm_next_step(tx, workspace, session, &id(StepConfirmedAfter), &why)?;
    }
    log::add(tx, workspace, session, "Another line", &[])?;
    set_step(tx, workspace, session, &id(StepAfter))?;
    set_step(tx, workspace, session, &id(Deleted))?;
    set_status(tx, workspace, session, &id(FinishedAfter), "done")?;
    tx.execute(
        "UPDATE entries SET deleted_at = updated_at WHERE title = 'Deleted'",
        [],
    )?;
    tx.execute(
        "UPDATE entries SET next_step = NULL, next_by = NULL,
                next_step_log_mark = (SELECT MAX(id) FROM log_lines)
          WHERE title = 'NoStep'",
        [],
    )?;
    Ok(lines_raised(tx, workspace, session)?.contains(&LINE.to_owned()))
}

/// Gives the entry `id` a new next step.
fn set_step(tx: &Connection, workspace: &Workspace, session: &Session, id: &str) -> Result<()> {
    let next = NextStep::new("Check the build.", "agent")?;
    entry::set_next_step(tx, workspace, session, id, &next).map(|_| ())
}

/// Opens a checkpoint, settled at once, so the lines after it are covered
/// by the next.
fn settled_checkpoint(tx: &Connection, workspace: &Workspace, session: &Session) -> Result<()> {
    checkpoint::run(tx, workspace, session)?;
    tx.execute(
        "UPDATE checkpoint_items SET outcome = 'none', settled_at = 'now'",
        [],
    )?;
    tx.execute("UPDATE checkpoints SET settled_at = opened_at", [])?;
    Ok(())
}

/// The text of each `log_line` item a checkpoint opened now raises.
fn lines_raised(tx: &Connection, workspace: &Workspace, session: &Session) -> Result<Vec<String>> {
    Ok(checkpoint::run(tx, workspace, session)?
        .items
        .into_iter()
        .filter(|item| item.kind == ItemKind::LogLine)
        .map(|item| item.text)
        .collect())
}
