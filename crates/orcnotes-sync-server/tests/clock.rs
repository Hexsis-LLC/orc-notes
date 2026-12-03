//! Clock skew (sync-service FR-018): every machine request carries the
//! machine's clock, and the web UI warns when one is more than 60 seconds
//! off the service's. The service keeps it in memory only.

mod support;

use orcnotes_sync_server::clock::Clock;
use support::TestService;

/// A service with one connected machine that sent `hello` with its clock
/// `offset` seconds off the service's: the overview's page.
async fn overview_after_hello(offset: i64) -> String {
    let service = TestService::start().await;
    let session = service.sign_in().await;
    let (_, token) = service.connected_machine(&session, "mac").await;
    let now = service.clock.now() + time::Duration::seconds(offset);
    let time = orcnotes_sync_server::clock::format(now);
    service
        .client
        .get(service.url("/v1/hello"))
        .header("authorization", format!("Bearer {token}"))
        .header("orcnotes-time", time)
        .send()
        .await
        .expect("the service answers");
    service.get("/", Some(&session.cookie)).await.body
}

#[tokio::test]
async fn given_a_machine_whose_clock_is_2_minutes_ahead_when_the_overview_is_read_then_it_warns() {
    let page = overview_after_hello(120).await;

    assert!(page.contains(" s ahead</span>"), "{page}");
}

#[tokio::test]
async fn given_a_machine_whose_clock_is_10_seconds_off_when_the_overview_is_read_then_it_doesnt_warn()
 {
    let page = overview_after_hello(10).await;

    assert!(!page.contains("Clock "), "{page}");
}
