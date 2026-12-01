//! The updater's HTTP client (ADR 0011): a connect timeout short enough that
//! an address that never answers is left for the next one in seconds, not
//! macOS's 75, and a read timeout that fails a download that stops sending
//! but never one that arrives slowly. Every server here listens on loopback;
//! nothing leaves the machine. Only the macOS app updates itself, so these
//! tests run only on macOS; Linux, and CI, never run them.

#![cfg(target_os = "macos")]

use orcnotes_desktop::updater::{self, TIMEOUTS, Timeouts};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

mod given_a_host_whose_first_address_never_answers {
    use super::*;

    fn setup() -> Host {
        let live = serve(|mut stream| {
            let _ = stream.write_all(&response(b"ok"));
        });
        Host::new(&[never_answers(live.port()), live])
    }

    mod when_the_updater_fetches_from_it {
        use super::*;

        fn act() -> (Result<Vec<u8>, reqwest::Error>, Duration) {
            let host = setup();
            let started = Instant::now();
            let fetched = fetch(&host, TIMEOUTS);
            (fetched, started.elapsed())
        }

        #[test]
        fn then_the_next_address_answers() {
            assert_eq!(act().0.unwrap(), b"ok");
        }

        #[test]
        fn then_it_moves_on_within_the_connect_timeout() {
            assert!(act().1 < TIMEOUTS.connect);
        }
    }
}

// Through the plugin's own updater, as the app checks and installs.
mod given_an_update_endpoint_whose_first_address_never_answers {
    use super::*;

    fn setup() -> (tauri::App<MockRuntime>, Host) {
        let live = serve(|mut stream| {
            let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        });
        let host = Host::new(&[never_answers(live.port()), live]);
        let mut context = mock_context(noop_assets());
        // The plugin reads its settings from the app's config; the endpoint
        // comes from the builder below.
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".to_owned(), serde_json::json!({ "pubkey": "" }));
        let app = mock_builder()
            .plugin(updater::plugin())
            .build(context)
            .unwrap();
        (app, host)
    }

    mod when_the_apps_updater_checks_it {
        use super::*;
        use tauri_plugin_updater::UpdaterExt;

        fn act() -> (tauri_plugin_updater::Result<bool>, Duration) {
            let (app, host) = setup();
            let addresses = host.addresses.clone();
            let checker = updater::configured(app.updater_builder(), move |client| {
                client.no_proxy().resolve_to_addrs(Host::NAME, &addresses)
            })
            .endpoints(vec![host.url.parse().unwrap()])
            .unwrap()
            .build()
            .unwrap();
            let started = Instant::now();
            let checked =
                tauri::async_runtime::block_on(checker.check()).map(|found| found.is_some());
            (checked, started.elapsed())
        }

        // The live address answers 204 No Content: nothing newer.
        #[test]
        fn then_the_next_address_answers() {
            assert!(matches!(act().0, Ok(false)));
        }

        #[test]
        fn then_it_moves_on_within_the_connect_timeout() {
            assert!(act().1 < TIMEOUTS.connect);
        }
    }
}

mod given_a_host_that_never_answers {
    use super::*;

    fn setup() -> Host {
        Host::new(&[never_answers(free_port())])
    }

    mod when_the_updater_fetches_from_it {
        use super::*;

        fn act() -> reqwest::Error {
            let timeouts = Timeouts {
                connect: Duration::from_millis(500),
                read: Duration::from_secs(60),
            };
            fetch(&setup(), timeouts).unwrap_err()
        }

        #[test]
        fn then_it_fails_as_a_timeout() {
            assert!(act().is_timeout());
        }

        #[test]
        fn then_the_person_is_told_to_check_their_connection_and_try_again() {
            let explained = updater::explain(&act().into(), "press Update app");

            assert!(
                explained.contains("Check your internet connection")
                    && explained.contains("press Update app to try again"),
                "{explained}"
            );
        }

        #[test]
        fn then_the_log_says_the_connect_timed_out() {
            let diagnosed = updater::diagnose(&act().into());

            assert!(diagnosed.starts_with("connect, timeout"), "{diagnosed}");
        }

        #[test]
        fn then_the_log_names_the_host_without_the_signed_url() {
            let diagnosed = updater::diagnose(&act().into());

            assert!(
                diagnosed.contains(Host::NAME) && !diagnosed.contains("Signature"),
                "{diagnosed}"
            );
        }
    }
}

mod given_a_download_that_stops_partway {
    use super::*;

    fn setup() -> Host {
        Host::new(&[serve(|mut stream| {
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nten bytes!");
            // Holds the connection open and sends nothing more.
            std::thread::sleep(Duration::from_secs(10));
        })])
    }

    #[test]
    fn when_the_updater_reads_it_then_it_fails_as_a_timeout() {
        let timeouts = Timeouts {
            connect: Duration::from_secs(5),
            read: Duration::from_millis(300),
        };

        assert!(fetch(&setup(), timeouts).unwrap_err().is_timeout());
    }
}

mod given_a_download_that_arrives_slowly_but_steadily {
    use super::*;

    const BODY: &[u8] = b"twelve bytes";

    fn setup() -> Host {
        Host::new(&[serve(|mut stream| {
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", BODY.len());
            let _ = stream.write_all(head.as_bytes());
            for byte in BODY {
                std::thread::sleep(Duration::from_millis(100));
                let _ = stream.write_all(&[*byte]);
            }
        })])
    }

    // The whole download takes three times the read timeout.
    #[test]
    fn when_the_updater_reads_it_then_every_byte_arrives() {
        let timeouts = Timeouts {
            connect: Duration::from_secs(5),
            read: Duration::from_millis(400),
        };

        assert_eq!(fetch(&setup(), timeouts).unwrap(), BODY);
    }
}

mod given_an_update_response_that_isnt_json {
    use super::*;

    fn setup() -> Host {
        Host::new(&[serve(|mut stream| {
            let _ = stream.write_all(&response(b"<html>Sign in to the Wi-Fi</html>"));
        })])
    }

    mod when_the_updater_reads_it_as_the_release {
        use super::*;

        fn act() -> String {
            let error = fetch_json(&setup(), TIMEOUTS).unwrap_err();
            updater::explain(&error.into(), "press Check now")
        }

        #[test]
        fn then_the_person_is_told_the_update_couldnt_be_read_and_to_try_again() {
            let explained = act();

            assert!(
                explained.contains("couldn't read")
                    && explained.ends_with("; press Check now to try again"),
                "{explained}"
            );
        }

        // The connection worked; only what came back was wrong.
        #[test]
        fn then_the_person_isnt_told_to_check_their_connection() {
            let explained = act();

            assert!(!explained.contains("internet connection"), "{explained}");
        }
    }
}

/// A host name the client resolves to the given addresses, in order, as
/// GitHub's release download host resolves to four.
struct Host {
    url: String,
    addresses: Vec<SocketAddr>,
}

impl Host {
    const NAME: &str = "release-assets.test";

    fn new(addresses: &[SocketAddr]) -> Host {
        Host {
            url: format!(
                // A query like the signed one GitHub redirects a download to.
                "http://{}:{}/update.tar.gz?X-Amz-Signature=secret",
                Host::NAME,
                addresses[0].port()
            ),
            addresses: addresses.to_vec(),
        }
    }
}

/// Fetches `host`'s URL with the updater's client and `timeouts`.
fn fetch(host: &Host, timeouts: Timeouts) -> Result<Vec<u8>, reqwest::Error> {
    // The provider the plugin installs before its first request.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let builder = reqwest::ClientBuilder::new()
        .no_proxy()
        .resolve_to_addrs(Host::NAME, &host.addresses);
    let client = updater::client(builder, timeouts).build()?;
    tauri::async_runtime::block_on(async {
        let response = client.get(&host.url).send().await?;
        Ok(response.bytes().await?.to_vec())
    })
}

/// Reads `host`'s URL as JSON with the updater's client and `timeouts`, as
/// the plugin reads `latest.json`.
fn fetch_json(host: &Host, timeouts: Timeouts) -> Result<serde_json::Value, reqwest::Error> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let builder = reqwest::ClientBuilder::new()
        .no_proxy()
        .resolve_to_addrs(Host::NAME, &host.addresses);
    let client = updater::client(builder, timeouts).build()?;
    tauri::async_runtime::block_on(async { client.get(&host.url).send().await?.json().await })
}

/// An address on loopback that never answers. macOS routes all of 127/8 to
/// `lo0` but gives it only 127.0.0.1, so a connection to 127.0.0.2 sits in
/// SYN_SENT, as the one to GitHub's dead address did, without leaving the
/// machine. It checks that first, since a Mac with 127.0.0.2 aliased on
/// `lo0` refuses the connection at once, and the tests would then test no
/// timeout.
fn never_answers(port: u16) -> SocketAddr {
    let address = SocketAddr::from(([127, 0, 0, 2], port));
    match TcpStream::connect_timeout(&address, Duration::from_millis(200)) {
        Err(error) if error.kind() == std::io::ErrorKind::TimedOut => address,
        answered => panic!(
            "{address} answered ({answered:?}), but these tests need a loopback address that \
             never answers. Is 127.0.0.2 aliased on lo0? `ifconfig lo0` shows it, and \
             `sudo ifconfig lo0 -alias 127.0.0.2` removes it."
        ),
    }
}

/// Serves every connection on a new loopback port with `respond`, after
/// reading the request's head.
fn serve(respond: fn(TcpStream)) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                read_head(&mut stream);
                respond(stream);
            });
        }
    });
    address
}

fn read_head(stream: &mut TcpStream) {
    let mut head = Vec::new();
    let mut byte = [0; 1];
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|read| read == 1) {
        head.push(byte[0]);
    }
}

fn response(body: &[u8]) -> Vec<u8> {
    let mut response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    response.extend_from_slice(body);
    response
}

/// A loopback port nothing listens on.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
