//! A person's delete of a workspace in the app (workspace-delete FR-017,
//! AC-011): `workspace_delete_preview` reads what the delete would remove
//! through the read-only store, `workspace_delete` deletes through the core
//! once the typed name matches, in a read-write store opened for that one
//! write, and the sync worker sends the delete. `sync_connect` and
//! `sync_disconnect` refuse to drop an unsent delete unless the person
//! abandons it by name.

mod support;

use orcnotes_core::sync::settings::Files;
use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use orcnotes_sync_client::connection;
use serde_json::Value;
use std::time::{Duration, Instant};
use support::sync_service::SyncService;

fn code(result: Result<Value, orcnotes_desktop::error::CommandError>) -> String {
    result.unwrap_err().code
}

fn names(state: &AppState) -> Vec<String> {
    commands::workspaces(state).unwrap()["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["name"].as_str().unwrap().to_owned())
        .collect()
}

fn schema_version(dir: &std::path::Path) -> i64 {
    let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap()
}

/// The seeded workspace `ws`, as another machine's: received from it.
fn received(seeded: &support::Seeded) {
    let conn = rusqlite::Connection::open(seeded.dir.path().join("orcnotes.db")).unwrap();
    conn.execute(
        "UPDATE workspaces SET received_at = '2026-12-08T00:00:00.000Z', gid = 'gid-ws'
          WHERE name = 'ws'",
        [],
    )
    .unwrap();
}

/// The seeded data folder connected through the app to a running service,
/// sharing `ws` and this machine's own instructions as Settings › Sync
/// showed them, and the machine's ID on the service.
struct Connected {
    service: SyncService,
    uid: String,
    seeded: support::Seeded,
}

fn connected() -> Connected {
    let service = SyncService::start();
    let (uid, token) = service.add_machine("mac");
    let seeded = support::seeded();
    connect(&seeded.state, &service, &token, &[]).unwrap();
    Connected {
        service,
        uid,
        seeded,
    }
}

/// Connects `state` to `service` with `token`, sharing exactly what
/// connecting plans to, and abandoning `abandon`.
fn connect(
    state: &AppState,
    service: &SyncService,
    token: &str,
    abandon: &[String],
) -> Result<Value, orcnotes_desktop::error::CommandError> {
    let planned = connection::preview(&Files::in_dir(state.dir())).unwrap();
    commands::sync_connect(
        state,
        &service.url(),
        token,
        planned.workspaces,
        planned.machine,
        planned.renumbered,
        abandon,
    )
}

/// [`connected`], whose `ws` the app deleted, its delete unsent, and which
/// the service then removed, as the app learns from its stream.
fn removed_with_a_delete_unsent() -> Connected {
    let connected = connected();
    commands::workspace_delete(&connected.seeded.state, "ws", "ws").unwrap();
    connected.service.remove(&connected.uid);
    connection::mark_removed(&Files::in_dir(connected.seeded.state.dir())).unwrap();
    connected
}

mod given_a_workspace {
    use super::*;

    mod when_its_delete_is_previewed {
        use super::*;

        fn act() -> Value {
            let seeded = support::seeded();
            commands::workspace_delete_preview(&seeded.state, None, "ws").unwrap()
        }

        #[test]
        fn then_it_names_the_workspace() {
            assert_eq!(act()["workspace"], "ws");
        }

        #[test]
        fn then_it_counts_its_entries() {
            assert_eq!(act()["entries"], 3);
        }

        #[test]
        fn then_it_counts_its_unfinished_entries() {
            assert_eq!(act()["unfinished_entries"], 3);
        }

        #[test]
        fn then_it_says_a_workspace_never_shared_isnt_shared() {
            assert_eq!(act()["shared"], Value::Null);
        }
    }

    #[test]
    fn when_another_name_is_confirmed_then_it_is_refused_as_not_confirmed() {
        let seeded = support::seeded();
        let refused = commands::workspace_delete(&seeded.state, "ws", "wss");
        assert_eq!(code(refused), "DELETE_NOT_CONFIRMED");
    }

    #[test]
    fn when_another_name_is_confirmed_then_the_workspace_is_still_there() {
        let seeded = support::seeded();
        let _ = commands::workspace_delete(&seeded.state, "ws", "wss");
        assert_eq!(names(&seeded.state), vec!["ws".to_owned()]);
    }

    mod when_its_name_is_confirmed {
        use super::*;

        fn act() -> (support::Seeded, Value) {
            let seeded = support::seeded();
            let deleted = commands::workspace_delete(&seeded.state, "ws", "ws").unwrap();
            (seeded, deleted)
        }

        #[test]
        fn then_the_workspace_list_no_longer_holds_it() {
            let (seeded, _) = act();
            assert_eq!(names(&seeded.state), Vec::<String>::new());
        }

        #[test]
        fn then_the_record_of_deletions_names_it() {
            let (seeded, _) = act();
            let record = orcnotes_core::deletion::record(seeded.dir.path()).unwrap();
            assert_eq!(record[0].workspace, "ws");
        }

        #[test]
        fn then_it_says_the_workspace_it_deleted() {
            let (_, deleted) = act();
            assert_eq!(deleted["deleted"]["workspace"], "ws");
        }

        #[test]
        fn then_nothing_waits_to_be_erased_on_a_machine_that_never_connected() {
            let (_, deleted) = act();
            assert_eq!(deleted["erasing"], false);
        }
    }
}

mod given_a_workspace_deleted_in_the_app {
    use super::*;

    #[test]
    fn when_a_view_reads_it_then_it_is_refused_as_deleted() {
        let seeded = support::seeded();
        commands::workspace_delete(&seeded.state, "ws", "ws").unwrap();
        let refused = commands::workspace(&seeded.state, None, "ws");
        assert_eq!(code(refused), "WORKSPACE_DELETED");
    }

    // The app shows this message in the person's time zone by replacing
    // " on <the UTC date of deleted_at>" in it (apps/desktop/src/lib/api/
    // errors.ts, `inLocalTime`). If the core words the date another way,
    // change errors.ts with it, or a UTC date reaches people again.
    #[test]
    fn when_a_view_reads_it_then_the_message_names_the_utc_date_of_deleted_at() {
        let seeded = support::seeded();
        commands::workspace_delete(&seeded.state, "ws", "ws").unwrap();
        let error = commands::workspace(&seeded.state, None, "ws").unwrap_err();
        let at = error.details.as_ref().unwrap()["deleted_at"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            error.message.contains(&format!(" on {}.", &at[..10])),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_its_reference_is_resolved_then_it_is_refused_as_deleted() {
        let seeded = support::seeded();
        commands::workspace_delete(&seeded.state, "ws", "ws").unwrap();
        let refused = commands::resolve_reference(&seeded.state, "orcnotes://ws", None);
        assert_eq!(code(refused), "WORKSPACE_DELETED");
    }

    #[test]
    fn when_the_workspaces_are_read_then_the_deleted_names_it_on_this_machine() {
        let seeded = support::seeded();
        commands::workspace_delete(&seeded.state, "ws", "ws").unwrap();
        let listed = commands::workspaces(&seeded.state).unwrap();
        assert_eq!(
            (
                &listed["deleted"][0]["workspace"],
                &listed["deleted"][0]["machine"]
            ),
            (&serde_json::json!("ws"), &serde_json::Value::Null)
        );
    }

    #[test]
    fn when_the_workspaces_are_read_then_the_deleted_says_when() {
        let seeded = support::seeded();
        commands::workspace_delete(&seeded.state, "ws", "ws").unwrap();
        let listed = commands::workspaces(&seeded.state).unwrap();
        let record = orcnotes_core::deletion::record(seeded.dir.path()).unwrap();
        assert_eq!(
            listed["deleted"][0]["deleted_at"],
            serde_json::json!(record[0].deleted_at)
        );
    }

    #[test]
    fn when_a_view_reads_a_workspace_never_made_then_it_is_refused_as_not_found() {
        let seeded = support::seeded();
        commands::workspace_delete(&seeded.state, "ws", "ws").unwrap();
        let refused = commands::workspace(&seeded.state, None, "never-made");
        assert_eq!(code(refused), "WORKSPACE_NOT_FOUND");
    }
}

mod given_another_machines_workspace {
    use super::*;

    #[test]
    fn when_its_delete_is_previewed_then_it_is_refused_as_on_another_machine() {
        let seeded = support::seeded();
        received(&seeded);
        let refused = commands::workspace_delete_preview(&seeded.state, None, "ws");
        assert_eq!(code(refused), "WORKSPACE_ON_OTHER_MACHINE");
    }

    #[test]
    fn when_it_is_deleted_then_it_is_refused_as_on_another_machine() {
        let seeded = support::seeded();
        received(&seeded);
        let refused = commands::workspace_delete(&seeded.state, "ws", "ws");
        assert_eq!(code(refused), "WORKSPACE_ON_OTHER_MACHINE");
    }
}

mod given_a_database_at_an_older_schema {
    use super::*;

    #[test]
    fn when_a_workspace_is_deleted_then_it_is_refused_as_too_old() {
        let seeded = support::at_schema(7);
        let refused = commands::workspace_delete(&seeded.state, "ws", "ws");
        assert_eq!(code(refused), "DATABASE_TOO_OLD");
    }

    #[test]
    fn when_a_workspace_is_deleted_then_the_database_is_not_migrated() {
        let seeded = support::at_schema(7);
        let _ = commands::workspace_delete(&seeded.state, "ws", "ws");
        assert_eq!(schema_version(seeded.dir.path()), 7);
    }
}

/// The seeded data folder, as a newer Orc Notes left it: at the schema
/// after the app's.
fn at_a_newer_schema() -> support::Seeded {
    let seeded = support::seeded();
    let conn = rusqlite::Connection::open(seeded.dir.path().join("orcnotes.db")).unwrap();
    conn.pragma_update(
        None,
        "user_version",
        orcnotes_core::schema::SCHEMA_VERSION + 1,
    )
    .unwrap();
    conn.pragma_update(None, "wal_checkpoint", "TRUNCATE")
        .unwrap();
    drop(conn);
    seeded
}

mod given_a_database_at_a_newer_schema {
    use super::*;

    #[test]
    fn when_a_workspace_is_deleted_then_it_is_refused_as_too_new() {
        let seeded = at_a_newer_schema();
        let refused = commands::workspace_delete(&seeded.state, "ws", "ws");
        assert_eq!(code(refused), "DATABASE_TOO_NEW");
    }

    #[test]
    fn when_a_workspace_is_deleted_then_the_refusal_gives_the_apps_schema() {
        let seeded = at_a_newer_schema();
        let refused = commands::workspace_delete(&seeded.state, "ws", "ws").unwrap_err();
        assert_eq!(
            refused.details.unwrap()["app_schema_version"],
            orcnotes_core::schema::SCHEMA_VERSION
        );
    }

    #[test]
    fn when_a_workspace_is_deleted_then_the_database_is_unchanged() {
        let seeded = at_a_newer_schema();
        let path = seeded.dir.path().join("orcnotes.db");
        let before = std::fs::read(&path).unwrap();
        let _ = commands::workspace_delete(&seeded.state, "ws", "ws");
        assert!(std::fs::read(&path).unwrap() == before);
    }
}

mod given_a_shared_workspace_on_a_connected_machine {
    use super::*;

    #[test]
    fn when_its_delete_is_previewed_then_it_names_the_service_it_is_shared_with() {
        let connected = connected();
        let preview =
            commands::workspace_delete_preview(&connected.seeded.state, None, "ws").unwrap();
        assert_eq!(preview["shared"]["service"], connected.service.url());
    }

    #[test]
    fn when_it_is_deleted_then_it_says_the_delete_waits_to_be_erased() {
        let connected = connected();
        let deleted = commands::workspace_delete(&connected.seeded.state, "ws", "ws").unwrap();
        assert_eq!(deleted["erasing"], true);
    }

    #[test]
    fn when_it_is_deleted_with_the_worker_live_then_the_worker_sends_the_delete() {
        let connected = connected();
        let state = &connected.seeded.state;
        state.sync().spawn(state.dir(), || {});
        commands::workspace_delete(state, "ws", "ws").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let unsent = || {
            let store = orcnotes_core::Store::open(state.dir()).unwrap();
            orcnotes_core::sync::delete::unsent(store.connection()).unwrap()
        };
        while !unsent().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(unsent(), Vec::<String>::new());
    }

    #[test]
    fn when_the_service_removed_the_machine_then_its_preview_is_refused_as_removed() {
        let connected = connected();
        connection::mark_removed(&Files::in_dir(connected.seeded.state.dir())).unwrap();
        let refused = commands::workspace_delete_preview(&connected.seeded.state, None, "ws");
        assert_eq!(code(refused), "SYNC_MACHINE_REMOVED");
    }

    #[test]
    fn when_the_service_removed_the_machine_then_its_delete_is_refused_as_removed() {
        let connected = connected();
        connection::mark_removed(&Files::in_dir(connected.seeded.state.dir())).unwrap();
        let refused = commands::workspace_delete(&connected.seeded.state, "ws", "ws");
        assert_eq!(code(refused), "SYNC_MACHINE_REMOVED");
    }
}

mod given_a_removed_machine_with_a_delete_unsent {
    use super::*;

    #[test]
    fn when_it_disconnects_then_it_is_refused_as_a_delete_unsent() {
        let connected = removed_with_a_delete_unsent();
        let refused = commands::sync_disconnect(&connected.seeded.state, "Removed.", &[]);
        assert_eq!(code(refused), "SYNC_DELETE_UNSENT");
    }

    #[test]
    fn when_it_disconnects_abandoning_the_delete_then_it_disconnects() {
        let connected = removed_with_a_delete_unsent();
        let disconnected =
            commands::sync_disconnect(&connected.seeded.state, "Removed.", &["ws".to_owned()])
                .unwrap();
        assert_eq!(disconnected["connected"], false);
    }

    #[test]
    fn when_it_connects_again_as_a_new_machine_then_it_is_refused_as_a_delete_unsent() {
        let connected = removed_with_a_delete_unsent();
        let (_, token) = connected.service.add_machine("mac");
        let refused = connect(&connected.seeded.state, &connected.service, &token, &[]);
        assert_eq!(code(refused), "SYNC_DELETE_UNSENT");
    }

    #[test]
    fn when_it_connects_again_abandoning_the_delete_then_it_connects() {
        let connected = removed_with_a_delete_unsent();
        let (_, token) = connected.service.add_machine("mac");
        let status = connect(
            &connected.seeded.state,
            &connected.service,
            &token,
            &["ws".to_owned()],
        )
        .unwrap();
        assert_eq!(status["connected"], true);
    }

    #[test]
    fn when_it_disconnects_abandoning_another_workspace_then_it_is_refused_as_a_delete_unsent() {
        let connected = removed_with_a_delete_unsent();
        let refused =
            commands::sync_disconnect(&connected.seeded.state, "Removed.", &["other".to_owned()]);
        assert_eq!(code(refused), "SYNC_DELETE_UNSENT");
    }
}
