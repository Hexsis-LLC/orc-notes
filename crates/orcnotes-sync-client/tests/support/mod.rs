//! A stand-in service's requests and answers, and a data folder connected to
//! it.

use orcnotes_core::sync::settings::{Connection, Files, Machine, Service, Settings};
use std::io::{Read, Write};

/// A request as the service reads it: its first line and its body.
pub fn read_request(stream: &mut std::net::TcpStream) -> (String, String) {
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while !seen.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).unwrap_or(0) == 0 {
            break;
        }
        seen.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&seen).into_owned();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    let _ = stream.read_exact(&mut body);
    (
        head.lines().next().unwrap_or_default().to_owned(),
        String::from_utf8_lossy(&body).into_owned(),
    )
}

/// Answers with `status` and the JSON `body`.
pub fn respond(stream: &mut std::net::TcpStream, status: &str, body: &str) {
    let _ = stream.write_all(
        format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    );
}

/// The data folder `dir` connected to `url`, with one operation queued to
/// send.
pub fn connected_in(dir: &std::path::Path, url: &str) -> Files {
    let files = Files::in_dir(dir);
    let machine = Machine {
        id: "0190a0b0-0000-7000-8000-000000000001".to_owned(),
        name: "mac".to_owned(),
        slot: 1,
        version: None,
    };
    files
        .write(&Settings {
            connection: Some(Connection {
                service: Service {
                    url: url.to_owned(),
                    id: "service".to_owned(),
                },
                machine: machine.clone(),
                machines: vec![machine.clone()],
                connected_at: "2026-12-12T00:00:00.000Z".to_owned(),
                arrived_at: None,
                removed_at: None,
                machines_seq: None,
                drops_replaced: None,
            }),
            last_disconnect: None,
        })
        .unwrap();
    files
        .write_token("a-machine-token-made-for-this-test")
        .unwrap();
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store
        .write(|tx| {
            tx.execute(
                "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
                 VALUES ('op-1', ?1, 1, NULL, 'machine.add', '{\"op\":\"op-1\"}', '2026-12-12T00:00:00.000Z')",
                [&machine.id],
            )?;
            Ok(())
        })
        .unwrap();
    files
}
