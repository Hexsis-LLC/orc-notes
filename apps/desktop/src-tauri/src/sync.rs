//! The app's sync worker (sync-service FR-013): on a connected machine it
//! holds the live stream to the owner's sync service on a thread of its own,
//! reconnecting after 1, 2, 4 … up to 30 seconds, and after 40 seconds of
//! silence, and keeps every machine's status for Settings › Sync. Every
//! request is made in Rust, through the client the CLI shares; the webview
//! only reads what this keeps (ADR 0007, ADR 0016).
//!
//! On a machine that isn't connected it waits and makes no request. Phase 2
//! moves no work: the stream brings machines' statuses only.

use orcnotes_core::clock;
use orcnotes_core::sync::settings::Files;
use orcnotes_sync_client::connection;
use orcnotes_sync_client::stream::{self, Item};
use orcnotes_sync_client::{Failure, Hello, MachineView, ServiceUrl};
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// The longest wait before reconnecting.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// How long to wait before the `attempt`th reconnect in a row, counted from
/// 1: 1, 2, 4, 8, 16, then 30 seconds.
pub fn backoff(attempt: u32) -> Duration {
    let seconds = 1u64
        .checked_shl(attempt.saturating_sub(1))
        .unwrap_or(u64::MAX);
    Duration::from_secs(seconds).min(MAX_BACKOFF)
}

/// Where the live stream stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Stream {
    /// This machine isn't connected; nothing is requested.
    Off,
    /// Opening the stream.
    Connecting,
    /// The stream is open: this machine shows as Live.
    Live { since: String },
    /// The stream dropped or couldn't open; it opens again after a wait.
    Retrying { why: String, retry_in_seconds: u64 },
    /// The admin removed this machine; writes refuse until it disconnects
    /// or connects again.
    Removed,
    /// The service no longer knows this machine's token: a newer connect
    /// replaced it.
    TokenReplaced,
}

/// What the worker knows, for `sync_status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Live {
    pub stream: Stream,
    /// Every machine, as the service last sent it.
    pub machines: Vec<MachineView>,
    /// The service's version, from its last `hello`.
    pub service_version: Option<String>,
}

impl Default for Live {
    fn default() -> Self {
        Live {
            stream: Stream::Off,
            machines: Vec::new(),
            service_version: None,
        }
    }
}

#[derive(Default)]
struct Shared {
    live: Mutex<Live>,
    /// Bumped by a connect or a disconnect, which the worker answers by
    /// dropping its stream and reading the settings again.
    generation: Mutex<u64>,
    wake: Condvar,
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
    pub fn spawn(&self, dir: &Path, on_change: impl Fn() + Send + 'static) {
        let worker = self.clone();
        let dir = dir.to_path_buf();
        std::thread::Builder::new()
            .name("orcnotes-sync".to_owned())
            .spawn(move || worker.run(&dir, &on_change))
            .expect("the sync worker's thread starts");
    }

    fn run(&self, dir: &Path, on_change: &dyn Fn()) {
        let files = Files::in_dir(dir);
        let mut attempt = 0u32;
        loop {
            let seen = self.generation();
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
            self.set(on_change, |live| live.stream = Stream::Connecting);
            let ended = self.hold(&url, &token, seen, on_change);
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
                Ended::WasLive(why) => {
                    crate::applog::line(format!("sync: the stream dropped: {why}"));
                    attempt = 1;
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
        let wait = backoff(attempt);
        self.set(on_change, |live| {
            live.stream = Stream::Retrying {
                why,
                retry_in_seconds: wait.as_secs(),
            };
        });
        self.wait(seen, Some(wait));
    }

    /// Opens the stream and reads it until it ends or the settings change.
    fn hold(&self, url: &ServiceUrl, token: &str, seen: u64, on_change: &dyn Fn()) -> Ended {
        let mut events = match stream::open(
            url,
            token,
            orcnotes_sync_client::INTERACTIVE,
            stream::SILENCE,
        ) {
            Ok(events) => events,
            Err(failure) => return Ended::from_failure(failure, false),
        };
        crate::applog::line(format!("sync: live with {}", url.as_str()));
        self.set(on_change, |live| {
            live.stream = Stream::Live {
                since: clock::now(),
            };
        });
        loop {
            if self.generation() != seen {
                return Ended::SettingsChanged;
            }
            match events.next_item() {
                Ok(Some(Item::KeepAlive)) => {}
                Ok(Some(Item::Event(event))) => match event.event.as_str() {
                    "hello" => {
                        if let Ok(hello) = serde_json::from_str::<Hello>(&event.data) {
                            self.set(on_change, |live| {
                                live.machines = hello.machines;
                                live.service_version = Some(hello.service.version);
                            });
                        }
                    }
                    "machines" => {
                        if let Ok(machines) = serde_json::from_str::<Vec<MachineView>>(&event.data)
                        {
                            self.set(on_change, |live| live.machines = machines);
                        }
                    }
                    _ => {}
                },
                Ok(None) => return Ended::WasLive("the service closed the stream".to_owned()),
                Err(failure) => return Ended::from_failure(failure, true),
            }
        }
    }
}

/// Why a stream ended.
enum Ended {
    SettingsChanged,
    Removed,
    TokenReplaced,
    /// It was live, then dropped: reconnect after the shortest wait.
    WasLive(String),
    /// It couldn't open.
    Failed(String),
}

impl Ended {
    fn from_failure(failure: Failure, was_live: bool) -> Ended {
        match failure {
            Failure::Refused { code, .. } if code == "MACHINE_REMOVED" => Ended::Removed,
            Failure::Refused { code, .. } if code == "TOKEN_INVALID" => Ended::TokenReplaced,
            other if was_live => Ended::WasLive(other.to_string()),
            other => Ended::Failed(other.to_string()),
        }
    }
}
