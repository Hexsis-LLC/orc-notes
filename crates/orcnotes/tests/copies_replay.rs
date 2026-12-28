//! What a read-only copy holds of its writer's work, replayed one operation
//! at a time (sync-service FR-015, FR-021, FR-052, AC-046), through the built
//! CLI and the in-process sync service: the mac, with its workspace `repo`,
//! the session s1 and the entry e1; and the box, which reads the mac's work
//! in its copy of the mac with `--machine mac`.
//!
//! Each write is made on the mac, and what it left is read on the box.

mod support;

use orcnotes_core::sync::operation::Envelope;
use serde_json::{Value, json};
use std::path::PathBuf;
use support::Env;
use support::linked::{go_offline, go_online};
use support::sync_service::SyncService;

/// The mac's entry e1, which others wait on.
const PARSER: &str = "Ship the parser";

/// A time long before any test runs, to stand for a change written long
/// before the box received it.
const LONG_AGO: &str = "2020-01-01T00:00:00Z";

const STILL_RIGHT: &str = "Still waiting on the review.";

mod given_the_mac_parked_an_entry_until_e1_finishes {
    use super::*;

    /// The mac adds "Test the parser" and parks it until e1 finishes, and
    /// the box receives it. Returns the parked entry's ID.
    fn setup() -> (Machines, String) {
        let machines = Machines::synced();
        let entry = machines.add("Test the parser");
        machines.park(&entry);
        machines.sync();
        (machines, entry)
    }

    #[test]
    fn then_the_boxs_copy_holds_it_as_parked_until_e1_finishes() {
        let (machines, entry) = setup();

        let parked = machines.entry_on_the_box(&entry);

        assert_eq!(
            (&parked["wake_on"]["entry"], &parked["parked"]),
            (&json!("e1"), &json!(true))
        );
    }

    #[test]
    fn then_the_boxs_copy_holds_the_blocked_by_link_the_park_added() {
        let (machines, entry) = setup();

        assert_eq!(
            machines.entry_on_the_box(&entry)["blocked_by"],
            json!(["e1"])
        );
    }

    #[test]
    fn when_the_mac_drops_e1_then_the_boxs_copy_holds_the_park_as_ended() {
        let (machines, entry) = setup();

        machines.drop_e1();
        machines.sync();

        assert_eq!(machines.entry_on_the_box(&entry)["parked"], false);
    }

    #[test]
    fn when_the_mac_reopens_e1_after_dropping_it_then_the_boxs_copy_doesnt_park_it_again() {
        let (machines, entry) = setup();

        machines.drop_e1();
        machines.write(&[
            "entry",
            "reopen",
            "e1",
            "--reason",
            "Not shipped after all.",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]);
        machines.sync();

        assert_eq!(machines.entry_on_the_box(&entry)["parked"], false);
    }
}

/// Each new flag rides on its kind's next body version (agent-friction
/// NFR-003): the copy holds the declaration, the confirmation, and the kept
/// note as the mac made them.
mod given_the_mac_wrote_each_agent_friction_form {
    use super::*;

    #[test]
    fn when_it_declared_a_line_promises_nothing_then_the_boxs_copy_holds_it_so() {
        let machines = Machines::synced();

        machines.write(&["log", "add", "Read the logs.", "--no-promise"]);
        machines.sync();

        let lines = machines.on_the_box(&["log"])["log_lines"].clone();
        assert_eq!(
            (&lines[0]["text"], &lines[0]["no_promise"]),
            (&json!("Read the logs."), &json!(true))
        );
    }

    mod when_it_confirmed_e1s_next_step_after_three_lines {
        use super::*;

        /// Three lines naming e1 make it drift; the confirmation ends that.
        fn act() -> Machines {
            let machines = Machines::synced();
            for line in ["One.", "Two.", "Three."] {
                machines.write(&["log", "add", line, "--entry", "e1"]);
            }
            machines.sync();
            let drifting = machines.entry_on_the_box("e1")["drifting"].clone();
            assert_eq!(drifting, true, "e1 doesn't drift before it's confirmed");
            machines.confirm_e1();
            machines.sync();
            machines
        }

        #[test]
        fn then_the_boxs_copy_holds_the_confirmation_with_its_note() {
            let machines = act();

            let latest = machines.latest_version_on_the_box("e1");

            assert_eq!(
                (&latest["changed"], &latest["reason"]),
                (&json!(["next_step_confirmed"]), &json!(STILL_RIGHT))
            );
        }

        #[test]
        fn then_the_boxs_copy_keeps_the_next_step_as_it_was() {
            let machines = act();

            assert_eq!(
                machines.entry_on_the_box("e1")["next_step"],
                support::NEXT_STEP
            );
        }

        #[test]
        fn then_e1_no_longer_drifts_in_the_boxs_copy() {
            let machines = act();

            assert_eq!(machines.entry_on_the_box("e1")["drifting"], false);
        }
    }

    mod when_it_appended_to_a_body_keeping_the_human_note {
        use super::*;

        /// The mac's "Ask the user" waits on the human with a note, and the
        /// mac appends to its body with `--human-note-unchanged`. Returns the
        /// entry's ID.
        fn act() -> (Machines, String) {
            let machines = Machines::synced();
            let entry = machines.ask(&["--human-note", &support::noted("Please decide.")]);
            machines.write(&[
                "entry",
                "edit",
                &entry,
                "--append",
                "Asked again.",
                "--human-note-unchanged",
            ]);
            machines.sync();
            (machines, entry)
        }

        #[test]
        fn then_the_boxs_copy_holds_the_version_as_keeping_the_note() {
            let (machines, entry) = act();

            assert_eq!(
                machines.latest_version_on_the_box(&entry)["human_note_unchanged"],
                true
            );
        }

        #[test]
        fn then_the_boxs_copy_holds_the_appended_body() {
            let (machines, entry) = act();

            assert_eq!(
                machines.entry_on_the_box(&entry)["body"],
                "Waiting on the user.\n\nAsked again."
            );
        }

        #[test]
        fn then_the_boxs_copy_holds_the_note_the_mac_holds() {
            let (machines, entry) = act();

            assert_eq!(
                machines.note_on_the_box(&entry),
                machines.note_on_the_mac(&entry)
            );
        }
    }

    #[test]
    fn when_it_gave_the_printed_note_back_then_the_boxs_copy_holds_the_note_byte_for_byte() {
        let machines = Machines::synced();
        let note = support::noted("Pick a parser.").trim_end().to_owned();
        let first = machines.mac.root.path().join("first.md");
        std::fs::write(&first, &note).unwrap();
        let entry = machines.ask(&["--human-note-file", first.to_str().unwrap()]);
        // Printing the note ends it with a line break the note doesn't have.
        let kept = machines.mac.root.path().join("kept.md");
        let printed = machines.mac.ok(&["entry", "human-note", &entry]).stdout;
        std::fs::write(&kept, printed).unwrap();

        machines.write(&[
            "entry",
            "edit",
            &entry,
            "--append",
            "Asked again.",
            "--human-note-file",
            kept.to_str().unwrap(),
        ]);
        machines.sync();

        assert_eq!(machines.note_on_the_box(&entry), note);
    }
}

/// Releases to 0.11.0 settled a `next_step_stale` item, and a
/// `blocker_finished` one, as `still-current` with no note, which this
/// build takes from none of its own agents (agent-paper-cuts AC-006).
mod given_the_mac_on_0_11_0_settled_both_kinds_as_still_current_without_a_note {
    use super::*;

    /// The mac's c2 asks about e1's step, since e1 was edited, and says that
    /// "Test the parser"'s blocker finished. Its settle of both goes out as
    /// 0.11.0 recorded it, then a line, and the box receives them.
    fn setup() -> Machines {
        let machines = Machines::synced();
        let blocked = machines.add("Test the parser");
        let blocker = machines.add("Write the grammar");
        machines.write(&["entry", "link", &blocked, "--blocked-by", &blocker]);
        let why = ["--reason", "Written elsewhere."];
        machines.write(&[&["entry", "status", &blocker, "dropped"], &why[..]].concat());
        machines.write(&["entry", "edit", "e1", "--append", "More."]);
        let opened = machines.write(&["checkpoint", "run"]);
        let item = |kind: &str| {
            let items = opened["checkpoint"]["items"].as_array().unwrap();
            let found = items.iter().find(|item| item["kind"] == kind);
            found.unwrap()["id"].as_str().unwrap().to_owned()
        };
        let (stale, finished) = (item("next_step_stale"), item("blocker_finished"));
        go_offline(&machines.mac);
        let settle = ["checkpoint", "settle", &finished, "--outcome"];
        machines.write(&[&settle[..], &["still-current", "--note", "Held."]].concat());
        machines.mac.sql(&format!(
            "UPDATE sync_outbox
                SET envelope = json_set(envelope, '$.body.items', json('[\"{stale}\",\"{finished}\"]'),
                                        '$.body.note', NULL)
              WHERE kind = 'checkpoint.settle' AND id = (SELECT MAX(id) FROM sync_outbox)"
        ));
        let line = ["log", "add", "After the settle.", "--no-promise"];
        machines.write(&line);
        go_online(&machines.mac);
        machines.sync();
        machines
    }

    #[test]
    fn when_the_box_receives_it_then_its_copy_holds_both_as_settled_so() {
        let machines = setup();

        let shown = machines.on_the_box(&["checkpoint", "show", "c2", "--session", "s1"]);

        let items = shown["checkpoint"]["items"].as_array().unwrap();
        let settled: Vec<(&Value, &Value)> = items
            .iter()
            .filter(|item| item["outcome"] == "still-current")
            .map(|item| (&item["kind"], &item["note"]))
            .collect();
        assert_eq!(
            settled,
            vec![
                (&json!("next_step_stale"), &Value::Null),
                (&json!("blocker_finished"), &Value::Null)
            ]
        );
    }

    #[test]
    fn when_the_box_receives_it_then_its_copy_goes_on_after_it() {
        let machines = setup();

        let log = machines.on_the_box(&["log"]);

        assert!(log.to_string().contains("After the settle."), "{log}");
    }
}

/// A write without the new flag keeps its kind's body version before, which
/// a machine a version behind still reads.
mod given_the_mac_wrote_each_kind_without_its_new_flag {
    use super::*;

    /// A plain line naming e1, a new next step for it, and an edit of it.
    /// Returns the three operations.
    fn act() -> (Machines, [String; 3]) {
        let machines = Machines::synced();
        machines.write(&["log", "add", "Plain.", "--entry", "e1"]);
        let line = machines.last_op();
        machines.write(&[
            "entry",
            "next",
            "e1",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]);
        let step = machines.last_op();
        machines.write(&["entry", "edit", "e1", "--append", "More."]);
        let edit = machines.last_op();
        machines.sync();
        (machines, [line, step, edit])
    }

    #[test]
    fn then_each_is_written_at_the_body_version_before() {
        let (machines, ops) = act();

        assert_eq!(ops.map(|op| machines.body_version(&op)), [1, 2, 1]);
    }

    #[test]
    fn then_the_boxs_copy_holds_the_line_as_declaring_nothing() {
        let (machines, _) = act();

        let lines = machines.on_the_box(&["log"])["log_lines"].clone();

        assert_eq!(
            (&lines[0]["text"], &lines[0]["no_promise"]),
            (&json!("Plain."), &json!(false))
        );
    }

    #[test]
    fn then_the_boxs_copy_holds_the_new_next_step() {
        let (machines, _) = act();

        assert_eq!(machines.entry_on_the_box("e1")["next_step"], "Ship it.");
    }

    #[test]
    fn then_the_boxs_copy_holds_the_appended_body() {
        let (machines, _) = act();

        assert_eq!(machines.entry_on_the_box("e1")["body"], "More.");
    }
}

/// `entry.next` carries a park at body version 3 and a confirmation at 4: a
/// machine that reads neither stops there (sync-service FR-021).
mod given_a_next_step_at_a_body_version_the_box_doesnt_read {
    use super::*;

    /// The mac makes `write`, whose body the service then holds one version
    /// past what this build reads, and the box syncs. Returns the operation,
    /// its envelope as the mac wrote it, and what the box's sync said.
    fn act(write: fn(&Machines)) -> (Machines, String, String, Value) {
        let machines = Machines::synced();
        write(&machines);
        let op = machines.last_op();
        machines.mac.ok(&["sync", "now"]);
        let written = machines.envelope_at_the_service(&op);
        let unread = Envelope::from_json(&written)
            .unwrap()
            .operation
            .readable_body_version()
            + 1;
        machines.service.execute(&format!(
            "UPDATE operations SET envelope = json_set(envelope, '$.body.v', {unread})
              WHERE op = '{op}'"
        ));
        let synced = machines.bx.json(&["sync", "now"]);
        (machines, op, written, synced)
    }

    /// The box is updated: it reads the operation as the mac wrote it.
    fn update(machines: &Machines, op: &str, written: &str) {
        rusqlite::Connection::open(machines.service.database())
            .unwrap()
            .execute(
                "UPDATE operations SET envelope = ?2 WHERE op = ?1",
                [op, written],
            )
            .unwrap();
        machines.bx.ok(&["sync", "now"]);
    }

    /// A line first: with none since the step was given, there's nothing to
    /// confirm.
    fn confirm_e1(machines: &Machines) {
        machines.write(&["log", "add", "On the parser.", "--entry", "e1"]);
        machines.confirm_e1();
    }

    fn park_e1(machines: &Machines) {
        machines.write(&[
            "entry",
            "next",
            "e1",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
            "--revisit",
            "3d",
            "--reason",
            "Waits on the account.",
        ]);
    }

    #[test]
    fn when_a_park_arrives_then_the_boxs_sync_is_refused_as_sync_update_required() {
        let (_machines, _, _, synced) = act(park_e1);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }

    #[test]
    fn when_a_park_arrives_then_the_boxs_copy_doesnt_hold_it() {
        let (machines, ..) = act(park_e1);

        assert_eq!(machines.entry_on_the_box("e1")["parked"], false);
    }

    #[test]
    fn when_the_box_is_updated_after_a_park_then_its_copy_holds_it() {
        let (machines, op, written, _) = act(park_e1);

        update(&machines, &op, &written);

        assert_eq!(machines.entry_on_the_box("e1")["parked"], true);
    }

    #[test]
    fn when_a_confirmation_arrives_then_the_boxs_sync_is_refused_as_sync_update_required() {
        let (_machines, _, _, synced) = act(confirm_e1);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }

    #[test]
    fn when_a_confirmation_arrives_then_the_boxs_copy_doesnt_hold_it() {
        let (machines, ..) = act(confirm_e1);

        assert_eq!(
            machines.latest_version_on_the_box("e1")["changed"],
            json!(["created"])
        );
    }

    #[test]
    fn when_the_box_is_updated_after_a_confirmation_then_its_copy_holds_it() {
        let (machines, op, written, _) = act(confirm_e1);

        update(&machines, &op, &written);

        assert_eq!(
            machines.latest_version_on_the_box("e1")["changed"],
            json!(["next_step_confirmed"])
        );
    }
}

/// A session the reader's clock finds stale holds nothing up in a copy: the
/// mac judged that when it wrote (sync-service FR-020).
mod given_the_boxs_copy_holds_s1_idle_past_its_limit {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::synced();
        machines.write(&["workspace", "set", "--idle-after", "3d"]);
        machines.sync();
        machines
            .copy()
            .execute(
                "UPDATE sessions SET last_activity_at = ?1 WHERE name = 's1'",
                [LONG_AGO],
            )
            .unwrap();
        machines
    }

    #[test]
    fn when_the_box_lists_the_macs_sessions_then_s1_is_shown_stale_on_the_mac() {
        let machines = setup();

        let listed = machines.on_the_box(&["session", "list"])["sessions"].clone();

        assert_eq!(
            (
                &listed[0]["name"],
                &listed[0]["stale"],
                &listed[0]["machine"]["name"]
            ),
            (&json!("s1"), &json!(true), &json!("mac"))
        );
    }

    mod when_the_mac_starts_another_session {
        use super::*;

        /// Returns the machines and what the box's sync said.
        fn act() -> (Machines, Value) {
            let machines = setup();
            machines
                .mac
                .ok(&["session", "start", "s2", "--harness", "claude-code"]);
            machines.mac.ok(&["sync", "now"]);
            let synced = machines.bx.json(&["sync", "now"]);
            (machines, synced)
        }

        #[test]
        fn then_the_boxs_copy_doesnt_stop() {
            let (_machines, synced) = act();

            assert_eq!(synced["data"]["stopped"], json!([]), "{synced}");
        }

        #[test]
        fn then_the_boxs_copy_holds_it() {
            let (machines, _) = act();

            assert_eq!(machines.sessions_on_the_box(), ["s2", "s1"]);
        }
    }
}

#[test]
fn given_the_macs_session_in_a_harness_not_well_formed_when_the_box_syncs_then_its_copy_doesnt_hold_it()
 {
    let machines = Machines::synced();
    machines
        .mac
        .ok(&["session", "start", "s2", "--harness", "claude-code"]);
    let op = machines.last_op();
    machines.service.execute(&format!(
        "UPDATE operations
            SET envelope = replace(envelope, '\"claude-code\"', '\"Not A Harness\"')
          WHERE op = '{op}'"
    ));

    machines.bx.ok(&["sync", "now"]);

    assert_eq!(machines.sessions_on_the_box(), ["s1"]);
}

/// Replaying an operation must make the rows it recorded, no fewer and no
/// more (sync-service FR-020, issue #227): a copy where it doesn't stops,
/// and keeps none of what the replay made.
mod given_a_line_whose_replay_doesnt_make_the_rows_it_recorded {
    use super::*;

    /// How the box's copy comes to differ from what the line recorded.
    #[derive(Clone, Copy)]
    enum Divergence {
        /// The line's row has no global ID, so one row fewer is recorded.
        Fewer,
        /// The line makes a second one.
        More,
    }

    /// The mac logs a line the box's copy replays `divergence` of. Returns
    /// the machines and what the box's sync said.
    fn act(divergence: Divergence) -> (Machines, Value) {
        let machines = Machines::synced();
        machines
            .copy()
            .execute_batch(match divergence {
                Divergence::Fewer => "DROP TRIGGER log_lines_gid",
                Divergence::More => {
                    "CREATE TRIGGER log_lines_twice AFTER INSERT ON log_lines
                      WHEN NEW.text = 'Parsed the first file.'
                     BEGIN
                       INSERT INTO log_lines (session_id, text, written_at)
                       VALUES (NEW.session_id, 'An extra line.', NEW.written_at);
                     END;"
                }
            })
            .unwrap();
        machines.write(&["log", "add", "Parsed the first file."]);
        machines.mac.ok(&["sync", "now"]);
        let synced = machines.bx.json(&["sync", "now"]);
        (machines, synced)
    }

    /// How many log lines the box's copy holds.
    fn lines(machines: &Machines) -> i64 {
        machines
            .copy()
            .query_row("SELECT COUNT(*) FROM log_lines", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn when_it_makes_a_row_fewer_then_the_boxs_copy_stops_at_it() {
        let (machines, synced) = act(Divergence::Fewer);

        assert_eq!(
            synced["data"]["stopped"][0]["machine"], machines.mac_uid,
            "{synced}"
        );
    }

    #[test]
    fn when_it_makes_a_row_fewer_then_the_boxs_copy_holds_none_of_it() {
        let (machines, _) = act(Divergence::Fewer);

        assert_eq!(lines(&machines), 0);
    }

    #[test]
    fn when_it_makes_a_row_more_then_the_boxs_copy_stops_at_it() {
        let (machines, synced) = act(Divergence::More);

        assert_eq!(
            synced["data"]["stopped"][0]["machine"], machines.mac_uid,
            "{synced}"
        );
    }

    #[test]
    fn when_it_makes_a_row_more_then_the_boxs_copy_holds_none_of_it() {
        let (machines, _) = act(Divergence::More);

        assert_eq!(lines(&machines), 0);
    }
}

/// An operation already so in the copy, or one clearing a hold that's gone
/// there, applies as nothing (sync-service FR-020).
mod given_the_boxs_copy_already_differs_from_the_mac {
    use super::*;

    /// The mac sends what it wrote. Returns what the box's sync said.
    fn arrive(machines: &Machines) -> Value {
        machines.mac.ok(&["sync", "now"]);
        machines.bx.json(&["sync", "now"])
    }

    #[test]
    fn when_an_ack_arrives_whose_instruction_isnt_pending_there_then_the_copy_doesnt_stop() {
        let machines = Machines::synced();
        machines.write(&[
            "instructions",
            "add",
            "Read the parser notes.",
            "--layer",
            "workspace",
            "--cadence",
            "every:1",
        ]);
        machines.write(&["log", "add", "Read the grammar."]);
        machines.sync();
        let cleared = machines
            .copy()
            .execute("DELETE FROM pending_instructions", [])
            .unwrap();
        assert_ne!(cleared, 0, "nothing was pending in the copy");
        machines.mac.ack_pending("s1");

        let synced = arrive(&machines);

        assert_eq!(synced["data"]["stopped"], json!([]), "{synced}");
    }

    #[test]
    fn when_a_rename_arrives_that_is_already_so_there_then_the_copy_doesnt_stop() {
        let machines = Machines::synced();
        let title = "Parse every file";
        machines
            .copy()
            .execute("UPDATE entries SET title = ?1", [title])
            .unwrap();
        machines
            .copy()
            .execute(
                "UPDATE entry_versions SET snapshot = json_set(snapshot, '$.title', ?1)",
                [title],
            )
            .unwrap();
        machines.write(&["entry", "edit", "e1", "--title", title]);

        let synced = arrive(&machines);

        assert_eq!(synced["data"]["stopped"], json!([]), "{synced}");
    }
}

/// `--since` selects by when the service received a change, and shows when it
/// was written (sync-service FR-019, AC-018), so a change a machine wrote
/// offline long ago isn't missed.
mod given_the_mac_wrote_long_before_the_service_received_it {
    use super::*;

    /// The mac renames e1, logs a line, and starts s2, each written at
    /// [`LONG_AGO`], and the box receives them. Returns the time just before
    /// the service did.
    fn act() -> (Machines, String) {
        let machines = Machines::synced();
        let before = orcnotes_core::clock::system_now();
        std::thread::sleep(std::time::Duration::from_millis(20));
        machines.write(&["entry", "edit", "e1", "--title", "Parse every file"]);
        let rename = machines.last_op();
        machines.write(&["log", "add", "Parsed on the mac."]);
        let line = machines.last_op();
        machines
            .mac
            .ok(&["session", "start", "s2", "--harness", "claude-code"]);
        let start = machines.last_op();
        machines.mac.ok(&["sync", "now"]);
        for op in [rename, line, start] {
            machines.service.execute(&format!(
                "UPDATE operations
                    SET envelope = json_set(envelope, '$.written_at', '{LONG_AGO}')
                  WHERE op = '{op}'"
            ));
        }
        machines.bx.ok(&["sync", "now"]);
        (machines, before)
    }

    #[test]
    fn when_the_box_lists_the_changes_since_then_e1_is_listed_as_written_long_ago() {
        let (machines, before) = act();

        let listed = machines.on_the_box(&["changes", "--since", &before]);

        assert_eq!(
            (
                &listed["changes"][0]["id"],
                &listed["changes"][0]["written_at"]
            ),
            (&json!("e1"), &json!(LONG_AGO))
        );
    }

    #[test]
    fn when_the_box_lists_the_changes_since_then_s2s_start_is_listed() {
        let (machines, before) = act();

        let listed = machines.on_the_box(&["changes", "--since", &before]);

        assert_eq!(listed["session_events"][0]["session"], "s2", "{listed}");
    }

    #[test]
    fn when_the_box_lists_the_log_lines_since_then_the_line_is_listed_as_written_long_ago() {
        let (machines, before) = act();

        let listed = machines.on_the_box(&["log", "--since", &before]);

        assert_eq!(
            (
                &listed["log_lines"][0]["text"],
                &listed["log_lines"][0]["written_at"]
            ),
            (&json!("Parsed on the mac."), &json!(LONG_AGO))
        );
    }
}

/// What the mac wrote while paused reaches the service in one batch, which it
/// stamps with one time.
#[test]
#[ignore = "red, as on main: a copy can't tell the operations of one batch apart by time received; see #330"]
fn given_the_mac_logged_a_line_after_e1s_version_2_while_paused_when_the_box_lists_lines_since_it_then_the_line_is_listed()
 {
    let machines = Machines::synced();
    let pause = ["sync", "disconnect", "--reason", "A pause."];
    machines.mac.ok(&pause);
    machines.write(&["entry", "edit", "e1", "--title", "Parse every file"]);
    machines.write(&["log", "add", "After version 2."]);
    let token = machines.service.new_token(&machines.mac_uid);
    connect(&machines.mac, &machines.service, &token);
    machines.sync();

    let listed = machines.on_the_box(&["log", "--since", "e1@2"]);

    assert_eq!(
        listed["log_lines"][0]["text"], "After version 2.",
        "{listed}"
    );
}

/// History on a connected machine reads as it did before sync shared any
/// workspace, whether or not its latest version reached the service yet.
#[test]
fn given_a_connected_machine_when_it_reads_an_entrys_history_then_the_text_is_what_0_6_0_prints() {
    let machines = Machines::synced();
    machines.write(&["entry", "edit", "e1", "--title", "Parse every file"]);
    machines.mac.sql(&format!(
        "UPDATE entry_versions SET written_at = '{LONG_AGO}'"
    ));
    let age = orcnotes_core::clock::age(LONG_AGO);

    let text = machines.mac.ok(&["entry", "history", "e1"]).stdout;

    assert_eq!(
        text.trim_end(),
        format!(
            "v1  {age}  by s1  created  (no reason recorded)\n\
             v2  {age}  by s1  retitled  (no reason recorded)"
        )
    );
}

/// A workspace the box received before copies (schema 6) still sits in its
/// own database: its writer's work goes into the copy all the same (review of
/// PR #209, M2).
#[test]
fn given_the_box_received_repo_before_copies_when_the_mac_writes_then_the_boxs_copy_holds_it() {
    let machines = Machines::synced();
    let gid: String = machines
        .copy()
        .query_row("SELECT gid FROM workspaces", [], |row| row.get(0))
        .unwrap();
    machines.bx.sql(&format!(
        "INSERT INTO workspaces (gid, name, created_at, received_at)
         VALUES ('{gid}', 'repo', 't', 't')"
    ));

    machines.write(&["log", "add", "After the box."]);
    machines.sync();

    let lines = machines.on_the_box(&["log"])["log_lines"].clone();
    assert_eq!(lines[0]["text"], "After the box.");
}

/// The box's copy of the pc is marked for a rebuild from the service's first
/// operation; the mac writes, and the box syncs, which rebuilds that copy
/// first and still applies what the mac wrote (review round 2 of PR #209, H2).
#[test]
fn given_the_boxs_copy_of_the_pc_to_rebuild_when_the_mac_writes_then_its_copy_of_the_mac_holds_it()
{
    let machines = Machines::synced();
    let (uid, token) = machines.service.add_machine("pc");
    let pc = Env::with_session();
    connect(&pc, &machines.service, &token);
    pc.ok(&["sync", "now"]);
    machines.bx.ok(&["sync", "now"]);
    let stopped = json!({
        "machine": uid,
        "seq": 1,
        "why": "rebuild it",
        "version": orcnotes::copies::REBUILD,
    });
    let copy = orcnotes::copies::copy_dir(&machines.bx.data, &uid);
    rusqlite::Connection::open(database(&copy))
        .unwrap()
        .execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
            [orcnotes::copies::STOPPED, &stopped.to_string()],
        )
        .unwrap();

    machines.write(&["log", "add", "Before the box rebuilds."]);
    machines.sync();

    let lines = machines.on_the_box(&["log"])["log_lines"].clone();
    assert_eq!(lines[0]["text"], "Before the box rebuilds.");
}

/// The mac refuses to copy from a workspace another machine sent it, and in
/// the box's copy of the mac every workspace is one (#372).
mod given_the_mac_made_a_workspace_from_another {
    use super::*;

    fn act() -> Machines {
        let machines = Machines::synced();
        let folder = machines.mac.root.path().join("second");
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        let init = ["init", "--from", "repo"];
        let run = machines.mac.run_with(&folder, &init, &[]);
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        machines.write(&["log", "add", "After the second."]);
        machines.sync();
        machines
    }

    #[test]
    fn when_the_box_syncs_then_its_copy_holds_both() {
        assert_eq!(
            act().texts("SELECT name FROM workspaces ORDER BY id"),
            ["repo", "second"]
        );
    }

    #[test]
    fn when_the_box_syncs_then_its_copy_holds_what_the_mac_wrote_after() {
        let lines = act().on_the_box(&["log"])["log_lines"].clone();
        assert_eq!(lines[0]["text"], "After the second.");
    }
}

/// An instruction for the mac alone applies in the mac's sessions and in none
/// of the box's (#374), under a harness of the mac or under them all.
mod given_the_mac_acted_on_an_instruction_only_it_follows {
    use super::*;

    const ON_THE_MAC: [&str; 4] = ["--layer", "machine", "--machine", "mac"];
    const ITS_CLAUDE: [&str; 6] = [
        "--layer",
        "harness",
        "--harness",
        "claude-code",
        "--machine",
        "mac",
    ];

    /// The mac names the instruction as `name_it` does, writes on, and the
    /// box receives both. Returns the instruction's ID too.
    fn act(scope: &[&str], name_it: fn(&Machines, &str)) -> (Machines, String) {
        let machines = Machines::synced();
        let add = ["instructions", "add", "Say where.", "--cadence", "start"];
        let added = machines.write(&[&add[..], scope].concat());
        let id = added["instruction"]["id"].as_str().unwrap().to_owned();
        name_it(&machines, &id);
        machines.write(&["log", "add", "After it."]);
        machines.sync();
        (machines, id)
    }

    fn assert_it_goes_on((machines, _): &(Machines, String)) {
        let lines = machines.on_the_box(&["log"])["log_lines"].clone();
        assert_eq!(lines[0]["text"], "After it.");
    }

    #[test]
    fn when_a_session_check_lacked_it_then_the_boxs_copy_holds_what_the_mac_wrote_after() {
        assert_it_goes_on(&act(&ON_THE_MAC, Machines::lacks));
    }

    #[test]
    fn when_a_session_check_lacked_it_then_the_boxs_copy_holds_the_answer() {
        let (machines, id) = act(&ON_THE_MAC, Machines::lacks);
        assert_eq!(machines.lacked_on_the_box(), [json!([id]).to_string()]);
    }

    #[test]
    fn when_a_session_check_lacked_its_claudes_then_the_boxs_copy_holds_what_the_mac_wrote_after() {
        assert_it_goes_on(&act(&ITS_CLAUDE, Machines::lacks));
    }

    #[test]
    fn when_a_retro_named_it_then_the_boxs_copy_holds_what_the_mac_wrote_after() {
        assert_it_goes_on(&act(&ON_THE_MAC, Machines::learns_from));
    }

    #[test]
    fn when_a_retro_named_it_then_the_boxs_copy_shows_it_in_the_retro() {
        let (machines, id) = act(&ON_THE_MAC, Machines::learns_from);
        assert_eq!(machines.learned_from_on_the_box(), json!([id]));
    }

    #[test]
    fn when_a_retro_named_its_claudes_then_the_boxs_copy_holds_what_the_mac_wrote_after() {
        assert_it_goes_on(&act(&ITS_CLAUDE, Machines::learns_from));
    }
}

/// The pc removed its instruction before the mac's last word on it reached
/// the service, and the mac, which hadn't heard, acted on it all the same.
mod given_the_mac_acted_on_an_instruction_the_pc_had_removed {
    use super::*;

    fn act(name_it: fn(&Machines, &str)) -> (Machines, String) {
        let machines = Machines::synced();
        let (_, token) = machines.service.add_machine("pc");
        let pc = Env::with_session();
        connect(&pc, &machines.service, &token);
        let added = pc.write(&[
            "instructions",
            "add",
            "Say why.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        let id = added["data"]["instruction"]["id"].as_str().unwrap();
        pc.ok(&["sync", "now"]);
        machines.sync();

        go_offline(&machines.mac);
        pc.write(&["instructions", "remove", id, "--reason", "Old."]);
        pc.ok(&["sync", "now"]);
        name_it(&machines, id);
        machines.write(&["log", "add", "After it."]);
        go_online(&machines.mac);
        machines.sync();
        (machines, id.to_owned())
    }

    fn assert_it_goes_on((machines, _): &(Machines, String)) {
        let lines = machines.on_the_box(&["log"])["log_lines"].clone();
        assert_eq!(lines[0]["text"], "After it.");
    }

    #[test]
    fn when_a_session_check_lacked_it_then_the_boxs_copy_holds_what_the_mac_wrote_after() {
        assert_it_goes_on(&act(Machines::lacks));
    }

    #[test]
    fn when_a_session_check_lacked_it_then_the_boxs_copy_holds_the_answer() {
        let (machines, id) = act(Machines::lacks);
        assert_eq!(machines.lacked_on_the_box(), [json!([id]).to_string()]);
    }

    #[test]
    fn when_a_session_check_lacked_it_then_nothing_is_pending_in_the_boxs_copy() {
        let (machines, _) = act(Machines::lacks);
        let pending = "SELECT i.text FROM pending_instructions p
                         JOIN instructions i ON i.id = p.instruction_id";
        assert_eq!(machines.texts(pending), Vec::<String>::new());
    }

    #[test]
    fn when_a_retro_named_it_then_the_boxs_copy_holds_what_the_mac_wrote_after() {
        assert_it_goes_on(&act(Machines::learns_from));
    }

    #[test]
    fn when_a_retro_named_it_then_the_boxs_copy_shows_it_in_the_retro() {
        let (machines, id) = act(Machines::learns_from);
        assert_eq!(machines.learned_from_on_the_box(), json!([id]));
    }
}

/// A full copy of a workspace can't carry a global instruction (#376).
mod given_the_mac_recorded_a_retro_on_a_global_instruction_before_the_box_connected {
    use super::*;

    /// The mac connects afresh, so it sends full copies of all it has.
    fn act() -> Machines {
        let mut machines = Machines::synced();
        let add = ["instructions", "add", "Say why.", "--cadence", "start"];
        let added = machines.write(&[&add[..], &["--layer", "global"]].concat());
        machines.learns_from(added["instruction"]["id"].as_str().unwrap());
        machines.service.remove(&machines.mac_uid);
        machines.mac.ok(&["sync", "status"]);
        let leave = ["sync", "disconnect", "--reason", "Removed from sync."];
        machines.mac.ok(&leave);
        let (uid, token) = machines.service.add_machine("mac");
        connect(&machines.mac, &machines.service, &token);
        machines.mac_uid = uid;
        machines.write(&["log", "add", "After it."]);
        machines.sync();
        machines
    }

    #[test]
    fn when_the_box_syncs_then_its_copy_holds_the_retro() {
        assert_eq!(act().texts("SELECT summary FROM retros"), ["It held."]);
    }

    #[test]
    fn when_the_box_syncs_then_its_copy_holds_what_the_mac_wrote_after() {
        let lines = act().on_the_box(&["log"])["log_lines"].clone();
        assert_eq!(lines[0]["text"], "After it.");
    }
}

struct Machines {
    service: SyncService,
    mac: Env,
    mac_uid: String,
    bx: Env,
}

impl Machines {
    /// The mac, with `repo`, s1 and e1, and the box, both caught up.
    fn synced() -> Machines {
        let service = SyncService::start();
        let (mac_uid, token) = service.add_machine("mac");
        let mac = Env::with_session();
        connect(&mac, &service, &token);
        let (_, token) = service.add_machine("box");
        let bx = Env::new();
        connect(&bx, &service, &token);
        let machines = Machines {
            service,
            mac,
            mac_uid,
            bx,
        };
        machines.add(PARSER);
        machines.sync();
        machines
    }

    /// The mac sends what it wrote, then the box receives it into its copy,
    /// which must not stop.
    fn sync(&self) {
        self.mac.ok(&["sync", "now"]);
        let synced = self.bx.json(&["sync", "now"]);
        assert_eq!(synced["data"]["stopped"], json!([]), "{synced}");
    }

    /// A write in s1 on the mac.
    fn write(&self, args: &[&str]) -> Value {
        let run = self
            .mac
            .run(&[&["--json", "--session", "s1"], args].concat());
        assert_eq!(run.code, 0, "{args:?}: {}{}", run.stdout, run.stderr);
        run.json()["data"].clone()
    }

    /// Adds an entry on the mac and returns its ID.
    fn add(&self, title: &str) -> String {
        let added = self.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        added["entry"]["id"].as_str().unwrap().to_owned()
    }

    /// Adds "Ask the user", which waits on the human, on the mac, with its
    /// human note given by `note`, and returns its ID.
    fn ask(&self, note: &[&str]) -> String {
        let add = [
            "entry",
            "add",
            "Ask the user",
            "--workflow",
            "work",
            "--status",
            "needs-human",
            "--body",
            "Waiting on the user.",
            "--next-step",
            "Pick one.",
            "--next-by",
            "human",
        ];
        let added = self.write(&[&add[..], note].concat());
        added["entry"]["id"].as_str().unwrap().to_owned()
    }

    /// Parks `entry` on the mac until e1 finishes.
    fn park(&self, entry: &str) {
        self.write(&[
            "entry",
            "next",
            entry,
            "--next-step",
            "Test it once the parser ships.",
            "--next-by",
            "agent",
            "--wake-on",
            "e1",
            "--reason",
            "Waits on the parser.",
        ]);
    }

    fn drop_e1(&self) {
        self.write(&[
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Shipped elsewhere.",
        ]);
    }

    /// s1 on the mac answers a context check that it no longer has
    /// `instruction`, and reads it again.
    fn lacks(&self, instruction: &str) {
        self.mac.ack_pending("s1");
        self.write(&["session", "check", "--missing", instruction]);
        self.mac.ack_pending("s1");
    }

    /// The instructions the context checks in the box's copy lacked.
    fn lacked_on_the_box(&self) -> Vec<String> {
        self.texts("SELECT details -> 'missing' FROM session_events WHERE kind = 'context_checked'")
    }

    /// s1 on the mac records a retro that names `instruction`.
    fn learns_from(&self, instruction: &str) {
        self.mac.ack_pending("s1");
        let retro = ["retro", "record", "--summary", "It held."];
        self.write(&[&retro[..], &["--instruction", instruction]].concat());
    }

    /// The instructions s1's one retro names on the box.
    fn learned_from_on_the_box(&self) -> Value {
        let listed = self.on_the_box(&["retro", "list", "--session", "s1"]);
        listed["retros"][0]["links"]["instructions"].clone()
    }

    /// The first column of what `sql` finds in the box's copy of the mac.
    fn texts(&self, sql: &str) -> Vec<String> {
        let copy = self.copy();
        let mut found = copy.prepare(sql).unwrap();
        let rows = found.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn confirm_e1(&self) {
        self.write(&[
            "entry",
            "next",
            "e1",
            "--still-current",
            "--note",
            STILL_RIGHT,
        ]);
    }

    /// The ID of the mac's latest operation.
    fn last_op(&self) -> String {
        rusqlite::Connection::open(database(&self.mac.data))
            .unwrap()
            .query_row(
                "SELECT op FROM sync_outbox ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn envelope_at_the_service(&self, op: &str) -> String {
        rusqlite::Connection::open(self.service.database())
            .unwrap()
            .query_row(
                "SELECT envelope FROM operations WHERE op = ?1",
                [op],
                |row| row.get(0),
            )
            .unwrap()
    }

    /// The body version the mac wrote `op` at.
    fn body_version(&self, op: &str) -> i64 {
        let envelope: Value = serde_json::from_str(&self.envelope_at_the_service(op)).unwrap();
        envelope["body"]["v"].as_i64().unwrap()
    }

    /// The box's copy of the mac.
    fn copy(&self) -> rusqlite::Connection {
        let copy = orcnotes::copies::copy_dir(&self.bx.data, &self.mac_uid);
        rusqlite::Connection::open(database(&copy)).unwrap()
    }

    fn run_on_the_box(&self, args: &[&str]) -> support::Run {
        let mut all = args.to_vec();
        all.extend(["--machine", "mac", "--workspace", "repo"]);
        let run = self.bx.run_with(&self.bx.outside(), &all, &[]);
        assert_eq!(run.code, 0, "{all:?}: {}{}", run.stdout, run.stderr);
        run
    }

    /// What a read of the mac's `repo` gives on the box.
    fn on_the_box(&self, args: &[&str]) -> Value {
        self.run_on_the_box(&[&["--json"], args].concat()).json()["data"].clone()
    }

    fn entry_on_the_box(&self, entry: &str) -> Value {
        self.on_the_box(&["entry", "show", entry])["entry"].clone()
    }

    fn latest_version_on_the_box(&self, entry: &str) -> Value {
        let history = self.on_the_box(&["entry", "history", entry]);
        history["versions"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone()
    }

    fn sessions_on_the_box(&self) -> Vec<String> {
        self.on_the_box(&["session", "list"])["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|session| session["name"].as_str().unwrap().to_owned())
            .collect()
    }

    fn note_on_the_box(&self, entry: &str) -> String {
        note(&self.on_the_box(&["entry", "human-note", entry]))
    }

    fn note_on_the_mac(&self, entry: &str) -> String {
        note(&self.mac.json(&["entry", "human-note", entry])["data"])
    }
}

/// The human note a read of it gives, as it's stored.
fn note(read: &Value) -> String {
    read["human_note"]
        .as_str()
        .unwrap_or_else(|| panic!("{read}"))
        .to_owned()
}

fn connect(env: &Env, service: &SyncService, token: &str) {
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        token,
        "--share-workspaces",
    ]);
}

fn database(folder: &std::path::Path) -> PathBuf {
    folder.join("orcnotes.db")
}
