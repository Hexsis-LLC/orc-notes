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

/// Parses a duration such as `90s`, `30m`, `2h`, or `3d`.
pub fn parse_duration(text: &str) -> Option<Duration> {
    let (number, unit) = text.split_at(text.len().checked_sub(1)?);
    let amount: i64 = number.parse().ok().filter(|n| *n >= 0)?;
    match unit {
        "s" => Some(Duration::seconds(amount)),
        "m" => Some(Duration::minutes(amount)),
        "h" => Some(Duration::hours(amount)),
        "d" => Some(Duration::days(amount)),
        _ => None,
    }
}

/// The stored text of the time `duration` before now.
pub fn ago(duration: Duration) -> String {
    format(OffsetDateTime::now_utc() - duration)
}
