//! Work deleted 14 days ago leaves the machine it belongs to, the service, and
//! the other machines' copies, down to the bytes of their files, whatever
//! stops or comes back meanwhile (prune-old-work AC-003 to AC-007, NFR-002).

mod support;

use serde_json::Value;
use support::linked::{connect_with, linked};
use support::machines::{
    DELETED, Machine, a_text, assert_same, last_seq_of, reports, times_in_files,
};
use support::sync_service::SyncService;

const DAY: i64 = 24 * 60 * 60;

mod given_work_deleted_14_days_ago_that_another_machine_holds {
    use super::*;

    fn setup() -> (SyncService, Machine, Machine) {
        let (service, mac, other) = deleted_work();
        mac.deleted_since(14 * DAY);
        (service, mac, other)
    }

    #[test]
    fn when_its_machine_syncs_now_then_its_own_files_hold_none_of_it() {
        let (_service, mac, _) = setup();
        mac.sync();
        assert_eq!(times_in_files(&mac.env.data, DELETED), 0);
    }

    #[test]
    fn when_its_machine_syncs_now_then_the_services_files_hold_none_of_it() {
        let (service, mac, _) = setup();
        mac.sync();
        assert_eq!(times_in_the_services_files(&service), 0);
    }

    #[test]
    fn when_the_other_machine_syncs_now_after_it_then_its_copys_files_hold_none_of_it() {
        let (_service, mac, other) = setup();
        mac.sync();
        other.sync();
        assert_eq!(times_in_files(&other.copy_of(&mac), DELETED), 0);
    }

    #[test]
    fn when_its_machine_syncs_now_then_the_rest_of_its_work_reads_as_before() {
        let (_service, mac, _) = setup();
        let before = the_rest(&mac, &[]);
        mac.sync();
        assert_reads_as(&the_rest(&mac, &[]), &before);
    }

    #[test]
    fn when_both_sync_now_then_the_rest_reads_as_before_on_the_other_machine() {
        let (_service, mac, other) = setup();
        let on_the_other = || the_rest(&other, &["--workspace", "repo", "--machine", "mac"]);
        let before = on_the_other();
        mac.sync();
        other.sync();
        assert_reads_as(&on_the_other(), &before);
    }
}

/// AC-006, and the 14 days on both sides of the limit.
mod given_deleted_work_on_every_machine {
    use super::*;

    const RESTORED: &str = "SELECT title FROM entries WHERE title LIKE 'zebra%' \
                            AND deleted_at IS NULL";

    #[test]
    fn when_its_machine_syncs_now_a_minute_under_14_days_after_then_the_entry_can_still_be_restored()
     {
        let (_service, mac, _, entry) = deleted_work_named();
        mac.deleted_since(14 * DAY - 60);
        mac.sync();
        let restored = restore(&mac, &entry);
        assert_eq!(restored["ok"], true, "{restored}");
    }

    #[test]
    fn when_its_machine_syncs_now_14_days_after_then_the_entry_cant_be_restored() {
        let (_service, mac, _, entry) = deleted_work_named();
        mac.deleted_since(14 * DAY);
        mac.sync();
        let refused = restore(&mac, &entry);
        assert_eq!(refused["error"]["code"], "ENTRY_REMOVED", "{refused}");
    }

    /// The session deleted with it goes, so the restored entry meets a removal
    /// and the full copy that carries it.
    fn restored(ago: i64) -> (SyncService, Machine, Machine) {
        let (service, mac, away, entry) = deleted_work_named();
        mac.deleted_since(ago);
        let restored = restore(&mac, &entry);
        assert_eq!(restored["ok"], true, "{restored}");
        mac.deleted_since(15 * DAY);
        mac.sync();
        away.sync();
        (service, mac, away)
    }

    #[test]
    fn when_the_entry_is_restored_on_day_13_then_a_removal_leaves_it() {
        let (_service, mac, _) = restored(13 * DAY);
        assert_eq!(a_text(&mac.env.data, RESTORED), "zebra plan");
    }

    #[test]
    fn when_the_entry_is_restored_on_day_13_then_a_machine_that_was_away_has_it_after_the_removal()
    {
        let (_service, mac, away) = restored(13 * DAY);
        assert_eq!(a_text(&away.copy_of(&mac), RESTORED), "zebra plan");
    }

    /// Nothing has removed it yet, so it can come back, however late.
    #[test]
    fn when_the_entry_is_restored_after_14_days_and_before_the_removal_then_the_removal_leaves_it()
    {
        let (_service, mac, _) = restored(14 * DAY + 60);
        assert_eq!(a_text(&mac.env.data, RESTORED), "zebra plan");
    }

    #[test]
    fn when_the_entry_is_restored_after_14_days_and_before_the_removal_then_a_machine_that_was_away_has_it()
     {
        let (_service, mac, away) = restored(14 * DAY + 60);
        assert_eq!(a_text(&away.copy_of(&mac), RESTORED), "zebra plan");
    }
}

/// AC-003. The box ended partway through the changes that go, holding some of
/// the deleted work, and wrote for itself while it was away.
mod given_a_machine_that_stopped_partway_through_work_removed_since {
    use super::*;

    fn act() -> (SyncService, Machine, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let away = Machine::working(&service, "box");
        // The box holds some of the deleted work before it ends: how much it
        // keeps of the page it ends in depends on how fast it applies it.
        let add = ["entry", "add", "zebra draft", "--workflow", "work"];
        let doing = [
            "--status",
            "doing",
            "--next-step",
            "zebra",
            "--next-by",
            "agent",
        ];
        let draft = mac.env.write(&[&add[..], &doing].concat());
        let draft = draft["data"]["entry"]["id"].as_str().unwrap();
        mac.env.write(&["entry", "status", draft, "done"]);
        mac.env
            .write(&["entry", "delete", draft, "--reason", "zebra dropped"]);
        mac.sync();
        away.sync();
        mac.delete_work();
        mac.sync();
        let partway = last_seq_of(&service, &mac) - 60;
        away.end_at(&format!("applied:{partway}"));
        assert!(times_in_files(&away.copy_of(&mac), DELETED) > 0);
        away.make_changes(5);
        reports(&service, "0.10.0");
        mac.deleted_since(20 * DAY);
        mac.sync();
        (service, mac, away)
    }

    #[test]
    fn when_it_returns_then_it_holds_the_same_work() {
        let (_service, mac, away) = act();
        away.sync();
        assert_same(&away.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_it_returns_then_its_copys_files_hold_none_of_what_was_removed() {
        let (_service, mac, away) = act();
        away.sync();
        assert_eq!(times_in_files(&away.copy_of(&mac), DELETED), 0);
    }

    #[test]
    fn when_it_returns_then_its_own_changes_reach_the_machine_that_removed_the_work() {
        let (_service, mac, away) = act();
        away.sync();
        mac.sync();
        assert_same(&mac.work_of(&away), &away.work());
    }
}

/// AC-004, with a removal in the round. The backup's own old changes go with
/// the next ask, so only what the mac sends again could bring the work back.
mod given_a_service_restored_from_a_backup_after_a_removal {
    use super::*;

    /// One made before the work was sent at all: the mac sends what the
    /// service lost again.
    fn made_before_the_work() -> (SyncService, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        mac.sync();
        let backup = mac.env.root.path().join("service.db");
        service.back_up(&backup);
        mac.delete_work();
        mac.sync();
        reports(&service, "0.10.0");
        mac.deleted_since(14 * DAY);
        mac.sync();
        service.restore(&backup);
        mac.sync();
        (service, mac)
    }

    #[test]
    fn when_it_was_made_before_the_work_then_none_of_it_is_sent_again() {
        let (service, _mac) = made_before_the_work();
        assert_eq!(times_in_the_services_files(&service), 0);
    }

    #[test]
    fn when_it_was_made_before_the_work_then_a_new_machine_ends_with_the_same_work() {
        let (service, mac) = made_before_the_work();
        assert_a_new_machine_holds_the_work_of(&service, &mac);
    }

    /// One made once the copy without the work was sent, before the ask.
    fn made_between_the_copy_and_the_drop() -> (SyncService, Machine, Machine) {
        let (service, mac, other) = deleted_work();
        mac.deleted_since(14 * DAY);
        mac.end_at("round:sent");
        let backup = mac.env.root.path().join("service.db");
        service.back_up(&backup);
        reports(&service, "0.10.0");
        mac.sync();
        service.restore(&backup);
        reports(&service, "0.10.0");
        mac.a_day_later();
        mac.sync();
        other.sync();
        (service, mac, other)
    }

    #[test]
    fn when_it_was_made_before_the_drop_then_the_next_days_ask_leaves_none_of_it_there() {
        let (service, ..) = made_between_the_copy_and_the_drop();
        assert_eq!(times_in_the_services_files(&service), 0);
    }

    #[test]
    fn when_it_was_made_before_the_drop_then_a_new_machine_ends_with_the_same_work() {
        let (service, mac, _) = made_between_the_copy_and_the_drop();
        assert_a_new_machine_holds_the_work_of(&service, &mac);
    }

    #[test]
    fn when_it_was_made_before_the_drop_then_another_machines_copys_files_hold_none_of_it() {
        let (_service, mac, other) = made_between_the_copy_and_the_drop();
        assert_eq!(times_in_files(&other.copy_of(&mac), DELETED), 0);
    }
}

/// AC-005. The removal and the round's copies are one transaction, so the
/// first point a kill can leave is after both.
mod given_a_removal_that_is_killed {
    use super::*;

    /// The mac's run ends at `point`, and its next one is let finish.
    fn assert_finished_after(point: &str) {
        let (service, mac, _) = deleted_work();
        mac.deleted_since(14 * DAY);
        mac.end_at(point);
        reports(&service, "0.10.0");
        mac.sync();
        let left = (
            times_in_files(&mac.env.data, DELETED),
            times_in_the_services_files(&service),
        );
        assert_eq!(left, (0, 0), "(the mac's files, the service's)");
        assert_a_new_machine_holds_the_work_of(&service, &mac);
    }

    #[test]
    fn when_it_ends_once_the_removal_is_recorded_then_the_next_run_finishes_it() {
        assert_finished_after("round:recorded");
    }

    #[test]
    fn when_it_ends_once_the_copies_are_sent_then_the_next_run_finishes_it() {
        assert_finished_after("round:sent");
    }

    #[test]
    fn when_it_ends_once_the_service_dropped_the_work_then_the_next_run_finishes_it() {
        assert_finished_after("round:dropped");
    }

    #[test]
    fn when_it_ends_before_the_space_is_cleared_then_the_next_run_finishes_it() {
        assert_finished_after("round:emptied");
    }

    /// The other machine ends as it takes the copy without the work.
    #[test]
    fn when_another_machine_ends_as_it_applies_the_copy_then_its_next_run_finishes_it() {
        let (service, mac, other) = deleted_work();
        mac.deleted_since(14 * DAY);
        mac.sync();
        other.end_at(&format!("applied:{}", last_seq_of(&service, &mac)));
        other.sync();
        assert_same(&other.work_of(&mac), &mac.work());
        assert_eq!(times_in_files(&other.copy_of(&mac), DELETED), 0);
    }
}

/// The service hasn't answered yet, so the mac's outbox still holds the work.
mod given_a_removal_whose_round_is_sent_and_not_yet_confirmed {
    use super::*;
    use orcnotes_core::sync::settings::Files;

    /// Clears the mac's space, as a sync does at its end.
    fn act() -> (SyncService, Machine) {
        let (service, mac, _) = deleted_work();
        mac.deleted_since(14 * DAY);
        mac.end_at("round:sent");
        let failed = orcnotes::copies::clear_space(&Files::in_dir(&mac.env.data));
        assert_eq!(failed, None);
        (service, mac)
    }

    #[test]
    fn when_the_space_is_cleared_then_the_clearing_stays_owed() {
        let (_service, mac) = act();
        let owed = "SELECT COUNT(*) || '' FROM sync_state WHERE key = 'space_owed'";
        assert_eq!(a_text(&mac.env.data, owed), "1");
    }

    #[test]
    fn when_the_space_is_cleared_and_the_service_confirms_then_the_next_clearing_leaves_none_of_it()
    {
        let (service, mac) = act();
        assert!(times_in_files(&mac.env.data, DELETED) > 0);
        reports(&service, "0.10.0");
        mac.sync();
        assert_eq!(times_in_files(&mac.env.data, DELETED), 0);
    }
}

/// The mac was offline when it removed the work, three days ago, so its copy
/// without it reaches the box now.
mod given_a_removal_three_days_ago_whose_copy_arrives_now {
    use super::*;

    fn setup() -> (Machine, Machine, SyncService) {
        let (service, mac, other) = deleted_work();
        mac.deleted_since(17 * DAY);
        orcnotes_core::Store::open(&mac.env.data)
            .unwrap()
            .write(orcnotes_core::removal::remove_due)
            .unwrap();
        mac.env.sql(&format!(
            "UPDATE entries SET updated_at = '{}' WHERE title = '(removed)'",
            orcnotes_core::clock::seconds_ago(3 * DAY)
        ));
        mac.replace_its_changes();
        other.sync();
        (mac, other, service)
    }

    #[test]
    fn when_the_other_machine_lists_the_last_hours_changes_then_it_counts_the_entry() {
        let (_mac, other, _service) = setup();
        assert_eq!(counted(&other), 1);
    }

    #[test]
    fn when_a_newer_copy_arrives_two_hours_later_then_it_doesnt_count_the_entry_again() {
        let (mac, other, _service) = setup();
        arrived_two_hours_ago(&other, &mac);
        mac.replace_its_changes();
        other.sync();
        assert_eq!(counted(&other), 0);
    }
}

/// The rename gives the removed entry a new version, and its session goes
/// after that.
mod given_an_entry_removed_two_hours_ago_whose_status_was_renamed_since {
    use super::*;

    #[test]
    fn when_its_session_is_removed_too_then_another_machine_doesnt_count_the_entry_again() {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let other = Machine::reading(&service, "box");
        let in_lane = |args: &[&str]| mac.env.in_process(&[&["--session", "lane"], args].concat());
        mac.env
            .ok(&["session", "start", "lane", "--harness", "claude-code"]);
        mac.env.settle_first_checkpoint("lane");
        mac.env.ack_pending("lane");
        let add = ["entry", "add", "Goes", "--workflow", "work"];
        let doing = ["--status", "doing", "--next-step", "Go.", "--next-by"];
        in_lane(&[&add[..], &doing, &["agent"]].concat());
        let goes = "SELECT 'e' || number FROM entries WHERE title = 'Goes'";
        let goes = a_text(&mac.env.data, goes);
        in_lane(&["entry", "status", &goes, "done"]);
        in_lane(&["entry", "delete", &goes, "--reason", "Shipped."]);
        remove_what_was_deleted(&mac);
        mac.replace_its_changes();
        other.sync();
        arrived_two_hours_ago(&other, &mac);

        mac.env
            .write(&["workflow", "status", "rename", "work", "done", "shipped"]);
        mac.env.ack_close("lane");
        mac.env.ok(&["session", "close", "lane"]);
        let words = ["--user-said", "Delete it.", "--reason", "Done."];
        mac.env
            .ok(&[&["session", "delete", "lane"][..], &words].concat());
        remove_what_was_deleted(&mac);
        mac.replace_its_changes();
        other.sync();

        assert_eq!(counted(&other), 0);
    }

    fn remove_what_was_deleted(mac: &Machine) {
        mac.deleted_since(14 * DAY);
        orcnotes_core::Store::open(&mac.env.data)
            .unwrap()
            .write(orcnotes_core::removal::remove_due)
            .unwrap();
    }
}

/// AC-007 in a linked project: each machine judges and removes only its own
/// part, and the project reads as before.
mod given_a_linked_project_whose_two_machines_each_deleted_work {
    use super::*;

    /// The mac's is due, and the pc's was deleted `ago` seconds ago.
    fn setup(ago: i64) -> (SyncService, Machine, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let pc = Machine::working(&service, "pc");
        mac.sync();
        pc.sync();
        linked(&pc.env);
        for machine in [&mac, &pc] {
            keep_some(machine);
            machine.delete_work();
            machine.sync();
        }
        mac.sync();
        reports(&service, "0.10.0");
        mac.deleted_since(14 * DAY);
        pc.deleted_since(ago);
        (service, mac, pc)
    }

    /// Each syncs once the other has removed what it had due.
    fn sync_both(service: &SyncService, mac: &Machine, pc: &Machine) {
        for machine in [mac, pc, mac] {
            reports(service, "0.10.0");
            machine.sync();
        }
    }

    #[test]
    fn when_only_one_machines_is_due_then_the_others_stays_on_it() {
        let (service, mac, pc) = setup(13 * DAY);
        sync_both(&service, &mac, &pc);
        let kept = "SELECT title FROM entries WHERE title LIKE 'zebra%'";
        assert_eq!(a_text(&pc.env.data, kept), "zebra plan");
    }

    #[test]
    fn when_only_one_machines_is_due_then_the_others_stays_in_the_copy_of_it() {
        let (service, mac, pc) = setup(13 * DAY);
        sync_both(&service, &mac, &pc);
        let kept = "SELECT title FROM entries WHERE title LIKE 'zebra%'";
        assert_eq!(a_text(&mac.copy_of(&pc), kept), "zebra plan");
    }

    #[test]
    fn when_both_are_due_then_no_file_of_either_machine_holds_any() {
        let (service, mac, pc) = setup(14 * DAY);
        sync_both(&service, &mac, &pc);
        let files = [
            mac.env.data.clone(),
            mac.copy_of(&pc),
            pc.env.data.clone(),
            pc.copy_of(&mac),
        ];
        assert_eq!(files.map(|dir| times_in_files(&dir, DELETED)), [0; 4]);
    }

    #[test]
    fn when_both_are_due_then_the_rest_of_the_project_reads_as_before() {
        let (service, mac, pc) = setup(14 * DAY);
        let before = the_rest(&pc, &[]);
        sync_both(&service, &mac, &pc);
        assert_reads_as(&the_rest(&pc, &[]), &before);
    }

    #[test]
    fn when_both_are_due_then_the_projects_changes_count_the_entries_of_both() {
        let (service, mac, pc) = setup(14 * DAY);
        sync_both(&service, &mac, &pc);
        let changes = pc.env.json(&["changes", "--since", "1h"]);
        assert_eq!(changes["data"]["removed_entries"], 2, "{changes}");
    }
}

/// A machine on no sync service, whose first write of the day removes.
mod given_a_machine_on_no_sync_service_whose_work_was_deleted_14_days_ago {
    use super::*;

    fn setup() -> (Machine, String) {
        let mac = Machine::alone();
        keep_some(&mac);
        let entry = mac.delete_work();
        mac.deleted_since(14 * DAY);
        mac.env
            .sql("DELETE FROM sync_state WHERE key = 'removal_looked_at'");
        (mac, entry)
    }

    /// Any write will do: this one changes nothing the tests read.
    fn write(mac: &Machine) {
        mac.env
            .write(&["friction", "add", "shell", "--key", "shell:quote"]);
    }

    #[test]
    fn when_it_writes_then_its_files_hold_none_of_it() {
        let (mac, _) = setup();
        write(&mac);
        assert_eq!(times_in_files(&mac.env.data, DELETED), 0);
    }

    #[test]
    fn when_it_writes_then_the_rest_of_its_work_reads_as_before() {
        let (mac, _) = setup();
        let before = the_rest(&mac, &[]);
        write(&mac);
        assert_reads_as(&the_rest(&mac, &[]), &before);
    }

    /// The write that would remove it is the restore, which commits first.
    #[test]
    fn when_that_write_restores_the_entry_then_it_stays() {
        let (mac, entry) = setup();
        restore(&mac, &entry);
        let shown = mac.env.json(&["entry", "show", &entry]);
        assert_eq!(shown["data"]["entry"]["title"], "zebra plan", "{shown}");
    }

    #[test]
    fn when_it_connects_after_the_removal_then_the_service_never_holds_any_of_it() {
        let (mut mac, _) = setup();
        write(&mac);
        let service = SyncService::start();
        mac.connect(&service, "mac");
        mac.sync();
        assert_eq!(times_in_the_services_files(&service), 0);
    }
}

/// Its share waits to be sent, and nothing on it says that it's connected. A
/// connect that hasn't saved its settings yet looks the same to another
/// process.
mod given_a_first_connect_that_shared_deleted_work_due_and_couldnt_save_its_settings {
    use super::*;

    /// The share was made `ago` seconds ago.
    fn setup(ago: i64) -> (SyncService, Machine, String) {
        let service = SyncService::start();
        let mut mac = Machine::alone();
        let entry = mac.delete_work();
        mac.deleted_since(14 * DAY);
        let (uid, token) = service.add_machine("mac");
        let in_the_way = mac.env.data.join("sync-token");
        std::fs::create_dir(&in_the_way).unwrap();
        let connect = ["sync", "connect", &service.url(), "--token", &token];
        let refused = mac
            .env
            .json(&[&connect[..], &["--share-workspaces"]].concat());
        assert_eq!(refused["ok"], false, "{refused}");
        std::fs::remove_dir(&in_the_way).unwrap();
        mac.uid = uid;
        mac.env.sql(&format!(
            "UPDATE sync_outbox SET recorded_at = '{}';
             DELETE FROM sync_state WHERE key = 'removal_looked_at'",
            orcnotes_core::clock::seconds_ago(ago)
        ));
        (service, mac, entry)
    }

    fn write(mac: &Machine) {
        mac.env.write(&["log", "add", "Still here."]);
    }

    #[track_caller]
    fn assert_connecting_again_sends_its_work(service: &SyncService, mac: &Machine) {
        connect_with(&mac.env, service, &service.new_token(&mac.uid));
        mac.sync();
        assert_a_new_machine_holds_the_work_of(service, mac);
    }

    #[test]
    fn when_it_writes_under_an_hour_after_the_share_then_the_entry_can_still_be_restored() {
        let (_service, mac, entry) = setup(3_600 - 60);
        write(&mac);
        let restored = restore(&mac, &entry);
        assert_eq!(restored["ok"], true, "{restored}");
    }

    #[test]
    fn when_it_writes_under_an_hour_after_the_share_and_connects_again_then_its_work_is_sent() {
        let (service, mac, _) = setup(3_600 - 60);
        write(&mac);
        assert_connecting_again_sends_its_work(&service, &mac);
    }

    #[test]
    fn when_it_writes_an_hour_after_the_share_then_the_entry_cant_be_restored() {
        let (_service, mac, entry) = setup(3_600);
        write(&mac);
        let refused = restore(&mac, &entry);
        assert_eq!(refused["error"]["code"], "ENTRY_REMOVED", "{refused}");
    }

    #[test]
    fn when_it_writes_an_hour_after_the_share_and_connects_again_then_its_work_is_sent() {
        let (service, mac, _) = setup(3_600);
        write(&mac);
        assert_connecting_again_sends_its_work(&service, &mac);
    }
}

/// The mac, whose deleted work the box and the service hold, and every machine
/// on the first release that reads full copies.
fn deleted_work() -> (SyncService, Machine, Machine) {
    let (service, mac, other, _) = deleted_work_named();
    (service, mac, other)
}

/// [`deleted_work`], with the ID of the deleted entry.
fn deleted_work_named() -> (SyncService, Machine, Machine, String) {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    let other = Machine::reading(&service, "box");
    keep_some(&mac);
    let entry = mac.delete_work();
    mac.sync();
    other.sync();
    assert!(times_in_files(&other.copy_of(&mac), DELETED) > 0);
    reports(&service, "0.10.0");
    (service, mac, other, entry)
}

/// Gives a machine work of every kind that stays: a linked entry with
/// versions, a next step marked at a log line, and open fog.
fn keep_some(machine: &Machine) {
    let env = &machine.env;
    env.write(&["log", "add", "A line that stays."]);
    env.write(&["entry", "edit", "e1", "--body", "What stays."]);
    env.write(&["entry", "status", "e1", "doing"]);
    env.write(&["fog", "add", "Which port?", "--entry", "e1"]);
    let add = ["entry", "add", "Stays too", "--workflow", "work"];
    env.write(&[&add[..], &["--status", "todo", "--related-to", "e1"]].concat());
}

/// Everything that stays, as the CLI's reads tell it with `on`: every entry
/// that isn't deleted, the first one's own page and history, the fog, the log,
/// and the sessions. Not how fresh a copy is, nor what counts the session's
/// writes, which the tests' own steps change.
fn the_rest(machine: &Machine, on: &[&str]) -> String {
    let reads: [&[&str]; 6] = [
        &["entry", "list", "--all"],
        &["entry", "show", "e1"],
        &["entry", "history", "e1"],
        &["map"],
        &["log"],
        &["session", "list"],
    ];
    reads
        .iter()
        .map(|read| {
            let mut told = machine.env.json(&[read, on].concat());
            assert_eq!(told["ok"], true, "{read:?}: {told}");
            serde_json::to_string_pretty(&told["data"].take()).unwrap()
        })
        .flat_map(|told| told.lines().map(str::to_owned).collect::<Vec<_>>())
        .filter(|line| {
            let own = ["as_of", "last_activity_at", "write_count"];
            !own.iter().any(|key| line.contains(&format!("\"{key}\":")))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `now` is what was read `before`, showing the first lines that differ when
/// it isn't.
fn assert_reads_as(now: &str, before: &str) {
    let lines = now.lines().zip(before.lines());
    let differs: Vec<_> = lines
        .filter(|(now, before)| now != before)
        .take(5)
        .collect();
    assert_eq!(differs, [], "(now, before)");
    assert_eq!(now.len(), before.len());
}

/// How many of the mac's removed entries `other` counts over the last hour.
fn counted(other: &Machine) -> Value {
    let macs = ["--machine", "mac", "--workspace", "repo"];
    let changes = [&["changes", "--since", "1h"][..], &macs].concat();
    other.env.json(&changes)["data"]["removed_entries"].take()
}

/// Everything `other` holds of `mac` arrived two hours ago.
fn arrived_two_hours_ago(other: &Machine, mac: &Machine) {
    let copy = other.copy_of(mac).join("orcnotes.db");
    let arrived = "UPDATE entry_versions SET applied_at = ?1";
    rusqlite::Connection::open(copy)
        .unwrap()
        .execute(arrived, [orcnotes_core::clock::seconds_ago(2 * 3_600)])
        .unwrap();
}

fn restore(machine: &Machine, entry: &str) -> Value {
    let restore = ["--session", "s1", "entry", "restore", entry];
    let why = ["--reason", "It's needed after all."];
    machine.env.json(&[&restore[..], &why].concat())
}

fn times_in_the_services_files(service: &SyncService) -> usize {
    times_in_files(service.database().parent().unwrap(), DELETED)
}

fn assert_a_new_machine_holds_the_work_of(service: &SyncService, mac: &Machine) {
    let new = Machine::reading(service, "new");
    new.sync();
    assert_same(&new.work_of(mac), &mac.work());
}
