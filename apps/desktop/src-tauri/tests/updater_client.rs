//! The updater's HTTP client (ADR 0011): a connect timeout short enough that
//! an address that never answers is left for the next one in seconds, not
//! macOS's 75, and a read timeout that fails a download that stops sending
//! but never one that arrives slowly. Every server here listens on loopback;
//! nothing leaves the machine. Only the macOS and Windows apps update
//! themselves, so these tests run only there; Linux, and CI, never run them.

#![cfg(any(target_os = "macos", windows))]

mod support;

use orcnotes_desktop::updater::{self, TIMEOUTS, Timeouts};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;
#[cfg(target_os = "macos")]
use std::time::Instant;
use tauri::Manager;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri_plugin_updater::{Update, UpdaterBuilder, UpdaterExt};

#[cfg(target_os = "macos")]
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
#[cfg(target_os = "macos")]
mod given_an_update_endpoint_whose_first_address_never_answers {
    use super::*;

    fn setup() -> (tauri::App<MockRuntime>, Host) {
        let live = serve(|mut stream| {
            let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        });
        let host = Host::new(&[never_answers(live.port()), live]);
        (app(), host)
    }

    mod when_the_apps_updater_checks_it {
        use super::*;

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

#[cfg(target_os = "macos")]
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

// One latest.json serves every platform, so each installed app must find its
// own entry in it. release-tools' tests pin the same file to what the release
// writes (windows-updater AC-003).
mod given_a_latest_json_with_macos_and_windows {
    use super::*;

    const LATEST: &str =
        include_str!("../../../../crates/release-tools/tests/fixtures/latest-with-windows.json");

    /// The file name of the update the plugin finds for `target`.
    fn act(target: &str) -> String {
        let address = serve(|mut stream| {
            let _ = stream.write_all(&response(LATEST.as_bytes()));
        });
        let app = app();
        let update = check(&app, address, |builder| builder.target(target)).unwrap();
        update
            .download_url
            .path()
            .rsplit('/')
            .next()
            .unwrap()
            .to_owned()
    }

    // The names a Mac looks up, first with its bundle's kind, then without.
    #[test]
    fn when_a_mac_checks_it_then_it_finds_the_universal_archive() {
        for target in [
            "darwin-aarch64-app",
            "darwin-aarch64",
            "darwin-x86_64-app",
            "darwin-x86_64",
        ] {
            assert_eq!(
                act(target),
                "Orc.Notes_0.8.0_universal.app.tar.gz",
                "{target}"
            );
        }
    }

    #[test]
    fn when_windows_checks_it_then_it_finds_the_installer() {
        assert_eq!(act("windows-x86_64"), "orc-notes_x64-setup.exe");
    }
}

// The fixtures are release-tools' own, signed with a key made for them.
mod given_an_update_on_a_server {
    use super::*;

    const FILE: &[u8] =
        include_bytes!("../../../../crates/release-tools/tests/fixtures/archive.app.tar.gz");
    const SIGNATURE: &str =
        include_str!("../../../../crates/release-tools/tests/fixtures/archive.app.tar.gz.sig");
    const KEY: &str =
        include_str!("../../../../crates/release-tools/tests/fixtures/update-key.pub");
    const OTHER_KEY: &str =
        include_str!("../../../../crates/release-tools/tests/fixtures/other-key.pub");

    /// Downloads the update as an app that embeds `key` does.
    fn act(key: &str) -> tauri_plugin_updater::Result<Vec<u8>> {
        let file = serve(|mut stream| {
            let _ = stream.write_all(&response(FILE));
        });
        let latest = serde_json::json!({
            "version": "9.9.9",
            "platforms": {
                "test": { "url": format!("http://{file}/update"), "signature": SIGNATURE.trim() },
            },
        })
        .to_string();
        let address = serve(move |mut stream| {
            let _ = stream.write_all(&response(latest.as_bytes()));
        });
        let app = app();
        let update = check(&app, address, |builder| builder.target("test").pubkey(key)).unwrap();
        tauri::async_runtime::block_on(update.download(|_, _| {}, || {}))
    }

    #[test]
    fn when_it_is_signed_with_the_apps_key_then_it_is_downloaded() {
        assert_eq!(act(KEY.trim()).unwrap(), FILE);
    }

    #[test]
    fn when_it_is_signed_with_another_key_then_it_is_refused() {
        let refused = act(OTHER_KEY.trim()).unwrap_err();
        assert!(
            matches!(refused, tauri_plugin_updater::Error::Minisign(_)),
            "{refused:?}"
        );
    }
}

// `orcnotes update` has the app look for the newest release, and the CLI's next
// run reads what it found (issue #370).
mod given_an_app_whose_release_server_has_nothing_newer {
    use super::*;
    use orcnotes_core::updates::{self, Settings};

    mod when_it_is_asked_to_install_the_update {
        use super::*;

        fn act() -> (updater::Install, Settings) {
            let server = serve(|mut stream| {
                let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
            });
            let seeded = support::seeded();
            let settings = updates::settings_path(seeded.state.dir());
            let app = app_checking(&format!("http://{server}/latest.json"));
            app.manage(seeded.state);
            app.manage(updater::Loaded::default());
            let installed = tauri::async_runtime::block_on(updater::install(app.handle())).unwrap();
            (installed, updates::read(&settings).unwrap())
        }

        #[test]
        fn then_it_installs_nothing() {
            assert_eq!(act().0, updater::Install::Idle);
        }

        #[test]
        fn then_it_records_this_version_as_the_newest_release() {
            assert_eq!(
                act().1.latest_release.as_deref(),
                Some(orcnotes_core::VERSION)
            );
        }

        #[test]
        fn then_it_records_that_it_checked_just_now() {
            let checked = act().1.last_checked_at.unwrap();
            assert!(
                checked >= orcnotes_core::clock::seconds_ago(60),
                "{checked}"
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

/// A mock app with the updater plugin. The plugin reads its settings from the
/// app's config; a test gives the endpoint to the builder.
fn app() -> tauri::App<MockRuntime> {
    app_with(serde_json::json!({ "pubkey": "" }))
}

/// [`app`], whose own checks and installs ask `endpoint`.
fn app_checking(endpoint: &str) -> tauri::App<MockRuntime> {
    app_with(serde_json::json!({ "pubkey": "", "endpoints": [endpoint] }))
}

fn app_with(updater: serde_json::Value) -> tauri::App<MockRuntime> {
    let mut context = mock_context(noop_assets());
    context
        .config_mut()
        .plugins
        .0
        .insert("updater".to_owned(), updater);
    mock_builder()
        .plugin(updater::plugin())
        .build(context)
        .unwrap()
}

/// The update the plugin finds in the latest.json at `address`, with
/// `configure` applied to its builder.
fn check(
    app: &tauri::App<MockRuntime>,
    address: SocketAddr,
    configure: impl FnOnce(UpdaterBuilder) -> UpdaterBuilder,
) -> Option<Update> {
    let builder = updater::configured(app.updater_builder(), |client| client.no_proxy())
        .endpoints(vec![
            format!("http://{address}/latest.json").parse().unwrap(),
        ])
        .unwrap();
    let checker = configure(builder).build().unwrap();
    tauri::async_runtime::block_on(checker.check()).unwrap()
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

/// An address on loopback that never answers. Only macOS has one: Windows
/// refuses a connection to any address in 127/8 that nothing listens on, so
/// the tests that need it don't run there. The client they test is the same
/// code on both. macOS routes all of 127/8 to
/// `lo0` but gives it only 127.0.0.1, so a connection to 127.0.0.2 sits in
/// SYN_SENT, as the one to GitHub's dead address did, without leaving the
/// machine. It checks that first, since a Mac with 127.0.0.2 aliased on
/// `lo0` refuses the connection at once, and the tests would then test no
/// timeout.
#[cfg(target_os = "macos")]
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
fn serve(respond: impl Fn(TcpStream) + Clone + Send + 'static) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let respond = respond.clone();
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
#[cfg(target_os = "macos")]
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
