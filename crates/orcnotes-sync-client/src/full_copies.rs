//! A round of full copies, from this machine to the service's drop of the
//! changes they replace (prune-old-work FR-005 to FR-007). The core judges
//! and records ([`orcnotes_core::sync::full_copy`]); this sends and asks.
//! `orcnotes sync now` and the app's sync worker run it once they've caught
//! up; an ordinary write never does.

use crate::in_a_test::end_here_in_a_test;
use crate::{Client, Dropped, Failure, ServiceUrl, Timeouts, send};
use orcnotes_core::sync::full_copy::{self, Ask};
use orcnotes_core::sync::outbox;
use orcnotes_core::sync::settings::{Connection, Files};

/// What [`run`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Round {
    /// How many workspaces it recorded a full copy of.
    pub copied: usize,
    /// How many of this machine's operations it sent.
    pub sent: u64,
    /// How many old changes the service dropped.
    pub dropped: u64,
    /// The service's refusal of the ask, as `<code>: <message>`.
    pub refused: Option<String>,
    /// Why it stopped before the service confirmed. The next run goes on
    /// from there.
    pub stopped: Option<String>,
}

/// Takes this machine's round as far as it goes now: records one if it's
/// due, sends what it recorded, asks the service to drop what the copies
/// replace, and empties that here once the service confirms. Each step
/// starts from what the database says, so a run that ends at any point is
/// finished by the next.
pub fn run(files: &Files, timeouts: Timeouts) -> orcnotes_core::Result<Round> {
    let mut round = Round::default();
    let Some(connection) = files.connection()? else {
        return Ok(round);
    };
    // Read with the connection: the machine may connect to another service
    // while the round is sent.
    let token = files.token();
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if connection.removed_at.is_some() || !database.exists() {
        return Ok(round);
    }
    let mut store = orcnotes_core::Store::open(files.dir())?;
    if let Some(copied) = full_copy::record_due(&mut store, &connection)? {
        end_here_in_a_test("round:recorded");
        round.copied = copied;
        let before = outbox::waiting(store.connection())?;
        round.stopped = send_all(files, timeouts)?;
        round.sent = before.saturating_sub(outbox::waiting(store.connection())?);
    }
    let Some(ask) = store.read(|conn| full_copy::next_ask(conn, &connection))? else {
        return Ok(round);
    };
    match drop_replaced(token, &connection, &ask, timeouts) {
        Ok(dropped) => {
            end_here_in_a_test("round:dropped");
            full_copy::confirm(&mut store, &connection, &ask)?;
            end_here_in_a_test("round:emptied");
            round.dropped = dropped.dropped;
        }
        Err(Failure::Refused {
            status: 400 | 409,
            code,
            message,
            details,
            ..
        }) => {
            let details = details.as_ref();
            full_copy::refuse(&mut store, &connection, &ask, &code, &message, details)?;
            round.refused = Some(format!("{code}: {message}"));
        }
        // Anything else may pass, such as a service that didn't answer.
        Err(failure) => round.stopped = Some(failure.to_string()),
    }
    Ok(round)
}

/// Sends everything queued, a send at a time, and says why when some of it
/// still waits.
fn send_all(files: &Files, timeouts: Timeouts) -> orcnotes_core::Result<Option<String>> {
    let mut before = u64::MAX;
    loop {
        let report = send::send(files, timeouts, true);
        end_here_in_a_test("round:sent");
        if report.failure.is_some() || report.waiting == 0 || report.waiting >= before {
            return Ok(report.reason);
        }
        before = report.waiting;
    }
}

fn drop_replaced(
    token: orcnotes_core::Result<Option<String>>,
    connection: &Connection,
    ask: &Ask,
    timeouts: Timeouts,
) -> Result<Dropped, Failure> {
    let invalid = |error: orcnotes_core::Error| Failure::Invalid(error.message);
    let token = token
        .map_err(invalid)?
        .ok_or_else(|| Failure::Invalid("this machine has no token".to_owned()))?;
    let url = ServiceUrl::parse(&connection.service.url).map_err(Failure::Invalid)?;
    Client::new(&url, timeouts).drop_replaced(&token, ask)
}
