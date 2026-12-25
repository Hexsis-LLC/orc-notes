//! Between the CLI's commands and typed operations ([ADR 0019](../../../../docs/adr/0019-typed-sync-operations.md)).
//!
//! [`operation_of`] turns a write the CLI parsed into its operation, naming
//! every row by global ID, read before the write runs. [`command_of`] turns
//! an operation back into the command it was, naming each row as it's named
//! here now, so replay runs the same command code without the CLI's parser:
//! an operation can only ever be one of the writes it lists.

use crate::cli::{
    BodyArgs, ChecklistCommand, CheckpointCommand, Command, DeadlineCommand, EntryChangeArgs,
    EntryCommand, FogCommand, FollowUpFlags, FrictionCommand, FrictionFlags, HarnessCommand,
    HumanNoteArgs, HumanNoteCommand, HumanNoteFlags, HumanNotesArgs, InitArgs, InstructionsArgs,
    InstructionsCommand, LinkArgs, LinkTarget, LogArgs, LogCommand, MachineCommand, NextStepFlags,
    PolicyArgs, PolicyCommand, RequiredNextStep, RetroArgs, RetroCommand, SessionCommand,
    StatusCommand, SyncCommand, TransitionCommand, UnlinkArgs, WorkflowCommand, WorkspaceCommand,
};
use orcnotes_core::adopt::Adopting;
use orcnotes_core::next_step::NextStep;
use orcnotes_core::sync::operation::{self as op, Body, Operation, Ref, StatusRef};
use orcnotes_core::sync::scope;
use orcnotes_core::{Error, ErrorCode, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

/// What a write's command names, read in the write's transaction before it
/// runs: the workspace it acts in, the acting session, the instructions
/// `--for` names, and the human notes it read.
pub struct Naming<'a> {
    pub conn: &'a Connection,
    pub workspace: Option<i64>,
    pub session: Option<&'a str>,
    pub carry_out: &'a [String],
    pub human_notes: Option<&'a str>,
}

fn missing(what: &str, name: &str) -> Error {
    Error::new(
        ErrorCode::Storage,
        format!("couldn't name the {what} '{name}' by its global ID for the operation"),
    )
}

impl Naming<'_> {
    fn one(&self, sql: &str, params: impl rusqlite::Params, what: &str, was: &str) -> Result<Ref> {
        let gid: Option<String> = self
            .conn
            .query_row(sql, params, |row| row.get(0))
            .optional()?;
        gid.map(|gid| Ref {
            gid,
            was: was.to_owned(),
        })
        .ok_or_else(|| missing(what, was))
    }

    fn workspace_id(&self) -> Result<i64> {
        self.workspace
            .ok_or_else(|| missing("workspace", "of this folder"))
    }

    fn entry(&self, id: &str) -> Result<Ref> {
        let number = orcnotes_core::entry::parse_id(id)?;
        self.one(
            "SELECT gid FROM entries WHERE workspace_id = ?1 AND number = ?2",
            params![self.workspace_id()?, number],
            "entry",
            id,
        )
    }

    /// The version of the wake trigger `id` that a park written now is
    /// written against, as the operation names it (ADR 0029).
    fn wake_since(&self, id: &Option<String>) -> Result<Option<orcnotes_core::park::WakeSince>> {
        match id {
            Some(id) => orcnotes_core::park::since_now(self.conn, self.workspace_id()?, id),
            None => Ok(None),
        }
    }

    fn fog(&self, id: &str) -> Result<Ref> {
        let number = orcnotes_core::fog::parse_id(id)?;
        self.one(
            "SELECT gid FROM fog_items WHERE workspace_id = ?1 AND number = ?2",
            params![self.workspace_id()?, number],
            "fog item",
            id,
        )
    }

    fn instruction(&self, id: &str) -> Result<Ref> {
        let number = orcnotes_core::instruction::parse_id(id)?;
        orcnotes_core::instruction::ensure_current(self.conn, number, self.workspace)?;
        self.one(
            "SELECT gid FROM instructions WHERE number = ?1
               AND (workspace_id = ?2 OR workspace_id IS NULL)
             ORDER BY workspace_id IS NULL LIMIT 1",
            params![number, self.workspace],
            "instruction",
            id,
        )
    }

    fn session(&self, name: &str) -> Result<Ref> {
        self.one(
            "SELECT gid FROM sessions WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE
               AND deleted_at IS NULL",
            params![self.workspace_id()?, name],
            "session",
            name,
        )
    }

    /// Whether the session `name` is closed; not when there's none.
    fn is_closed(&self, name: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sessions
                WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE
                  AND deleted_at IS NULL AND closed_at IS NOT NULL)",
            params![self.workspace_id()?, name],
            |row| row.get(0),
        )?)
    }

    fn deleted_session(&self, name: &str, deleted_at: Option<&str>) -> Result<Ref> {
        self.one(
            "SELECT gid FROM sessions WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE
               AND deleted_at IS NOT NULL AND (?3 IS NULL OR deleted_at = ?3)
             ORDER BY deleted_at DESC LIMIT 1",
            params![self.workspace_id()?, name, deleted_at],
            "deleted session",
            name,
        )
    }

    fn workflow(&self, name: &str) -> Result<Ref> {
        self.one(
            "SELECT gid FROM workflows WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE",
            params![self.workspace_id()?, name],
            "workflow",
            name,
        )
    }

    fn status(&self, workflow: &str, status: &str) -> Result<Ref> {
        self.one(
            "SELECT st.gid FROM statuses st JOIN workflows w ON w.id = st.workflow_id
              WHERE w.workspace_id = ?1 AND w.name = ?2 COLLATE NOCASE
                AND st.name = ?3 COLLATE NOCASE",
            params![self.workspace_id()?, workflow, status],
            "status",
            status,
        )
    }

    fn status_ref(&self, target: &str) -> Result<StatusRef> {
        let (workflow, status) = crate::commands::workflow::split_target(target)?;
        Ok(StatusRef {
            workflow: self.workflow(&workflow)?,
            status: self.status(&workflow, &status)?,
        })
    }

    fn transition_from(&self, workflow: &str, from: &str) -> Result<Option<Ref>> {
        if from == "any" {
            return Ok(None);
        }
        self.status(workflow, from).map(Some)
    }

    fn machine(&self, name: &str) -> Result<Ref> {
        let stored: Option<String> = self
            .conn
            .query_row(
                "SELECT gid FROM machines WHERE name = ?1 COLLATE NOCASE ORDER BY id DESC LIMIT 1",
                [name],
                |row| row.get(0),
            )
            .optional()?;
        let gid = stored.or_else(|| {
            scope::writer().and_then(|writer| {
                writer
                    .known
                    .into_iter()
                    .find(|machine| machine.name.eq_ignore_ascii_case(name))
                    .map(|machine| machine.gid)
            })
        });
        gid.map(|gid| Ref {
            gid,
            was: name.to_owned(),
        })
        .ok_or_else(|| missing("machine", name))
    }

    /// The machine an instruction is scoped to, by its name or global ID,
    /// among the machines the writer knows (sync-service FR-032).
    fn scope_machine(&self, name: &str) -> Result<Ref> {
        scope::writer()
            .and_then(|writer| {
                writer
                    .known
                    .into_iter()
                    .find(|machine| machine.gid == name || machine.name.eq_ignore_ascii_case(name))
            })
            .map(|machine| Ref {
                gid: machine.gid,
                was: machine.name,
            })
            .ok_or_else(|| missing("machine", name))
    }

    /// The name the acting workspace has now, before the write changes it.
    fn workspace_name(&self) -> Result<String> {
        Ok(self.conn.query_row(
            "SELECT name FROM workspaces WHERE id = ?1",
            [self.workspace_id()?],
            |row| row.get(0),
        )?)
    }

    fn workspace_named(&self, name: &str) -> Result<Ref> {
        self.one(
            "SELECT gid FROM workspaces WHERE name = ?1",
            [name],
            "workspace",
            name,
        )
    }

    fn entries(&self, ids: &[String]) -> Result<Vec<Ref>> {
        ids.iter().map(|id| self.entry(id)).collect()
    }

    fn next_step(&self, text: &str, by: &str, runs_on: Option<&str>) -> Result<op::NextStep> {
        Ok(op::NextStep {
            text: text.to_owned(),
            by: by.to_owned(),
            runs_on: runs_on.map(|name| self.machine(name)).transpose()?,
        })
    }

    fn required(&self, flags: &RequiredNextStep) -> Result<op::NextStep> {
        self.next_step(&flags.next_step, &flags.next_by, flags.runs_on.as_deref())
    }

    fn optional(&self, flags: &NextStepFlags) -> Result<Option<op::NextStep>> {
        match (&flags.next_step, &flags.next_by) {
            (Some(text), Some(by)) => self.next_step(text, by, flags.runs_on.as_deref()).map(Some),
            _ => Ok(None),
        }
    }

    fn human_notes(&self, given: bool) -> Result<Option<op::HumanNotes>> {
        if !given {
            return Ok(None);
        }
        let text = self.human_notes.unwrap_or_default();
        let parsed: serde_json::Map<String, Value> = match serde_json::from_str(text) {
            Ok(parsed) => parsed,
            // The command refuses notes that aren't an object itself.
            Err(_) => return Ok(Some(op::HumanNotes { notes: Vec::new() })),
        };
        let notes = parsed
            .into_iter()
            .map(|(id, note)| {
                Ok((
                    self.entry(&id)?,
                    note.as_str().map(str::to_owned).unwrap_or_default(),
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Some(op::HumanNotes { notes }))
    }

    fn link_target(&self, target: &LinkTarget) -> Result<op::LinkTarget> {
        match (&target.part_of, &target.blocked_by, &target.related_to) {
            (Some(id), _, _) => Ok(op::LinkTarget::PartOf(self.entry(id)?)),
            (_, Some(id), _) => Ok(op::LinkTarget::BlockedBy(self.entry(id)?)),
            (_, _, Some(id)) => Ok(op::LinkTarget::RelatedTo(self.entry(id)?)),
            _ => Err(Error::new(ErrorCode::Usage, "a link names its target")),
        }
    }

    fn follow_ups(&self, flags: &FollowUpFlags) -> Result<op::FollowUps> {
        let workflow = flags.follow_up_workflow.as_deref();
        Ok(op::FollowUps {
            titles: flags.follow_up.clone(),
            next_steps: flags.follow_up_next.clone(),
            next_bys: flags.follow_up_by.clone(),
            runs_on: flags
                .follow_up_runs_on
                .iter()
                .map(|name| self.machine(name).map(Some))
                .collect::<Result<_>>()?,
            workflow: workflow.map(|name| self.workflow(name)).transpose()?,
            status: match (workflow, &flags.follow_up_status) {
                (Some(workflow), Some(status)) => Some(self.status(workflow, status)?),
                _ => None,
            },
        })
    }

    fn body<T>(&self, args: T) -> Result<Body<T>> {
        Ok(Body {
            scrubbed: None,
            v: op::BODY_VERSION,
            session: self.session.map(|name| self.session(name)).transpose()?,
            carry_out: self
                .carry_out
                .iter()
                .map(|id| self.instruction(id))
                .collect::<Result<_>>()?,
            args,
            new: op::New::default(),
            writer: op::Writer {
                name: String::new(),
                slot: 0,
                known: Vec::new(),
            },
            expect: Default::default(),
            effects: Default::default(),
        })
    }
}

/// Whether `command` is a write whose operation is recorded: every write
/// but `workspace link` and `workspace unlink`, whose write records what this
/// machine's part is linked to itself.
pub fn records(command: &Command) -> bool {
    command.kind() == crate::cli::Kind::Write
        && !matches!(
            command,
            Command::Workspace(WorkspaceCommand::Link { .. } | WorkspaceCommand::Unlink { .. })
                | Command::Entry(EntryCommand::Merge { .. } | EntryCommand::Unmerge { .. })
        )
}

/// Whether the write acts in a workspace, so its envelope names one: every
/// write but `machine add`, `harness add`, and a global or harness
/// instruction's change.
pub fn in_workspace(command: &Command) -> bool {
    match command {
        Command::Machine(_) | Command::Harness(_) => false,
        Command::Instructions(InstructionsArgs {
            command: Some(InstructionsCommand::Add { layer, .. }),
            ..
        }) => layer.to_string() == "workspace",
        Command::Friction(FrictionCommand::Policy(PolicyArgs {
            command: Some(PolicyCommand::Set { scope, .. } | PolicyCommand::Clear { scope, .. }),
        })) => scope.to_string() == "workspace",
        _ => true,
    }
}

/// The workspace the write `command` acts in, when run in `located`'s
/// checkout: `located` for a write that acts in one, and none for a
/// machine-level write, so its envelope names no workspace. An instruction's
/// edit or removal acts where the instruction lives: a global or harness
/// one is machine-level even when edited from inside a checkout.
pub fn acting_workspace<'w>(
    conn: &Connection,
    command: &Command,
    located: Option<&'w orcnotes_core::workspace::Workspace>,
) -> Result<Option<&'w orcnotes_core::workspace::Workspace>> {
    if !in_workspace(command) {
        return Ok(None);
    }
    if let Command::Instructions(InstructionsArgs {
        command: Some(InstructionsCommand::Edit { id, .. } | InstructionsCommand::Remove { id, .. }),
        ..
    }) = command
    {
        let machine_level = orcnotes_core::instruction::get(conn, id, located)
            .is_ok_and(|found| found.workspace_id.is_none());
        if machine_level {
            return Ok(None);
        }
    }
    Ok(located)
}

/// The operation of the write `command`, every row it names read now, before
/// the write runs; `None` for a write that records none.
pub fn operation_of(naming: &Naming<'_>, command: &Command) -> Result<Option<Operation>> {
    if !records(command) {
        return Ok(None);
    }
    // Several deletes are each their own operation, which
    // `Context::delete_entries` records (prune-old-work FR-008).
    if matches!(command, Command::Entry(EntryCommand::Delete { entries, .. }) if entries.len() != 1)
    {
        return Ok(None);
    }
    let n = naming;
    // So is each of several keeps, by `Context::keep_sessions`. A closed
    // session is kept on this machine alone (prune-old-work FR-011).
    if let Command::Session(SessionCommand::Keep { names, .. }) = command
        && (names.len() != 1 || n.is_closed(&names[0])?)
    {
        return Ok(None);
    }
    let operation = match command {
        Command::Init(InitArgs { empty, from, name }) => {
            Operation::WorkspaceCreate(n.body(op::WorkspaceCreate {
                name: name.clone().unwrap_or_default(),
                remote_url: None,
                source: match (from, empty) {
                    (Some(from), _) => op::InitSource::CopyFrom(n.workspace_named(from)?),
                    (None, true) => op::InitSource::Empty,
                    (None, false) => op::InitSource::Baseline,
                },
            })?)
        }
        Command::Workspace(WorkspaceCommand::Rename { new_name, reason }) => {
            Operation::WorkspaceRename(n.body(op::WorkspaceRename {
                from: n.workspace_name()?,
                to: new_name.clone(),
                reason: reason.clone(),
            })?)
        }
        Command::Workspace(WorkspaceCommand::Set {
            idle_after,
            clear_idle_after,
            drift_after,
            clear_drift_after,
            friction_after,
            clear_friction_after,
            checkpoint_every,
            clear_checkpoint_every,
            checkpoint_min_interval,
            clear_checkpoint_min_interval,
            context_check_every,
            clear_context_check_every,
            context_check_after,
            clear_context_check_after,
            deadline_warning,
            clear_deadline_warning,
            user_said,
        }) => Operation::WorkspaceSet(n.body(op::WorkspaceSet {
            idle_after: idle_after.clone(),
            clear_idle_after: *clear_idle_after,
            drift_after: drift_after.clone(),
            clear_drift_after: *clear_drift_after,
            friction_after: friction_after.clone(),
            clear_friction_after: *clear_friction_after,
            checkpoint_every: checkpoint_every.clone(),
            clear_checkpoint_every: *clear_checkpoint_every,
            checkpoint_min_interval: checkpoint_min_interval.clone(),
            clear_checkpoint_min_interval: *clear_checkpoint_min_interval,
            context_check_every: context_check_every.clone(),
            clear_context_check_every: *clear_context_check_every,
            context_check_after: context_check_after.clone(),
            clear_context_check_after: *clear_context_check_after,
            deadline_warning: deadline_warning.clone(),
            clear_deadline_warning: *clear_deadline_warning,
            user_said: user_said.clone(),
        })?),
        Command::Machine(MachineCommand::Add { name, reason }) => {
            Operation::MachineAdd(n.body(op::MachineAdd {
                name: name.clone(),
                reason: reason.clone(),
            })?)
        }
        Command::Harness(HarnessCommand::Add { id, name }) => {
            Operation::HarnessAdd(n.body(op::HarnessAdd {
                id: id.clone(),
                name: name.clone(),
            })?)
        }
        Command::Session(session) => match session {
            SessionCommand::Start { name, harness } => {
                Operation::SessionStart(n.body(op::SessionStart {
                    name: name.clone(),
                    harness: harness.clone(),
                })?)
            }
            SessionCommand::Resume {
                name,
                harness,
                reason,
                ..
            } => {
                let target = n.session(name)?;
                // Whether it moves the session, judged as the resume judges
                // it, before it runs (review round 1 of #234, M2).
                let runs_on: Option<String> = n.conn.query_row(
                    "SELECT m.gid FROM sessions s LEFT JOIN machines m ON m.id = s.machine_id
                      WHERE s.gid = ?1",
                    [&target.gid],
                    |row| row.get(0),
                )?;
                let moves = !orcnotes_core::session::is_here(n.conn, runs_on.as_deref())?;
                Operation::SessionResume(n.body(op::SessionResume {
                    target,
                    harness: harness.clone(),
                    reason: reason.clone(),
                    moves,
                })?)
            }
            SessionCommand::Close { name } => Operation::SessionClose(n.body(op::SessionOnly {
                target: n.session(name)?,
            })?),
            SessionCommand::Reopen { name, reason } => {
                Operation::SessionReopen(n.body(op::SessionReason {
                    target: n.session(name)?,
                    reason: reason.clone(),
                })?)
            }
            // The user's words go in the reason, so the operation is the one
            // older machines read (prune-old-work FR-012).
            SessionCommand::Delete {
                name,
                reason,
                user_said,
            } => Operation::SessionDelete(n.body(op::SessionReason {
                target: n.session(name)?,
                reason: match user_said {
                    Some(words) => orcnotes_core::session::deleted_reason(reason, words),
                    None => reason.clone(),
                },
            })?),
            SessionCommand::Restore {
                name,
                deleted_at,
                reason,
            } => Operation::SessionRestore(n.body(op::SessionReason {
                target: n.deleted_session(name, deleted_at.as_deref())?,
                reason: reason.clone(),
            })?),
            SessionCommand::Keep { names, reason } => {
                Operation::SessionKeep(n.body(op::SessionReason {
                    target: n.session(&names[0])?,
                    reason: reason.clone(),
                })?)
            }
            SessionCommand::Check {
                have_all,
                missing,
                reload,
            } => {
                let answer = if *have_all {
                    op::CheckAnswer::HaveAll
                } else if *reload {
                    op::CheckAnswer::Reload
                } else if !missing.is_empty() {
                    op::CheckAnswer::Missing
                } else {
                    return Ok(None);
                };
                Operation::SessionCheck(
                    n.body(op::SessionCheck {
                        answer,
                        missing: missing
                            .iter()
                            .map(|id| n.instruction(id.trim()))
                            .collect::<Result<_>>()?,
                    })?,
                )
            }
            SessionCommand::Show { .. } | SessionCommand::List { .. } => return Ok(None),
        },
        Command::Instructions(InstructionsArgs {
            command: Some(instructions),
            ..
        }) => match instructions {
            InstructionsCommand::Add {
                text,
                layer,
                harness,
                cadence,
                machine,
            } => Operation::InstructionAdd(
                n.body(op::InstructionAdd {
                    text: text.clone(),
                    layer: layer.to_string(),
                    harness: harness.clone(),
                    cadence: cadence.to_string(),
                    machine: machine
                        .as_deref()
                        .map(|name| n.scope_machine(name))
                        .transpose()?,
                })?,
            ),
            InstructionsCommand::Edit {
                id,
                text,
                cadence,
                machine,
                any_machine,
            } => Operation::InstructionEdit(n.body(op::InstructionEdit {
                instruction: n.instruction(id)?,
                text: text.clone(),
                cadence: cadence.as_ref().map(ToString::to_string),
                scope: match (machine, any_machine) {
                    (Some(name), _) => Some(op::ScopeChange::Machine(n.scope_machine(name)?)),
                    (None, true) => Some(op::ScopeChange::AnyMachine),
                    (None, false) => None,
                },
            })?),
            InstructionsCommand::Remove { id, reason } => {
                Operation::InstructionRemove(n.body(op::InstructionRemove {
                    instruction: n.instruction(id)?,
                    reason: reason.clone(),
                })?)
            }
            InstructionsCommand::Ack { ids, note } => Operation::InstructionAck(
                n.body(op::InstructionAck {
                    instructions: ids
                        .iter()
                        .map(|id| n.instruction(id))
                        .collect::<Result<_>>()?,
                    note: note.clone(),
                })?,
            ),
            InstructionsCommand::List { .. } | InstructionsCommand::Pending => return Ok(None),
        },
        Command::Workflow(workflow) => workflow_operation(n, workflow)?,
        Command::Entry(entry) => entry_operation(n, entry)?,
        Command::Fog(fog) => match fog {
            FogCommand::Add { title, entry } => Operation::FogAdd(n.body(op::FogAdd {
                title: title.clone(),
                entry: entry.as_deref().map(|id| n.entry(id)).transpose()?,
            })?),
            FogCommand::Edit { fog, title } => Operation::FogEdit(n.body(op::FogEdit {
                fog: n.fog(fog)?,
                title: title.clone(),
            })?),
            FogCommand::Promote {
                fog,
                workflow,
                status,
                human_note,
                next_step,
            } => Operation::FogPromote(n.body(op::FogPromote {
                fog: n.fog(fog)?,
                workflow: n.workflow(workflow)?,
                status: n.status(workflow, status)?,
                human_note: human_note.human_note.clone(),
                next_step: n.required(next_step)?,
            })?),
            FogCommand::Move {
                fog,
                to_session,
                entry,
                reason,
            } => Operation::FogMove(n.body(op::FogMove {
                fog: n.fog(fog)?,
                to_session: n.session(to_session)?,
                entry: entry.as_deref().map(|id| n.entry(id)).transpose()?,
                reason: reason.clone(),
            })?),
            FogCommand::Dismiss { fog, reason } => {
                Operation::FogDismiss(n.body(op::FogReason {
                    fog: n.fog(fog)?,
                    reason: reason.clone(),
                })?)
            }
            FogCommand::List { .. } | FogCommand::History { .. } => return Ok(None),
        },
        Command::Log(LogArgs {
            command:
                Some(LogCommand::Add {
                    text,
                    entry,
                    follow_ups,
                    next_step,
                    next_by,
                    runs_on,
                    no_promise,
                }),
            ..
        }) => Operation::LogAdd(n.body(op::LogAdd {
            text: text.clone(),
            entries: n.entries(entry)?,
            follow_ups: n.follow_ups(follow_ups)?,
            next: match (next_step, next_by, entry.as_slice()) {
                (Some(text), Some(by), [one]) => Some(op::LogNext {
                    entry: n.entry(one)?,
                    next_step: n.next_step(text, by, runs_on.as_deref())?,
                }),
                _ => None,
            },
            no_promise: *no_promise,
        })?),
        Command::Friction(friction) => match friction {
            FrictionCommand::Add { kind, key, note } => {
                Operation::FrictionAdd(n.body(op::FrictionAdd {
                    friction_kind: kind.clone(),
                    key: key.clone(),
                    note: note.clone(),
                })?)
            }
            FrictionCommand::Settle {
                key,
                outcome,
                note,
                link,
                add_instruction,
                layer,
                harness,
                cadence,
                reason,
            } => Operation::FrictionSettle(n.body(op::FrictionSettle {
                key: key.clone(),
                outcome: outcome.to_string(),
                note: note.clone(),
                link: link.clone(),
                add_instruction: add_instruction.clone(),
                layer: layer.as_ref().map(ToString::to_string),
                harness: harness.clone(),
                cadence: cadence.as_ref().map(ToString::to_string),
                reason: reason.clone(),
            })?),
            FrictionCommand::Policy(PolicyArgs {
                command:
                    Some(PolicyCommand::Set {
                        kind,
                        mode,
                        scope,
                        user_said,
                    }),
            }) => Operation::PolicySet(n.body(op::PolicySet {
                friction_kind: kind.clone(),
                mode: mode.to_string(),
                scope: scope.to_string(),
                user_said: user_said.clone(),
            })?),
            FrictionCommand::Policy(PolicyArgs {
                command:
                    Some(PolicyCommand::Clear {
                        kind,
                        scope,
                        user_said,
                    }),
            }) => Operation::PolicyClear(n.body(op::PolicyClear {
                friction_kind: kind.clone(),
                scope: scope.to_string(),
                user_said: user_said.clone(),
            })?),
            _ => return Ok(None),
        },
        Command::Retro(RetroArgs {
            command:
                Some(RetroCommand::Record {
                    summary,
                    instructions,
                    issues,
                    entries,
                }),
            ..
        }) => Operation::RetroRecord(
            n.body(op::RetroRecord {
                summary: summary.clone(),
                instructions: instructions
                    .iter()
                    .map(|id| n.instruction(id))
                    .collect::<Result<_>>()?,
                issues: issues.clone(),
                entries: n.entries(entries)?,
            })?,
        ),
        Command::Checkpoint(CheckpointCommand::Run) => {
            Operation::CheckpointRun(n.body(op::Nothing {})?)
        }
        Command::Checkpoint(CheckpointCommand::Settle {
            items,
            outcome,
            note,
            follow_ups,
            friction,
        }) => Operation::CheckpointSettle(
            n.body(op::CheckpointSettle {
                items: items.clone(),
                outcome: outcome.to_string(),
                note: note.clone(),
                follow_ups: n.follow_ups(follow_ups)?,
                friction: friction
                    .friction_kind
                    .iter()
                    .zip(&friction.friction_key)
                    .enumerate()
                    .map(|(index, (kind, key))| op::SettleFriction {
                        friction_kind: kind.clone(),
                        key: key.clone(),
                        note: friction.friction_note.get(index).cloned(),
                    })
                    .collect(),
            })?,
        ),
        Command::Sync(SyncCommand::Settle {
            id, redo, reason, ..
        }) => {
            let conflict = orcnotes_core::sync::conflicts::find_by_id(n.conn, id)?;
            Operation::SyncSettle(n.body(op::SyncSettle {
                conflict: conflict.op,
                number: conflict.number,
                settlement: if *redo { "redo" } else { "drop" }.to_owned(),
                reason: reason.clone(),
            })?)
        }
        _ => return Ok(None),
    };
    let mut operation = operation;
    operation.set_body_version();
    Ok(Some(operation))
}

fn workflow_operation(n: &Naming<'_>, command: &WorkflowCommand) -> Result<Operation> {
    Ok(match command {
        WorkflowCommand::Create { name } => {
            Operation::WorkflowCreate(n.body(op::WorkflowCreate { name: name.clone() })?)
        }
        WorkflowCommand::Rename { workflow, new_name } => {
            Operation::WorkflowRename(n.body(op::WorkflowRename {
                workflow: n.workflow(workflow)?,
                new_name: new_name.clone(),
            })?)
        }
        WorkflowCommand::Delete {
            workflow,
            move_to,
            change,
        } => Operation::WorkflowDelete(n.body(op::WorkflowDelete {
            workflow: n.workflow(workflow)?,
            move_to: move_to.as_deref().map(|to| n.status_ref(to)).transpose()?,
            human_notes: n.human_notes(change.human_notes.is_some())?,
            reason: change.reason.clone(),
        })?),
        WorkflowCommand::MoveEntries { from, to, change } => {
            Operation::MoveEntries(n.body(op::MoveEntries {
                from: n.status_ref(from)?,
                to: n.status_ref(to)?,
                human_notes: n.human_notes(change.human_notes.is_some())?,
                reason: change.reason.clone(),
            })?)
        }
        WorkflowCommand::Status(status) => match status {
            StatusCommand::Add {
                workflow,
                status,
                group,
                needs_human,
                requires_reason,
                check_within,
                after,
            } => Operation::StatusAdd(
                n.body(op::StatusAdd {
                    workflow: n.workflow(workflow)?,
                    name: status.clone(),
                    group: group.to_string(),
                    needs_human: *needs_human,
                    requires_reason: *requires_reason,
                    check_within: check_within.clone(),
                    after: after
                        .as_deref()
                        .map(|after| n.status(workflow, after))
                        .transpose()?,
                })?,
            ),
            StatusCommand::Rename {
                workflow,
                status,
                new_name,
            } => Operation::StatusRename(n.body(op::StatusRename {
                workflow: n.workflow(workflow)?,
                status: n.status(workflow, status)?,
                new_name: new_name.clone(),
            })?),
            StatusCommand::Set {
                workflow,
                status,
                group,
                needs_human,
                not_needs_human,
                requires_reason,
                not_requires_reason,
                check_within,
                clear_check_within,
                position,
                change,
            } => Operation::StatusSet(n.body(op::StatusSet {
                workflow: n.workflow(workflow)?,
                status: n.status(workflow, status)?,
                group: group.as_ref().map(ToString::to_string),
                needs_human: *needs_human,
                not_needs_human: *not_needs_human,
                requires_reason: *requires_reason,
                not_requires_reason: *not_requires_reason,
                check_within: check_within.clone(),
                clear_check_within: *clear_check_within,
                position: *position,
                human_notes: n.human_notes(change.human_notes.is_some())?,
            })?),
            StatusCommand::Merge {
                workflow,
                status,
                into,
                change,
            } => Operation::StatusMerge(n.body(op::StatusMerge {
                workflow: n.workflow(workflow)?,
                status: n.status(workflow, status)?,
                into: n.status(workflow, into)?,
                human_notes: n.human_notes(change.human_notes.is_some())?,
                reason: change.reason.clone(),
            })?),
            StatusCommand::Remove {
                workflow,
                status,
                move_to,
                change,
            } => Operation::StatusRemove(
                n.body(op::StatusRemove {
                    workflow: n.workflow(workflow)?,
                    status: n.status(workflow, status)?,
                    move_to: move_to
                        .as_deref()
                        .map(|to| n.status(workflow, to))
                        .transpose()?,
                    human_notes: n.human_notes(change.human_notes.is_some())?,
                    reason: change.reason.clone(),
                })?,
            ),
        },
        WorkflowCommand::Transition(transition) => {
            let (workflow, from, to, requires, not_requires) = match transition {
                TransitionCommand::Add {
                    workflow,
                    from,
                    to,
                    requires_reason,
                } => (workflow, from, to, *requires_reason, false),
                TransitionCommand::Set {
                    workflow,
                    from,
                    to,
                    requires_reason,
                    not_requires_reason,
                } => (workflow, from, to, *requires_reason, *not_requires_reason),
                TransitionCommand::Remove { workflow, from, to } => {
                    (workflow, from, to, false, false)
                }
            };
            let body = n.body(op::Transition {
                workflow: n.workflow(workflow)?,
                from: n.transition_from(workflow, from)?,
                to: n.status(workflow, to)?,
                requires_reason: requires,
                not_requires_reason: not_requires,
            })?;
            match transition {
                TransitionCommand::Add { .. } => Operation::TransitionAdd(body),
                TransitionCommand::Set { .. } => Operation::TransitionSet(body),
                TransitionCommand::Remove { .. } => Operation::TransitionRemove(body),
            }
        }
        WorkflowCommand::List | WorkflowCommand::Show { .. } => {
            return Err(Error::new(ErrorCode::Usage, "a read records no operation"));
        }
    })
}

fn entry_operation(n: &Naming<'_>, command: &EntryCommand) -> Result<Operation> {
    Ok(match command {
        EntryCommand::Add {
            title,
            workflow,
            status,
            body,
            human_note,
            next_step,
            part_of,
            blocked_by,
            related_to,
            deadline,
        } => Operation::EntryAdd(n.body(op::EntryAdd {
            title: title.clone(),
            workflow: n.workflow(workflow)?,
            status: n.status(workflow, status)?,
            body: body.body.clone(),
            human_note: human_note.human_note.clone(),
            next_step: n.required(next_step)?,
            part_of: part_of.as_deref().map(|id| n.entry(id)).transpose()?,
            blocked_by: n.entries(blocked_by)?,
            related_to: n.entries(related_to)?,
            deadline: deadline.clone(),
        })?),
        EntryCommand::Adopt {
            adopting, reason, ..
        } => {
            let adopted = |one: &Adopting| -> Result<op::AdoptedEntry> {
                Ok(op::AdoptedEntry {
                    original: one.original.clone(),
                    title: one.title.clone(),
                    body: one.body.clone(),
                    workflow: n.workflow(&one.workflow)?,
                    status: n.status(&one.workflow, &one.status)?,
                    human_note: one.human_note.clone(),
                    next_step: one
                        .next_step
                        .as_ref()
                        .map(|next| n.next_step(next.text(), next.by().as_str(), next.machine()))
                        .transpose()?,
                    deadline_at: one.deadline_at.clone(),
                    checklist: one.checklist.clone(),
                    part_of: one.part_of,
                    blocked_by: one.blocked_by.clone(),
                    related_to: one.related_to.clone(),
                })
            };
            Operation::EntryAdopt(n.body(op::EntryAdopt {
                entries: adopting.iter().map(adopted).collect::<Result<_>>()?,
                reason: reason.clone(),
            })?)
        }
        EntryCommand::Merge { .. } | EntryCommand::Unmerge { .. } => {
            return Err(Error::new(
                ErrorCode::Usage,
                "a merge is sent with the workspace's links",
            ));
        }
        EntryCommand::Edit {
            entry,
            title,
            body,
            append,
            clear_body,
            human_note,
            next_step,
            human_note_unchanged,
        } => Operation::EntryEdit(n.body(op::EntryEdit {
            entry: n.entry(entry)?,
            title: title.clone(),
            body: body.body.clone(),
            append: append.clone(),
            clear_body: *clear_body,
            human_note: human_note.human_note.clone(),
            next_step: n.optional(next_step)?,
            human_note_unchanged: *human_note_unchanged,
        })?),
        EntryCommand::Status {
            entry,
            status,
            reason,
            human_note,
            next_step,
            revisit,
            wake_on,
        } => {
            let workflow: String = n.conn.query_row(
                "SELECT w.name FROM entries e JOIN workflows w ON w.id = e.workflow_id
                  WHERE e.gid = ?1",
                [n.entry(entry)?.gid],
                |row| row.get(0),
            )?;
            Operation::EntryStatus(n.body(op::EntryStatus {
                entry: n.entry(entry)?,
                status: n.status(&workflow, status)?,
                reason: reason.clone(),
                human_note: human_note.human_note.clone(),
                next_step: n.optional(next_step)?,
                revisit: revisit.clone(),
                wake_on: wake_on.as_ref().map(|id| n.entry(id)).transpose()?,
                wake_since: n.wake_since(wake_on)?,
            })?)
        }
        EntryCommand::Workflow {
            entry,
            workflow,
            status,
            reason,
            human_note,
            next_step,
        } => Operation::EntryWorkflow(n.body(op::EntryWorkflow {
            entry: n.entry(entry)?,
            workflow: n.workflow(workflow)?,
            status: n.status(workflow, status)?,
            reason: reason.clone(),
            human_note: human_note.human_note.clone(),
            next_step: n.optional(next_step)?,
        })?),
        EntryCommand::Move {
            entry,
            to_session,
            reason,
        } => Operation::EntryMove(n.body(op::EntryMove {
            entry: n.entry(entry)?,
            to_session: n.session(to_session)?,
            reason: reason.clone(),
        })?),
        EntryCommand::Next {
            entry,
            next_step,
            next_by,
            runs_on,
            revisit,
            still_current,
            note,
            wake_on,
            reason,
        } => Operation::EntryNext(n.body(op::EntryNext {
            entry: n.entry(entry)?,
            next_step: match (next_step, next_by) {
                (Some(text), Some(by)) => Some(n.next_step(text, by, runs_on.as_deref())?),
                _ => None,
            },
            revisit: revisit.clone(),
            still_current: still_current.then(|| op::StillCurrent {
                note: note.clone().unwrap_or_default(),
            }),
            wake_on: wake_on.as_ref().map(|id| n.entry(id)).transpose()?,
            wake_since: n.wake_since(wake_on)?,
            reason: reason.clone(),
        })?),
        EntryCommand::Touch {
            entry,
            note,
            revisit,
            wake_on,
        } => Operation::EntryTouch(n.body(op::EntryTouch {
            entry: n.entry(entry)?,
            note: note.clone(),
            revisit: revisit.clone(),
            wake_on: wake_on.as_ref().map(|id| n.entry(id)).transpose()?,
            wake_since: n.wake_since(wake_on)?,
        })?),
        EntryCommand::Delete { entries, reason } => {
            Operation::EntryDelete(n.body(op::EntryReason {
                entry: n.entry(&entries[0])?,
                reason: reason.clone(),
            })?)
        }
        // The line it logs; what was kept is this machine's own.
        EntryCommand::KeepFinished { reason } => {
            let session = n.session(n.session.unwrap_or_default())?;
            let row = n.conn.query_row(
                "SELECT id FROM sessions WHERE gid = ?1",
                [&session.gid],
                |row| row.get(0),
            )?;
            let session = orcnotes_core::session::get(n.conn, row)?;
            Operation::LogAdd(n.body(op::LogAdd {
                text: orcnotes_core::finished::kept_text(n.conn, &session, reason)?,
                entries: Vec::new(),
                follow_ups: Default::default(),
                next: None,
                no_promise: true,
            })?)
        }
        EntryCommand::Restore {
            entry,
            reason,
            human_note,
            next_step,
        } => Operation::EntryRestore(n.body(op::EntryRestore {
            entry: n.entry(entry)?,
            reason: reason.clone(),
            human_note: human_note.human_note.clone(),
            next_step: n.optional(next_step)?,
        })?),
        EntryCommand::HumanNote(HumanNoteArgs {
            command: Some(HumanNoteCommand::Set { entry, text, .. }),
            ..
        }) => Operation::HumanNoteSet(n.body(op::HumanNoteSet {
            entry: n.entry(entry)?,
            text: text.clone().unwrap_or_default(),
        })?),
        EntryCommand::Reopen {
            entry,
            reason,
            human_note,
            next_step,
        } => Operation::EntryReopen(n.body(op::EntryReopen {
            entry: n.entry(entry)?,
            reason: reason.clone(),
            human_note: human_note.human_note.clone(),
            next_step: n.required(next_step)?,
        })?),
        EntryCommand::Deadline(DeadlineCommand::Set {
            entry,
            when,
            reason,
        }) => Operation::EntryDeadline(n.body(op::EntryDeadline {
            entry: n.entry(entry)?,
            deadline: Some(when.clone()),
            reason: reason.clone(),
        })?),
        EntryCommand::Deadline(DeadlineCommand::Clear { entry, reason }) => {
            Operation::EntryDeadline(n.body(op::EntryDeadline {
                entry: n.entry(entry)?,
                deadline: None,
                reason: Some(reason.clone()),
            })?)
        }
        EntryCommand::Checklist(ChecklistCommand::Add { entry, texts, .. }) => {
            Operation::EntryChecklistAdd(n.body(op::EntryChecklistAdd {
                entry: n.entry(entry)?,
                items: texts.clone(),
            })?)
        }
        EntryCommand::Checklist(ChecklistCommand::Tick {
            entry,
            item,
            evidence,
        }) => Operation::EntryChecklistTick(n.body(op::EntryChecklistTick {
            entry: n.entry(entry)?,
            item: *item,
            evidence: evidence.clone(),
        })?),
        EntryCommand::Checklist(ChecklistCommand::Waive {
            entry,
            items,
            reason,
        }) => Operation::EntryChecklistWaive(n.body(op::EntryChecklistWaive {
            entry: n.entry(entry)?,
            items: items.clone(),
            reason: reason.clone(),
        })?),
        EntryCommand::Link(LinkArgs {
            entry,
            target,
            replace,
            reason,
        }) => Operation::EntryLink(n.body(op::EntryLink {
            entry: n.entry(entry)?,
            target: n.link_target(target)?,
            replace: *replace,
            reason: reason.clone(),
        })?),
        EntryCommand::Unlink(UnlinkArgs {
            entry,
            target,
            reason,
        }) => Operation::EntryUnlink(n.body(op::EntryUnlink {
            entry: n.entry(entry)?,
            target: n.link_target(target)?,
            reason: reason.clone(),
        })?),
        _ => return Err(Error::new(ErrorCode::Usage, "a read records no operation")),
    })
}

// Back to commands --------------------------------------------------------

/// The names rows have here now, by global ID, for a replay.
struct Names<'a> {
    conn: &'a Connection,
    /// The operation's workspace here, which every row it names in a
    /// workspace must sit in.
    workspace: Option<i64>,
}

impl Names<'_> {
    fn missing(gid: &Ref, what: &str) -> Error {
        Error::new(
            ErrorCode::Storage,
            format!(
                "the operation names the {what} {} ({}), which this machine hasn't received",
                gid.was, gid.gid
            ),
        )
    }

    /// Refuses a workflow or status that was deleted, removed or merged,
    /// saying which: its row never comes back, so what names it never
    /// applies (issue #277).
    fn ensure_not_removed(&self, gid: &Ref) -> Result<()> {
        match orcnotes_core::workflow::removal_of(self.conn, &gid.gid)? {
            Some(removal) => Err(Error::new(
                removal.code,
                format!("the operation names {}", removal.what),
            )),
            None => Ok(()),
        }
    }

    fn elsewhere(gid: &Ref, what: &str) -> Error {
        Error::new(
            ErrorCode::Storage,
            format!(
                "the operation names the {what} {} ({}), which isn't in the operation's workspace",
                gid.was, gid.gid
            ),
        )
    }

    fn workspace_id(&self, gid: &Ref, what: &str) -> Result<i64> {
        self.workspace.ok_or_else(|| Self::elsewhere(gid, what))
    }

    /// The name or short ID `sql` selects for the row `gid` names, with the
    /// workspace that row sits in, which must be the operation's.
    fn scoped(&self, sql: &str, gid: &Ref, what: &str) -> Result<String> {
        let workspace = self.workspace_id(gid, what)?;
        let (name, sits_in): (String, i64) = self
            .conn
            .query_row(sql, [&gid.gid], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?
            .ok_or_else(|| Self::missing(gid, what))?;
        if sits_in != workspace {
            return Err(Self::elsewhere(gid, what));
        }
        Ok(name)
    }

    fn one(&self, sql: &str, gid: &Ref, what: &str) -> Result<String> {
        self.conn
            .query_row(sql, [&gid.gid], |row| row.get(0))
            .optional()?
            .ok_or_else(|| Self::missing(gid, what))
    }

    fn entry(&self, r: &Ref) -> Result<String> {
        self.scoped(
            "SELECT 'e' || number, workspace_id FROM entries WHERE gid = ?1",
            r,
            "entry",
        )
    }

    fn fog(&self, r: &Ref) -> Result<String> {
        self.scoped(
            "SELECT 'f' || number, workspace_id FROM fog_items WHERE gid = ?1",
            r,
            "fog item",
        )
    }

    /// An instruction's short ID: one in the operation's workspace, or a
    /// global or harness one whose number no instruction of that workspace
    /// has, so the command finds this one by it.
    fn instruction(&self, r: &Ref) -> Result<String> {
        let (number, sits_in): (i64, Option<i64>) = self
            .conn
            .query_row(
                "SELECT number, workspace_id FROM instructions WHERE gid = ?1",
                [&r.gid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| Self::missing(r, "instruction"))?;
        match sits_in {
            Some(sits_in) if Some(sits_in) == self.workspace => {}
            Some(_) => return Err(Self::elsewhere(r, "instruction")),
            None => {
                let shadowed = self
                    .conn
                    .query_row(
                        "SELECT 1 FROM instructions WHERE workspace_id = ?1 AND number = ?2",
                        params![self.workspace, number],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some();
                if shadowed {
                    return Err(Self::elsewhere(r, "instruction"));
                }
            }
        }
        Ok(format!("i{number}"))
    }

    fn session(&self, r: &Ref) -> Result<String> {
        self.scoped(
            "SELECT name, workspace_id FROM sessions WHERE gid = ?1",
            r,
            "session",
        )
    }

    fn deleted_at(&self, r: &Ref) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT deleted_at FROM sessions WHERE gid = ?1",
                [&r.gid],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    }

    fn workflow(&self, r: &Ref) -> Result<String> {
        self.ensure_not_removed(r)?;
        self.scoped(
            "SELECT name, workspace_id FROM workflows WHERE gid = ?1",
            r,
            "workflow",
        )
    }

    fn status(&self, r: &Ref) -> Result<String> {
        self.ensure_not_removed(r)?;
        self.scoped(
            "SELECT s.name, w.workspace_id FROM statuses s JOIN workflows w ON w.id = s.workflow_id
             WHERE s.gid = ?1",
            r,
            "status",
        )
    }

    /// A status's name, refusing one that isn't in the workflow `workflow`,
    /// where the command looks it up.
    fn status_in(&self, workflow: &Ref, r: &Ref) -> Result<String> {
        let name = self.status(r)?;
        let belongs = self
            .conn
            .query_row(
                "SELECT 1 FROM statuses s JOIN workflows w ON w.id = s.workflow_id
                 WHERE s.gid = ?1 AND w.gid = ?2",
                [&r.gid, &workflow.gid],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !belongs {
            return Err(Self::elsewhere(r, "status"));
        }
        Ok(name)
    }

    /// A status's name, refusing one that isn't in the workflow the entry
    /// `entry` is in now, where the command looks it up.
    fn status_of_entry(&self, entry: &Ref, r: &Ref) -> Result<String> {
        let name = self.status(r)?;
        let belongs = self
            .conn
            .query_row(
                "SELECT 1 FROM statuses s JOIN entries e ON e.workflow_id = s.workflow_id
                 WHERE s.gid = ?1 AND e.gid = ?2",
                [&r.gid, &entry.gid],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !belongs {
            return Err(Self::elsewhere(r, "status"));
        }
        Ok(name)
    }

    fn status_ref(&self, r: &StatusRef) -> Result<String> {
        Ok(format!(
            "{}:{}",
            self.workflow(&r.workflow)?,
            self.status_in(&r.workflow, &r.status)?
        ))
    }

    fn transition_from(&self, workflow: &Ref, r: &Option<Ref>) -> Result<String> {
        match r {
            None => Ok("any".to_owned()),
            Some(r) => self.status_in(workflow, r),
        }
    }

    fn workspace(&self, r: &Ref) -> Result<String> {
        self.one("SELECT name FROM workspaces WHERE gid = ?1", r, "workspace")
    }

    /// A machine's name here, or the name the writer gave a connected
    /// machine this one hasn't met.
    fn machine(&self, r: &Ref) -> Result<String> {
        Ok(self
            .conn
            .query_row(
                "SELECT name FROM machines WHERE gid = ?1",
                [&r.gid],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| r.was.clone()))
    }

    fn entries(&self, refs: &[Ref]) -> Result<Vec<String>> {
        refs.iter().map(|r| self.entry(r)).collect()
    }

    fn required(&self, next: &op::NextStep) -> Result<RequiredNextStep> {
        Ok(RequiredNextStep {
            next_step: next.text.clone(),
            next_by: next.by.clone(),
            runs_on: next.runs_on.as_ref().map(|r| self.machine(r)).transpose()?,
        })
    }

    fn optional(&self, next: &Option<op::NextStep>) -> Result<NextStepFlags> {
        Ok(match next {
            Some(next) => NextStepFlags {
                next_step: Some(next.text.clone()),
                next_by: Some(next.by.clone()),
                runs_on: next.runs_on.as_ref().map(|r| self.machine(r)).transpose()?,
            },
            None => NextStepFlags {
                next_step: None,
                next_by: None,
                runs_on: None,
            },
        })
    }

    /// The notes as the command reads them, keyed by short ID here.
    fn human_notes(&self, notes: &Option<op::HumanNotes>) -> Result<Option<String>> {
        notes
            .as_ref()
            .map(|notes| {
                let mut object = serde_json::Map::new();
                for (entry, note) in &notes.notes {
                    object.insert(self.entry(entry)?, Value::String(note.clone()));
                }
                Ok(Value::Object(object).to_string())
            })
            .transpose()
    }

    fn link_target(&self, target: &op::LinkTarget) -> Result<LinkTarget> {
        let mut flags = LinkTarget {
            part_of: None,
            blocked_by: None,
            related_to: None,
        };
        match target {
            op::LinkTarget::PartOf(r) => flags.part_of = Some(self.entry(r)?),
            op::LinkTarget::BlockedBy(r) => flags.blocked_by = Some(self.entry(r)?),
            op::LinkTarget::RelatedTo(r) => flags.related_to = Some(self.entry(r)?),
        }
        Ok(flags)
    }

    fn follow_ups(&self, follow_ups: &op::FollowUps) -> Result<FollowUpFlags> {
        Ok(FollowUpFlags {
            follow_up: follow_ups.titles.clone(),
            follow_up_next: follow_ups.next_steps.clone(),
            follow_up_by: follow_ups.next_bys.clone(),
            follow_up_runs_on: follow_ups
                .runs_on
                .iter()
                .map(|r| match r {
                    Some(r) => self.machine(r),
                    None => Ok(String::new()),
                })
                .collect::<Result<_>>()?,
            follow_up_workflow: follow_ups
                .workflow
                .as_ref()
                .map(|r| self.workflow(r))
                .transpose()?,
            follow_up_status: follow_ups
                .status
                .as_ref()
                .map(|r| self.status(r))
                .transpose()?,
        })
    }
}

/// A replay's command: the command, its acting session and `--for`
/// instructions, its name as `--for` evidence names it, and the human notes
/// it reads in place of a file.
pub struct Replayed {
    pub command: Command,
    pub session: Option<String>,
    pub carry_out: Vec<String>,
    pub name: String,
    pub human_notes: Option<String>,
}

/// Where a replayed command reads human notes from: never a file.
pub const REPLAYED_NOTES: &str = "<the operation's human notes>";

fn body_args(body: &Option<String>) -> BodyArgs {
    BodyArgs {
        body: body.clone(),
        body_file: None,
    }
}

fn note_flags(note: &Option<String>) -> HumanNoteFlags {
    HumanNoteFlags {
        human_note: note.clone(),
        human_note_file: None,
    }
}

fn parse<T: std::str::FromStr<Err = Error>>(text: &str) -> Result<T> {
    text.parse()
}

/// The command `operation` was, with every row named as it's named here
/// now. A workspace's snapshot has no command and returns `None`.
pub fn command_of(
    conn: &Connection,
    operation: &Operation,
    workspace: Option<i64>,
) -> Result<Option<Replayed>> {
    let names = Names { conn, workspace };
    let n = &names;
    let mut notes = None;
    let change = |human_notes: &Option<op::HumanNotes>,
                  reason: &Option<String>,
                  notes: &mut Option<String>|
     -> Result<EntryChangeArgs> {
        *notes = n.human_notes(human_notes)?;
        Ok(EntryChangeArgs {
            human_notes: notes.as_ref().map(|_| REPLAYED_NOTES.to_owned()),
            reason: reason.clone(),
        })
    };
    let command = match operation {
        Operation::WorkspaceSnapshot(_)
        | Operation::MachineSnapshot(_)
        | Operation::WorkspaceLocate(_)
        | Operation::WorkspaceLink(_)
        | Operation::WorkspaceGroup(_)
        | Operation::OperationPart(_)
        // An erased operation applies as nothing; a delete is applied by
        // `orcnotes_core::sync::apply_workspace_delete`, not as a command
        // (workspace-delete FR-009, FR-011).
        | Operation::OperationErased(_)
        | Operation::WorkspaceDelete(_) => return Ok(None),
        Operation::WorkspaceCreate(b) => Command::Init(InitArgs {
            empty: matches!(b.args.source, op::InitSource::Empty),
            from: match &b.args.source {
                op::InitSource::CopyFrom(r) => Some(n.workspace(r)?),
                _ => None,
            },
            name: Some(b.args.name.clone()),
        }),
        Operation::WorkspaceSet(b) => {
            let a = &b.args;
            Command::Workspace(WorkspaceCommand::Set {
                idle_after: a.idle_after.clone(),
                clear_idle_after: a.clear_idle_after,
                drift_after: a.drift_after.clone(),
                clear_drift_after: a.clear_drift_after,
                friction_after: a.friction_after.clone(),
                clear_friction_after: a.clear_friction_after,
                checkpoint_every: a.checkpoint_every.clone(),
                clear_checkpoint_every: a.clear_checkpoint_every,
                checkpoint_min_interval: a.checkpoint_min_interval.clone(),
                clear_checkpoint_min_interval: a.clear_checkpoint_min_interval,
                context_check_every: a.context_check_every.clone(),
                clear_context_check_every: a.clear_context_check_every,
                context_check_after: a.context_check_after.clone(),
                clear_context_check_after: a.clear_context_check_after,
                deadline_warning: a.deadline_warning.clone(),
                clear_deadline_warning: a.clear_deadline_warning,
                user_said: a.user_said.clone(),
            })
        }
        Operation::WorkspaceRename(b) => Command::Workspace(WorkspaceCommand::Rename {
            new_name: b.args.to.clone(),
            reason: b.args.reason.clone(),
        }),
        Operation::MachineAdd(b) => Command::Machine(MachineCommand::Add {
            name: b.args.name.clone(),
            reason: b.args.reason.clone(),
        }),
        Operation::HarnessAdd(b) => Command::Harness(HarnessCommand::Add {
            id: b.args.id.clone(),
            name: b.args.name.clone(),
        }),
        Operation::SessionStart(b) => Command::Session(SessionCommand::Start {
            name: b.args.name.clone(),
            harness: b.args.harness.clone(),
        }),
        Operation::SessionResume(b) => Command::Session(SessionCommand::Resume {
            name: n.session(&b.args.target)?,
            harness: b.args.harness.clone(),
            reason: b.args.reason.clone(),
            moves: b.args.moves,
        }),
        Operation::SessionClose(b) => Command::Session(SessionCommand::Close {
            name: n.session(&b.args.target)?,
        }),
        Operation::SessionReopen(b) => Command::Session(SessionCommand::Reopen {
            name: n.session(&b.args.target)?,
            reason: b.args.reason.clone(),
        }),
        Operation::SessionDelete(b) => Command::Session(SessionCommand::Delete {
            name: n.session(&b.args.target)?,
            reason: b.args.reason.clone(),
            user_said: None,
        }),
        Operation::SessionRestore(b) => Command::Session(SessionCommand::Restore {
            name: n.session(&b.args.target)?,
            deleted_at: n.deleted_at(&b.args.target)?,
            reason: b.args.reason.clone(),
        }),
        Operation::SessionKeep(b) => Command::Session(SessionCommand::Keep {
            names: vec![n.session(&b.args.target)?],
            reason: b.args.reason.clone(),
        }),
        Operation::SessionCheck(b) => Command::Session(SessionCommand::Check {
            have_all: b.args.answer == op::CheckAnswer::HaveAll,
            missing: b
                .args
                .missing
                .iter()
                .map(|r| n.instruction(r))
                .collect::<Result<_>>()?,
            reload: b.args.answer == op::CheckAnswer::Reload,
        }),
        // A machine scope replays by its global ID, which the command
        // takes as readily as a name (sync-service FR-032).
        Operation::InstructionAdd(b) => instructions(InstructionsCommand::Add {
            text: b.args.text.clone(),
            layer: parse(&b.args.layer)?,
            harness: b.args.harness.clone(),
            cadence: parse(&b.args.cadence)?,
            machine: b.args.machine.as_ref().map(|r| r.gid.clone()),
        }),
        Operation::InstructionEdit(b) => instructions(InstructionsCommand::Edit {
            id: n.instruction(&b.args.instruction)?,
            text: b.args.text.clone(),
            cadence: b.args.cadence.as_deref().map(parse).transpose()?,
            machine: match &b.args.scope {
                Some(op::ScopeChange::Machine(r)) => Some(r.gid.clone()),
                _ => None,
            },
            any_machine: b.args.scope == Some(op::ScopeChange::AnyMachine),
        }),
        Operation::InstructionRemove(b) => instructions(InstructionsCommand::Remove {
            id: n.instruction(&b.args.instruction)?,
            reason: b.args.reason.clone(),
        }),
        Operation::InstructionAck(b) => instructions(InstructionsCommand::Ack {
            ids: b
                .args
                .instructions
                .iter()
                .map(|r| n.instruction(r))
                .collect::<Result<_>>()?,
            note: b.args.note.clone(),
        }),
        Operation::WorkflowCreate(b) => Command::Workflow(WorkflowCommand::Create {
            name: b.args.name.clone(),
        }),
        Operation::WorkflowRename(b) => Command::Workflow(WorkflowCommand::Rename {
            workflow: n.workflow(&b.args.workflow)?,
            new_name: b.args.new_name.clone(),
        }),
        Operation::WorkflowDelete(b) => Command::Workflow(WorkflowCommand::Delete {
            workflow: n.workflow(&b.args.workflow)?,
            move_to: b
                .args
                .move_to
                .as_ref()
                .map(|r| n.status_ref(r))
                .transpose()?,
            change: change(&b.args.human_notes, &b.args.reason, &mut notes)?,
        }),
        Operation::MoveEntries(b) => Command::Workflow(WorkflowCommand::MoveEntries {
            from: n.status_ref(&b.args.from)?,
            to: n.status_ref(&b.args.to)?,
            change: change(&b.args.human_notes, &b.args.reason, &mut notes)?,
        }),
        Operation::StatusAdd(b) => status(StatusCommand::Add {
            workflow: n.workflow(&b.args.workflow)?,
            status: b.args.name.clone(),
            group: parse(&b.args.group)?,
            needs_human: b.args.needs_human,
            requires_reason: b.args.requires_reason,
            check_within: b.args.check_within.clone(),
            after: b
                .args
                .after
                .as_ref()
                .map(|r| n.status_in(&b.args.workflow, r))
                .transpose()?,
        }),
        Operation::StatusRename(b) => status(StatusCommand::Rename {
            workflow: n.workflow(&b.args.workflow)?,
            status: n.status_in(&b.args.workflow, &b.args.status)?,
            new_name: b.args.new_name.clone(),
        }),
        Operation::StatusSet(b) => {
            let a = &b.args;
            notes = n.human_notes(&a.human_notes)?;
            status(StatusCommand::Set {
                workflow: n.workflow(&a.workflow)?,
                status: n.status_in(&a.workflow, &a.status)?,
                group: a.group.as_deref().map(parse).transpose()?,
                needs_human: a.needs_human,
                not_needs_human: a.not_needs_human,
                requires_reason: a.requires_reason,
                not_requires_reason: a.not_requires_reason,
                check_within: a.check_within.clone(),
                clear_check_within: a.clear_check_within,
                position: a.position,
                change: HumanNotesArgs {
                    human_notes: notes.as_ref().map(|_| REPLAYED_NOTES.to_owned()),
                },
            })
        }
        Operation::StatusMerge(b) => status(StatusCommand::Merge {
            workflow: n.workflow(&b.args.workflow)?,
            status: n.status_in(&b.args.workflow, &b.args.status)?,
            into: n.status_in(&b.args.workflow, &b.args.into)?,
            change: change(&b.args.human_notes, &b.args.reason, &mut notes)?,
        }),
        Operation::StatusRemove(b) => status(StatusCommand::Remove {
            workflow: n.workflow(&b.args.workflow)?,
            status: n.status_in(&b.args.workflow, &b.args.status)?,
            move_to: b
                .args
                .move_to
                .as_ref()
                .map(|r| n.status_in(&b.args.workflow, r))
                .transpose()?,
            change: change(&b.args.human_notes, &b.args.reason, &mut notes)?,
        }),
        Operation::TransitionAdd(b) => transition(TransitionCommand::Add {
            workflow: n.workflow(&b.args.workflow)?,
            from: n.transition_from(&b.args.workflow, &b.args.from)?,
            to: n.status_in(&b.args.workflow, &b.args.to)?,
            requires_reason: b.args.requires_reason,
        }),
        Operation::TransitionSet(b) => transition(TransitionCommand::Set {
            workflow: n.workflow(&b.args.workflow)?,
            from: n.transition_from(&b.args.workflow, &b.args.from)?,
            to: n.status_in(&b.args.workflow, &b.args.to)?,
            requires_reason: b.args.requires_reason,
            not_requires_reason: b.args.not_requires_reason,
        }),
        Operation::TransitionRemove(b) => transition(TransitionCommand::Remove {
            workflow: n.workflow(&b.args.workflow)?,
            from: n.transition_from(&b.args.workflow, &b.args.from)?,
            to: n.status_in(&b.args.workflow, &b.args.to)?,
        }),
        Operation::EntryAdd(b) => {
            let a = &b.args;
            let workflow = n.workflow(&a.workflow)?;
            entry(EntryCommand::Add {
                title: a.title.clone(),
                workflow,
                status: n.status_in(&a.workflow, &a.status)?,
                body: body_args(&a.body),
                human_note: note_flags(&a.human_note),
                next_step: n.required(&a.next_step)?,
                part_of: a.part_of.as_ref().map(|r| n.entry(r)).transpose()?,
                blocked_by: n.entries(&a.blocked_by)?,
                related_to: n.entries(&a.related_to)?,
                deadline: a.deadline.clone(),
            })
        }
        Operation::EntryAdopt(b) => {
            let adopting = |one: &op::AdoptedEntry| -> Result<Adopting> {
                Ok(Adopting {
                    original: one.original.clone(),
                    title: one.title.clone(),
                    body: one.body.clone(),
                    workflow: n.workflow(&one.workflow)?,
                    status: n.status_in(&one.workflow, &one.status)?,
                    human_note: one.human_note.clone(),
                    next_step: match &one.next_step {
                        Some(next) => {
                            let runs_on =
                                next.runs_on.as_ref().map(|r| n.machine(r)).transpose()?;
                            Some(NextStep::new(&next.text, &next.by)?.runs_on(runs_on.as_deref()))
                        }
                        None => None,
                    },
                    deadline_at: one.deadline_at.clone(),
                    checklist: one.checklist.clone(),
                    part_of: one.part_of,
                    blocked_by: one.blocked_by.clone(),
                    related_to: one.related_to.clone(),
                })
            };
            entry(EntryCommand::Adopt {
                entries: Vec::new(),
                reason: b.args.reason.clone(),
                workflow: None,
                status: None,
                adopting: b
                    .args
                    .entries
                    .iter()
                    .map(adopting)
                    .collect::<Result<_>>()?,
            })
        }
        Operation::EntryDeadline(b) => {
            let a = &b.args;
            let entry_id = n.entry(&a.entry)?;
            entry(EntryCommand::Deadline(match &a.deadline {
                Some(when) => DeadlineCommand::Set {
                    entry: entry_id,
                    when: when.clone(),
                    reason: a.reason.clone(),
                },
                None => DeadlineCommand::Clear {
                    entry: entry_id,
                    reason: a.reason.clone().unwrap_or_default(),
                },
            }))
        }
        Operation::EntryEdit(b) => {
            let a = &b.args;
            entry(EntryCommand::Edit {
                entry: n.entry(&a.entry)?,
                title: a.title.clone(),
                body: body_args(&a.body),
                append: a.append.clone(),
                clear_body: a.clear_body,
                human_note: note_flags(&a.human_note),
                next_step: n.optional(&a.next_step)?,
                human_note_unchanged: a.human_note_unchanged,
            })
        }
        Operation::EntryStatus(b) => {
            let a = &b.args;
            entry(EntryCommand::Status {
                entry: n.entry(&a.entry)?,
                status: n.status_of_entry(&a.entry, &a.status)?,
                reason: a.reason.clone(),
                human_note: note_flags(&a.human_note),
                next_step: n.optional(&a.next_step)?,
                revisit: a.revisit.clone(),
                wake_on: a.wake_on.as_ref().map(|id| n.entry(id)).transpose()?,
            })
        }
        Operation::EntryWorkflow(b) => {
            let a = &b.args;
            entry(EntryCommand::Workflow {
                entry: n.entry(&a.entry)?,
                workflow: n.workflow(&a.workflow)?,
                status: n.status_in(&a.workflow, &a.status)?,
                reason: a.reason.clone(),
                human_note: note_flags(&a.human_note),
                next_step: n.optional(&a.next_step)?,
            })
        }
        Operation::EntryMove(b) => entry(EntryCommand::Move {
            entry: n.entry(&b.args.entry)?,
            to_session: n.session(&b.args.to_session)?,
            reason: b.args.reason.clone(),
        }),
        Operation::EntryNext(b) => {
            let next = b.args.next_step.as_ref().map(|next| n.required(next)).transpose()?;
            entry(EntryCommand::Next {
                entry: n.entry(&b.args.entry)?,
                next_step: next.as_ref().map(|next| next.next_step.clone()),
                next_by: next.as_ref().map(|next| next.next_by.clone()),
                runs_on: next.and_then(|next| next.runs_on),
                revisit: b.args.revisit.clone(),
                still_current: b.args.still_current.is_some(),
                note: b.args.still_current.as_ref().map(|still| still.note.clone()),
                wake_on: b.args.wake_on.as_ref().map(|id| n.entry(id)).transpose()?,
                reason: b.args.reason.clone(),
            })
        }
        Operation::EntryTouch(b) => entry(EntryCommand::Touch {
            entry: n.entry(&b.args.entry)?,
            note: b.args.note.clone(),
            revisit: b.args.revisit.clone(),
            wake_on: b.args.wake_on.as_ref().map(|id| n.entry(id)).transpose()?,
        }),
        Operation::EntryDelete(b) => entry(EntryCommand::Delete {
            entries: vec![n.entry(&b.args.entry)?],
            reason: b.args.reason.clone(),
        }),
        Operation::EntryRestore(b) => {
            let a = &b.args;
            entry(EntryCommand::Restore {
                entry: n.entry(&a.entry)?,
                reason: a.reason.clone(),
                human_note: note_flags(&a.human_note),
                next_step: n.optional(&a.next_step)?,
            })
        }
        Operation::HumanNoteSet(b) => entry(EntryCommand::HumanNote(HumanNoteArgs {
            entry: None,
            version: None,
            command: Some(HumanNoteCommand::Set {
                entry: n.entry(&b.args.entry)?,
                text: Some(b.args.text.clone()),
                file: None,
            }),
        })),
        Operation::EntryReopen(b) => {
            let a = &b.args;
            entry(EntryCommand::Reopen {
                entry: n.entry(&a.entry)?,
                reason: a.reason.clone(),
                human_note: note_flags(&a.human_note),
                next_step: n.required(&a.next_step)?,
            })
        }
        Operation::EntryChecklistAdd(b) => entry(EntryCommand::Checklist(ChecklistCommand::Add {
            entry: n.entry(&b.args.entry)?,
            texts: b.args.items.clone(),
            from_file: None,
        })),
        Operation::EntryChecklistTick(b) => {
            entry(EntryCommand::Checklist(ChecklistCommand::Tick {
                entry: n.entry(&b.args.entry)?,
                item: b.args.item,
                evidence: b.args.evidence.clone(),
            }))
        }
        Operation::EntryChecklistWaive(b) => {
            entry(EntryCommand::Checklist(ChecklistCommand::Waive {
                entry: n.entry(&b.args.entry)?,
                items: b.args.items.clone(),
                reason: b.args.reason.clone(),
            }))
        }
        Operation::EntryLink(b) => entry(EntryCommand::Link(LinkArgs {
            entry: n.entry(&b.args.entry)?,
            target: n.link_target(&b.args.target)?,
            replace: b.args.replace,
            reason: b.args.reason.clone(),
        })),
        Operation::EntryUnlink(b) => entry(EntryCommand::Unlink(UnlinkArgs {
            entry: n.entry(&b.args.entry)?,
            target: n.link_target(&b.args.target)?,
            reason: b.args.reason.clone(),
        })),
        Operation::FogAdd(b) => Command::Fog(FogCommand::Add {
            title: b.args.title.clone(),
            entry: b.args.entry.as_ref().map(|r| n.entry(r)).transpose()?,
        }),
        Operation::FogEdit(b) => Command::Fog(FogCommand::Edit {
            fog: n.fog(&b.args.fog)?,
            title: b.args.title.clone(),
        }),
        Operation::FogPromote(b) => Command::Fog(FogCommand::Promote {
            fog: n.fog(&b.args.fog)?,
            workflow: n.workflow(&b.args.workflow)?,
            status: n.status_in(&b.args.workflow, &b.args.status)?,
            human_note: note_flags(&b.args.human_note),
            next_step: n.required(&b.args.next_step)?,
        }),
        Operation::FogMove(b) => Command::Fog(FogCommand::Move {
            fog: n.fog(&b.args.fog)?,
            to_session: n.session(&b.args.to_session)?,
            entry: b.args.entry.as_ref().map(|r| n.entry(r)).transpose()?,
            reason: b.args.reason.clone(),
        }),
        Operation::FogDismiss(b) => Command::Fog(FogCommand::Dismiss {
            fog: n.fog(&b.args.fog)?,
            reason: b.args.reason.clone(),
        }),
        Operation::LogAdd(b) => Command::Log(LogArgs {
            since: None,
            limit: None,
            command: Some(LogCommand::Add {
                text: b.args.text.clone(),
                entry: n.entries(&b.args.entries)?,
                follow_ups: n.follow_ups(&b.args.follow_ups)?,
                next_step: b.args.next.as_ref().map(|next| next.next_step.text.clone()),
                next_by: b.args.next.as_ref().map(|next| next.next_step.by.clone()),
                runs_on: b
                    .args
                    .next
                    .as_ref()
                    .and_then(|next| next.next_step.runs_on.as_ref())
                    .map(|machine| n.machine(machine))
                    .transpose()?,
                no_promise: b.args.no_promise,
            }),
        }),
        Operation::FrictionAdd(b) => Command::Friction(FrictionCommand::Add {
            kind: b.args.friction_kind.clone(),
            key: b.args.key.clone(),
            note: b.args.note.clone(),
        }),
        Operation::FrictionSettle(b) => {
            let a = &b.args;
            Command::Friction(FrictionCommand::Settle {
                key: a.key.clone(),
                outcome: parse(&a.outcome)?,
                note: a.note.clone(),
                link: a.link.clone(),
                add_instruction: a.add_instruction.clone(),
                layer: a.layer.as_deref().map(parse).transpose()?,
                harness: a.harness.clone(),
                cadence: a.cadence.as_deref().map(parse).transpose()?,
                reason: a.reason.clone(),
            })
        }
        Operation::PolicySet(b) => Command::Friction(FrictionCommand::Policy(PolicyArgs {
            command: Some(PolicyCommand::Set {
                kind: b.args.friction_kind.clone(),
                mode: parse(&b.args.mode)?,
                scope: parse(&b.args.scope)?,
                user_said: b.args.user_said.clone(),
            }),
        })),
        Operation::PolicyClear(b) => Command::Friction(FrictionCommand::Policy(PolicyArgs {
            command: Some(PolicyCommand::Clear {
                kind: b.args.friction_kind.clone(),
                scope: parse(&b.args.scope)?,
                user_said: b.args.user_said.clone(),
            }),
        })),
        Operation::RetroRecord(b) => Command::Retro(RetroArgs {
            since: None,
            command: Some(RetroCommand::Record {
                summary: b.args.summary.clone(),
                instructions: b
                    .args
                    .instructions
                    .iter()
                    .map(|r| n.instruction(r))
                    .collect::<Result<_>>()?,
                issues: b.args.issues.clone(),
                entries: n.entries(&b.args.entries)?,
            }),
        }),
        Operation::CheckpointRun(_) => Command::Checkpoint(CheckpointCommand::Run),
        Operation::CheckpointSettle(b) => Command::Checkpoint(CheckpointCommand::Settle {
            items: b.args.items.clone(),
            outcome: parse(&b.args.outcome)?,
            note: b.args.note.clone(),
            follow_ups: n.follow_ups(&b.args.follow_ups)?,
            friction: Box::new(FrictionFlags {
                friction_kind: b
                    .args
                    .friction
                    .iter()
                    .map(|given| given.friction_kind.clone())
                    .collect(),
                friction_key: b.args.friction.iter().map(|given| given.key.clone()).collect(),
                // A note for each or none, as the flags pair them.
                friction_note: if b.args.friction.iter().all(|given| given.note.is_some()) {
                    b.args
                        .friction
                        .iter()
                        .filter_map(|given| given.note.clone())
                        .collect()
                } else {
                    Vec::new()
                },
            }),
        }),
        Operation::SyncSettle(b) => Command::Sync(SyncCommand::Settle {
            id: format!("sc{}", b.args.number),
            redo: b.args.settlement == "redo",
            drop: b.args.settlement == "drop",
            reason: b.args.reason.clone(),
        }),
    };
    // A scrubbed operation's session no longer exists anywhere, so it
    // replays with none and carries nothing out (workspace-delete FR-010).
    let (session, carry_out) = if operation.is_scrubbed() {
        (None, Vec::new())
    } else {
        operation.common(|common| (common.session.clone(), common.carry_out.clone()))
    };
    let kind = operation.kind();
    Ok(Some(Replayed {
        command,
        session: session.as_ref().map(|r| n.session(r)).transpose()?,
        carry_out: carry_out
            .iter()
            .map(|r| n.instruction(r))
            .collect::<Result<_>>()?,
        name: if kind == "workspace.create" {
            "init".to_owned()
        } else {
            kind.replace('.', " ")
        },
        human_notes: notes,
    }))
}

fn instructions(command: InstructionsCommand) -> Command {
    Command::Instructions(InstructionsArgs {
        harness: None,
        command: Some(command),
    })
}

fn status(command: StatusCommand) -> Command {
    Command::Workflow(WorkflowCommand::Status(command))
}

fn transition(command: TransitionCommand) -> Command {
    Command::Workflow(WorkflowCommand::Transition(command))
}

fn entry(command: EntryCommand) -> Command {
    Command::Entry(command)
}
