//! Machines, their connect tokens and machine tokens, and removing them
//! (FR-006, FR-007, AC-005, AC-006).

mod support;

use support::{PUBLIC_URL, Reply, Session, TestService};
use time::Duration;

mod given_a_signed_in_admin {
    use super::*;

    async fn setup() -> (TestService, Session) {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        (service, session)
    }

    mod when_a_machine_is_added {
        use super::*;

        async fn act() -> (TestService, Reply) {
            let (service, session) = setup().await;
            let reply = service
                .post_form(
                    "/machines",
                    Some(&session.cookie),
                    &[("csrf", &session.csrf), ("name", "MacBook")],
                )
                .await;
            (service, reply)
        }

        #[tokio::test]
        async fn then_the_page_shows_a_connect_token() {
            let (_service, reply) = act().await;

            assert!(
                support::connect_token_in(&reply.body).is_some_and(|token| token.len() == 12 + 64)
            );
        }

        #[tokio::test]
        async fn then_the_connect_command_uses_the_public_url() {
            let (_service, reply) = act().await;
            let token = support::connect_token_in(&reply.body).expect("a token");

            assert!(reply.body.contains(&format!(
                "orcnotes sync connect {PUBLIC_URL} --token {token}"
            )));
        }

        // People read every time in their own zone, and the page has no
        // script to learn it, so it says how long the token works instead
        // of when it stops (docs/product-decisions.md, "Show every time in
        // the person's local time zone").
        #[tokio::test]
        async fn then_the_page_says_the_token_works_for_the_next_hour() {
            let (_service, reply) = act().await;

            assert!(reply.body.contains("It works once, for the next hour."));
        }

        #[tokio::test]
        async fn then_the_page_shows_no_utc_time() {
            let (_service, reply) = act().await;

            assert!(!reply.body.contains("UTC"));
        }

        #[tokio::test]
        async fn then_the_page_isnt_cached() {
            let (_service, reply) = act().await;

            assert_eq!(reply.header("cache-control").as_deref(), Some("no-store"));
        }

        #[tokio::test]
        async fn then_the_machines_page_doesnt_show_the_token_again() {
            let (service, reply) = act().await;
            let token = support::connect_token_in(&reply.body).expect("a token");
            let session = service.sign_in().await;

            let page = service.get("/machines", Some(&session.cookie)).await;

            assert!(!page.body.contains(&token));
        }
    }

    #[tokio::test]
    async fn when_a_second_machine_takes_the_same_name_in_other_case_then_it_is_refused() {
        let (service, session) = setup().await;
        service.add_machine(&session, "MacBook").await;

        let reply = service
            .post_form(
                "/machines",
                Some(&session.cookie),
                &[("csrf", &session.csrf), ("name", "macbook")],
            )
            .await;

        assert_eq!(reply.status, 409);
    }

    #[tokio::test]
    async fn when_a_name_is_blank_then_it_is_refused() {
        let (service, session) = setup().await;

        let reply = service
            .post_form(
                "/machines",
                Some(&session.cookie),
                &[("csrf", &session.csrf), ("name", "   ")],
            )
            .await;

        assert_eq!(reply.status, 422);
    }
}

mod given_nine_machines {
    use super::*;

    async fn setup() -> (TestService, Session) {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        for n in 1..=9 {
            service.add_machine(&session, &format!("machine {n}")).await;
        }
        (service, session)
    }

    #[tokio::test]
    async fn when_a_tenth_is_added_then_it_is_refused() {
        let (service, session) = setup().await;

        let reply = service
            .post_form(
                "/machines",
                Some(&session.cookie),
                &[("csrf", &session.csrf), ("name", "machine 10")],
            )
            .await;

        assert!(reply.status == 409 && reply.body.contains("All nine slots are in use"));
    }
}

mod given_an_unused_connect_token {
    use super::*;

    async fn setup() -> (TestService, Session, String) {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        let token = service.add_machine(&session, "omarchy").await;
        (service, session, token)
    }

    mod when_a_machine_connects_with_it {
        use super::*;

        async fn act() -> (TestService, String, Reply) {
            let (service, _session, token) = setup().await;
            let reply = service.connect(&token).await;
            (service, token, reply)
        }

        #[tokio::test]
        async fn then_it_gets_a_machine_token() {
            let (_service, _token, reply) = act().await;

            assert!(
                reply.json()["token"]
                    .as_str()
                    .is_some_and(|token| token.starts_with("ocs_machine_"))
            );
        }

        #[tokio::test]
        async fn then_it_learns_its_name_and_slot() {
            let (_service, _token, reply) = act().await;
            let machine = &reply.json()["machine"];

            assert_eq!(
                (machine["name"].as_str(), machine["slot"].as_u64()),
                (Some("omarchy"), Some(1))
            );
        }

        #[tokio::test]
        async fn then_hello_accepts_the_machine_token() {
            let (service, _token, reply) = act().await;
            let machine_token = reply.json()["token"].as_str().expect("a token").to_string();

            let hello = service.machine_get("/v1/hello", &machine_token, None).await;

            assert_eq!(hello.json()["machine"]["name"], "omarchy");
        }

        #[tokio::test]
        async fn then_a_second_use_is_refused() {
            let (service, token, _reply) = act().await;

            let again = service.connect(&token).await;

            assert_eq!(
                (again.status, again.code()),
                (401, "CONNECT_TOKEN_INVALID".into())
            );
        }

        #[tokio::test]
        async fn then_the_database_holds_neither_token() {
            let (service, token, reply) = act().await;
            let machine_token = reply.json()["token"].as_str().expect("a token").to_string();

            let stored = service
                .running()
                .state
                .store
                .all_text()
                .expect("the database reads");

            assert!(!stored.contains(&token) && !stored.contains(&machine_token));
        }
    }

    #[tokio::test]
    async fn when_it_is_used_after_an_hour_then_it_is_refused() {
        let (service, _session, token) = setup().await;
        service.clock.advance(Duration::HOUR + Duration::SECOND);

        let reply = service.connect(&token).await;

        assert_eq!(reply.code(), "CONNECT_TOKEN_INVALID");
    }

    #[tokio::test]
    async fn when_a_new_connect_token_is_issued_then_the_old_one_is_refused() {
        let (service, session, token) = setup().await;
        let id = machine_id(&service, &session).await;
        service
            .post_form(
                &format!("/machines/{id}/token"),
                Some(&session.cookie),
                &[("csrf", &session.csrf)],
            )
            .await;

        let reply = service.connect(&token).await;

        assert_eq!(reply.code(), "CONNECT_TOKEN_INVALID");
    }
}

mod given_an_unknown_connect_token {
    use super::*;

    #[tokio::test]
    async fn when_a_machine_connects_with_it_then_it_is_refused() {
        let service = TestService::start().await;

        let reply = service
            .connect(&orcnotes_sync_server::secrets::connect_token())
            .await;

        assert_eq!(
            (reply.status, reply.code()),
            (401, "CONNECT_TOKEN_INVALID".into())
        );
    }
}

mod given_a_connected_machine {
    use super::*;

    async fn setup() -> (TestService, Session, String, String) {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        let (id, token) = service.connected_machine(&session, "MacBook").await;
        (service, session, id, token)
    }

    #[tokio::test]
    async fn when_it_connects_again_with_a_new_connect_token_then_its_old_token_stops() {
        let (service, session, id, old_token) = setup().await;
        let reply = service
            .post_form(
                &format!("/machines/{id}/token"),
                Some(&session.cookie),
                &[("csrf", &session.csrf)],
            )
            .await;
        let new_connect = support::connect_token_in(&reply.body).expect("a token");
        service.connect(&new_connect).await;

        let hello = service.machine_get("/v1/hello", &old_token, None).await;

        assert_eq!((hello.status, hello.code()), (401, "TOKEN_INVALID".into()));
    }

    mod when_it_reconnects_with_a_new_connect_token_while_its_old_token_holds_a_stream {
        use super::*;

        async fn act() -> (TestService, String, support::Stream) {
            let (service, session, id, old_token) = setup().await;
            let mut old_stream = service.open_stream(&old_token).await;
            old_stream
                .next_event("hello", std::time::Duration::from_secs(5))
                .await
                .expect("the stream opens");
            let reply = service
                .post_form(
                    &format!("/machines/{id}/token"),
                    Some(&session.cookie),
                    &[("csrf", &session.csrf)],
                )
                .await;
            let connect = support::connect_token_in(&reply.body).expect("a token");
            let new_token = service.connect(&connect).await.json()["token"]
                .as_str()
                .expect("a machine token")
                .to_string();
            (service, new_token, old_stream)
        }

        #[tokio::test]
        async fn then_the_old_tokens_stream_ends() {
            let (_service, _new_token, mut old_stream) = act().await;

            assert!(
                old_stream
                    .ends_within(std::time::Duration::from_secs(5))
                    .await
            );
        }

        #[tokio::test]
        async fn then_the_new_token_can_open_four_streams() {
            let (service, new_token, mut old_stream) = act().await;
            old_stream
                .ends_within(std::time::Duration::from_secs(5))
                .await;
            let mut statuses = Vec::new();
            let mut open = Vec::new();
            for _ in 0..4 {
                let mut stream = service.open_stream(&new_token).await;
                statuses.push(stream.status);
                stream
                    .next_event("hello", std::time::Duration::from_secs(5))
                    .await;
                open.push(stream);
            }

            assert_eq!(statuses, [200, 200, 200, 200]);
        }
    }

    mod when_it_is_removed {
        use super::*;

        async fn act() -> (TestService, Session, String, support::Stream) {
            let (service, session, id, token) = setup().await;
            let mut stream = service.open_stream(&token).await;
            stream
                .next_event("hello", std::time::Duration::from_secs(5))
                .await
                .expect("the stream opens");
            service
                .post_form(
                    &format!("/machines/{id}/remove"),
                    Some(&session.cookie),
                    &[("csrf", &session.csrf)],
                )
                .await;
            (service, session, token, stream)
        }

        #[tokio::test]
        async fn then_its_next_request_is_refused_as_removed() {
            let (service, _session, token, _stream) = act().await;

            let hello = service.machine_get("/v1/hello", &token, None).await;

            assert_eq!(
                (hello.status, hello.code()),
                (403, "MACHINE_REMOVED".into())
            );
        }

        #[tokio::test]
        async fn then_its_open_stream_ends() {
            let (_service, _session, _token, mut stream) = act().await;

            assert!(stream.ends_within(std::time::Duration::from_secs(5)).await);
        }

        #[tokio::test]
        async fn then_the_next_machine_added_takes_its_slot() {
            let (service, session, _token, _stream) = act().await;
            let connect = service.add_machine(&session, "omarchy").await;

            let reply = service.connect(&connect).await;

            assert_eq!(reply.json()["machine"]["slot"], 1);
        }
    }
}

mod given_no_token {
    use super::*;

    #[tokio::test]
    async fn when_hello_is_requested_then_it_is_refused() {
        let service = TestService::start().await;

        let reply = service
            .client
            .get(service.url("/v1/hello"))
            .send()
            .await
            .expect("an answer");

        assert_eq!(reply.status().as_u16(), 401);
    }
}

async fn machine_id(service: &TestService, session: &Session) -> String {
    let page = service.get("/machines", Some(&session.cookie)).await;
    let start = page.body.find("/machines/").expect("a machine's link") + "/machines/".len();
    page.body[start..]
        .chars()
        .take_while(|c| *c != '/')
        .collect()
}

mod given_two_machines_one_holding_a_stream {
    use super::*;

    mod when_the_other_reconnects_with_a_new_connect_token {
        use super::*;

        async fn act() -> (TestService, String, support::Stream) {
            let service = TestService::start().await;
            let session = service.sign_in().await;
            let (_mac_id, mac_token) = service.connected_machine(&session, "MacBook").await;
            let (arch_id, _arch_token) = service.connected_machine(&session, "omarchy").await;
            let mut mac_stream = service.open_stream(&mac_token).await;
            mac_stream
                .next_event("hello", std::time::Duration::from_secs(5))
                .await
                .expect("the stream opens");
            let reply = service
                .post_form(
                    &format!("/machines/{arch_id}/token"),
                    Some(&session.cookie),
                    &[("csrf", &session.csrf)],
                )
                .await;
            let connect = support::connect_token_in(&reply.body).expect("a token");
            service.connect(&connect).await;
            (service, mac_token, mac_stream)
        }

        #[tokio::test]
        async fn then_the_first_machines_stream_still_delivers_events() {
            let (_service, _mac_token, mut mac_stream) = act().await;

            let event = mac_stream
                .next_event("machines", std::time::Duration::from_secs(5))
                .await;

            assert!(event.is_some());
        }
        #[tokio::test]
        async fn then_the_first_machine_is_still_live() {
            let (service, mac_token, _mac_stream) = act().await;
            let id = service
                .machine_get("/v1/hello", &mac_token, None)
                .await
                .json()["machine"]["id"]
                .as_str()
                .expect("an ID")
                .to_string();

            let seen = service.machine_seen_by(&mac_token, &id).await;

            assert_eq!(seen["status"], "live");
        }
    }

    // Review of PR #142, M1: each list of machines carries the last
    // operation's seq, in an event a 0.5.0 client doesn't read.
    mod when_the_first_has_sent_work_and_the_other_reconnects {
        use super::*;

        /// The Mac sends two operations, then omarchy reconnects, which
        /// lists the machines again on the Mac's stream.
        async fn act() -> (TestService, String, support::Stream) {
            let service = TestService::start().await;
            let session = service.sign_in().await;
            let (mac_id, mac_token) = service.connected_machine(&session, "MacBook").await;
            let (arch_id, _arch_token) = service.connected_machine(&session, "omarchy").await;
            let mut mac_stream = service.open_stream(&mac_token).await;
            mac_stream
                .next_event("hello", std::time::Duration::from_secs(5))
                .await
                .expect("the stream opens");
            let ops = [
                support::machine_add(&mac_id, 1, "box"),
                support::machine_add(&mac_id, 2, "box"),
            ];
            service.send_ops(&mac_token, &ops).await;
            let reply = service
                .post_form(
                    &format!("/machines/{arch_id}/token"),
                    Some(&session.cookie),
                    &[("csrf", &session.csrf)],
                )
                .await;
            let connect = support::connect_token_in(&reply.body).expect("a token");
            service.connect(&connect).await;
            (service, mac_token, mac_stream)
        }

        #[tokio::test]
        async fn then_a_machines_at_event_carries_the_services_last_seq() {
            let (service, mac_token, mut mac_stream) = act().await;
            let last_seq = service
                .machine_get("/v1/hello", &mac_token, None)
                .await
                .json()["service"]["last_seq"]
                .clone();

            // Events from before the operations come first; the reconnect's
            // follows them.
            let mut seqs = Vec::new();
            while let Some(at) = mac_stream
                .next_event("machines_at", std::time::Duration::from_millis(500))
                .await
            {
                let at: serde_json::Value = serde_json::from_str(&at).unwrap();
                seqs.push(at["last_seq"].clone());
            }

            assert_eq!(
                (seqs.last().cloned(), last_seq),
                (Some(serde_json::json!(2)), serde_json::json!(2))
            );
        }

        #[tokio::test]
        async fn then_a_machines_at_event_carries_the_same_list_as_machines() {
            let (_service, _mac_token, mut mac_stream) = act().await;
            let listed = mac_stream
                .next_event("machines", std::time::Duration::from_secs(5))
                .await
                .expect("a machines event");

            let at = mac_stream
                .next_event("machines_at", std::time::Duration::from_secs(5))
                .await
                .expect("a machines_at event");

            let at: serde_json::Value = serde_json::from_str(&at).unwrap();
            let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
            assert_eq!(at["machines"], listed);
        }
    }
}
