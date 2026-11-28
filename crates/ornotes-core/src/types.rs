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
