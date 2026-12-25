//! Sync now (sync-service FR-024): send everything this machine queued and
//! fetch and apply the other machines' operations at once, skipping the 30
//! seconds a failed send waits, and say how many of each, or why it
//! couldn't. `orcnotes sync now` and Settings › Sync's Sync now both run it.

use crate::copies::{self, Retrying, Stopped};
use orcnotes_core::sync::SHARING;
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
    /// The copies of other machines that are stopped, and why.
    pub stopped: Vec<Stopped>,
    /// The copies waiting to apply their machine's delete again, because
    /// writing this machine's own database failed, and why.
    pub retrying: Vec<Retrying>,
    /// The deletes this run ignored, each saying which: another machine's
    /// delete of a workspace its copy doesn't hold (workspace-delete
    /// FR-011).
    pub ignored: Vec<String>,
    /// Whether it rebuilt every copy, because the service no longer held
    /// the operation at this machine's cursor, as after a restore.
    pub rebuilt: bool,
    /// How many of this machine's sent operations it marked to send again,
    /// because the service no longer held them.
    pub resent: usize,
    /// How many workspaces it sent a full copy of, because of their many
    /// changes since the last one (prune-old-work FR-005).
    pub copied: usize,
    /// How many of this machine's old changes the service dropped, which its
    /// full copies replace.
    pub dropped: u64,
    /// Why the service refused to drop them, for the app's log; `sync status`
    /// says it to an agent.
    #[serde(skip)]
    pub refused: Option<String>,
    /// The machines' names by ID, as the service last listed them, for the
    /// text.
    #[serde(skip)]
    pub names: std::collections::BTreeMap<String, String>,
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
        if self.resent > 0 {
            text.push_str(&format!(
                " The sync service had lost {} of this machine's {}, which it sent again.",
                self.resent,
                operations(self.resent as u64)
            ));
        }
        if self.rebuilt {
            text.push_str(" The sync service no longer held what this machine had seen, so it rebuilt its copies of the other machines.");
        }
        if self.waiting > 0 {
            let verb = if self.waiting == 1 { "waits" } else { "wait" };
            text.push_str(&format!(
                " {} {} still {verb} to be sent.",
                self.waiting,
                operations(self.waiting)
            ));
        }
        if self.dropped > 0 {
            let changes = if self.dropped == 1 {
                "change"
            } else {
                "changes"
            };
            text.push_str(&format!(
                " The sync service dropped {} old {changes} that this machine's full copy replaces.",
                self.dropped
            ));
        }
        for stopped in &self.stopped {
            let name = self
                .names
                .get(&stopped.machine)
                .map_or(stopped.machine.as_str(), String::as_str);
            text.push(' ');
            text.push_str(&stopped.line(name));
        }
        for retrying in &self.retrying {
            text.push_str(&format!(" {}", retrying_line(retrying)));
        }
        for ignored in &self.ignored {
            text.push_str(&format!(" Ignored {ignored}."));
        }
        text
    }
}

/// Says that the copy `retrying` names waits to apply its machine's delete
/// again, and why, for `sync now` and `sync status`.
pub fn retrying_line(retrying: &Retrying) -> String {
    format!(
        "The copy of the machine {} waits to apply the delete at operation {} again, at the next sync: writing this machine's own database failed ({} of {} tries): {}.",
        retrying.machine,
        retrying.seq,
        retrying.tries,
        copies::DELETE_TRIES,
        retrying.why
    )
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
    // Which machine this is, before any copy takes in its instructions
    // (issue #173).
    copies::know_this_machine(
        files.dir(),
        &connection.machine.id,
        &connection.machine.name,
    )?;
    // What this machine wrote after it left sync goes in a share before
    // anything arrives (issue #285).
    if SHARING {
        crate::linked::rejoin(files.dir())?;
    }
    // What the service lost, as after a restore from an earlier backup, is
    // sent again, even with nothing new queued (review round 2 of PR #101).
    let resent = send::recover_lost(files, timeouts)
        .map_err(|failure| refusal(files, &url, failure, None))?;
    // Read after what the service lost was marked unsent, so `sent` counts
    // each operation once (review round 3).
    let waiting_before = waiting(files)?;
    let mut report;
    loop {
        let before = waiting(files)?;
        report = send::send(files, timeouts, true);
        if let Some(failure) = report.failure.take() {
            return Err(refusal(files, &url, failure, Some(report.waiting)));
        }
        if report.state != State::Queued || report.waiting == 0 || report.waiting >= before {
            break;
        }
    }
    // A copy another version stopped starts again from the first
    // operation, so one this version can read or apply goes on.
    copies::restart_stopped(files, timeouts)?;
    let queued = waiting(files)?;
    let mut caught = copies::catch_up(files, timeouts)?;
    if let Some(stop) = &caught.update_required {
        return Err(update_required(files, stop));
    }
    // Caught up, this machine shares what waited for it to catch up on a
    // service it returned to (the owner's decision of 2026-12-17).
    let shared = if SHARING {
        crate::linked::share_due(files.dir())?
    } else {
        0
    };
    // What the catch-up recorded goes now too, as a linked workspace's
    // `workspace.link` once another service's first snapshot of it replaced
    // it here (sync-service FR-041), and counts as sent. The catch-up went
    // through, so a send that fails here only leaves it waiting, for the
    // next send, as a write's own send does (#251's review, L4).
    let recorded = waiting(files)?;
    let mut sent_after = 0;
    if recorded > queued {
        send::send(files, timeouts, true);
        let left = waiting(files)?;
        sent_after += recorded.saturating_sub(left);
        // The shares it just sent come back once more, so this one `sync
        // now` takes back its own share of a workspace it links, which a
        // write to it waits for, and the refusal's "run `orcnotes sync
        // now`, then write again" holds even when the next command skips
        // its catch-up, as while an app is live or within 30 seconds of a
        // failed request (round 4 of #268's review, N4). What that records
        // goes too.
        if shared > 0 && left < recorded {
            let again = copies::catch_up(files, timeouts)?;
            if let Some(stop) = &again.update_required {
                return Err(update_required(files, stop));
            }
            caught.received += again.received;
            caught.applied += again.applied;
            caught.cursor = again.cursor;
            caught.rebuilt |= again.rebuilt;
            caught.ignored.extend(again.ignored);
            let before = waiting(files)?;
            if before > left {
                send::send(files, timeouts, true);
            }
            sent_after += before.saturating_sub(waiting(files)?);
        }
    }
    // A round the service refuses or doesn't answer fails nothing here: the
    // next run goes on with it, and `sync status` says what holds it back.
    let round = orcnotes_sync_client::full_copies::run(files, timeouts)?;
    sent_after += round.sent;
    // The copies it just sent come back, as every operation does. Taken now,
    // they don't use up the next command's 1.5 seconds; if this fails, the
    // next commands and syncs go on with it.
    if round.sent > 0
        && let Ok(again) = copies::catch_up(files, timeouts)
    {
        caught.received += again.received;
        caught.applied += again.applied;
        caught.cursor = again.cursor;
        caught.rebuilt |= again.rebuilt;
        caught.ignored.extend(again.ignored);
    }
    let waiting = waiting(files)?;
    Ok(Synced {
        sent: waiting_before.saturating_sub(queued) + sent_after,
        received: caught.received,
        applied: caught.applied,
        waiting,
        seq: caught.cursor,
        // Every copy still stopped, not only those this run stopped, so the
        // reason shows each time.
        stopped: copies::stopped(files.dir())?,
        retrying: copies::retrying(files.dir())?,
        ignored: caught.ignored,
        rebuilt: caught.rebuilt,
        resent,
        copied: round.copied,
        dropped: round.dropped,
        refused: round.refused,
        names: files
            .connection()?
            .map(|connection| {
                connection
                    .machines
                    .into_iter()
                    .map(|machine| (machine.id, machine.name))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// The refusal for a machine stopped at `stop`, an operation this build
/// can't read (sync-service FR-021, FR-050): which operation, whose, and
/// why, that nothing after it applies here until Orc Notes is updated while
/// this machine's own writes still send, and how to update and go on.
pub fn update_required(files: &Files, stop: &copies::UpdateRequired) -> Error {
    let name = files
        .connection()
        .ok()
        .flatten()
        .and_then(|connection| {
            connection
                .machines
                .into_iter()
                .find(|machine| machine.id == stop.machine)
                .map(|machine| machine.name)
        })
        .unwrap_or_else(|| stop.machine.clone());
    let kind = if stop.kind.is_empty() {
        "operation".to_owned()
    } else {
        format!("`{}`", stop.kind)
    };
    Error::new(
        ErrorCode::SyncUpdateRequired,
        format!(
            "this machine stopped at the sync service's operation {}, {name}'s {kind}, which this build of Orc Notes ({}) can't read: {}. Nothing after it applies here until Orc Notes is updated, in this machine's workspaces or its copies of the other machines, and this machine's own writes still send. To go on, {}, then run `orcnotes sync now`, which goes on from there",
            stop.seq,
            orcnotes_core::VERSION,
            stop.why,
            orcnotes_core::updates::newest_release_advice(orcnotes_core::updates::DELIVERY),
        ),
    )
    .with_details(serde_json::json!({
        "seq": stop.seq,
        "op": stop.op,
        "machine": stop.machine,
        "kind": stop.kind,
        "version": stop.version,
    }))
}

fn waiting(files: &Files) -> Result<u64> {
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if !database.exists() {
        return Ok(0);
    }
    let store = orcnotes_core::Store::open(files.dir())?;
    outbox::waiting(store.connection())
}

/// The refusal for a request the service didn't answer as asked, sending
/// or fetching (review A M3 of PR #101). `waiting` is how many of this
/// machine's operations stay queued, when it was sending.
pub(crate) fn refusal(files: &Files, url: &str, failure: Failure, waiting: Option<u64>) -> Error {
    let kept = match waiting {
        Some(1) => "the 1 operation queued here stays queued".to_owned(),
        Some(n) => format!("the {n} operations queued here stay queued"),
        None => "what was sent stays sent".to_owned(),
    };
    match &failure {
        Failure::Refused { code, .. } if code == "MACHINE_REMOVED" => {
            // Writes refuse from now on, until it disconnects or connects
            // again, as when a send meets it.
            let _ = orcnotes_sync_client::connection::mark_removed(files);
            match files.connection().ok().flatten() {
                Some(connection) => settings::machine_removed(&connection),
                None => Error::new(ErrorCode::SyncMachineRemoved, failure.to_string()),
            }
        }
        Failure::Refused { code, .. } if code == "TOKEN_INVALID" => Error::new(
            ErrorCode::SyncTokenInvalid,
            format!(
                "the sync service at {url} no longer knows this machine's token, which a newer connect replaced; {kept}. Make a new connect token for this machine in the web UI, run `orcnotes sync disconnect --reason <text>`, then `orcnotes sync connect {url} --token <connect-token>`"
            ),
        ),
        Failure::Refused { code, message, .. } if send::permanent(&failure) => {
            let fix = match code.as_str() {
                "UNSUPPORTED_OPERATION" | "UNKNOWN_KIND" | "INVALID_OPERATION" => format!(
                    "the service is older than this machine's Orc Notes {}: upgrade the sync service to it or later (docs/operations/sync-service.md, Upgrade), then run `orcnotes sync now`",
                    orcnotes_core::VERSION
                ),
                "WORKSPACE_ON_OTHER_MACHINE" => "the service holds another machine as the first sender of the workspace this machine deleted, so it won't erase it there; ask the user what to do, since only they settle it until sync decides who owns a workspace".to_owned(),
                "SEQ_CONFLICT" => format!(
                    "if this machine's database was restored from an earlier backup, so it lacks changes it already sent, ask the user to remove this machine in the sync service's web UI and add it again. Then run `orcnotes sync status`, which notices the removal, and `orcnotes sync connect {url} --token <connect-token>` with the new token: that shares its workspaces again as they are here, except any deleted after the backup, and the other machines keep what it had sent before, read-only. If nothing was restored, run `orcnotes sync status`, and report it with that output at https://github.com/Hexsis-LLC/orc-notes/issues"
                ),
                _ => "this machine and the service disagree about what it sent; run `orcnotes sync status`, and report it with that output at https://github.com/Hexsis-LLC/orc-notes/issues".to_owned(),
            };
            Error::new(
                ErrorCode::SyncOperationRefused,
                format!("the sync service at {url} refused an operation ({code}: {message}); {kept}, and writes keep trying. To fix it, {fix}"),
            )
            .with_details(serde_json::json!({ "service_code": code }))
        }
        Failure::Unreachable(why) => Error::new(
            ErrorCode::SyncServiceUnreachable,
            format!(
                "the sync service at {url} didn't answer ({why}); {kept}. Check that {url}/healthz answers ok, then run `orcnotes sync now`"
            ),
        ),
        Failure::TooLarge => Error::new(
            ErrorCode::SyncServiceUnreachable,
            format!(
                "{failure}; {kept}. Check that {url} is the sync service's address and that {url}/healthz answers ok, update Orc Notes here if the service is newer, then run `orcnotes sync now`"
            ),
        ),
        other => Error::new(
            ErrorCode::SyncServiceUnreachable,
            format!(
                "{other}; {kept}. Check that {url}/healthz answers ok, then run `orcnotes sync now`"
            ),
        ),
    }
}
