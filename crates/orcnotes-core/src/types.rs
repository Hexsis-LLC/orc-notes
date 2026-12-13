//! Small shared domain types and name rules.

use crate::error::{Error, ErrorCode, Result};
use crate::note_shape;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::str::FromStr;

/// One of the four groups every status maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusGroup {
    Todo,
    InProgress,
    Waiting,
    Done,
}

impl StatusGroup {
    pub const ALL: [StatusGroup; 4] = [
        StatusGroup::Todo,
        StatusGroup::InProgress,
        StatusGroup::Waiting,
        StatusGroup::Done,
    ];

    /// The stored and JSON form: `todo`, `in_progress`, `waiting`, or `done`.
    pub fn as_str(self) -> &'static str {
        match self {
            StatusGroup::Todo => "todo",
            StatusGroup::InProgress => "in_progress",
            StatusGroup::Waiting => "waiting",
            StatusGroup::Done => "done",
        }
    }

    /// The readable form: `to do`, `in progress`, `waiting`, or `done`.
    pub fn label(self) -> &'static str {
        match self {
            StatusGroup::Todo => "to do",
            StatusGroup::InProgress => "in progress",
            StatusGroup::Waiting => "waiting",
            StatusGroup::Done => "done",
        }
    }
}

impl fmt::Display for StatusGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StatusGroup {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        match text {
            "todo" => Ok(StatusGroup::Todo),
            "in_progress" => Ok(StatusGroup::InProgress),
            "waiting" => Ok(StatusGroup::Waiting),
            "done" => Ok(StatusGroup::Done),
            _ => Err(Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't a status group; use todo, in_progress, waiting, or done"),
            )),
        }
    }
}

/// Checks a slug: lowercase letters and digits in groups joined by single
/// hyphens, at most 63 characters. Used for workspace names and harnesses.
pub fn validate_slug(text: &str, what: &str) -> Result<()> {
    let valid = !text.is_empty()
        && text.len() <= 63
        && text.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    if valid {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::InvalidName,
            format!(
                "'{text}' isn't a valid {what}: use lowercase letters and digits joined by single hyphens, at most 63 characters"
            ),
        ))
    }
}

/// Checks a free-form name such as a session, workflow, or status name: not
/// empty, at most 100 characters, no surrounding spaces, no control characters.
pub fn validate_name(text: &str, what: &str) -> Result<()> {
    let valid = !text.is_empty()
        && text.chars().count() <= 100
        && text.trim() == text
        && !text.chars().any(char::is_control);
    if valid {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::InvalidName,
            format!(
                "'{text}' isn't a valid {what}: use 1 to 100 characters with no surrounding spaces or control characters"
            ),
        ))
    }
}

/// Turns a folder name into a workspace slug, such as `Orc Notes` into
/// `orc-notes`.
pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_matches('-').chars().take(59).collect();
    let slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() {
        "workspace".to_owned()
    } else {
        slug
    }
}

/// The harnesses an orchestrator can run in. The set is closed and grows
/// only by a change here (ADR 0006, issue #26).
pub const HARNESSES: [&str; 3] = ["claude-code", "codex", "t3-code"];

/// Checks that a harness name is one of [`HARNESSES`]. A replay of another
/// machine's write checks only that it's well formed ([`harness_well_formed`]),
/// since that machine may accept a harness this one doesn't (sync-service
/// FR-019).
pub fn validate_harness(text: &str) -> Result<()> {
    if crate::sync::scope::replaying() {
        return if harness_well_formed(text) {
            Ok(())
        } else {
            Err(Error::new(
                ErrorCode::HarnessUnknown,
                format!(
                    "'{text}' isn't a well-formed harness name: use 1 to 64 lowercase letters, digits, and hyphens, starting with a letter"
                ),
            )
            .with_details(serde_json::json!({ "harness": text })))
        };
    }
    if HARNESSES.contains(&text) {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::HarnessUnknown,
            format!(
                "'{text}' isn't a harness Orc Notes knows; use one of {}",
                HARNESSES.join(", ")
            ),
        )
        .with_details(serde_json::json!({ "harnesses": HARNESSES })))
    }
}

/// Whether `text` is shaped as a harness name: 1 to 64 lowercase ASCII
/// letters, digits, and hyphens, starting with a letter.
pub fn harness_well_formed(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A reason or note an agent gives for a change: text that isn't blank,
/// kept in history as given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason(String);

impl Reason {
    /// Accepts `text` as the `what` (such as "reason" or "note"), refusing
    /// blank text.
    pub fn new(text: &str, what: &str) -> Result<Reason> {
        if text.trim().is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("the {what} can't be blank; say why in a few words"),
            ));
        }
        Ok(Reason(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A human note: Markdown text on an entry, written for a person, that isn't
/// blank and follows the shape [`crate::note_shape`] checks (spec FR-045). It
/// lives outside the version snapshot, so only the commands that ask for it
/// ever read it. Notes stored before the shape rule are read as they are;
/// only new writes go through [`HumanNote::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HumanNote(String);

impl HumanNote {
    /// Accepts `text`, refusing blank text with `INVALID_INPUT` and text
    /// that doesn't follow the shape with `HUMAN_NOTE_INVALID`.
    /// A leading byte-order mark is dropped before the check and isn't
    /// stored.
    pub fn new(text: &str) -> Result<HumanNote> {
        let text = note_shape::without_bom(text);
        if text.trim().is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                blank_note_message("a human note"),
            ));
        }
        if let Some(problems) = note_shape::check(text) {
            return Err(note_shape::refusal(
                format!(
                    "the human note doesn't follow the required shape: {}",
                    problems.describe()
                ),
                Value::Object(problems.details()),
            ));
        }
        Ok(HumanNote(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The user's words that asked for a change only the user decides, such as a
/// workspace threshold, given with `--user-said` and stored verbatim where
/// people read them (ADR 0010). Orc Notes can't verify them; it only refuses
/// blank text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSaid(String);

impl UserSaid {
    /// Accepts `text`, refusing blank text with `INVALID_INPUT`.
    pub fn new(text: &str) -> Result<UserSaid> {
        if text.trim().is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                "--user-said can't be blank; give the user's words that asked for this change",
            ));
        }
        Ok(UserSaid(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The refusal of a blank note, such as "a human note" or "the human note
/// for e12": it names the headings to write.
pub(crate) fn blank_note_message(subject: &str) -> String {
    format!(
        "{subject} can't be blank; write it as {}",
        note_shape::rule()
    )
}

/// A staleness rule's length: a whole number of seconds above zero, declared
/// by an agent as a duration such as `90s`, `30m`, `2h`, or `3d` (ADR 0005).
/// It is the check-within rule of a status and the idle-after rule of a
/// workspace, and shows as the shortest exact duration, such as `1d`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StalenessRule(i64);

impl StalenessRule {
    /// Parses the duration given to `flag`, such as `--check-within`,
    /// refusing text that isn't a duration and a zero duration with
    /// `INVALID_INPUT` (spec FR-033).
    pub fn parse(text: &str, flag: &str) -> Result<StalenessRule> {
        let Some(duration) = crate::clock::parse_duration(text) else {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{flag} '{text}' isn't a duration; use a whole number with s, m, h, or d, such as 90s, 30m, 2h, or 3d"
                ),
            ));
        };
        StalenessRule::from_secs(duration.whole_seconds()).map_err(|_| {
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{flag} '{text}' is a zero duration, which no entry or session could keep to; use one of at least 1s, such as 30m, 2h, or 3d"
                ),
            )
        })
    }

    /// A rule of `secs` seconds, refusing zero or less with `INVALID_INPUT`.
    pub fn from_secs(secs: i64) -> Result<StalenessRule> {
        if secs <= 0 {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("a staleness rule must be at least 1s, not {secs}s"),
            ));
        }
        Ok(StalenessRule(secs))
    }

    /// Its length in seconds, as stored.
    pub fn secs(self) -> i64 {
        self.0
    }
}

impl fmt::Display for StalenessRule {
    /// The shortest exact duration: `1d`, `36h`, `90m`, or `45s`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let units: [(&str, i64); 3] = [("d", 86_400), ("h", 3_600), ("m", 60)];
        let (amount, unit) = units
            .iter()
            .find(|(_, size)| self.0 % size == 0)
            .map_or((self.0, "s"), |(unit, size)| (self.0 / size, *unit));
        write!(f, "{amount}{unit}")
    }
}

impl Serialize for StalenessRule {
    /// Serializes as the duration it shows as, such as `"1d"`.
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}
