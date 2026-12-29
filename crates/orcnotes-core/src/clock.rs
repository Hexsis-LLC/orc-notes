//! Times, stored as UTC text that sorts in time order (ADR 0002).

use crate::error::{Error, ErrorCode, Result};
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Duration, OffsetDateTime, UtcOffset};

const STORED: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");

/// Formats a time as stored text, `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub fn format(at: OffsetDateTime) -> String {
    at.to_offset(UtcOffset::UTC)
        .format(STORED)
        .expect("a UTC time always formats")
}

/// The current time as stored text. Inside a write it's the write's own
/// time, which its caller gave it, so every row the write touches carries
/// one time and a replayed write the time it was written
/// ([`crate::sync::scope`]).
pub fn now() -> String {
    crate::sync::scope::time().unwrap_or_else(system_now)
}

/// The current instant: the write's own time inside a write, so the rules a
/// write judges use the writer's clock; otherwise this machine's clock.
fn instant() -> OffsetDateTime {
    crate::sync::scope::time()
        .and_then(|time| OffsetDateTime::parse(&time, &Rfc3339).ok())
        .unwrap_or_else(OffsetDateTime::now_utc)
}

/// This machine's clock as stored text, ignoring any write in progress.
pub fn system_now() -> String {
    format(OffsetDateTime::now_utc())
}

/// The time `seconds` before now, as stored text. Staleness rules compare
/// stored times with it, and tests use it to age rows.
pub fn seconds_ago(seconds: i64) -> String {
    format(instant() - Duration::seconds(seconds))
}

/// The time `seconds` after the stored time `at`, as stored text, or `None`
/// when `at` isn't a stored time.
pub fn later(at: &str, seconds: i64) -> Option<String> {
    OffsetDateTime::parse(at, &Rfc3339)
        .ok()
        .map(|at| format(at + Duration::seconds(seconds)))
}

/// The day of the stored time `at`, in UTC, as people write it, such as
/// `3 January 2026`. Text that isn't a stored time comes back unchanged.
pub fn date(at: &str) -> String {
    const DATE: &[time::format_description::BorrowedFormatItem<'static>] =
        format_description!("[day padding:none] [month repr:long] [year]");
    OffsetDateTime::parse(at, &Rfc3339)
        .ok()
        .and_then(|at| at.to_offset(UtcOffset::UTC).format(DATE).ok())
        .unwrap_or_else(|| at.to_owned())
}

/// Parses an RFC 3339 time, in any offset, into stored text.
pub fn parse_rfc3339(text: &str) -> Result<String> {
    OffsetDateTime::parse(text, &Rfc3339)
        .map(format)
        .map_err(|_| {
            Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't an RFC 3339 time such as 2026-11-29T10:00:00Z"),
            )
        })
}

/// Parses a duration such as `90s`, `30m`, `2h`, or `3d`, or `None` when the
/// text isn't one or the duration overflows.
pub fn parse_duration(text: &str) -> Option<Duration> {
    let units: [(&str, i64); 4] = [("s", 1), ("m", 60), ("h", 3_600), ("d", 86_400)];
    let (number, seconds_per_unit) = units
        .iter()
        .find_map(|(unit, seconds)| text.strip_suffix(unit).map(|number| (number, *seconds)))?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let amount: i64 = number.parse().ok()?;
    amount.checked_mul(seconds_per_unit).map(Duration::seconds)
}

/// The stored text of the time `duration` before now, or `None` when that
/// time is out of range.
pub fn ago(duration: Duration) -> Option<String> {
    instant().checked_sub(duration).map(format)
}

/// How long before `now` the stored time `at` was, as a short relative age:
/// `45s ago`, `3m ago`, `2h ago`, or `4d ago`, rounded down. A time after `now` reads as
/// `0s ago`, and text that isn't a stored time comes back unchanged.
pub fn age_at(at: &str, now: OffsetDateTime) -> String {
    let Ok(then) = OffsetDateTime::parse(at, &Rfc3339) else {
        return at.to_owned();
    };
    format!("{} ago", span((now - then).whole_seconds()))
}

/// A number of seconds as a short span in its largest whole unit, rounded
/// down: `45s`, `3m`, `2h`, or `4d`. Less than zero reads as `0s`.
pub fn span(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (amount, unit) = match seconds {
        0..60 => (seconds, "s"),
        60..3_600 => (seconds / 60, "m"),
        3_600..86_400 => (seconds / 3_600, "h"),
        _ => (seconds / 86_400, "d"),
    };
    format!("{amount}{unit}")
}

/// A number of seconds still to go as a short span in its largest unit,
/// rounded to the nearest one, so that what was set to `2d` a second ago
/// still reads as `2d` (`agent-paper-cuts` FR-043). Halves round up, and an
/// amount that reaches the next unit is given in that: 23h 30m is `1d`. Only
/// text is rounded: whether a time has come goes by the time itself.
pub fn time_left(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let nearest = |unit: i64| (seconds + unit / 2) / unit;
    if seconds < 60 {
        format!("{seconds}s")
    } else if nearest(60) < 60 {
        format!("{}m", nearest(60))
    } else if nearest(3_600) < 24 {
        format!("{}h", nearest(3_600))
    } else {
        format!("{}d", nearest(86_400))
    }
}

/// How long after `now` the stored time `at` is, as [`time_left`] gives it,
/// or `None` once it has come or when `at` isn't a stored time.
pub fn until_at(at: &str, now: OffsetDateTime) -> Option<String> {
    let at = OffsetDateTime::parse(at, &Rfc3339).ok()?;
    (at > now).then(|| time_left((at - now).whole_seconds()))
}

/// The whole seconds from the stored time `at` to now, or `None` when `at`
/// isn't a stored time.
pub fn seconds_since(at: &str) -> Option<i64> {
    OffsetDateTime::parse(at, &Rfc3339)
        .ok()
        .map(|then| (instant() - then).whole_seconds())
}

/// Whether `at` was less than `seconds` ago. A time ahead of the clock, which
/// was set back since, counts as long ago, so nothing waits for it.
pub(crate) fn within(at: Option<&str>, seconds: i64) -> bool {
    at.and_then(seconds_since)
        .is_some_and(|since| (0..seconds).contains(&since))
}

/// How long the stored time `at` is from now, as [`until_at`] reads it.
pub fn until(at: &str) -> Option<String> {
    until_at(at, instant())
}

/// How long ago the stored time `at` was, as [`age_at`] reads it from now.
pub fn age(at: &str) -> String {
    age_at(at, OffsetDateTime::now_utc())
}
