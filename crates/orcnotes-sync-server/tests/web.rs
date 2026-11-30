//! Signing in, sessions, CSRF tokens, lockouts, and the security headers on
//! every page (FR-005, FR-008, AC-004).

mod support;

use support::{Reply, Setup, TestService};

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

mod given_one_address_guessing_behind_a_proxy {
    use super::*;

    const GUESSER: &str = "203.0.113.7";
    const OTHER: &str = "198.51.100.9";

    async fn setup() -> TestService {
        let service = TestService::start_with(Setup {
            trust_proxy: true,
            ..Setup::default()
        })
        .await;
        for _ in 0..5 {
            service
                .try_sign_in(&support::wrong_secret(), Some(GUESSER))
                .await;
        }
        service
    }

    #[tokio::test]
    async fn when_it_tries_the_right_secret_then_it_is_still_locked() {
        let service = setup().await;

        let reply = service
            .try_sign_in(&service.secret.clone(), Some(GUESSER))
            .await;

        assert!(reply.status == 429 && reply.body.contains("locked for this address"));
    }

    #[tokio::test]
    async fn when_another_address_signs_in_then_it_succeeds() {
        let service = setup().await;

        let reply = service
            .try_sign_in(&service.secret.clone(), Some(OTHER))
            .await;

        assert_eq!(reply.status, 303);
    }

    #[tokio::test]
    async fn when_15_minutes_pass_then_it_can_sign_in() {
        let service = setup().await;
        service.clock.advance(time::Duration::minutes(15));

        let reply = service
            .try_sign_in(&service.secret.clone(), Some(GUESSER))
            .await;

        assert_eq!(reply.status, 303);
    }

    #[tokio::test]
    async fn when_the_admin_signs_in_from_elsewhere_then_the_overview_reports_the_lockout() {
        let service = setup().await;
        let session = service.sign_in_from(Some(OTHER)).await;

        let page = service.get("/", Some(&session.cookie)).await;

        assert!(page.body.contains(&format!("For {GUESSER}")));
    }
}

mod given_twenty_wrong_tries_from_many_addresses {
    use super::*;

    async fn setup() -> TestService {
        let service = TestService::start_with(Setup {
            trust_proxy: true,
            ..Setup::default()
        })
        .await;
        for n in 0..20 {
            let address = format!("198.51.100.{}", n % 4 + 1);
            service
                .try_sign_in(&support::wrong_secret(), Some(&address))
                .await;
        }
        service
    }

    #[tokio::test]
    async fn when_a_new_address_tries_the_right_secret_then_it_signs_in() {
        let service = setup().await;

        let reply = service
            .try_sign_in(&service.secret.clone(), Some("192.0.2.1"))
            .await;

        assert_eq!(reply.status, 303);
    }
}

mod given_a_locked_address {
    use super::*;

    const GUESSER: &str = "203.0.113.7";

    async fn setup() -> TestService {
        let service = TestService::start_with(Setup {
            trust_proxy: true,
            ..Setup::default()
        })
        .await;
        for _ in 0..5 {
            service
                .try_sign_in(&support::wrong_secret(), Some(GUESSER))
                .await;
        }
        service
    }

    #[tokio::test]
    async fn when_the_service_restarts_then_the_address_signs_in() {
        let mut service = setup().await;
        service.restart().await;

        let reply = service
            .try_sign_in(&service.secret.clone(), Some(GUESSER))
            .await;

        assert_eq!(reply.status, 303);
    }

    mod when_unlock_runs_beside_the_service {
        use super::*;

        async fn act() -> (TestService, std::process::Output) {
            let service = setup().await;
            let data = service.data.path().to_path_buf();
            let output = tokio::task::spawn_blocking(move || {
                std::process::Command::new(env!("CARGO_BIN_EXE_orcnotes-sync"))
                    .arg("unlock")
                    .env_clear()
                    .env("ORCNOTES_SYNC_DATA_DIR", data)
                    .output()
                    .expect("the binary runs")
            })
            .await
            .expect("unlock finishes");
            (service, output)
        }

        #[tokio::test]
        async fn then_the_address_signs_in() {
            let (service, _output) = act().await;

            let reply = service
                .try_sign_in(&service.secret.clone(), Some(GUESSER))
                .await;

            assert_eq!(reply.status, 303);
        }

        #[tokio::test]
        async fn then_it_says_how_many_lockouts_it_lifted() {
            let (_service, output) = act().await;

            assert_eq!(
                String::from_utf8_lossy(&output.stdout).trim(),
                "Lifted 1 sign-in lockouts."
            );
        }

        #[tokio::test]
        async fn then_the_overview_still_reports_the_lockout() {
            let (service, _output) = act().await;
            let session = service.sign_in_from(Some("192.0.2.1")).await;

            let page = service.get("/", Some(&session.cookie)).await;

            assert!(page.body.contains(&format!("For {GUESSER}")));
        }
    }
}

mod given_no_data_folder {
    #[test]
    fn when_unlock_runs_then_it_exits_1_naming_the_variable() {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_orcnotes-sync"))
            .arg("unlock")
            .env_clear()
            .output()
            .expect("the binary runs");

        assert!(
            output.status.code() == Some(1)
                && String::from_utf8_lossy(&output.stderr).contains("ORCNOTES_SYNC_DATA_DIR")
        );
    }
}

mod given_no_proxy_trusted {
    use super::*;

    #[tokio::test]
    async fn when_a_guesser_varies_x_forwarded_for_then_its_own_address_is_still_locked() {
        let service = TestService::start().await;
        for n in 0..5 {
            service
                .try_sign_in(&support::wrong_secret(), Some(&format!("203.0.113.{n}")))
                .await;
        }

        let reply = service
            .try_sign_in(&service.secret.clone(), Some("192.0.2.200"))
            .await;

        assert_eq!(reply.status, 429);
    }
}
