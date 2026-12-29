//! A map says which of an entry's blockers still hold it: `blocked_by`
//! lists every one, and `blocked_by_open` those that aren't finished or
//! deleted (`agent-paper-cuts` FR-040).

mod support;

use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::map::{self, MapScope};
use orcnotes_core::workspace::Workspace;
use support::{TestWorkspace, add_entry, mark_deleted, set_status, start_session};

mod given_an_entry_with_one_blocker_in_each_state {
    use super::*;

    /// e5 is blocked by e1, unfinished; e2, finished; e3, finished and then
    /// deleted; and e4, deleted unfinished, as a release before finishing
    /// came first could leave it.
    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        for title in ["open", "done", "done and gone", "gone", "blocked"] {
            add_entry(&mut test, &session, title, "work", "doing");
        }
        for blocker in ["e1", "e2", "e3", "e4"] {
            test.write(|tx| {
                let kind = LinkKind::BlockedBy;
                link::link(tx, &workspace, &session, "e5", kind, blocker)
            });
        }
        for finished in ["e2", "e3"] {
            test.write(|tx| set_status(tx, &workspace, &session, finished, "done"));
        }
        mark_deleted(&mut test, 3);
        mark_deleted(&mut test, 4);
        (test, workspace)
    }

    mod when_its_map_is_built {
        use super::*;

        fn act() -> map::MapNode {
            let (mut test, workspace) = setup();
            test.read(|tx| map::map(tx, &workspace, MapScope::Entry("e5")))
                .entry
                .unwrap()
        }

        #[test]
        fn then_only_the_unfinished_one_is_open() {
            assert_eq!(act().blocked_by_open, ["e1"]);
        }

        #[test]
        fn then_blocked_by_still_lists_every_one() {
            assert_eq!(act().blocked_by, ["e1", "e2", "e3", "e4"]);
        }
    }
}
