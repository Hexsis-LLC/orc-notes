mod support;

use orcnotes_core::detect::Locator;
use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::{self, InitSource, Workspace};
use orcnotes_core::{clock, fog, link, log, overview, retro, session};
use support::{TestWorkspace, add_entry, reason, start_session};

/// Adds an entry the human is asked about, with its human note.
fn add_asked(
    test: &mut TestWorkspace,
    workspace: &Workspace,
    acting: &Session,
    title: &str,
) -> String {
    let new = NewEntry {
        title: title.to_owned(),
        workflow: "question".to_owned(),
        status: "asked".to_owned(),
        human_note: Some(support::human_note("Pick one.")),
        next_step: Some(support::next_step()),
        ..Default::default()
    };
    let workspace = workspace.clone();
    test.write(|tx| entry::add(tx, &workspace, acting, &new)).id
}

fn named_workspace(test: &mut TestWorkspace, name: &str) -> Workspace {
    test.write(|tx| {
        workspace::init(
            tx,
            &Locator::Named(name.to_owned()),
            None,
            &InitSource::Baseline,
        )
    })
}

fn set_activity(test: &mut TestWorkspace, session: &Session, at: &str) {
    test.write(|tx| {
        tx.execute(
            "UPDATE sessions SET last_activity_at = ?1 WHERE id = ?2",
            rusqlite::params![at, session.id],
        )?;
        Ok(())
    });
}

mod given_three_workspaces_with_different_activity {
    use super::*;

    // "test" was active a day ago with one open session and one ask; "busy"
    // was active an hour ago with two open sessions, one closed later; "quiet"
    // has no sessions.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let home = test.workspace.clone();
        let s1 = start_session(&mut test, "s1");
        add_asked(&mut test, &home, &s1, "Ask");
        set_activity(&mut test, &s1, "2026-11-28T00:00:00.000Z");

        let busy = named_workspace(&mut test, "busy");
        let b1 = test.write(|tx| session::start(tx, &busy, "b1", "claude-code"));
        let b2 = test.write(|tx| session::start(tx, &busy, "b2", "claude-code"));
        test.write(|tx| {
            tx.execute("UPDATE sessions SET closed_at = 'x' WHERE id = ?1", [b2.id])?;
            Ok(())
        });
        set_activity(&mut test, &b1, "2026-11-29T00:00:00.000Z");
        set_activity(&mut test, &b2, "2026-11-28T12:00:00.000Z");
        named_workspace(&mut test, "quiet");
        test
    }

    mod when_their_cards_are_read {
        use super::*;

        fn act() -> Vec<overview::WorkspaceCard> {
            let mut test = setup();
            test.read(overview::workspace_cards)
        }

        #[test]
        fn then_the_most_recently_active_comes_first_and_one_with_none_last() {
            let names: Vec<String> = act().into_iter().map(|c| c.workspace.name).collect();
            assert_eq!(names, ["busy", "test", "quiet"]);
        }

        #[test]
        fn then_each_counts_its_open_sessions_and_entries_waiting_on_the_human() {
            let counts: Vec<(i64, i64)> = act()
                .into_iter()
                .map(|c| (c.open_sessions, c.waiting_on_human))
                .collect();
            assert_eq!(counts, [(1, 0), (1, 1), (0, 0)]);
        }

        #[test]
        fn then_each_carries_its_reference() {
            assert_eq!(act()[0].reference, "orcnotes://busy");
        }
    }
}

mod given_entries_needing_the_human_in_two_workspaces {
    use super::*;

    // e1 then e2 asked in "test"; later e1 asked in "other".
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let home = test.workspace.clone();
        let s1 = start_session(&mut test, "s1");
        add_asked(&mut test, &home, &s1, "First");
        add_entry(&mut test, &s1, "Not asked", "work", "todo");
        add_asked(&mut test, &home, &s1, "Second");
        let other = named_workspace(&mut test, "other");
        let o1 = test.write(|tx| session::start(tx, &other, "o1", "claude-code"));
        add_asked(&mut test, &other, &o1, "Elsewhere");
        test
    }

    mod when_waiting_on_you_is_read {
        use super::*;

        fn act() -> overview::Waiting {
            let mut test = setup();
            test.read(overview::waiting_on_you)
        }

        #[test]
        fn then_the_total_counts_both_workspaces() {
            assert_eq!(act().total, 3);
        }

        #[test]
        fn then_each_lists_under_its_workspace_most_recently_changed_first() {
            let groups: Vec<(String, Vec<String>)> = act()
                .workspaces
                .into_iter()
                .map(|g| {
                    (
                        g.workspace,
                        g.entries.into_iter().map(|e| e.summary.title).collect(),
                    )
                })
                .collect();
            assert_eq!(
                groups,
                [
                    ("other".to_owned(), vec!["Elsewhere".to_owned()]),
                    (
                        "test".to_owned(),
                        vec!["Second".to_owned(), "First".to_owned()]
                    ),
                ]
            );
        }

        #[test]
        fn then_no_item_carries_the_note_text() {
            let json = serde_json::to_string(&act()).unwrap();
            assert!(!json.contains("Pick one."));
        }
    }
}

mod given_an_entry_asked_at_a_known_time {
    use super::*;

    // e1 asked in "test", its one version written on 10 December at 09:00.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let home = test.workspace.clone();
        let s1 = start_session(&mut test, "s1");
        add_asked(&mut test, &home, &s1, "Asked");
        test.write(|tx| {
            tx.execute(
                "UPDATE entry_versions SET written_at = '2026-12-10T09:00:00.000Z'",
                [],
            )?;
            Ok(())
        });
        test
    }

    mod when_waiting_on_you_is_read {
        use super::*;

        fn act() -> overview::Waiting {
            let mut test = setup();
            test.read(overview::waiting_on_you)
        }

        #[test]
        fn then_the_entry_carries_when_it_began_waiting() {
            let waiting = act();
            assert_eq!(
                waiting.workspaces[0].entries[0].waiting_since.as_deref(),
                Some("2026-12-10T09:00:00.000Z")
            );
        }
    }
}

mod given_a_workspace_with_105_versions_in_two_sessions {
    use super::*;

    // s1 adds 70 entries, then s2 adds 35.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let s1 = start_session(&mut test, "s1");
        for n in 1..=70 {
            add_entry(&mut test, &s1, &format!("One {n}"), "work", "todo");
        }
        let s2 = start_session(&mut test, "s2");
        for n in 1..=35 {
            add_entry(&mut test, &s2, &format!("Two {n}"), "work", "todo");
        }
        test
    }

    mod when_its_activity_is_read {
        use super::*;

        fn act() -> overview::ActivityPage {
            let mut test = setup();
            let workspace = test.workspace.clone();
            test.read(|tx| overview::activity(tx, &workspace, None, None))
        }

        #[test]
        fn then_the_newest_100_come_newest_first() {
            let page = act();
            let titles: Vec<&str> = [0, 99]
                .iter()
                .map(|&i| page.items[i].title.as_str())
                .collect();
            assert_eq!((page.items.len(), titles), (100, vec!["Two 35", "One 6"]));
        }

        #[test]
        fn then_each_names_its_entry_version_session_and_changes() {
            let first = act().items.remove(0);
            assert_eq!(
                (first.entry, first.version, first.session, first.changed),
                (
                    "e105".to_owned(),
                    1,
                    "s2".to_owned(),
                    vec!["created".to_owned()]
                )
            );
        }

        #[test]
        fn then_the_cursor_is_the_last_version_shown() {
            let page = act();
            assert_eq!(page.next_before, Some(page.items[99].version_id));
        }
    }

    mod when_the_next_page_is_read {
        use super::*;

        #[test]
        fn then_the_5_oldest_follow_with_no_further_page() {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let first = test.read(|tx| overview::activity(tx, &workspace, None, None));
            let next = test.read(|tx| overview::activity(tx, &workspace, None, first.next_before));
            let titles: Vec<String> = next.items.into_iter().map(|i| i.title).collect();
            assert_eq!(
                (titles, next.next_before),
                (
                    (1..=5)
                        .rev()
                        .map(|n| format!("One {n}"))
                        .collect::<Vec<_>>(),
                    None
                )
            );
        }
    }

    mod when_its_activity_is_filtered_to_s2 {
        use super::*;

        #[test]
        fn then_only_s2s_35_versions_show() {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let page = test.read(|tx| overview::activity(tx, &workspace, Some("s2"), None));
            assert_eq!(
                (
                    page.items.len(),
                    page.items.iter().all(|i| i.session == "s2")
                ),
                (35, true)
            );
        }
    }
}

mod given_an_entry_two_others_are_blocked_by {
    use super::*;

    mod when_what_it_blocks_is_read {
        use super::*;

        #[test]
        fn then_both_are_listed_by_id() {
            let mut test = TestWorkspace::new();
            let workspace = test.workspace.clone();
            let s1 = start_session(&mut test, "s1");
            let blocker = add_entry(&mut test, &s1, "Blocker", "work", "todo");
            let a = add_entry(&mut test, &s1, "A", "work", "todo");
            let b = add_entry(&mut test, &s1, "B", "work", "todo");
            add_entry(&mut test, &s1, "Unrelated", "work", "todo");
            for id in [&a.id, &b.id] {
                test.write(|tx| {
                    link::link(
                        tx,
                        &workspace,
                        &s1,
                        id,
                        link::LinkKind::BlockedBy,
                        &blocker.id,
                    )
                });
            }

            let blocked = test.read(|tx| overview::blocks(tx, &workspace, &blocker.id));

            let ids: Vec<String> = blocked.into_iter().map(|e| e.id).collect();
            assert_eq!(ids, [a.id, b.id]);
        }
    }
}

mod given_a_session_with_open_fog_f1_and_dismissed_fog_f2 {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let s1 = start_session(&mut test, "s1");
        test.write(|tx| fog::add(tx, &workspace, &s1, "Open question", None));
        test.write(|tx| fog::add(tx, &workspace, &s1, "Settled question", None));
        test.write(|tx| fog::dismiss(tx, &workspace, &s1, "f2", &reason("answered")));
        test
    }

    mod when_its_fog_items_are_read {
        use super::*;

        fn act() -> Vec<overview::FogView> {
            let mut test = setup();
            let workspace = test.workspace.clone();
            test.read(|tx| overview::fog_items(tx, &workspace))
        }

        #[test]
        fn then_both_are_listed_with_their_resolutions() {
            let found: Vec<(String, Option<String>, Option<String>)> = act()
                .into_iter()
                .map(|f| (f.id, f.resolution, f.reason))
                .collect();
            assert_eq!(
                found,
                [
                    ("f1".to_owned(), None, None),
                    (
                        "f2".to_owned(),
                        Some("dismissed".to_owned()),
                        Some("answered".to_owned())
                    ),
                ]
            );
        }

        #[test]
        fn then_the_dismissal_has_its_time() {
            assert!(act()[1].resolved_at.is_some());
        }
    }

    mod when_its_sessions_are_listed {
        use super::*;

        #[test]
        fn then_its_fog_count_is_1() {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let sessions = test.read(|tx| session::list(tx, &workspace, false));
            assert_eq!(sessions[0].fog_count, 1);
        }
    }
}

mod given_session_s1_with_103_log_lines {
    use super::*;

    // Line n says "Line n"; line 2 names e1.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let s1 = start_session(&mut test, "s1");
        let e1 = add_entry(&mut test, &s1, "Named", "work", "todo");
        for n in 1..=103 {
            let entries = if n == 2 { vec![e1.id.clone()] } else { vec![] };
            test.write(|tx| log::add(tx, &workspace, &s1, &format!("Line {n}"), &entries));
        }
        test
    }

    mod when_its_log_is_read {
        use super::*;

        #[test]
        fn then_the_newest_100_lines_come_newest_first_with_a_cursor() {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let page = test.read(|tx| overview::session_log(tx, &workspace, "s1", None));
            assert_eq!(
                (
                    page.lines.len(),
                    page.lines[0].text.as_str(),
                    page.lines[99].text.as_str(),
                    page.next_before
                ),
                (100, "Line 103", "Line 4", Some(page.lines[99].row))
            );
        }
    }

    mod when_the_next_page_is_read {
        use super::*;

        #[test]
        fn then_the_oldest_3_follow_and_line_2_names_e1() {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let first = test.read(|tx| overview::session_log(tx, &workspace, "s1", None));
            let next =
                test.read(|tx| overview::session_log(tx, &workspace, "s1", first.next_before));
            let lines: Vec<(String, Vec<String>)> = next
                .lines
                .into_iter()
                .map(|l| (l.text, l.entries))
                .collect();
            assert_eq!(
                (lines, next.next_before),
                (
                    vec![
                        ("Line 3".to_owned(), vec![]),
                        ("Line 2".to_owned(), vec!["e1".to_owned()]),
                        ("Line 1".to_owned(), vec![]),
                    ],
                    None
                )
            );
        }
    }
}

mod given_a_log_whose_older_lines_may_have_been_removed {
    use super::*;

    /// `s1`, which started 50 days ago, with `lines` new lines and a retro.
    fn setup(lines: usize) -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let s1 = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        for n in 1..=lines {
            test.write(|tx| log::add(tx, &workspace, &s1, &format!("Line {n}"), &[]));
        }
        let started = clock::seconds_ago(50 * 86_400);
        test.write(|tx| {
            tx.execute("UPDATE sessions SET created_at = ?1", [started])?;
            retro::record(tx, &workspace, &s1, "Learned.", &retro::NewLinks::default())
        });
        test
    }

    fn page(test: &mut TestWorkspace, before: Option<i64>) -> overview::SessionLogPage {
        let workspace = test.workspace.clone();
        test.read(|tx| overview::session_log(tx, &workspace, "s1", before))
    }

    #[test]
    fn when_its_last_page_is_read_then_it_gives_the_time() {
        let mut test = setup(1);
        let page = page(&mut test, None);
        let days = page
            .removed_before
            .and_then(|time| clock::seconds_since(&time))
            .map(|secs| secs / 86_400);
        assert_eq!(days, Some(30));
    }

    #[test]
    fn when_a_page_before_the_last_is_read_then_it_says_nothing_of_it() {
        let mut test = setup(101);
        assert_eq!(page(&mut test, None).removed_before, None);
    }
}
