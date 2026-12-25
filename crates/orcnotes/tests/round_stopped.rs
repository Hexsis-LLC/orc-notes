//! A round of full copies that ends at any step, or meets another process or
//! a service restored from a backup, loses no work (prune-old-work AC-004,
//! AC-005).

mod support;

use support::machines::{Machine, assert_same, enough_changes, held, number, reports};
use support::sync_service::SyncService;
#[cfg(unix)]
use support::terminal::{Stdout, run_at_terminal};

/// How many operations the service holds at most once a round is done.
const A_FEW: i64 = 50;

/// `sync now` ends at one step as a kill ends it, with nothing closed.
mod given_a_round_that_is_killed {
    use super::*;

    /// The mac's run ends at `point`, and its next one is let finish.
    fn act(point: &str) -> (SyncService, Machine) {
        let (service, mac, _) = enough_changes("0.10.0");
        // The copy takes two sends: more than one holds.
        mac.env
            .sql("UPDATE log_lines SET text = text || hex(randomblob(700)) WHERE id > 20");
        mac.end_at(point);
        reports(&service, "0.10.0");
        mac.sync();
        (service, mac)
    }

    /// The service has dropped the old changes, the mac holds none of them
    /// either, and a new machine reads the same work from the copy.
    fn assert_finished((service, mac): (SyncService, Machine)) {
        let new = Machine::reading(&service, "new");
        new.sync();
        assert_same(&new.work_of(&mac), &mac.work());
        let left = held(&service);
        assert!(left < A_FEW, "the service holds {left}");
        let left = mac.recorded();
        let left = left.iter().filter(|op| op["kind"] == "log.add").count();
        assert_eq!(left, 0, "log lines in the mac's outbox");
    }

    #[test]
    fn when_it_ends_once_its_copies_are_recorded_then_the_next_run_finishes_it() {
        assert_finished(act("round:recorded"));
    }

    #[test]
    fn when_it_ends_partway_through_sending_then_the_next_run_finishes_it() {
        assert_finished(act("round:sent"));
    }

    #[test]
    fn when_it_ends_after_the_service_dropped_them_then_the_next_run_finishes_it() {
        assert_finished(act("round:dropped"));
    }

    #[test]
    fn when_it_ends_once_its_own_are_emptied_then_the_next_run_leaves_it_finished() {
        assert_finished(act("round:emptied"));
    }

    #[test]
    fn when_it_ends_partway_through_sending_then_some_of_the_copy_is_sent() {
        let (_service, mac, _) = enough_changes("0.10.0");
        mac.env
            .sql("UPDATE log_lines SET text = text || hex(randomblob(700)) WHERE id > 20");
        mac.end_at("round:sent");

        let parts = "SELECT COUNT(*) > SUM(sent_at IS NULL) AND SUM(sent_at IS NULL) > 0
                       FROM sync_outbox WHERE kind = 'operation.part'";
        assert!(ask(&mac, parts));
    }
}

/// Two processes of one machine, as the app and a `sync now`, reach the same
/// round.
mod given_two_processes_in_one_round {
    use super::*;

    /// One waits at `point` while another runs whole, then goes on.
    fn act(point: &str) -> (SyncService, Machine) {
        let (service, mac, _) = enough_changes("0.10.0");
        waits_at(&mac, point, || {
            reports(&service, "0.10.0");
            mac.sync();
        });
        (service, mac)
    }

    fn assert_one_round((service, mac): (SyncService, Machine)) {
        let new = Machine::reading(&service, "new");
        new.sync();
        assert_same(&new.work_of(&mac), &mac.work());
        // One on connecting, dropped by now, and one in the round.
        let shares = "SELECT COUNT(*) FROM operations WHERE kind = 'machine.snapshot'";
        assert_eq!(number(&service, shares), 1);
    }

    #[test]
    fn when_one_had_recorded_the_copies_then_there_is_one_round() {
        assert_one_round(act("round:recorded"));
    }

    #[test]
    fn when_one_had_sent_them_then_there_is_one_round() {
        assert_one_round(act("round:sent"));
    }

    #[test]
    fn when_one_had_the_service_drop_them_then_there_is_one_round() {
        assert_one_round(act("round:dropped"));
    }
}

/// A round takes minutes to send on a slow line, and the machine connects to
/// another service meanwhile: the ask still carries the first one's token.
#[test]
fn given_a_round_sent_when_the_machines_token_changes_then_its_ask_carries_the_token_it_began_with()
{
    use orcnotes_core::sync::settings::Files;
    let (service, mac, _) = enough_changes("0.10.0");
    let files = Files::in_dir(&mac.env.data);

    waits_at(&mac, "round:sent", || {
        files.write_token("another-services-token").unwrap();
    });

    let left = held(&service);
    assert!(left < A_FEW, "the service holds {left}");
}

/// The app read what the service holds of this machine, then a `sync now`
/// sent more and had some of it dropped before the app acted on it.
mod given_a_hello_older_than_a_round {
    use super::*;
    use orcnotes_core::sync::settings::Files;
    use orcnotes_sync_client::{Client, INTERACTIVE, ServiceUrl, send};

    /// `sync now` runs as `round` does between the hello and its use.
    fn act(round: impl FnOnce(&Machine)) -> Machine {
        let (service, mac, _) = enough_changes("0.10.0");
        let files = Files::in_dir(&mac.env.data);
        let sent_before = send::highest_sent(&files).unwrap();
        let url = ServiceUrl::parse(&service.url()).unwrap();
        let token = files.token().unwrap().unwrap();
        let hello = Client::new(&url, INTERACTIVE).hello(&token).unwrap();
        mac.repeat_a_line(20);
        round(&mac);

        let held = hello.machine.machine_seq.unwrap();
        send::resend_lost(&files, held, sent_before).unwrap();
        mac.env.run(&["sync", "now"]);
        mac
    }

    fn assert_nothing_waits(mac: &Machine) {
        assert!(ask(mac, "SELECT SUM(sent_at IS NULL) = 0 FROM sync_outbox"));
    }

    #[test]
    fn when_it_is_used_once_the_service_dropped_them_then_the_next_sync_leaves_nothing_waiting() {
        assert_nothing_waits(&act(|mac| mac.end_at("round:dropped")));
    }

    #[test]
    fn when_it_is_used_once_the_round_is_done_then_the_next_sync_leaves_nothing_waiting() {
        assert_nothing_waits(&act(|mac| {
            mac.sync();
        }));
    }
}

/// AC-004.
mod given_a_service_restored_from_a_backup {
    use super::*;

    /// One made with half the changes there, before the copy: after it the mac
    /// made the rest, sent its copy, and had them all dropped, and the box
    /// read that.
    fn made_before_the_copy() -> (SyncService, Machine, Machine) {
        let (service, mac, other) = enough_changes("0.10.0");
        let backup = mac.env.root.path().join("service.db");
        service.back_up(&backup);
        mac.repeat_a_line(300);
        mac.hand_over(&service);
        mac.sync();
        other.sync();
        service.restore(&backup);
        reports(&service, "0.10.0");
        mac.sync();
        other.sync();
        (service, mac, other)
    }

    #[test]
    fn when_it_was_made_before_the_copy_then_a_new_machine_ends_with_the_same_work() {
        let (service, mac, _) = made_before_the_copy();
        let new = Machine::reading(&service, "new");
        new.sync();

        assert_same(&new.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_it_was_made_before_the_copy_then_a_machine_that_read_the_copy_keeps_the_same_work() {
        let (_service, mac, other) = made_before_the_copy();
        assert_same(&other.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_it_was_made_before_the_copy_then_the_next_sync_has_the_old_changes_dropped_again() {
        let (service, ..) = made_before_the_copy();
        let left = "SELECT COUNT(*) FROM operations WHERE kind = 'log.add'";
        assert_eq!(number(&service, left), 0);
    }

    /// The mac has emptied its first machine share by then, and sends it again
    /// so, with nothing in it.
    #[test]
    fn when_it_was_made_before_two_rounds_then_a_new_machine_ends_with_the_same_work() {
        let (service, mac, _) = enough_changes("0.10.0");
        let backup = mac.env.root.path().join("service.db");
        service.back_up(&backup);
        mac.sync();
        mac.repeat_a_line(2_000);
        mac.hand_over(&service);
        mac.a_day_later();
        reports(&service, "0.10.0");
        mac.sync();
        let shares = "SELECT COUNT(*) = 1 FROM sync_outbox WHERE kind = 'machine.snapshot'";
        assert!(ask(&mac, shares), "the first share isn't emptied");
        service.restore(&backup);
        reports(&service, "0.10.0");
        mac.sync();
        let new = Machine::reading(&service, "new");
        new.sync();

        assert_same(&new.work_of(&mac), &mac.work());
    }

    /// One made once the copy was sent, before the ask.
    fn made_between_the_copy_and_the_drop() -> (SyncService, Machine, Machine) {
        let (service, mac, other) = enough_changes("0.10.0");
        mac.end_at("round:sent");
        let backup = mac.env.root.path().join("service.db");
        service.back_up(&backup);
        reports(&service, "0.10.0");
        mac.sync();
        other.sync();
        service.restore(&backup);
        mac.sync();
        other.sync();
        (service, mac, other)
    }

    #[test]
    fn when_it_was_made_before_the_drop_then_a_new_machine_ends_with_the_same_work() {
        let (service, mac, _) = made_between_the_copy_and_the_drop();
        let new = Machine::reading(&service, "new");
        new.sync();

        assert_same(&new.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_it_was_made_before_the_drop_then_a_machine_that_read_the_copy_keeps_the_same_work() {
        let (_service, mac, other) = made_between_the_copy_and_the_drop();
        assert_same(&other.work_of(&mac), &mac.work());
    }

    /// Nothing tells the mac of the restore, so only a repeated ask finds it.
    #[test]
    fn when_it_was_made_before_the_drop_then_the_next_days_ask_has_them_dropped_again() {
        let (service, mac, _) = made_between_the_copy_and_the_drop();
        reports(&service, "0.10.0");
        mac.a_day_later();
        mac.sync();

        let left = "SELECT COUNT(*) FROM operations WHERE kind = 'log.add'";
        assert_eq!(number(&service, left), 0);
    }
}

/// The ask is repeated once a day, and nearly always has nothing to drop.
#[test]
fn given_a_round_the_service_confirmed_when_it_is_asked_again_a_day_later_then_its_database_isnt_rewritten()
 {
    let (service, mac, _) = enough_changes("0.10.0");
    mac.sync();
    let rewrites = "SELECT COUNT(*) FROM events WHERE kind = 'replaced_rewritten'";
    let before = number(&service, rewrites);
    reports(&service, "0.10.0");
    mac.a_day_later();
    mac.sync();

    let asked = "SELECT value ->> '$.confirmed_at' > datetime('now', '-1 hour')
                   FROM sync_state WHERE key LIKE 'full_copies:%'";
    assert!(ask(&mac, asked), "it didn't ask again");
    assert_eq!((before, number(&service, rewrites)), (1, 1));
}

/// A machine away since before the mac made `second` from `repo`. A full copy
/// of `second` replaced its making, so nothing keeps `repo` any more, and the
/// mac's person deletes it.
#[cfg(unix)]
mod given_a_workspace_made_from_one_deleted_after_the_drop {
    use super::*;

    fn act() -> (SyncService, Machine, Machine) {
        let (service, mac, away) = enough_changes("0.10.0");
        away.sync();
        let folder = mac.env.root.path().join("second");
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        let made = mac.env.run_with(&folder, &["init", "--from", "repo"], &[]);
        assert_eq!(made.code, 0, "{made:?}");
        reports(&service, "0.10.0");
        mac.sync();
        let made = "SELECT COUNT(*) FROM operations WHERE kind = 'workspace.create'";
        assert_eq!(number(&service, made), 0, "the making of `second` stays");
        let env = &mac.env;
        let delete = ["workspace", "delete", "repo"];
        let deleted = run_at_terminal(env, &env.repo, &delete, b"repo\n", Stdout::Terminal);
        assert_eq!(deleted.code, 0, "{deleted:?}");
        mac.sync();
        (service, mac, away)
    }

    #[test]
    fn when_the_machine_that_was_away_returns_then_it_ends_with_the_same_work() {
        let (_service, mac, away) = act();
        away.sync();

        assert_same(&away.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_a_new_machine_reads_then_it_ends_with_the_same_work() {
        let (service, mac, _) = act();
        let new = Machine::reading(&service, "new");
        new.sync();

        assert_same(&new.work_of(&mac), &mac.work());
    }
}

/// The mac made `second` from `repo` and deleted it, and its person abandoned
/// the delete by connecting elsewhere, so the service holds `second` for good
/// and never drops what it was made from.
#[cfg(unix)]
#[test]
fn given_a_workspace_whose_delete_was_abandoned_when_three_days_pass_then_one_round_is_recorded() {
    use orcnotes_core::sync::outbox::{Backlog, settle_backlog};
    use support::linked::{go_offline, go_online};
    let (service, mac, _) = enough_changes("0.10.0");
    let env = &mac.env;
    let folder = env.root.path().join("second");
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    let made = env.run_with(&folder, &["init", "--from", "repo"], &[]);
    assert_eq!(made.code, 0, "{made:?}");
    go_offline(env);
    let delete = ["workspace", "delete", "second"];
    let deleted = run_at_terminal(env, &env.repo, &delete, b"second\n", Stdout::Terminal);
    assert_eq!(deleted.code, 0, "{deleted:?}");
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    let dropped = store.write(|tx| settle_backlog(tx, &Backlog::Fresh));
    dropped.unwrap();
    go_online(env);

    mac.sync();
    let refused = "SELECT value ->> '$.refused.code' = 'REPLACED_NEEDS_COPY'
                     FROM sync_state WHERE key LIKE 'full_copies:%'";
    assert!(ask(&mac, refused), "the first round wasn't refused");
    for _ in 0..3 {
        mac.a_day_later();
        reports(&service, "0.10.0");
        mac.sync();
    }

    let shares = "SELECT COUNT(*) = 1 FROM sync_outbox WHERE kind = 'machine.snapshot'";
    assert!(ask(&mac, shares), "it recorded another round");
}

/// Runs `meanwhile` while one of the machine's `sync now`s waits at `point`,
/// which then goes on to its end.
fn waits_at(mac: &Machine, point: &str, meanwhile: impl FnOnce()) {
    let waiting = mac.env.root.path().join("waiting");
    let command = mac.env.command(&mac.env.repo);
    let one = std::process::Command::new(command.get_program())
        .args(["sync", "now"])
        .envs(
            command
                .get_envs()
                .filter_map(|(key, value)| Some((key, value?))),
        )
        .env("ORCNOTES_TEST_WAIT_AT", point)
        .env("ORCNOTES_TEST_WAIT_FILE", &waiting)
        .stdout(std::process::Stdio::null())
        .spawn();
    let mut one = one.unwrap();
    while !waiting.exists() {
        assert_eq!(one.try_wait().unwrap(), None);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    meanwhile();
    std::fs::remove_file(&waiting).unwrap();
    assert!(one.wait().unwrap().success());
}

/// Whether `sql` holds in the machine's own database.
fn ask(machine: &Machine, sql: &str) -> bool {
    let store = orcnotes_core::Store::open(&machine.env.data).unwrap();
    let conn = store.connection();
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}
