//! What a machine keeps about its sync connection, in its data folder and
//! never in the database: `sync.json`, with the service's address and ID and
//! this machine's ID, name, and slot, and `sync-token`, the machine token,
//! readable only by its user (spec FR-012). Neither is ever sent to another
//! machine (FR-022).
//!
//! Until a machine connects there is no `sync.json` connection and no
//! token, so nothing reads the network.

use crate::error::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The settings file's name in the data folder.
pub const SETTINGS_FILE: &str = "sync.json";

/// The machine token's file name in the data folder.
pub const TOKEN_FILE: &str = "sync-token";

/// The service a machine is connected to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Service {
    /// The address the machine reaches it at, without a trailing slash.
    pub url: String,
    /// The service's own ID.
    pub id: String,
}

/// A machine the service knows, as it last answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// Its global ID.
    pub id: String,
    pub name: String,
    /// Its slot, 1 to 9, which numbers its short IDs.
    pub slot: u8,
    /// The version of Orc Notes it last reported to the service, when the
    /// service heard one: `workspace link` reads it (sync-service FR-050).
    /// None for this machine, and in a list from before 0.7.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// A live connection to a sync service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub service: Service,
    /// This machine.
    pub machine: Machine,
    /// Every machine the service listed when it last answered, this one
    /// included.
    #[serde(default)]
    pub machines: Vec<Machine>,
    pub connected_at: String,
    /// When this machine came to this service: the `connected_at` of its
    /// first connect here since it was on another service or on none ever.
    /// A pause and resume here, a new identity here, or leaving sync and
    /// connecting here again keeps it, as each keeps the copies, so what a
    /// copy took during this stay on the service stays decided
    /// ([`Connection::arrived`], [`Settings::stay`], rounds 16 and 17 of
    /// #268's review). None for a connection that began the stay, or one
    /// written before 0.7.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrived_at: Option<String>,
    /// When the service said the admin removed this machine. While it's
    /// set, writes are refused with `SYNC_MACHINE_REMOVED` until the
    /// machine disconnects or connects again.
    #[serde(default)]
    pub removed_at: Option<String>,
    /// The service's last operation `seq` when it gave `machines`: a
    /// machine the list doesn't name, whose copy here applied nothing newer,
    /// was removed. None for a list from before 0.5.1, which judges nothing
    /// until the next hello (review round 3 of PR #142, N1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machines_seq: Option<i64>,
    /// Whether the service drops the changes a full copy replaces, as it
    /// last said (prune-old-work FR-006). None until the first hello that
    /// this build reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drops_replaced: Option<bool>,
}

impl Connection {
    /// When this machine came to this service ([`Connection::arrived_at`]).
    pub fn arrived(&self) -> &str {
        self.arrived_at.as_deref().unwrap_or(&self.connected_at)
    }
}

/// The last disconnect, kept so `sync status` can say why the machine
/// isn't connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disconnect {
    pub at: String,
    pub reason: String,
    /// The service it was connected to.
    pub service_url: String,
    /// The name it had there.
    pub machine_name: String,
    /// The connection it paused (owner decision "Disconnecting is a
    /// pause"): the machine keeps writing as it, in its slot, and records
    /// every write to send when it connects again to the same service.
    #[serde(default)]
    pub paused: Option<Connection>,
    /// The stay on a service this machine left sync from, after the admin
    /// removed it there, which connecting to that service again keeps
    /// ([`Settings::stay`], round 17 of #268's review). None for a pause,
    /// whose connection keeps it, and for a disconnect written before 0.7.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Stay>,
}

/// A machine's stay on a service: the service, by its ID, and when the
/// machine came to it ([`Connection::arrived`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stay {
    pub service_id: String,
    pub arrived_at: String,
}

/// Everything `sync.json` holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub connection: Option<Connection>,
    #[serde(default)]
    pub last_disconnect: Option<Disconnect>,
}

impl Settings {
    /// This machine's stay on the service it's connected to, paused on, or
    /// last left sync from: what a connect to that service again keeps as
    /// its [`Connection::arrived_at`], since the copies stay too. A connect
    /// to another service begins a new stay, as the copies are rebuilt
    /// there (rounds 16 and 17 of #268's review).
    pub fn stay(&self) -> Option<Stay> {
        let disconnect = self.last_disconnect.as_ref();
        match self
            .connection
            .as_ref()
            .or(disconnect.and_then(|disconnect| disconnect.paused.as_ref()))
        {
            Some(connection) => Some(Stay {
                service_id: connection.service.id.clone(),
                arrived_at: connection.arrived().to_owned(),
            }),
            None => disconnect.and_then(|disconnect| disconnect.left.clone()),
        }
    }
}

/// `sync.json` and `sync-token` in one data folder.
#[derive(Debug, Clone)]
pub struct Files {
    dir: PathBuf,
}

impl Files {
    /// The files in the data folder `dir`.
    pub fn in_dir(dir: &Path) -> Files {
        Files {
            dir: dir.to_path_buf(),
        }
    }

    /// The files in the data folder the CLI and the app use.
    pub fn default_location() -> Result<Files> {
        Ok(Files::in_dir(&crate::store::data_dir()?))
    }

    /// The data folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dir.join(SETTINGS_FILE)
    }

    pub fn token_path(&self) -> PathBuf {
        self.dir.join(TOKEN_FILE)
    }

    /// The settings, or the default (not connected) when there is no file.
    pub fn read(&self) -> Result<Settings> {
        let path = self.settings_path();
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
                Error::new(
                    ErrorCode::Storage,
                    format!(
                        "{} isn't valid sync settings ({error}); run `orcnotes sync disconnect --reason <text>` and connect again",
                        path.display()
                    ),
                )
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(error) => Err(error.into()),
        }
    }

    /// The live connection, if this machine is connected.
    pub fn connection(&self) -> Result<Option<Connection>> {
        Ok(self.read()?.connection)
    }

    /// Replaces the settings whole.
    pub fn write(&self, settings: &Settings) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let mut text = serde_json::to_vec_pretty(settings)?;
        text.push(b'\n');
        crate::whole_file::replace(&self.settings_path(), &text)?;
        Ok(())
    }

    /// The machine token, if one is stored.
    pub fn token(&self) -> Result<Option<String>> {
        match std::fs::read_to_string(self.token_path()) {
            Ok(text) => Ok(Some(text.trim().to_owned()).filter(|token| !token.is_empty())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Stores the machine token in a file only its user can read (0600):
    /// the file is written beside it under a temporary name, which is made
    /// with those permissions, then renamed into place.
    pub fn write_token(&self, token: &str) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        crate::whole_file::replace(&self.token_path(), format!("{token}\n").as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(self.token_path(), std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }

    /// Removes the machine token, if there is one.
    pub fn remove_token(&self) -> Result<()> {
        match std::fs::remove_file(self.token_path()) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

/// The connected machine this one writes as, and the machines it knows: its
/// connection's, or, while it's disconnected, the connection it paused,
/// so its writes are still recorded and numbered in its slot. `None` when
/// it has never connected.
pub fn writer(files: &Files) -> Result<Option<crate::sync::scope::Writer>> {
    let settings = files.read()?;
    let paused = settings
        .last_disconnect
        .and_then(|disconnect| disconnect.paused);
    Ok(settings.connection.or(paused).as_ref().map(writer_of))
}

/// The service a paused machine was connected to, whose shares connecting
/// again to it keeps: a preview before reconnecting counts only what that
/// service doesn't have yet. `None` before a first connect.
pub fn paused_service(settings: &Settings) -> Option<&str> {
    settings
        .last_disconnect
        .as_ref()
        .and_then(|disconnect| disconnect.paused.as_ref())
        .map(|paused| paused.service.id.as_str())
}

/// The writer a connection makes this machine.
pub fn writer_of(connection: &Connection) -> crate::sync::scope::Writer {
    let machine = |machine: &Machine| crate::sync::scope::Machine {
        gid: machine.id.clone(),
        name: machine.name.clone(),
        slot: machine.slot,
    };
    crate::sync::scope::Writer {
        this: machine(&connection.machine),
        known: connection.machines.iter().map(machine).collect(),
        service: Some(connection.service.id.clone()),
    }
}

/// The refusal for a write on a machine the admin removed (FR-012).
pub fn machine_removed(connection: &Connection) -> Error {
    Error::new(
        ErrorCode::SyncMachineRemoved,
        format!(
            "this machine, {}, was removed from the sync service at {}, so its writes would never reach your other machines; to keep working here without sync, run `orcnotes sync disconnect --reason <text>`, or add the machine again in the service's web UI and run `orcnotes sync connect {} --token <connect-token>` with its new connect token",
            connection.machine.name, connection.service.url, connection.service.url
        ),
    )
}

/// Refuses a write while the service has removed this machine.
pub fn ensure_not_removed(files: &Files) -> Result<()> {
    match files.connection()? {
        Some(connection) if connection.removed_at.is_some() => Err(machine_removed(&connection)),
        _ => Ok(()),
    }
}
