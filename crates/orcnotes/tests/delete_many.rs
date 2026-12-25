//! `orcnotes entry delete` with several entries deletes all of them or none,
//! lists every one that can't go with why, and sends each delete as the
//! operation of `entry delete` with that entry alone, so a machine on an
//! earlier release applies it (prune-old-work FR-008, AC-008).

mod support;

use orcnotes::copies::{self, Relayed};
use orcnotes_core::sync::operation::{Envelope, Operation};
use serde_json::{Value, json};
use std::path::Path;
use support::sync_service::SyncService;
use support::{Env, Run, machine_with_copy, recorded_operations};

const REASON: &str = "Their record is no longer needed.";

mod given_finished_entries {
    use super::*;

    mod when_several_are_deleted_in_one_command {
        use super::*;

        fn act() -> (Env, Value) {
            let env = with_entries(3);
            finish(&env, &["e1", "e2", "e3"]);
            let deleted = env.write(&["entry", "delete", "e1", "e3", "--reason", REASON]);
            (env, deleted)
        }

        #[test]
        fn then_each_is_deleted_and_the_others_stay() {
            assert_eq!(deleted_in(&act().0.data), ["e1", "e3"]);
        }

        #[test]
        fn then_the_output_lists_each_deleted_entry() {
            let (_, deleted) = act();
            assert_eq!(ids(&deleted["data"]["entries"]), ["e1", "e3"]);
        }

        #[test]
        fn then_each_ones_history_keeps_the_reason() {
            let (env, _) = act();
            let reasons: Vec<Value> = ["e1", "e3"]
                .iter()
                .map(|id| {
                    let history = env.json(&["entry", "history", id]);
                    history["data"]["versions"]
                        .as_array()
                        .unwrap()
                        .last()
                        .unwrap()["reason"]
                        .clone()
                })
                .collect();
            assert_eq!(reasons, [json!(REASON), json!(REASON)]);
        }

        #[test]
        fn then_each_counts_as_one_write_as_it_does_where_it_replays() {
            let env = with_entries(3);
            finish(&env, &["e1", "e2", "e3"]);
            let before = write_count(&env.data);

            env.write(&["entry", "delete", "e1", "e3", "--reason", REASON]);

            assert_eq!(write_count(&env.data) - before, 2);
        }
    }

    #[test]
    fn when_one_is_deleted_then_the_output_is_the_one_entry() {
        let env = with_entries(1);
        finish(&env, &["e1"]);

        let deleted = env.write(&["entry", "delete", "e1", "--reason", REASON]);

        assert_eq!(deleted["data"]["entry"]["id"], "e1");
    }

    #[test]
    fn when_one_is_named_twice_then_the_command_is_refused() {
        let env = with_entries(2);
        finish(&env, &["e1", "e2"]);

        let refused = refused(&env, &["e1", "e2", "e1"]);

        assert_eq!(
            (&refused["error"]["code"], deleted_in(&env.data).len()),
            (&json!("INVALID_INPUT"), 0)
        );
    }
}

mod given_entries_that_cant_all_go {
    use super::*;

    /// e1 finished; e2 unfinished; e3 finished with a live child, e4, left
    /// out of the command; e9 doesn't exist.
    fn setup() -> Env {
        let env = with_entries(4);
        env.write(&["entry", "link", "e4", "--part-of", "e3"]);
        finish(&env, &["e1", "e4", "e3"]);
        env
    }

    mod when_they_are_deleted_in_one_command {
        use super::*;

        const NAMED: [&str; 4] = ["e1", "e2", "e3", "e9"];

        fn act() -> (Env, Value) {
            let env = setup();
            let refused = refused(&env, &NAMED);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_with_its_own_code() {
            assert_eq!(act().1["error"]["code"], "ENTRIES_NOT_DELETABLE");
        }

        #[test]
        fn then_none_is_deleted() {
            assert!(deleted_in(&act().0.data).is_empty());
        }

        #[test]
        fn then_the_details_list_each_that_cant_go_with_why() {
            let (_, refused) = act();
            let listed: Vec<(Value, Value)> = refused["error"]["details"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| (item["entry"].clone(), item["code"].clone()))
                .collect();
            assert_eq!(
                listed,
                [
                    (json!("e2"), json!("ENTRY_UNFINISHED")),
                    (json!("e3"), json!("ENTRY_HAS_CHILDREN")),
                    (json!("e9"), json!("ENTRY_NOT_FOUND")),
                ]
            );
        }

        #[test]
        fn then_the_text_gives_each_that_cant_go_a_line_of_its_own() {
            let env = setup();
            let run = delete(&env, &NAMED);
            let lines: Vec<bool> = ["e2", "e3", "e9"]
                .iter()
                .map(|id| {
                    let start = format!("  {id}: ");
                    run.stderr.lines().any(|line| line.starts_with(&start))
                })
                .collect();
            assert_eq!(lines, [true, true, true], "{}", run.stderr);
        }
    }

    #[test]
    fn when_the_ones_that_can_go_are_deleted_then_they_go() {
        let env = setup();

        delete(&env, &["e1", "e3", "e4"]);

        assert_eq!(deleted_in(&env.data), ["e1", "e3", "e4"]);
    }
}

mod given_a_finished_parent_whose_child_cant_go {
    use super::*;

    /// The entries the refusal of deleting `named` lists, each with its code.
    fn listed(env: &Env, named: &[&str]) -> Vec<(Value, Value)> {
        refused(env, named)["error"]["details"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| (item["entry"].clone(), item["code"].clone()))
            .collect()
    }

    /// A child can't go while an unfinished entry is blocked by it. It can't
    /// be unfinished itself, as its parent couldn't have finished.
    #[test]
    fn when_both_are_deleted_then_the_refusal_lists_both() {
        let env = with_entries(3);
        env.write(&["entry", "link", "e2", "--part-of", "e1"]);
        env.write(&["entry", "link", "e3", "--blocked-by", "e2"]);
        finish(&env, &["e2", "e1"]);

        let listed = listed(&env, &["e1", "e2"]);

        assert_eq!(
            listed,
            [
                (json!("e1"), json!("ENTRY_HAS_CHILDREN")),
                (json!("e2"), json!("ENTRY_HAS_DEPENDENTS")),
            ]
        );
    }

    #[test]
    fn when_its_own_parent_is_deleted_too_then_the_refusal_lists_all_three() {
        let env = with_entries(4);
        env.write(&["entry", "link", "e4", "--blocked-by", "e3"]);
        family(&env);

        let listed = listed(&env, &["e1", "e2", "e3"]);

        assert_eq!(
            listed,
            [
                (json!("e1"), json!("ENTRY_HAS_CHILDREN")),
                (json!("e2"), json!("ENTRY_HAS_CHILDREN")),
                (json!("e3"), json!("ENTRY_HAS_DEPENDENTS")),
            ]
        );
    }
}

mod given_a_parent_a_child_and_a_grandchild_finished {
    use super::*;

    fn setup() -> Env {
        let env = with_entries(3);
        family(&env);
        env
    }

    #[test]
    fn when_they_are_deleted_in_any_order_then_all_go() {
        let left: Vec<usize> = [["e1", "e2", "e3"], ["e2", "e1", "e3"], ["e3", "e2", "e1"]]
            .iter()
            .map(|order| {
                let env = setup();
                delete(&env, order);
                3 - deleted_in(&env.data).len()
            })
            .collect();

        assert_eq!(left, [0, 0, 0]);
    }
}

mod given_an_entry_and_the_entry_it_blocks_finished {
    use super::*;

    #[test]
    fn when_they_are_deleted_in_any_order_then_both_go() {
        let deleted: Vec<usize> = [["e1", "e2"], ["e2", "e1"]]
            .iter()
            .map(|order| {
                let env = with_entries(2);
                env.write(&["entry", "link", "e2", "--blocked-by", "e1"]);
                finish(&env, &["e1", "e2"]);
                delete(&env, order);
                deleted_in(&env.data).len()
            })
            .collect();

        assert_eq!(deleted, [2, 2]);
    }
}

mod given_a_connected_machine {
    use super::*;

    mod when_a_parent_and_its_children_are_deleted_in_one_command {
        use super::*;

        /// The machine, its ID, every operation it recorded, and how many
        /// of them the delete recorded.
        fn act() -> (SyncService, Env, String, Vec<Relayed>, usize) {
            let service = SyncService::start();
            let (uid, token) = service.add_machine("mac");
            let env = with_entries(3);
            family(&env);
            env.ok(&[
                "sync",
                "connect",
                &service.url(),
                "--token",
                &token,
                "--share-workspaces",
            ]);
            let before = recorded_operations(&env).len();
            let run = delete(&env, &["e1", "e2", "e3"]);
            assert_eq!(run.code, 0, "{}", run.stderr);
            let operations = recorded_operations(&env);
            let made = operations.len() - before;
            (service, env, uid, operations, made)
        }

        /// The deletes' operations alone.
        fn deletes() -> Vec<Envelope> {
            let (_service, _env, _, operations, made) = act();
            operations[operations.len() - made..]
                .iter()
                .map(|relayed| relayed.envelope.clone())
                .collect()
        }

        #[test]
        fn then_each_is_sent_as_an_entry_delete() {
            let kinds: Vec<String> = deletes()
                .iter()
                .map(|envelope| envelope.operation.kind().to_owned())
                .collect();
            assert_eq!(kinds, ["entry.delete"; 3]);
        }

        /// The body release 0.8.0 reads, pinned whole: one more field would
        /// be one it doesn't know.
        #[test]
        fn then_each_operation_is_the_one_of_a_single_delete() {
            let shapes: Vec<Vec<String>> = deletes()
                .iter()
                .map(|envelope| {
                    let sent = serde_json::to_value(envelope).unwrap();
                    sent["body"].as_object().unwrap().keys().cloned().collect()
                })
                .collect();
            let single = [
                "carry_out",
                "effects",
                "entry",
                "expect",
                "new",
                "reason",
                "session",
                "v",
                "writer",
            ];
            assert_eq!(shapes, [single; 3]);
        }

        #[test]
        fn then_a_child_is_sent_before_its_parent() {
            let sent: Vec<String> = deletes()
                .iter()
                .map(|envelope| match &envelope.operation {
                    Operation::EntryDelete(body) => serde_json::to_value(&body.args.entry).unwrap()
                        ["was"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                    _ => panic!("not a delete"),
                })
                .collect();
            assert_eq!(sent, ["e3", "e2", "e1"]);
        }

        #[test]
        fn then_each_version_records_its_own_operation() {
            let (_service, env, _, operations, made) = act();
            let sent: Vec<String> = operations[operations.len() - made..]
                .iter()
                .map(|relayed| relayed.envelope.op.clone())
                .collect();
            let conn = open(&env.data);
            let written: Vec<String> = conn
                .prepare("SELECT op FROM entry_versions ORDER BY id DESC LIMIT 3")
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert_eq!(written.into_iter().rev().collect::<Vec<_>>(), sent);
        }

        #[test]
        fn then_another_machines_copy_deletes_each() {
            let (_service, _env, uid, operations, _) = act();
            let other = machine_with_copy(&operations);
            assert_eq!(
                deleted_in(&copies::copy_dir(&other.data, &uid)),
                ["e1", "e2", "e3"]
            );
        }

        #[test]
        fn then_another_machines_copy_counts_the_same_writes() {
            let (_service, env, uid, operations, _) = act();
            let other = machine_with_copy(&operations);
            assert_eq!(
                write_count(&copies::copy_dir(&other.data, &uid)),
                write_count(&env.data)
            );
        }
    }
}

mod given_a_pending_instruction {
    use super::*;

    /// e1 and e2 finished, then an `every:1` instruction pending.
    fn setup() -> (Env, String) {
        let env = with_entries(2);
        finish(&env, &["e1", "e2"]);
        let added = env.write(&[
            "instructions",
            "add",
            "Say what you did.",
            "--layer",
            "workspace",
            "--cadence",
            "every:1",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        env.ok(&["--session", "s1", "log", "add", "One more write."]);
        (env, id)
    }

    #[test]
    fn when_several_are_deleted_then_the_command_is_refused() {
        let (env, _) = setup();
        assert_eq!(
            refused(&env, &["e1", "e2"])["error"]["code"],
            "INSTRUCTIONS_PENDING"
        );
    }

    #[test]
    fn when_several_are_deleted_carrying_it_out_then_they_go() {
        let (env, id) = setup();

        env.write(&[
            "--for", &id, "entry", "delete", "e1", "e2", "--reason", REASON,
        ]);

        assert_eq!(deleted_in(&env.data), ["e1", "e2"]);
    }
}

mod given_an_instruction_due_every_2_writes {
    use super::*;

    const TAKE_STOCK: &str = "Take stock.";

    mod when_two_entries_are_deleted_in_one_command {
        use super::*;

        fn act() -> (Env, Value) {
            let env = with_entries(2);
            finish(&env, &["e1", "e2"]);
            env.write(&[
                "instructions",
                "add",
                TAKE_STOCK,
                "--layer",
                "workspace",
                "--cadence",
                "every:2",
            ]);
            let deleted = env.write(&["entry", "delete", "e1", "e2", "--reason", REASON]);
            (env, deleted)
        }

        #[test]
        fn then_the_delete_brings_none_due() {
            assert!(support::instruction_texts(&act().1).is_empty());
        }

        #[test]
        fn then_the_next_write_makes_it_pending() {
            let (env, _) = act();

            env.write(&["log", "add", "Tidied up."]);

            let pending = env.json(&["--session", "s1", "instructions", "pending"]);
            let texts: Vec<&Value> = pending["data"]["pending_instructions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|pending| &pending["text"])
                .collect();
            assert_eq!(texts, [TAKE_STOCK]);
        }
    }
}

mod given_more_finished_entries_than_the_writes_a_context_check_allows {
    use super::*;

    /// 30 finished entries, in a session just checked.
    fn setup() -> (Env, Vec<String>) {
        let env = with_entries(1);
        let names = support::finished_entries(&env, "s1", 30);
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        (env, names)
    }

    #[test]
    fn when_they_are_deleted_in_one_command_then_the_next_write_isnt_held() {
        let (env, names) = setup();
        delete(&env, &names.iter().map(String::as_str).collect::<Vec<_>>());

        let next = env.run(&["--session", "s1", "log", "add", "Tidied up."]);

        assert_eq!(next.code, 0, "{}", next.stderr);
    }
}

mod given_entries_finished_at_different_times {
    use super::*;

    const DAY: i64 = 86_400;

    /// e1 finished a minute under 7 days ago, e2 a minute over; e3
    /// unfinished.
    fn setup() -> Env {
        let env = with_entries(3);
        finish(&env, &["e1", "e2"]);
        finished_ago(&env, "e1", 7 * DAY - 60);
        finished_ago(&env, "e2", 7 * DAY + 60);
        env
    }

    #[test]
    fn when_those_finished_for_7_days_are_listed_then_only_the_older_is() {
        let listed = setup().json(&["entry", "list", "--finished-for", "7d"]);
        assert_eq!(ids(&listed["data"]["entries"]), ["e2"]);
    }

    #[test]
    fn when_an_old_one_was_reopened_and_finished_again_then_its_latest_finish_counts() {
        let env = setup();
        env.write(&[
            "entry",
            "reopen",
            "e2",
            "--reason",
            "More to do.",
            "--next-step",
            "Do it.",
            "--next-by",
            "agent",
        ]);
        env.write(&["entry", "status", "e2", "doing"]);
        finish(&env, &["e2"]);

        let listed = env.json(&["entry", "list", "--finished-for", "7d"]);

        assert!(ids(&listed["data"]["entries"]).is_empty());
    }

    #[test]
    fn when_the_duration_isnt_one_then_the_list_is_refused() {
        let refused = setup().json(&["entry", "list", "--finished-for", "a week"]);
        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_duration_reaches_back_before_any_date_then_the_list_is_refused() {
        let refused = setup().json(&["entry", "list", "--finished-for", "99999999d"]);
        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }
}

/// An environment whose session s1 holds e1 to e`count`, unfinished.
fn with_entries(count: usize) -> Env {
    let env = Env::with_session();
    for number in 1..=count {
        env.write(&[
            "entry",
            "add",
            &format!("Entry {number}"),
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
    }
    env
}

/// Finishes each of `ids`.
fn finish(env: &Env, ids: &[&str]) {
    for id in ids {
        env.write(&["entry", "status", id, "done"]);
    }
}

/// Makes e3 part of e2 and e2 part of e1, then finishes each.
fn family(env: &Env) {
    env.write(&["entry", "link", "e2", "--part-of", "e1"]);
    env.write(&["entry", "link", "e3", "--part-of", "e2"]);
    finish(env, &["e3", "e2", "e1"]);
}

/// Runs `entry delete` on `ids` in s1.
fn delete(env: &Env, ids: &[&str]) -> Run {
    let mut args = vec!["--session", "s1", "entry", "delete"];
    args.extend_from_slice(ids);
    args.extend(["--reason", REASON]);
    env.run(&args)
}

/// [`delete`]'s envelope, which must be a refusal.
fn refused(env: &Env, ids: &[&str]) -> Value {
    let mut args = vec!["--session", "s1", "entry", "delete"];
    args.extend_from_slice(ids);
    args.extend(["--reason", REASON]);
    let refused = env.json(&args);
    assert_eq!(refused["ok"], false, "{refused}");
    refused
}

fn ids(entries: &Value) -> Vec<String> {
    entries
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

fn open(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap()
}

/// The deleted entries of the database in `dir`, by number.
fn deleted_in(dir: &Path) -> Vec<String> {
    open(dir)
        .prepare("SELECT 'e' || number FROM entries WHERE deleted_at IS NOT NULL ORDER BY number")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// How many writes the database in `dir` counted in s1.
fn write_count(dir: &Path) -> i64 {
    open(dir)
        .query_row(
            "SELECT write_count FROM sessions WHERE name = 's1'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// Makes `id`'s latest version `seconds` old.
fn finished_ago(env: &Env, id: &str, seconds: i64) {
    open(&env.data)
        .execute(
            "UPDATE entry_versions
                SET written_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?2 || ' seconds')
              WHERE id = (SELECT MAX(v.id) FROM entry_versions v
                            JOIN entries e ON e.id = v.entry_id
                           WHERE 'e' || e.number = ?1)",
            rusqlite::params![id, format!("-{seconds}")],
        )
        .unwrap();
}
