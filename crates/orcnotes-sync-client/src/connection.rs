//! Connecting a machine, reading its connection's status, and disconnecting
//! it: the one code the CLI's `orcnotes sync` and the app's Settings › Sync
//! both run (spec FR-012, FR-013).

use crate::{Client, Failure, Hello, INTERACTIVE, ServiceUrl, Timeouts};
use orcnotes_core::clock;
use orcnotes_core::sync::outbox::Backlog;
use orcnotes_core::sync::settings::{self, Connection, Disconnect, Files, Machine, Service};
use orcnotes_core::sync::snapshot::Preview;
use orcnotes_core::types::Reason;
use orcnotes_core::{Error, ErrorCode, Result};

/// The prefix every connect token starts with.
pub const CONNECT_PREFIX: &str = "ocs_connect_";

/// A connection just made, the workspaces it shared, the instructions it
/// renumbered, and the backup it took first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    pub connection: Connection,
    /// The workspaces whose snapshots it recorded to send, by name.
    pub shared: Vec<String>,
    /// This machine's own instructions and policies it shared, once.
    pub shared_machine: orcnotes_core::sync::snapshot::MachineShare,
    /// The instructions it gave new numbers, so this machine's global and
    /// harness ones stay out of the numbers synced workspaces use.
    pub renumbered: Vec<orcnotes_core::instruction::Renumbered>,
    /// The copy of the database it took before renumbering.
    pub backup: Option<std::path::PathBuf>,
}

/// What the person or agent agreed connecting may share and renumber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Share {
    /// Nothing yet: connecting is refused with `SYNC_SHARE_UNCONFIRMED`
    /// when it would share or renumber anything.
    Unconfirmed,
    /// Everything connecting does, as `--share-workspaces` says after the
    /// refusal listed it.
    Everything,
    /// Exactly what was shown, as Settings › Sync shows it: connecting is
    /// refused when it would share or renumber anything else.
    Shown(Preview),
}

/// Connects this machine to the service at `url` with a one-time connect
/// token from its web UI: swaps the token for this machine's own, stores
/// that in `sync-token`, readable only by this user, and the service's and
/// this machine's details in `sync.json`.
///
/// Connecting shares every workspace this machine has: it records a
/// snapshot of each to send (decision of 2026-12-01), and renumbers the
/// instructions it must first, after a backup. So it's refused with
/// `SYNC_SHARE_UNCONFIRMED`, listing them, unless `share` says the person
/// or agent agreed ([`Share`]).
///
/// It never leaves a machine connected with nothing shared. The share and
/// the renumbering commit in one transaction, and only then are the
/// settings written: a failure or a crash before the commit leaves this
/// machine as it was; one after leaves it unconnected but keeping the
/// share, so connecting again to the same service shares nothing twice.
/// Either way the connect token is used up, and the error says so.
pub fn connect(files: &Files, url: &str, connect_token: &str, share: Share) -> Result<Connected> {
    connect_with(files, url, connect_token, share, INTERACTIVE)
}

/// What connecting would share and renumber, from the database in `files`'
/// data folder; nothing when there's no database yet. After a pause it
/// counts only what the paused service doesn't have yet, since connecting
/// again there shares nothing twice; a token for another service finds
/// more than this shows, and the share is refused.
pub fn preview(files: &Files) -> Result<Preview> {
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if !database.exists() {
        return Ok(Preview::default());
    }
    let settings = files.read()?;
    let store = orcnotes_core::Store::open(files.dir())?;
    orcnotes_core::sync::snapshot::preview(store.connection(), settings::paused_service(&settings))
}

/// [`connect`] with other time limits.
pub fn connect_with(
    files: &Files,
    url: &str,
    connect_token: &str,
    share: Share,
    timeouts: Timeouts,
) -> Result<Connected> {
    let url = ServiceUrl::parse(url).map_err(|why| {
        Error::new(
            ErrorCode::SyncUrlNotHttps,
            format!("{why}; nothing was changed"),
        )
    })?;
    let current = files.read()?;
    if let Some(connected) = current
        .connection
        .as_ref()
        .filter(|connected| connected.removed_at.is_none())
    {
        return Err(Error::new(
            ErrorCode::SyncAlreadyConnected,
            format!(
                "this machine is already connected to {} as {}; to connect it again, run `orcnotes sync disconnect --reason <text>` first, then connect",
                connected.service.url, connected.machine.name
            ),
        ));
    }
    let connect_token = connect_token.trim();
    if !connect_token.starts_with(CONNECT_PREFIX) {
        return Err(token_invalid(
            &url,
            &format!(
                "that isn't a connect token, which starts with {CONNECT_PREFIX}; copy the one the web UI showed when you added this machine"
            ),
        ));
    }
    let planned = preview(files)?;
    let nothing = planned.workspaces.is_empty()
        && planned.machine.is_empty()
        && planned.renumbered.is_empty();
    let shown = match &share {
        Share::Everything => None,
        Share::Unconfirmed if nothing => None,
        Share::Unconfirmed => return Err(unconfirmed(&url, &planned, None)),
        Share::Shown(shown) if *shown == planned => Some(shown),
        Share::Shown(shown) => return Err(unconfirmed(&url, &planned, Some(shown))),
    };
    let client = Client::new(&url, timeouts);
    let connected = client
        .connect(connect_token)
        .map_err(|failure| connect_failed(&url, failure))?;
    let connection = Connection {
        service: Service {
            url: url.as_str().to_owned(),
            id: connected.service.id,
        },
        machine: Machine {
            id: connected.machine.id,
            name: connected.machine.name,
            slot: connected.machine.slot,
        },
        machines: machines(&connected.machines),
        connected_at: clock::now(),
        removed_at: None,
        machines_seq: Some(connected.service.last_seq),
    };
    // The share and the renumbering commit first, and the settings are
    // written only after, so a failure or a crash in between leaves this
    // machine unconnected, never connected with nothing shared; the next
    // connect to this service finds the share made and shares nothing twice.
    // A machine with no database has nothing to share, and connecting never
    // creates one.
    let backlog = backlog(&current, &connection);
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    let shared = if database.exists() {
        orcnotes_core::Store::open(files.dir()).and_then(|mut store| {
            orcnotes_core::sync::snapshot::share_all(
                &mut store,
                &connection.service.id,
                settings::writer_of(&connection),
                shown,
                &backlog,
            )
        })
    } else {
        Ok(Default::default())
    };
    let shared = match shared {
        Ok(shared) => shared,
        Err(error) => {
            return Err(used_up(
                &url,
                &error,
                "this machine is still not connected, with nothing shared or renumbered",
            ));
        }
    };
    // The token first, so there is never a connection without one.
    let stored = files.write_token(&connected.token).and_then(|()| {
        files.write(&settings::Settings {
            connection: Some(connection.clone()),
            last_disconnect: current.last_disconnect.clone(),
        })
    });
    if let Err(error) = stored {
        let _ = files.remove_token();
        let _ = files.write(&current);
        let kept = if shared.workspaces.is_empty() && shared.renumbered.is_empty() {
            "this machine is still not connected"
        } else {
            "this machine is still not connected, but it keeps what it shared and renumbered, so connecting again to this service shares nothing twice"
        };
        return Err(used_up(&url, &error, kept));
    }
    Ok(Connected {
        connection,
        shared: shared.workspaces,
        shared_machine: shared.machine,
        renumbered: shared.renumbered,
        backup: shared.backup,
    })
}

/// What becomes of the operations this machine recorded since it was last
/// connected (owner decision "Disconnecting is a pause"): the same machine
/// on the same service keeps them to send. Anything else is a fresh first
/// connect ([`Backlog::Fresh`]): another service (issue #84), a machine
/// that left sync by disconnecting after the admin removed it, or one the
/// admin removed and added again, which gives it a new identity (issue
/// #83's ruling).
fn backlog(current: &settings::Settings, now: &Connection) -> Backlog {
    let before = current.connection.as_ref().or(current
        .last_disconnect
        .as_ref()
        .and_then(|disconnect| disconnect.paused.as_ref()));
    match before {
        None if current.last_disconnect.is_some() => Backlog::Fresh,
        None => Backlog::Keep,
        Some(before) if before.service.id != now.service.id => Backlog::Fresh,
        Some(before) if before.machine.id == now.machine.id => Backlog::Keep,
        Some(_) => Backlog::Fresh,
    }
}

/// The error of a connect that failed after the service took the connect
/// token, which is used up: `why`, what this machine is left as, and what to
/// do.
fn used_up(url: &ServiceUrl, error: &Error, left: &str) -> Error {
    Error::new(
        error.code,
        format!(
            "connecting failed after the service took the connect token, so that token is used up, and {left}: {}. Make a new connect token for this machine on the service's Machines page ({}/machines) and connect again",
            error.message,
            url.as_str()
        ),
    )
}

/// The refusal of a connect that would share or renumber what the person
/// or agent wasn't shown, or hasn't agreed to.
fn unconfirmed(url: &ServiceUrl, planned: &Preview, shown: Option<&Preview>) -> Error {
    let mut parts = Vec::new();
    if !planned.workspaces.is_empty() {
        parts.push(format!(
            "shares every workspace on this machine with the sync service at {}, once, with every entry, session, log line, and their history: {}",
            url.as_str(),
            planned.workspaces.join(", ")
        ));
    }
    if !planned.machine.is_empty() {
        let mut own = planned.machine.instructions.clone();
        own.extend(
            planned
                .machine
                .friction_policies
                .iter()
                .map(|policy| format!("the global friction policy {policy}")),
        );
        parts.push(format!(
            "shares this machine's global and harness instructions and global friction policies, once, for other machines to show read-only; they still apply only here: {}",
            own.join(", ")
        ));
    }
    if !planned.renumbered.is_empty() {
        let moves: Vec<String> = planned
            .renumbered
            .iter()
            .map(|moved| format!("{} to {}", moved.from, moved.to))
            .collect();
        parts.push(format!(
            "first renumbers these instructions, so this machine's global and harness ones stay out of the numbers synced workspaces use: {}",
            moves.join(", ")
        ));
    }
    let what = parts.join("; it ");
    let message = match shown {
        Some(_) => format!(
            "what connecting would do has changed since it was shown: it {what}; look at it again, then connect; nothing was changed"
        ),
        None => format!(
            "connecting {what}; show the user all of it, and only with their say run `orcnotes sync connect {} --token <connect-token> --share-workspaces`; nothing was changed",
            url.as_str()
        ),
    };
    Error::new(ErrorCode::SyncShareUnconfirmed, message).with_details(serde_json::json!({
        "workspaces": planned.workspaces,
        "machine": planned.machine,
        "renumbered": planned.renumbered,
    }))
}

fn token_invalid(url: &ServiceUrl, why: &str) -> Error {
    Error::new(
        ErrorCode::SyncTokenInvalid,
        format!(
            "{why}. Make a new connect token for this machine on the service's Machines page ({}/machines) and run `orcnotes sync connect {} --token <connect-token>` with it; nothing was changed",
            url.as_str(),
            url.as_str()
        ),
    )
}

fn connect_failed(url: &ServiceUrl, failure: Failure) -> Error {
    match failure {
        Failure::Refused { code, retried, .. } if code == "CONNECT_TOKEN_INVALID" => {
            let why = if retried {
                "the service refused the connect token after a proxy dropped the first try, which may have used it up"
            } else {
                "the service refused the connect token: it was already used, replaced by a newer one, more than an hour old, or its machine was removed"
            };
            token_invalid(url, why)
        }
        Failure::Unreachable(why) => unreachable(url, &why),
        other => unreachable(url, &other.to_string()),
    }
}

fn unreachable(url: &ServiceUrl, why: &str) -> Error {
    Error::new(
        ErrorCode::SyncServiceUnreachable,
        format!(
            "couldn't connect to the sync service at {}: {why}. Check the address, and that {}/healthz answers ok; nothing was changed or queued",
            url.as_str(),
            url.as_str()
        ),
    )
}

/// Saves `views`, the machines the service just listed, with `seq`, the
/// service's last operation when it listed them, if known, to this
/// machine's connection in `sync.json`, when they changed: any sync call
/// that gets the list keeps it current, so what reads it never waits for
/// `sync status` (review round 2 of PR #142, M1). Only a connection to
/// `service` as `machine`, the one the list came on, is changed, so a list
/// from a connection since replaced never lands on the new one (review
/// round 3, N2).
pub fn save_machines(
    files: &Files,
    service: &str,
    machine: &str,
    views: &[crate::MachineView],
    seq: Option<i64>,
) -> Result<()> {
    let current = files.read()?;
    let Some(mut connection) = current.connection.clone() else {
        return Ok(());
    };
    if connection.service.id != service || connection.machine.id != machine {
        return Ok(());
    }
    let listed = machines(views);
    let seq = seq.or(connection.machines_seq);
    if connection.machines == listed && connection.machines_seq == seq {
        return Ok(());
    }
    connection.machines = listed;
    connection.machines_seq = seq;
    files.write(&settings::Settings {
        connection: Some(connection),
        last_disconnect: current.last_disconnect,
    })
}

fn machines(views: &[crate::MachineView]) -> Vec<Machine> {
    views
        .iter()
        .map(|view| Machine {
            id: view.id.clone(),
            name: view.name.clone(),
            slot: view.slot,
        })
        .collect()
}

/// What `sync status` found.
// Made once per status read, so the variants' sizes don't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Not connected, with the last disconnect if there was one.
    NotConnected(Option<Disconnect>),
    /// Connected, with what the service said when asked.
    Connected {
        connection: Connection,
        reach: Reach,
    },
}

/// What the service said when `sync status` asked it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// It answered, with every machine's status.
    Answered(Hello),
    /// It didn't answer: the reason.
    Unreachable(String),
    /// The admin removed this machine.
    Removed,
    /// It no longer knows this machine's token, which a newer connect of
    /// this machine replaced.
    TokenReplaced,
    /// It answered with another error.
    Refused { code: String, message: String },
}

/// Reads this machine's connection and asks the service for every
/// machine's status. A service that doesn't answer isn't an error; one that
/// says the machine was removed marks it removed, so writes refuse until it
/// disconnects or connects again.
pub fn status(files: &Files) -> Result<Status> {
    status_with(files, INTERACTIVE)
}

/// [`status`] with other time limits.
pub fn status_with(files: &Files, timeouts: Timeouts) -> Result<Status> {
    let current = files.read()?;
    let Some(mut connection) = current.connection.clone() else {
        return Ok(Status::NotConnected(current.last_disconnect));
    };
    let Some(token) = files.token()? else {
        return Ok(Status::Connected {
            connection,
            reach: Reach::TokenReplaced,
        });
    };
    let reach = match ServiceUrl::parse(&connection.service.url) {
        Err(why) => Reach::Unreachable(why),
        Ok(url) => match Client::new(&url, timeouts).hello(&token) {
            Ok(hello) => {
                connection.machines = machines(&hello.machines);
                connection.machines_seq = Some(hello.service.last_seq);
                Reach::Answered(hello)
            }
            Err(Failure::Unreachable(why)) => Reach::Unreachable(why),
            Err(Failure::Refused { code, .. }) if code == "MACHINE_REMOVED" => {
                if connection.removed_at.is_none() {
                    connection.removed_at = Some(clock::now());
                }
                Reach::Removed
            }
            Err(Failure::Refused { code, .. }) if code == "TOKEN_INVALID" => Reach::TokenReplaced,
            Err(Failure::Refused { code, message, .. }) => Reach::Refused { code, message },
            Err(Failure::Invalid(why)) => Reach::Unreachable(why),
        },
    };
    if current.connection.as_ref() != Some(&connection) {
        files.write(&settings::Settings {
            connection: Some(connection.clone()),
            last_disconnect: current.last_disconnect,
        })?;
    }
    Ok(Status::Connected { connection, reach })
}

/// Records that the service removed this machine, as the app's sync worker
/// learns it from the stream.
pub fn mark_removed(files: &Files) -> Result<()> {
    let mut current = files.read()?;
    if let Some(connection) = current.connection.as_mut()
        && connection.removed_at.is_none()
    {
        connection.removed_at = Some(clock::now());
        files.write(&current)?;
    }
    Ok(())
}

/// Disconnects this machine: forgets its token and the service's address,
/// keeping when and why for `sync status`. It reaches no network, so it
/// works offline and on a machine the admin removed. It pauses the
/// connection, which the machine keeps writing as, except one the admin
/// removed: disconnecting that one leaves sync, so the machine records
/// nothing and numbers as one that never connected, since the service has
/// freed its slot (issue #83's ruling).
pub fn disconnect(files: &Files, reason: &str) -> Result<Disconnect> {
    let reason = Reason::new(reason, "reason")?;
    let current = files.read()?;
    let Some(connection) = current.connection else {
        // A token left by a connect that couldn't finish goes too.
        files.remove_token()?;
        return Err(Error::new(
            ErrorCode::NoChange,
            "this machine isn't connected to a sync service, so there's nothing to disconnect",
        ));
    };
    let disconnect = Disconnect {
        at: clock::now(),
        reason: reason.as_str().to_owned(),
        service_url: connection.service.url.clone(),
        machine_name: connection.machine.name.clone(),
        paused: connection.removed_at.is_none().then_some(connection),
    };
    files.remove_token()?;
    files.write(&settings::Settings {
        connection: None,
        last_disconnect: Some(disconnect.clone()),
    })?;
    Ok(disconnect)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder of its own under the system's temporary folder,
    /// removed when it goes.
    struct Folder(std::path::PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str) -> Folder {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "orcnotes-save-machines-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    fn machine(id: &str, name: &str, slot: u8) -> Machine {
        Machine {
            id: id.to_owned(),
            name: name.to_owned(),
            slot,
        }
    }

    fn view(id: &str, name: &str) -> crate::MachineView {
        crate::MachineView {
            id: id.to_owned(),
            name: name.to_owned(),
            slot: 2,
            version: None,
            status: "live".to_owned(),
            last_seen: None,
            this: false,
        }
    }

    /// This machine, `pc`, connected to the service `service-a`, knowing
    /// only itself.
    fn connected(dir: &std::path::Path) -> Files {
        let files = Files::in_dir(dir);
        files
            .write(&settings::Settings {
                connection: Some(Connection {
                    service: settings::Service {
                        url: "https://sync.example".to_owned(),
                        id: "service-a".to_owned(),
                    },
                    machine: machine("pc", "pc", 1),
                    machines: vec![machine("pc", "pc", 1)],
                    connected_at: "2026-12-07T10:00:00.000Z".to_owned(),
                    removed_at: None,
                    machines_seq: Some(4),
                }),
                last_disconnect: None,
            })
            .unwrap();
        files
    }

    // Review round 3 of PR #142, N2: a list that came on another connection
    // never lands on this one.
    #[test]
    fn given_a_list_from_another_service_when_it_is_saved_then_the_connection_is_unchanged() {
        let dir = folder("other-service");
        let files = connected(&dir.0);

        save_machines(&files, "service-b", "pc", &[view("mac", "mac")], Some(9)).unwrap();

        let connection = files.connection().unwrap().unwrap();
        assert_eq!(
            (connection.machines.len(), connection.machines_seq),
            (1, Some(4))
        );
    }

    #[test]
    fn given_a_list_for_another_machine_when_it_is_saved_then_the_connection_is_unchanged() {
        let dir = folder("other-machine");
        let files = connected(&dir.0);

        save_machines(
            &files,
            "service-a",
            "laptop",
            &[view("mac", "mac")],
            Some(9),
        )
        .unwrap();

        let connection = files.connection().unwrap().unwrap();
        assert_eq!(
            (connection.machines.len(), connection.machines_seq),
            (1, Some(4))
        );
    }

    #[test]
    fn given_a_list_on_this_connection_when_it_is_saved_then_it_and_its_seq_are_kept() {
        let dir = folder("this-connection");
        let files = connected(&dir.0);

        save_machines(&files, "service-a", "pc", &[view("mac", "mac")], Some(9)).unwrap();

        let connection = files.connection().unwrap().unwrap();
        assert_eq!(
            (connection.machines, connection.machines_seq),
            (vec![machine("mac", "mac", 2)], Some(9))
        );
    }
}
