//! Small shared domain types and name rules.

use crate::error::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};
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
            "todo" | "to-do" | "to do" => Ok(StatusGroup::Todo),
            "in_progress" | "in-progress" | "in progress" => Ok(StatusGroup::InProgress),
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

/// Turns a folder name into a workspace slug, such as `OR Notes` into
/// `or-notes`.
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

/// Checks that a harness name is one of [`HARNESSES`].
pub fn validate_harness(text: &str) -> Result<()> {
    if HARNESSES.contains(&text) {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::HarnessUnknown,
            format!(
                "'{text}' isn't a harness OR Notes knows; use one of {}",
                HARNESSES.join(", ")
            ),
        )
        .with_details(serde_json::json!({ "harnesses": HARNESSES })))
    }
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
/// blank (spec FR-045). It lives outside the version snapshot, so only the
/// commands that ask for it ever read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HumanNote(String);

impl HumanNote {
    /// Accepts `text`, refusing blank text with `INVALID_INPUT`.
    pub fn new(text: &str) -> Result<HumanNote> {
        if text.trim().is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                "a human note can't be blank; write what the entry is, why it needs the human, the options, and your recommendation",
            ));
        }
        Ok(HumanNote(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
