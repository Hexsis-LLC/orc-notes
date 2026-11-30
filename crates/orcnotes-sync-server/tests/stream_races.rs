//! A stream that registers just as its token stops working, as when a removal
//! or a new connect commits between the stream's sign-in and its registration
//! (review #68 round 1, M1). A hook places the change there, so the tests
//! don't depend on timing.

mod support;

use orcnotes_sync_server::StreamHook;
use std::sync::Arc;
use support::{Reply, Setup, TestService};

mod given_a_machine_removed_as_its_stream_registers {
    use super::*;

    async fn setup() -> (TestService, String) {
        let removal: StreamHook = Arc::new(|state, machine| {
            state
                .store
                .remove_machine(&machine.uid, state.clock.now())
                .expect("the removal commits");
            state.live.close_machine(machine.id);
        });
        connected(removal).await
    }

    mod when_the_stream_opens {
        use super::*;

        async fn act() -> (TestService, String, Reply) {
            let (service, token) = setup().await;
            let reply = service.machine_get("/v1/stream", &token, None).await;
            (service, token, reply)
        }

        #[tokio::test]
        async fn then_it_is_refused_as_removed() {
            let (_service, _token, reply) = act().await;

            assert_eq!(
                (reply.status, reply.code()),
                (403, "MACHINE_REMOVED".into())
            );
        }

        #[tokio::test]
        async fn then_no_stream_stays_registered() {
            let (service, token, _reply) = act().await;
            let state = &service.running().state;
            let machine = state
                .store
                .machine_by_token(&orcnotes_sync_server::secrets::hash(&token))
                .expect("reads")
                .expect("the removed machine");

            assert!(!state.live.is_live(machine.id));
        }
    }
}

mod given_a_machine_reconnected_as_its_stream_registers {
    use super::*;

    async fn setup() -> (TestService, String) {
        let reconnect: StreamHook = Arc::new(|state, machine| {
            let now = state.clock.now();
            let (_, connect) = state
                .store
                .issue_connect_token(&machine.uid, now)
                .expect("issues")
                .expect("a live machine");
            state
                .store
                .connect(
                    &orcnotes_sync_server::secrets::hash(&connect),
                    None,
                    "127.0.0.1",
                    now,
                )
                .expect("connects")
                .expect("the token works");
            state.live.close_machine(machine.id);
        });
        connected(reconnect).await
    }

    #[tokio::test]
    async fn when_the_old_tokens_stream_opens_then_it_is_refused_as_unknown() {
        let (service, token) = setup().await;

        let reply = service.machine_get("/v1/stream", &token, None).await;

        assert_eq!((reply.status, reply.code()), (401, "TOKEN_INVALID".into()));
    }
}

/// A service whose streams run `hook` before they register, with one
/// connected machine, returning its machine token.
async fn connected(hook: StreamHook) -> (TestService, String) {
    let service = TestService::start_with(Setup {
        before_stream_registers: Some(hook),
        ..Setup::default()
    })
    .await;
    let session = service.sign_in().await;
    let (_id, token) = service.connected_machine(&session, "MacBook").await;
    (service, token)
}
