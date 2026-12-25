//! The service's settings and start-up refusals (FR-003, AC-003), and the
//! `healthcheck` command (FR-009).

mod support;

use orcnotes_sync_server::config::{Config, ConfigError};
use orcnotes_sync_server::secrets;
use std::collections::HashMap;
use std::process::Command;
use support::TestService;

mod given_valid_settings {
    use super::*;

    #[test]
    fn then_they_are_read() {
        let config = config_from(&valid()).expect("valid settings");

        assert_eq!(config.public_url, "https://sync.example.test");
    }

    #[test]
    fn when_the_public_url_ends_in_a_slash_then_it_is_dropped() {
        let mut env = valid();
        env.insert(
            "ORCNOTES_SYNC_PUBLIC_URL",
            "https://sync.example.test/".into(),
        );

        let config = config_from(&env).expect("valid settings");

        assert_eq!(config.public_url, "https://sync.example.test");
    }

    #[test]
    fn when_the_public_url_is_plain_http_on_localhost_then_it_is_accepted() {
        let mut env = valid();
        env.insert("ORCNOTES_SYNC_PUBLIC_URL", "http://localhost:8080".into());

        assert!(config_from(&env).is_ok());
    }
}

mod given_settings_missing_or_invalid {
    use super::*;

    #[test]
    fn when_the_secret_is_missing_then_the_refusal_names_it() {
        let mut env = valid();
        env.remove("ORCNOTES_SYNC_ADMIN_SECRET");

        let error = config_from(&env).expect_err("refused");

        assert!(
            error.0.contains("ORCNOTES_SYNC_ADMIN_SECRET isn't set"),
            "{error}"
        );
    }

    #[test]
    fn when_the_secret_is_63_characters_then_it_is_refused() {
        let mut env = valid();
        env.insert(
            "ORCNOTES_SYNC_ADMIN_SECRET",
            secrets::random_hex()[..63].to_string(),
        );

        let error = config_from(&env).expect_err("refused");

        assert!(
            error
                .0
                .contains("is 63 characters long; it must be at least 64"),
            "{error}"
        );
    }

    #[test]
    fn when_the_secret_is_63_characters_then_the_refusal_gives_the_command() {
        let mut env = valid();
        env.insert(
            "ORCNOTES_SYNC_ADMIN_SECRET",
            secrets::random_hex()[..63].to_string(),
        );

        let error = config_from(&env).expect_err("refused");

        assert!(error.0.contains("`openssl rand -hex 32`"), "{error}");
    }

    #[test]
    fn when_the_secret_is_64_characters_then_it_is_accepted() {
        let mut env = valid();
        env.insert("ORCNOTES_SYNC_ADMIN_SECRET", secrets::random_hex());

        assert!(config_from(&env).is_ok());
    }

    #[test]
    fn when_the_secret_is_64_spaces_then_it_is_refused_as_blank() {
        let mut env = valid();
        env.insert("ORCNOTES_SYNC_ADMIN_SECRET", " ".repeat(64));

        let error = config_from(&env).expect_err("refused");

        assert!(
            error.0.contains("ORCNOTES_SYNC_ADMIN_SECRET is blank"),
            "{error}"
        );
    }

    #[test]
    fn when_the_secret_has_a_trailing_line_break_then_it_is_refused() {
        let mut env = valid();
        env.insert(
            "ORCNOTES_SYNC_ADMIN_SECRET",
            format!("{}\n", secrets::random_hex()),
        );

        let error = config_from(&env).expect_err("refused");

        assert!(
            error
                .0
                .contains("starts or ends with spaces or line breaks"),
            "{error}"
        );
    }

    #[test]
    fn when_the_secret_has_leading_spaces_then_it_is_refused() {
        let mut env = valid();
        env.insert(
            "ORCNOTES_SYNC_ADMIN_SECRET",
            format!("  {}", secrets::random_hex()),
        );

        let error = config_from(&env).expect_err("refused");

        assert!(
            error
                .0
                .contains("starts or ends with spaces or line breaks"),
            "{error}"
        );
    }

    #[test]
    fn when_the_public_url_is_missing_then_the_refusal_names_it() {
        let mut env = valid();
        env.remove("ORCNOTES_SYNC_PUBLIC_URL");

        let error = config_from(&env).expect_err("refused");

        assert!(
            error.0.contains("ORCNOTES_SYNC_PUBLIC_URL isn't set"),
            "{error}"
        );
    }

    #[test]
    fn when_the_public_url_is_plain_http_on_another_host_then_it_is_refused() {
        let mut env = valid();
        env.insert(
            "ORCNOTES_SYNC_PUBLIC_URL",
            "http://sync.example.test".into(),
        );

        let error = config_from(&env).expect_err("refused");

        assert!(error.0.contains("a plain http:// address"), "{error}");
    }

    #[test]
    fn when_the_data_folder_is_missing_then_the_refusal_names_it() {
        let mut env = valid();
        env.remove("ORCNOTES_SYNC_DATA_DIR");

        let error = config_from(&env).expect_err("refused");

        assert!(
            error.0.contains("ORCNOTES_SYNC_DATA_DIR isn't set"),
            "{error}"
        );
    }

    #[test]
    fn when_the_port_isnt_a_number_then_the_refusal_names_it() {
        let mut env = valid();
        env.insert("ORCNOTES_SYNC_PORT", "eighty".into());

        let error = config_from(&env).expect_err("refused");

        assert!(
            error.0.starts_with("ORCNOTES_SYNC_PORT is `eighty`"),
            "{error}"
        );
    }

    #[test]
    fn when_trust_proxy_isnt_true_or_false_then_the_refusal_names_it() {
        let mut env = valid();
        env.insert("ORCNOTES_SYNC_TRUST_PROXY", "yes".into());

        let error = config_from(&env).expect_err("refused");

        assert!(
            error.0.starts_with("ORCNOTES_SYNC_TRUST_PROXY is `yes`"),
            "{error}"
        );
    }
}

mod given_the_health_check_address {
    use orcnotes_sync_server::config::health_address;

    #[test]
    fn when_the_service_binds_every_ipv4_address_then_it_dials_ipv4_loopback() {
        let addr = health_address(Some("0.0.0.0"), Some("8080")).expect("an address");

        assert_eq!(addr.to_string(), "127.0.0.1:8080");
    }

    #[test]
    fn when_the_service_binds_every_ipv6_address_then_it_dials_ipv6_loopback() {
        let addr = health_address(Some("::"), Some("8080")).expect("an address");

        assert_eq!(addr.to_string(), "[::1]:8080");
    }

    #[test]
    fn when_the_service_binds_one_address_then_it_dials_that_address() {
        let addr = health_address(Some("10.0.0.5"), Some("9000")).expect("an address");

        assert_eq!(addr.to_string(), "10.0.0.5:9000");
    }

    #[test]
    fn when_nothing_is_set_then_it_dials_loopback_on_the_default_port() {
        let addr = health_address(None, None).expect("an address");

        assert_eq!(addr.to_string(), "127.0.0.1:8080");
    }

    #[test]
    fn when_the_bind_address_isnt_an_ip_then_the_refusal_names_it() {
        let error = health_address(Some("example"), None).expect_err("refused");

        assert!(
            error.0.starts_with("ORCNOTES_SYNC_BIND is `example`"),
            "{error}"
        );
    }
}

mod given_the_built_binary {
    use super::*;

    #[test]
    fn when_it_serves_with_no_settings_then_it_exits_1_naming_the_secret() {
        let output = Command::new(env!("CARGO_BIN_EXE_orcnotes-sync"))
            .arg("serve")
            .env_clear()
            .output()
            .expect("the binary runs");

        assert_eq!(output.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("ORCNOTES_SYNC_ADMIN_SECRET isn't set")
        );
    }

    #[test]
    fn when_it_gets_an_unknown_command_then_it_exits_2() {
        let output = Command::new(env!("CARGO_BIN_EXE_orcnotes-sync"))
            .arg("serv")
            .env_clear()
            .output()
            .expect("the binary runs");

        assert_eq!(output.status.code(), Some(2));
    }
}

#[cfg(unix)]
mod given_a_data_folder_the_service_cant_write {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn when_the_service_starts_then_it_refuses_with_the_chown_fix() {
        let parent = tempfile::TempDir::new().expect("a temporary folder");
        let data = parent.path().join("data");
        std::fs::create_dir(&data).expect("the data folder");
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o500)).expect("read-only");
        let mut env = valid();
        env.insert("ORCNOTES_SYNC_DATA_DIR", data.to_string_lossy().to_string());
        let config = config_from(&env).expect("valid settings");

        let error = orcnotes_sync_server::start(config, Default::default())
            .await
            .err()
            .expect("refused");
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o700))
            .expect("writable again");

        assert!(error.0.contains("chown -R 65532:65532"), "{error}");
    }
}

mod given_a_running_service {
    use super::*;

    async fn setup() -> TestService {
        TestService::start().await
    }

    #[tokio::test]
    async fn when_healthcheck_runs_against_its_port_then_it_exits_0() {
        let service = setup().await;
        let port = service.running().addr.port().to_string();

        let status = tokio::task::spawn_blocking(move || {
            Command::new(env!("CARGO_BIN_EXE_orcnotes-sync"))
                .arg("healthcheck")
                .env_clear()
                // Windows opens no socket for a program without it.
                .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
                .env("ORCNOTES_SYNC_PORT", port)
                .env("ORCNOTES_SYNC_BIND", "127.0.0.1")
                .status()
                .expect("the binary runs")
        })
        .await
        .expect("the check finishes");

        assert_eq!(status.code(), Some(0));
    }

    #[tokio::test]
    async fn when_healthz_is_requested_then_it_answers_ok() {
        let service = setup().await;

        let reply = service.get("/healthz", None).await;

        assert_eq!((reply.status, reply.body.as_str()), (200, "ok"));
    }
}

mod given_nothing_listening {
    use super::*;

    #[test]
    fn when_healthcheck_runs_then_it_exits_1() {
        let free = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = free.local_addr().expect("its address").port();
        drop(free);

        let status = Command::new(env!("CARGO_BIN_EXE_orcnotes-sync"))
            .arg("healthcheck")
            .env_clear()
            // Windows opens no socket for a program without it.
            .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
            .env("ORCNOTES_SYNC_PORT", port.to_string())
            .status()
            .expect("the binary runs");

        assert_eq!(status.code(), Some(1));
    }
}

fn valid() -> HashMap<&'static str, String> {
    HashMap::from([
        ("ORCNOTES_SYNC_ADMIN_SECRET", secrets::random_hex()),
        (
            "ORCNOTES_SYNC_PUBLIC_URL",
            "https://sync.example.test".to_string(),
        ),
        (
            "ORCNOTES_SYNC_DATA_DIR",
            "/nonexistent/orcnotes-sync-test".to_string(),
        ),
    ])
}

fn config_from(env: &HashMap<&'static str, String>) -> Result<Config, ConfigError> {
    Config::from_env(|name| env.get(name).cloned())
}
