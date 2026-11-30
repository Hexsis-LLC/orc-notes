//! `map` always shows dismissed fog: an item whose entry is deleted, or has
//! moved to another session, shows with its own session's top-level fog,
//! naming the entry it was on (spec FR-028).

mod support;

use orcnotes_core::entry;
use orcnotes_core::fog;
use orcnotes_core::map::{self, Map, MapFog, MapNode, MapScope};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use support::{TestWorkspace, add_entry, reason, start_session};

/// Session s1 holding e1 in `work`/`doing` with the fog item f1 on it,
/// dismissed because "answered".
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", "doing");
    test.write(|tx| fog::add(tx, &workspace, &session, "who reviews?", Some("e1")));
    test.write(|tx| fog::dismiss(tx, &workspace, &session, "f1", &reason("answered")));
    (test, workspace, session)
}

mod given_dismissed_fog_on_an_entry_that_is_then_deleted {
    use super::*;

    fn setup_deleted() -> (TestWorkspace, Workspace) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "done"));
        test.write(|tx| entry::delete(tx, &workspace, &session, "e1", &reason("obsolete")));
        (test, workspace)
    }

    #[test]
    fn when_the_session_map_is_built_then_its_top_level_fog_shows_the_item_naming_the_entry() {
        let (mut test, workspace) = setup_deleted();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Session("s1")));

        assert_eq!(
            top_level_fog(&built, "s1", "f1").and_then(|fog| fog.entry.as_deref()),
            Some("e1")
        );
    }
}

mod given_dismissed_fog_on_an_entry_that_then_moves_to_another_session {
    use super::*;

    fn setup_moved() -> (TestWorkspace, Workspace) {
        let (mut test, workspace, session) = setup();
        start_session(&mut test, "s2");
        test.write(|tx| {
            entry::move_to_session(tx, &workspace, &session, "e1", "s2", &reason("handover"))
        });
        (test, workspace)
    }

    #[test]
    fn when_the_fog_items_session_map_is_built_then_its_top_level_fog_shows_the_item_naming_the_entry()
     {
        let (mut test, workspace) = setup_moved();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Session("s1")));

        assert_eq!(
            top_level_fog(&built, "s1", "f1").and_then(|fog| fog.entry.as_deref()),
            Some("e1")
        );
    }

    #[test]
    fn when_the_workspace_map_is_built_then_it_shows_the_item_once() {
        let (mut test, workspace) = setup_moved();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Workspace));

        assert_eq!(count_fog(&built, "f1"), 1);
    }
}

mod given_dismissed_fog_on_a_live_entry_of_its_session {
    use super::*;

    #[test]
    fn when_the_session_map_is_built_then_the_item_shows_under_its_entry_and_not_at_top_level() {
        let (mut test, workspace, _) = setup();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Session("s1")));

        assert_eq!(
            (
                top_level_fog(&built, "s1", "f1").is_some(),
                built.sessions[0].entries[0]
                    .fog
                    .iter()
                    .any(|fog| fog.id == "f1")
            ),
            (false, true)
        );
    }
}

/// The fog item `fog` among the top-level fog of `session`'s map.
fn top_level_fog<'m>(built: &'m Map, session: &str, fog: &str) -> Option<&'m MapFog> {
    built
        .sessions
        .iter()
        .find(|map| map.session == session)
        .and_then(|map| map.fog.iter().find(|item| item.id == fog))
}

/// How many times the fog item `fog` appears anywhere on the map.
fn count_fog(built: &Map, fog: &str) -> usize {
    fn in_node(node: &MapNode, fog: &str) -> usize {
        node.fog.iter().filter(|item| item.id == fog).count()
            + node
                .children
                .iter()
                .map(|child| in_node(child, fog))
                .sum::<usize>()
    }
    built
        .sessions
        .iter()
        .map(|map| {
            map.fog.iter().filter(|item| item.id == fog).count()
                + map
                    .entries
                    .iter()
                    .map(|node| in_node(node, fog))
                    .sum::<usize>()
        })
        .sum()
}
