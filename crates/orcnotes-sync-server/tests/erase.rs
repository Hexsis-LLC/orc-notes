//! Erasing a deleted workspace (workspace-delete FR-012, T2.2): when the
//! service stores a `workspace.delete` from the machine that first sent the
//! workspace's operations, it erases every operation it stores of the
//! workspace in the same transaction, keeping erased operations and the
//! delete as its tombstone; it replaces the scrubbed operations by op ID,
//! reading envelope fields only; and it refuses a delete from any other
//! machine.

mod support;

use orcnotes_core::sync::operation::{Operation, OperationPart, WorkspaceDelete};
use serde_json::{Value, json};
use support::{TestService, body, envelope, machine_add};

const GID: &str = "gid-ws-doomed";

/// An operation of the doomed workspace holding its work.
fn in_workspace(machine: &str, machine_seq: i64, text: &str) -> Value {
    let mut op = machine_add(machine, machine_seq, text);
    op["workspace"] = json!(GID);
    op
}

/// A part of a machine-level operation sent in parts, naming no workspace.
fn part(machine: &str, machine_seq: i64, of: &str, text: &str) -> Value {
    envelope(
        machine,
        machine_seq,
        None,
        Operation::OperationPart(body(OperationPart {
            of: of.to_owned(),
            part: 1,
            parts: 2,
            workspace_name: None,
            text: text.to_owned(),
        })),
    )
}

/// The scrubbed form of a machine-level operation: another body, at the
/// scrubbed body version, marked with the workspace.
fn scrubbed(op: &Value) -> Value {
    let mut scrubbed = op.clone();
    scrubbed["body"]["v"] = json!(2);
    scrubbed["body"]["reason"] = json!("Kept.");
    scrubbed["body"]["scrubbed"] = json!({"workspace": GID});
    scrubbed
}

/// A `workspace.delete` of the doomed workspace, part `part` of `parts`.
fn delete(
    machine: &str,
    machine_seq: i64,
    (part, parts): (u32, u32),
    scrubbed: Vec<Value>,
    erased: Vec<String>,
) -> Value {
    envelope(
        machine,
        machine_seq,
        Some(GID.to_owned()),
        Operation::WorkspaceDelete(body(WorkspaceDelete {
            part,
            parts,
            scrubbed,
            erased,
            parted: vec!["whole-1".to_owned()],
        })),
    )
}

/// Every operation the service relays, as a machine catches up.
async fn relayed(service: &TestService, token: &str) -> Vec<Value> {
    let reply = service.machine_get("/v1/ops?after=0", token, None).await;
    reply.json()["ops"].as_array().expect("ops").clone()
}

fn by_op<'a>(ops: &'a [Value], op: &str) -> &'a Value {
    ops.iter()
        .find(|relayed| relayed["envelope"]["op"] == op)
        .unwrap_or_else(|| panic!("{op} isn't relayed"))
}

/// A service with machines A and B. A sent the doomed workspace's create
/// (named, so the service lists it), an operation of it holding its work, a
/// machine-level operation, a part of a machine-level operation, and an
/// operation of another workspace. B sent one of its own.
struct Seeded {
    service: TestService,
    a: (String, String),
    b: (String, String),
}

async fn seeded() -> Seeded {
    let service = TestService::start().await;
    let session = service.sign_in().await;
    let a = service.connected_machine(&session, "mac").await;
    let b = service.connected_machine(&session, "box").await;
    let mut create = support::workspace_create(&a.0, 1, GID, "doomed");
    create["body"]["name"] = json!("doomed");
    let mut other = machine_add(&a.0, 5, "Other work");
    other["workspace"] = json!("gid-ws-kept");
    let ops = vec![
        create,
        in_workspace(&a.0, 2, "Secret plan"),
        machine_add(&a.0, 3, "Global work"),
        part(&a.0, 4, "whole-1", "Secret slice"),
        other,
    ];
    let reply = service.send_ops(&a.1, &ops).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let reply = service
        .send_ops(&b.1, &[machine_add(&b.0, 1, "B's own")])
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    Seeded { service, a, b }
}

/// A's delete: it scrubs its machine-level operation and erases its part.
fn a_delete(seeded: &Seeded, machine_seq: i64) -> Value {
    let a = &seeded.a.0;
    delete(
        a,
        machine_seq,
        (1, 1),
        vec![scrubbed(&machine_add(a, 3, "Global work"))],
        vec![format!("op-{a}-4")],
    )
}

mod given_a_workspace_its_first_sender_deletes {
    use super::*;

    async fn act() -> (Seeded, support::Reply) {
        let seeded = seeded().await;
        let reply = seeded
            .service
            .send_ops(&seeded.a.1, &[a_delete(&seeded, 6)])
            .await;
        (seeded, reply)
    }

    #[tokio::test]
    async fn then_the_delete_is_stored() {
        let (_, reply) = act().await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn then_each_operation_of_the_workspace_is_erased_in_place() {
        let (seeded, _) = act().await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        let a = &seeded.a.0;
        for (machine_seq, seq) in [(1, 1), (2, 2)] {
            let op = by_op(&ops, &format!("op-{a}-{machine_seq}"));
            assert_eq!(
                (
                    op["seq"].as_i64(),
                    op["envelope"]["kind"].as_str(),
                    op["envelope"]["machine_seq"].as_i64(),
                    op["envelope"]["workspace"].as_str()
                ),
                (
                    Some(seq),
                    Some("operation.erased"),
                    Some(machine_seq),
                    Some(GID)
                )
            );
        }
    }

    #[tokio::test]
    async fn then_the_listed_part_is_erased() {
        let (seeded, _) = act().await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        let part = by_op(&ops, &format!("op-{}-4", seeded.a.0));
        assert_eq!(part["envelope"]["kind"], "operation.erased");
    }

    #[tokio::test]
    async fn then_the_scrubbed_operation_replaces_its_stored_copy_in_place() {
        let (seeded, _) = act().await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        let kept = by_op(&ops, &format!("op-{}-3", seeded.a.0));
        assert_eq!(
            (kept["seq"].as_i64(), &kept["envelope"]),
            (
                Some(3),
                &scrubbed(&machine_add(&seeded.a.0, 3, "Global work"))
            )
        );
    }

    #[tokio::test]
    async fn then_another_workspaces_operation_is_left_as_it_was() {
        let (seeded, _) = act().await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        let other = by_op(&ops, &format!("op-{}-5", seeded.a.0));
        assert_eq!(other["envelope"]["kind"], "machine.add");
    }

    #[tokio::test]
    async fn then_the_delete_is_kept_as_its_tombstone() {
        let (seeded, _) = act().await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        let tombstone = by_op(&ops, &format!("op-{}-6", seeded.a.0));
        assert_eq!(tombstone["envelope"], a_delete(&seeded, 6));
    }

    #[tokio::test]
    async fn then_nothing_the_service_stores_holds_the_workspaces_work_or_name() {
        let (seeded, _) = act().await;
        let text = seeded.service.running().state.store.all_text().unwrap();
        assert_eq!(
            (
                text.contains("Secret"),
                text.contains("\"doomed\""),
                text.contains("|doomed|")
            ),
            (false, false, false)
        );
    }

    #[tokio::test]
    async fn then_the_web_ui_no_longer_lists_it() {
        let (seeded, _) = act().await;
        let listed = seeded
            .service
            .running()
            .state
            .store
            .workspace_counts()
            .unwrap();
        assert!(listed.iter().all(|workspace| workspace.name != "doomed"));
    }

    #[tokio::test]
    async fn then_the_erase_event_holds_only_its_global_id_and_the_count() {
        let (seeded, _) = act().await;
        let store = &seeded.service.running().state.store;
        assert_eq!(
            store.event_detail_for_tests("workspace_erased").unwrap(),
            Some(json!({"workspace": GID, "erased": 3}).to_string())
        );
    }

    #[tokio::test]
    async fn then_no_checkpoint_is_still_owed() {
        let (seeded, _) = act().await;
        let store = &seeded.service.running().state.store;
        assert_eq!(store.count_rows_for_tests("checkpoint_owed").unwrap(), 0);
    }

    #[tokio::test]
    async fn then_the_machine_sends_on_with_no_gap() {
        let (seeded, _) = act().await;
        let reply = seeded
            .service
            .send_ops(&seeded.a.1, &[machine_add(&seeded.a.0, 7, "Later")])
            .await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn then_a_later_operation_of_the_workspace_is_stored_erased() {
        let (seeded, _) = act().await;
        seeded
            .service
            .send_ops(&seeded.a.1, &[in_workspace(&seeded.a.0, 7, "Secret again")])
            .await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        let later = by_op(&ops, &format!("op-{}-7", seeded.a.0));
        assert_eq!(later["envelope"]["kind"], "operation.erased");
    }
}

mod given_a_workspace_another_machine_first_sent {
    use super::*;

    async fn act() -> (Seeded, support::Reply) {
        let seeded = seeded().await;
        let b = &seeded.b.0;
        let reply = seeded
            .service
            .send_ops(&seeded.b.1, &[delete(b, 2, (1, 1), vec![], vec![])])
            .await;
        (seeded, reply)
    }

    #[tokio::test]
    async fn when_it_sends_a_delete_then_it_is_refused_as_on_another_machine() {
        let (_, reply) = act().await;
        assert_eq!(reply.code(), "WORKSPACE_ON_OTHER_MACHINE", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_it_sends_a_delete_then_nothing_is_erased() {
        let (seeded, _) = act().await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        let work = by_op(&ops, &format!("op-{}-2", seeded.a.0));
        assert_eq!(work["envelope"]["kind"], "machine.add");
    }
}

mod given_a_delete_in_two_parts {
    use super::*;

    #[tokio::test]
    async fn when_only_the_first_part_is_stored_then_nothing_is_erased() {
        let seeded = seeded().await;
        let a = &seeded.a.0;
        seeded
            .service
            .send_ops(&seeded.a.1, &[delete(a, 6, (1, 2), vec![], vec![])])
            .await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        assert_eq!(
            by_op(&ops, &format!("op-{a}-2"))["envelope"]["kind"],
            "machine.add"
        );
    }

    #[tokio::test]
    async fn when_the_last_part_is_stored_then_the_lists_of_both_apply() {
        let seeded = seeded().await;
        let a = &seeded.a.0;
        let first = delete(a, 6, (1, 2), vec![], vec![format!("op-{a}-4")]);
        let last = delete(
            a,
            7,
            (2, 2),
            vec![scrubbed(&machine_add(a, 3, "Global work"))],
            vec![],
        );
        seeded.service.send_ops(&seeded.a.1, &[first]).await;
        seeded.service.send_ops(&seeded.a.1, &[last]).await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        assert_eq!(
            (
                by_op(&ops, &format!("op-{a}-2"))["envelope"]["kind"].as_str(),
                by_op(&ops, &format!("op-{a}-4"))["envelope"]["kind"].as_str(),
                by_op(&ops, &format!("op-{a}-3"))["envelope"]["body"]["v"].as_i64(),
            ),
            (Some("operation.erased"), Some("operation.erased"), Some(2))
        );
    }
}

mod given_the_reference_workspaces_operations {
    use super::*;

    /// NFR-005: the reference workspace's writes, about 11,000 operations
    /// (1,000 entries, 10,000 versions, and 20 sessions), erase in one
    /// transaction. A timing, so it runs by hand:
    /// `cargo test --release -p orcnotes-sync-server --test erase -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "timing: run by hand and record the result"]
    async fn when_they_are_erased_then_it_takes_under_two_seconds() {
        let service = TestService::start().await;
        let session = service.sign_in().await;
        let (uid, token) = service.connected_machine(&session, "mac").await;
        let count = 11_020;
        let ops: Vec<Value> = (1..=count)
            .map(|n| in_workspace(&uid, n, "Some work of the reference workspace"))
            .collect();
        for chunk in ops.chunks(100) {
            let reply = service.send_ops(&token, chunk).await;
            assert_eq!(reply.status, 200, "{}", reply.body);
        }
        let started = std::time::Instant::now();
        let reply = service
            .send_ops(&token, &[delete(&uid, count + 1, (1, 1), vec![], vec![])])
            .await;
        let took = started.elapsed();
        println!("erased {count} operations in {took:?}");
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert!(took < std::time::Duration::from_secs(2), "{took:?}");
    }
}

/// A machine-level operation of A's within `under` bytes of the limit, as
/// the service stores it, and its scrubbed form, the marker taking it past.
fn near_the_limit(machine: &str, machine_seq: i64, under: usize) -> (Value, Value) {
    let base = machine_add(machine, machine_seq, "").to_string().len();
    let reason = "a".repeat(orcnotes_sync_server::ops::MAX_OP_BYTES - under - base);
    let mut op = machine_add(machine, machine_seq, "");
    op["body"]["reason"] = json!(reason);
    let mut kept = op.clone();
    kept["body"]["v"] = json!(2);
    kept["body"]["scrubbed"] = json!({"workspace": GID});
    (op, kept)
}

mod given_a_sent_operation_near_the_limit_kept_scrubbed {
    use super::*;

    /// A sent the doomed workspace's create and, 10 bytes under the limit, a
    /// machine-level operation; its delete carries that operation's scrubbed
    /// form alone, past the limit by the delete's own envelope.
    async fn act() -> (Seeded, support::Reply, Value) {
        let seeded = seeded().await;
        let a = seeded.a.0.clone();
        let (op, kept) = near_the_limit(&a, 6, 10);
        let reply = seeded.service.send_ops(&seeded.a.1, &[op]).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        let lone = delete(&a, 7, (1, 1), vec![kept.clone()], vec![]);
        let mut lone = lone;
        lone["body"]["parted"] = json!([]);
        assert!(lone.to_string().len() > orcnotes_sync_server::ops::MAX_OP_BYTES);
        let reply = seeded.service.send_ops(&seeded.a.1, &[lone]).await;
        (seeded, reply, kept)
    }

    #[tokio::test]
    async fn when_its_delete_arrives_then_the_service_stores_it() {
        let (_, reply, _) = act().await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn when_its_delete_arrives_then_the_scrubbed_form_replaces_the_stored_copy() {
        let (seeded, _, kept) = act().await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        assert_eq!(
            by_op(&ops, &format!("op-{}-6", seeded.a.0))["envelope"],
            kept
        );
    }
}

mod given_a_delete_over_the_limit_holding_more_than_one_thing {
    use super::*;

    #[tokio::test]
    async fn when_it_arrives_then_it_is_refused_as_too_large() {
        let seeded = seeded().await;
        let a = seeded.a.0.clone();
        let (op, kept) = near_the_limit(&a, 6, 10);
        seeded.service.send_ops(&seeded.a.1, &[op]).await;
        let delete = delete(&a, 7, (1, 1), vec![kept], vec![format!("op-{a}-4")]);
        let reply = seeded.service.send_ops(&seeded.a.1, &[delete]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }
}

mod given_a_scrubbed_operation_over_the_limit_sent_again_whole {
    use super::*;

    #[tokio::test]
    async fn when_its_own_machine_sends_it_again_as_stored_then_the_service_takes_it_as_a_repeat() {
        let seeded = seeded().await;
        let (op, kept) = near_the_limit(&seeded.a.0, 6, 10);
        seeded.service.send_ops(&seeded.a.1, &[op]).await;
        assert!(kept.to_string().len() > orcnotes_sync_server::ops::MAX_OP_BYTES);
        let reply = seeded.service.send_ops(&seeded.a.1, &[kept]).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn when_the_service_doesnt_store_it_and_it_is_the_next_one_then_it_is_stored_whole() {
        let seeded = seeded().await;
        let (_, kept) = near_the_limit(&seeded.a.0, 6, 10);
        let reply = seeded
            .service
            .send_ops(&seeded.a.1, std::slice::from_ref(&kept))
            .await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        assert_eq!(
            by_op(&ops, &format!("op-{}-6", seeded.a.0))["envelope"],
            kept
        );
    }

    #[tokio::test]
    async fn when_the_service_doesnt_store_it_and_it_isnt_the_next_one_then_it_is_refused_as_too_large()
     {
        let seeded = seeded().await;
        let (_, mut kept) = near_the_limit(&seeded.a.0, 6, 10);
        kept["machine_seq"] = json!(8);
        kept["op"] = json!(format!("op-{}-8", seeded.a.0));
        let reply = seeded.service.send_ops(&seeded.a.1, &[kept]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_it_names_another_workspace_than_the_stored_one_then_it_is_refused_as_too_large() {
        let seeded = seeded().await;
        let (mut op, mut kept) = near_the_limit(&seeded.a.0, 6, 10);
        op["workspace"] = json!("gid-ws-kept");
        seeded.service.send_ops(&seeded.a.1, &[op]).await;
        kept["workspace"] = json!(GID);
        let reply = seeded.service.send_ops(&seeded.a.1, &[kept]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_the_service_doesnt_store_it_and_its_workspace_was_first_sent_by_another_machine_then_it_is_refused_as_too_large()
     {
        let seeded = seeded().await;
        let theirs = support::workspace_create(&seeded.b.0, 2, "gid-ws-theirs", "theirs");
        let reply = seeded.service.send_ops(&seeded.b.1, &[theirs]).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        let (_, mut kept) = near_the_limit(&seeded.a.0, 6, 10);
        kept["body"]["scrubbed"] = json!({"workspace": "gid-ws-theirs"});
        let reply = seeded.service.send_ops(&seeded.a.1, &[kept]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_the_service_doesnt_store_it_and_its_workspace_is_unknown_then_it_is_refused_as_too_large()
     {
        let seeded = seeded().await;
        let (_, mut kept) = near_the_limit(&seeded.a.0, 6, 10);
        kept["body"]["scrubbed"] = json!({"workspace": "gid-ws-unknown"});
        let reply = seeded.service.send_ops(&seeded.a.1, &[kept]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_its_machine_seq_isnt_the_stored_ones_then_it_is_refused() {
        let seeded = seeded().await;
        let (op, mut kept) = near_the_limit(&seeded.a.0, 6, 10);
        seeded.service.send_ops(&seeded.a.1, &[op]).await;
        kept["machine_seq"] = json!(7);
        let reply = seeded.service.send_ops(&seeded.a.1, &[kept]).await;
        assert_eq!(reply.code(), "OP_CONFLICT", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_another_machine_sends_it_then_it_is_refused_as_too_large() {
        let seeded = seeded().await;
        let (_, kept) = near_the_limit(&seeded.a.0, 6, 10);
        let reply = seeded.service.send_ops(&seeded.b.1, &[kept]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_it_passes_the_larger_bound_then_it_is_refused_as_too_large() {
        let seeded = seeded().await;
        let (_, mut kept) = near_the_limit(&seeded.a.0, 6, 10);
        let reason = kept["body"]["reason"].as_str().unwrap().to_owned();
        kept["body"]["reason"] = json!(format!("{reason}{}", "a".repeat(20 * 1024)));
        let reply = seeded.service.send_ops(&seeded.a.1, &[kept]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }
}

mod given_an_unmarked_operation_over_the_limit {
    use super::*;

    #[tokio::test]
    async fn when_its_own_machine_sends_it_then_it_is_refused_as_too_large() {
        let seeded = seeded().await;
        let (op, _) = near_the_limit(&seeded.a.0, 6, 0);
        let mut over = op;
        let reason = over["body"]["reason"].as_str().unwrap().to_owned();
        over["body"]["reason"] = json!(format!("{reason}{}", "a".repeat(100)));
        assert!(over.to_string().len() > orcnotes_sync_server::ops::MAX_OP_BYTES);
        let reply = seeded.service.send_ops(&seeded.a.1, &[over]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }
}

/// A's delete carrying `scrubbed` in scrubbed form, after A stored `stored`.
async fn deleting_with(stored: Vec<Value>, scrubbed: Value) -> support::Reply {
    let seeded = seeded().await;
    if !stored.is_empty() {
        let reply = seeded.service.send_ops(&seeded.a.1, &stored).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }
    let next = 6 + stored.len() as i64;
    let mut delete = delete(&seeded.a.0, next, (1, 1), vec![scrubbed], vec![]);
    delete["body"]["parted"] = json!([]);
    seeded.service.send_ops(&seeded.a.1, &[delete]).await
}

mod given_a_delete_carrying_a_scrubbed_form_the_service_must_refuse {
    use super::*;

    const A: &str = "01a24166-0000-7000-8000-00000000000a";

    #[tokio::test]
    async fn when_it_names_another_machine_then_it_is_refused() {
        let reply = deleting_with(vec![], scrubbed(&machine_add(A, 1, "Someone else's"))).await;
        assert_eq!(reply.code(), "SCRUBBED_REFUSED", "{}", reply.body);
    }
}

mod given_a_delete_carrying_a_bad_scrubbed_form_of_its_own {
    use super::*;

    /// A's own operation at `machine_seq` 3, with `change` made to its
    /// scrubbed form.
    async fn act(change: impl FnOnce(&mut Value)) -> support::Reply {
        let seeded = seeded().await;
        let a = seeded.a.0.clone();
        let mut kept = scrubbed(&machine_add(&a, 3, "Global work"));
        change(&mut kept);
        let mut delete = delete(&a, 6, (1, 1), vec![kept], vec![]);
        delete["body"]["parted"] = json!([]);
        seeded.service.send_ops(&seeded.a.1, &[delete]).await
    }

    #[tokio::test]
    async fn when_it_is_itself_a_delete_then_it_is_refused() {
        let reply = act(|kept| kept["kind"] = json!("workspace.delete")).await;
        assert_eq!(reply.code(), "SCRUBBED_REFUSED", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_it_names_another_workspace_then_it_is_refused() {
        let reply = act(|kept| kept["workspace"] = json!("gid-ws-kept")).await;
        assert_eq!(reply.code(), "SCRUBBED_REFUSED", "{}", reply.body);
    }

    #[tokio::test]
    async fn when_its_machine_seq_isnt_the_stored_ones_then_it_is_refused() {
        let reply = act(|kept| kept["machine_seq"] = json!(4)).await;
        assert_eq!(reply.code(), "SCRUBBED_REFUSED", "{}", reply.body);
    }
}

mod given_a_delete_over_the_limit_holding_two_scrubbed_forms_and_nothing_else {
    use super::*;

    #[tokio::test]
    async fn when_it_arrives_then_it_is_refused_as_too_large() {
        let seeded = seeded().await;
        let a = seeded.a.0.clone();
        let (op, kept) = near_the_limit(&a, 6, 10);
        seeded.service.send_ops(&seeded.a.1, &[op]).await;
        let mut delete = delete(
            &a,
            7,
            (1, 1),
            vec![kept, scrubbed(&machine_add(&a, 3, "Global work"))],
            vec![],
        );
        delete["body"]["parted"] = json!([]);
        let reply = seeded.service.send_ops(&seeded.a.1, &[delete]).await;
        assert_eq!(reply.code(), "OP_TOO_LARGE", "{}", reply.body);
    }
}

mod given_a_delete_of_a_workspace_no_stored_operation_names {
    use super::*;

    #[tokio::test]
    async fn when_it_arrives_then_it_is_refused_as_unknown() {
        let seeded = seeded().await;
        let a = seeded.a.0.clone();
        let mut delete = delete(&a, 6, (1, 1), vec![], vec![]);
        delete["workspace"] = json!("gid-ws-never-sent");
        let reply = seeded.service.send_ops(&seeded.a.1, &[delete]).await;
        assert_eq!(reply.code(), "WORKSPACE_UNKNOWN", "{}", reply.body);
    }
}

mod given_a_checkpoint_an_erase_owes {
    use super::*;

    #[tokio::test]
    async fn when_any_send_follows_then_it_is_no_longer_owed() {
        let seeded = seeded().await;
        let store = &seeded.service.running().state.store;
        store
            .execute_for_tests(
                "INSERT INTO checkpoint_owed (id, since) VALUES (1, '2026-12-04T00:00:00.000Z')",
            )
            .unwrap();
        seeded
            .service
            .send_ops(&seeded.a.1, &[machine_add(&seeded.a.0, 6, "Later")])
            .await;
        assert_eq!(store.count_rows_for_tests("checkpoint_owed").unwrap(), 0);
    }
}

mod given_a_row_near_the_limit_and_the_next_one_stored_though_the_sends_timed_out {
    use super::*;

    /// The service stored A's X, 10 bytes under the limit, at its seq, and
    /// Y after it; A, thinking both unsent, deletes the workspace, keeping X
    /// scrubbed and whole, then sends X again, Y again, and the delete.
    async fn act() -> (Seeded, support::Reply, Value, i64) {
        let seeded = seeded().await;
        let a = seeded.a.0.clone();
        let (x, kept) = near_the_limit(&a, 6, 10);
        let y = machine_add(&a, 7, "Y");
        let reply = seeded.service.send_ops(&seeded.a.1, &[x, y.clone()]).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        let x_seq = reply.json()["ops"][0]["seq"].as_i64().unwrap();
        let mut lone = delete(&a, 8, (1, 1), vec![kept.clone()], vec![]);
        lone["body"]["parted"] = json!([]);
        let reply = seeded
            .service
            .send_ops(&seeded.a.1, &[kept.clone(), y, lone])
            .await;
        (seeded, reply, kept, x_seq)
    }

    #[tokio::test]
    async fn then_the_send_succeeds() {
        let (_, reply, _, _) = act().await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn then_the_service_holds_xs_scrubbed_form_at_its_seq() {
        let (seeded, _, kept, x_seq) = act().await;
        let ops = relayed(&seeded.service, &seeded.b.1).await;
        let x = by_op(&ops, &format!("op-{}-6", seeded.a.0));
        assert_eq!((x["seq"].as_i64(), &x["envelope"]), (Some(x_seq), &kept));
    }
}

mod given_a_delete_carrying_a_scrubbed_form_of_an_operation_of_another_workspace {
    use super::*;

    #[tokio::test]
    async fn when_it_arrives_then_it_is_refused() {
        let seeded = seeded().await;
        let a = seeded.a.0.clone();
        // A's operation 5 is of the workspace gid-ws-kept.
        let mut kept = scrubbed(&machine_add(&a, 5, "Other work"));
        kept["workspace"] = Value::Null;
        let mut delete = delete(&a, 6, (1, 1), vec![kept], vec![]);
        delete["body"]["parted"] = json!([]);
        let reply = seeded.service.send_ops(&seeded.a.1, &[delete]).await;
        assert_eq!(reply.code(), "SCRUBBED_REFUSED", "{}", reply.body);
    }
}
