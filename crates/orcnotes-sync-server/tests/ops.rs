//! Operations: machines send them, the service numbers, stores, and relays
//! them, and never applies them (sync-service FR-016, AC-015, ADR 0017).

mod support;

use serde_json::{Value, json};
use std::time::Duration;
use support::{TestService, machine_add, workspace_create, workspace_locate};

/// A service with one connected machine: the service, the machine's ID,
/// and its token.
async fn one_machine() -> (TestService, String, String) {
    let service = TestService::start().await;
    let session = service.sign_in().await;
    let (uid, token) = service.connected_machine(&session, "mac").await;
    (service, uid, token)
}

fn seqs(reply: &support::Reply) -> Vec<i64> {
    reply.json()["ops"]
        .as_array()
        .expect("ops")
        .iter()
        .map(|op| op["seq"].as_i64().expect("a seq"))
        .collect()
}

mod given_a_connected_machine {
    use super::*;

    #[tokio::test]
    async fn when_it_sends_three_operations_then_they_take_seqs_in_order() {
        let (service, uid, token) = one_machine().await;
        let ops: Vec<Value> = (1..=3).map(|n| machine_add(&uid, n, "box")).collect();

        let reply = service.send_ops(&token, &ops).await;

        assert_eq!(seqs(&reply), vec![1, 2, 3], "{}", reply.body);
    }

    #[tokio::test]
    async fn when_it_sends_an_operation_again_then_it_gets_the_same_seq() {
        let (service, uid, token) = one_machine().await;
        let ops = [machine_add(&uid, 1, "box"), machine_add(&uid, 2, "box")];
        service.send_ops(&token, &ops).await;

        let again = service.send_ops(&token, &ops[1..]).await;

        assert_eq!(seqs(&again), vec![2], "{}", again.body);
    }

    #[tokio::test]
    async fn when_it_skips_a_machine_seq_then_it_is_refused_as_a_gap() {
        let (service, uid, token) = one_machine().await;

        let reply = service
            .send_ops(&token, &[machine_add(&uid, 2, "box")])
            .await;

        assert_eq!((reply.status, reply.code()), (409, "SEQ_GAP".to_string()));
    }

    #[tokio::test]
    async fn when_a_send_is_refused_then_none_of_it_is_stored() {
        let (service, uid, token) = one_machine().await;
        let ops = [machine_add(&uid, 1, "box"), machine_add(&uid, 3, "box")];
        service.send_ops(&token, &ops).await;

        let first = service
            .send_ops(&token, &[machine_add(&uid, 1, "box")])
            .await;

        assert_eq!(seqs(&first), vec![1], "{}", first.body);
    }

    #[tokio::test]
    async fn when_it_sends_an_unknown_kind_then_it_is_refused() {
        let (service, uid, token) = one_machine().await;
        let mut op = machine_add(&uid, 1, "box");
        op["kind"] = json!("entry.teleport");

        let reply = service.send_ops(&token, &[op]).await;

        assert_eq!(
            (reply.status, reply.code()),
            (422, "UNKNOWN_KIND".to_string())
        );
    }

    #[tokio::test]
    async fn when_it_sends_an_unknown_envelope_version_then_it_is_refused() {
        let (service, uid, token) = one_machine().await;
        let mut op = machine_add(&uid, 1, "box");
        op["v"] = json!(2);

        let reply = service.send_ops(&token, &[op]).await;

        assert_eq!(reply.code(), "UNSUPPORTED_OPERATION");
    }

    #[tokio::test]
    async fn when_it_sends_a_newer_schema_than_the_service_knows_then_it_is_refused() {
        let (service, uid, token) = one_machine().await;
        let mut op = machine_add(&uid, 1, "box");
        op["schema"] = json!(orcnotes_core::schema::SCHEMA_VERSION + 1);

        let reply = service.send_ops(&token, &[op]).await;

        assert_eq!(reply.code(), "UNSUPPORTED_OPERATION");
    }

    #[tokio::test]
    async fn when_it_sends_another_machines_operation_then_it_is_refused() {
        let (service, _uid, token) = one_machine().await;

        let reply = service
            .send_ops(&token, &[machine_add("someone-else", 1, "box")])
            .await;

        assert_eq!(
            (reply.status, reply.code()),
            (403, "OP_MACHINE_MISMATCH".to_string())
        );
    }

    #[tokio::test]
    async fn when_an_operation_is_over_256_kib_then_it_is_refused_as_too_large() {
        let (service, uid, token) = one_machine().await;
        let big = machine_add(&uid, 1, &"x".repeat(257 * 1024));

        let reply = service.send_ops(&token, &[big]).await;

        assert_eq!(
            (reply.status, reply.code()),
            (413, "OP_TOO_LARGE".to_string())
        );
    }

    #[tokio::test]
    async fn when_a_send_is_over_2_mib_then_it_is_refused_as_too_large() {
        let (service, uid, token) = one_machine().await;
        let ops: Vec<Value> = (1..=9)
            .map(|n| machine_add(&uid, n, &"x".repeat(250 * 1024)))
            .collect();

        let reply = service.send_ops(&token, &ops).await;

        assert_eq!(reply.status, 413);
    }

    #[tokio::test]
    async fn when_a_send_holds_more_than_100_operations_then_it_is_refused() {
        let (service, uid, token) = one_machine().await;
        let ops: Vec<Value> = (1..=101).map(|n| machine_add(&uid, n, "box")).collect();

        let reply = service.send_ops(&token, &ops).await;

        assert_eq!(reply.code(), "TOO_MANY_OPS");
    }

    #[tokio::test]
    async fn when_it_sends_then_the_answer_carries_the_services_time() {
        let (service, uid, token) = one_machine().await;

        let reply = service
            .send_ops(&token, &[machine_add(&uid, 1, "box")])
            .await;

        assert!(
            reply.json()["service"]["time"].is_string(),
            "{}",
            reply.body
        );
    }
}

/// Two machines; mac sent three operations.
mod given_operations_another_machine_sent {
    use super::*;

    /// The service, mac's ID, and omarchy's token.
    async fn setup() -> (TestService, String, String) {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        let (mac, mac_token) = service.connected_machine(&session, "mac").await;
        let (_, omarchy_token) = service.connected_machine(&session, "omarchy").await;
        let ops: Vec<Value> = (1..=3).map(|n| machine_add(&mac, n, "box")).collect();
        service.send_ops(&mac_token, &ops).await;
        (service, mac, omarchy_token)
    }

    #[tokio::test]
    async fn when_it_catches_up_after_1_then_it_gets_the_later_ones() {
        let (service, _, token) = setup().await;

        let reply = service.machine_get("/v1/ops?after=1", &token, None).await;

        assert_eq!(seqs(&reply), vec![2, 3], "{}", reply.body);
    }

    #[tokio::test]
    async fn when_it_catches_up_with_a_limit_then_it_gets_no_more() {
        let (service, _, token) = setup().await;

        let reply = service
            .machine_get("/v1/ops?after=0&limit=2", &token, None)
            .await;

        assert_eq!(seqs(&reply), vec![1, 2], "{}", reply.body);
    }

    #[tokio::test]
    async fn when_it_catches_up_then_each_envelope_comes_back_as_sent() {
        let (service, mac, token) = setup().await;

        let reply = service.machine_get("/v1/ops?after=0", &token, None).await;

        assert_eq!(
            reply.json()["ops"][0]["envelope"],
            machine_add(&mac, 1, "box")
        );
    }

    #[tokio::test]
    async fn when_it_catches_up_then_each_operation_carries_when_it_was_received() {
        let (service, _, token) = setup().await;

        let reply = service.machine_get("/v1/ops?after=0", &token, None).await;

        assert!(
            reply.json()["ops"][0]["received_at"].is_string(),
            "{}",
            reply.body
        );
    }

    #[tokio::test]
    async fn when_it_opens_the_stream_after_1_then_operation_2_arrives_with_its_seq_as_id() {
        let (service, _, token) = setup().await;
        let mut stream = service.open_stream_after(&token, Some(1)).await;

        let op = stream.next_event("op", Duration::from_secs(5)).await;

        let op: Value = serde_json::from_str(&op.expect("an op event")).unwrap();
        assert_eq!(op["seq"], 2);
    }

    #[tokio::test]
    async fn when_it_opens_the_stream_without_asking_for_operations_then_none_arrive() {
        let (service, _, token) = setup().await;
        let mut stream = service.open_stream(&token).await;

        let op = stream.next_event("op", Duration::from_millis(500)).await;

        assert!(op.is_none(), "{op:?}");
    }

    #[tokio::test]
    async fn when_it_reports_its_cursor_then_the_overview_shows_it_caught_up() {
        let (service, _, token) = setup().await;
        let session = service.sign_in().await;

        service
            .machine_post("/v1/cursor", &token, &json!({ "seq": 3 }))
            .await;

        let page = service.get("/", Some(&session.cookie)).await.body;
        assert!(page.contains("Up to date"), "{page}");
    }

    #[tokio::test]
    async fn when_it_reports_a_cursor_past_the_last_seq_then_it_is_refused() {
        let (service, _, token) = setup().await;

        let reply = service
            .machine_post("/v1/cursor", &token, &json!({ "seq": 4 }))
            .await;

        assert_eq!(reply.code(), "CURSOR_AHEAD");
    }

    #[tokio::test]
    async fn when_the_overview_is_read_then_it_shows_how_far_behind_a_machine_is() {
        let (service, _, _) = setup().await;
        let session = service.sign_in().await;

        let page = service.get("/", Some(&session.cookie)).await.body;

        assert!(page.contains("3 behind"), "{page}");
    }
}

#[tokio::test]
async fn given_an_open_stream_asking_for_operations_when_another_machine_sends_one_then_it_arrives()
{
    let service = TestService::start().await;
    let session = service.sign_in().await;
    let (mac, mac_token) = service.connected_machine(&session, "mac").await;
    let (_, omarchy_token) = service.connected_machine(&session, "omarchy").await;
    let mut stream = service.open_stream_after(&omarchy_token, Some(0)).await;
    stream.next_event("hello", Duration::from_secs(5)).await;

    service
        .send_ops(&mac_token, &[machine_add(&mac, 1, "box")])
        .await;

    let op = stream.next_event("op", Duration::from_secs(5)).await;
    let op: Value = serde_json::from_str(&op.expect("an op event")).unwrap();
    assert_eq!(op["envelope"]["machine"], mac.as_str());
}

#[tokio::test]
async fn given_a_workspace_a_machine_created_when_the_overview_is_read_then_it_shows_its_name_and_count()
 {
    let (service, uid, token) = one_machine().await;
    let session = service.sign_in().await;
    service
        .send_ops(
            &token,
            &[
                workspace_create(&uid, 1, "0193a1b2-0000-7000-8000-0000000000aa", "orc-notes"),
                machine_add(&uid, 2, "box"),
            ],
        )
        .await;

    let page = service.get("/", Some(&session.cookie)).await.body;

    assert!(
        page.contains("orc-notes") && page.contains("1 operation"),
        "{page}"
    );
}

/// workspace-locations FR-010: a machine's paths reach the service, which
/// keeps them in the operations it relays and shows none of them.
mod given_a_machine_that_sends_a_workspaces_location {
    use super::*;

    const GID: &str = "0193a1b2-0000-7000-8000-0000000000aa";
    const PATH: &str = "/Users/someone/work/notes";

    async fn act() -> (TestService, support::Session, support::Reply) {
        let (service, uid, token) = one_machine().await;
        let reply = service
            .send_ops(
                &token,
                &[
                    workspace_create(&uid, 1, GID, "notes"),
                    workspace_locate(&uid, 2, GID, PATH),
                ],
            )
            .await;
        let session = service.sign_in().await;
        (service, session, reply)
    }

    #[tokio::test]
    async fn then_the_service_takes_it() {
        let (_service, _session, reply) = act().await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn then_no_page_of_the_web_ui_shows_the_path() {
        let (service, session, _) = act().await;
        let mut pages = String::new();
        for path in ["/", "/machines"] {
            pages.push_str(&service.get(path, Some(&session.cookie)).await.body);
        }
        assert!(!pages.contains(PATH), "{pages}");
    }
}

/// Review B L1 of PR #101: the token is checked before the body is read, so
/// nobody without one makes the service read a large send. The request
/// goes over a raw connection that sends only its headers, announcing
/// 3 MiB, and reads the answer before any body: a client that uploads the
/// body while the service answers and closes can fail to read the answer
/// (review of workspace-rename's phases 1 and 2, L6).
#[tokio::test]
async fn given_no_machine_token_when_a_large_send_comes_then_it_is_refused_as_unauthorised() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let service = TestService::start().await;
    let mut stream = tokio::net::TcpStream::connect(service.running().addr)
        .await
        .expect("the service listens");
    stream
        .write_all(
            b"POST /v1/ops HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 3145728\r\n\r\n",
        )
        .await
        .expect("the headers are sent");

    let mut status = String::new();
    tokio::time::timeout(
        Duration::from_secs(5),
        BufReader::new(stream).read_line(&mut status),
    )
    .await
    .expect("the service answers before the body")
    .expect("the status line is read");

    assert!(status.starts_with("HTTP/1.1 401"), "{status}");
}
