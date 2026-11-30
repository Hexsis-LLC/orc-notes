//! Every map node with children rolls up its live descendants: how many
//! wait on the human, the open fog on it and on them, and how many are
//! finished out of how many; a node without children has no roll-up (spec
//! FR-054, AC-055).

mod support;

use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::fog;
use orcnotes_core::map::{self, Map, MapNode, MapScope, Rollup};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use support::{TestWorkspace, add_entry, human_note, next_step, reason, set_status, start_session};

/// Session s1 holding the parent e1 in `work`/`doing` and its three
/// children: e2 waiting on the human (`question`/`asked`), e3 done, and e4
/// in `work`/`todo` holding the open fog item f1.
fn setup_three_children() -> (TestWorkspace, Workspace) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "parent", "work", "doing");
    add_child(&mut test, &session, "asked", "question", "asked", "e1");
    add_child(&mut test, &session, "finished", "work", "doing", "e1");
    test.write(|tx| set_status(tx, &workspace, &session, "e3", "done"));
    add_child(&mut test, &session, "fogged", "work", "todo", "e1");
    test.write(|tx| fog::add(tx, &workspace, &session, "who reviews?", Some("e4")));
    (test, workspace)
}

mod given_a_parent_with_a_waiting_a_done_and_a_fogged_child {
    use super::*;

    const ROLLUP: Rollup = Rollup {
        waiting_on_human: 1,
        open_fog: 1,
        done: 1,
        total: 3,
    };

    #[test]
    fn when_the_workspace_map_is_built_then_the_parent_rolls_up_its_children() {
        let (mut test, workspace) = setup_three_children();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Workspace));

        assert_eq!(find(&built, "e1").rollup, Some(ROLLUP));
    }

    #[test]
    fn when_the_session_map_is_built_then_the_parent_rolls_up_its_children() {
        let (mut test, workspace) = setup_three_children();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Session("s1")));

        assert_eq!(find(&built, "e1").rollup, Some(ROLLUP));
    }

    #[test]
    fn when_the_entry_map_is_built_then_the_parent_rolls_up_its_children() {
        let (mut test, workspace) = setup_three_children();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Entry("e1")));

        assert_eq!(find(&built, "e1").rollup, Some(ROLLUP));
    }

    #[test]
    fn when_the_map_is_built_then_a_child_without_children_has_no_rollup() {
        let (mut test, workspace) = setup_three_children();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Workspace));

        assert_eq!(find(&built, "e4").rollup, None);
    }
}

mod given_a_parent_whose_child_has_a_done_child {
    use super::*;

    /// e1 holds e2, which holds e3, done.
    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "top", "work", "doing");
        add_child(&mut test, &session, "middle", "work", "doing", "e1");
        add_child(&mut test, &session, "bottom", "work", "doing", "e2");
        test.write(|tx| set_status(tx, &workspace, &session, "e3", "done"));
        (test, workspace)
    }

    mod when_the_map_is_built {
        use super::*;

        fn act() -> Map {
            let (mut test, workspace) = setup();
            test.read(|tx| map::map(tx, &workspace, MapScope::Workspace))
        }

        #[test]
        fn then_the_top_counts_every_descendant_at_every_depth() {
            let rollup = find(&act(), "e1").rollup.unwrap();
            assert_eq!((rollup.done, rollup.total), (1, 2));
        }

        #[test]
        fn then_the_middle_counts_only_its_own_descendants() {
            let rollup = find(&act(), "e2").rollup.unwrap();
            assert_eq!((rollup.done, rollup.total), (1, 1));
        }
    }
}

mod given_a_parent_with_a_live_child_and_a_deleted_child {
    use super::*;

    #[test]
    fn when_the_map_is_built_then_the_deleted_child_does_not_count() {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "parent", "work", "doing");
        add_child(&mut test, &session, "live", "work", "todo", "e1");
        add_child(&mut test, &session, "gone", "work", "doing", "e1");
        test.write(|tx| set_status(tx, &workspace, &session, "e3", "done"));
        test.write(|tx| entry::delete(tx, &workspace, &session, "e3", &reason("obsolete")));

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Workspace));

        let rollup = find(&built, "e1").rollup.unwrap();
        assert_eq!((rollup.done, rollup.total), (0, 1));
    }
}

mod given_a_parent_with_open_fog_on_itself_and_dismissed_fog_on_its_child {
    use super::*;

    /// e1 holds the open fog item f1 and the child e2, whose fog item f2 is
    /// dismissed.
    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "parent", "work", "doing");
        add_child(&mut test, &session, "child", "work", "todo", "e1");
        test.write(|tx| fog::add(tx, &workspace, &session, "open on the parent", Some("e1")));
        test.write(|tx| fog::add(tx, &workspace, &session, "settled", Some("e2")));
        test.write(|tx| fog::dismiss(tx, &workspace, &session, "f2", &reason("answered")));
        (test, workspace)
    }

    #[test]
    fn when_the_map_is_built_then_only_the_parents_open_fog_counts() {
        let (mut test, workspace) = setup();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Workspace));

        assert_eq!(find(&built, "e1").rollup.unwrap().open_fog, 1);
    }
}

/// Adds an entry `title` in `workflow`/`status`, part of `parent`, with a
/// human note when `status` is `asked`, which needs the human.
fn add_child(
    test: &mut TestWorkspace,
    session: &Session,
    title: &str,
    workflow: &str,
    status: &str,
    parent: &str,
) {
    let workspace = test.workspace.clone();
    let new = NewEntry {
        title: title.to_owned(),
        workflow: workflow.to_owned(),
        status: status.to_owned(),
        parent: Some(parent.to_owned()),
        human_note: (status == "asked").then(|| human_note("Please answer.")),
        next_step: Some(next_step()),
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, session, &new));
}

/// The node of entry `id` anywhere on the map.
fn find<'m>(built: &'m Map, id: &str) -> &'m MapNode {
    fn in_node<'m>(node: &'m MapNode, id: &str) -> Option<&'m MapNode> {
        if node.id == id {
            return Some(node);
        }
        node.children.iter().find_map(|child| in_node(child, id))
    }
    built
        .entry
        .iter()
        .chain(built.sessions.iter().flat_map(|session| &session.entries))
        .find_map(|node| in_node(node, id))
        .unwrap_or_else(|| panic!("{id} isn't on the map"))
}
