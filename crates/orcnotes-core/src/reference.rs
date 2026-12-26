//! References: `orcnotes://` URLs that name a workspace, a session, an entry, a
//! version, a comparison, an entry's human note, a filtered view, or an
//! instruction (ADR 0003, ADR 0009, spec FR-028, FR-029, strict-cli FR-049).
//!
//! A reference may name the machine that owns its workspace before the
//! workspace, `orcnotes://<machine>@<workspace>/…`, or before the empty host
//! of a global or harness instruction, `orcnotes://<machine>@/instruction/…`
//! (sync-service FR-027). The machine's name is percent-encoded as every
//! other component is.

use crate::error::{Error, ErrorCode, Result};
use crate::types::{StatusGroup, validate_slug};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use std::fmt;
use std::str::FromStr;

/// The scheme and separator every reference starts with.
pub const PREFIX: &str = "orcnotes://";

/// Every byte outside `A-Z a-z 0-9 - . _ ~` is percent-encoded.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The filters a view takes, in the order a reference writes them.
const FILTERS: [&str; 9] = [
    "session",
    "workflow",
    "status",
    "group",
    "needs-human",
    "parent",
    "text",
    "all",
    "deleted",
];

/// A reference: a workspace and what in it is named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The machine that owns the workspace or instruction, when the
    /// reference names one (sync-service FR-027).
    pub machine: Option<String>,
    /// The workspace, or empty for a global or harness instruction, which
    /// belongs to none (ADR 0009).
    pub workspace: String,
    pub target: Target,
}

/// What a reference names inside its workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The workspace itself.
    Workspace,
    /// A session, by name.
    Session(String),
    /// An entry, by ID such as `e12`.
    Entry(String),
    /// One version of an entry.
    Version { entry: String, version: i64 },
    /// An entry's human note, which a person asks an agent for (spec FR-049).
    HumanNote(String),
    /// A comparison of two versions of an entry.
    Compare { entry: String, from: i64, to: i64 },
    /// A filtered view of entries.
    View(ViewFilter),
    /// An instruction, by ID such as `i3`: a workspace instruction in its
    /// workspace, or a global or harness one with an empty workspace.
    Instruction(String),
}

/// The filters of a view: the `entry list` flags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ViewFilter {
    pub session: Option<String>,
    pub workflow: Option<String>,
    pub status: Option<String>,
    pub group: Option<StatusGroup>,
    pub needs_human: bool,
    pub parent: Option<String>,
    pub text: Option<String>,
    pub all: bool,
    pub deleted: bool,
}

impl ViewFilter {
    /// The filters that are set, as name and unencoded value, in order.
    fn pairs(&self) -> Vec<(&'static str, String)> {
        let flag = |on: bool| on.then(|| "true".to_owned());
        [
            ("session", self.session.clone()),
            ("workflow", self.workflow.clone()),
            ("status", self.status.clone()),
            ("group", self.group.map(|group| group.as_str().to_owned())),
            ("needs-human", flag(self.needs_human)),
            ("parent", self.parent.clone()),
            ("text", self.text.clone()),
            ("all", flag(self.all)),
            ("deleted", flag(self.deleted)),
        ]
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name, value)))
        .collect()
    }
}

impl Reference {
    pub fn new(workspace: impl Into<String>, target: Target) -> Reference {
        Reference {
            machine: None,
            workspace: workspace.into(),
            target,
        }
    }

    /// The same reference, naming `machine` as the owner of its workspace
    /// or instruction, or no machine for `None`.
    pub fn on(mut self, machine: Option<impl Into<String>>) -> Reference {
        self.machine = machine.map(Into::into);
        self
    }
}

/// `text` percent-encoded as one component of a reference, such as the
/// machine name before its `@`.
pub fn encode(text: &str) -> impl fmt::Display + '_ {
    utf8_percent_encode(text, COMPONENT)
}

impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(PREFIX)?;
        if let Some(machine) = &self.machine {
            write!(f, "{}@", encode(machine))?;
        }
        f.write_str(&self.workspace)?;
        match &self.target {
            Target::Workspace => Ok(()),
            Target::Session(name) => write!(f, "/session/{}", encode(name)),
            Target::Entry(entry) => write!(f, "/entry/{entry}"),
            Target::Version { entry, version } => write!(f, "/entry/{entry}/version/{version}"),
            Target::HumanNote(entry) => write!(f, "/entry/{entry}/human-note"),
            Target::Compare { entry, from, to } => {
                write!(f, "/entry/{entry}/compare/{from}..{to}")
            }
            Target::Instruction(id) => write!(f, "/instruction/{id}"),
            Target::View(filter) => {
                f.write_str("/entries")?;
                for (index, (name, value)) in filter.pairs().iter().enumerate() {
                    let separator = if index == 0 { '?' } else { '&' };
                    write!(f, "{separator}{name}={}", encode(value))?;
                }
                Ok(())
            }
        }
    }
}

impl FromStr for Reference {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        parse(text)
    }
}

/// Parses a reference, accepting one trailing `/` and rejecting anything
/// that doesn't match a form in ADR 0003.
pub fn parse(text: &str) -> Result<Reference> {
    if let Some(rewritten) = crate::renamed::rewritten_reference(text) {
        return Err(Error::new(
            ErrorCode::ReferenceSchemeRenamed,
            format!(
                "'{text}' has the scheme from before the rename to {}; references now start {PREFIX}: use '{rewritten}'",
                crate::names::PRODUCT
            ),
        )
        .with_details(serde_json::json!({ "reference": text, "rewritten": rewritten })));
    }
    parse_parts(text).map_err(|reason| {
        Error::new(
            ErrorCode::InvalidReference,
            format!("'{text}' isn't a valid reference: {reason}"),
        )
        .with_details(serde_json::json!({ "reference": text }))
    })
}

fn parse_parts(text: &str) -> Result<Reference, String> {
    let rest = text
        .strip_prefix(PREFIX)
        .ok_or_else(|| format!("it must start with {PREFIX}"))?;
    if rest.contains('#') {
        return Err("it can't have a fragment".to_owned());
    }
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    let path = path.strip_suffix('/').unwrap_or(path);
    let mut segments = path.split('/');
    let host = segments.next().unwrap_or_default();
    let (machine, workspace) = match host.split_once('@') {
        Some((machine, workspace)) => {
            let machine = decode(machine, "the machine name")?;
            if machine.trim().is_empty() {
                return Err("the machine name before '@' is empty".to_owned());
            }
            (Some(machine), workspace)
        }
        None => (None, host),
    };
    let segments: Vec<&str> = segments.collect();
    // Only a global or harness instruction's reference has no workspace.
    let instruction = matches!(segments.as_slice(), ["instruction", _]);
    if !(workspace.is_empty() && instruction) {
        validate_slug(workspace, "workspace name").map_err(|error| error.message)?;
    }

    let target = match segments.as_slice() {
        [] => Target::Workspace,
        ["session", name] => {
            let name = decode(name, "the session name")?;
            if name.is_empty() {
                return Err("the session name is empty".to_owned());
            }
            Target::Session(name)
        }
        ["entry", entry] => Target::Entry(entry_id(entry)?),
        ["entry", entry, "human-note"] => Target::HumanNote(entry_id(entry)?),
        ["entry", entry, "version", version] => Target::Version {
            entry: entry_id(entry)?,
            version: number(version, "version")?,
        },
        ["entry", entry, "compare", range] => {
            let (from, to) = range.split_once("..").ok_or_else(|| {
                format!("'{range}' isn't a comparison; use <from>..<to>, such as 1..3")
            })?;
            Target::Compare {
                entry: entry_id(entry)?,
                from: number(from, "version")?,
                to: number(to, "version")?,
            }
        }
        ["entries"] => Target::View(parse_filters(query.unwrap_or_default())?),
        ["instruction", id] => Target::Instruction(instruction_id(id)?),
        _ => {
            return Err(format!(
                "'/{}' isn't a known path; use /session/<session>, /entry/<entry>, /entry/<entry>/version/<n>, /entry/<entry>/compare/<from>..<to>, /entry/<entry>/human-note, /entries?<filters>, or /instruction/<instruction>",
                segments.join("/")
            ));
        }
    };
    if query.is_some() && !matches!(target, Target::View(_)) {
        return Err("only an /entries view takes filters".to_owned());
    }
    Ok(Reference {
        machine,
        workspace: workspace.to_owned(),
        target,
    })
}

fn parse_filters(query: &str) -> Result<ViewFilter, String> {
    let mut filter = ViewFilter::default();
    let mut seen = Vec::new();
    for pair in query.split('&').filter(|_| !query.is_empty()) {
        let (name, raw) = pair
            .split_once('=')
            .ok_or_else(|| format!("the filter '{pair}' has no value; write <filter>=<value>"))?;
        if !FILTERS.contains(&name) {
            return Err(format!(
                "'{name}' isn't a filter; use {}",
                FILTERS.join(", ")
            ));
        }
        if seen.contains(&name) {
            return Err(format!("the filter '{name}' appears more than once"));
        }
        seen.push(name);
        let value = decode(raw, &format!("the filter '{name}'"))?;
        let text = || {
            if value.is_empty() {
                Err(format!("the filter '{name}' is empty"))
            } else {
                Ok(Some(value.clone()))
            }
        };
        let flag = || match value.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(format!(
                "the filter '{name}' is '{value}'; use true or false"
            )),
        };
        match name {
            "session" => filter.session = text()?,
            "workflow" => filter.workflow = text()?,
            "status" => filter.status = text()?,
            "parent" => filter.parent = text()?,
            "text" => filter.text = text()?,
            "group" => {
                filter.group = Some(
                    StatusGroup::ALL
                        .into_iter()
                        .find(|group| group.as_str() == value)
                        .ok_or_else(|| {
                            format!(
                                "'{value}' isn't a status group; use todo, in_progress, waiting, or done"
                            )
                        })?,
                )
            }
            "needs-human" => filter.needs_human = flag()?,
            "all" => filter.all = flag()?,
            "deleted" => filter.deleted = flag()?,
            _ => unreachable!("every filter name is matched above"),
        }
    }
    Ok(filter)
}

/// Decodes a percent-encoded component, refusing any byte that should have
/// been encoded and any malformed escape.
fn decode(raw: &str, what: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'%' {
            let escape = bytes.get(index + 1..index + 3);
            if !escape.is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit)) {
                return Err(format!("{what} has a malformed percent-escape"));
            }
            index += 3;
        } else if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            index += 1;
        } else {
            return Err(format!(
                "{what} has a character that must be percent-encoded"
            ));
        }
    }
    percent_decode_str(raw)
        .decode_utf8()
        .map(|decoded| decoded.into_owned())
        .map_err(|_| format!("{what} isn't valid UTF-8 once decoded"))
}

fn entry_id(text: &str) -> Result<String, String> {
    text.strip_prefix('e')
        .and_then(positive)
        .map(|number| format!("e{number}"))
        .ok_or_else(|| format!("'{text}' isn't an entry ID; use one such as e12"))
}

fn instruction_id(text: &str) -> Result<String, String> {
    text.strip_prefix('i')
        .and_then(positive)
        .map(|number| format!("i{number}"))
        .ok_or_else(|| format!("'{text}' isn't an instruction ID; use one such as i3"))
}

fn number(text: &str, what: &str) -> Result<i64, String> {
    positive(text).ok_or_else(|| format!("'{text}' isn't a {what}; use a number from 1"))
}

fn positive(text: &str) -> Option<i64> {
    Some(text)
        .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|text| text.parse::<i64>().ok())
        .filter(|number| *number >= 1)
}
