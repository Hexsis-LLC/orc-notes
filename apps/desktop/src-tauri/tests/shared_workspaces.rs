//! A shared (linked) workspace in the app (sync-service FR-042, AC-037):
//! the main views read it from this machine's own database, name the
//! machines it's shared with, and say which machine each session runs on,
//! and `sync_status` lists the sync conflicts this machine holds and each
//! workspace whose sync stopped, read-only.

mod support;

use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::sync::links;
use orcnotes_core::sync::operation::{
    BODY_VERSION, Body, ENVELOPE_VERSION, Envelope, Operation, Ref, SessionOnly, Writer,
};
use orcnotes_core::sync::scope::Machine as ScopeMachine;
use orcnotes_core::sync::settings::{Connection, Files, Machine, Service, Settings};
use orcnotes_core::sync::{conflicts, stopped};
use orcnotes_core::{Error, ErrorCode, Store, machine, session, workspace};
use orcnotes_desktop::commands;
use serde_json::{Value, json};
use support::{Seeded, seeded};

/// The mac's global ID, which first shared `ws`.
const MAC: &str = "0193a1b2-0000-7000-8000-0000000000aa";
/// This machine's, the PC's, which links it.
const PC: &str = "0193a1b2-0000-7000-8000-0000000000bb";
/// The box's, which links it too.
const BOX: &str = "0193a1b2-0000-7000-8000-0000000000cc";

mod given_a_workspace_the_mac_shares_with_this_machine_and_the_box {
    use super::*;

    fn card(seeded: &Seeded) -> Value {
        commands::workspaces(&seeded.state).unwrap()["workspaces"][0].clone()
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_card_names_the_machines_its_shared_with() {
        let seeded = shared();

        assert_eq!(names(&card(&seeded)["shared_with"]), ["mac", "box"]);
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_card_is_this_machines() {
        let seeded = shared();

        assert_eq!(card(&seeded)["read_only"], false);
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_places_hold_the_machines_that_share_it() {
        let seeded = shared();

        let shares: Vec<Value> = card(&seeded)["machines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|place| place["relation"] == "shared")
            .map(|place| place["machine"]["name"].clone())
            .collect();

        assert_eq!(shares, [json!("box"), json!("mac")]);
    }

    #[test]
    fn when_it_is_read_then_it_names_the_machines_its_shared_with() {
        let seeded = shared();

        let read = commands::workspace(&seeded.state, None, "ws").unwrap();

        assert_eq!(names(&read["shared_with"]), ["mac", "box"]);
    }

    #[test]
    fn when_it_is_read_then_it_names_this_machine_as_the_one_that_holds_it() {
        let seeded = shared();

        let read = commands::workspace(&seeded.state, None, "ws").unwrap();

        assert_eq!(read["machine"], json!({"id": PC, "name": "pc"}));
    }

    #[test]
    fn when_it_is_read_then_no_read_only_copy_holds_it() {
        let seeded = shared();

        let read = commands::owned(
            &seeded.state,
            None,
            commands::workspace(&seeded.state, None, "ws"),
        )
        .unwrap();

        assert_eq!(read.get("held_on"), None);
    }

    #[test]
    fn when_it_is_read_then_the_macs_session_carries_the_mac() {
        let seeded = shared();

        let read = commands::owned(
            &seeded.state,
            None,
            commands::workspace(&seeded.state, None, "ws"),
        )
        .unwrap();

        assert_eq!(session_named(&read, "m1")["machine"]["name"], "mac");
    }

    #[test]
    fn when_the_macs_sessions_overview_is_read_then_it_has_the_instructions_that_apply_on_the_mac()
    {
        let seeded = shared();
        for (machine, text) in [(MAC, "Only on the mac."), (PC, "Only on the pc.")] {
            write(&seeded, |tx| {
                instruction::add_scoped(
                    tx,
                    Layer::Machine,
                    None,
                    Some(machine),
                    None,
                    Cadence::Start,
                    text,
                    None,
                )
            });
        }

        let read = commands::session_overview(&seeded.state, None, "ws", "m1").unwrap();

        let texts: Vec<&str> = read["instructions"]["machine"]
            .as_array()
            .unwrap()
            .iter()
            .map(|instruction| instruction["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts, ["Only on the mac."]);
    }

    mod when_a_versions_operation_waits_for_the_services_order {
        use super::*;

        /// The activity feed's items for e1, whose second version waits.
        fn act() -> Vec<Value> {
            let seeded = shared();
            write(&seeded, |tx| {
                tx.execute_batch(
                    "UPDATE entry_versions SET op = 'waiting' WHERE entry_id = 1 AND version = 2;
                     INSERT INTO sync_applied (op, workspace, machine, kind, state, applied_at)
                     SELECT 'waiting', gid, 'pc', 'human_note.set', 'unconfirmed',
                            '2026-12-04T10:00:00.000Z' FROM workspaces;",
                )?;
                Ok(())
            });
            commands::activity(&seeded.state, None, "ws", None, None).unwrap()["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| item["entry"] == "e1")
                .cloned()
                .collect()
        }

        #[test]
        fn then_the_activity_feed_says_it_isnt_final() {
            let item = act().into_iter().find(|item| item["version"] == 2).unwrap();
            assert_eq!(item["final"], false);
        }

        #[test]
        fn then_the_activity_feed_says_the_version_before_it_is_final() {
            let item = act().into_iter().find(|item| item["version"] == 1).unwrap();
            assert_eq!(item["final"], true);
        }
    }
}

mod given_a_workspace_shared_under_this_machines_earlier_identity {
    use super::*;

    /// The PC first shared `ws` as an identity its fresh connect replaced,
    /// which the service no longer lists.
    fn setup() -> Seeded {
        let seeded = connected();
        write(&seeded, |tx| {
            links::add(tx, 1, "the-pc-before", true, None, AT, None)?;
            links::add(tx, 1, BOX, false, None, AT, None)?;
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES ('successor:the-pc-before', ?1)",
                [PC],
            )?;
            Ok(())
        });
        seeded
    }

    #[test]
    fn when_it_is_read_then_it_isnt_shared_with_this_machine_itself() {
        let seeded = setup();

        let read = commands::workspace(&seeded.state, None, "ws").unwrap();

        assert_eq!(names(&read["shared_with"]), ["box"]);
    }
}

mod given_a_workspace_no_other_machine_links {
    use super::*;

    #[test]
    fn when_it_is_read_then_it_is_shared_with_none() {
        let seeded = connected();

        let read = commands::workspace(&seeded.state, None, "ws").unwrap();

        assert_eq!(read["shared_with"], Value::Null);
    }
}

mod given_a_conflict_of_this_machines_session_and_one_of_the_macs {
    use super::*;

    fn act() -> Vec<Value> {
        let seeded = shared();
        write(&seeded, |tx| {
            raise(tx, 41, PC, "s1")?;
            raise(tx, 42, MAC, "m1")
        });
        commands::sync_status(&seeded.state).unwrap()["conflicts"]
            .as_array()
            .unwrap()
            .clone()
    }

    #[test]
    fn when_the_sync_status_is_read_then_it_lists_each_with_its_session() {
        let listed: Vec<(Value, Value)> = act()
            .iter()
            .map(|conflict| (conflict["id"].clone(), conflict["session"].clone()))
            .collect();

        assert_eq!(
            listed,
            [(json!("sc41"), json!("s1")), (json!("sc42"), json!("m1"))]
        );
    }

    #[test]
    fn when_the_sync_status_is_read_then_each_gives_its_refusal() {
        assert_eq!(act()[0]["message"], "e9 was deleted");
    }

    #[test]
    fn when_the_sync_status_is_read_then_each_says_which_machine_settles_it() {
        let settles: Vec<(Value, Value)> = act()
            .iter()
            .map(|conflict| (conflict["machine"].clone(), conflict["here"].clone()))
            .collect();

        assert_eq!(
            settles,
            [(json!("pc"), json!(true)), (json!("mac"), json!(false))]
        );
    }
}

mod given_a_shared_workspace_whose_sync_stopped {
    use super::*;

    fn act() -> Value {
        let seeded = shared();
        write(&seeded, |tx| {
            let gid = gid(tx)?;
            stopped::record(
                tx,
                &stopped::Stop {
                    workspace: gid,
                    seq: 88,
                    op: "op".to_owned(),
                    why: "a row it names is gone".to_owned(),
                    at: AT.to_owned(),
                },
            )
        });
        commands::sync_status(&seeded.state).unwrap()["stopped_workspaces"][0].clone()
    }

    #[test]
    fn when_the_sync_status_is_read_then_it_names_the_workspace() {
        assert_eq!(act()["workspace"], "ws");
    }

    #[test]
    fn when_the_sync_status_is_read_then_it_says_why() {
        assert_eq!(act()["why"], "a row it names is gone");
    }

    #[test]
    fn when_the_sync_status_is_read_then_it_gives_the_command_that_rebuilds_it() {
        assert_eq!(
            act()["command"],
            "orcnotes sync rebuild ws --reason '<why>'"
        );
    }
}

/// When everything here happened.
const AT: &str = "2026-12-04T10:00:00.000Z";

/// The seeded data folder as the PC's, connected beside the mac and the box.
fn connected() -> Seeded {
    let seeded = seeded();
    let machine = |id: &str, name: &str, slot| Machine {
        id: id.to_owned(),
        name: name.to_owned(),
        slot,
        version: None,
    };
    Files::in_dir(seeded.dir.path())
        .write(&Settings {
            connection: Some(Connection {
                service: Service {
                    url: "https://sync.example".to_owned(),
                    id: "service".to_owned(),
                },
                machine: machine(PC, "pc", 2),
                machines: vec![
                    machine(MAC, "mac", 1),
                    machine(PC, "pc", 2),
                    machine(BOX, "box", 3),
                ],
                connected_at: AT.to_owned(),
                arrived_at: None,
                removed_at: None,
                machines_seq: None,
            }),
            last_disconnect: None,
        })
        .unwrap();
    // Connecting records which machine this database is.
    write(&seeded, |tx| {
        tx.execute(
            "INSERT OR REPLACE INTO sync_state (key, value)
             VALUES ('this_machine', ?1), ('this_machine_name', 'pc')",
            [PC],
        )?;
        Ok(())
    });
    seeded
}

/// [`connected`], with `ws` first shared by the mac and linked here and on
/// the box, and the mac's session m1 in it.
fn shared() -> Seeded {
    let seeded = connected();
    write(&seeded, |tx| {
        links::add(tx, 1, MAC, true, None, AT, None)?;
        links::add(tx, 1, PC, false, None, AT, None)?;
        links::add(tx, 1, BOX, false, None, AT, None)?;
        let mac = machine::remember(
            tx,
            &ScopeMachine {
                gid: MAC.to_owned(),
                name: "mac".to_owned(),
                slot: 1,
            },
        )?;
        let ws = workspace::list(tx)?.remove(0);
        let m1 = session::start(tx, &ws, "m1", "codex")?;
        tx.execute(
            "UPDATE sessions SET machine_id = ?1 WHERE id = ?2",
            [mac, m1.id],
        )?;
        Ok(())
    });
    seeded
}

/// Runs `change` in a write to the seeded database.
fn write<T>(
    seeded: &Seeded,
    change: impl FnOnce(&rusqlite::Connection) -> orcnotes_core::Result<T>,
) -> T {
    Store::open(seeded.dir.path())
        .unwrap()
        .write(change)
        .unwrap()
}

fn gid(conn: &rusqlite::Connection) -> orcnotes_core::Result<String> {
    Ok(conn.query_row("SELECT gid FROM workspaces", [], |row| row.get(0))?)
}

/// Logs the close of `session` by `writer` as the conflict `sc<seq>`.
fn raise(
    conn: &rusqlite::Connection,
    seq: i64,
    writer: &str,
    session: &str,
) -> orcnotes_core::Result<()> {
    let held: String = conn.query_row(
        "SELECT gid FROM sessions WHERE name = ?1",
        [session],
        |row| row.get(0),
    )?;
    let target = Ref {
        gid: held,
        was: session.to_owned(),
    };
    let envelope = Envelope {
        v: ENVELOPE_VERSION,
        op: orcnotes_core::sync::scope::new_gid(),
        machine: writer.to_owned(),
        machine_seq: seq,
        workspace: Some(gid(conn)?),
        schema: orcnotes_core::schema::SCHEMA_VERSION,
        written_by: orcnotes_core::VERSION.to_owned(),
        written_at: AT.to_owned(),
        base_seq: 0,
        operation: Operation::SessionClose(Body {
            scrubbed: None,
            v: BODY_VERSION,
            session: Some(target.clone()),
            carry_out: Vec::new(),
            args: SessionOnly { target },
            new: Default::default(),
            writer: Writer {
                name: writer.to_owned(),
                slot: 1,
                known: Vec::new(),
            },
            expect: Default::default(),
            effects: Default::default(),
        }),
    };
    let refused = Error::new(ErrorCode::EntryNotFound, "e9 was deleted");
    conflicts::raise(conn, &envelope, Some(seq), &refused, AT)
}

fn names(machines: &Value) -> Vec<&str> {
    machines
        .as_array()
        .unwrap()
        .iter()
        .map(|machine| machine["name"].as_str().unwrap())
        .collect()
}

fn session_named<'a>(read: &'a Value, name: &str) -> &'a Value {
    read["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|session| session["name"] == name)
        .unwrap()
}
