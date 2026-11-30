//! Slow and idle connections (review #68 extra round, L1): a client that
//! never finishes its headers is cut off, and the service serves a bounded
//! number of connections at once.

mod support;

use std::time::Duration;
use support::{Setup, TestService};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const WAIT: Duration = Duration::from_secs(5);
const PARTIAL: &[u8] = b"GET /healthz HTTP/1.1\r\nHost: sync.example.test\r\n";

mod given_a_service_with_a_short_header_timeout {
    use super::*;

    async fn setup() -> TestService {
        TestService::start_with(Setup {
            header_read_timeout: Some(Duration::from_millis(200)),
            ..Setup::default()
        })
        .await
    }

    #[tokio::test]
    async fn when_a_client_never_finishes_its_headers_then_the_service_closes_the_connection() {
        let service = setup().await;
        let mut client = TcpStream::connect(service.running().addr)
            .await
            .expect("connects");
        client.write_all(PARTIAL).await.expect("sends");

        let closed = read_until_closed(&mut client, WAIT).await;

        assert!(closed);
    }
}

mod given_a_service_with_a_50_ms_header_timeout {
    use super::*;

    async fn setup() -> TestService {
        let mut service = TestService::start_with(Setup {
            header_read_timeout: Some(Duration::from_millis(50)),
            ..Setup::default()
        })
        .await;
        // A pooled connection idle past 50 ms is closed under the client, so
        // these tests open a fresh connection for every request.
        service.client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(0)
            .build()
            .expect("an HTTP client");
        service
    }

    #[tokio::test]
    async fn when_a_stream_stays_open_past_the_timeout_then_keep_alives_keep_arriving() {
        let service = setup().await;
        let session = service.sign_in().await;
        let (_id, token) = service.connected_machine(&session, "MacBook").await;
        let mut stream = service.open_stream(&token).await;
        stream.next_event("hello", WAIT).await;

        // Three keep-alives at 200 ms apart span far more than 50 ms.
        let arrived = stream.keep_alives(3, WAIT).await;

        assert!(arrived >= 3);
    }

    #[tokio::test]
    async fn when_a_keep_alive_connection_goes_idle_after_a_request_then_it_is_closed() {
        let service = setup().await;
        let mut client = TcpStream::connect(service.running().addr)
            .await
            .expect("connects");
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .expect("sends");

        let closed = read_until_closed(&mut client, WAIT).await;

        assert!(closed);
    }
}

mod given_a_service_serving_one_connection_at_a_time {
    use super::*;

    async fn setup() -> TestService {
        TestService::start_with(Setup {
            max_connections: Some(1),
            ..Setup::default()
        })
        .await
    }

    mod when_one_client_holds_its_connection_open {
        use super::*;

        async fn act() -> (TestService, TcpStream, tokio::task::JoinHandle<String>) {
            let service = setup().await;
            let mut holder = TcpStream::connect(service.running().addr)
                .await
                .expect("connects");
            holder.write_all(PARTIAL).await.expect("sends");
            let addr = service.running().addr;
            let second = tokio::spawn(async move {
                let mut client = TcpStream::connect(addr).await.expect("connects");
                client
                    .write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
                    .await
                    .expect("sends");
                let mut answer = String::new();
                let _ = client.read_to_string(&mut answer).await;
                answer
            });
            (service, holder, second)
        }

        #[tokio::test]
        async fn then_a_second_client_waits() {
            let (_service, _holder, second) = act().await;

            tokio::time::sleep(Duration::from_millis(300)).await;

            assert!(!second.is_finished());
        }

        #[tokio::test]
        async fn then_the_second_client_is_answered_once_the_first_closes() {
            let (_service, holder, second) = act().await;
            drop(holder);

            let answer = tokio::time::timeout(WAIT, second)
                .await
                .expect("answered in time")
                .expect("the client task finishes");

            assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        }
    }
}

/// Reads until the service closes the connection, or `within` passes.
/// True when it closed.
async fn read_until_closed(client: &mut TcpStream, within: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + within;
    let mut buffer = [0u8; 1024];
    loop {
        match tokio::time::timeout_at(deadline, client.read(&mut buffer)).await {
            Ok(Ok(0)) | Ok(Err(_)) => return true,
            Ok(Ok(_)) => {}
            Err(_) => return false,
        }
    }
}
