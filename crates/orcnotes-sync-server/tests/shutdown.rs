//! Stopping the service while a connection won't finish (review #68 round 1,
//! L5): a client that stops reading its stream must not hold `SIGTERM` up.

use orcnotes_sync_server::serve_with_grace;
use std::time::Duration;
use tokio::sync::watch;

const GRACE: Duration = Duration::from_millis(50);
const WAIT: Duration = Duration::from_secs(5);

mod given_a_server_that_never_finishes {
    use super::*;

    #[tokio::test]
    async fn when_stop_fires_then_it_returns_after_the_grace() {
        let (stop, stopped) = watch::channel(false);
        let running = tokio::spawn(serve_with_grace(
            std::future::pending::<std::io::Result<()>>(),
            stopped,
            GRACE,
        ));

        stop.send(true).expect("the server listens");
        let returned = tokio::time::timeout(WAIT, running).await;

        assert!(matches!(returned, Ok(Ok(Ok(())))));
    }

    #[tokio::test]
    async fn when_stop_doesnt_fire_then_it_keeps_running() {
        let (_stop, stopped) = watch::channel(false);
        let running = tokio::spawn(serve_with_grace(
            std::future::pending::<std::io::Result<()>>(),
            stopped,
            GRACE,
        ));

        let returned = tokio::time::timeout(GRACE * 4, running).await;

        assert!(returned.is_err());
    }
}

mod given_a_server_that_finishes_with_an_error {
    use super::*;

    #[tokio::test]
    async fn when_it_finishes_then_its_error_is_returned() {
        let (_stop, stopped) = watch::channel(false);

        let returned = serve_with_grace(
            async { Err(std::io::Error::other("listener closed")) },
            stopped,
            GRACE,
        )
        .await;

        assert_eq!(
            returned.expect_err("the error").to_string(),
            "listener closed"
        );
    }
}
