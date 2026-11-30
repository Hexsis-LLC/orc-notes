//! Rate limits, stream limits, body limits, and logs that hold no secret
//! (FR-009, AC-008).

mod support;

use std::time::Duration;
use support::{Session, TestService};

mod given_one_address {
    use super::*;

    #[tokio::test]
    async fn when_it_connects_an_eleventh_time_in_a_minute_then_it_is_rate_limited() {
        let service = TestService::start().await;
        service.clock.stop();
        for _ in 0..10 {
            service
                .connect(&orcnotes_sync_server::secrets::connect_token())
                .await;
        }

        let reply = service
            .connect(&orcnotes_sync_server::secrets::connect_token())
            .await;

        assert!(
            reply.status == 429
                && reply.code() == "RATE_LIMITED"
                && reply
                    .header("retry-after")
                    .is_some_and(|wait| wait.parse::<u64>().is_ok_and(|s| s >= 1))
        );
    }
}

mod given_a_connected_machine {
    use super::*;

    async fn setup() -> (TestService, Session, String) {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        let (_id, token) = service.connected_machine(&session, "MacBook").await;
        (service, session, token)
    }

    #[tokio::test]
    async fn when_it_sends_more_than_its_burst_then_it_is_rate_limited() {
        let (service, _session, token) = setup().await;
        service.clock.stop();
        let mut statuses = Vec::new();
        for _ in 0..101 {
            statuses.push(service.machine_get("/v1/hello", &token, None).await.status);
        }

        assert!(statuses.contains(&429));
    }

    #[tokio::test]
    async fn when_it_opens_a_fifth_stream_then_it_is_refused() {
        let (service, _session, token) = setup().await;
        let mut open = Vec::new();
        for _ in 0..4 {
            let mut stream = service.open_stream(&token).await;
            stream.next_event("hello", Duration::from_secs(5)).await;
            open.push(stream);
        }

        let fifth = service.machine_get("/v1/stream", &token, None).await;

        assert_eq!((fifth.status, fifth.code()), (429, "STREAM_LIMIT".into()));
    }

    #[tokio::test]
    async fn then_the_log_never_holds_its_tokens() {
        let (service, session, token) = setup().await;
        let connect = service.add_machine(&session, "omarchy").await;
        service.connect(&connect).await;
        service.machine_get("/v1/hello", &token, None).await;

        let log = service.log_text();

        assert!(!log.contains(&token) && !log.contains(&connect) && !log.contains(&service.secret));
    }

    #[tokio::test]
    async fn then_the_log_names_the_machine_and_route() {
        let (service, _session, token) = setup().await;
        let id = service.machine_get("/v1/hello", &token, None).await.json()["machine"]["id"]
            .as_str()
            .expect("an ID")
            .to_string();

        assert!(
            service
                .log_text()
                .contains(&format!("GET /v1/hello 200 machine={id}"))
        );
    }
}

mod given_a_running_service {
    use super::*;

    #[tokio::test]
    async fn when_a_body_over_the_limit_is_posted_then_it_is_refused_as_too_large() {
        let service = TestService::start().await;
        let big = "a".repeat(orcnotes_sync_server::BODY_LIMIT + 1);

        let reply = service
            .post_form("/sign-in", None, &[("secret", &big)])
            .await;

        assert_eq!(reply.status, 413);
    }
}
