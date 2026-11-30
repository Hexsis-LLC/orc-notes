//! Machine status, last seen, version, and the live stream's events
//! (FR-007, AC-007).

mod support;

use orcnotes_sync_server::clock::Clock;
use serde_json::Value;
use std::time::Duration;
use support::{Session, TestService};

const WAIT: Duration = Duration::from_secs(5);

mod given_a_machine_that_hasnt_connected {
    use super::*;

    #[tokio::test]
    async fn then_the_web_ui_shows_it_never_connected() {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        service.add_machine(&session, "omarchy").await;

        let page = service.get("/", Some(&session.cookie)).await;

        assert!(page.body.contains("Never connected"));
    }
}

mod given_two_connected_machines {
    use super::*;

    struct Machines {
        service: TestService,
        session: Session,
        mac_token: String,
        arch_id: String,
        arch_token: String,
    }

    async fn setup() -> Machines {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        let (_mac_id, mac_token) = service.connected_machine(&session, "MacBook").await;
        let (arch_id, arch_token) = service.connected_machine(&session, "omarchy").await;
        Machines {
            service,
            session,
            mac_token,
            arch_id,
            arch_token,
        }
    }

    #[tokio::test]
    async fn when_one_holds_its_stream_open_then_the_other_sees_it_live() {
        let m = setup().await;
        let mut stream = m.service.open_stream(&m.arch_token).await;
        stream.next_event("hello", WAIT).await;

        let seen = m.service.machine_seen_by(&m.mac_token, &m.arch_id).await;

        assert_eq!(seen["status"], "live");
    }

    #[tokio::test]
    async fn when_one_holds_its_stream_open_then_the_web_ui_shows_it_live() {
        let m = setup().await;
        let mut stream = m.service.open_stream(&m.arch_token).await;
        stream.next_event("hello", WAIT).await;

        let page = m.service.get("/", Some(&m.session.cookie)).await;

        assert!(page.body.contains(">Live<"));
    }

    #[tokio::test]
    async fn when_its_stream_closes_then_the_other_sees_it_seen() {
        let m = setup().await;
        let mut stream = m.service.open_stream(&m.arch_token).await;
        stream.next_event("hello", WAIT).await;
        drop(stream);

        let seen = wait_for_status(&m.service, &m.mac_token, &m.arch_id, "seen").await;

        assert_eq!(seen["status"], "seen");
    }

    #[tokio::test]
    async fn when_its_stream_closes_three_days_after_it_opened_then_it_was_last_seen_at_the_close()
    {
        let m = setup().await;
        let mut stream = m.service.open_stream(&m.arch_token).await;
        stream.next_event("hello", WAIT).await;
        let opened = m.service.clock.now();
        m.service.clock.advance(time::Duration::days(3));
        drop(stream);

        let seen = wait_for_status(&m.service, &m.mac_token, &m.arch_id, "seen").await;
        let last_seen = seen["last_seen"]
            .as_str()
            .and_then(orcnotes_sync_server::clock::parse)
            .expect("a last-seen time");

        // Stored times keep milliseconds, so allow the open's own fraction.
        assert!(last_seen >= opened + time::Duration::days(3) - time::Duration::milliseconds(1));
    }

    #[tokio::test]
    async fn when_it_sends_its_version_then_the_other_sees_the_version() {
        let m = setup().await;
        m.service
            .machine_get("/v1/hello", &m.arch_token, Some("0.4.0"))
            .await;

        let seen = m.service.machine_seen_by(&m.mac_token, &m.arch_id).await;

        assert_eq!(seen["version"], "0.4.0");
    }

    #[tokio::test]
    async fn when_it_sends_a_malformed_version_then_it_is_refused() {
        let m = setup().await;

        let reply = m
            .service
            .machine_get("/v1/hello", &m.arch_token, Some("0.4.0; drop"))
            .await;

        assert_eq!(
            (reply.status, reply.code()),
            (400, "INVALID_VERSION".into())
        );
    }

    #[tokio::test]
    async fn when_a_request_is_made_an_hour_later_then_its_last_seen_moves() {
        let m = setup().await;
        let before = m.service.machine_seen_by(&m.mac_token, &m.arch_id).await["last_seen"].clone();
        m.service.clock.advance(time::Duration::HOUR);

        m.service
            .machine_get("/v1/hello", &m.arch_token, None)
            .await;
        let after = m.service.machine_seen_by(&m.mac_token, &m.arch_id).await["last_seen"].clone();

        assert!(after.as_str() > before.as_str());
    }
}

mod given_an_open_stream {
    use super::*;

    async fn setup() -> (TestService, Session, support::Stream) {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        let (_id, token) = service.connected_machine(&session, "MacBook").await;
        let stream = service.open_stream(&token).await;
        (service, session, stream)
    }

    #[tokio::test]
    async fn then_its_first_event_is_hello_naming_the_machine() {
        let (_service, _session, mut stream) = setup().await;

        let hello = stream
            .next_event("hello", WAIT)
            .await
            .expect("a hello event");

        assert_eq!(json(&hello)["machine"]["name"], "MacBook");
    }

    #[tokio::test]
    async fn when_another_machine_connects_then_a_machines_event_lists_it() {
        let (service, session, mut stream) = setup().await;
        stream.next_event("hello", WAIT).await;

        service.connected_machine(&session, "omarchy").await;
        let listed = wait_for_machines_event(&mut stream, |machines| {
            machines
                .iter()
                .any(|machine| machine["name"] == "omarchy" && machine["status"] == "seen")
        })
        .await;

        assert!(listed);
    }

    #[tokio::test]
    async fn when_another_machine_is_removed_then_a_machines_event_leaves_it_out() {
        let (service, session, mut stream) = setup().await;
        let connect = service.add_machine(&session, "omarchy").await;
        let id = service.connect(&connect).await.json()["machine"]["id"]
            .as_str()
            .expect("an ID")
            .to_string();
        stream.next_event("hello", WAIT).await;

        service
            .post_form(
                &format!("/machines/{id}/remove"),
                Some(&session.cookie),
                &[("csrf", &session.csrf)],
            )
            .await;
        let left_out = wait_for_machines_event(&mut stream, |machines| {
            machines.iter().all(|machine| machine["name"] != "omarchy")
        })
        .await;

        assert!(left_out);
    }

    #[tokio::test]
    async fn when_it_stays_quiet_then_keep_alives_arrive() {
        let (_service, _session, mut stream) = setup().await;
        stream.next_event("hello", WAIT).await;

        let received = stream.read_for(Duration::from_millis(1500)).await;

        assert!(
            received
                .lines()
                .filter(|line| line.starts_with(':'))
                .count()
                >= 2
        );
    }

    #[tokio::test]
    async fn then_it_is_an_event_stream() {
        let (service, session, _stream) = setup().await;
        let (_id, token) = service.connected_machine(&session, "other").await;

        let response = service
            .client
            .get(service.url("/v1/stream"))
            .header("authorization", format!("Bearer {token}"))
            .send()
            .await
            .expect("an answer");

        assert_eq!(
            response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok()),
            Some("text/event-stream")
        );
    }
}

async fn wait_for_status(service: &TestService, token: &str, id: &str, status: &str) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let seen = service.machine_seen_by(token, id).await;
        if seen["status"] == status || tokio::time::Instant::now() > deadline {
            return seen;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn wait_for_machines_event(
    stream: &mut support::Stream,
    matches: impl Fn(&[Value]) -> bool,
) -> bool {
    let deadline = tokio::time::Instant::now() + WAIT;
    while tokio::time::Instant::now() < deadline {
        let Some(data) = stream.next_event("machines", WAIT).await else {
            return false;
        };
        if matches(
            json(&data)
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default(),
        ) {
            return true;
        }
    }
    false
}

fn json(data: &str) -> Value {
    serde_json::from_str(data).expect("event data is JSON")
}
