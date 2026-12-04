//! The workspace names the service shows: taken only from the machine that
//! first sent a workspace's operations, from every source, a rename
//! included, and a rename from any other machine refused
//! (workspace-rename FR-013, AC-008; ADR 0017).

mod support;

use support::{TestService, machine_add, workspace_create, workspace_rename};

const GID: &str = "0193a1b2-0000-7000-8000-0000000000aa";

/// A service with the machines mac and omarchy, and mac's workspace
/// `orc-notes`, which mac sent first: the service, its admin session's
/// cookie, and each machine's ID and token.
async fn setup() -> (TestService, String, (String, String), (String, String)) {
    let service = TestService::start().await;
    let session = service.sign_in().await;
    let mac = service.connected_machine(&session, "mac").await;
    let omarchy = service.connected_machine(&session, "omarchy").await;
    service
        .send_ops(&mac.1, &[workspace_create(&mac.0, 1, GID, "orc-notes")])
        .await;
    (service, session.cookie, mac, omarchy)
}

async fn overview(service: &TestService, cookie: &str) -> String {
    service.get("/", Some(cookie)).await.body
}

#[tokio::test]
async fn given_its_first_sender_renames_it_when_the_overview_is_read_then_it_shows_the_new_name() {
    let (service, cookie, mac, _) = setup().await;
    service
        .send_ops(
            &mac.1,
            &[workspace_rename(&mac.0, 2, GID, "orc-notes", "renamed")],
        )
        .await;

    let page = overview(&service, &cookie).await;

    assert!(
        page.contains("renamed") && !page.contains("orc-notes"),
        "{page}"
    );
}

mod given_another_machine_sends_a_rename_of_it {
    use super::*;

    async fn act() -> (TestService, String, (String, String), support::Reply) {
        let (service, cookie, _, omarchy) = setup().await;
        let reply = service
            .send_ops(
                &omarchy.1,
                &[workspace_rename(&omarchy.0, 1, GID, "orc-notes", "taken")],
            )
            .await;
        (service, cookie, omarchy, reply)
    }

    #[tokio::test]
    async fn then_it_is_refused_with_workspace_on_other_machine() {
        let (_, _, _, reply) = act().await;
        assert_eq!(
            (reply.status, reply.code()),
            (403, "WORKSPACE_ON_OTHER_MACHINE".to_string()),
            "{}",
            reply.body
        );
    }

    // A stored rename would hold omarchy's machine_seq 1, so another
    // operation at 1 would be refused with SEQ_CONFLICT.
    #[tokio::test]
    async fn then_it_stores_nothing() {
        let (service, _, omarchy, _) = act().await;
        let mut other = machine_add(&omarchy.0, 1, "box");
        other["op"] = serde_json::json!("op-omarchy-other");
        let reply = service.send_ops(&omarchy.1, &[other]).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn then_the_overview_keeps_the_name() {
        let (service, cookie, _, _) = act().await;
        let page = overview(&service, &cookie).await;
        assert!(
            page.contains("orc-notes") && !page.contains("taken"),
            "{page}"
        );
    }
}

#[tokio::test]
async fn given_another_machine_sends_a_creation_of_it_when_the_overview_is_read_then_the_name_is_kept()
 {
    let (service, cookie, _, omarchy) = setup().await;
    let reply = service
        .send_ops(&omarchy.1, &[workspace_create(&omarchy.0, 1, GID, "stray")])
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);

    let page = overview(&service, &cookie).await;

    assert!(
        page.contains("orc-notes") && !page.contains("stray"),
        "{page}"
    );
}
