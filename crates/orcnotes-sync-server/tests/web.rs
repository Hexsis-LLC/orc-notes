//! Signing in, sessions, CSRF tokens, and the security headers on
//! every page (FR-005, FR-008, AC-004).

mod support;

use support::{Reply, TestService};

mod given_no_session {
    use super::*;

    #[tokio::test]
    async fn when_the_overview_is_requested_then_it_redirects_to_sign_in() {
        let service = TestService::start().await;

        let reply = service.get("/", None).await;

        assert_eq!(
            (reply.status, reply.header("location")),
            (303, Some("/sign-in".into()))
        );
    }

    #[tokio::test]
    async fn when_the_machines_page_is_requested_then_it_redirects_to_sign_in() {
        let service = TestService::start().await;

        let reply = service.get("/machines", None).await;

        assert_eq!(reply.header("location").as_deref(), Some("/sign-in"));
    }

    #[tokio::test]
    async fn when_a_machine_is_posted_then_it_redirects_and_adds_nothing() {
        let service = TestService::start().await;

        let reply = service
            .post_form("/machines", None, &[("name", "MacBook")])
            .await;

        assert_eq!(
            (
                reply.status,
                service
                    .running()
                    .state
                    .store
                    .machines()
                    .expect("reads")
                    .len()
            ),
            (303, 0)
        );
    }

    #[tokio::test]
    async fn when_the_stylesheet_is_requested_then_it_is_served() {
        let service = TestService::start().await;

        let reply = service.get("/style.css", None).await;

        assert!(
            reply.status == 200
                && reply
                    .header("content-type")
                    .is_some_and(|t| t.starts_with("text/css"))
        );
    }
}

mod given_the_right_secret {
    use super::*;

    async fn act() -> (TestService, Reply) {
        let service = TestService::start().await;
        let reply = service.try_sign_in(&service.secret.clone(), None).await;
        (service, reply)
    }

    #[tokio::test]
    async fn when_signing_in_then_the_cookie_is_host_prefixed_secure_http_only_and_strict() {
        let (_service, reply) = act().await;
        let cookie = reply.set_cookie().expect("a cookie");

        assert!(
            cookie.starts_with("__Host-orcnotes-sync-session=")
                && [
                    "Path=/",
                    "Secure",
                    "HttpOnly",
                    "SameSite=Strict",
                    "Max-Age=43200"
                ]
                .iter()
                .all(|attribute| cookie.split("; ").any(|part| part == *attribute)),
            "{cookie}"
        );
    }

    #[tokio::test]
    async fn when_signing_in_then_the_database_holds_the_cookies_hash_not_its_value() {
        let (service, reply) = act().await;
        let value = reply
            .set_cookie()
            .and_then(|cookie| cookie.split(';').next().map(str::to_string))
            .and_then(|pair| pair.split_once('=').map(|(_, value)| value.to_string()))
            .expect("a cookie value");

        let stored = service.running().state.store.all_text().expect("reads");

        assert!(
            !stored.contains(&value)
                && stored.contains(&orcnotes_sync_server::secrets::hash(&value))
        );
    }

    #[tokio::test]
    async fn when_signing_in_then_the_log_never_holds_the_secret() {
        let (service, _reply) = act().await;

        assert!(!service.log_text().contains(&service.secret));
    }
}

mod given_a_signed_in_admin {
    use super::*;

    async fn setup() -> (TestService, support::Session) {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        (service, session)
    }

    #[tokio::test]
    async fn when_a_form_is_posted_without_the_csrf_token_then_it_is_refused() {
        let (service, session) = setup().await;

        let reply = service
            .post_form("/machines", Some(&session.cookie), &[("name", "MacBook")])
            .await;

        assert_eq!(reply.status, 403);
    }

    #[tokio::test]
    async fn when_a_form_is_posted_without_the_csrf_token_then_nothing_is_added() {
        let (service, session) = setup().await;

        service
            .post_form(
                "/machines",
                Some(&session.cookie),
                &[("csrf", "forged"), ("name", "MacBook")],
            )
            .await;

        assert!(
            service
                .running()
                .state
                .store
                .machines()
                .expect("reads")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn when_signing_out_then_the_cookie_no_longer_signs_in() {
        let (service, session) = setup().await;
        service
            .post_form(
                "/sign-out",
                Some(&session.cookie),
                &[("csrf", &session.csrf)],
            )
            .await;

        let reply = service.get("/", Some(&session.cookie)).await;

        assert_eq!(reply.header("location").as_deref(), Some("/sign-in"));
    }

    #[tokio::test]
    async fn when_twelve_hours_pass_then_the_session_has_ended() {
        let (service, session) = setup().await;
        service.clock.advance(time::Duration::hours(12));

        let reply = service.get("/", Some(&session.cookie)).await;

        assert_eq!(reply.header("location").as_deref(), Some("/sign-in"));
    }

    #[tokio::test]
    async fn when_the_secret_changes_then_the_session_has_ended() {
        let (mut service, session) = setup().await;
        service
            .restart_with_secret(orcnotes_sync_server::secrets::random_hex())
            .await;

        let reply = service.get("/", Some(&session.cookie)).await;

        assert_eq!(reply.header("location").as_deref(), Some("/sign-in"));
    }

    #[tokio::test]
    async fn when_the_service_restarts_with_the_same_secret_then_the_session_has_ended() {
        let (mut service, session) = setup().await;
        service.restart().await;

        let reply = service.get("/", Some(&session.cookie)).await;

        assert_eq!(reply.header("location").as_deref(), Some("/sign-in"));
    }

    #[tokio::test]
    async fn then_the_database_holds_nothing_derived_from_the_secret() {
        let (service, _session) = setup().await;
        let hashed = orcnotes_sync_server::secrets::hash(&service.secret);
        let fingerprint_from_the_secret =
            orcnotes_sync_server::secrets::hash(&format!("orcnotes-sync session {hashed}"));

        let stored = service.running().state.store.all_text().expect("reads");

        assert!(
            !stored.contains(&hashed)
                && !stored.contains(&fingerprint_from_the_secret)
                && !stored.contains(&service.secret)
        );
    }

    #[tokio::test]
    async fn then_every_page_carries_the_security_headers() {
        let (service, session) = setup().await;
        let mut pages = Vec::new();
        for path in [
            "/",
            "/machines",
            "/connect",
            "/sign-in",
            "/style.css",
            "/healthz",
            "/nowhere",
        ] {
            pages.push(service.get(path, Some(&session.cookie)).await);
        }

        assert!(pages.iter().all(|page| {
            page.header("content-security-policy").as_deref()
                == Some(orcnotes_sync_server::CONTENT_SECURITY_POLICY)
                && page.header("x-content-type-options").as_deref() == Some("nosniff")
                && page.header("referrer-policy").as_deref() == Some("no-referrer")
        }));
    }

    #[tokio::test]
    async fn then_no_page_holds_a_script() {
        let (service, session) = setup().await;
        service.add_machine(&session, "MacBook").await;
        let mut bodies = String::new();
        for path in ["/", "/machines", "/connect", "/sign-in"] {
            bodies.push_str(&service.get(path, Some(&session.cookie)).await.body);
        }

        assert!(!bodies.to_ascii_lowercase().contains("<script"));
    }

    #[tokio::test]
    async fn when_a_machine_name_holds_markup_then_the_page_escapes_it() {
        let (service, session) = setup().await;
        service.add_machine(&session, "<b>MacBook</b>").await;

        let page = service.get("/machines", Some(&session.cookie)).await;

        assert!(page.body.contains("&#60;b&#62;MacBook") || page.body.contains("&lt;b&gt;MacBook"));
    }
}

mod given_twenty_wrong_tries_from_one_address {
    use super::*;

    async fn setup() -> TestService {
        let service = TestService::start().await;
        for _ in 0..20 {
            service.try_sign_in(&support::wrong_secret(), None).await;
            // Past the sign-in rate limit's refill, which isn't under test here.
            service.clock.advance(time::Duration::seconds(2));
        }
        service
    }

    #[tokio::test]
    async fn when_that_address_tries_the_right_secret_then_it_signs_in() {
        let service = setup().await;

        let reply = service.try_sign_in(&service.secret.clone(), None).await;

        assert_eq!(reply.status, 303);
    }

    #[tokio::test]
    async fn then_no_event_row_is_written_for_them() {
        let service = setup().await;

        let events = service
            .running()
            .state
            .store
            .count_rows_for_tests("events")
            .expect("counts");

        assert_eq!(events, 0);
    }

    #[tokio::test]
    async fn when_the_admin_signs_in_then_the_overview_counts_them() {
        let service = setup().await;
        let session = service.sign_in().await;

        let page = service.get("/", Some(&session.cookie)).await;

        assert!(
            page.body
                .contains("Wrong sign-in tries in the last 7 days: 20.")
        );
    }

    #[tokio::test]
    async fn when_it_tries_a_wrong_secret_again_then_it_is_told_the_secret_is_wrong() {
        let service = setup().await;

        let reply = service.try_sign_in(&support::wrong_secret(), None).await;

        assert_eq!(reply.status, 401);
    }
}

mod given_wrong_tries_every_day_for_forty_days {
    use super::*;

    async fn setup() -> TestService {
        let service = TestService::start().await;
        for _ in 0..40 {
            for _ in 0..3 {
                service.try_sign_in(&support::wrong_secret(), None).await;
            }
            service.clock.advance(time::Duration::DAY);
        }
        service
    }

    #[tokio::test]
    async fn then_the_database_keeps_at_most_thirty_days_of_counts() {
        let service = setup().await;

        let days = service
            .running()
            .state
            .store
            .count_rows_for_tests("wrong_sign_ins")
            .expect("counts");

        assert!(days <= orcnotes_sync_server::store::WRONG_SIGN_IN_DAYS);
    }
}

mod given_one_address_signing_in_quickly {
    use super::*;

    async fn setup() -> TestService {
        let service = TestService::start().await;
        service.clock.stop();
        for _ in 0..10 {
            service.try_sign_in(&support::wrong_secret(), None).await;
        }
        service
    }

    #[tokio::test]
    async fn when_it_tries_an_eleventh_wrong_secret_at_once_then_it_is_asked_to_wait() {
        let service = setup().await;

        let reply = service.try_sign_in(&support::wrong_secret(), None).await;

        assert!(reply.status == 429 && reply.header("retry-after").is_some());
    }

    #[tokio::test]
    async fn when_the_right_secret_follows_at_once_then_it_signs_in() {
        let service = setup().await;

        let reply = service.try_sign_in(&service.secret.clone(), None).await;

        assert_eq!(reply.status, 303);
    }

    #[tokio::test]
    async fn when_an_eleventh_wrong_secret_is_refused_then_it_isnt_counted() {
        let service = setup().await;
        service.try_sign_in(&support::wrong_secret(), None).await;
        let session = service.sign_in().await;

        let page = service.get("/", Some(&session.cookie)).await;

        assert!(
            page.body
                .contains("Wrong sign-in tries in the last 7 days: 10.")
        );
    }
}

mod given_a_wrong_sign_in_try {
    use super::*;

    async fn setup() -> TestService {
        let service = TestService::start().await;
        service.try_sign_in(&support::wrong_secret(), None).await;
        service
    }

    #[tokio::test]
    async fn when_six_days_pass_then_the_overview_still_counts_it() {
        let service = setup().await;
        service.clock.advance(time::Duration::days(6));
        let session = service.sign_in().await;

        let page = service.get("/", Some(&session.cookie)).await;

        assert!(
            page.body
                .contains("Wrong sign-in tries in the last 7 days: 1.")
        );
    }

    #[tokio::test]
    async fn when_seven_days_pass_then_the_overview_no_longer_counts_it() {
        let service = setup().await;
        service.clock.advance(time::Duration::days(7));
        let session = service.sign_in().await;

        let page = service.get("/", Some(&session.cookie)).await;

        assert!(
            page.body
                .contains("Wrong sign-in tries in the last 7 days: 0.")
        );
    }
}
