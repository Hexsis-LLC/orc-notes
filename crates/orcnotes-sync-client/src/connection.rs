//! Connecting a machine, reading its connection's status, and disconnecting
//! it: the one code the CLI's `orcnotes sync` and the app's Settings › Sync
//! both run (spec FR-012, FR-013).

use crate::{Client, Failure, Hello, INTERACTIVE, ServiceUrl, Timeouts};
use orcnotes_core::clock;
use orcnotes_core::sync::settings::{self, Connection, Disconnect, Files, Machine, Service};
use orcnotes_core::types::Reason;
use orcnotes_core::{Error, ErrorCode, Result};

/// The prefix every connect token starts with.
pub const CONNECT_PREFIX: &str = "ocs_connect_";

/// A connection just made, the workspaces it shared, and the instructions it
/// renumbered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    pub connection: Connection,
    /// The workspaces whose snapshots it recorded to send, by name.
    pub shared: Vec<String>,
    /// The instructions it gave new numbers, so this machine's global and
    /// harness ones stay out of the numbers synced workspaces use.
    pub renumbered: Vec<orcnotes_core::instruction::Renumbered>,
}

/// Connects this machine to the service at `url` with a one-time connect
/// token from its web UI: swaps the token for this machine's own, stores
/// that in `sync-token`, readable only by this user, and the service's and
/// this machine's details in `sync.json`. Nothing is queued: a service that
/// doesn't answer leaves the machine as it was.
///
/// Connecting shares every workspace this machine has: it records a
/// snapshot of each to send (decision of 2026-12-01). So it's refused with
/// `SYNC_SHARE_UNCONFIRMED`, naming them, unless `share` says the person or
/// agent was told, which the CLI's `--share-workspaces` and Settings › Sync's
/// Connect and share do.
pub fn connect(files: &Files, url: &str, connect_token: &str, share: bool) -> Result<Connected> {
    connect_with(files, url, connect_token, share, INTERACTIVE)
}

/// The workspaces connecting would share, by name: every workspace in the
/// database in `files`' data folder. None when there's no database yet.
pub fn to_share(files: &Files) -> Result<Vec<String>> {
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if !database.exists() {
        return Ok(Vec::new());
    }
    let store = orcnotes_core::Store::open(files.dir())?;
    orcnotes_core::sync::snapshot::unshared(store.connection(), None)
}

/// [`connect`] with other time limits.
pub fn connect_with(
    files: &Files,
    url: &str,
    connect_token: &str,
    share: bool,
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
    let workspaces = to_share(files)?;
    if !share && !workspaces.is_empty() {
        return Err(Error::new(
            ErrorCode::SyncShareUnconfirmed,
            format!(
                "connecting shares every workspace on this machine with the sync service at {}, once, with every entry, session, log line, and their history: {}; tell the user, and with their say run `orcnotes sync connect {} --token <connect-token> --share-workspaces`; nothing was changed",
                url.as_str(),
                workspaces.join(", "),
                url.as_str()
            ),
        )
        .with_details(serde_json::json!({ "workspaces": workspaces })));
    }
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
    };
    // The token first, so there is never a connection without one; a
    // token whose connection couldn't be stored goes again.
    files.write_token(&connected.token)?;
    if let Err(error) = files.write(&settings::Settings {
        connection: Some(connection.clone()),
        last_disconnect: current.last_disconnect,
    }) {
        let _ = files.remove_token();
        return Err(error);
    }
    let shared = share_workspaces(files, &connection)?;
    Ok(Connected {
        connection,
        shared: shared.workspaces,
        renumbered: shared.renumbered,
    })
}

/// Records a snapshot of every workspace this machine hasn't shared with the
/// service yet, to send, so the operations that follow have a starting
/// point on the owner's other machines.
fn share_workspaces(
    files: &Files,
    connection: &Connection,
) -> Result<orcnotes_core::sync::snapshot::Shared> {
    let Some(writer) = settings::writer(files)? else {
        return Ok(Default::default());
    };
    // A machine with no database has nothing to share, and connecting never
    // creates one.
    if !files
        .dir()
        .join(orcnotes_core::store::DATABASE_FILE)
        .exists()
    {
        return Ok(Default::default());
    }
    let mut store = orcnotes_core::Store::open(files.dir())?;
    orcnotes_core::sync::snapshot::share_all(&mut store, &connection.service.id, writer)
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
/// works offline and on a machine the admin removed.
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
        service_url: connection.service.url,
        machine_name: connection.machine.name,
    };
    files.remove_token()?;
    files.write(&settings::Settings {
        connection: None,
        last_disconnect: Some(disconnect.clone()),
    })?;
    Ok(disconnect)
}
