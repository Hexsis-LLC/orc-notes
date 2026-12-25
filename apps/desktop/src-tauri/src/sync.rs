//! The app's sync worker (sync-service FR-013): on a connected machine it
//! holds the live stream to the owner's sync service on a thread of its own,
//! reconnecting after 1, 2, 4 … up to 30 seconds, and after 40 seconds of
//! silence, and keeps every machine's status for Settings › Sync. Every
//! request is made in Rust, through the client the CLI shares; the webview
//! only reads what this keeps (ADR 0007, ADR 0016).
//!
//! On a machine that isn't connected it waits and makes no request. From
//! phase 3 it also moves work (FR-017, FR-018): before its stream opens it
//! catches up as `sync now` does, a page of 500 operations at a time, each
//! other machine's applied into a read-only copy of that machine
//! ([`orcnotes::copies`]), reporting its cursor once a page; then it asks the
//! stream for every operation after that cursor and applies each as it comes.
//! After each page, when its stream goes live, and at each keep-alive while
//! anything waits, it sends what this machine queued. While it catches up
//! and while it's live it holds `sync-live.lock` in the data folder, so the
//! CLI can tell an app is keeping this machine up to date. What it can't save
//! here, as on a full disk, comes again after the same waits as a dropped
//! stream's.
//!
//! It follows the settings files, not only the app's own commands: the
//! data-folder watcher tells it when `sync.json` or `sync-token` changed,
//! so a connect or a disconnect made with the CLI opens or drops its stream
//! too ([`SyncWorker::settings_files_changed`]).

use orcnotes::copies;
use orcnotes_core::clock;
use orcnotes_core::sync::settings::{Connection, Files};
use orcnotes_sync_client::connection;
use orcnotes_sync_client::stream::{self, Item};
use orcnotes_sync_client::{Failure, Hello, MachineView, ServiceUrl};
use serde::Serialize;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// The longest wait before reconnecting.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// How often this machine may report its cursor while operations come on the
/// stream, so its reports never use up what the service lets it ask (20
/// requests a second, in bursts of 100), which its own writes need too: at
/// once for the first few, then one a second. The next operation or
/// keep-alive reports what one left out.
struct ReportPace {
    left: u32,
    filled: std::time::Instant,
}

impl ReportPace {
    const BURST: u32 = 5;
    const APART: Duration = Duration::from_secs(1);

    fn new() -> ReportPace {
        ReportPace {
            left: ReportPace::BURST,
            filled: std::time::Instant::now(),
        }
    }

    /// Whether a report may go now, `now` being the time; it counts as made.
    fn allows(&mut self, now: std::time::Instant) -> bool {
        let earned = now.duration_since(self.filled).as_secs() / ReportPace::APART.as_secs();
        if earned > 0 {
            self.filled = now;
            self.left = u32::try_from(earned)
                .unwrap_or(u32::MAX)
                .saturating_add(self.left)
                .min(ReportPace::BURST);
        }
        let allowed = self.left > 0;
        self.left = self.left.saturating_sub(1);
        allowed
    }
}

/// How long to wait before the `attempt`th reconnect in a row, counted from
/// 1: 1, 2, 4, 8, 16, then 30 seconds.
pub fn backoff(attempt: u32) -> Duration {
    let seconds = 1u64
        .checked_shl(attempt.saturating_sub(1))
        .unwrap_or(u64::MAX);
    Duration::from_secs(seconds).min(MAX_BACKOFF)
}

/// What the sync settings in the data folder `dir` hold, summed up: a hash
/// of `sync.json` and `sync-token`, a missing file counting as different
/// from an empty one. Two reads that give the same sum read the same
/// settings.
pub fn settings_held(dir: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    for file in [
        orcnotes_core::sync::settings::SETTINGS_FILE,
        orcnotes_core::sync::settings::TOKEN_FILE,
    ] {
        std::fs::read(dir.join(file)).ok().hash(&mut hasher);
    }
    hasher.finish()
}

/// Where the live stream stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Stream {
    /// This machine isn't connected; nothing is requested.
    Off,
    /// Opening the stream.
    Connecting,
    /// Saving what the service held for this machine, a page at a time,
    /// before the stream opens; at least one page is saved.
    CatchingUp,
    /// The stream is open: this machine shows as Live.
    Live { since: String },
    /// The stream dropped or couldn't open; it opens again after a wait.
    Retrying { why: String, retry_in_seconds: u64 },
    /// Another machine's work couldn't be saved here; it comes again after a
    /// wait.
    Unsaved { why: String, retry_in_seconds: u64 },
    /// The admin removed this machine; writes refuse until it disconnects
    /// or connects again.
    Removed,
    /// The service no longer knows this machine's token: a newer connect
    /// replaced it.
    TokenReplaced,
    /// Connected before the CLI has created the database, as from Settings ›
    /// Sync on a fresh install, or while it's at a schema older than the
    /// app's own, until the CLI migrates it (issue #214). The app never
    /// creates or migrates it (ADR 0007), so nothing is requested until the
    /// CLI has.
    WaitingForDatabase,
}

/// How often a worker waiting for the database looks for it again, besides
/// the watcher's wake when it appears.
const DATABASE_LOOK: Duration = Duration::from_secs(2);

/// Whether the database is one only the CLI may open read-write yet: missing,
/// or at a schema older than the app's own, whether or not the app still
/// reads it, as when the CLI has created the file and not yet committed its
/// migrations, or after an update of the app until the next CLI command.
/// Opening it read-write would create or migrate it, which the app never does
/// (ADR 0007), so the worker and Sync now wait for the CLI (issue #214). A
/// newer database is left to the read-write store's own refusal.
pub fn awaits_the_cli(status: &orcnotes_core::read_only::DatabaseStatus) -> bool {
    use orcnotes_core::read_only::DatabaseState;
    match status.state {
        DatabaseState::Missing | DatabaseState::Older => true,
        DatabaseState::Ready => status.schema_version < Some(status.app_schema_version),
        DatabaseState::Newer => false,
    }
}

/// Whether the database is at the app's own schema, the only one Sync now
/// opens read-write; anything else is refused with the app's own advice for
/// that state (issue #214).
pub fn at_the_apps_schema(status: &orcnotes_core::read_only::DatabaseStatus) -> bool {
    status.state == orcnotes_core::read_only::DatabaseState::Ready
        && status.schema_version == Some(status.app_schema_version)
}

/// What the worker knows, for `sync_status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Live {
    pub stream: Stream,
    /// Every machine, as the service last sent it.
    pub machines: Vec<MachineView>,
    /// The service's version, from its last `hello`.
    pub service_version: Option<String>,
    /// How many seconds this machine's clock is ahead of the service's, from
    /// its last `hello`; Settings › Sync warns past a minute.
    pub skew_seconds: Option<i64>,
    /// The other machines' copies that stopped at an operation they couldn't
    /// apply, and why.
    pub stopped: Vec<copies::Stopped>,
}

impl Default for Live {
    fn default() -> Self {
        Live {
            stream: Stream::Off,
            machines: Vec::new(),
            service_version: None,
            skew_seconds: None,
            stopped: Vec::new(),
        }
    }
}

/// The file a live app holds locked in the data folder, so the CLI takes no
/// catch-up before a command while the worker applies what arrives.
pub const LIVE_LOCK: &str = copies::LIVE_LOCK;

#[derive(Default)]
struct Shared {
    live: Mutex<Live>,
    /// Bumped by a connect or a disconnect, which the worker answers by
    /// dropping its stream and reading the settings again.
    generation: Mutex<u64>,
    wake: Condvar,
    /// What the settings held when the worker last read them, as
    /// [`settings_held`] sums them up.
    acted_on: Mutex<Option<u64>>,
    /// What the worker calls when what it knows changes, for its other
    /// threads.
    notify: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Whether a thread is rebuilding stopped copies, so only one does.
    restarting: std::sync::atomic::AtomicBool,
}

/// A handle on the worker, shared by its thread and the commands.
#[derive(Clone, Default)]
pub struct SyncWorker {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for SyncWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncWorker").finish_non_exhaustive()
    }
}

/// Logs why the service kept this machine's old changes, in the service's own
/// words, which Settings › Sync leaves out.
pub(crate) fn log_kept_changes(why: &str) {
    crate::applog::line(format!("sync: old changes stay on the service: {why}"));
}

impl SyncWorker {
    /// What the worker knows now.
    pub fn live(&self) -> Live {
        self.shared.live.lock().expect("sync state lock").clone()
    }

    /// Tells the worker the settings changed, as a connect or a disconnect
    /// does, so it drops any stream and reads them again. A stream it's
    /// reading ends at its next keep-alive, within 15 seconds; until then
    /// it shows what the change asked for, `Connecting` or `Off`.
    pub fn settings_changed(&self, connected: bool) {
        {
            let mut live = self.shared.live.lock().expect("sync state lock");
            *live = Live {
                stream: if connected {
                    Stream::Connecting
                } else {
                    Stream::Off
                },
                ..Live::default()
            };
        }
        let mut generation = self.shared.generation.lock().expect("sync generation lock");
        *generation += 1;
        self.shared.wake.notify_all();
    }

    /// Tells the worker the settings files in `dir` now hold `held`, as the
    /// data-folder watcher sums them up. When that isn't what the worker
    /// last read, as after a connect or a disconnect made with the CLI, it
    /// shows at once what the files now say, `Connecting`, `Removed`, or
    /// `Off`, as [`SyncWorker::settings_changed`] does, then drops any
    /// stream and reads them again. The app's own connect and disconnect
    /// have already told it, so their writes change nothing. It returns
    /// whether what the worker shows changed, for the app to tell the
    /// webview.
    pub fn settings_files_changed(&self, dir: &Path, held: u64) -> bool {
        if *self.shared.acted_on.lock().expect("sync settings lock") == Some(held) {
            return false;
        }
        let files = Files::in_dir(dir);
        let connection = files.connection().ok().flatten();
        let stream = match connection {
            Some(connection) if connection.removed_at.is_some() => Stream::Removed,
            Some(_) if files.token().ok().flatten().is_some() => Stream::Connecting,
            _ => Stream::Off,
        };
        let changed = {
            let mut live = self.shared.live.lock().expect("sync state lock");
            let now = Live {
                stream,
                ..Live::default()
            };
            let changed = *live != now;
            *live = now;
            changed
        };
        let mut generation = self.shared.generation.lock().expect("sync generation lock");
        *generation += 1;
        self.shared.wake.notify_all();
        changed
    }

    /// Wakes a worker waiting for the database, as the data-folder watcher
    /// does when the database changes or appears; any other worker, a live
    /// one above all, is left as it is (issue #214).
    pub fn database_changed(&self) {
        let waiting = matches!(
            self.shared.live.lock().expect("sync state lock").stream,
            Stream::WaitingForDatabase
        );
        if waiting {
            let mut generation = self.shared.generation.lock().expect("sync generation lock");
            *generation += 1;
            self.shared.wake.notify_all();
        }
    }

    /// Reconnects at once a stream that's waiting to after a failure, as
    /// Sync now asks; a live stream is left as it is.
    pub fn reconnect_now(&self) {
        let waiting = matches!(
            self.shared.live.lock().expect("sync state lock").stream,
            Stream::Retrying { .. } | Stream::Unsaved { .. }
        );
        if waiting {
            let mut generation = self.shared.generation.lock().expect("sync generation lock");
            *generation += 1;
            self.shared.wake.notify_all();
        }
    }

    fn generation(&self) -> u64 {
        *self.shared.generation.lock().expect("sync generation lock")
    }

    /// Waits up to `timeout`, or until the settings change; `true` when they
    /// changed since `seen`.
    fn wait(&self, seen: u64, timeout: Option<Duration>) -> bool {
        let generation = self.shared.generation.lock().expect("sync generation lock");
        let generation = match timeout {
            Some(timeout) => {
                self.shared
                    .wake
                    .wait_timeout_while(generation, timeout, |now| *now == seen)
                    .expect("sync generation lock")
                    .0
            }
            None => self
                .shared
                .wake
                .wait_while(generation, |now| *now == seen)
                .expect("sync generation lock"),
        };
        *generation != seen
    }

    /// Rebuilds the copies of other machines that an earlier version
    /// stopped ([`copies::restart_stopped`]) on a thread of its own, unless
    /// one is at it already, then tells the app what's still stopped.
    fn restart_stopped_copies(&self, dir: &Path) {
        use std::sync::atomic::Ordering;
        if self.shared.restarting.swap(true, Ordering::SeqCst) {
            return;
        }
        let worker = self.clone();
        let dir = dir.to_path_buf();
        let started = std::thread::Builder::new()
            .name("orcnotes-sync-rebuild".to_owned())
            .spawn(move || {
                let files = Files::in_dir(&dir);
                match copies::restart_stopped(&files, orcnotes_sync_client::INTERACTIVE) {
                    Ok(restarted) if !restarted.is_empty() => {
                        crate::applog::line(format!(
                            "sync: rebuilt the stopped copies of {}",
                            restarted.join(", ")
                        ));
                        let stopped = copies::stopped(&dir).unwrap_or_default();
                        let notify = worker
                            .shared
                            .notify
                            .lock()
                            .expect("sync notify lock")
                            .clone();
                        let notify = notify.unwrap_or_else(|| Arc::new(|| {}));
                        worker.set(&*notify, |live| live.stopped = stopped);
                        notify();
                    }
                    Ok(_) => {}
                    Err(error) => crate::applog::line(format!(
                        "sync: couldn't rebuild a stopped copy: {}",
                        error.message
                    )),
                }
                worker.shared.restarting.store(false, Ordering::SeqCst);
            });
        if started.is_err() {
            self.shared.restarting.store(false, Ordering::SeqCst);
        }
    }

    fn set(&self, on_change: &dyn Fn(), change: impl FnOnce(&mut Live)) {
        {
            let mut live = self.shared.live.lock().expect("sync state lock");
            let before = live.clone();
            change(&mut live);
            if *live == before {
                return;
            }
        }
        on_change();
    }

    /// Starts the worker's thread for the data folder `dir`. `on_change`
    /// runs whenever what it knows changes, so the app can tell the
    /// webview.
    pub fn spawn(&self, dir: &Path, on_change: impl Fn() + Send + Sync + 'static) {
        self.spawn_with(dir, stream::SILENCE, on_change);
    }

    /// [`SyncWorker::spawn`], counting a stream silent for `silence` as
    /// dropped instead of [`stream::SILENCE`], for tests.
    pub fn spawn_with(
        &self,
        dir: &Path,
        silence: Duration,
        on_change: impl Fn() + Send + Sync + 'static,
    ) {
        let on_change: Arc<dyn Fn() + Send + Sync> = Arc::new(on_change);
        *self.shared.notify.lock().expect("sync notify lock") = Some(on_change.clone());
        let worker = self.clone();
        let dir = dir.to_path_buf();
        std::thread::Builder::new()
            .name("orcnotes-sync".to_owned())
            .spawn(move || worker.run(&dir, silence, &*on_change))
            .expect("the sync worker's thread starts");
    }

    fn run(&self, dir: &Path, silence: Duration, on_change: &dyn Fn()) {
        let files = Files::in_dir(dir);
        let mut attempt = 0u32;
        // Why the database's state last couldn't be read, so it's logged once.
        let mut unreadable: Option<String> = None;
        // Why other machines' work last couldn't be saved here, so it's
        // logged once, not at every retry.
        let mut unsaved: Option<String> = None;
        loop {
            let seen = self.generation();
            *self.shared.acted_on.lock().expect("sync settings lock") = Some(settings_held(dir));
            let connection = files.connection().ok().flatten();
            let token = files.token().ok().flatten();
            let (Some(connection), Some(token)) = (connection, token) else {
                self.set(on_change, |live| *live = Live::default());
                attempt = 0;
                self.wait(seen, None);
                continue;
            };
            if connection.removed_at.is_some() {
                self.set(on_change, |live| live.stream = Stream::Removed);
                self.wait(seen, None);
                continue;
            }
            let Ok(url) = ServiceUrl::parse(&connection.service.url) else {
                self.set(on_change, |live| live.stream = Stream::Off);
                self.wait(seen, None);
                continue;
            };
            // Holding the stream reads and writes the database (the cursor,
            // the outbox, which machine this is), which would create or
            // migrate it: the worker waits for the one the CLI creates
            // instead (issue #214). A state it can't read might be an older
            // database's, so it waits then too, logging why once.
            let waits = match orcnotes_core::read_only::status(dir) {
                Ok(status) => {
                    unreadable = None;
                    awaits_the_cli(&status)
                }
                Err(error) => {
                    let why = error.to_string();
                    if unreadable.as_ref() != Some(&why) {
                        crate::applog::line(format!(
                            "sync: waiting, as the state of the database at {} can't be read: {why}",
                            dir.join(orcnotes_core::store::DATABASE_FILE).display()
                        ));
                        unreadable = Some(why);
                    }
                    true
                }
            };
            if waits {
                self.set(on_change, |live| live.stream = Stream::WaitingForDatabase);
                attempt = 0;
                self.wait(seen, Some(DATABASE_LOOK));
                continue;
            }
            self.set(on_change, |live| live.stream = Stream::Connecting);
            let ended = self.hold(&url, &token, &connection, dir, seen, silence, on_change);
            match ended {
                Ended::SettingsChanged => {
                    attempt = 0;
                    continue;
                }
                Ended::Removed => {
                    crate::applog::line("sync: the service removed this machine");
                    let _ = connection::mark_removed(&files);
                    self.set(on_change, |live| live.stream = Stream::Removed);
                    self.wait(seen, None);
                    continue;
                }
                Ended::TokenReplaced => {
                    crate::applog::line("sync: the service no longer knows this machine's token");
                    self.set(on_change, |live| live.stream = Stream::TokenReplaced);
                    self.wait(seen, None);
                    continue;
                }
                Ended::Unsaved { why, was_live } => {
                    if was_live {
                        unsaved = None;
                        attempt = 0;
                    }
                    if unsaved.as_ref() != Some(&why) {
                        crate::applog::line(format!(
                            "sync: couldn't save another machine's work, so it comes again until it's saved: {why}"
                        ));
                        unsaved = Some(why.clone());
                    }
                    attempt += 1;
                    let stream = |retry_in_seconds| Stream::Unsaved {
                        why,
                        retry_in_seconds,
                    };
                    self.retry_as(stream, attempt, seen, on_change);
                }
                Ended::WasLive(why) => {
                    unsaved = None;
                    crate::applog::line(format!("sync: the connection dropped: {why}"));
                    attempt = 1;
                    self.retry(why, attempt, seen, on_change);
                }
                Ended::Unproven(why) => {
                    crate::applog::line(format!(
                        "sync: the stream dropped before it was proven: {why}"
                    ));
                    attempt += 1;
                    self.retry(why, attempt, seen, on_change);
                }
                Ended::Failed(why) => {
                    attempt += 1;
                    self.retry(why, attempt, seen, on_change);
                }
            }
        }
    }

    fn retry(&self, why: String, attempt: u32, seen: u64, on_change: &dyn Fn()) {
        let stream = |retry_in_seconds| Stream::Retrying {
            why,
            retry_in_seconds,
        };
        self.retry_as(stream, attempt, seen, on_change);
    }

    /// Waits as long as `attempt` does, showing the `stream` made of the
    /// seconds.
    fn retry_as(
        &self,
        stream: impl FnOnce(u64) -> Stream,
        attempt: u32,
        seen: u64,
        on_change: &dyn Fn(),
    ) {
        let wait = backoff(attempt);
        self.set(on_change, |live| live.stream = stream(wait.as_secs()));
        self.wait(seen, Some(wait));
    }

    /// Takes in what the service's `hello` says: sends again what the
    /// service lost, as after a restore from a backup (review round 2), and
    /// keeps its list of machines, for the CLI too (review round 2 of
    /// PR #142, M1).
    fn take_hello(
        &self,
        files: &Files,
        connection: &Connection,
        hello: Hello,
        on_change: &dyn Fn(),
    ) {
        let lost = match hello.machine.machine_seq {
            Some(service_seq) => orcnotes_sync_client::send::resend_lost(files, service_seq),
            // A service before it said, such as 0.4.0.
            None => Ok(0),
        };
        match lost {
            Ok(0) => {}
            Ok(resent) => crate::applog::line(format!(
                "sync: the service had lost {resent} of this machine's operations; sending them again"
            )),
            Err(error) => crate::applog::line(format!(
                "sync: couldn't check what the service lost: {}",
                error.message
            )),
        }
        if let Err(error) = orcnotes_sync_client::connection::save_hello(
            files,
            &connection.service.id,
            &connection.machine.id,
            &hello,
        ) {
            crate::applog::line(format!(
                "sync: couldn't save the machines the service listed: {}",
                error.message
            ));
        }
        let skew = orcnotes_sync_client::skew_seconds(&hello.service.time);
        self.set(on_change, |live| {
            live.machines = hello.machines;
            live.service_version = Some(hello.service.version);
            live.skew_seconds = skew;
        });
    }

    /// Opens the stream and reads it until it ends or the settings change.
    /// A stream that ends before it's proven, by a `hello` or by sending
    /// anything after staying up longer than `silence`, ends as
    /// [`Ended::Unproven`], so a service or proxy that accepts the stream and
    /// drops it straight away is retried with growing waits.
    #[allow(clippy::too_many_arguments)]
    fn hold(
        &self,
        url: &ServiceUrl,
        token: &str,
        connection: &Connection,
        dir: &Path,
        seen: u64,
        silence: Duration,
        on_change: &dyn Fn(),
    ) -> Ended {
        let files = Files::in_dir(dir);
        // Which machine this is, before any copy takes in its instructions
        // (issue #173).
        if let Err(error) =
            copies::know_this_machine(dir, &connection.machine.id, &connection.machine.name)
        {
            crate::applog::line(format!(
                "sync: couldn't record which machine this is: {}",
                error.message
            ));
        }
        // A service restored from an earlier backup no longer holds what
        // this machine's cursor names: the copies are rebuilt from the start
        // (review B M2 of PR #101).
        let checking = orcnotes_sync_client::Client::new(url, orcnotes_sync_client::INTERACTIVE);
        match copies::ensure_cursor_current(dir, &checking, token) {
            Ok(true) => crate::applog::line(
                "sync: the service no longer held this machine's cursor; rebuilding the copies",
            ),
            Ok(false) => {}
            Err(failure) => return Ended::from_failure(failure, Opened::No),
        }
        let client = orcnotes_sync_client::Client::new(url, orcnotes_sync_client::INTERACTIVE);
        let mut reported: Option<i64> = None;
        let mut report = || {
            if let Ok(cursor) = copies::cursor(dir)
                && reported != Some(cursor)
                && client.report_cursor(token, cursor).is_ok()
            {
                reported = Some(cursor);
            }
        };
        let send_queued = || {
            let waiting = orcnotes_core::Store::open(dir)
                .and_then(|store| orcnotes_core::sync::outbox::waiting(store.connection()))
                .unwrap_or(0);
            if waiting > 0 {
                let sent = orcnotes_sync_client::send::send(
                    &files,
                    orcnotes_sync_client::INTERACTIVE,
                    true,
                );
                if let Some(reason) = sent.reason {
                    crate::applog::line(format!("sync: {} still queued: {reason}", sent.waiting));
                }
            }
        };
        // Once this stream has applied everything the service held at its
        // hello, this machine records what waited for it to catch up on a
        // service it returned to, as `sync now` does, and sends it (the
        // owner's decision of 2026-12-17).
        // A share that keeps failing is logged once for each reason, not on
        // every keep-alive (round 4 of #268's review, N7).
        let mut hello_seq: Option<i64> = None;
        let share_failed: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
        let share_due = |hello_seq: Option<i64>| {
            if !orcnotes_core::sync::SHARING {
                return;
            }
            let caught_up =
                hello_seq.is_some_and(|seq| copies::cursor(dir).is_ok_and(|cursor| cursor >= seq));
            // What this machine wrote after it left sync goes in a share
            // before anything arrives (issue #285).
            let recorded = orcnotes::linked::rejoin(dir).and_then(|rejoined| {
                Ok(rejoined
                    + if caught_up {
                        orcnotes::linked::share_due(dir)?
                    } else {
                        0
                    })
            });
            match recorded {
                Ok(recorded) => {
                    share_failed.replace(None);
                    if recorded > 0 {
                        send_queued();
                    }
                }
                Err(error) => {
                    if share_failed.borrow().as_deref() != Some(error.message.as_str()) {
                        crate::applog::line(format!(
                            "sync: couldn't share what waited for this machine to catch up: {}",
                            error.message
                        ));
                        share_failed.replace(Some(error.message));
                    }
                }
            }
        };
        // Once this stream has applied everything the service held at its
        // hello, this machine sends a full copy when one is due and has the
        // old changes it replaces dropped, as `sync now` does (prune-old-work
        // FR-005). A failure is logged once for each reason.
        let round_failed: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
        let run_round = |hello_seq: Option<i64>| {
            if !hello_seq.is_some_and(|seq| copies::cursor(dir).is_ok_and(|cursor| cursor >= seq)) {
                return;
            }
            let failed = match orcnotes_sync_client::full_copies::run(
                &files,
                orcnotes_sync_client::INTERACTIVE,
            ) {
                Ok(round) => {
                    if round.copied > 0 {
                        crate::applog::line(format!(
                            "sync: sent a full copy of {} workspaces",
                            round.copied
                        ));
                    }
                    if round.dropped > 0 {
                        crate::applog::line(format!(
                            "sync: the service dropped {} old changes a full copy replaces",
                            round.dropped
                        ));
                    }
                    if round.copied > 0 || round.dropped > 0 || round.refused.is_some() {
                        on_change();
                    }
                    round.refused.or(round.stopped)
                }
                Err(error) => Some(error.message),
            };
            if let Some(why) = &failed
                && round_failed.borrow().as_ref() != Some(why)
            {
                log_kept_changes(why);
            }
            round_failed.replace(failed);
        };
        // Held while it catches up and while live; another app's lock is
        // left alone.
        let _lock = live_lock(dir);
        // The service's list of machines comes before their work, so the app
        // names each machine whose work the catch-up brings, and what the
        // service lost is sent again, as `sync now` does. The stream's hello
        // does both again.
        match client.hello(token) {
            Ok(hello) => self.take_hello(&files, connection, hello, on_change),
            Err(failure) => crate::applog::line(format!(
                "sync: couldn't read the machines the service lists before catching up: {failure}"
            )),
        }
        // What this machine queued goes first, as `sync now` sends it, so it
        // doesn't wait for a long catch-up.
        share_due(None);
        send_queued();
        // The stop at an operation this build can't read, once logged: the
        // stream brings that operation again.
        let mut stop_logged: Option<i64> = None;
        // What the service holds after the cursor comes in pages first, each
        // saved in one go, and the stream then brings only what's new.
        let start = copies::cursor(dir).unwrap_or(0);
        let mut saved = Opened::No;
        let caught = copies::catch_up_paged(
            dir,
            &connection.machine.id,
            url,
            token,
            orcnotes_sync_client::INTERACTIVE,
            &mut |page, cursor| {
                if cursor > start {
                    saved = Opened::Proven;
                }
                log_page(&files, page, &mut stop_logged);
                let stopped = copies::stopped(dir).unwrap_or_default();
                self.set(on_change, |live| {
                    live.stopped = stopped;
                    if page.received > 0 {
                        live.stream = Stream::CatchingUp;
                    }
                });
                if page.applied > 0 {
                    on_change();
                }
                report();
                send_queued();
                self.generation() == seen
            },
        );
        if self.generation() != seen {
            return Ended::SettingsChanged;
        }
        match caught {
            Ok(_) => {}
            Err(copies::PagedFailure::Local(error)) => {
                return Ended::Unsaved {
                    why: error.message,
                    was_live: false,
                };
            }
            Err(copies::PagedFailure::Network(failure)) => {
                return Ended::from_failure(failure, saved);
            }
        }
        let cursor = copies::cursor(dir).unwrap_or(0);
        let mut events = match stream::open_after(
            url,
            token,
            orcnotes_sync_client::INTERACTIVE,
            silence,
            Some(cursor),
        ) {
            Ok(events) => events,
            Err(failure) => return Ended::from_failure(failure, Opened::No),
        };
        let opened = std::time::Instant::now();
        let mut proven = false;
        let mut pace = ReportPace::new();
        crate::applog::line(format!("sync: live with {}", url.as_str()));
        self.set(on_change, |live| {
            live.stream = Stream::Live {
                since: clock::now(),
            };
        });
        // The highest operation seq this stream has seen, from hello and the
        // operations after it: a list of machines from a service that gives
        // no seq of its own was read no earlier (review of PR #142, M1).
        let mut stream_seq: Option<i64> = None;
        loop {
            if self.generation() != seen {
                return Ended::SettingsChanged;
            }
            let item = events.next_item();
            if matches!(item, Ok(Some(_))) && opened.elapsed() > silence {
                proven = true;
            }
            let ended = if proven {
                Opened::Proven
            } else {
                Opened::Unproven
            };
            match item {
                Ok(Some(Item::KeepAlive)) => {
                    share_due(hello_seq);
                    send_queued();
                    report();
                    run_round(hello_seq);
                }
                Ok(Some(Item::Event(event))) => match event.event.as_str() {
                    "hello" => {
                        proven = true;
                        if let Ok(hello) = serde_json::from_str::<Hello>(&event.data) {
                            stream_seq = stream_seq.max(Some(hello.service.last_seq));
                            hello_seq = Some(hello.service.last_seq);
                            // A copy an earlier version stopped starts again,
                            // as after an update, without a Sync now, on a
                            // thread of its own so the stream and sends go on
                            // (issue #114, review of PR #129).
                            self.restart_stopped_copies(dir);
                            self.take_hello(&files, connection, hello, on_change);
                        }
                        share_due(hello_seq);
                        send_queued();
                        report();
                        run_round(hello_seq);
                    }
                    // Read and applied as a catch-up's page is, so at an
                    // operation this build can't read the machine stops,
                    // applying nothing after it until Orc Notes is updated,
                    // and never skips it (sync-service FR-021).
                    "op" => match serde_json::from_str::<serde_json::Value>(&event.data) {
                        Ok(raw) => match apply_one(dir, connection, raw, &mut stream_seq) {
                            Ok(applied) => {
                                // A copy that met a rewritten part pulls its
                                // machine's operations again (workspace-delete
                                // FR-011).
                                let mut applied = applied;
                                let tried: Vec<String> = applied
                                    .retrying
                                    .iter()
                                    .map(|retrying| retrying.machine.clone())
                                    .collect();
                                if applied.update_required.is_none() {
                                    match copies::repull(dir, &client, token, &tried) {
                                        Ok(pulled) => {
                                            applied.ignored.extend(pulled.ignored);
                                            applied.retrying.extend(pulled.retrying);
                                            applied.stopped.extend(pulled.stopped);
                                        }
                                        Err(failure) => crate::applog::line(format!(
                                            "sync: couldn't pull a copy's operations again: {failure}"
                                        )),
                                    }
                                }
                                log_page(&files, &applied, &mut stop_logged);
                                let stopped = copies::stopped(dir).unwrap_or_default();
                                self.set(on_change, |live| live.stopped = stopped);
                                if applied.applied > 0 {
                                    on_change();
                                }
                                share_due(hello_seq);
                                if pace.allows(std::time::Instant::now()) {
                                    report();
                                }
                            }
                            // The cursor stays before it, so it comes again
                            // rather than the next one passing it.
                            Err(error) => {
                                return Ended::Unsaved {
                                    why: error.message,
                                    was_live: proven,
                                };
                            }
                        },
                        Err(error) => crate::applog::line(format!(
                            "sync: an operation couldn't be read: {error}"
                        )),
                    },
                    // The list, kept with the highest seq this stream has
                    // seen; `machines_at`, from a service that sends it,
                    // follows with the seq it was read at (review of PR
                    // #142, M1).
                    name @ ("machines" | "machines_at") => {
                        if let Some((machines, seq)) =
                            listed_machines(name, &event.data, &mut stream_seq)
                        {
                            save_listed(&files, connection, &machines, seq);
                            self.set(on_change, |live| live.machines = machines);
                        }
                    }
                    _ => {}
                },
                Ok(None) => {
                    let why = "the service closed the stream".to_owned();
                    return match ended {
                        Opened::Proven => Ended::WasLive(why),
                        _ => Ended::Unproven(why),
                    };
                }
                Err(failure) => return Ended::from_failure(failure, ended),
            }
        }
    }
}

/// How far a stream got before it ended.
#[derive(Clone, Copy)]
enum Opened {
    /// It never opened.
    No,
    /// It opened, but sent no `hello` and stayed up no longer than the
    /// silence limit.
    Unproven,
    /// It sent a `hello`, or stayed up past the silence limit; or, before the
    /// stream, the catch-up saved a page.
    Proven,
}

/// Why a stream ended.
enum Ended {
    SettingsChanged,
    Removed,
    TokenReplaced,
    /// It was proven live, or its catch-up saved a page, then it dropped:
    /// reconnect after the shortest wait.
    WasLive(String),
    /// It opened, then dropped before it was proven: wait longer each time.
    Unproven(String),
    /// It couldn't open.
    Failed(String),
    /// Another machine's work couldn't be saved here: this machine's cursor
    /// stays before it, so it comes again. `was_live` when the stream was
    /// proven live, so everything before it was saved.
    Unsaved {
        why: String,
        was_live: bool,
    },
}

impl Ended {
    fn from_failure(failure: Failure, opened: Opened) -> Ended {
        match (failure, opened) {
            (Failure::Refused { code, .. }, _) if code == "MACHINE_REMOVED" => Ended::Removed,
            (Failure::Refused { code, .. }, _) if code == "TOKEN_INVALID" => Ended::TokenReplaced,
            (other, Opened::Proven) => Ended::WasLive(other.to_string()),
            (other, Opened::Unproven) => Ended::Unproven(other.to_string()),
            (other, Opened::No) => Ended::Failed(other.to_string()),
        }
    }
}

/// Locks `sync-live.lock` in the data folder `dir` for as long as the
/// returned file is held; `None` when another process holds it or it can't
/// be opened. A CLI command's check of whether an app is live holds the
/// lock for a moment, so the lock is tried a few times, a little apart,
/// before another app is taken to hold it (review round 1 of PR #240, L4).
fn live_lock(dir: &Path) -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LIVE_LOCK))
        .ok()?;
    for _ in 1..LIVE_LOCK_TRIES {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(LIVE_LOCK_APART),
            Err(std::fs::TryLockError::Error(_)) => return None,
        }
    }
    file.try_lock().ok()?;
    Some(file)
}

/// How many times [`live_lock`] tries the lock, and how far apart.
const LIVE_LOCK_TRIES: u32 = 10;
const LIVE_LOCK_APART: std::time::Duration = std::time::Duration::from_millis(20);

/// The machines a stream's `name` event, with `data`, lists, and the seq to
/// save them with: `machines_at`'s own, read before the list; for a bare
/// `machines` list, as from a service that sends no seq, the highest seq the
/// stream has seen, `stream_seq`, which `machines_at` raises (review of PR
/// #142, M1). None for any other event, or data that doesn't read.
pub fn listed_machines(
    name: &str,
    data: &str,
    stream_seq: &mut Option<i64>,
) -> Option<(Vec<MachineView>, Option<i64>)> {
    match name {
        "machines" => {
            let machines = serde_json::from_str::<Vec<MachineView>>(data).ok()?;
            Some((machines, *stream_seq))
        }
        "machines_at" => {
            let listed = serde_json::from_str::<MachinesAt>(data).ok()?;
            *stream_seq = (*stream_seq).max(Some(listed.last_seq));
            Some((listed.machines, Some(listed.last_seq)))
        }
        _ => None,
    }
}

/// The stream's `machines_at` event: the machines the service listed, with
/// its last operation's seq when it read them (review of PR #142, M1).
#[derive(serde::Deserialize)]
struct MachinesAt {
    last_seq: i64,
    machines: Vec<MachineView>,
}

/// Saves the service's list of machines, read at `seq`, to `sync.json`, for
/// the CLI to judge which machines were removed; a failure is logged.
fn save_listed(files: &Files, connection: &Connection, machines: &[MachineView], seq: Option<i64>) {
    if let Err(error) = orcnotes_sync_client::connection::save_machines(
        files,
        &connection.service.id,
        &connection.machine.id,
        machines,
        seq,
    ) {
        crate::applog::line(format!(
            "sync: couldn't save the machines the service listed: {}",
            error.message
        ));
    }
}

/// Logs what applying `page` came to: the operation this build can't read
/// that this machine stopped at, unless `stop_logged` holds its seq, the
/// deletes ignored, those that wait to be tried again, and the copies that
/// stopped.
fn log_page(files: &Files, page: &copies::Page, stop_logged: &mut Option<i64>) {
    if let Some(stop) = &page.update_required
        && stop_logged.replace(stop.seq) != Some(stop.seq)
    {
        crate::applog::line(format!(
            "sync: {}",
            orcnotes::sync_now::update_required(files, stop).message
        ));
    }
    for ignored in &page.ignored {
        crate::applog::line(format!("sync: ignored {ignored}"));
    }
    for retrying in &page.retrying {
        crate::applog::line(format!(
            "sync: {}",
            orcnotes::sync_now::retrying_line(retrying)
        ));
    }
    for stopped in &page.stopped {
        crate::applog::line(format!(
            "sync: the copy of {} stopped at {}: {}",
            stopped.machine, stopped.seq, stopped.why
        ));
    }
}

/// Applies one relayed operation, `raw`, raising `stream_seq` to its seq.
fn apply_one(
    dir: &std::path::Path,
    connection: &Connection,
    raw: serde_json::Value,
    stream_seq: &mut Option<i64>,
) -> orcnotes_core::Result<copies::Page> {
    *stream_seq = (*stream_seq).max(raw["seq"].as_i64());
    copies::apply_relayed(dir, &connection.machine.id, &[raw], i64::MAX)
}

#[cfg(test)]
mod listed_machines_tests {
    use super::*;

    const OMARCHY: &str = r#"{"id":"o","name":"omarchy","slot":2,"version":null,"status":"live","last_seen":null,"this":false}"#;

    // Review of PR #142, M1: a service that sends no seq with its list.
    #[test]
    fn given_a_stream_that_relayed_up_to_7_when_a_bare_list_arrives_then_it_is_saved_with_7() {
        let mut stream_seq = Some(7);

        let listed = listed_machines("machines", &format!("[{OMARCHY}]"), &mut stream_seq);

        assert_eq!(
            listed.map(|(machines, seq)| (machines.len(), seq)),
            Some((1, Some(7)))
        );
    }

    #[test]
    fn given_a_stream_that_relayed_up_to_7_when_machines_at_says_9_then_it_is_saved_with_9() {
        let mut stream_seq = Some(7);

        let listed = listed_machines(
            "machines_at",
            &format!(r#"{{"last_seq":9,"machines":[{OMARCHY}]}}"#),
            &mut stream_seq,
        );

        assert_eq!(listed.map(|(_, seq)| seq), Some(Some(9)));
    }
}

#[cfg(test)]
mod report_pace_tests {
    use super::*;

    /// A pace whose first reports are spent, and when they were.
    fn spent() -> (ReportPace, std::time::Instant) {
        let mut pace = ReportPace::new();
        let now = pace.filled;
        for _ in 0..ReportPace::BURST {
            assert!(pace.allows(now));
        }
        (pace, now)
    }

    #[test]
    fn given_its_first_reports_made_when_another_follows_at_once_then_it_waits() {
        let (mut pace, now) = spent();
        assert!(!pace.allows(now));
    }

    #[test]
    fn given_its_first_reports_made_when_operations_come_for_ten_seconds_then_it_makes_ten() {
        let (mut pace, now) = spent();
        let made = (0..=1000)
            .filter(|step| pace.allows(now + Duration::from_millis(10 * step)))
            .count();
        assert_eq!(made, 10);
    }
}

#[cfg(test)]
mod live_lock_tests {
    use super::*;

    /// Review round 1 of PR #240, L4: a CLI's probe of the lock holds it
    /// for a moment; the app still takes it.
    #[test]
    fn given_a_probe_holds_the_lock_for_a_moment_when_the_app_locks_it_then_it_holds_it() {
        let dir = tempfile::tempdir().unwrap();
        let probe = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.path().join(LIVE_LOCK))
            .unwrap();
        probe.try_lock().unwrap();
        let released = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            drop(probe);
        });

        let lock = live_lock(dir.path());

        released.join().unwrap();
        assert!(lock.is_some());
    }
}
