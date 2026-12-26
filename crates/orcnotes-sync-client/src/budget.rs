//! One network budget per command (sync-service FR-038, #202). Every network
//! step a command takes, the catch-up before it and the send after it,
//! counts against one budget, timed from its first network step, so a
//! command on a connected machine takes at most that much longer than on an
//! unconnected one, even when the service accepts the connection and never
//! answers. Reading the outbox and recording a failure fall inside it: each
//! request gets what's left less [`Budget::RESERVE`], and a write of the send
//! waits for a database another process holds only within the budget. The
//! requests share one connection too, since on a line slow to respond opening
//! one takes longer than most of them.

use crate::{Client, ServiceUrl, Timeouts};
use std::cell::OnceCell;
use std::time::{Duration, Instant};

/// The time one command may spend on the network, started by its first
/// network step.
#[derive(Debug)]
pub struct Budget {
    total: Duration,
    started: OnceCell<Instant>,
    client: OnceCell<Client>,
}

impl Budget {
    /// A command's budget: 1.5 seconds (NFR-004).
    pub const PER_COMMAND: Duration = Duration::from_millis(1500);

    /// What a request leaves of the budget for the local work after it, such
    /// as recording that a send failed, and for a machine slow to wake the
    /// command when the request's time is up: 100 ms wasn't enough on the CI
    /// runner (review of PR #210's CI, #202).
    pub const RESERVE: Duration = Duration::from_millis(200);

    /// The most a request waits to connect, TLS included.
    pub const CONNECT: Duration = Duration::from_millis(1000);

    /// Less than this left isn't worth a request.
    pub(crate) const SMALLEST: Duration = Duration::from_millis(10);

    /// A command's budget, [`Budget::PER_COMMAND`], not started yet.
    pub fn per_command() -> Budget {
        Budget::new(Budget::PER_COMMAND)
    }

    /// A budget of `total`, not started yet.
    pub fn new(total: Duration) -> Budget {
        Budget {
            total,
            started: OnceCell::new(),
            client: OnceCell::new(),
        }
    }

    /// The whole budget, spent or not.
    pub fn total(&self) -> Duration {
        self.total
    }

    /// Starts the budget, at a command's first network step; later calls
    /// change nothing.
    pub fn start(&self) {
        self.started.get_or_init(Instant::now);
    }

    /// What's left, starting the budget if it hasn't started.
    pub fn remaining(&self) -> Duration {
        let started = *self.started.get_or_init(Instant::now);
        self.total.saturating_sub(started.elapsed())
    }

    /// The time limits for the next request, from what's left less
    /// [`Budget::RESERVE`], or `None` when too little is left to try.
    pub fn timeouts(&self) -> Option<Timeouts> {
        let whole = self.remaining().saturating_sub(Budget::RESERVE);
        (whole >= Budget::SMALLEST).then(|| Timeouts {
            whole,
            connect: whole.min(Budget::CONNECT),
        })
    }

    /// The command's client for its next request to the service at `url`,
    /// within [`Budget::timeouts`], or `None` when too little is left to try.
    pub fn client(&self, url: &ServiceUrl) -> Option<Client> {
        let timeouts = self.timeouts()?;
        let client = self.client.get_or_init(|| Client::new(url, timeouts));
        Some(client.within(timeouts))
    }
}
