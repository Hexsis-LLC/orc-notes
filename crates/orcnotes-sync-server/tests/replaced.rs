//! Dropping the changes a newer full copy replaces (prune-old-work FR-001
//! to FR-003, ADR 0017): a machine names its full copies, and the service
//! drops that machine's earlier operations of the same workspaces, keeping
//! every delete, every other machine's operations, and each listed
//! machine's place.

mod support;

use orcnotes_core::sync::operation::{
    MachineSnapshot, Operation, OperationPart, WorkspaceDelete, WorkspaceSnapshot,
};
use serde_json::{Value, json};
use support::{Reply, TestService, body, envelope, machine_add};

const NOTES: &str = "gid-ws-notes";
const OTHER: &str = "gid-ws-other";

mod given_a_machine_that_shared_a_workspace_in_full_after_its_changes {
    use super::*;

    mod when_it_asks_to_drop_what_the_copy_replaces {
        use super::*;

        async fn act() -> (Seeded, Reply) {
            let seeded = seeded().await;
            let reply = ask_for_notes(&seeded).await;
            (seeded, reply)
        }

        #[tokio::test]
        async fn then_the_answer_says_how_many_it_dropped() {
            let (_, reply) = act().await;
            assert_eq!(
                (reply.status, reply.json()["dropped"].clone()),
                (200, json!(2)),
                "{}",
                reply.body
            );
        }

        #[tokio::test]
        async fn then_the_workspaces_earlier_operations_are_gone() {
            let (seeded, _) = act().await;
            let held = held(&seeded).await;
            assert!(!held.contains(&seeded.op_of_a(1)) && !held.contains(&seeded.op_of_a(3)));
        }

        #[tokio::test]
        async fn then_the_whole_copy_stays() {
            let (seeded, _) = act().await;
            let held = held(&seeded).await;
            assert!(held.contains(&seeded.op_of_a(5)) && held.contains(&seeded.op_of_a(6)));
        }

        #[tokio::test]
        async fn then_its_other_workspaces_operations_stay() {
            let (seeded, _) = act().await;
            assert!(held(&seeded).await.contains(&seeded.op_of_a(4)));
        }

        #[tokio::test]
        async fn then_its_operations_that_name_no_workspace_stay() {
            let (seeded, _) = act().await;
            assert!(held(&seeded).await.contains(&seeded.op_of_a(2)));
        }

        #[tokio::test]
        async fn then_another_machines_operations_of_the_workspace_stay() {
            let (seeded, _) = act().await;
            assert!(held(&seeded).await.contains(&seeded.op_of_b(1)));
        }

        #[tokio::test]
        async fn then_the_dropped_text_is_in_no_file_of_the_database() {
            let (seeded, _) = act().await;
            assert!(!in_the_files(&seeded.service, "Replaced plan"));
        }

        #[tokio::test]
        async fn then_it_sends_on_with_no_gap() {
            let (seeded, _) = act().await;
            let reply = seeded
                .service
                .send_ops(&seeded.a.1, &[change(&seeded.a.0, 8, NOTES, "Later")])
                .await;
            assert_eq!(reply.status, 200, "{}", reply.body);
        }

        #[tokio::test]
        async fn then_asking_again_drops_nothing_more() {
            let (seeded, _) = act().await;
            let before = held(&seeded).await;
            let again = ask_for_notes(&seeded).await;
            assert_eq!(
                (again.json()["dropped"].clone(), held(&seeded).await),
                (json!(0), before)
            );
        }
    }

    #[tokio::test]
    async fn when_the_service_says_hello_then_it_offers_to_drop_replaced_changes() {
        let seeded = seeded().await;
        let hello = seeded
            .service
            .machine_get("/v1/hello", &seeded.a.1, None)
            .await;
        assert_eq!(hello.json()["drops_replaced"], json!(true));
    }

    #[tokio::test]
    async fn when_it_also_names_its_newer_machine_share_then_earlier_operations_naming_no_workspace_go()
     {
        let seeded = seeded().await;
        ask(&seeded, &json!({"machine": {"first": 7, "last": 7}})).await;
        assert!(!held(&seeded).await.contains(&seeded.op_of_a(2)));
    }

    #[tokio::test]
    async fn when_it_names_only_its_machine_share_then_every_workspaces_operations_stay() {
        let seeded = seeded().await;
        ask(&seeded, &json!({"machine": {"first": 7, "last": 7}})).await;
        let held = held(&seeded).await;
        assert!([1, 3, 4].iter().all(|n| held.contains(&seeded.op_of_a(*n))));
    }
}

/// Every ask that doesn't match what the service holds is refused and drops
/// nothing.
mod given_an_ask_that_doesnt_match_what_the_service_holds {
    use super::*;

    /// Asks with the token of `machine`, checking first that nothing the
    /// service holds changed.
    async fn act(machine: fn(&Seeded) -> &str, asked: Value) -> Reply {
        let seeded = seeded().await;
        let before = held(&seeded).await;
        let reply = seeded
            .service
            .machine_post("/v1/replaced", machine(&seeded), &asked)
            .await;
        assert_eq!(held(&seeded).await, before, "it dropped something");
        reply
    }

    fn a(seeded: &Seeded) -> &str {
        &seeded.a.1
    }

    fn b(seeded: &Seeded) -> &str {
        &seeded.b.1
    }

    fn mismatch() -> (u16, String) {
        (409, "REPLACED_MISMATCH".to_owned())
    }

    #[tokio::test]
    async fn when_the_range_runs_past_what_it_holds_then_it_is_refused() {
        let reply = act(a, notes_copy(5, 9)).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_the_range_ends_before_it_starts_then_it_is_refused() {
        let reply = act(a, notes_copy(6, 5)).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_the_range_spans_every_number_there_is_then_it_is_refused() {
        let reply = act(a, notes_copy(i64::MIN, i64::MAX)).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_the_range_holds_an_operation_of_another_workspace_then_it_is_refused() {
        let reply = act(a, notes_copy(4, 6)).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_the_range_holds_a_change_that_is_no_copy_then_it_is_refused() {
        let reply = act(a, notes_copy(3, 3)).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_it_names_another_workspaces_label_then_it_is_refused() {
        let asked = json!({"copies": [{"workspace": OTHER, "first": 5, "last": 6}]});
        let reply = act(a, asked).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_the_range_is_another_machines_then_it_is_refused() {
        let reply = act(b, notes_copy(5, 6)).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_the_machine_share_it_names_is_a_workspaces_copy_then_it_is_refused() {
        let reply = act(a, json!({"machine": {"first": 5, "last": 6}})).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_one_of_its_two_copies_doesnt_match_then_neither_drops_anything() {
        let mut asked = notes_copy(5, 6);
        asked["machine"] = json!({"first": 6, "last": 7});
        let reply = act(a, asked).await;
        assert_eq!((reply.status, reply.code()), mismatch());
    }

    #[tokio::test]
    async fn when_it_isnt_the_json_an_ask_is_then_it_is_refused() {
        let reply = act(a, json!({"copies": [{"workspace": NOTES}]})).await;
        assert_eq!(
            (reply.status, reply.code()),
            (400, "INVALID_REQUEST".to_owned())
        );
    }

    #[tokio::test]
    async fn when_it_has_no_machine_token_then_it_is_refused() {
        let reply = act(|_| "nobody", notes_copy(5, 6)).await;
        assert_eq!(
            (reply.status, reply.code()),
            (401, "TOKEN_INVALID".to_owned())
        );
    }
}

mod given_a_machine_whose_place_is_a_replaced_change {
    use super::*;

    /// B has read up to A's third operation, a change the copy replaces.
    async fn setup() -> (Seeded, i64) {
        let seeded = seeded().await;
        let place = seq_of(&seeded, &seeded.op_of_a(3)).await;
        report(&seeded, &seeded.b.1, place).await;
        (seeded, place)
    }

    mod when_the_change_is_dropped {
        use super::*;

        async fn act() -> (Seeded, i64, Reply) {
            let (seeded, place) = setup().await;
            let reply = ask_for_notes(&seeded).await;
            (seeded, place, reply)
        }

        #[tokio::test]
        async fn then_its_place_holds_the_same_operation_id() {
            let (seeded, place, _) = act().await;
            assert_eq!(
                at(&seeded, place).await["envelope"]["op"],
                seeded.op_of_a(3)
            );
        }

        #[tokio::test]
        async fn then_the_operation_there_is_an_erased_one() {
            let (seeded, place, _) = act().await;
            assert_eq!(
                at(&seeded, place).await["envelope"]["kind"],
                "operation.erased"
            );
        }

        #[tokio::test]
        async fn then_the_text_it_held_is_in_no_file_of_the_database() {
            let (seeded, _, _) = act().await;
            assert!(!in_the_files(&seeded.service, "Replaced plan"));
        }

        #[tokio::test]
        async fn then_it_counts_as_dropped() {
            let (_, _, reply) = act().await;
            assert_eq!(reply.json()["dropped"], json!(2));
        }
    }

    #[tokio::test]
    async fn when_it_has_read_on_and_the_ask_comes_again_then_its_old_place_goes() {
        let (seeded, _) = setup().await;
        ask_for_notes(&seeded).await;
        let last = seq_of(&seeded, &seeded.op_of_a(7)).await;
        report(&seeded, &seeded.b.1, last).await;

        ask_for_notes(&seeded).await;

        assert!(!places(&seeded).await.contains(&seeded.op_of_a(3)));
    }

    #[tokio::test]
    async fn when_the_machine_was_removed_then_no_place_is_kept_for_it() {
        let (seeded, _) = setup().await;
        remove(&seeded, &seeded.b.0).await;
        ask_for_notes(&seeded).await;
        let text = seeded.service.running().state.store.all_text().unwrap();
        assert!(!text.contains(&seeded.op_of_a(3)));
    }
}

mod given_a_machine_removed_and_added_again {
    use super::*;

    /// A's operations and copy under its old identity, and its new one.
    async fn setup() -> (Seeded, String) {
        let seeded = seeded().await;
        remove(&seeded, &seeded.a.0).await;
        let session = seeded.service.sign_in().await;
        let (_, token) = seeded.service.connected_machine(&session, "mac").await;
        (seeded, token)
    }

    #[tokio::test]
    async fn when_it_names_its_old_identitys_copy_then_nothing_is_dropped() {
        let (seeded, token) = setup().await;
        let before = held(&seeded).await;
        seeded
            .service
            .machine_post("/v1/replaced", &token, &notes_copy(5, 6))
            .await;
        assert_eq!(held(&seeded).await, before);
    }

    #[tokio::test]
    async fn when_its_old_identity_asks_then_it_is_refused() {
        let (seeded, _) = setup().await;
        let reply = ask_for_notes(&seeded).await;
        assert_eq!(reply.code(), "MACHINE_REMOVED");
    }
}

/// B links the workspace A made, and writes in it before A's full copy.
mod given_a_linked_workspace {
    use super::*;

    #[tokio::test]
    async fn when_the_machine_that_made_it_drops_its_changes_then_it_still_renames_it() {
        let seeded = seeded().await;
        ask_for_notes(&seeded).await;
        let rename = support::workspace_rename(&seeded.a.0, 8, NOTES, "notes", "plans");
        let reply = seeded.service.send_ops(&seeded.a.1, &[rename]).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn when_the_machine_that_made_it_drops_its_changes_then_the_other_still_cant_rename_it() {
        let seeded = seeded().await;
        ask_for_notes(&seeded).await;
        let rename = support::workspace_rename(&seeded.b.0, 2, NOTES, "notes", "plans");
        let reply = seeded.service.send_ops(&seeded.b.1, &[rename]).await;
        assert_eq!(reply.code(), "WORKSPACE_ON_OTHER_MACHINE");
    }

    #[tokio::test]
    async fn when_the_machine_that_made_it_drops_its_changes_then_none_of_their_text_stays() {
        let seeded = seeded().await;
        ask_for_notes(&seeded).await;
        assert!(!in_the_files(&seeded.service, "First words"));
    }
}

#[tokio::test]
async fn given_a_deleted_workspace_when_its_machine_drops_earlier_changes_then_its_delete_stays() {
    let seeded = seeded().await;
    let delete = envelope(
        &seeded.a.0,
        8,
        Some(OTHER.to_owned()),
        Operation::WorkspaceDelete(body(WorkspaceDelete {
            part: 1,
            parts: 1,
            scrubbed: Vec::new(),
            erased: Vec::new(),
            parted: Vec::new(),
        })),
    );
    seeded.service.send_ops(&seeded.a.1, &[delete]).await;
    let share = machine_share(&seeded.a.0, 9);
    seeded.service.send_ops(&seeded.a.1, &[share]).await;

    ask(
        &seeded,
        &json!({
            "copies": [{"workspace": NOTES, "first": 5, "last": 6}],
            "machine": {"first": 9, "last": 9}
        }),
    )
    .await;

    assert!(held(&seeded).await.contains(&seeded.op_of_a(8)));
}

/// A machine's share carries no machine `orcnotes machine add` named.
#[tokio::test]
async fn given_a_machine_name_added_before_its_share_when_the_share_replaces_earlier_changes_then_the_name_stays()
 {
    let seeded = seeded().await;
    let ops = [
        machine_add(&seeded.a.0, 8, "buildbox"),
        machine_share(&seeded.a.0, 9),
    ];
    seeded.service.send_ops(&seeded.a.1, &ops).await;

    ask(&seeded, &json!({"machine": {"first": 9, "last": 9}})).await;

    assert!(held(&seeded).await.contains(&seeded.op_of_a(8)));
}

/// Every kind there is, each with what replaces it. A kind added later fails
/// this until someone checks what a full copy carries of it and puts it on
/// one side: kept for good, in `ALWAYS_KEPT`, or replaced.
#[test]
fn given_every_kind_of_operation_then_each_is_either_always_kept_or_replaced_by_a_copy_that_carries_it()
 {
    // The workspace's copy takes the place of everything a copy holds of
    // the workspace, so nothing before it counts after it. Its location and
    // group are sent again after each copy.
    let by_its_workspaces_copy = [
        "checkpoint.run",
        "checkpoint.settle",
        "entry.add",
        "entry.adopt",
        "entry.checklist.add",
        "entry.checklist.tick",
        "entry.checklist.waive",
        "entry.deadline",
        "entry.delete",
        "entry.edit",
        "entry.human-note.set",
        "entry.link",
        "entry.move",
        "entry.next",
        "entry.reopen",
        "entry.restore",
        "entry.status",
        "entry.touch",
        "entry.unlink",
        "entry.workflow",
        "fog.add",
        "fog.dismiss",
        "fog.edit",
        "fog.move",
        "fog.promote",
        "friction.add",
        "friction.settle",
        "instructions.ack",
        "log.add",
        "retro.record",
        "session.check",
        "session.close",
        "session.delete",
        "session.keep",
        "session.reopen",
        "session.restore",
        "session.resume",
        "session.start",
        "sync.settle",
        "workflow.create",
        "workflow.delete",
        "workflow.move-entries",
        "workflow.rename",
        "workflow.status.add",
        "workflow.status.merge",
        "workflow.status.remove",
        "workflow.status.rename",
        "workflow.status.set",
        "workflow.transition.add",
        "workflow.transition.remove",
        "workflow.transition.set",
        "workspace.create",
        "workspace.group",
        "workspace.link",
        "workspace.locate",
        "workspace.rename",
        "workspace.set",
        "workspace.snapshot",
    ];
    // Those that may name no workspace, which the machine's share carries:
    // instructions and friction policies with their history, and harnesses.
    let by_the_machines_share = [
        "friction.policy.clear",
        "friction.policy.set",
        "harness.add",
        "instructions.add",
        "instructions.edit",
        "instructions.remove",
        "machine.snapshot",
        "operation.erased",
        "operation.part",
    ];
    let mut placed: Vec<&str> = by_its_workspaces_copy
        .into_iter()
        .chain(by_the_machines_share)
        .chain(orcnotes_sync_server::ops::ALWAYS_KEPT)
        .collect();
    placed.sort_unstable();
    assert_eq!(placed, every_kind());
}

mod given_a_drop_whose_database_cant_be_written_afresh {
    use super::*;

    /// SQLite attaches a database to vacuum one, and attaches at most ten.
    async fn act() -> (Seeded, Reply) {
        let seeded = seeded().await;
        let attached: String = (0..10)
            .map(|n| format!("ATTACH ':memory:' AS full_{n};"))
            .collect();
        store(&seeded).execute_for_tests(&attached).unwrap();
        let reply = ask_for_notes(&seeded).await;
        (seeded, reply)
    }

    #[tokio::test]
    async fn then_the_answer_is_still_how_many_it_dropped() {
        let (_, reply) = act().await;
        assert_eq!(
            (reply.status, reply.json()["dropped"].clone()),
            (200, json!(2))
        );
    }

    #[tokio::test]
    async fn then_the_operations_are_gone() {
        let (seeded, _) = act().await;
        assert!(!held(&seeded).await.contains(&seeded.op_of_a(3)));
    }

    #[tokio::test]
    async fn then_the_log_says_so() {
        let (seeded, _) = act().await;
        let log = seeded.service.log_text();
        assert!(
            log.contains("couldn't write the database afresh after a drop"),
            "{log}"
        );
    }

    #[tokio::test]
    async fn then_the_log_holds_none_of_the_dropped_text() {
        let (seeded, _) = act().await;
        assert!(!seeded.service.log_text().contains("Replaced plan"));
    }
}

/// A reader, as a backup tool is, keeps the write-ahead log from emptying.
mod given_a_drop_while_another_program_reads_the_database {
    use super::*;

    async fn act() -> (Seeded, Reply, rusqlite::Connection) {
        let seeded = seeded().await;
        store(&seeded)
            .execute_for_tests("PRAGMA busy_timeout = 0")
            .unwrap();
        let reader = rusqlite::Connection::open(store(&seeded).path()).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM operations;")
            .unwrap();
        let reply = ask_for_notes(&seeded).await;
        (seeded, reply, reader)
    }

    #[tokio::test]
    async fn then_the_answer_is_still_how_many_it_dropped() {
        let (_, reply, _reader) = act().await;
        assert_eq!(
            (reply.status, reply.json()["dropped"].clone()),
            (200, json!(2))
        );
    }

    #[tokio::test]
    async fn when_it_stops_reading_and_a_send_comes_then_the_dropped_text_is_in_no_file() {
        let (seeded, _, reader) = act().await;
        drop(reader);
        seeded
            .service
            .send_ops(&seeded.a.1, &[change(&seeded.a.0, 8, NOTES, "Later")])
            .await;
        assert!(!in_the_files(&seeded.service, "Replaced plan"));
    }
}

/// What 0.6.0, 0.7.0, and 0.8.0 ask the service, each before and after a
/// drop they know nothing of (FR-003, AC-002).
mod given_a_machine_that_knows_nothing_of_a_drop {
    use super::*;

    #[tokio::test]
    async fn when_a_replaced_operation_is_dropped_then_a_catch_up_from_its_place_gives_the_same_later_ones()
     {
        let seeded = seeded().await;
        let place = seq_of(&seeded, &seeded.op_of_a(4)).await;
        report(&seeded, &seeded.b.1, place).await;
        let path = format!("/v1/ops?after={place}&limit=500");
        let before = seeded.service.machine_get(&path, &seeded.b.1, None).await;

        ask_for_notes(&seeded).await;

        let after = seeded.service.machine_get(&path, &seeded.b.1, None).await;
        assert_eq!(after.json()["ops"], before.json()["ops"]);
    }

    #[tokio::test]
    async fn when_changes_were_dropped_then_a_repeat_of_the_copy_gets_the_same_seqs() {
        let seeded = seeded().await;
        let copy = copy_in_two_parts(&seeded.a.0, 5);
        let before = seeded.service.send_ops(&seeded.a.1, &copy).await;

        ask_for_notes(&seeded).await;

        let after = seeded.service.send_ops(&seeded.a.1, &copy).await;
        assert_eq!(after.json()["ops"], before.json()["ops"]);
    }

    #[tokio::test]
    async fn when_changes_were_dropped_then_its_cursor_may_name_a_place_that_is_gone() {
        let seeded = seeded().await;
        let place = seq_of(&seeded, &seeded.op_of_a(3)).await;
        ask_for_notes(&seeded).await;
        let reply = seeded
            .service
            .machine_post("/v1/cursor", &seeded.b.1, &json!({ "seq": place }))
            .await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn when_changes_were_dropped_then_the_hello_says_the_same_last_numbers() {
        let seeded = seeded().await;
        let numbers = |hello: Value| {
            (
                hello["service"]["last_seq"].clone(),
                hello["machine"]["machine_seq"].clone(),
            )
        };
        let hello = async || {
            seeded
                .service
                .machine_get("/v1/hello", &seeded.a.1, None)
                .await
                .json()
        };
        let before = numbers(hello().await);
        ask_for_notes(&seeded).await;
        assert_eq!(numbers(hello().await), before);
    }
}

/// Requests that come while a large drop holds the database wait for it.
mod given_a_large_drop_running {
    use super::*;

    async fn act() -> (Reply, Reply, Reply) {
        let seeded = seeded().await;
        many_earlier_changes(&seeded);
        let copy = copy_in_two_parts(&seeded.a.0, 5008);
        let sent = seeded.service.send_ops(&seeded.a.1, &copy).await;
        assert_eq!(sent.status, 200, "{}", sent.body);
        let asked = notes_copy(5008, 5009);
        let push = [change(&seeded.b.0, 2, NOTES, "Meanwhile")];
        let soon = || tokio::time::sleep(std::time::Duration::from_millis(5));
        tokio::join!(
            ask(&seeded, &asked),
            async {
                soon().await;
                seeded.service.send_ops(&seeded.b.1, &push).await
            },
            async {
                soon().await;
                let path = "/v1/ops?after=0&limit=1";
                seeded.service.machine_get(path, &seeded.b.1, None).await
            },
        )
    }

    /// 5,000 changes of `notes` by A, numbered 8 to 5007.
    fn many_earlier_changes(seeded: &Seeded) {
        store(seeded)
            .execute_for_tests(
                "WITH RECURSIVE n(i) AS (SELECT 8 UNION ALL SELECT i + 1 FROM n WHERE i < 5007)
                 INSERT INTO operations (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
                 SELECT 'many-' || i, machine_id, i, workspace, kind, envelope, size, received_at
                   FROM n, (SELECT * FROM operations WHERE seq = 1)",
            )
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn when_a_send_comes_then_it_succeeds() {
        let (_, sent, _) = act().await;
        assert_eq!(sent.status, 200, "{}", sent.body);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn when_a_catch_up_comes_then_it_succeeds() {
        let (_, _, read) = act().await;
        assert_eq!(read.status, 200, "{}", read.body);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn then_the_drop_succeeds() {
        let (dropped, _, _) = act().await;
        assert_eq!(dropped.status, 200, "{}", dropped.body);
    }
}

/// An ask made while another machine sends and reads.
mod given_another_machine_sending_and_reading_while_an_ask_runs {
    use super::*;

    async fn act() -> (Seeded, Vec<Reply>, Vec<Reply>) {
        let seeded = seeded().await;
        let sends = async {
            let mut replies = Vec::new();
            for n in 2..=20 {
                let op = change(&seeded.b.0, n, NOTES, "Beside the drop");
                replies.push(seeded.service.send_ops(&seeded.b.1, &[op]).await);
            }
            replies
        };
        let reads = async {
            let mut replies = Vec::new();
            for _ in 0..20 {
                replies.push(
                    seeded
                        .service
                        .machine_get("/v1/ops?after=0", &seeded.b.1, None)
                        .await,
                );
            }
            replies
        };
        let (sent, read, _) = tokio::join!(sends, reads, ask_for_notes(&seeded));
        (seeded, sent, read)
    }

    #[tokio::test]
    async fn then_every_operation_it_sent_is_held() {
        let (seeded, _, _) = act().await;
        let held = held(&seeded).await;
        assert!((1..=20).all(|n| held.contains(&seeded.op_of_b(n))));
    }

    /// Never part of a drop: either both replaced changes or neither.
    #[tokio::test]
    async fn then_each_read_is_from_before_the_drop_or_after_it() {
        let (seeded, _, read) = act().await;
        let first = seeded.op_of_a(1);
        let second = seeded.op_of_a(3);
        assert!(read.iter().all(|reply| {
            let ops = reply.json()["ops"].as_array().expect("ops").clone();
            let first_is_whole = ops.iter().any(|op| {
                op["envelope"]["op"] == first && op["envelope"]["kind"] != "operation.erased"
            });
            let second_is_there = ops.iter().any(|op| op["envelope"]["op"] == second);
            first_is_whole == second_is_there
        }));
    }
}

/// A service with machines A and B. A sent, by `machine_seq`: 1 a change of
/// `notes`, 2 its machine share, 3 a change of `notes`, 4 one of
/// another workspace, 5 and 6 a full copy of `notes` in two parts, and 7 its
/// machine share again. B, which links `notes`, sent a change of it after A's 3.
struct Seeded {
    service: TestService,
    a: (String, String),
    b: (String, String),
}

impl Seeded {
    fn op_of_a(&self, machine_seq: i64) -> String {
        format!("op-{}-{machine_seq}", self.a.0)
    }

    fn op_of_b(&self, machine_seq: i64) -> String {
        format!("op-{}-{machine_seq}", self.b.0)
    }
}

async fn seeded() -> Seeded {
    let service = TestService::start().await;
    let session = service.sign_in().await;
    let a = service.connected_machine(&session, "mac").await;
    let b = service.connected_machine(&session, "box").await;
    let send = async |token: &str, ops: &[Value]| {
        let reply = service.send_ops(token, ops).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    };
    send(
        &a.1,
        &[
            change(&a.0, 1, NOTES, "First words"),
            machine_share(&a.0, 2),
            change(&a.0, 3, NOTES, "Replaced plan"),
            change(&a.0, 4, OTHER, "Other work"),
        ],
    )
    .await;
    send(&b.1, &[change(&b.0, 1, NOTES, "From the box")]).await;
    let mut shares = copy_in_two_parts(&a.0, 5);
    shares.push(machine_share(&a.0, 7));
    send(&a.1, &shares).await;
    Seeded { service, a, b }
}

/// A change of the workspace `gid`, holding `text`.
fn change(machine: &str, machine_seq: i64, gid: &str, text: &str) -> Value {
    support::workspace_locate(machine, machine_seq, gid, text)
}

/// A full copy of `notes`, sent in two parts from `first`.
fn copy_in_two_parts(machine: &str, first: i64) -> Vec<Value> {
    let whole = envelope(
        machine,
        first,
        Some(NOTES.to_owned()),
        Operation::WorkspaceSnapshot(body(WorkspaceSnapshot {
            name: "notes".to_owned(),
            remote_url: None,
            tables: Vec::new(),
            linked: false,
            prior: Vec::new(),
            conflicts: Vec::new(),
            ops: Vec::new(),
            left: None,
        })),
    )
    .to_string();
    let (start, end) = whole.split_at(whole.len() / 2);
    [start, end]
        .iter()
        .zip(1..)
        .map(|(text, part)| {
            envelope(
                machine,
                first + i64::from(part) - 1,
                Some(NOTES.to_owned()),
                Operation::OperationPart(body(OperationPart {
                    of: "whole-copy".to_owned(),
                    part,
                    parts: 2,
                    workspace_name: Some("notes".to_owned()),
                    text: (*text).to_owned(),
                })),
            )
        })
        .collect()
}

fn machine_share(machine: &str, machine_seq: i64) -> Value {
    envelope(
        machine,
        machine_seq,
        None,
        Operation::MachineSnapshot(body(MachineSnapshot { tables: Vec::new() })),
    )
}

fn notes_copy(first: i64, last: i64) -> Value {
    json!({"copies": [{"workspace": NOTES, "first": first, "last": last}]})
}

fn store(seeded: &Seeded) -> &orcnotes_sync_server::store::Store {
    &seeded.service.running().state.store
}

/// Every kind of operation this build knows, sorted, as the refusal of an
/// unknown one lists them.
fn every_kind() -> Vec<String> {
    let unknown = json!({"kind": "no.such.kind", "body": {}});
    let refusal = serde_json::from_value::<Operation>(unknown)
        .expect_err("no such kind")
        .to_string();
    let (_, listed) = refusal.split_once("expected one of ").expect("the kinds");
    let mut kinds: Vec<String> = listed
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    kinds.sort_unstable();
    kinds
}

/// A's ask.
async fn ask(seeded: &Seeded, asked: &Value) -> Reply {
    seeded
        .service
        .machine_post("/v1/replaced", &seeded.a.1, asked)
        .await
}

async fn ask_for_notes(seeded: &Seeded) -> Reply {
    ask(seeded, &notes_copy(5, 6)).await
}

async fn relayed(seeded: &Seeded) -> Vec<Value> {
    let reply = seeded
        .service
        .machine_get("/v1/ops?after=0", &seeded.b.1, None)
        .await;
    reply.json()["ops"].as_array().expect("ops").clone()
}

/// The IDs of the operations the service holds whole, in order: an erased
/// one keeps its place, not its change.
async fn held(seeded: &Seeded) -> Vec<String> {
    relayed(seeded)
        .await
        .iter()
        .filter(|op| op["envelope"]["kind"] != "operation.erased")
        .map(|op| op["envelope"]["op"].as_str().expect("an ID").to_owned())
        .collect()
}

/// The IDs of every operation the service keeps a place for, erased or not.
async fn places(seeded: &Seeded) -> Vec<String> {
    relayed(seeded)
        .await
        .iter()
        .map(|op| op["envelope"]["op"].as_str().expect("an ID").to_owned())
        .collect()
}

async fn seq_of(seeded: &Seeded, op: &str) -> i64 {
    relayed(seeded)
        .await
        .iter()
        .find(|relayed| relayed["envelope"]["op"] == op)
        .and_then(|relayed| relayed["seq"].as_i64())
        .unwrap_or_else(|| panic!("{op} isn't relayed"))
}

/// The operation at `seq`, as a machine checks its own place.
async fn at(seeded: &Seeded, seq: i64) -> Value {
    let path = format!("/v1/ops?after={}&limit=1", seq - 1);
    let reply = seeded.service.machine_get(&path, &seeded.b.1, None).await;
    let op = reply.json()["ops"][0].clone();
    assert_eq!(op["seq"], json!(seq), "nothing is at {seq}");
    op
}

async fn report(seeded: &Seeded, token: &str, seq: i64) {
    let reply = seeded
        .service
        .machine_post("/v1/cursor", token, &json!({ "seq": seq }))
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
}

/// Removes the machine `uid` in the web UI.
async fn remove(seeded: &Seeded, uid: &str) {
    let session = seeded.service.sign_in().await;
    let reply = seeded
        .service
        .post_form(
            &format!("/machines/{uid}/remove"),
            Some(&session.cookie),
            &[("csrf", &session.csrf)],
        )
        .await;
    assert!(reply.status < 400, "{}", reply.body);
}

/// Whether any file in the service's data folder holds `text`, the
/// write-ahead log's included, read as bytes.
fn in_the_files(service: &TestService, text: &str) -> bool {
    std::fs::read_dir(service.data.path())
        .expect("the data folder")
        .filter_map(|entry| std::fs::read(entry.expect("an entry").path()).ok())
        .any(|bytes| {
            bytes
                .windows(text.len())
                .any(|window| window == text.as_bytes())
        })
}
