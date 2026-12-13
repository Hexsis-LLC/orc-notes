//! The `workspaces` command's location and machines (workspace-locations
//! FR-005): each card's location on this machine, and the machines it's on,
//! from this machine's database and the read-only copies of the others.

mod support;

use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use serde_json::{Value, json};
use support::sync_service::SyncService;
use tempfile::TempDir;

const REMOTE: &str = "github.com/acme/app";

mod given_a_machine_that_isnt_connected_with_a_named_workspace {
    use super::*;

    fn act() -> (TempDir, TempDir, Value) {
        let dir = tempfile::tempdir().unwrap();
        let (state, home) = support::state(dir.path());
        add_named(&state, "notes", "/Users/someone/notes");
        let cards = commands::workspaces(&state).unwrap();
        (dir, home, cards["workspaces"][0].clone())
    }

    #[test]
    fn then_its_location_is_its_folder() {
        let (_dir, _home, card) = act();
        assert_eq!(
            card["location"],
            json!({"path": "/Users/someone/notes", "kind": "folder"})
        );
    }

    #[test]
    fn then_it_is_on_this_machine_alone_with_no_machine_named() {
        let (_dir, _home, card) = act();
        assert_eq!(
            (
                card["machines"].as_array().unwrap().len(),
                &card["machines"][0]["machine"]["id"],
                &card["machines"][0]["this"],
            ),
            (1, &Value::Null, &Value::Bool(true))
        );
    }
}

mod given_a_connected_machine_and_another_machines_copy_for_the_same_remote {
    use super::*;

    /// The service, the folders, the card, and Omarchy's ID: Omarchy is on
    /// the service, so the connection lists it, and the sync worker isn't
    /// running, so only that list names it.
    fn act() -> (SyncService, TempDir, TempDir, Value, String) {
        let service = SyncService::start();
        let (omarchy, _) = service.add_machine("omarchy");
        let (_uid, token) = service.add_machine("mac");
        let dir = tempfile::tempdir().unwrap();
        let (state, home) = support::state(dir.path());
        commands::sync_connect(
            &state,
            &service.url(),
            &token,
            Vec::new(),
            Default::default(),
            Vec::new(),
            &[],
        )
        .unwrap();
        add_repository(state.dir(), "orc-notes", "/mac/orc-notes");
        let copy = orcnotes::copies::copy_dir(state.dir(), &omarchy);
        std::fs::create_dir_all(&copy).unwrap();
        add_repository(&copy, "app", "/home/someone/app");
        add_named_in(&copy, "unrelated", "/home/someone/unrelated");
        let cards = commands::workspaces(&state).unwrap();
        // This machine's card: the list holds the copy's cards too
        // (sync-service FR-030).
        let own = cards["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|card| card["read_only"] == false)
            .unwrap()
            .clone();
        (service, dir, home, own, omarchy)
    }

    #[test]
    fn then_this_machine_comes_first() {
        let (_service, _dir, _home, card, _) = act();
        assert_eq!(
            (&card["machines"][0]["this"], &card["machines"][0]["home"]),
            (&Value::Bool(true), &Value::Bool(true))
        );
    }

    #[test]
    fn then_the_other_machines_workspace_follows_with_its_location() {
        let (_service, _dir, _home, card, omarchy) = act();
        assert_eq!(
            (
                &card["machines"][1]["workspace"],
                &card["machines"][1]["location"]["path"],
                &card["machines"][1]["machine"]["id"],
            ),
            (&json!("app"), &json!("/home/someone/app"), &json!(omarchy))
        );
    }

    #[test]
    fn then_the_other_machine_is_named_as_the_service_listed_it() {
        let (_service, _dir, _home, card, _) = act();
        assert_eq!(card["machines"][1]["machine"]["name"], "omarchy");
    }

    #[test]
    fn then_a_workspace_for_no_remote_isnt_listed() {
        let (_service, _dir, _home, card, _) = act();
        assert_eq!(card["machines"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn given_another_machines_copy_being_rebuilt_when_the_cards_are_read_then_its_machine_isnt_listed()
{
    let service = SyncService::start();
    let (omarchy, _) = service.add_machine("omarchy");
    let (_uid, token) = service.add_machine("mac");
    let dir = tempfile::tempdir().unwrap();
    let (state, _home) = support::state(dir.path());
    commands::sync_connect(
        &state,
        &service.url(),
        &token,
        Vec::new(),
        Default::default(),
        Vec::new(),
        &[],
    )
    .unwrap();
    add_repository(state.dir(), "orc-notes", "/mac/orc-notes");
    let copy = orcnotes::copies::copy_dir(state.dir(), &omarchy);
    std::fs::create_dir_all(&copy).unwrap();
    add_repository(&copy, "app", "/home/someone/app");
    std::fs::write(copy.join(orcnotes::copies::REBUILDING), b"").unwrap();

    let cards = commands::workspaces(&state).unwrap();

    let own = cards["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["read_only"] == false)
        .unwrap();
    assert_eq!(own["machines"].as_array().unwrap().len(), 1, "{own}");
}

/// The owner's headline case ("where the workspace lives, on which
/// machines"): the other machine's copy filled the way sync fills it, by
/// applying that machine's own outbox, its `workspace.locate` included.
mod given_a_copy_filled_from_another_machines_outbox {
    use super::*;

    const A_ROOT: &str = "/home/someone/code/app";

    /// The service, the folders, and this machine's card for `orc-notes`.
    fn act() -> (SyncService, TempDir, TempDir, Value) {
        let service = SyncService::start();
        let (_uid, token) = service.add_machine("mac");
        let dir = tempfile::tempdir().unwrap();
        let (state, home) = support::state(dir.path());
        commands::sync_connect(
            &state,
            &service.url(),
            &token,
            Vec::new(),
            Default::default(),
            Vec::new(),
            &[],
        )
        .unwrap();
        add_repository(state.dir(), "orc-notes", "/mac/orc-notes");
        let this = orcnotes_core::sync::settings::Files::in_dir(state.dir())
            .read()
            .unwrap()
            .connection
            .unwrap()
            .machine
            .id;
        let ops = machine_a_outbox();
        orcnotes::copies::apply(state.dir(), &this, &ops).unwrap();
        let cards = commands::workspaces(&state).unwrap();
        // This machine's card: the list holds the copy's cards too
        // (sync-service FR-030).
        let own = cards["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|card| card["read_only"] == false)
            .unwrap()
            .clone();
        (service, dir, home, own)
    }

    #[test]
    fn then_the_other_machines_row_gives_its_checkout() {
        let (_service, _dir, _home, card) = act();
        assert_eq!(
            card["machines"][1]["location"],
            json!({"path": A_ROOT, "kind": "repository"})
        );
    }

    /// Machine A's outbox once it shared its workspace for `REMOTE`, at
    /// `A_ROOT`, as connecting records it: the workspace's snapshot and the
    /// location that follows it, numbered as the service would relay them.
    fn machine_a_outbox() -> Vec<orcnotes::copies::Relayed> {
        use orcnotes_core::sync::scope::{Machine, Writer};
        let a = tempfile::tempdir().unwrap();
        let mut store = orcnotes_core::Store::open(a.path()).unwrap();
        store
            .write(|tx| {
                let made = orcnotes_core::workspace::init(
                    tx,
                    &orcnotes_core::detect::Locator::Named("app".to_owned()),
                    None,
                    &orcnotes_core::workspace::InitSource::Empty,
                )?;
                tx.execute(
                    "UPDATE workspaces SET repo_root = ?2, remote_url = ?3 WHERE id = ?1",
                    rusqlite::params![made.id, A_ROOT, REMOTE],
                )?;
                Ok(())
            })
            .unwrap();
        let this = Machine {
            gid: "0193a1b2-0000-7000-8000-0000000000a1".to_owned(),
            name: "omarchy".to_owned(),
            slot: 2,
        };
        let writer = Writer {
            known: vec![this.clone()],
            service: None,
            this,
        };
        orcnotes_core::sync::snapshot::share_all(
            &mut store,
            "service",
            writer,
            None,
            &orcnotes_core::sync::outbox::Backlog::Keep,
        )
        .unwrap();
        let envelopes = store.read(orcnotes_core::sync::outbox::all).unwrap();
        assert!(
            envelopes
                .iter()
                .any(|envelope| envelope.operation.kind() == "workspace.locate"),
            "machine A records its location"
        );
        envelopes
            .into_iter()
            .enumerate()
            .map(|(index, envelope)| orcnotes::copies::Relayed {
                seq: index as i64 + 1,
                received_at: "2026-12-04T10:00:00.000Z".to_owned(),
                envelope,
            })
            .collect()
    }
}

// Utilities ----------------------------------------------------------------

/// Adds a workspace for `REMOTE` at the checkout `root` to the database in
/// `dir`, as `orcnotes init` in a repository leaves it.
fn add_repository(dir: &std::path::Path, name: &str, root: &str) {
    let store = orcnotes_core::Store::open(dir).unwrap();
    store
        .connection()
        .execute(
            "INSERT INTO workspaces (name, repo_root, created_at, remote_url)
             VALUES (?1, ?2, '2026-12-04T10:00:00.000Z', ?3)",
            rusqlite::params![name, root, REMOTE],
        )
        .unwrap();
}

/// Adds a named workspace with the folder `folder` to the state's database.
fn add_named(state: &AppState, name: &str, folder: &str) {
    add_named_in(state.dir(), name, folder);
}

/// Adds a named workspace with the folder `folder` to the database in `dir`.
fn add_named_in(dir: &std::path::Path, name: &str, folder: &str) {
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store
        .write(|tx| {
            let made = orcnotes_core::workspace::init(
                tx,
                &orcnotes_core::detect::Locator::Named(name.to_owned()),
                None,
                &orcnotes_core::workspace::InitSource::Empty,
            )?;
            orcnotes_core::workspace::record_folder(tx, &made, std::path::Path::new(folder))
        })
        .unwrap();
}
