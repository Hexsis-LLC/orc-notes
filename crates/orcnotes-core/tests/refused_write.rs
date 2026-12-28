//! The refused-write marker's clearing (agent-paper-cuts FR-012): it takes
//! off what its notice told, and nothing told by none.

mod support;

use orcnotes_core::detect::Locator;
use orcnotes_core::refused_write::{self, Marker, RefusedWrite};
use std::path::Path;
use support::{TestWorkspace, start_session};

mod given_a_marker_read_for_its_notice {
    use super::*;

    fn setup() -> (TestWorkspace, Marker) {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "s1");
        refuse(&test, "entry touch");
        let read = pending(&mut test).unwrap();
        (test, read)
    }

    #[test]
    fn when_another_write_is_refused_before_it_is_cleared_then_only_that_one_is_left() {
        let (mut test, read) = setup();
        refuse(&test, "log add");

        refused_write::clear(folder(&test), &read);

        assert_eq!(
            pending(&mut test).map(|left| left.notice()).as_deref(),
            Some(
                "1 write in this session was refused and changed nothing: log add (ENTRY_NOT_FOUND)."
            )
        );
    }

    // Two commands can read one marker: the first to clear it took off what
    // both told, so the second has nothing of it left to take.
    #[test]
    fn when_it_was_cleared_and_another_write_refused_since_then_clearing_it_keeps_that_one() {
        let (mut test, read) = setup();
        refused_write::clear(folder(&test), &read);
        refuse(&test, "log add");

        refused_write::clear(folder(&test), &read);

        assert_eq!(
            pending(&mut test).map(|left| left.notice()).as_deref(),
            Some(
                "1 write in this session was refused and changed nothing: log add (ENTRY_NOT_FOUND)."
            )
        );
    }
}

/// Counts a refusal of `command` in the session `s1`.
fn refuse(test: &TestWorkspace, command: &str) {
    refused_write::record(
        folder(test),
        &RefusedWrite {
            code: "ENTRY_NOT_FOUND",
            command,
            locator: &Locator::Repository("/repos/test".into()),
            session: "s1",
        },
    );
}

fn pending(test: &mut TestWorkspace) -> Option<Marker> {
    let workspace = test.workspace.clone();
    test.read(|tx| refused_write::pending(tx, &workspace, "s1"))
}

/// The data folder of `test`'s database.
fn folder(test: &TestWorkspace) -> &Path {
    test.test.dir.path()
}
