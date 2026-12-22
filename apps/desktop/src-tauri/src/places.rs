//! Where a workspace lives, on every machine (workspace-locations FR-005):
//! the machine whose database holds it, and every other machine that holds a
//! workspace for the same Git remote, each with its location.
//!
//! [`places`] works over an index of each database the app can read, this
//! machine's own and each read-only copy of another, so it builds the list
//! for a card of any machine's workspace: #115's cards of other machines'
//! workspaces call it with that machine's index as the home.

use orcnotes_core::workspace::{self, Location};
use rusqlite::Connection;
use serde::Serialize;

/// A machine, as the sync service names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Machine {
    pub id: Option<String>,
    pub name: Option<String>,
    pub slot: Option<u8>,
}

/// One workspace a database holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub name: String,
    pub gid: Option<String>,
    pub remote_url: Option<String>,
    pub location: Option<Location>,
}

/// One database the app reads: its machine, whether it's this machine's
/// own, that machine's status as the sync worker last heard it, and the
/// workspaces it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Database {
    pub machine: Machine,
    pub this: bool,
    pub status: Option<String>,
    pub last_seen: Option<String>,
    pub workspaces: Vec<Held>,
}

/// One machine a workspace is on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MachinePlace {
    pub machine: Machine,
    /// This machine.
    pub this: bool,
    /// The machine whose database holds the card's workspace.
    pub home: bool,
    /// `home`, `shared` for a machine that shares this very workspace
    /// (sync-service FR-042), or `same_repository` for another machine's
    /// workspace for the same Git remote.
    pub relation: &'static str,
    /// `live`, `seen`, or `never_connected`; null for this machine.
    pub status: Option<String>,
    pub last_seen: Option<String>,
    /// That machine's workspace's name.
    pub workspace: String,
    /// Its location there; null while that machine hasn't sent it.
    pub location: Option<Location>,
}

/// Every workspace `conn` holds, with its location.
pub fn held(conn: &Connection) -> orcnotes_core::Result<Vec<Held>> {
    let mut held = Vec::new();
    for found in workspace::list(conn)? {
        let remote_url: Option<String> = conn.query_row(
            "SELECT remote_url FROM workspaces WHERE id = ?1",
            [found.id],
            |row| row.get(0),
        )?;
        held.push(Held {
            gid: workspace::gid(conn, &found)?,
            location: workspace::location(conn, &found)?,
            remote_url,
            name: found.name,
        });
    }
    Ok(held)
}

/// The machines `held`, a workspace of `home`, is on: `home` first, then each
/// machine it's `shared` with, whose own location of it isn't known here,
/// and each workspace of `others` with its global ID or its non-null Git
/// remote, by machine name and then workspace name.
pub fn places(
    home: &Database,
    held: &Held,
    others: &[Database],
    shared: &[Machine],
) -> Vec<MachinePlace> {
    let place = |database: &Database, found: &Held, home: bool| MachinePlace {
        machine: database.machine.clone(),
        this: database.this,
        home,
        relation: if home { "home" } else { "same_repository" },
        status: if database.this {
            None
        } else {
            database.status.clone()
        },
        last_seen: if database.this {
            None
        } else {
            database.last_seen.clone()
        },
        workspace: found.name.clone(),
        location: found.location.clone(),
    };
    let mut elsewhere: Vec<MachinePlace> = others
        .iter()
        .filter(|database| database.machine.id != home.machine.id || database.this != home.this)
        .flat_map(|database| {
            database
                .workspaces
                .iter()
                .filter(|other| same(held, other))
                .map(move |other| place(database, other, false))
        })
        .collect();
    for machine in shared {
        let known = others
            .iter()
            .find(|database| database.machine.id == machine.id);
        elsewhere.push(MachinePlace {
            machine: known.map_or_else(|| machine.clone(), |known| known.machine.clone()),
            this: false,
            home: false,
            relation: "shared",
            status: known.and_then(|known| known.status.clone()),
            last_seen: known.and_then(|known| known.last_seen.clone()),
            workspace: held.name.clone(),
            location: None,
        });
    }
    // By name, with any machine no name is known for last.
    elsewhere.sort_by(|a, b| {
        (
            a.machine.name.is_none(),
            a.machine.name.as_deref(),
            a.workspace.as_str(),
        )
            .cmp(&(
                b.machine.name.is_none(),
                b.machine.name.as_deref(),
                b.workspace.as_str(),
            ))
    });
    std::iter::once(place(home, held, true))
        .chain(elsewhere)
        .collect()
}

/// Whether `other` is `held`, or a workspace for the same Git remote.
fn same(held: &Held, other: &Held) -> bool {
    let same_gid = held.gid.is_some() && held.gid == other.gid;
    let same_remote = held.remote_url.is_some() && held.remote_url == other.remote_url;
    same_gid || same_remote
}

#[cfg(test)]
mod tests {
    use super::*;
    use orcnotes_core::workspace::LocationKind;

    fn machine(name: &str) -> Machine {
        Machine {
            id: Some(format!("id-{name}")),
            name: Some(name.to_owned()),
            slot: Some(1),
        }
    }

    fn held(name: &str, remote: Option<&str>, path: &str) -> Held {
        Held {
            name: name.to_owned(),
            gid: Some(format!("gid-{name}-{path}")),
            remote_url: remote.map(str::to_owned),
            location: Some(Location {
                path: path.to_owned(),
                kind: LocationKind::Repository,
            }),
        }
    }

    fn database(name: &str, this: bool, workspaces: Vec<Held>) -> Database {
        Database {
            machine: machine(name),
            this,
            status: Some("live".to_owned()),
            last_seen: None,
            workspaces,
        }
    }

    mod given_a_workspace_on_this_machine_and_one_for_its_remote_on_another {
        use super::*;

        fn act() -> Vec<MachinePlace> {
            let mac = database(
                "mac",
                true,
                vec![held("orc-notes", Some("github.com/acme/app"), "/mac")],
            );
            let omarchy = database(
                "omarchy",
                false,
                vec![
                    held("app", Some("github.com/acme/app"), "/omarchy"),
                    held("other", Some("github.com/acme/other"), "/elsewhere"),
                ],
            );
            places(&mac, &mac.workspaces[0], &[omarchy], &[])
        }

        #[test]
        fn then_this_machine_comes_first_as_the_home() {
            let first = &act()[0];
            assert_eq!((first.this, first.home), (true, true));
        }

        #[test]
        fn then_the_other_machines_workspace_follows_by_its_own_name() {
            let second = &act()[1];
            assert_eq!(
                (second.workspace.as_str(), second.relation),
                ("app", "same_repository")
            );
        }

        #[test]
        fn then_a_workspace_for_another_remote_is_left_out() {
            assert_eq!(act().len(), 2);
        }

        #[test]
        fn then_this_machine_has_no_status() {
            assert_eq!(act()[0].status, None);
        }
    }

    #[test]
    fn given_machines_with_and_without_a_name_then_the_unnamed_one_comes_last() {
        let mac = database(
            "mac",
            true,
            vec![held("orc-notes", Some("github.com/acme/app"), "/mac")],
        );
        let mut unnamed = database(
            "unnamed",
            false,
            vec![held("app", Some("github.com/acme/app"), "/x")],
        );
        unnamed.machine.name = None;
        let zeta = database(
            "zeta",
            false,
            vec![held("app", Some("github.com/acme/app"), "/z")],
        );

        let listed = places(&mac, &mac.workspaces[0], &[unnamed, zeta], &[]);

        assert_eq!(listed[2].machine.name, None);
    }

    #[test]
    fn given_a_workspace_with_no_remote_when_another_machine_has_one_with_none_then_it_isnt_listed()
    {
        let mac = database("mac", true, vec![held("notes", None, "/mac")]);
        let omarchy = database("omarchy", false, vec![held("notes", None, "/omarchy")]);

        let listed = places(&mac, &mac.workspaces[0], &[omarchy], &[]);

        assert_eq!(listed.len(), 1);
    }

    #[test]
    fn given_another_machines_workspace_as_the_home_then_this_machines_one_follows_it() {
        let mac = database(
            "mac",
            true,
            vec![held("orc-notes", Some("github.com/acme/app"), "/mac")],
        );
        let omarchy = database(
            "omarchy",
            false,
            vec![held("app", Some("github.com/acme/app"), "/omarchy")],
        );

        let listed = places(&omarchy, &omarchy.workspaces[0], &[mac], &[]);

        assert_eq!(
            listed
                .iter()
                .map(|place| (place.home, place.this))
                .collect::<Vec<_>>(),
            [(true, false), (false, true)]
        );
    }
}
