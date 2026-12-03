//! Sync now (sync-service FR-024): send everything this machine queued and
//! fetch and apply the other machines' operations at once, skipping the 30
//! seconds a failed send waits, and say how many of each, or why it
//! couldn't. `orcnotes sync now` and Settings › Sync's Sync now both run it.

use crate::copies::{self, Stopped};
use orcnotes_core::sync::outbox;
use orcnotes_core::sync::settings::{self, Files};
use orcnotes_core::{Error, ErrorCode, Result};
use orcnotes_sync_client::send::{self, State};
use orcnotes_sync_client::{Failure, Timeouts};

/// What a Sync now did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Synced {
    /// How many of this machine's operations it sent.
    pub sent: u64,
    /// How many operations it received from the service.
    pub received: usize,
    /// How many of them a copy of another machine applied.
    pub applied: usize,
    /// How many of this machine's operations still wait.
    pub waiting: u64,
    /// This machine's cursor after.
    pub seq: i64,
    /// The copies of other machines that stopped, and why.
    pub stopped: Vec<Stopped>,
}

impl Synced {
    /// What it did, as a sentence for the CLI and the app.
    pub fn summary(&self) -> String {
        let operations = |n: u64| if n == 1 { "operation" } else { "operations" };
        let mut text = format!(
            "Sent {} and received {} {}.",
            self.sent,
            self.received,
            operations(self.received as u64)
        );
        if self.waiting > 0 {
            text.push_str(&format!(
                " {} {} still wait to be sent.",
                self.waiting,
                operations(self.waiting)
            ));
        }
        for stopped in &self.stopped {
            text.push_str(&format!(
                " The copy of {} stopped at operation {}: {}.",
                stopped.machine, stopped.seq, stopped.why
            ));
        }
        text
    }
}

/// Sends every operation this machine queued, in sends of up to 100,
/// ignoring the wait after a failed send, then fetches and applies every
/// operation the service holds after this machine's cursor.
pub fn sync_now(files: &Files, timeouts: Timeouts) -> Result<Synced> {
    let current = files.read()?;
    let Some(connection) = current.connection else {
        let why = if current
            .last_disconnect
            .as_ref()
            .is_some_and(|last| last.paused.is_some())
        {
            "this machine is disconnected from its sync service, so its writes wait until it connects again"
        } else {
            "this machine isn't connected to a sync service, so there's nothing to sync"
        };
        return Err(Error::new(
            ErrorCode::SyncNotConnected,
            format!(
                "{why}; connect it with `orcnotes sync connect <url> --token <connect-token>`, using the connect token your sync service's web UI shows for it"
            ),
        ));
    };
    if connection.removed_at.is_some() {
        return Err(settings::machine_removed(&connection));
    }
    let url = connection.service.url.clone();
    let waiting_before = waiting(files)?;
    let mut report;
    loop {
        let before = waiting(files)?;
        report = send::send(files, timeouts, true);
        if let Some(failure) = report.failure.take() {
            return Err(refusal(files, &url, failure, report.waiting));
        }
        if report.state != State::Queued || report.waiting == 0 || report.waiting >= before {
            break;
        }
    }
    let caught = copies::catch_up(files, timeouts).map_err(|error| match error.code {
        ErrorCode::SyncServiceUnreachable => Error::new(
            ErrorCode::SyncServiceUnreachable,
            format!(
                "the sync service at {url} didn't answer when asked for the other machines' operations ({}); what was sent stays sent. Check that {url}/healthz answers ok, then run `orcnotes sync now`",
                error.message
            ),
        ),
        _ => error,
    })?;
    let waiting = waiting(files)?;
    Ok(Synced {
        sent: waiting_before.saturating_sub(waiting),
        received: caught.received,
        applied: caught.applied,
        waiting,
        seq: caught.cursor,
        stopped: caught.stopped,
    })
}

fn waiting(files: &Files) -> Result<u64> {
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if !database.exists() {
        return Ok(0);
    }
    let store = orcnotes_core::Store::open(files.dir())?;
    outbox::waiting(store.connection())
}

/// The refusal for a send the service didn't take: what's queued stays
/// queued.
fn refusal(files: &Files, url: &str, failure: Failure, waiting: u64) -> Error {
    match &failure {
        Failure::Refused { code, .. } if code == "MACHINE_REMOVED" => {
            match files.connection().ok().flatten() {
                Some(connection) => settings::machine_removed(&connection),
                None => Error::new(ErrorCode::SyncMachineRemoved, failure.to_string()),
            }
        }
        Failure::Refused { code, .. } if code == "TOKEN_INVALID" => Error::new(
            ErrorCode::SyncTokenInvalid,
            format!(
                "the sync service at {url} no longer knows this machine's token, which a newer connect replaced; {waiting} operations stay queued. Make a new connect token for this machine in the web UI, run `orcnotes sync disconnect --reason <text>`, then `orcnotes sync connect {url} --token <connect-token>`"
            ),
        ),
        Failure::Unreachable(why) => Error::new(
            ErrorCode::SyncServiceUnreachable,
            format!(
                "the sync service at {url} didn't answer ({why}); the {waiting} operations queued here stay queued, and nothing was fetched. Check that {url}/healthz answers ok, then run `orcnotes sync now`"
            ),
        ),
        other => Error::new(
            ErrorCode::SyncServiceUnreachable,
            format!(
                "{other}; the {waiting} operations queued here stay queued, and nothing was fetched. Run `orcnotes sync status` to see the service, then `orcnotes sync now`"
            ),
        ),
    }
}
