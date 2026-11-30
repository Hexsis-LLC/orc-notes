//! The service's clock. Token expiry, sessions, rate limits, and the daily
//! counts of wrong sign-ins read the time through it, so tests can move it
//! forward.

use std::sync::Mutex;
use time::{Duration, OffsetDateTime};

/// Where the service reads the time.
pub trait Clock: Send + Sync {
    fn now(&self) -> OffsetDateTime;
}

/// The system's clock, in UTC.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }
}

/// A clock that runs with the system's, plus an offset a test can add to,
/// and that a test can stop.
#[derive(Default)]
pub struct ShiftedClock {
    offset: Mutex<Duration>,
    stopped: Mutex<Option<OffsetDateTime>>,
}

impl ShiftedClock {
    /// Stops the clock at the current time; [`ShiftedClock::advance`] still
    /// moves it.
    pub fn stop(&self) {
        let mut stopped = self.stopped.lock().expect("clock lock");
        stopped.get_or_insert_with(OffsetDateTime::now_utc);
    }

    /// Moves the clock forward by `by`.
    pub fn advance(&self, by: Duration) {
        let mut offset = self.offset.lock().expect("clock lock");
        *offset += by;
    }
}

impl Clock for ShiftedClock {
    fn now(&self) -> OffsetDateTime {
        let offset = *self.offset.lock().expect("clock lock");
        match *self.stopped.lock().expect("clock lock") {
            Some(at) => at + offset,
            None => OffsetDateTime::now_utc() + offset,
        }
    }
}

/// A time as stored and sent: RFC 3339 in UTC with milliseconds, so text order
/// is time order, as the core stores times.
pub fn format(at: OffsetDateTime) -> String {
    let at = at.to_offset(time::UtcOffset::UTC);
    let format = time::macros::format_description!(
        "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z"
    );
    at.format(&format).expect("a UTC time formats")
}

/// Reads a time [`format`] wrote.
pub fn parse(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339).ok()
}
