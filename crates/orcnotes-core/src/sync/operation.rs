//! The operation format every machine and the sync service share
//! ([ADR 0015](../../../../docs/adr/0015-sync-operations-and-ids.md),
//! [ADR 0019](../../../../docs/adr/0019-typed-sync-operations.md)): an
//! [`Envelope`] around one [`Operation`], typed per kind.
//!
//! An operation says what a write meant, with every row it names given by
//! its global ID ([`Ref`]), and the values it set. Its kind is one of the
//! writes below and nothing else, so an operation can never ask a machine to
//! disconnect, update, or change its skill. Each kind's body has its own
//! version (`v`); a reader refuses one it doesn't know.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The envelope's version.
pub const ENVELOPE_VERSION: u32 = 1;

/// The version of every kind's body so far.
pub const BODY_VERSION: u32 = 1;

/// The body version `instructions.add` and `instructions.edit` are at
/// (ADR 0019's note of 2026-12-04).
const INSTRUCTIONS_BODY_VERSION: u32 = 2;

/// A row an operation names: its global ID, and how the writer named it
/// when it wrote, for people reading the operation. A replay finds the row
/// by its global ID and uses its name or short ID there, so a rename on
/// another machine doesn't change what the operation means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ref {
    pub gid: String,
    pub was: String,
}

/// A status, named with its workflow, as `--move-to <workflow>:<status>`
/// names one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusRef {
    pub workflow: Ref,
    pub status: Ref,
}

/// A next step and who takes it, and the machine it runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextStep {
    pub text: String,
    pub by: String,
    pub runs_on: Option<Ref>,
}

/// Human notes for the entries a workflow-level change puts in a status
/// that needs the human, by entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HumanNotes {
    pub notes: Vec<(Ref, String)>,
}

/// The entry a link names, and how.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkTarget {
    PartOf(Ref),
    BlockedBy(Ref),
    RelatedTo(Ref),
}

/// The follow-ups a log line or a checkpoint settle creates.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUps {
    pub titles: Vec<String>,
    pub next_steps: Vec<String>,
    pub next_bys: Vec<String>,
    pub runs_on: Vec<Option<Ref>>,
    pub workflow: Option<Ref>,
    pub status: Option<Ref>,
}

/// Where a new workspace's workflows and instructions come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InitSource {
    Baseline,
    Empty,
    CopyFrom(Ref),
}

/// One kind of write, with what it set. The serde tag is the envelope's
/// `kind` and the content its `body`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "body")]
pub enum Operation {
    #[serde(rename = "workspace.create")]
    WorkspaceCreate(Body<WorkspaceCreate>),
    /// Every row of a workspace that existed before its machine connected,
    /// sent once when it connects (decision of 2026-12-01).
    #[serde(rename = "workspace.snapshot")]
    WorkspaceSnapshot(Body<WorkspaceSnapshot>),
    /// A machine's own global and harness instructions and global friction
    /// policies, with their history, sent once when it connects, for other
    /// machines to show read-only, labelled; they apply only on it.
    #[serde(rename = "machine.snapshot")]
    MachineSnapshot(Body<MachineSnapshot>),
    /// Where one of the sending machine's workspaces lives on it: its
    /// repository's root or its folder (workspace-locations FR-003).
    #[serde(rename = "workspace.locate")]
    WorkspaceLocate(Body<WorkspaceLocate>),
    /// The sending machine linked a checkout to another machine's workspace
    /// (sync-service FR-039): from then on it writes the workspace too, and
    /// every machine counts it among the workspace's linked machines
    /// (FR-040). Its envelope's `workspace` names the workspace.
    #[serde(rename = "workspace.link")]
    WorkspaceLink(Body<WorkspaceLink>),
    /// Which other workspaces the sending machine's part is linked to now
    /// (sync-service FR-054, ADR 0031): the whole of it, which replaces
    /// what it said before.
    #[serde(rename = "workspace.group")]
    WorkspaceGroup(Body<WorkspaceGroup>),
    /// One part of an operation too large to send whole, such as a big
    /// workspace's snapshot: the sending machine splits it at send time
    /// ([`crate::sync::outbox::split_oversized`]), and a receiver applies
    /// the operation once it holds every part.
    #[serde(rename = "operation.part")]
    OperationPart(Body<OperationPart>),
    /// A person deleted a workspace on the machine it belongs to
    /// (workspace-delete FR-009): every machine removes its copy, and the
    /// service erases what it stores of it. Its envelope's `workspace` names
    /// the workspace.
    #[serde(rename = "workspace.delete")]
    WorkspaceDelete(Body<WorkspaceDelete>),
    /// An operation of a deleted workspace, kept as its IDs and sequence
    /// numbers with its content erased (workspace-delete FR-009); every
    /// machine applies it as nothing.
    #[serde(rename = "operation.erased")]
    OperationErased(Body<Nothing>),
    #[serde(rename = "workspace.set")]
    WorkspaceSet(Body<WorkspaceSet>),
    /// A workspace's rename (workspace-rename FR-011), at body version 1.
    #[serde(rename = "workspace.rename")]
    WorkspaceRename(Body<WorkspaceRename>),
    #[serde(rename = "machine.add")]
    MachineAdd(Body<MachineAdd>),
    /// A harness's registration (ADR 0026), at body version 1: a
    /// machine-level write that takes no session, so it is never scrubbed.
    #[serde(rename = "harness.add")]
    HarnessAdd(Body<HarnessAdd>),
    #[serde(rename = "session.start")]
    SessionStart(Body<SessionStart>),
    #[serde(rename = "session.resume")]
    SessionResume(Body<SessionResume>),
    #[serde(rename = "session.close")]
    SessionClose(Body<SessionOnly>),
    #[serde(rename = "session.reopen")]
    SessionReopen(Body<SessionReason>),
    #[serde(rename = "session.delete")]
    SessionDelete(Body<SessionReason>),
    #[serde(rename = "session.restore")]
    SessionRestore(Body<SessionReason>),
    #[serde(rename = "session.keep")]
    SessionKeep(Body<SessionReason>),
    /// A context check answered in the acting session (retro-findings
    /// FR-123).
    #[serde(rename = "session.check")]
    SessionCheck(Body<SessionCheck>),
    #[serde(rename = "instructions.add")]
    InstructionAdd(Body<InstructionAdd>),
    #[serde(rename = "instructions.edit")]
    InstructionEdit(Body<InstructionEdit>),
    #[serde(rename = "instructions.remove")]
    InstructionRemove(Body<InstructionRemove>),
    #[serde(rename = "instructions.ack")]
    InstructionAck(Body<InstructionAck>),
    #[serde(rename = "workflow.create")]
    WorkflowCreate(Body<WorkflowCreate>),
    #[serde(rename = "workflow.rename")]
    WorkflowRename(Body<WorkflowRename>),
    #[serde(rename = "workflow.delete")]
    WorkflowDelete(Body<WorkflowDelete>),
    #[serde(rename = "workflow.status.add")]
    StatusAdd(Body<StatusAdd>),
    #[serde(rename = "workflow.status.rename")]
    StatusRename(Body<StatusRename>),
    #[serde(rename = "workflow.status.set")]
    StatusSet(Body<StatusSet>),
    #[serde(rename = "workflow.status.merge")]
    StatusMerge(Body<StatusMerge>),
    #[serde(rename = "workflow.status.remove")]
    StatusRemove(Body<StatusRemove>),
    #[serde(rename = "workflow.transition.add")]
    TransitionAdd(Body<Transition>),
    #[serde(rename = "workflow.transition.set")]
    TransitionSet(Body<Transition>),
    #[serde(rename = "workflow.transition.remove")]
    TransitionRemove(Body<Transition>),
    #[serde(rename = "workflow.move-entries")]
    MoveEntries(Body<MoveEntries>),
    #[serde(rename = "entry.add")]
    EntryAdd(Body<EntryAdd>),
    /// Other machines' entries carried on in a session here, all in one
    /// (sync-service FR-065).
    #[serde(rename = "entry.adopt")]
    EntryAdopt(Body<EntryAdopt>),
    #[serde(rename = "entry.edit")]
    EntryEdit(Body<EntryEdit>),
    #[serde(rename = "entry.status")]
    EntryStatus(Body<EntryStatus>),
    #[serde(rename = "entry.workflow")]
    EntryWorkflow(Body<EntryWorkflow>),
    #[serde(rename = "entry.move")]
    EntryMove(Body<EntryMove>),
    #[serde(rename = "entry.next")]
    EntryNext(Body<EntryNext>),
    #[serde(rename = "entry.touch")]
    EntryTouch(Body<EntryTouch>),
    /// An entry's deadline set, moved, or cleared, with its reason
    /// (wake-triggers-deadlines FR-032).
    #[serde(rename = "entry.deadline")]
    EntryDeadline(Body<EntryDeadline>),
    #[serde(rename = "entry.delete")]
    EntryDelete(Body<EntryReason>),
    #[serde(rename = "entry.restore")]
    EntryRestore(Body<EntryRestore>),
    #[serde(rename = "entry.human-note.set")]
    HumanNoteSet(Body<HumanNoteSet>),
    #[serde(rename = "entry.reopen")]
    EntryReopen(Body<EntryReopen>),
    #[serde(rename = "entry.checklist.add")]
    EntryChecklistAdd(Body<EntryChecklistAdd>),
    #[serde(rename = "entry.checklist.tick")]
    EntryChecklistTick(Body<EntryChecklistTick>),
    #[serde(rename = "entry.checklist.waive")]
    EntryChecklistWaive(Body<EntryChecklistWaive>),
    #[serde(rename = "entry.link")]
    EntryLink(Body<EntryLink>),
    #[serde(rename = "entry.unlink")]
    EntryUnlink(Body<EntryUnlink>),
    #[serde(rename = "fog.add")]
    FogAdd(Body<FogAdd>),
    #[serde(rename = "fog.edit")]
    FogEdit(Body<FogEdit>),
    #[serde(rename = "fog.promote")]
    FogPromote(Body<FogPromote>),
    #[serde(rename = "fog.move")]
    FogMove(Body<FogMove>),
    #[serde(rename = "fog.dismiss")]
    FogDismiss(Body<FogReason>),
    #[serde(rename = "log.add")]
    LogAdd(Body<LogAdd>),
    #[serde(rename = "friction.add")]
    FrictionAdd(Body<FrictionAdd>),
    #[serde(rename = "friction.settle")]
    FrictionSettle(Body<FrictionSettle>),
    #[serde(rename = "friction.policy.set")]
    PolicySet(Body<PolicySet>),
    #[serde(rename = "friction.policy.clear")]
    PolicyClear(Body<PolicyClear>),
    #[serde(rename = "retro.record")]
    RetroRecord(Body<RetroRecord>),
    #[serde(rename = "checkpoint.run")]
    CheckpointRun(Body<Nothing>),
    #[serde(rename = "checkpoint.settle")]
    CheckpointSettle(Body<CheckpointSettle>),
    /// A session's agent settled a sync conflict holding it (sync-service
    /// FR-020): with `redo`, the operations it held apply again in order;
    /// with `drop`, they never apply. Its envelope's `workspace` names the
    /// workspace, and its `session` the session the conflict held.
    #[serde(rename = "sync.settle")]
    SyncSettle(Body<SyncSettle>),
}

/// What every kind's body carries beside its own fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Body<T> {
    /// The body's version.
    pub v: u32,
    /// The acting session, for a session write.
    pub session: Option<Ref>,
    /// The pending instructions the write carried out with `--for`.
    #[serde(default)]
    pub carry_out: Vec<Ref>,
    #[serde(flatten)]
    pub args: T,
    /// The global IDs and short-ID numbers the write's new rows took, in
    /// the order it made them.
    pub new: New,
    /// The machine that wrote, by name and slot, and the machines it knew.
    pub writer: Writer,
    /// What must still be true to apply it as written.
    #[serde(default)]
    pub expect: Expect,
    /// The holds the writing machine raised: instructions it made pending,
    /// checkpoints it opened, friction it made pending.
    #[serde(default)]
    pub effects: Effects,
    /// Set on an operation kept in scrubbed form after its acting session's
    /// workspace was deleted (workspace-delete FR-010), at its kind's
    /// [`Operation::scrubbed_body_version`]; absent, and left out of the
    /// JSON, on every other operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrubbed: Option<Scrubbed>,
}

/// What a scrubbed operation says of the workspace it was scrubbed for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scrubbed {
    /// The deleted workspace's global ID.
    pub workspace: String,
}

/// What a write expects still to be true where it's applied (ADR 0015), read
/// on the writing machine just before it ran, naming rows by global ID.
/// Phases 4 and 5 of the `sync-service` track check it on replay.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "check", rename_all = "snake_case")]
pub enum Expect {
    /// Nothing beyond the rows the body names.
    #[default]
    Nothing,
    /// An entry's move (`entry status`, `entry workflow`): the status it
    /// moved from, and whether the move finishes it.
    EntryMove {
        entry: Ref,
        from: StatusRef,
        finishes: bool,
    },
    /// A workflow's rename: the workflow, by its name before.
    WorkflowRename { workflow: Ref },
    /// A workspace's rename: the workspace, by its name before
    /// (workspace-rename FR-011). Replay doesn't check it yet; that is the
    /// `sync-service` track's T5.1 and T5.2.
    WorkspaceRename { workspace: Ref },
    /// A status's rename: the status, by its name before.
    StatusRename { status: StatusRef },
    /// A workspace's settings before `workspace set`.
    WorkspaceSettings {
        idle_after_secs: Option<i64>,
        drift_after: Option<i64>,
        friction_after: Option<i64>,
        checkpoint_every: Option<i64>,
        checkpoint_min_interval_secs: Option<i64>,
        /// The context-check thresholds, which an expectation recorded
        /// before schema 7 lacks.
        #[serde(default)]
        context_check_every: Option<i64>,
        #[serde(default)]
        context_check_after_secs: Option<i64>,
    },
    /// An instruction's text and cadence before an edit or a removal.
    Instruction {
        instruction: Ref,
        text: String,
        cadence: String,
    },
    /// A friction policy's mode before it's set or cleared; none when there
    /// was no policy.
    FrictionPolicy {
        kind: String,
        scope: String,
        mode: Option<String>,
    },
}

/// The holds a write raised on the machine that wrote it, which replay must
/// raise too, naming rows by global ID.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effects {
    /// Instructions it made pending.
    pub pending: Vec<PendingEffect>,
    /// Checkpoints it opened, with the global IDs the writer gave them.
    pub checkpoints: Vec<CheckpointEffect>,
    /// Friction it made pending.
    pub friction_pending: Vec<FrictionEffect>,
}

impl Effects {
    /// The holds as two machines compare them: by global ID alone, without
    /// the names their rows had where each judged them, without the
    /// checkpoints' own global IDs, which replay gives after, and without
    /// the friction items' occurrence marks, row IDs each machine numbers
    /// itself.
    pub fn judged(&self) -> Effects {
        let bare = |r: &Ref| Ref {
            gid: r.gid.clone(),
            was: String::new(),
        };
        Effects {
            pending: self
                .pending
                .iter()
                .map(|pending| PendingEffect {
                    session: bare(&pending.session),
                    instruction: bare(&pending.instruction),
                    ..pending.clone()
                })
                .collect(),
            checkpoints: self
                .checkpoints
                .iter()
                .map(|checkpoint| CheckpointEffect {
                    gid: String::new(),
                    session: bare(&checkpoint.session),
                    items: checkpoint
                        .items
                        .iter()
                        .map(|item| CheckpointItemEffect {
                            gid: String::new(),
                            details: crate::checkpoint::with_occurrence_mark(
                                item.details.as_deref(),
                                None,
                            ),
                            ..item.clone()
                        })
                        .collect(),
                    ..checkpoint.clone()
                })
                .collect(),
            friction_pending: self
                .friction_pending
                .iter()
                .map(|friction| FrictionEffect {
                    key: friction.key.clone(),
                    session: friction.session.as_ref().map(bare),
                })
                .collect(),
        }
    }
}

/// An instruction a write made pending in a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingEffect {
    pub session: Ref,
    pub instruction: Ref,
    pub moment: String,
    pub write_count: i64,
    pub due_at: String,
}

/// A checkpoint a write opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointEffect {
    pub gid: String,
    pub session: Ref,
    pub number: i64,
    pub opened_by: String,
    pub opened_write_count: i64,
    pub opened_at: String,
    pub items: Vec<CheckpointItemEffect>,
}

/// One item of a checkpoint a write opened; its subject by global ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointItemEffect {
    pub gid: String,
    pub number: i64,
    pub kind: String,
    pub entry: Option<String>,
    pub fog: Option<String>,
    pub log_line: Option<String>,
    pub details: Option<String>,
}

/// Friction a write made pending in a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrictionEffect {
    pub key: String,
    pub session: Option<Ref>,
}

/// New rows' global IDs and numbers, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct New {
    pub gids: Vec<String>,
    pub numbers: Vec<i64>,
}

/// A machine as an operation names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineInfo {
    pub id: String,
    pub name: String,
    pub slot: u8,
}

/// The machine that wrote and the machines it knew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Writer {
    pub name: String,
    pub slot: u8,
    #[serde(default)]
    pub known: Vec<MachineInfo>,
}

/// One operation and where it came from: what the service stores unchanged,
/// adding its own `seq` and `received_at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub v: u32,
    /// The operation's global ID.
    pub op: String,
    /// The writing machine's global ID.
    pub machine: String,
    /// The writing machine's own count, 1, 2, 3, with no gaps.
    pub machine_seq: i64,
    /// The workspace's global ID, for a write in a workspace.
    pub workspace: Option<String>,
    pub schema: i64,
    pub written_by: String,
    pub written_at: String,
    pub base_seq: i64,
    #[serde(flatten)]
    pub operation: Operation,
}

impl Envelope {
    /// Reads an envelope from its JSON, refusing one that carries a field
    /// this build doesn't know, anywhere in it: a writer that adds a field to
    /// a kind bumps that kind's body `v` (ADR 0019), so a field this build
    /// would drop means the operation isn't the one it would apply. It reads
    /// the envelope, writes it again, and refuses any difference.
    pub fn from_json(text: &str) -> crate::error::Result<Envelope> {
        let received: Value = serde_json::from_str(text)?;
        let envelope: Envelope = serde_json::from_value(received.clone())?;
        if serde_json::to_value(&envelope)? != received {
            return Err(crate::error::Error::new(
                crate::error::ErrorCode::Storage,
                format!(
                    "the operation {} carries fields this build doesn't know, so it can't be applied as written",
                    envelope.op
                ),
            ));
        }
        Ok(envelope)
    }
}

impl Operation {
    /// The newest body version of this kind that this build writes and
    /// reads; it reads every earlier one too. `entry.touch` and
    /// `entry.status` are at 3: 2 added `revisit` (ADR 0019, ADR 0021), and 3
    /// the wake trigger (wake-triggers-deadlines FR-032). `entry.next` is at
    /// 4: 2 added `revisit`, 3 the wake trigger and the park reason, and 4
    /// `still_current` (agent-friction FR-020). `entry.edit` is at 2, which
    /// added `human_note_unchanged` (FR-022), `checkpoint.settle` is at 2,
    /// which added `friction` (agent-friction NFR-003), `session.resume` is at
    /// 2, which added `reason` and `moves` (sync-service FR-021), and
    /// `log.add` is at 3: 2 added `next`, and 3 `no_promise` (agent-friction
    /// FR-025). `entry.add` is at 2, which added `deadline`,
    /// `workspace.set` at 3, which added the deadline warning
    /// (wake-triggers-deadlines FR-032), and `workspace.link` at 2, which
    /// added `former` (sync-service FR-041).
    pub fn body_version(&self) -> u32 {
        match self {
            Operation::EntryNext(_) => 4,
            Operation::LogAdd(_)
            | Operation::EntryTouch(_)
            | Operation::EntryStatus(_)
            | Operation::WorkspaceSet(_) => 3,
            Operation::EntryEdit(_)
            | Operation::EntryAdd(_)
            | Operation::CheckpointSettle(_)
            | Operation::SessionResume(_)
            | Operation::WorkspaceLink(_)
            | Operation::WorkspaceSnapshot(_) => 2,
            Operation::InstructionAdd(_) | Operation::InstructionEdit(_) => {
                INSTRUCTIONS_BODY_VERSION
            }
            _ => BODY_VERSION,
        }
    }

    /// The body version of the scrubbed form of the kind `kind` names, as
    /// the envelope's `kind` field does, from the name alone, so a body this
    /// build couldn't parse yet still gets its kind's (review of #184); none
    /// for a kind a delete never keeps scrubbed. See
    /// [`Operation::scrubbed_body_version`].
    pub fn scrubbed_body_version_of(kind: &str) -> Option<u32> {
        match kind {
            "instructions.add" | "instructions.edit" => Some(INSTRUCTIONS_BODY_VERSION + 1),
            "instructions.remove"
            | "friction.policy.set"
            | "friction.policy.clear"
            | "machine.add"
            | "machine.snapshot"
            | "operation.part" => Some(BODY_VERSION + 1),
            _ => None,
        }
    }

    /// The body version of this kind's scrubbed form (workspace-delete
    /// FR-010), for the kinds a delete keeps scrubbed: machine-level writes,
    /// a `machine.snapshot` whose instruction events named its sessions, and
    /// `operation.part` for an operation sent in parts. It is one past the
    /// kind's own newest version, since the scrubbed form adds a field
    /// (ADR 0019): `instructions.add` and `instructions.edit`, at 2, are
    /// scrubbed at 3.
    pub fn scrubbed_body_version(&self) -> Option<u32> {
        let kind = match self {
            Operation::InstructionAdd(_) => "instructions.add",
            Operation::InstructionEdit(_) => "instructions.edit",
            Operation::InstructionRemove(_) => "instructions.remove",
            Operation::PolicySet(_) => "friction.policy.set",
            Operation::PolicyClear(_) => "friction.policy.clear",
            Operation::MachineAdd(_) => "machine.add",
            Operation::HarnessAdd(_) => "harness.add",
            Operation::MachineSnapshot(_) => "machine.snapshot",
            Operation::OperationPart(_) => "operation.part",
            _ => return None,
        };
        Self::scrubbed_body_version_of(kind)
    }

    /// Whether the operation is kept in scrubbed form (workspace-delete
    /// FR-010): its acting session no longer exists anywhere.
    pub fn is_scrubbed(&self) -> bool {
        serde_json::to_value(self).is_ok_and(|value| value["body"]["scrubbed"].is_object())
    }

    /// The newest body version of this kind that this build reads: its
    /// [`Operation::body_version`], or its scrubbed form's.
    pub fn readable_body_version(&self) -> u32 {
        self.scrubbed_body_version()
            .unwrap_or(0)
            .max(self.body_version())
    }

    /// Gives the body the version a write records: the newest of its kind,
    /// except for a kind whose newest version only adds fields a write may
    /// leave out, which records it only when they're given, so machines on an
    /// older release go on replaying every write that doesn't use them
    /// (agent-friction NFR-003): `checkpoint.settle` with friction,
    /// `log.add` at 3 with `no_promise` and at 2 with a next step alone
    /// (FR-025), `entry.next` at 4 with `still_current` (FR-020), at 3 with a
    /// wake trigger or reason, and at 2 otherwise, `entry.touch` and
    /// `entry.status` at 3 with a wake trigger and at 2 otherwise, `entry.add`
    /// at 2 with a deadline, and `workspace.set` at 3 with the deadline
    /// warning and at 2 otherwise (wake-triggers-deadlines FR-032),
    /// `entry.edit` with `human_note_unchanged` (FR-022), and `session.resume`
    /// with a reason or a move (sync-service FR-021), `workspace.link` at
    /// 2 with `former` and at 1 otherwise (FR-041), and `workspace.snapshot`
    /// at 2 for a workspace linked on another service or one naming its
    /// switch of service (`prior`) and at 1 otherwise (FR-041, #266).
    pub fn set_body_version(&mut self) {
        let version = self.body_version();
        match self {
            Operation::CheckpointSettle(body) if !body.args.friction.is_empty() => {
                body.v = version;
            }
            Operation::LogAdd(body) if body.args.no_promise => body.v = version,
            Operation::LogAdd(body) if body.args.next.is_some() => body.v = 2,
            Operation::EntryNext(body) if body.args.still_current.is_some() => body.v = version,
            Operation::EntryEdit(body) if body.args.human_note_unchanged => body.v = version,
            Operation::SessionResume(body) if body.args.reason.is_some() || body.args.moves => {
                body.v = version;
            }
            Operation::WorkspaceLink(body) => {
                body.v = if body.args.former.is_empty() {
                    version - 1
                } else {
                    version
                };
            }
            // Version 3 adds only the wake trigger and `entry.next`'s reason
            // (wake-triggers-deadlines FR-032), and 4 only `still_current`,
            // matched above.
            Operation::EntryNext(body) => {
                let new = body.args.wake_on.is_some() || body.args.reason.is_some();
                body.v = if new { 3 } else { 2 };
            }
            Operation::EntryTouch(body) => {
                body.v = if body.args.wake_on.is_some() {
                    version
                } else {
                    version - 1
                };
            }
            Operation::EntryStatus(body) => {
                body.v = if body.args.wake_on.is_some() {
                    version
                } else {
                    version - 1
                };
            }
            Operation::EntryAdd(body) => {
                body.v = if body.args.deadline.is_some() {
                    version
                } else {
                    version - 1
                };
            }
            // Version 3 adds only the deadline warning; version 2 the
            // context-check thresholds, which every body carries.
            Operation::WorkspaceSet(body) => {
                let a = &body.args;
                let new = a.deadline_warning.is_some() || a.clear_deadline_warning;
                body.v = if new { version } else { version - 1 };
            }
            Operation::WorkspaceSnapshot(body) => {
                let args = &body.args;
                body.v = if args.linked || !args.prior.is_empty() || args.left.is_some() {
                    version
                } else {
                    version - 1
                };
            }
            Operation::InstructionAdd(body) => body.v = version,
            Operation::InstructionEdit(body) => body.v = version,
            _ => {}
        }
    }

    /// The kind, as the envelope's `kind` field names it.
    pub fn kind(&self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|value| value["kind"].as_str().map(str::to_owned))
            .unwrap_or_default()
    }
}

/// The fields every kind's body shares, borrowed.
pub struct Common<'a> {
    pub v: u32,
    pub session: &'a Option<Ref>,
    pub carry_out: &'a Vec<Ref>,
    pub new: &'a New,
    pub writer: &'a Writer,
    pub expect: &'a Expect,
    pub effects: &'a Effects,
}

impl Operation {
    /// Reads the fields every body shares.
    pub fn common<T>(&self, f: impl FnOnce(&Common<'_>) -> T) -> T {
        match self {
            Operation::WorkspaceCreate(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkspaceSnapshot(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::MachineSnapshot(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkspaceDelete(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkspaceLocate(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkspaceLink(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkspaceGroup(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::OperationErased(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::OperationPart(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkspaceSet(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkspaceRename(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::MachineAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::HarnessAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SessionStart(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SessionResume(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SessionClose(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SessionReopen(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SessionDelete(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SessionRestore(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SessionKeep(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SessionCheck(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::InstructionAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::InstructionEdit(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::InstructionRemove(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::InstructionAck(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkflowCreate(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkflowRename(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::WorkflowDelete(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::StatusAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::StatusRename(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::StatusSet(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::StatusMerge(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::StatusRemove(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::TransitionAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::TransitionSet(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::TransitionRemove(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::MoveEntries(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryAdopt(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryEdit(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryStatus(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryWorkflow(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryMove(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryNext(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryTouch(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryDeadline(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryDelete(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryRestore(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::HumanNoteSet(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryReopen(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryChecklistAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryChecklistTick(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryChecklistWaive(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryLink(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::EntryUnlink(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::FogAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::FogEdit(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::FogPromote(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::FogMove(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::FogDismiss(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::LogAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::RetroRecord(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::FrictionAdd(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::FrictionSettle(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::PolicySet(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::PolicyClear(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::CheckpointRun(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::CheckpointSettle(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
            Operation::SyncSettle(body) => f(&Common {
                v: body.v,
                session: &body.session,
                carry_out: &body.carry_out,
                new: &body.new,
                writer: &body.writer,
                expect: &body.expect,
                effects: &body.effects,
            }),
        }
    }

    /// Fills in what a write learns only once it has run: its new rows'
    /// IDs and numbers, the machine that wrote, what it expected, and the
    /// holds it raised.
    pub fn fill(&mut self, new: New, writer: Writer, expect: Expect, effects: Effects) {
        match self {
            Operation::WorkspaceCreate(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkspaceSnapshot(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::MachineSnapshot(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkspaceDelete(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkspaceLocate(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkspaceLink(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkspaceGroup(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::OperationErased(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::OperationPart(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkspaceSet(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkspaceRename(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::MachineAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::HarnessAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SessionStart(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SessionResume(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SessionClose(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SessionReopen(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SessionDelete(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SessionRestore(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SessionKeep(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SessionCheck(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::InstructionAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::InstructionEdit(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::InstructionRemove(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::InstructionAck(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkflowCreate(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkflowRename(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::WorkflowDelete(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::StatusAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::StatusRename(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::StatusSet(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::StatusMerge(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::StatusRemove(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::TransitionAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::TransitionSet(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::TransitionRemove(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::MoveEntries(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryAdopt(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryEdit(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryStatus(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryWorkflow(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryMove(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryNext(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryTouch(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryDeadline(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryDelete(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryRestore(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::HumanNoteSet(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryReopen(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryChecklistAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryChecklistTick(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryChecklistWaive(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryLink(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::EntryUnlink(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::FogAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::FogEdit(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::FogPromote(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::FogMove(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::FogDismiss(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::LogAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::RetroRecord(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::FrictionAdd(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::FrictionSettle(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::PolicySet(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::PolicyClear(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::CheckpointRun(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::CheckpointSettle(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
            Operation::SyncSettle(body) => {
                body.new = new;
                body.writer = writer;
                body.expect = expect;
                body.effects = effects;
            }
        }
    }
}

/// No fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nothing {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceCreate {
    pub name: String,
    pub remote_url: Option<String>,
    pub source: InitSource,
}

/// One table's rows of a workspace's snapshot: its columns, and each row's
/// values, with every reference to another row given by the global ID or
/// snapshot key of the row it names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotTable {
    pub table: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MachineSnapshot {
    pub tables: Vec<SnapshotTable>,
}

/// A workspace's location on the machine that sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLocate {
    pub workspace: Ref,
    pub path: String,
    pub kind: crate::workspace::LocationKind,
}

/// A machine's link of a checkout to another machine's workspace, and why
/// (sync-service FR-039). A fresh connect to the same service records it
/// again under the machine's new identity, naming in `former` the machine's
/// earlier identities there, so every machine takes the new identity's
/// writes as the same machine's (FR-041, issue #235); a body with `former`
/// is at version 2, and one without it at 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLink {
    pub workspace: Ref,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub former: Vec<String>,
}

/// What a machine says of its own part: the workspaces it's linked to, with
/// why ([`crate::sync::group`]), and the part's Git remote, which a link
/// records when the workspace had none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceGroup {
    pub workspace: Ref,
    pub membership: crate::sync::group::Membership,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

/// One part of an operation split for sending: the whole operation's ID,
/// this part's number from 1 and how many there are, the workspace's name
/// when the whole is a workspace's snapshot (so the service can show it),
/// and this part's slice of the whole envelope's JSON text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationPart {
    pub of: String,
    pub part: u32,
    pub parts: u32,
    pub workspace_name: Option<String>,
    pub text: String,
}

/// What a deleted workspace's `workspace.delete` carries (workspace-delete
/// FR-009). A delete whose lists would pass the service's limit for one
/// operation is recorded as several in a row, numbered `part` of `parts`
/// from 1, each with a share of them; the service erases on the last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceDelete {
    pub part: u32,
    pub parts: u32,
    /// The scrubbed envelopes of the operations kept in scrubbed form
    /// (FR-010), each whole, or, for one sent in parts, its rewritten parts.
    /// Each is an envelope's JSON, which a receiver reads with
    /// [`Envelope::from_json`]. Named `scrubbed_operations` in the JSON,
    /// since the body's own `scrubbed` marks a scrubbed operation and the
    /// two share the flattened body.
    #[serde(rename = "scrubbed_operations")]
    pub scrubbed: Vec<Value>,
    /// The op IDs of the sender's own parts left over when a machine-level
    /// operation sent in parts is rewritten into fewer.
    pub erased: Vec<String>,
    /// The IDs (`of`) of every operation split into parts that the delete
    /// erased or rewrote, so a receiver drops the parts it holds unfinished.
    pub parted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub name: String,
    pub remote_url: Option<String>,
    pub tables: Vec<SnapshotTable>,
    /// Whether it's the share of a workspace linked on another service, at
    /// version 2: the first such snapshot of a workspace this service
    /// numbers decides where every machine holds it, and a later one applies
    /// as nothing (sync-service FR-041, AC-036). Any other snapshot replaces
    /// a copy's workspace as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linked: bool,
    /// For a share a connect from another service sends, linked or not, the
    /// switches of service its machine held the workspace by, oldest first:
    /// the workspace's global ID, then the operation ID of each share that
    /// set it up on a service ([`crate::sync::switch`]). The share is of a
    /// switch made from the last of them. A machine holding the workspace,
    /// waiting for it, linking it, or holding it in a copy, takes the share
    /// only when one of them is the switch it holds the workspace by, so a
    /// share of an earlier switch, numbered before on a service machines
    /// return to, never decides where the workspace is held now
    /// (sync-service FR-041, issue #266; the extra round of #268's review).
    /// Leaving it out, as an older share does, names no switch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prior: Vec<String>,
    /// For a share a connect from another service sends, the workspace's
    /// sync conflicts its machine raised on this service as it caught up
    /// on what it missed there, before it shared: a write of a machine
    /// that stayed that clashes with what this one wrote away. A machine
    /// that takes the share logs each as it is, holding what it holds, so
    /// every machine holds the same conflict, and the writes it holds wait
    /// for a settle there too (the owner's decision of 2026-12-17).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<SharedConflict>,
    /// For a share a connect from another service sends, the operations of
    /// the workspace its machine applied since the switch it holds the
    /// workspace by, oldest first: what the share holds that a service
    /// numbered. A later share's redo, or its drop, logs each on every
    /// machine, so a catch-up on a service that numbered them, as machines
    /// return to it, passes them by rather than applying them again over
    /// what the workspace holds since (round 10 of #268's review, R10-H1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ops: Vec<SharedOp>,
    /// For the share of what a machine wrote after it left sync, once it
    /// joined the same service again, the switch it held the workspace by
    /// when it left. The share never replaces the workspace or decides where
    /// a machine holds it: it applies as nothing, and what it holds beyond
    /// the workspace is a sync conflict (sync-service FR-041, issue #285).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
}

/// An operation a share holds ([`WorkspaceSnapshot::ops`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedOp {
    pub op: String,
    pub kind: String,
}

/// A sync conflict a share carries ([`WorkspaceSnapshot::conflicts`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedConflict {
    /// `N` of `sc<N>`: the service's `seq` of the conflicting operation.
    pub number: i64,
    /// The conflicting operation.
    pub op: String,
    /// The session it holds, by global ID.
    pub session: Option<String>,
    pub code: String,
    pub message: String,
    /// The operations it holds, the conflicting one first.
    pub held: Vec<crate::sync::conflicts::Held>,
    pub raised_at: String,
    /// How it was settled, for one settled on this service, so a machine
    /// that takes the share holds it settled, as every machine there does;
    /// a share that leaves it out carries only unsettled ones (round 14 of
    /// #268's review, M-A).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled: Option<SharedSettlement>,
}

/// How a sync conflict a share carries was settled
/// ([`SharedConflict::settled`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedSettlement {
    pub settled_at: String,
    /// The settle operation.
    pub by_op: Option<String>,
    /// `redo` or `drop`.
    pub settlement: Option<String>,
    pub reason: Option<String>,
}

impl WorkspaceSnapshot {
    /// The global ID of the workspace the snapshot is of: its one
    /// `workspaces` row's `gid`.
    pub fn workspace_gid(&self) -> Option<&str> {
        let table = self
            .tables
            .iter()
            .find(|table| table.table == "workspaces")?;
        let index = table.columns.iter().position(|column| column == "gid")?;
        match table.rows.as_slice() {
            [row] => row.get(index)?.as_str(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSet {
    pub idle_after: Option<String>,
    pub clear_idle_after: bool,
    pub drift_after: Option<String>,
    pub clear_drift_after: bool,
    pub friction_after: Option<String>,
    pub clear_friction_after: bool,
    pub checkpoint_every: Option<String>,
    pub clear_checkpoint_every: bool,
    pub checkpoint_min_interval: Option<String>,
    pub clear_checkpoint_min_interval: bool,
    /// The context-check thresholds, from body version 2 (retro-findings
    /// FR-007); a version 1 body has none.
    #[serde(default)]
    pub context_check_every: Option<String>,
    #[serde(default)]
    pub clear_context_check_every: bool,
    #[serde(default)]
    pub context_check_after: Option<String>,
    #[serde(default)]
    pub clear_context_check_after: bool,
    /// The deadline warning, from body version 3 (wake-triggers-deadlines
    /// FR-032); an earlier body has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_warning: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear_deadline_warning: bool,
    pub user_said: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineAdd {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessAdd {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStart {
    pub name: String,
    pub harness: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionResume {
    pub target: Ref,
    pub harness: Option<String>,
    /// Why it resumes, from body version 2, written only when given
    /// (sync-service FR-021).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Whether it moves the session to the writing machine, as that machine
    /// judged it before the resume ran, from body version 2, written only
    /// when it does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moves: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionOnly {
    pub target: Ref,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionReason {
    pub target: Ref,
    pub reason: String,
}

/// `session check`'s answer and the instructions `--missing` named: at
/// least one for `missing`, none otherwise. Any other body fails to parse
/// (retro-findings FR-131).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SessionCheckBody")]
pub struct SessionCheck {
    pub answer: CheckAnswer,
    pub missing: Vec<Ref>,
}

/// How a context check was answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CheckAnswer {
    HaveAll,
    Missing,
    Reload,
}

#[derive(Deserialize)]
struct SessionCheckBody {
    answer: CheckAnswer,
    missing: Vec<Ref>,
}

impl TryFrom<SessionCheckBody> for SessionCheck {
    type Error = String;

    fn try_from(body: SessionCheckBody) -> std::result::Result<Self, String> {
        match (body.answer, body.missing.is_empty()) {
            (CheckAnswer::Missing, true) => {
                Err("a `missing` answer names at least one instruction".to_owned())
            }
            (CheckAnswer::HaveAll | CheckAnswer::Reload, false) => {
                Err("only a `missing` answer names instructions".to_owned())
            }
            _ => Ok(SessionCheck {
                answer: body.answer,
                missing: body.missing,
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstructionAdd {
    pub text: String,
    /// `global`, `harness`, `machine`, or `workspace`, as the CLI names it;
    /// `machine` from body version 2 (sync-service phase 5, FR-032).
    pub layer: String,
    pub harness: Option<String>,
    pub cadence: String,
    /// The one machine it applies on, for `machine` and the rare harness
    /// on one machine, from body version 2 (FR-032, FR-033).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<Ref>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstructionEdit {
    pub instruction: Ref,
    pub text: Option<String>,
    pub cadence: Option<String>,
    /// A new machine scope, from body version 2 (sync-service phase 5,
    /// FR-032): one machine, or every machine again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<ScopeChange>,
}

/// How `instructions edit` changes an instruction's machine scope
/// (sync-service phase 5, FR-032).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeChange {
    /// Applies on this machine only (`--machine <name>`).
    Machine(Ref),
    /// Applies on every machine again (`--any-machine`).
    AnyMachine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstructionRemove {
    pub instruction: Ref,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstructionAck {
    pub instructions: Vec<Ref>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowCreate {
    pub name: String,
}

/// A workspace's rename: the name it had, the name it takes, and why
/// (workspace-rename FR-011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRename {
    pub from: String,
    pub to: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowRename {
    pub workflow: Ref,
    pub new_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowDelete {
    pub workflow: Ref,
    pub move_to: Option<StatusRef>,
    pub human_notes: Option<HumanNotes>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusAdd {
    pub workflow: Ref,
    pub name: String,
    pub group: String,
    pub needs_human: bool,
    pub requires_reason: bool,
    pub check_within: Option<String>,
    pub after: Option<Ref>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusRename {
    pub workflow: Ref,
    pub status: Ref,
    pub new_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusSet {
    pub workflow: Ref,
    pub status: Ref,
    pub group: Option<String>,
    pub needs_human: bool,
    pub not_needs_human: bool,
    pub requires_reason: bool,
    pub not_requires_reason: bool,
    pub check_within: Option<String>,
    pub clear_check_within: bool,
    pub position: Option<usize>,
    pub human_notes: Option<HumanNotes>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusMerge {
    pub workflow: Ref,
    pub status: Ref,
    pub into: Ref,
    pub human_notes: Option<HumanNotes>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusRemove {
    pub workflow: Ref,
    pub status: Ref,
    pub move_to: Option<Ref>,
    pub human_notes: Option<HumanNotes>,
    pub reason: Option<String>,
}

/// A transition: `from` is `None` for "from any status".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transition {
    pub workflow: Ref,
    pub from: Option<Ref>,
    pub to: Ref,
    pub requires_reason: bool,
    pub not_requires_reason: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveEntries {
    pub from: StatusRef,
    pub to: StatusRef,
    pub human_notes: Option<HumanNotes>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryAdd {
    pub title: String,
    pub workflow: Ref,
    pub status: Ref,
    pub body: Option<String>,
    pub human_note: Option<String>,
    pub next_step: NextStep,
    pub part_of: Option<Ref>,
    pub blocked_by: Vec<Ref>,
    pub related_to: Vec<Ref>,
    /// The deadline as given, read against the operation's time, from body
    /// version 2 (wake-triggers-deadlines FR-032).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
}

/// Entries that carry on other machines', as [`crate::adopt`] adds them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryAdopt {
    pub entries: Vec<AdoptedEntry>,
    pub reason: String,
}

/// One entry of an [`EntryAdopt`]: its original, whose reference `was`
/// gives, and the content it was made with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptedEntry {
    pub original: Ref,
    pub title: String,
    pub body: String,
    pub workflow: Ref,
    pub status: Ref,
    pub human_note: Option<String>,
    /// None for one that was finished.
    pub next_step: Option<NextStep>,
    pub deadline_at: Option<String>,
    pub checklist: Vec<crate::checklist::ChecklistItem>,
    /// Its links to others of the same operation, by their places in it.
    pub part_of: Option<usize>,
    pub blocked_by: Vec<usize>,
    pub related_to: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryEdit {
    pub entry: Ref,
    pub title: Option<String>,
    pub body: Option<String>,
    pub append: Option<String>,
    pub clear_body: bool,
    pub human_note: Option<String>,
    pub next_step: Option<NextStep>,
    /// `--human-note-unchanged`: the human note kept while `append` adds to
    /// the body, from body version 2 (agent-friction FR-022).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub human_note_unchanged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryStatus {
    pub entry: Ref,
    pub status: Ref,
    pub reason: Option<String>,
    pub human_note: Option<String>,
    pub next_step: Option<NextStep>,
    /// The revisit time as given, read against the operation's time, from
    /// body version 2 (retro-findings FR-007, FR-032).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revisit: Option<String>,
    /// The wake trigger, named by global ID as `entry.link` names a blocker,
    /// from body version 3 (wake-triggers-deadlines FR-032).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_on: Option<Ref>,
    /// The trigger's version the park was written against, as the writer
    /// saw it, so every machine ends the park at the same finish (ADR 0029).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_since: Option<crate::park::WakeSince>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryWorkflow {
    pub entry: Ref,
    pub workflow: Ref,
    pub status: Ref,
    pub reason: Option<String>,
    pub human_note: Option<String>,
    pub next_step: Option<NextStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryMove {
    pub entry: Ref,
    pub to_session: Ref,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryNext {
    pub entry: Ref,
    /// The new next step; absent only in a confirmation (`still_current`),
    /// from body version 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_step: Option<NextStep>,
    /// The revisit time as given, read against the operation's time, from
    /// body version 2 (retro-findings FR-007, FR-032).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revisit: Option<String>,
    /// The wake trigger, named by global ID as `entry.link` names a blocker,
    /// from body version 3 (wake-triggers-deadlines FR-032).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_on: Option<Ref>,
    /// The trigger's version the park was written against, as the writer
    /// saw it, so every machine ends the park at the same finish (ADR 0029).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_since: Option<crate::park::WakeSince>,
    /// Why the entry is parked, from body version 3
    /// (wake-triggers-deadlines FR-005, FR-032).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// `--still-current`: the next step is confirmed, with its note, rather
    /// than changed, from body version 4 (agent-friction FR-020).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still_current: Option<StillCurrent>,
}

/// `entry next --still-current --note`: the note saying why the next step
/// is still right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StillCurrent {
    pub note: String,
}

/// `entry checklist add`: the items, in order, read from the file when one
/// was given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryChecklistAdd {
    pub entry: Ref,
    pub items: Vec<String>,
}

/// `entry checklist tick`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryChecklistTick {
    pub entry: Ref,
    pub item: i64,
    pub evidence: String,
}

/// `entry checklist waive`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryChecklistWaive {
    pub entry: Ref,
    pub items: Vec<i64>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryTouch {
    pub entry: Ref,
    pub note: String,
    /// The revisit time as given, read against the operation's time, from
    /// body version 2 (retro-findings FR-007, FR-032).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revisit: Option<String>,
    /// The wake trigger, named by global ID as `entry.link` names a blocker,
    /// from body version 3 (wake-triggers-deadlines FR-032).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_on: Option<Ref>,
    /// The trigger's version the park was written against, as the writer
    /// saw it, so every machine ends the park at the same finish (ADR 0029).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_since: Option<crate::park::WakeSince>,
}

/// `entry deadline set` or `entry deadline clear` (wake-triggers-deadlines
/// FR-032): `deadline` as given, read against the operation's time, or
/// none for a clear, with the reason a move or clear gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryDeadline {
    pub entry: Ref,
    pub deadline: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryReason {
    pub entry: Ref,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryRestore {
    pub entry: Ref,
    pub reason: String,
    pub human_note: Option<String>,
    pub next_step: Option<NextStep>,
}

/// `entry reopen`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryReopen {
    pub entry: Ref,
    pub reason: String,
    pub human_note: Option<String>,
    pub next_step: NextStep,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HumanNoteSet {
    pub entry: Ref,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryLink {
    pub entry: Ref,
    pub target: LinkTarget,
    pub replace: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryUnlink {
    pub entry: Ref,
    pub target: LinkTarget,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogAdd {
    pub title: String,
    pub entry: Option<Ref>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogEdit {
    pub fog: Ref,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogPromote {
    pub fog: Ref,
    pub workflow: Ref,
    pub status: Ref,
    pub human_note: Option<String>,
    pub next_step: NextStep,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogMove {
    pub fog: Ref,
    pub to_session: Ref,
    pub entry: Option<Ref>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogReason {
    pub fog: Ref,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogAdd {
    pub text: String,
    pub entries: Vec<Ref>,
    pub follow_ups: FollowUps,
    /// The new next step the line gives its one entry, from body version
    /// 2, written only when given (agent-friction FR-006, NFR-003).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<LogNext>,
    /// Whether the line declares that it promises nothing, from body
    /// version 3, written only when it does (agent-friction FR-018,
    /// FR-025).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_promise: bool,
}

/// The entry a `log.add` gives a new next step, and that step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogNext {
    pub entry: Ref,
    pub next_step: NextStep,
}

/// `retro record`: the retro's summary and what it links to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetroRecord {
    pub summary: String,
    pub instructions: Vec<Ref>,
    pub issues: Vec<String>,
    pub entries: Vec<Ref>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrictionAdd {
    pub friction_kind: String,
    pub key: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrictionSettle {
    pub key: String,
    pub outcome: String,
    pub note: Option<String>,
    pub link: Option<String>,
    pub add_instruction: Option<String>,
    pub layer: Option<String>,
    pub harness: Option<String>,
    pub cadence: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicySet {
    pub friction_kind: String,
    pub mode: String,
    pub scope: String,
    pub user_said: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyClear {
    pub friction_kind: String,
    pub scope: String,
    pub user_said: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointSettle {
    /// The items, as `c<checkpoint>.<item>` in the acting session.
    pub items: Vec<String>,
    pub outcome: String,
    pub note: Option<String>,
    pub follow_ups: FollowUps,
    /// The friction recorded before the settle, from body version 2,
    /// written only when given (agent-friction FR-002, NFR-003).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub friction: Vec<SettleFriction>,
}

/// One friction occurrence a `checkpoint.settle` records, as `friction add`
/// would.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettleFriction {
    pub friction_kind: String,
    pub key: String,
    pub note: Option<String>,
}

/// How a sync conflict was settled, and why (sync-service FR-020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSettle {
    /// The conflicting operation, by its ID.
    pub conflict: String,
    /// The conflict's number, the `N` of `sc<N>`: the service's sequence
    /// number of the conflicting operation.
    pub number: i64,
    /// `redo` or `drop`.
    pub settlement: String,
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body<T>(args: T) -> Body<T> {
        Body {
            scrubbed: None,
            v: BODY_VERSION,
            session: None,
            carry_out: Vec::new(),
            args,
            new: New::default(),
            writer: Writer {
                name: "mac".to_owned(),
                slot: 1,
                known: Vec::new(),
            },
            expect: Expect::Nothing,
            effects: Effects::default(),
        }
    }

    fn envelope(operation: Operation) -> Envelope {
        Envelope {
            v: ENVELOPE_VERSION,
            op: "op".to_owned(),
            machine: "m".to_owned(),
            machine_seq: 1,
            workspace: None,
            schema: 6,
            written_by: "0.4.0".to_owned(),
            written_at: "t".to_owned(),
            base_seq: 0,
            operation,
        }
    }

    #[test]
    fn given_an_operation_when_it_is_serialized_then_its_kind_is_the_envelopes() {
        let value =
            serde_json::to_value(envelope(Operation::WorkflowCreate(body(WorkflowCreate {
                name: "review".to_owned(),
            }))))
            .unwrap();
        assert_eq!(value["kind"], "workflow.create");
    }

    #[test]
    fn given_an_envelope_when_it_round_trips_then_it_is_unchanged() {
        let sent = envelope(Operation::CheckpointRun(body(Nothing {})));
        let text = serde_json::to_string(&sent).unwrap();
        assert_eq!(serde_json::from_str::<Envelope>(&text).unwrap(), sent);
    }

    #[test]
    fn given_an_envelope_when_it_is_read_from_its_json_then_it_is_unchanged() {
        let sent = envelope(Operation::WorkflowCreate(body(WorkflowCreate {
            name: "review".to_owned(),
        })));
        let text = serde_json::to_string(&sent).unwrap();
        assert_eq!(Envelope::from_json(&text).unwrap(), sent);
    }

    #[test]
    fn given_a_body_with_a_field_its_kind_doesnt_have_when_it_is_read_then_it_is_refused() {
        let mut value =
            serde_json::to_value(envelope(Operation::WorkflowCreate(body(WorkflowCreate {
                name: "review".to_owned(),
            }))))
            .unwrap();
        value["body"]["color"] = "blue".into();
        assert!(Envelope::from_json(&value.to_string()).is_err());
    }

    #[test]
    fn given_an_expect_with_a_field_it_doesnt_have_when_it_is_read_then_it_is_refused() {
        let mut value =
            serde_json::to_value(envelope(Operation::WorkflowCreate(body(WorkflowCreate {
                name: "review".to_owned(),
            }))))
            .unwrap();
        value["body"]["expect"]["since"] = "t".into();
        assert!(Envelope::from_json(&value.to_string()).is_err());
    }

    #[test]
    fn given_a_kind_no_write_has_when_it_is_read_then_it_is_refused() {
        let mut value =
            serde_json::to_value(envelope(Operation::CheckpointRun(body(Nothing {})))).unwrap();
        value["kind"] = "sync.disconnect".into();
        assert!(serde_json::from_value::<Envelope>(value).is_err());
    }
}
