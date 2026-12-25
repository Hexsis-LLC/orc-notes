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
    EntryHoldsFog,
    VersionNotFound,
    LinkSelf,
    LinkLoop,
    LinkExists,
    LinkNotFound,
    FogNotFound,
    InstructionNotFound,
    NotInstalledCli,
    EnvVarRenamed,
    DataMoveFailed,
    DataFoldersConflict,
    LegacyInstallFound,
    ReferenceSchemeRenamed,
    SkillMissing,
    SkillRefreshFailed,
    SkillNewerThanCli,
    SkillProjectCopyOutdated,
    SkillAckRequired,
    HarnessUnknown,
    NotInActingSession,
    WorkspaceMismatch,
    GitLayoutInvalid,
    WorkspaceNameTaken,
    InstructionsPending,
    InstructionNotPending,
    NextStepRequired,
    EntryDrifting,
    CheckpointPending,
    CheckpointItemNotPending,
    FrictionPending,
    FrictionNotPending,
    FrictionOutcomeNotAllowed,
    FrictionKindUnknown,
    EntryBlocked,
    EntryHasUnfinishedChildren,
    StatusDoneNotAllowed,
    EntryUnfinished,
    EntryHasChildren,
    EntryHasDependents,
    ReasonRequired,
    HumanNoteRequired,
    HumanNoteInvalid,
    NoChange,
    RegroupChangesDone,
    NoPathToDone,
    EntriesOverdue,
    UpdatesOff,
    NotBundledCli,
    UpdatesFromPackageManager,
    SyncUrlNotHttps,
    SyncTokenInvalid,
    SyncServiceUnreachable,
    SyncAlreadyConnected,
    SyncMachineRemoved,
    SyncShareUnconfirmed,
    SyncNotConnected,
    SyncOperationRefused,
    WorkspaceNotLinked,
    /// The workspace is linked to other machines' (sync-service FR-064), so
    /// it's unlinked before it's renamed or deleted.
    WorkspaceLinked,
    /// A name several other machines' copies hold, given to `workspace link`
    /// without `--machine` (sync-service FR-039).
    WorkspaceAmbiguous,
    /// The copy `workspace link` would move the workspace from stopped
    /// (sync-service FR-039).
    SyncCopyStopped,
    /// A sync conflict holds the acting session (sync-service FR-020):
    /// settle it with `sync settle` first.
    SyncConflictPending,
    /// No sync conflict has the ID given to `sync show` or `sync settle`.
    SyncConflictNotFound,
    /// A linked workspace's sync stopped here, at a rewind this machine
    /// couldn't make (sync-service FR-019).
    SyncWorkspaceStopped,
    /// A sync conflict's code, never a refusal: a machine's share of a
    /// workspace came after another machine's share of the same switch of
    /// service, which decided it, and holds rows the workspace lacks or
    /// holds differently (sync-service FR-041; the owner's decision of
    /// 2026-12-17). Or a machine's share of what it wrote after it left
    /// sync does, now that it has joined the same service again (the
    /// owner's decision of 2026-12-22).
    WorkspaceSharedFirst,
    /// This machine stopped at the first operation the sync service relayed
    /// that this build can't read: an unknown kind, or an envelope or body
    /// version newer than it reads (sync-service FR-021). It applies nothing
    /// after it until Orc Notes is updated; its own writes still send.
    SyncUpdateRequired,
    MachineUnknown,
    InstructionRenumbered,
    /// The instruction belongs to another machine, kept here from its copy
    /// (sync-service phase 5, FR-033): it changes only on that machine.
    InstructionOnOtherMachine,
    /// A reference without a machine names a workspace or instruction that
    /// several other machines hold (sync-service FR-027).
    ReferenceAmbiguous,
    /// An entry with an open checklist item can't finish.
    ChecklistOpen,
    /// The entry has no checklist item with that number.
    ChecklistItemNotFound,
    /// The checklist item was already ticked or waived.
    ChecklistItemNotOpen,
    /// No transition leads from the entry's finished status to an unfinished one.
    ReopenNotAllowed,
    /// A next step the human takes needs a status that needs the human.
    HumanStepNeedsHumanStatus,
    /// The session has made its context check's writes, or written for its
    /// active time, since its latest start, resume, reopen, or context
    /// check; held until `session check` is answered or the session is
    /// resumed. Also refuses `session check --have-all` before the plain
    /// check printed the instructions.
    ContextCheck,
    /// The name is a workspace's former name: the workspace was renamed, and
    /// `details.now` is its name now.
    WorkspaceRenamed,
    /// The workspace belongs to another machine, held here only as its
    /// read-only copy (sync-service FR-028), or this machine first shared it
    /// under an earlier identity, so only its owner may change or delete it.
    WorkspaceOnOtherMachine,
    /// The session runs on another machine: only that machine writes in it,
    /// until `session resume --reason --harness` moves it here
    /// (sync-service FR-021).
    SessionOnOtherMachine,
    /// The entry is in another machine's part of a linked workspace
    /// (sync-service FR-056): only that machine writes it.
    EntryOnOtherMachine,
    /// A command only a person completes ran off a terminal, or with
    /// `--json` (workspace-delete FR-002).
    HumanOnly,
    /// The name typed to confirm a delete isn't the workspace's.
    DeleteNotConfirmed,
    /// The record of deletions names the workspace this repository or name
    /// pointed at: the user deleted it (workspace-delete FR-008).
    WorkspaceDeleted,
    /// A shared workspace a live workspace was copied from.
    WorkspaceCopySource,
    /// A step would drop a workspace's delete that hasn't reached its sync
    /// service yet.
    SyncDeleteUnsent,
    /// A fresh connect would drop writes to linked workspaces that haven't
    /// reached the sync service yet (sync-service FR-041).
    SyncLinkedUnsent,
    /// A machine the sync service lists that owns or links the workspace
    /// last reported a version of Orc Notes before the one linked
    /// workspaces need, or one whose version this machine doesn't know
    /// (sync-service FR-050): update it, or sync, first.
    MachineUpdateRequired,
    /// `session resume` without `--harness` (ADR 0026).
    HarnessRequired,
    /// `harness add` for an ID registered with another name (ADR 0026).
    HarnessExists,
    /// A wake trigger that is already finished or deleted, so a park would
    /// wait on nothing (wake-triggers-deadlines FR-003).
    WakeOnFinished,
    /// `entry delete` named several entries and at least one can't go, so
    /// none did (prune-old-work FR-008).
    EntriesNotDeletable,
    /// The session holds too many entries that finished long ago, until some
    /// are deleted or the agent keeps them (prune-old-work FR-009).
    FinishedEntriesPending,
    StaleSessions,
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
        ErrorCode::EntryHoldsFog,
        ErrorCode::VersionNotFound,
        ErrorCode::LinkSelf,
        ErrorCode::LinkLoop,
        ErrorCode::LinkExists,
        ErrorCode::LinkNotFound,
        ErrorCode::FogNotFound,
        ErrorCode::InstructionNotFound,
        ErrorCode::NotInstalledCli,
        ErrorCode::EnvVarRenamed,
        ErrorCode::DataMoveFailed,
        ErrorCode::DataFoldersConflict,
        ErrorCode::LegacyInstallFound,
        ErrorCode::ReferenceSchemeRenamed,
        ErrorCode::SkillMissing,
        ErrorCode::SkillRefreshFailed,
        ErrorCode::SkillNewerThanCli,
        ErrorCode::SkillProjectCopyOutdated,
        ErrorCode::SkillAckRequired,
        ErrorCode::HarnessUnknown,
        ErrorCode::NotInActingSession,
        ErrorCode::WorkspaceMismatch,
        ErrorCode::GitLayoutInvalid,
        ErrorCode::WorkspaceNameTaken,
        ErrorCode::InstructionsPending,
        ErrorCode::InstructionNotPending,
        ErrorCode::NextStepRequired,
        ErrorCode::EntryDrifting,
        ErrorCode::CheckpointPending,
        ErrorCode::CheckpointItemNotPending,
        ErrorCode::FrictionPending,
        ErrorCode::FrictionNotPending,
        ErrorCode::FrictionOutcomeNotAllowed,
        ErrorCode::FrictionKindUnknown,
        ErrorCode::EntryBlocked,
        ErrorCode::EntryHasUnfinishedChildren,
        ErrorCode::StatusDoneNotAllowed,
        ErrorCode::EntryUnfinished,
        ErrorCode::EntryHasChildren,
        ErrorCode::EntryHasDependents,
        ErrorCode::ReasonRequired,
        ErrorCode::HumanNoteRequired,
        ErrorCode::HumanNoteInvalid,
        ErrorCode::NoChange,
        ErrorCode::RegroupChangesDone,
        ErrorCode::NoPathToDone,
        ErrorCode::EntriesOverdue,
        ErrorCode::UpdatesOff,
        ErrorCode::NotBundledCli,
        ErrorCode::UpdatesFromPackageManager,
        ErrorCode::SyncUrlNotHttps,
        ErrorCode::SyncTokenInvalid,
        ErrorCode::SyncServiceUnreachable,
        ErrorCode::SyncAlreadyConnected,
        ErrorCode::SyncMachineRemoved,
        ErrorCode::SyncShareUnconfirmed,
        ErrorCode::SyncNotConnected,
        ErrorCode::SyncOperationRefused,
        ErrorCode::WorkspaceNotLinked,
        ErrorCode::WorkspaceLinked,
        ErrorCode::WorkspaceAmbiguous,
        ErrorCode::SyncCopyStopped,
        ErrorCode::SyncConflictPending,
        ErrorCode::SyncConflictNotFound,
        ErrorCode::SyncWorkspaceStopped,
        ErrorCode::WorkspaceSharedFirst,
        ErrorCode::SyncUpdateRequired,
        ErrorCode::MachineUnknown,
        ErrorCode::InstructionRenumbered,
        ErrorCode::InstructionOnOtherMachine,
        ErrorCode::ReferenceAmbiguous,
        ErrorCode::ChecklistOpen,
        ErrorCode::ChecklistItemNotFound,
        ErrorCode::ChecklistItemNotOpen,
        ErrorCode::ReopenNotAllowed,
        ErrorCode::HumanStepNeedsHumanStatus,
        ErrorCode::ContextCheck,
        ErrorCode::WorkspaceRenamed,
        ErrorCode::WorkspaceOnOtherMachine,
        ErrorCode::SessionOnOtherMachine,
        ErrorCode::EntryOnOtherMachine,
        ErrorCode::HumanOnly,
        ErrorCode::DeleteNotConfirmed,
        ErrorCode::WorkspaceDeleted,
        ErrorCode::WorkspaceCopySource,
        ErrorCode::SyncDeleteUnsent,
        ErrorCode::SyncLinkedUnsent,
        ErrorCode::MachineUpdateRequired,
        ErrorCode::HarnessRequired,
        ErrorCode::HarnessExists,
        ErrorCode::WakeOnFinished,
        ErrorCode::EntriesNotDeletable,
        ErrorCode::FinishedEntriesPending,
        ErrorCode::StaleSessions,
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
            ErrorCode::EntryHoldsFog => "ENTRY_HOLDS_FOG",
            ErrorCode::VersionNotFound => "VERSION_NOT_FOUND",
            ErrorCode::LinkSelf => "LINK_SELF",
            ErrorCode::LinkLoop => "LINK_LOOP",
            ErrorCode::LinkExists => "LINK_EXISTS",
            ErrorCode::LinkNotFound => "LINK_NOT_FOUND",
            ErrorCode::FogNotFound => "FOG_NOT_FOUND",
            ErrorCode::InstructionNotFound => "INSTRUCTION_NOT_FOUND",
            ErrorCode::NotInstalledCli => "NOT_INSTALLED_CLI",
            ErrorCode::EnvVarRenamed => "ENV_VAR_RENAMED",
            ErrorCode::DataMoveFailed => "DATA_MOVE_FAILED",
            ErrorCode::DataFoldersConflict => "DATA_FOLDERS_CONFLICT",
            ErrorCode::LegacyInstallFound => "LEGACY_INSTALL_FOUND",
            ErrorCode::ReferenceSchemeRenamed => "REFERENCE_SCHEME_RENAMED",
            ErrorCode::SkillMissing => "SKILL_MISSING",
            ErrorCode::SkillRefreshFailed => "SKILL_REFRESH_FAILED",
            ErrorCode::SkillNewerThanCli => "SKILL_NEWER_THAN_CLI",
            ErrorCode::SkillProjectCopyOutdated => "SKILL_PROJECT_COPY_OUTDATED",
            ErrorCode::SkillAckRequired => "SKILL_ACK_REQUIRED",
            ErrorCode::HarnessUnknown => "HARNESS_UNKNOWN",
            ErrorCode::NotInActingSession => "NOT_IN_ACTING_SESSION",
            ErrorCode::WorkspaceMismatch => "WORKSPACE_MISMATCH",
            ErrorCode::GitLayoutInvalid => "GIT_LAYOUT_INVALID",
            ErrorCode::WorkspaceNameTaken => "WORKSPACE_NAME_TAKEN",
            ErrorCode::InstructionsPending => "INSTRUCTIONS_PENDING",
            ErrorCode::InstructionNotPending => "INSTRUCTION_NOT_PENDING",
            ErrorCode::NextStepRequired => "NEXT_STEP_REQUIRED",
            ErrorCode::EntryDrifting => "ENTRY_DRIFTING",
            ErrorCode::CheckpointPending => "CHECKPOINT_PENDING",
            ErrorCode::CheckpointItemNotPending => "CHECKPOINT_ITEM_NOT_PENDING",
            ErrorCode::FrictionPending => "FRICTION_PENDING",
            ErrorCode::FrictionNotPending => "FRICTION_NOT_PENDING",
            ErrorCode::FrictionOutcomeNotAllowed => "FRICTION_OUTCOME_NOT_ALLOWED",
            ErrorCode::FrictionKindUnknown => "FRICTION_KIND_UNKNOWN",
            ErrorCode::EntryBlocked => "ENTRY_BLOCKED",
            ErrorCode::EntryHasUnfinishedChildren => "ENTRY_HAS_UNFINISHED_CHILDREN",
            ErrorCode::StatusDoneNotAllowed => "STATUS_DONE_NOT_ALLOWED",
            ErrorCode::EntryUnfinished => "ENTRY_UNFINISHED",
            ErrorCode::EntryHasChildren => "ENTRY_HAS_CHILDREN",
            ErrorCode::EntryHasDependents => "ENTRY_HAS_DEPENDENTS",
            ErrorCode::ReasonRequired => "REASON_REQUIRED",
            ErrorCode::HumanNoteRequired => "HUMAN_NOTE_REQUIRED",
            ErrorCode::HumanNoteInvalid => "HUMAN_NOTE_INVALID",
            ErrorCode::NoChange => "NO_CHANGE",
            ErrorCode::RegroupChangesDone => "REGROUP_CHANGES_DONE",
            ErrorCode::NoPathToDone => "NO_PATH_TO_DONE",
            ErrorCode::EntriesOverdue => "ENTRIES_OVERDUE",
            ErrorCode::UpdatesOff => "UPDATES_OFF",
            ErrorCode::NotBundledCli => "NOT_BUNDLED_CLI",
            ErrorCode::UpdatesFromPackageManager => "UPDATES_FROM_PACKAGE_MANAGER",
            ErrorCode::SyncUrlNotHttps => "SYNC_URL_NOT_HTTPS",
            ErrorCode::SyncTokenInvalid => "SYNC_TOKEN_INVALID",
            ErrorCode::SyncServiceUnreachable => "SYNC_SERVICE_UNREACHABLE",
            ErrorCode::SyncAlreadyConnected => "SYNC_ALREADY_CONNECTED",
            ErrorCode::SyncMachineRemoved => "SYNC_MACHINE_REMOVED",
            ErrorCode::SyncShareUnconfirmed => "SYNC_SHARE_UNCONFIRMED",
            ErrorCode::SyncNotConnected => "SYNC_NOT_CONNECTED",
            ErrorCode::SyncOperationRefused => "SYNC_OPERATION_REFUSED",
            ErrorCode::WorkspaceNotLinked => "WORKSPACE_NOT_LINKED",
            ErrorCode::WorkspaceLinked => "WORKSPACE_LINKED",
            ErrorCode::WorkspaceAmbiguous => "WORKSPACE_AMBIGUOUS",
            ErrorCode::SyncCopyStopped => "SYNC_COPY_STOPPED",
            ErrorCode::SyncConflictPending => "SYNC_CONFLICT_PENDING",
            ErrorCode::SyncConflictNotFound => "SYNC_CONFLICT_NOT_FOUND",
            ErrorCode::SyncWorkspaceStopped => "SYNC_WORKSPACE_STOPPED",
            ErrorCode::WorkspaceSharedFirst => "WORKSPACE_SHARED_FIRST",
            ErrorCode::SyncUpdateRequired => "SYNC_UPDATE_REQUIRED",
            ErrorCode::MachineUnknown => "MACHINE_UNKNOWN",
            ErrorCode::InstructionRenumbered => "INSTRUCTION_RENUMBERED",
            ErrorCode::InstructionOnOtherMachine => "INSTRUCTION_ON_OTHER_MACHINE",
            ErrorCode::ReferenceAmbiguous => "REFERENCE_AMBIGUOUS",
            ErrorCode::ChecklistOpen => "CHECKLIST_OPEN",
            ErrorCode::ChecklistItemNotFound => "CHECKLIST_ITEM_NOT_FOUND",
            ErrorCode::ChecklistItemNotOpen => "CHECKLIST_ITEM_NOT_OPEN",
            ErrorCode::ReopenNotAllowed => "REOPEN_NOT_ALLOWED",
            ErrorCode::HumanStepNeedsHumanStatus => "HUMAN_STEP_NEEDS_HUMAN_STATUS",
            ErrorCode::ContextCheck => "CONTEXT_CHECK",
            ErrorCode::WorkspaceRenamed => "WORKSPACE_RENAMED",
            ErrorCode::WorkspaceOnOtherMachine => "WORKSPACE_ON_OTHER_MACHINE",
            ErrorCode::SessionOnOtherMachine => "SESSION_ON_OTHER_MACHINE",
            ErrorCode::EntryOnOtherMachine => "ENTRY_ON_OTHER_MACHINE",
            ErrorCode::HumanOnly => "HUMAN_ONLY",
            ErrorCode::DeleteNotConfirmed => "DELETE_NOT_CONFIRMED",
            ErrorCode::WorkspaceDeleted => "WORKSPACE_DELETED",
            ErrorCode::WorkspaceCopySource => "WORKSPACE_COPY_SOURCE",
            ErrorCode::SyncDeleteUnsent => "SYNC_DELETE_UNSENT",
            ErrorCode::SyncLinkedUnsent => "SYNC_LINKED_UNSENT",
            ErrorCode::MachineUpdateRequired => "MACHINE_UPDATE_REQUIRED",
            ErrorCode::HarnessRequired => "HARNESS_REQUIRED",
            ErrorCode::HarnessExists => "HARNESS_EXISTS",
            ErrorCode::WakeOnFinished => "WAKE_ON_FINISHED",
            ErrorCode::EntriesNotDeletable => "ENTRIES_NOT_DELETABLE",
            ErrorCode::FinishedEntriesPending => "FINISHED_ENTRIES_PENDING",
            ErrorCode::StaleSessions => "STALE_SESSIONS",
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
    /// For a refusal over a hold that holds a session's writes, what tells a
    /// repeat of it, and the one line a repeat prints (retro-findings
    /// FR-041, FR-042). Never part of the output itself.
    pub hold: Option<Box<Hold>>,
    /// For a `NO_CHANGE` refusal, whether the command asked for exactly the
    /// state its subject is already in, so running it again is harmless: the
    /// CLI reports it as a success that changed nothing, after the refusal
    /// rolled its transaction back, so it writes, counts, settles, and
    /// acknowledges nothing (issue #141). Never part of the output itself.
    pub repeat: bool,
}

/// The hold a refusal is about: its fingerprint, the same for every
/// refusal while the same hold stands, and the one line a repeated refusal
/// prints instead of the full advice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    pub fingerprint: String,
    pub line: String,
}

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Error {
            code,
            message: message.into(),
            details: None,
            hold: None,
            repeat: false,
        }
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// Marks the refusal as one over a hold, with the hold's fingerprint and
    /// the one line a repeat prints.
    pub fn with_hold(mut self, fingerprint: impl Into<String>, line: impl Into<String>) -> Self {
        self.hold = Some(Box::new(Hold {
            fingerprint: fingerprint.into(),
            line: line.into(),
        }));
        self
    }

    /// Marks a `NO_CHANGE` refusal as a repeat: the command asked for
    /// exactly the state its subject is already in (issue #141).
    pub fn as_repeat(mut self) -> Self {
        self.repeat = true;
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
                "the Orc Notes database stayed busy past the timeout; try the command again",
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
