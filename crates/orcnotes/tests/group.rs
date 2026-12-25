//! The parts of a shared workspace, worked out from this machine's database
//! and its read-only copies (sync-service FR-053, FR-056).

mod support;

use orcnotes::group::{Group, Groups};
use orcnotes::holders::{Holder, Holdings};
use orcnotes_core::reference::Target;
use orcnotes_core::sync::group::{self, Why};
use orcnotes_core::{Store, workspace};
use support::Env;
use support::sync_service::SyncService;

mod given_the_same_repository_on_two_machines {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let pc = connected(&service, "pc");
        (service, mac, pc)
    }

    #[test]
    fn then_the_workspace_is_in_no_group() {
        let (_service, _mac, pc) = setup();
        assert!(read(&pc).is_none());
    }

    mod when_the_pcs_part_is_linked_to_the_macs {
        use super::*;

        fn act() -> (SyncService, Env, Group) {
            let (service, _mac, pc) = setup();
            link(&pc);
            let group = read(&pc).unwrap();
            (service, pc, group)
        }

        #[test]
        fn then_this_machines_part_comes_first_and_the_other_is_read_from_its_copy() {
            let (_service, _pc, group) = act();
            let parts: Vec<_> = group
                .parts
                .iter()
                .map(|part| {
                    let name = part.machine.as_ref().unwrap().name.as_str();
                    (name, part.is_here())
                })
                .collect();
            assert_eq!(parts, [("pc", true), ("mac", false)]);
        }

        #[test]
        fn then_the_other_machines_part_says_how_old_it_is() {
            let (_service, _pc, group) = act();
            assert!(group.others().next().unwrap().data()["as_of"].is_string());
        }

        #[test]
        fn then_the_same_short_id_in_each_part_reads_that_parts_entry() {
            let (_service, _pc, group) = act();
            let titles: Vec<String> = group
                .parts
                .iter()
                .map(|part| {
                    part.read(|tx, _| {
                        Ok(tx.query_row("SELECT title FROM entries", [], |row| row.get(0))?)
                    })
                    .unwrap()
                })
                .collect();
            assert_eq!(titles, ["Ship pc's parser", "Ship mac's parser"]);
        }

        #[test]
        fn then_each_parts_reference_opens_its_own_entry() {
            let (_service, pc, group) = act();
            let opened: Vec<String> = group
                .parts
                .iter()
                .map(|part| {
                    let shown = pc.json(&["show", &part.reference(Target::Entry("e1".into()))]);
                    shown["data"]["entry"]["title"].as_str().unwrap().to_owned()
                })
                .collect();
            assert_eq!(opened, ["Ship pc's parser", "Ship mac's parser"]);
        }
    }

    #[test]
    fn when_the_other_machines_links_cannot_be_read_then_only_its_part_is_left_out() {
        let (_service, _mac, pc) = setup();
        link(&pc);
        break_copy(&pc);
        let group = read(&pc).unwrap();
        assert_eq!((group.parts.len(), group.not_here_yet), (1, 1));
    }
}

/// Makes the links in `env`'s only copy unreadable.
fn break_copy(env: &Env) {
    let held = Holdings::read(&env.data).unwrap();
    rusqlite::Connection::open(held.copies[0].dir.join("orcnotes.db"))
        .unwrap()
        .execute(
            "INSERT OR REPLACE INTO sync_state (key, value)
             SELECT 'group:' || gid, 'not JSON' FROM workspaces",
            [],
        )
        .unwrap();
}

/// A machine named `name`, connected to `service`, whose `repo` has one
/// entry, `e1`, written before it connected.
fn connected(service: &SyncService, name: &str) -> Env {
    let (_, token) = service.add_machine(name);
    let env = Env::with_session();
    let title = format!("Ship {name}'s parser");
    env.write(&[
        "entry",
        "add",
        &title,
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
    env
}

/// Links `env`'s own `repo` to the one its only copy holds.
fn link(env: &Env) {
    let held = Holdings::read(&env.data).unwrap();
    let other = held.copies[0]
        .open()
        .unwrap()
        .read(|tx| workspace::gid(tx, &workspace::find_by_name(tx, "repo")?))
        .unwrap()
        .unwrap();
    Store::open(&env.data)
        .unwrap()
        .write(|tx| {
            let gid = workspace::gid(tx, &workspace::find_by_name(tx, "repo")?)?.unwrap();
            let mut membership = group::read(tx, &gid)?;
            let why = Why {
                reason: "One project.",
                user_said: None,
                written_at: "2026-12-25T00:00:00Z",
            };
            membership.link(&[(other, "repo".to_owned())], why);
            group::write(tx, &gid, &membership)
        })
        .unwrap();
}

/// The group `env`'s own `repo` is in.
fn read(env: &Env) -> Option<Group> {
    let held = Holdings::read(&env.data).unwrap();
    Groups::read(&held)
        .unwrap()
        .of(&Holder::Here, "repo")
        .cloned()
}
