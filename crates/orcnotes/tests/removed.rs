//! What the CLI says about deleted work that has been removed for good
//! (prune-old-work FR-017).

mod support;

use orcnotes_core::{Store, removal};
use serde_json::{Value, json};
use support::Env;
use support::linked::{ORIGIN, linked, working};
use support::sync_service::SyncService;

mod given_an_entry_removed_for_good_and_a_finished_one_it_blocked {
    use super::*;

    /// e1 is gone, deleted on 3 January 2026; e2, which it blocked, stays.
    fn setup() -> Env {
        let env = Env::with_session();
        for title in ["the first", "the second"] {
            env.write(&[
                "entry",
                "add",
                title,
                "--workflow",
                "work",
                "--status",
                "doing",
            ]);
        }
        env.write(&["entry", "link", "e2", "--blocked-by", "e1"]);
        env.write(&["entry", "status", "e1", "done"]);
        env.write(&["entry", "status", "e2", "done"]);
        env.write(&["entry", "delete", "e1", "--reason", "shipped"]);
        env.sql("UPDATE entries SET deleted_at = '2026-01-03T09:00:00.000Z' WHERE number = 1");
        Store::open(&env.data)
            .unwrap()
            .write(removal::remove_due)
            .unwrap();
        env
    }

    /// The refusal of the command `args`: its code, message, and details.
    fn refusal(args: &[&str]) -> Value {
        setup().json(args)["error"].clone()
    }

    #[test]
    fn when_it_is_shown_then_the_refusal_says_when_it_was_deleted() {
        let error = refusal(&["entry", "show", "e1"]);
        assert_eq!(
            (&error["code"], &error["message"], &error["details"]),
            (
                &json!("ENTRY_REMOVED"),
                &json!("e1 was deleted on 3 January 2026 and has been removed for good"),
                &json!({"entry": "e1", "deleted_at": "2026-01-03T09:00:00.000Z"})
            )
        );
    }

    #[test]
    fn when_its_reference_is_shown_then_it_is_refused_as_removed() {
        let error = refusal(&["show", "orcnotes://repo/entry/e1"]);
        assert_eq!(error["code"], "ENTRY_REMOVED");
    }

    #[test]
    fn when_its_history_is_listed_then_it_is_refused_as_removed() {
        let error = refusal(&["entry", "history", "e1"]);
        assert_eq!(error["code"], "ENTRY_REMOVED");
    }

    #[test]
    fn when_it_is_restored_then_it_is_refused_as_removed() {
        let error = refusal(&[
            "--session",
            "s1",
            "entry",
            "restore",
            "e1",
            "--reason",
            "needed",
        ]);
        assert_eq!(error["code"], "ENTRY_REMOVED");
    }

    #[test]
    fn when_the_one_that_stays_is_shown_then_it_names_its_blocker_as_deleted() {
        let run = setup().ok(&["entry", "show", "e2"]);
        assert!(run.stdout.contains("e1 (deleted)"), "{}", run.stdout);
    }

    #[test]
    fn when_the_reference_of_the_one_that_stays_is_shown_then_it_names_its_blocker_as_deleted() {
        let run = setup().ok(&["show", "orcnotes://repo/entry/e2"]);
        assert!(run.stdout.contains("e1 (deleted)"), "{}", run.stdout);
    }

    #[test]
    fn when_changes_are_listed_then_one_line_says_how_many_entries_were_removed() {
        let run = setup().ok(&["changes", "--since", "1h"]);
        let lines: Vec<&str> = run
            .stdout
            .lines()
            .filter(|line| line.contains("removed for good"))
            .collect();
        assert_eq!(lines, vec!["1 deleted entry was removed for good."]);
    }

    #[test]
    fn when_changes_are_listed_as_json_then_they_count_the_removed_entries() {
        let changes = setup().json(&["changes", "--since", "1h"]);
        assert_eq!(changes["data"]["removed_entries"], 1);
    }
}

/// The refusal is this machine's own to give: the other's `e1` is another
/// entry.
mod given_a_linked_project_whose_two_machines_have_an_e1_and_this_ones_removed {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        working(&service, "mac", Some(ORIGIN));
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        pc.write(&["entry", "status", "e1", "dropped", "--reason", "not needed"]);
        pc.write(&["entry", "delete", "e1", "--reason", "not needed"]);
        pc.sql("UPDATE entries SET deleted_at = '2026-01-03T09:00:00.000Z' WHERE number = 1");
        Store::open(&pc.data)
            .unwrap()
            .write(removal::remove_due)
            .unwrap();
        (service, pc)
    }

    #[track_caller]
    fn assert_refused(args: &[&str]) {
        let (_service, pc) = setup();
        let read = pc.json(args);
        assert_eq!(read["error"]["code"], "ENTRY_REMOVED", "{read}");
    }

    #[test]
    fn when_it_is_shown_then_it_is_refused_as_removed() {
        assert_refused(&["entry", "show", "e1"]);
    }

    #[test]
    fn when_its_history_is_listed_then_it_is_refused_as_removed() {
        assert_refused(&["entry", "history", "e1"]);
    }

    #[test]
    fn when_two_of_its_versions_are_compared_then_it_is_refused_as_removed() {
        assert_refused(&["entry", "diff", "e1", "1", "2"]);
    }

    #[test]
    fn when_its_children_are_listed_then_it_is_refused_as_removed() {
        assert_refused(&["entry", "list", "--parent", "e1"]);
    }

    #[test]
    fn when_the_other_machines_reference_is_shown_then_it_shows_that_machines() {
        let (_service, pc) = setup();
        let shown = pc.json(&["show", "orcnotes://mac@repo/entry/e1"]);
        assert_eq!(
            shown["data"]["entry"]["title"], "Ship mac's parser",
            "{shown}"
        );
    }
}

mod given_a_machine_on_no_sync_service_and_an_entry_deleted_14_days_ago {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "the first",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "status", "e1", "done"]);
        env.write(&["entry", "delete", "e1", "--reason", "shipped"]);
        env.sql("DELETE FROM sync_state WHERE key = 'removal_looked_at'");
        env.sql(&format!(
            "UPDATE entries SET deleted_at = '{}'",
            orcnotes_core::clock::seconds_ago(removal::AFTER_DAYS * 86_400)
        ));
        env
    }

    #[test]
    fn when_a_session_writes_then_the_entry_is_removed_for_good() {
        let env = setup();

        env.write(&["log", "add", "still here"]);

        let error = env.json(&["entry", "show", "e1"])["error"].clone();
        assert_eq!(error["code"], "ENTRY_REMOVED");
    }

    #[test]
    fn when_a_session_reads_then_the_entry_can_still_be_restored() {
        let env = setup();

        env.ok(&["entry", "list"]);

        env.write(&["entry", "restore", "e1", "--reason", "needed"]);
    }
}
