//! The core's error type. Every refusal carries a stable code that the CLI
//! reports unchanged (ADR 0004).

use serde_json::Value;
use std::fmt;

/// A stable, upper-snake-case error code (ADR 0004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    Usage,
    NotInWorkspace,
    WorkspaceNotFound,
    WorkspaceNotInitialised,
    WorkspaceExists,
    InvalidName,
    SessionRequired,
    SessionNotFound,
    SessionExists,
    SessionClosed,
    SessionOpen,
    SessionNotEmpty,
    WorkflowNotFound,
    WorkflowExists,
    StatusNotFound,
    StatusExists,
    TransitionNotAllowed,
    TransitionExists,
    TransitionNotFound,
    EntryNotFound,
    EntryDeleted,
    EntryNotDeleted,
    VersionNotFound,
    LinkSelf,
    LinkLoop,
    LinkExists,
    LinkNotFound,
    FogNotFound,
    FogParentHasNoChildren,
    InstructionNotFound,
    InvalidInput,
    InvalidReference,
    DatabaseBusy,
    DatabaseTooNew,
    Storage,
    Io,
}

impl ErrorCode {
    /// Every code, in the order ADR 0004 lists them.
    pub const ALL: &'static [ErrorCode] = &[
        ErrorCode::Usage,
        ErrorCode::NotInWorkspace,
        ErrorCode::WorkspaceNotFound,
        ErrorCode::WorkspaceNotInitialised,
        ErrorCode::WorkspaceExists,
        ErrorCode::InvalidName,
        ErrorCode::SessionRequired,
        ErrorCode::SessionNotFound,
        ErrorCode::SessionExists,
        ErrorCode::SessionClosed,
        ErrorCode::SessionOpen,
        ErrorCode::SessionNotEmpty,
        ErrorCode::WorkflowNotFound,
        ErrorCode::WorkflowExists,
        ErrorCode::StatusNotFound,
        ErrorCode::StatusExists,
        ErrorCode::TransitionNotAllowed,
        ErrorCode::TransitionExists,
        ErrorCode::TransitionNotFound,
        ErrorCode::EntryNotFound,
        ErrorCode::EntryDeleted,
        ErrorCode::EntryNotDeleted,
        ErrorCode::VersionNotFound,
        ErrorCode::LinkSelf,
        ErrorCode::LinkLoop,
        ErrorCode::LinkExists,
        ErrorCode::LinkNotFound,
        ErrorCode::FogNotFound,
        ErrorCode::FogParentHasNoChildren,
        ErrorCode::InstructionNotFound,
        ErrorCode::InvalidInput,
        ErrorCode::InvalidReference,
        ErrorCode::DatabaseBusy,
        ErrorCode::DatabaseTooNew,
        ErrorCode::Storage,
        ErrorCode::Io,
    ];

    /// The code as agents see it, such as `TRANSITION_NOT_ALLOWED`.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::Usage => "USAGE",
            ErrorCode::NotInWorkspace => "NOT_IN_WORKSPACE",
            ErrorCode::WorkspaceNotFound => "WORKSPACE_NOT_FOUND",
            ErrorCode::WorkspaceNotInitialised => "WORKSPACE_NOT_INITIALISED",
            ErrorCode::WorkspaceExists => "WORKSPACE_EXISTS",
            ErrorCode::InvalidName => "INVALID_NAME",
            ErrorCode::SessionRequired => "SESSION_REQUIRED",
            ErrorCode::SessionNotFound => "SESSION_NOT_FOUND",
            ErrorCode::SessionExists => "SESSION_EXISTS",
            ErrorCode::SessionClosed => "SESSION_CLOSED",
            ErrorCode::SessionOpen => "SESSION_OPEN",
            ErrorCode::SessionNotEmpty => "SESSION_NOT_EMPTY",
            ErrorCode::WorkflowNotFound => "WORKFLOW_NOT_FOUND",
            ErrorCode::WorkflowExists => "WORKFLOW_EXISTS",
            ErrorCode::StatusNotFound => "STATUS_NOT_FOUND",
            ErrorCode::StatusExists => "STATUS_EXISTS",
            ErrorCode::TransitionNotAllowed => "TRANSITION_NOT_ALLOWED",
            ErrorCode::TransitionExists => "TRANSITION_EXISTS",
            ErrorCode::TransitionNotFound => "TRANSITION_NOT_FOUND",
            ErrorCode::EntryNotFound => "ENTRY_NOT_FOUND",
            ErrorCode::EntryDeleted => "ENTRY_DELETED",
            ErrorCode::EntryNotDeleted => "ENTRY_NOT_DELETED",
            ErrorCode::VersionNotFound => "VERSION_NOT_FOUND",
            ErrorCode::LinkSelf => "LINK_SELF",
            ErrorCode::LinkLoop => "LINK_LOOP",
            ErrorCode::LinkExists => "LINK_EXISTS",
            ErrorCode::LinkNotFound => "LINK_NOT_FOUND",
            ErrorCode::FogNotFound => "FOG_NOT_FOUND",
            ErrorCode::FogParentHasNoChildren => "FOG_PARENT_HAS_NO_CHILDREN",
            ErrorCode::InstructionNotFound => "INSTRUCTION_NOT_FOUND",
            ErrorCode::InvalidInput => "INVALID_INPUT",
            ErrorCode::InvalidReference => "INVALID_REFERENCE",
            ErrorCode::DatabaseBusy => "DATABASE_BUSY",
            ErrorCode::DatabaseTooNew => "DATABASE_TOO_NEW",
            ErrorCode::Storage => "STORAGE",
            ErrorCode::Io => "IO",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A refusal or failure, with a stable code, a readable message, and optional
/// structured details.
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub code: ErrorCode,
    pub message: String,
    pub details: Option<Value>,
}

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Error {
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        if let rusqlite::Error::SqliteFailure(failure, _) = &error
            && matches!(
                failure.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            )
        {
            return Error::new(
                ErrorCode::DatabaseBusy,
                "the OR Notes database stayed busy past the timeout; try the command again",
            );
        }
        Error::new(ErrorCode::Storage, format!("database error: {error}"))
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::new(ErrorCode::Io, format!("file error: {error}"))
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Error::new(
            ErrorCode::Storage,
            format!("stored data is malformed: {error}"),
        )
    }
}

/// The core's result type.
pub type Result<T, E = Error> = std::result::Result<T, E>;
