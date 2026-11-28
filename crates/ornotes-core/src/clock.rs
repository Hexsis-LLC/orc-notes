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

/// The current time as stored text.
pub fn now() -> String {
    format(OffsetDateTime::now_utc())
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
    OffsetDateTime::now_utc().checked_sub(duration).map(format)
}
