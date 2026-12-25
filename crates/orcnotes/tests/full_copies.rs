//! `orcnotes sync now` sends full copies and has the service drop the changes
//! they replace, and `orcnotes sync status` says what holds that back
//! (prune-old-work FR-005 to FR-007).

// A build that shares workspaces sends no full copy of a linked one yet.
#![cfg(not(feature = "sharing"))]

mod support;

use serde_json::{Value, json};
use support::machines::{Machine, assert_same};
use support::sync_service::SyncService;

/// The mac with a little over 2,000 changes the service holds, and the box,
/// which last reported `version`.
fn enough_changes(version: &str) -> (SyncService, Machine, Machine) {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    let other = Machine::reading(&service, "box");
    other.sync();
    mac.make_changes(10);
    mac.repeat_a_line(2_000);
    mac.hand_over(&service);
    reports(&service, version);
    (service, mac, other)
}

/// Every machine last reported `version`, as one on that release does.
fn reports(service: &SyncService, version: &str) {
    service.execute(&format!("UPDATE machines SET version = '{version}'"));
}

fn status(machine: &Machine) -> Value {
    machine.env.json(&["sync", "status"])["data"].take()
}

mod given_enough_changes_and_machines_that_read_copies {
    use super::*;

    #[test]
    fn when_it_syncs_now_then_it_says_how_many_old_changes_went() {
        let (_service, mac, _) = enough_changes("0.10.0");
        let said = mac.env.ok(&["sync", "now"]).stdout;

        assert!(
            said.contains("old changes that this machine's full copy replaces."),
            "{said}"
        );
    }

    #[test]
    fn when_it_syncs_now_then_the_service_holds_the_copy_instead_of_the_changes() {
        let (service, mac, _) = enough_changes("0.10.0");
        mac.sync();

        let held = held(&service);
        assert!(held < 30, "{held}");
    }

    #[test]
    fn when_it_syncs_now_then_a_new_machine_ends_with_the_same_work() {
        let (service, mac, _) = enough_changes("0.10.0");
        mac.sync();
        let new = Machine::reading(&service, "new");
        new.sync();

        assert_same(&new.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_it_writes_then_the_write_sends_no_copy() {
        let (service, mac, _) = enough_changes("0.10.0");
        mac.env.ok(&["sync", "status"]);
        mac.env.write(&["log", "add", "An ordinary line."]);

        let kinds = "SELECT COUNT(*) FROM operations WHERE kind = 'machine.snapshot'";
        assert_eq!(number(&service, kinds), 0);
    }

    #[test]
    fn when_its_status_is_read_then_nothing_is_held_back() {
        let (_service, mac, _) = enough_changes("0.10.0");
        assert_eq!(status(&mac)["old_changes"], Value::Null);
    }
}

/// AC-002: with one machine on 0.8.0 listed, nothing goes.
mod given_enough_changes_and_a_machine_on_0_8_0 {
    use super::*;

    #[test]
    fn when_it_syncs_now_then_it_records_no_copy() {
        let (_service, mac, _) = enough_changes("0.8.0");
        let before = mac.recorded().len();
        mac.sync();

        assert_eq!(mac.recorded().len(), before);
    }

    #[test]
    fn when_its_status_is_read_then_it_says_what_to_do_about_that_machine() {
        let (_service, mac, _) = enough_changes("0.8.0");
        let said = mac.env.ok(&["sync", "status"]).stdout;

        assert!(
            said.contains("Old changes stay on the service until box updates Orc Notes. Update it to 0.10.0 or later, or, if it's gone, remove it from the service in its web UI."),
            "{said}"
        );
    }

    #[test]
    fn when_its_status_is_read_as_json_then_it_names_that_machine() {
        let (_service, mac, _) = enough_changes("0.8.0");
        assert_eq!(
            status(&mac)["old_changes"]["machines"],
            json!([{"name": "box", "version": "0.8.0"}])
        );
    }

    #[test]
    fn when_that_machine_is_removed_then_the_next_sync_has_them_dropped() {
        let (service, mac, other) = enough_changes("0.8.0");
        mac.sync();
        service.remove(&other.uid);
        mac.sync();

        let held = held(&service);
        assert!(held < 30, "{held}");
    }
}

/// The service no longer holds the copy as it was sent, so it refuses.
mod given_an_ask_the_service_refuses {
    use super::*;

    fn act() -> (SyncService, Machine) {
        let (service, mac, _) = enough_changes("0.10.0");
        mac.sync();
        service.execute("UPDATE operations SET workspace = 'x' WHERE kind = 'operation.part'");
        let store = orcnotes_core::Store::open(&mac.env.data).unwrap();
        let ask_again = "UPDATE sync_state SET value = json_remove(value, '$.confirmed_at')
                          WHERE key LIKE 'full_copies:%'";
        store.connection().execute_batch(ask_again).unwrap();
        mac.sync();
        (service, mac)
    }

    #[test]
    fn when_its_status_is_read_then_it_gives_the_services_reason() {
        let (_service, mac) = act();
        assert_eq!(status(&mac)["old_changes"]["code"], "REPLACED_MISMATCH");
    }
}

/// How many operations the service holds.
fn held(service: &SyncService) -> i64 {
    number(service, "SELECT COUNT(*) FROM operations")
}

fn number(service: &SyncService, sql: &str) -> i64 {
    let store = rusqlite::Connection::open(service.database()).unwrap();
    store.query_row(sql, [], |row| row.get(0)).unwrap()
}
