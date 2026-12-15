//! An entry's **Revisit time**: when an agent parks an unfinished entry that
//! waits on something outside Orc Notes. Until then the entry isn't overdue
//! and raises no `next_step_stale` checkpoint item; from then its staleness
//! rule counts from the revisit time, and the next checkpoint raises
//! `revisit_due` (retro-findings FR-032 to FR-037, ADR 0021).
//!
//! A revisit time is given as a duration from now, a time, or a date, and
//! read inside the write, against the write's own time, so a replayed
//! operation reaches the same time its writer did. It has no built-in
//! limit: like a staleness rule, it is the agent's own.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use serde_json::json;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// The time `text` names, as stored text: a duration from now (`3d`,
/// `12h`), an RFC 3339 time, or a date (`2026-12-05`, meaning 00:00 UTC).
/// A time that isn't after now is refused with `INVALID_INPUT`.
pub fn resolve(text: &str) -> Result<String> {
    resolve_as(text, Named::Revisit, true)
}

/// What a time given as [`resolve`] reads it names, for its refusals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Revisit,
    /// An entry's deadline (wake-triggers-deadlines FR-012).
    Deadline,
}

impl Named {
    fn what(self) -> &'static str {
        match self {
            Named::Revisit => "revisit time",
            Named::Deadline => "deadline",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Named::Revisit => "revisit",
            Named::Deadline => "deadline",
        }
    }
}

/// [`resolve`] for the time `named`, refusing one that isn't after now only
/// when `future_only`: a replayed write keeps its writer's judgement
/// (wake-triggers-deadlines FR-034).
pub fn resolve_as(text: &str, named: Named, future_only: bool) -> Result<String> {
    let now = clock::now();
    let invalid = || invalid(text, named);
    let at = if let Some(duration) = clock::parse_duration(text) {
        // A duration past the last time that can be stored is refused, not
        // a panic (review round 1 of #236, L1).
        let now = OffsetDateTime::parse(&now, &Rfc3339).map_err(|_| invalid())?;
        clock::format(now.checked_add(duration).ok_or_else(invalid)?)
    } else if is_date(text) {
        clock::parse_rfc3339(&format!("{text}T00:00:00Z")).map_err(|_| invalid())?
    } else {
        clock::parse_rfc3339(text).map_err(|_| invalid())?
    };
    if future_only && at <= now {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "the {} {text} isn't after now ({now}); give a later one",
                named.what()
            ),
        )
        .with_details(json!({named.key(): text, "now": now})));
    }
    Ok(at)
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
}

fn invalid(text: &str, named: Named) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "'{text}' isn't a {}: give a duration from now such as `3d` or `12h`, a time such as `2026-12-05T09:00:00Z`, or a date such as `2026-12-05`",
            named.what()
        ),
    )
    .with_details(json!({named.key(): text}))
}

/// Refuses a park for a change into a done-group status, which has nothing
/// left to revisit or wait on.
pub(crate) fn refuse_on_done(entry: &str, status: &str, park: crate::park::ParkGiven<'_>) -> Error {
    let flags = match (park.revisit.is_some(), park.wake_on.is_some()) {
        (true, true) => "--revisit or --wake-on",
        (false, true) => "--wake-on",
        _ => "--revisit",
    };
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "'{status}' is a done-group status, and a finished entry has nothing to revisit or wait on, so this change takes no {flags}; run it again without it"
        ),
    )
    .with_details(json!({"entry": entry, "status": status}))
}

/// Whether a stored revisit time is still ahead of now.
pub fn is_parked(revisit_at: Option<&str>) -> bool {
    revisit_at.is_some_and(|at| at > clock::now().as_str())
}
