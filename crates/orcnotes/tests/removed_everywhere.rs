//! Work deleted 14 days ago leaves the machine it belongs to, the service, and
//! the other machines' copies, down to the bytes of their files (prune-old-work
//! AC-003 to AC-007, NFR-002).

mod support;

use support::machines::{DELETED, Machine, reports, times_in_files};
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
        let files = service.database();
        assert_eq!(times_in_files(files.parent().unwrap(), DELETED), 0);
    }

    #[test]
    fn when_the_other_machine_syncs_now_after_it_then_its_copys_files_hold_none_of_it() {
        let (_service, mac, other) = setup();
        mac.sync();
        other.sync();
        assert_eq!(times_in_files(&other.copy_of(&mac), DELETED), 0);
    }
}

/// The mac, whose deleted work the box and the service hold, and every machine
/// on the first release that reads full copies.
fn deleted_work() -> (SyncService, Machine, Machine) {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    let other = Machine::reading(&service, "box");
    mac.delete_work();
    mac.sync();
    other.sync();
    assert!(times_in_files(&other.copy_of(&mac), DELETED) > 0);
    reports(&service, "0.10.0");
    (service, mac, other)
}
