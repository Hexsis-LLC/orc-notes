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
