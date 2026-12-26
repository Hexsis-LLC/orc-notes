//! Old log lines and settled checkpoints leave the machine they belong to,
//! the service, and the other machines' copies, whatever stops or comes back
//! meanwhile (prune-old-work FR-014, AC-003 to AC-005, AC-007, AC-011).

mod support;

use support::Env;
use support::linked::linked;
use support::machines::{
    DELETED, Machine, a_text, assert_a_new_machine_holds_the_work_of, assert_reads_as, assert_same,
    last_seq_of, reports, times_in_files, times_in_the_services_files,
};
use support::old_log::{age_log, settle_a_checkpoint, write_log};
use support::sync_service::SyncService;

mod given_an_old_log_that_another_machine_holds {
    use super::*;

    #[test]
    fn when_its_machine_syncs_now_then_its_own_files_hold_no_old_line_note_or_details() {
        let (_service, mac, _) = old_work();
        mac.sync();
        assert_eq!(times_in_files(&mac.env.data, DELETED), 0);
    }

    #[test]
    fn when_its_machine_syncs_now_then_the_services_files_hold_none_of_it() {
        let (service, mac, _) = old_work();
        mac.sync();
        assert_eq!(times_in_the_services_files(&service), 0);
    }

    #[test]
    fn when_the_other_machine_syncs_now_after_it_then_its_copys_files_hold_none_of_it() {
        let (_service, mac, other) = old_work();
        mac.sync();
        other.sync();
        assert_eq!(times_in_files(&other.copy_of(&mac), DELETED), 0);
    }

    #[test]
    fn when_its_machine_syncs_now_then_the_rest_of_its_work_reads_as_before() {
        let (_service, mac, _) = old_work();
        let before = the_rest(&mac.env, &[]);
        mac.sync();
        assert_reads_as(&the_rest(&mac.env, &[]), &before);
    }

    #[test]
    fn when_both_sync_now_then_the_other_machine_holds_the_same_work() {
        let (_service, mac, other) = old_work();
        mac.sync();
        other.sync();
        assert_same(&other.work_of(&mac), &mac.work());
    }
}

/// AC-011: c1 is gone, and c2 keeps only its item about the unfinished e1.
mod given_a_copy_with_a_gap_in_the_checkpoints_and_one_partly_kept {
    use super::*;

    fn setup() -> (SyncService, Machine, Machine) {
        let (service, mac, other) = old_work();
        mac.sync();
        other.sync();
        assert_eq!(kept(&other.copy_of(&mac)), "2: 9, 3: 1");
        (service, mac, other)
    }

    #[test]
    fn when_the_next_checkpoint_opens_and_is_settled_then_the_copy_holds_it_too() {
        let (_service, mac, other) = setup();
        settle_a_checkpoint(&mac.env, 4);
        mac.sync();
        other.sync();
        assert_same(&other.work_of(&mac), &mac.work());
    }

    /// Each checkpoint of `s1` in `dir`, with its items.
    fn kept(dir: &std::path::Path) -> String {
        a_text(
            dir,
            "SELECT group_concat(number || ': ' || items, ', ') FROM (
                 SELECT c.number, group_concat(i.number) AS items
                   FROM checkpoints c JOIN checkpoint_items i ON i.checkpoint_id = c.id
                  GROUP BY c.id ORDER BY c.number)",
        )
    }
}

/// AC-003. The box ended partway through the old lines, wrote for itself
/// while it was away, and returns once the mac has opened its next checkpoint.
mod given_a_machine_that_stopped_partway_through_lines_removed_since {
    use super::*;

    fn act() -> (SyncService, Machine, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let away = Machine::working(&service, "box");
        write_lines(&mac);
        mac.sync();
        away.sync();
        write_lines(&mac);
        mac.sync();
        away.end_at(&format!("applied:{}", last_seq_of(&service, &mac) - 20));
        assert!(times_in_files(&away.copy_of(&mac), DELETED) > 0);
        away.make_changes(5);
        write_log(&mac.env);
        mac.sync();
        reports(&service, "0.10.0");
        age_log(&mac.env);
        mac.sync();
        settle_a_checkpoint(&mac.env, 4);
        mac.sync();
        away.sync();
        (service, mac, away)
    }

    #[test]
    fn when_it_returns_then_it_holds_the_same_work() {
        let (_service, mac, away) = act();
        assert_same(&away.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_it_returns_then_its_copys_files_hold_none_of_what_was_removed() {
        let (_service, mac, away) = act();
        assert_eq!(times_in_files(&away.copy_of(&mac), DELETED), 0);
    }

    #[test]
    fn when_it_returns_then_its_own_changes_reach_the_machine_that_removed_the_lines() {
        let (_service, mac, away) = act();
        mac.sync();
        assert_same(&mac.work_of(&away), &away.work());
    }
}

/// AC-004. The mac sends what the service lost again.
mod given_a_service_restored_from_a_backup_after_old_lines_went {
    use super::*;

    /// One made before the lines were sent at all.
    fn made_before_the_lines() -> (SyncService, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        mac.sync();
        let backup = mac.env.root.path().join("service.db");
        service.back_up(&backup);
        write_lines(&mac);
        write_log(&mac.env);
        mac.sync();
        reports(&service, "0.10.0");
        age_log(&mac.env);
        mac.sync();
        service.restore(&backup);
        mac.sync();
        (service, mac)
    }

    #[test]
    fn when_it_was_made_before_the_lines_then_none_of_them_is_sent_again() {
        let (service, _mac) = made_before_the_lines();
        assert_eq!(times_in_the_services_files(&service), 0);
    }

    #[test]
    fn when_it_was_made_before_the_lines_then_a_new_machine_ends_with_the_same_work() {
        let (service, mac) = made_before_the_lines();
        assert_a_new_machine_holds_the_work_of(&service, &mac);
    }

    /// One made once the copy without the lines was sent, before the ask.
    fn made_between_the_copy_and_the_drop() -> (SyncService, Machine) {
        let (service, mac, _) = old_work();
        mac.end_at("round:sent");
        let backup = mac.env.root.path().join("service.db");
        service.back_up(&backup);
        reports(&service, "0.10.0");
        mac.sync();
        service.restore(&backup);
        reports(&service, "0.10.0");
        mac.a_day_later();
        mac.sync();
        (service, mac)
    }

    #[test]
    fn when_it_was_made_before_the_drop_then_the_next_days_ask_leaves_none_of_them_there() {
        let (service, _mac) = made_between_the_copy_and_the_drop();
        assert_eq!(times_in_the_services_files(&service), 0);
    }

    #[test]
    fn when_it_was_made_before_the_drop_then_a_new_machine_ends_with_the_same_work() {
        let (service, mac) = made_between_the_copy_and_the_drop();
        assert_a_new_machine_holds_the_work_of(&service, &mac);
    }
}

/// AC-005.
mod given_a_removal_of_old_lines_that_is_killed {
    use super::*;

    /// The mac's run ends at `point`, and its next one is let finish.
    fn assert_finished_after(point: &str) {
        let (service, mac, _) = old_work();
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
    fn when_it_ends_once_the_service_dropped_the_lines_then_the_next_run_finishes_it() {
        assert_finished_after("round:dropped");
    }

    #[test]
    fn when_it_ends_before_the_space_is_cleared_then_the_next_run_finishes_it() {
        assert_finished_after("round:emptied");
    }

    #[test]
    fn when_another_machine_ends_as_it_applies_the_copy_then_its_next_run_finishes_it() {
        let (service, mac, other) = old_work();
        mac.sync();
        other.end_at(&format!("applied:{}", last_seq_of(&service, &mac)));
        other.sync();
        assert_same(&other.work_of(&mac), &mac.work());
        assert_eq!(times_in_files(&other.copy_of(&mac), DELETED), 0);
    }
}

/// AC-007 in a linked project.
mod given_a_linked_project_with_one_part_whose_log_is_old {
    use super::*;

    fn setup() -> (SyncService, Machine, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let pc = Machine::working(&service, "pc");
        mac.sync();
        pc.sync();
        linked(&pc.env);
        write_lines(&mac);
        write_log(&mac.env);
        for machine in [&mac, &pc, &mac] {
            machine.sync();
        }
        reports(&service, "0.10.0");
        age_log(&mac.env);
        (service, mac, pc)
    }

    #[test]
    fn when_both_sync_now_then_no_file_of_either_machine_holds_an_old_line_note_or_details() {
        let (_service, mac, pc) = setup();
        mac.sync();
        pc.sync();
        let files = [mac.env.data.clone(), pc.env.data.clone(), pc.copy_of(&mac)];
        assert_eq!(files.map(|dir| times_in_files(&dir, DELETED)), [0; 3]);
    }

    #[test]
    fn when_both_sync_now_then_the_rest_of_the_project_reads_as_before() {
        let (_service, mac, pc) = setup();
        let before = the_rest(&pc.env, &[]);
        mac.sync();
        pc.sync();
        assert_reads_as(&the_rest(&pc.env, &[]), &before);
    }
}

/// A machine on no sync service, whose first write of the day removes.
#[test]
fn given_a_machine_on_no_sync_service_with_an_old_log_when_it_writes_then_its_files_hold_none_of_it()
 {
    let mac = Machine::alone();
    write_lines(&mac);
    write_log(&mac.env);
    age_log(&mac.env);
    mac.env
        .sql("DELETE FROM sync_state WHERE key = 'removal_looked_at'");

    mac.env
        .write(&["friction", "add", "shell", "--key", "shell:quote"]);

    assert_eq!(times_in_files(&mac.env.data, DELETED), 0);
}

/// The mac, whose old log the box and the service hold, with an item about
/// the unfinished `e1` in c2, and every machine on the first release that
/// reads full copies.
fn old_work() -> (SyncService, Machine, Machine) {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    let other = Machine::reading(&service, "box");
    write_lines(&mac);
    write_log(&mac.env);
    mac.sync();
    other.sync();
    assert!(times_in_files(&other.copy_of(&mac), DELETED) > 0);
    reports(&service, "0.10.0");
    age_log(&mac.env);
    mac.env.sql(
        "INSERT INTO checkpoint_items (checkpoint_id, number, kind, entry_id, outcome, settled_at)
         SELECT c.id, 9, 'overdue', e.id, 'still-current', c.settled_at
           FROM checkpoints c, entries e WHERE c.number = 2 AND e.number = 1;
         UPDATE checkpoint_items SET details = '{\"zebra\": 1}' WHERE kind = 'log_line';",
    );
    (service, mac, other)
}

/// Logs 40 lines of many sizes, whose every text holds [`DELETED`].
fn write_lines(mac: &Machine) {
    for size in 1..=40 {
        let text = "zebra line. ".repeat(size * 3);
        let add = ["--session", "s1", "log", "add", "--no-promise", &text];
        mac.env.in_process(&add);
    }
}

/// Everything else, as the CLI's reads tell it with `on`. Not how fresh a
/// copy is, what counts the session's writes, nor when things were created,
/// which [`age_log`] changes for the session.
fn the_rest(env: &Env, on: &[&str]) -> String {
    let reads: [&[&str]; 5] = [
        &["entry", "list", "--all"],
        &["entry", "show", "e1"],
        &["entry", "history", "e1"],
        &["map"],
        &["session", "list"],
    ];
    reads
        .iter()
        .map(|read| {
            let mut told = env.json(&[read, on].concat());
            assert_eq!(told["ok"], true, "{read:?}: {told}");
            serde_json::to_string_pretty(&told["data"].take()).unwrap()
        })
        .flat_map(|told| told.lines().map(str::to_owned).collect::<Vec<_>>())
        .filter(|line| {
            let own = ["as_of", "last_activity_at", "write_count", "created_at"];
            !own.iter().any(|key| line.contains(&format!("\"{key}\":")))
        })
        .collect::<Vec<_>>()
        .join("\n")
}
