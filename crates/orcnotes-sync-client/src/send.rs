//! Sending the outbox (sync-service FR-017): after each write commits, the
//! CLI sends this machine's unsent operations, up to 100 in one POST, within
//! what's left of the command's network budget (FR-038), at most 1 second of
//! it to connect. A send that fails is never an error:
//! the write stands, its operation stays queued, and the CLI skips the
//! network for 30 seconds, so a service that doesn't answer slows only one
//! write in that time.

use crate::{Budget, Client, Failure, ServiceUrl, Timeouts};
use orcnotes_core::sync::outbox;
use orcnotes_core::sync::settings::Files;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// How long the CLI skips the network after a send fails.
pub const SKIP_AFTER_FAILURE: Duration = Duration::from_secs(30);

/// The most operations one send holds, as the service takes.
pub const PER_SEND: usize = 100;

/// The most operations one catch-up page holds, as the service gives.
pub const CATCH_UP_PAGE: usize = 500;

/// What became of a write's operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Sent: nothing waits.
    Sent,
    /// Kept to send later: the reason says why.
    Queued,
    /// This machine isn't connected to a sync service.
    Off,
}

/// The `sync` field of a write's JSON, and its last text line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub state: State,
    /// The `seq` the service gave the last operation sent.
    pub seq: Option<i64>,
    /// How many operations still wait to be sent.
    pub waiting: u64,
    /// Why they wait, when they do.
    pub reason: Option<String>,
    /// The service's failure, when a send failed, for `sync now` to refuse
    /// with; never part of a write's JSON.
    #[serde(skip)]
    pub failure: Option<Failure>,
}

impl Report {
    fn off() -> Report {
        Report {
            state: State::Off,
            seq: None,
            waiting: 0,
            reason: None,
            failure: None,
        }
    }

    /// Queued for `reason`, when even the sync settings couldn't be read.
    pub fn queued_because(reason: String) -> Report {
        Report {
            state: State::Queued,
            seq: None,
            waiting: 0,
            reason: Some(reason),
            failure: None,
        }
    }

    /// The last text line of a write, or `None` when sync is off, so a
    /// machine that never connected prints what it always did.
    pub fn line(&self) -> Option<String> {
        match self.state {
            State::Off => None,
            State::Sent => Some("Sync: sent.".to_owned()),
            State::Queued => Some(format!(
                "Sync: queued, {} waiting: {}.",
                self.waiting,
                self.reason.as_deref().unwrap_or("not sent yet")
            )),
        }
    }
}

#[derive(Deserialize)]
struct SentOp {
    op: String,
    seq: i64,
}

#[derive(Deserialize)]
struct SendAnswer {
    ops: Vec<SentOp>,
}

impl Client {
    /// `POST /v1/ops` with envelopes as recorded, oldest first.
    fn send_ops(&self, machine_token: &str, envelopes: &[String]) -> Result<SendAnswer, Failure> {
        let body = format!("{{\"ops\":[{}]}}", envelopes.join(","));
        self.send(|agent| {
            agent
                .post(self.url().join("/v1/ops"))
                .header("authorization", format!("Bearer {machine_token}"))
                .header("orcnotes-version", orcnotes_core::VERSION)
                .header(crate::TIME_HEADER, orcnotes_core::clock::system_now())
                .header("content-type", "application/json")
                .send(body.as_str())
        })
    }
}

/// The time limits a send's requests take.
#[derive(Clone, Copy)]
enum Limits<'a> {
    /// The same for every request, as `sync now` and the app keep.
    Fixed(Timeouts),
    /// What's left of a command's budget, started by the send if nothing
    /// before it started it.
    Budget(&'a Budget),
}

impl Limits<'_> {
    fn start(self) {
        if let Limits::Budget(budget) = self {
            budget.start();
        }
    }

    fn next(self) -> Option<Timeouts> {
        match self {
            Limits::Fixed(timeouts) => Some(timeouts),
            Limits::Budget(budget) => budget.timeouts(),
        }
    }
}

/// Sends after a write: [`send`] within what's left of the command's
/// network `budget`, which the send starts if no step before it did,
/// skipping the network for [`SKIP_AFTER_FAILURE`] after a failed send.
pub fn after_write(files: &Files, budget: &Budget) -> Report {
    match try_send(files, Limits::Budget(budget), false, AFTER_WRITE_BYTES) {
        Ok(report) => report,
        Err(error) => Report {
            state: State::Queued,
            seq: None,
            waiting: waiting(files),
            reason: Some(error.message),
            failure: None,
        },
    }
}

/// The most bytes a send after a write holds, so a slow link still sends
/// within the write's 1.5 seconds; `sync now` and the app send up to
/// [`SEND_BYTES`] at once (review round 2 of PR #101).
pub const AFTER_WRITE_BYTES: usize = 256 * 1024 + 4 * 1024;

/// Sends this machine's unsent operations, up to [`PER_SEND`] in one POST,
/// within `timeouts`, and says what became of them. Never an error: what
/// couldn't be sent stays queued, with the reason. `ignore_skip` sends even
/// within [`SKIP_AFTER_FAILURE`] of a failed send.
pub fn send(files: &Files, timeouts: Timeouts, ignore_skip: bool) -> Report {
    match try_send(files, Limits::Fixed(timeouts), ignore_skip, SEND_BYTES) {
        Ok(report) => report,
        Err(error) => Report {
            state: State::Queued,
            seq: None,
            waiting: waiting(files),
            reason: Some(error.message),
            failure: None,
        },
    }
}

fn waiting(files: &Files) -> u64 {
    open(files)
        .and_then(|store| outbox::waiting(store.connection()))
        .unwrap_or(0)
}

fn open(files: &Files) -> orcnotes_core::Result<orcnotes_core::Store> {
    orcnotes_core::Store::open(files.dir())
}

fn queued(waiting: u64, reason: String) -> Report {
    Report {
        state: State::Queued,
        seq: None,
        waiting,
        reason: Some(reason),
        failure: None,
    }
}

fn try_send(
    files: &Files,
    limits: Limits<'_>,
    ignore_skip: bool,
    max_bytes: usize,
) -> orcnotes_core::Result<Report> {
    let settings = files.read()?;
    let Some(connection) = settings.connection else {
        if settings
            .last_disconnect
            .as_ref()
            .is_some_and(|last| last.paused.is_some())
        {
            let store = open(files)?;
            let waiting = outbox::waiting(store.connection())?;
            return Ok(queued(
                waiting,
                "this machine is disconnected, so it sends them when it connects again".to_owned(),
            ));
        }
        return Ok(Report::off());
    };
    // The first network step: reading the outbox and recording a failure
    // count against the budget too (FR-038).
    limits.start();
    let mut store = open(files)?;
    let waiting_now = outbox::waiting(store.connection())?;
    if connection.removed_at.is_some() {
        return Ok(queued(
            waiting_now,
            "the admin removed this machine from the sync service".to_owned(),
        ));
    }
    let Some(token) = files.token()? else {
        return Ok(queued(
            waiting_now,
            "this machine has no token; run `orcnotes sync status`".to_owned(),
        ));
    };
    if !ignore_skip && let Some(failed) = outbox::send_failed_at(store.connection())? {
        let since = orcnotes_core::clock::seconds_since(&failed).unwrap_or(i64::MAX);
        if (0..SKIP_AFTER_FAILURE.as_secs() as i64).contains(&since) {
            return Ok(queued(
                waiting_now,
                format!(
                    "a send failed {since} seconds ago, so this write skipped the network; the next write after {} seconds sends them, or run `orcnotes sync now`",
                    SKIP_AFTER_FAILURE.as_secs()
                ),
            ));
        }
    }
    // An operation too large for the service goes in parts, as 0.4.0's
    // connect snapshot must (review B H1 of PR #101).
    let machine = connection.machine.id.clone();
    store.write(|tx| {
        // Before anything reaches the service, this identity's service is
        // recorded, as a connection made before the record existed has none
        // (workspace-rename FR-004, workspace-delete FR-015).
        orcnotes_core::sync::identity::record(tx, &machine, &connection.service.id)?;
        outbox::split_oversized(tx, &machine).map(|_| ())
    })?;
    let url = ServiceUrl::parse(&connection.service.url)
        .map_err(|why| orcnotes_core::Error::new(orcnotes_core::ErrorCode::Storage, why))?;
    let now = orcnotes_core::clock::system_now();
    let mut cap = PER_SEND;
    let mut resent_after_gap = false;
    loop {
        let unsent = outbox::unsent(store.connection(), &machine, PER_SEND)?;
        let waiting_now = outbox::waiting(store.connection())?;
        if unsent.is_empty() {
            return Ok(Report {
                state: if waiting_now == 0 {
                    State::Sent
                } else {
                    State::Queued
                },
                seq: None,
                waiting: waiting_now,
                reason: (waiting_now > 0)
                    .then(|| "they were recorded by another identity".to_owned()),
                failure: None,
            });
        }
        let Some(timeouts) = limits.next() else {
            return Ok(queued(
                waiting_now,
                format!(
                    "this command's {} seconds on the network ran out before its send; the next write sends them, or run `orcnotes sync now`",
                    Budget::PER_COMMAND.as_secs_f64()
                ),
            ));
        };
        let envelopes = batch(&unsent, cap, max_bytes);
        match Client::new(&url, timeouts).send_ops(&token, &envelopes) {
            Ok(answer) => {
                let sent: Vec<(String, i64)> =
                    answer.ops.into_iter().map(|op| (op.op, op.seq)).collect();
                let seq = sent.last().map(|(_, seq)| *seq);
                store.write(|tx| {
                    outbox::mark_sent(tx, &sent, &now)?;
                    outbox::set_send_failed_at(tx, None)
                })?;
                let waiting = outbox::waiting(store.connection())?;
                return Ok(Report {
                    state: if waiting == 0 {
                        State::Sent
                    } else {
                        State::Queued
                    },
                    seq,
                    waiting,
                    reason: (waiting > 0).then(|| {
                        format!("a send holds at most {PER_SEND} operations and {max_bytes} bytes; the next write sends more, or run `orcnotes sync now`")
                    }),
                    failure: None,
                });
            }
            // A proxy or the service found the send too big: half as many.
            Err(Failure::Refused {
                status: 413, code, ..
            }) if code != "OP_TOO_LARGE" && envelopes.len() > 1 => {
                cap = (envelopes.len() / 2).max(1);
            }
            // The service lost what it had, as after a restore from a backup
            // (review B M2): send again from what it expects.
            Err(Failure::Refused { code, details, .. })
                if code == "SEQ_GAP" && !resent_after_gap =>
            {
                let expected = details
                    .as_ref()
                    .and_then(|details| details["expected"].as_i64())
                    .unwrap_or(i64::MAX);
                let resent = store.write(|tx| outbox::resend_from(tx, &machine, expected))?;
                if resent == 0 {
                    return failed(
                        &mut store,
                        files,
                        &now,
                        waiting_now,
                        Failure::Refused {
                            status: 409,
                            code,
                            message: format!(
                                "the service expects machine_seq {expected}, which this machine never sent"
                            ),
                            retried: false,
                            details,
                        },
                    );
                }
                resent_after_gap = true;
            }
            Err(failure) => return failed(&mut store, files, &now, waiting_now, failure),
        }
    }
}

/// The most bytes one send holds, under the service's 2 MiB, with room for
/// the wrapper.
pub const SEND_BYTES: usize = 2 * 1024 * 1024 - 64 * 1024;

/// The oldest of `unsent`, up to `cap` and `max_bytes` together, and at
/// least one, which is never over the service's 256 KiB.
fn batch(unsent: &[outbox::Unsent], cap: usize, max_bytes: usize) -> Vec<String> {
    let mut total = 0;
    let mut envelopes = Vec::new();
    for op in unsent.iter().take(cap) {
        if !envelopes.is_empty() && total + op.envelope.len() + 1 > max_bytes {
            break;
        }
        total += op.envelope.len() + 1;
        envelopes.push(op.envelope.clone());
    }
    envelopes
}

/// Whether waiting can't fix `failure`: the service refused what it was
/// sent, so sending it again unchanged would be refused again.
pub fn permanent(failure: &Failure) -> bool {
    matches!(
        failure,
        Failure::Refused { code, .. } if [
            "OP_TOO_LARGE",
            "UNSUPPORTED_OPERATION",
            "UNKNOWN_KIND",
            "INVALID_OPERATION",
            "OP_CONFLICT",
            "SEQ_CONFLICT",
            "SEQ_GAP",
            "OP_MACHINE_MISMATCH",
            "TOO_MANY_OPS",
            "INVALID_REQUEST",
            // A delete of a workspace another machine first sent, or that
            // the service can't erase as sent (workspace-delete FR-012): the
            // person settles it.
            "WORKSPACE_ON_OTHER_MACHINE",
            "WORKSPACE_UNKNOWN",
            "SCRUBBED_REFUSED",
        ]
        .contains(&code.as_str())
    )
}

/// A failed send: what's queued stays queued; a failure waiting may fix,
/// such as an unreachable service, also starts the wait.
fn failed(
    store: &mut orcnotes_core::Store,
    files: &Files,
    now: &str,
    waiting: u64,
    failure: Failure,
) -> orcnotes_core::Result<Report> {
    if !permanent(&failure) {
        store.write(|tx| outbox::set_send_failed_at(tx, Some(now)))?;
    }
    if let Failure::Refused { code, .. } = &failure
        && code == "MACHINE_REMOVED"
    {
        crate::connection::mark_removed(files)?;
    }
    Ok(Report {
        failure: Some(failure.clone()),
        ..queued(waiting, reason(&failure))
    })
}

/// Why a send failed, as the CLI's line says it.
fn reason(failure: &Failure) -> String {
    match failure {
        Failure::Unreachable(why) => format!("the sync service didn't answer ({why})"),
        Failure::Refused { code, .. } if code == "MACHINE_REMOVED" => {
            "the admin removed this machine from the sync service".to_owned()
        }
        Failure::Refused { code, .. } if code == "TOKEN_INVALID" => {
            "the sync service no longer knows this machine's token; run `orcnotes sync status`"
                .to_owned()
        }
        Failure::Refused { code, message, .. } if permanent(failure) => format!(
            "the sync service refused them ({code}: {message}); writes keep trying, and `orcnotes sync now` says what to do"
        ),
        Failure::Refused { code, message, .. } => {
            format!("the sync service refused them ({code}: {message})")
        }
        Failure::Invalid(why) => format!("the sync service's answer wasn't understood ({why})"),
    }
}

/// Marks again as unsent what this machine sent that the service no longer
/// holds: `service_seq` is the highest `machine_seq` of this machine the
/// service holds, as its `hello` says. A service restored from an earlier
/// backup lost the rest, and a machine with nothing queued would never meet
/// the `SEQ_GAP` that says so (review round 2 of PR #101). Returns how many
/// it marked.
pub fn resend_lost(files: &Files, service_seq: i64) -> orcnotes_core::Result<usize> {
    let Some(connection) = files.connection()? else {
        return Ok(0);
    };
    let mut store = open(files)?;
    let machine = connection.machine.id;
    store.write(|tx| outbox::resend_from(tx, &machine, service_seq + 1))
}

/// Asks the service for this machine's highest `machine_seq` it holds and
/// marks what it lost as unsent ([`resend_lost`]). Returns how many.
pub fn recover_lost(files: &Files, timeouts: Timeouts) -> Result<usize, Failure> {
    let local = |error: orcnotes_core::Error| Failure::Invalid(error.message);
    let Some(connection) = files.connection().map_err(local)? else {
        return Ok(0);
    };
    let Some(token) = files.token().map_err(local)? else {
        return Ok(0);
    };
    let url = ServiceUrl::parse(&connection.service.url).map_err(Failure::Invalid)?;
    let hello = Client::new(&url, timeouts).hello(&token)?;
    // The service's list of machines comes with it; keep it (review round 2
    // of PR #142, M1).
    crate::connection::save_machines(
        files,
        &connection.service.id,
        &connection.machine.id,
        &hello.machines,
        Some(hello.service.last_seq),
    )
    .map_err(local)?;
    match hello.machine.machine_seq {
        Some(service_seq) => resend_lost(files, service_seq).map_err(local),
        None => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A workspace's rename the service refused as another machine's
    /// (workspace-rename FR-013) stays refused however long the machine
    /// waits, so it stays queued and says why, without the wait.
    #[test]
    fn given_a_refusal_as_another_machines_workspace_then_it_is_permanent() {
        let failure = Failure::Refused {
            status: 403,
            code: "WORKSPACE_ON_OTHER_MACHINE".to_owned(),
            message: "only that machine renames it".to_owned(),
            retried: false,
            details: None,
        };
        assert!(permanent(&failure));
    }
}
