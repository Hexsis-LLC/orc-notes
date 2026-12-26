//! Two processes that send the same queue, while a full copy's drop makes the
//! service forget what one of them sent (prune-old-work FR-005): the other's
//! late send is refused as a conflict, though nothing went wrong.

mod support;

use orcnotes_core::sync::settings::Files;
use orcnotes_sync_client::send::{self, Report, State};
use support::{connected_in, read_request, respond};

/// Sends the one operation queued, to a service that no longer knows it,
/// after `meanwhile` runs on this machine's database.
fn act(meanwhile: &'static str) -> Report {
    let dir = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let files: Files = connected_in(dir.path(), &address);
    let data = dir.path().to_owned();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            read_request(&mut stream);
            let store = orcnotes_core::Store::open(&data).unwrap();
            store.connection().execute_batch(meanwhile).unwrap();
            respond(
                &mut stream,
                "409 Conflict",
                r#"{"error":{"code":"SEQ_CONFLICT","message":"Sent before."}}"#,
            );
        }
    });
    send::send(&files, orcnotes_sync_client::INTERACTIVE, true)
}

#[test]
fn given_another_process_sent_it_meanwhile_when_the_late_send_is_refused_then_nothing_waits() {
    let report = act("UPDATE sync_outbox SET sent_at = 't', seq = 1");

    assert_eq!((report.state, report.failure), (State::Sent, None));
}

#[test]
fn given_nobody_sent_it_when_the_send_is_refused_then_the_refusal_stands() {
    let report = act("");

    assert!(
        report
            .failure
            .is_some_and(|failure| send::permanent(&failure))
    );
}
