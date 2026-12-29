//! Catching up on operations too large for one answer: 500 of them can be
//! 125 MiB, so a machine asks again for fewer (ADR 0016).

mod support;

use orcnotes::copies;
use orcnotes_core::sync::settings::Files;
use orcnotes_sync_client::pages::Pages;
use orcnotes_sync_client::{Client, INTERACTIVE, ServiceUrl};
use orcnotes_sync_server::ops::MAX_OP_BYTES;
use support::Env;
use support::linked::connect;
use support::sync_service::SyncService;

/// Stores `count` operations of `bytes` bytes each, as if the machine named
/// `mac` had sent them.
fn store(service: &SyncService, count: usize, bytes: usize) {
    service.add_machine("mac");
    service.execute(&format!(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {count}),
              start(i, text) AS (SELECT i, '{{\"op\":\"op-' || i || '\",\"pad\":\"' FROM n)
         INSERT INTO operations
           (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
         SELECT 'op-' || i, (SELECT id FROM machines WHERE name = 'mac'), i, NULL, 'log.add',
                text || substr(hex(zeroblob({bytes})), 1, {bytes} - length(text) - 2) || '\"}}',
                {bytes}, '2026-12-25T10:00:00.000Z'
           FROM start"
    ));
}

/// A machine named `box`, connected.
fn receiver(service: &SyncService) -> Env {
    let env = Env::new();
    connect(&env, service, "box");
    env
}

/// The client and token `env` reaches its service with.
fn client_of(env: &Env) -> (Client, String) {
    let files = Files::in_dir(&env.data);
    let connection = files.connection().unwrap().unwrap();
    let url = ServiceUrl::parse(&connection.service.url).unwrap();
    (
        Client::new(&url, INTERACTIVE),
        files.token().unwrap().unwrap(),
    )
}

/// The `seq`s of every operation `env` fetches, page by page, and the length
/// of the first one's envelope.
fn fetched(env: &Env) -> (Vec<i64>, usize) {
    let (client, token) = client_of(env);
    let mut pages = Pages::default();
    let mut seqs: Vec<i64> = Vec::new();
    let mut length = 0;
    loop {
        let after = seqs.last().copied().unwrap_or(0);
        let Some(page) = pages.next(&client, &token, after).unwrap() else {
            continue;
        };
        if let Some(first) = page.ops.first() {
            length = first["envelope"].to_string().len();
        }
        seqs.extend(page.ops.iter().map(|raw| raw["seq"].as_i64().unwrap()));
        if page.last {
            return (seqs, length);
        }
    }
}

#[test]
fn given_seventy_of_the_largest_operations_when_a_machine_fetches_them_then_it_gets_each_once_in_order()
 {
    let service = SyncService::start();
    store(&service, 70, MAX_OP_BYTES);
    let env = receiver(&service);

    let (seqs, length) = fetched(&env);

    assert_eq!(
        (seqs, length),
        ((1..=70).collect::<Vec<i64>>(), MAX_OP_BYTES)
    );
}

#[test]
fn given_many_small_operations_after_large_ones_when_a_machine_fetches_them_then_it_gets_each_once_in_order()
 {
    let service = SyncService::start();
    store(&service, 40, MAX_OP_BYTES);
    service.execute(
        "WITH RECURSIVE n(i) AS (SELECT 41 UNION ALL SELECT i + 1 FROM n WHERE i < 1500)
         INSERT INTO operations
           (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
         SELECT 'op-' || i, (SELECT id FROM machines WHERE name = 'mac'), i, NULL, 'log.add',
                '{}', 2, '2026-12-25T10:00:00.000Z' FROM n",
    );
    let env = receiver(&service);

    assert_eq!(fetched(&env).0, (1..=1500).collect::<Vec<i64>>());
}

/// Global instructions of 190 KiB each: in one page, just over the 10 MB
/// `ureq` reads of a body by default.
#[test]
fn given_a_machine_that_sent_a_page_just_over_10_mb_when_another_syncs_then_its_copy_holds_all_of_it()
 {
    const COUNT: i64 = 55;
    let service = SyncService::start();
    let mac = Env::with_session();
    connect(&mac, &service, "mac");
    let text = "a".repeat(190 * 1024);
    for added in 0..COUNT {
        let text = format!("{added} {text}");
        if added % 20 == 0 {
            mac.in_process(&["session", "check", "--session", "s1"]);
            mac.in_process(&["session", "check", "--session", "s1", "--have-all"]);
        }
        mac.in_process(&[
            "--session",
            "s1",
            "instructions",
            "add",
            &text,
            "--layer",
            "global",
            "--cadence",
            "every:1000000",
        ]);
    }
    mac.ok(&["sync", "now"]);
    let env = receiver(&service);

    env.ok(&["sync", "now"]);

    let id = Files::in_dir(&mac.data)
        .connection()
        .unwrap()
        .unwrap()
        .machine
        .id;
    let copy = copies::copy_dir(&env.data, &id).join("orcnotes.db");
    let (count, bytes): (i64, i64) = rusqlite::Connection::open(copy)
        .unwrap()
        .query_row(
            "SELECT count(*), sum(length(text)) FROM instructions WHERE length(text) > 100000",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!(
        count == COUNT && bytes > 10 * 1024 * 1024,
        "{count} {bytes}"
    );
}

/// Larger than any the service stores, so even one alone is too large.
#[test]
fn given_an_operation_over_every_limit_when_a_machine_syncs_then_the_refusal_says_what_to_do() {
    let service = SyncService::start();
    store(&service, 1, 9 * 1024 * 1024);
    let env = receiver(&service);

    let refused = env.json(&["sync", "now"]);

    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        refused["error"]["code"] == "SYNC_SERVICE_UNREACHABLE"
            && message.contains("update Orc Notes here if the service is newer")
            && !message.contains("request limit"),
        "{message}"
    );
}

/// A link that takes a small page in time, but not a whole one: the
/// stand-in begins its answer to a page of 500 and never ends it.
#[test]
fn given_a_page_that_never_arrives_whole_when_it_is_asked_for_again_then_fewer_operations_are() {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let served = std::thread::spawn(move || {
        let mut held = Vec::new();
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let mut request = BufReader::new(connection.try_clone().unwrap());
            let mut asked = String::new();
            request.read_line(&mut asked).unwrap();
            let mut line = String::new();
            while request.read_line(&mut line).is_ok_and(|read| read > 0) && line != "\r\n" {
                line.clear();
            }
            let body =
                r#"{"ops":[],"service":{"id":"s","version":"0.8.0","time":"","last_seq":0}}"#;
            write!(
                connection,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            if asked.contains("limit=500") {
                held.push(connection);
                continue;
            }
            connection.write_all(body.as_bytes()).unwrap();
            return asked;
        }
        unreachable!()
    });
    let client = Client::new(&ServiceUrl::parse(&url).unwrap(), INTERACTIVE);
    let mut pages = Pages::default();

    let first = pages.next(&client, "token", 0).unwrap();
    let second = pages.next(&client, "token", 0).unwrap();

    assert!(first.is_none() && second.is_some());
    assert!(served.join().unwrap().contains("limit=30"));
}
