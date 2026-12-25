//! When this machine records which service its identity belongs to
//! (workspace-rename FR-004): in a write's transaction on its own
//! connection, as connecting's share is, and never on a read of `sync.json`.

mod support;

use orcnotes_core::sync::identity;
use orcnotes_core::sync::outbox::Backlog;
use orcnotes_core::sync::scope::{Machine, Writer};
use orcnotes_core::sync::settings::{self, Connection, Files, Machine as Known, Service};
use orcnotes_core::sync::snapshot;
use orcnotes_core::workspace::InitSource;
use support::TestWorkspace;

const MACHINE: &str = "0193a1b2-0000-7000-8000-000000000001";

fn identities(test: &mut TestWorkspace) -> Vec<(String, String)> {
    test.read(|tx| {
        let mut stmt = tx.prepare(
            "SELECT key, value FROM sync_state WHERE key LIKE 'identity:%' ORDER BY key",
        )?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    })
}

mod given_a_machine_writing_on_its_connection_to_s1 {
    use super::*;

    fn writer() -> Writer {
        let this = Machine {
            gid: MACHINE.to_owned(),
            name: "mac".to_owned(),
            slot: 1,
        };
        Writer {
            known: vec![this.clone()],
            service: Some("s1".to_owned()),
            this,
        }
    }

    #[test]
    fn when_it_records_operations_then_its_identity_is_recorded_for_s1() {
        let mut test = TestWorkspace::with_source(InitSource::Empty);

        snapshot::share_all(&mut test.test.store, "s1", writer(), None, &Backlog::Keep).unwrap();

        assert_eq!(
            identities(&mut test),
            [(identity::key(MACHINE), "s1".to_owned())]
        );
    }
}

mod given_a_machine_whose_sync_json_names_a_connection {
    use super::*;

    #[test]
    fn when_its_writer_is_read_then_no_identity_is_recorded() {
        let mut test = TestWorkspace::new();
        let files = Files::in_dir(test.test.dir.path());
        let machine = Known {
            id: MACHINE.to_owned(),
            name: "mac".to_owned(),
            slot: 1,
            version: None,
        };
        files
            .write(&settings::Settings {
                connection: Some(Connection {
                    service: Service {
                        url: "https://sync.example".to_owned(),
                        id: "s1".to_owned(),
                    },
                    machine: machine.clone(),
                    machines: vec![machine],
                    connected_at: "t".to_owned(),
                    arrived_at: None,
                    removed_at: None,
                    machines_seq: None,
                    drops_replaced: None,
                }),
                last_disconnect: None,
            })
            .unwrap();

        let writer = settings::writer(&files).unwrap();

        assert_eq!(
            (writer.is_some(), identities(&mut test)),
            (true, Vec::new())
        );
    }
}
