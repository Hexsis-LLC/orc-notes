//! The `orcnotes` command tree. Its commands, flags, and JSON output are a
//! contract with agents (ADR 0004), pinned by the contract tests.

use crate::proof;
use clap::{Args, Parser, Subcommand};
use orcnotes_core::checkpoint::Outcome as CheckpointOutcome;
use orcnotes_core::friction::{Mode, OutcomeKind, Scope};
use orcnotes_core::instruction::{Cadence, Layer};
use orcnotes_core::types::StatusGroup;

/// Orc Notes: where orchestrator agents track everything they have committed
/// to, so nothing slips.
#[derive(Debug, Clone, Parser)]
#[command(name = orcnotes_core::names::CLI, version, about)]
pub struct Cli {
    /// Print one JSON object instead of text.
    #[arg(long, global = true)]
    pub json: bool,

    /// Use the named workspace instead of the current repository's.
    #[arg(long, global = true, value_name = "NAME")]
    pub workspace: Option<String>,

    /// The session: the acting session, which every session write requires,
    /// or the one a read reads or filters by. A read with no use for it only
    /// checks that it exists.
    #[arg(long, global = true, value_name = "NAME")]
    pub session: Option<String>,

    /// A pending instruction this session write carries out, acknowledged
    /// with what the write did once it succeeds; repeat for several. The
    /// write needs every pending start and write instruction named.
    #[arg(long = "for", global = true, value_name = "INSTRUCTION")]
    pub carry_out: Vec<String>,

    /// Read another machine's work from its read-only copy here, by the
    /// machine's name; only reads that name a workspace take it, with
    /// --workspace.
    #[arg(long, global = true, value_name = "NAME")]
    pub machine: Option<String>,

    /// Write diagnostic logging to standard error.
    #[arg(long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// Create the workspace from the baseline, from nothing, or from another workspace.
    Init(InitArgs),
    /// List and show workspaces.
    #[command(subcommand)]
    Workspace(WorkspaceCommand),
    /// Start, resume, show, list, and close sessions.
    #[command(subcommand)]
    Session(SessionCommand),
    /// Print the instructions that apply to a session or a harness, or
    /// manage them.
    Instructions(InstructionsArgs),
    /// Define and reshape workflows.
    #[command(subcommand)]
    Workflow(WorkflowCommand),
    /// Add, change, and read entries.
    #[command(subcommand)]
    Entry(EntryCommand),
    /// Add and resolve fog items.
    #[command(subcommand)]
    Fog(FogCommand),
    /// Print the map of the workspace, a session, or an entry.
    Map(MapArgs),
    /// List the entries changed since a time, duration, or version.
    Changes(ChangesArgs),
    /// List what waits on the human: each entry in a status that needs the
    /// human, with how long it has waited and what its human note asks.
    Waiting,
    /// List the session log, or write a line in it. In a session still in
    /// use, a line goes after 30 days, once a retro has followed it.
    Log(LogArgs),
    /// Record friction, settle it under the user's policy, and read it.
    #[command(subcommand)]
    Friction(FrictionCommand),
    /// Report what happened in a session since its last retro, or record and
    /// list its retros.
    Retro(RetroArgs),
    /// Run a checkpoint, settle its items one by one, and read checkpoints.
    #[command(subcommand)]
    Checkpoint(CheckpointCommand),
    /// Build an orcnotes:// reference.
    #[command(subcommand)]
    Link(LinkCommand),
    /// Show what an orcnotes:// reference names.
    Show(ShowArgs),
    /// Install and acknowledge the Orc Notes skill for Claude Code.
    #[command(subcommand)]
    Skills(SkillsCommand),
    /// Hand the update to the Orc Notes app this CLI is inside, or turn
    /// update checks on or off.
    Update(UpdateArgs),
    /// Connect this machine to your own sync service, show its status, or
    /// disconnect it.
    #[command(subcommand)]
    Sync(SyncCommand),
    /// Name a machine that never connects, so a next step can run on it.
    #[command(subcommand)]
    Machine(MachineCommand),
    /// Register the harness you run in, when Orc Notes doesn't know it, or
    /// list the harnesses it accepts.
    #[command(subcommand)]
    Harness(HarnessCommand),
}

/// What a command does to Orc Notes, which decides the checks it meets
/// before it runs (ADR 0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Reads only; never held by the skill gate or an acknowledgement.
    Read,
    /// Changes the database; meets the skill gate first.
    Write,
    /// Manages Orc Notes itself: the skill (`skills install`, `skills
    /// status`, `skills ack`, and `skills remove`), so the skill gate never
    /// blocks the command that clears it, updates (`update`), and the sync
    /// connection (`sync connect`, `sync status`, `sync disconnect`, and
    /// `sync now`),
    /// which touch no workspace, so neither the skill gate nor
    /// `SYNC_MACHINE_REMOVED` blocks them.
    Skills,
    /// Only a person completes it, at a terminal (`workspace delete`;
    /// workspace-delete FR-001, FR-002): it refuses an agent with
    /// `HUMAN_ONLY`, and skips the skill gate, the session protocol, and the
    /// context check, which concern agents.
    Person,
}

impl Command {
    /// Whether the command reads, writes, or manages the skill. Every
    /// subcommand is listed, so a new one must be classified.
    pub fn kind(&self) -> Kind {
        match self {
            Command::Init(_) => Kind::Write,
            Command::Workspace(command) => match command {
                WorkspaceCommand::List { .. } | WorkspaceCommand::Show => Kind::Read,
                WorkspaceCommand::Set { .. }
                | WorkspaceCommand::Rename { .. }
                | WorkspaceCommand::Link { .. }
                | WorkspaceCommand::Unlink { .. } => Kind::Write,
                WorkspaceCommand::Delete { .. } => Kind::Person,
            },
            Command::Session(command) => match command {
                SessionCommand::List { .. } | SessionCommand::Show { .. } => Kind::Read,
                SessionCommand::Check {
                    have_all,
                    missing,
                    reload,
                    ..
                } => {
                    if *have_all || *reload || !missing.is_empty() {
                        Kind::Write
                    } else {
                        Kind::Read
                    }
                }
                SessionCommand::Start { .. }
                | SessionCommand::Resume { .. }
                | SessionCommand::Close { .. }
                | SessionCommand::Reopen { .. }
                | SessionCommand::Delete { .. }
                | SessionCommand::Restore { .. }
                | SessionCommand::Keep { .. } => Kind::Write,
            },
            Command::Instructions(args) => match &args.command {
                None | Some(InstructionsCommand::List { .. } | InstructionsCommand::Pending) => {
                    Kind::Read
                }
                Some(
                    InstructionsCommand::Add { .. }
                    | InstructionsCommand::Edit { .. }
                    | InstructionsCommand::Remove { .. }
                    | InstructionsCommand::Ack { .. },
                ) => Kind::Write,
            },
            Command::Workflow(command) => match command {
                WorkflowCommand::List | WorkflowCommand::Show { .. } => Kind::Read,
                WorkflowCommand::Create { .. }
                | WorkflowCommand::Rename { .. }
                | WorkflowCommand::Delete { .. }
                | WorkflowCommand::Status(_)
                | WorkflowCommand::Transition(_)
                | WorkflowCommand::MoveEntries { .. } => Kind::Write,
            },
            Command::Entry(command) => match command {
                EntryCommand::Show { .. }
                | EntryCommand::List(_)
                | EntryCommand::Transitions { .. }
                | EntryCommand::History { .. }
                | EntryCommand::Diff { .. } => Kind::Read,
                EntryCommand::HumanNote(args) => match &args.command {
                    None => Kind::Read,
                    Some(HumanNoteCommand::Set { .. }) => Kind::Write,
                },
                EntryCommand::Checklist(
                    ChecklistCommand::Add { .. }
                    | ChecklistCommand::Tick { .. }
                    | ChecklistCommand::Waive { .. },
                ) => Kind::Write,
                EntryCommand::Deadline(_) => Kind::Write,
                EntryCommand::Add { .. }
                | EntryCommand::Merge { .. }
                | EntryCommand::Unmerge { .. }
                | EntryCommand::Adopt { .. }
                | EntryCommand::Edit { .. }
                | EntryCommand::Status { .. }
                | EntryCommand::Workflow { .. }
                | EntryCommand::Move { .. }
                | EntryCommand::Next { .. }
                | EntryCommand::Touch { .. }
                | EntryCommand::Delete { .. }
                | EntryCommand::KeepFinished { .. }
                | EntryCommand::Restore { .. }
                | EntryCommand::Reopen { .. }
                | EntryCommand::Link(_)
                | EntryCommand::Unlink(_) => Kind::Write,
            },
            Command::Fog(command) => match command {
                FogCommand::List { .. } | FogCommand::History { .. } => Kind::Read,
                FogCommand::Add { .. }
                | FogCommand::Edit { .. }
                | FogCommand::Promote { .. }
                | FogCommand::Move { .. }
                | FogCommand::Dismiss { .. } => Kind::Write,
            },
            Command::Map(_)
            | Command::Changes(_)
            | Command::Waiting
            | Command::Link(_)
            | Command::Show(_) => Kind::Read,
            Command::Log(args) => match &args.command {
                None => Kind::Read,
                Some(LogCommand::Add { .. }) => Kind::Write,
            },
            Command::Friction(command) => match command {
                FrictionCommand::List { .. } | FrictionCommand::Show { .. } => Kind::Read,
                FrictionCommand::Policy(args) => match &args.command {
                    None | Some(PolicyCommand::History) => Kind::Read,
                    Some(PolicyCommand::Set { .. } | PolicyCommand::Clear { .. }) => Kind::Write,
                },
                FrictionCommand::Add { .. } | FrictionCommand::Settle { .. } => Kind::Write,
            },
            Command::Retro(args) => match &args.command {
                None | Some(RetroCommand::List) => Kind::Read,
                Some(RetroCommand::Record { .. }) => Kind::Write,
            },
            Command::Checkpoint(command) => match command {
                CheckpointCommand::Show { .. } | CheckpointCommand::List => Kind::Read,
                CheckpointCommand::Run | CheckpointCommand::Settle { .. } => Kind::Write,
            },
            Command::Skills(command) => match command {
                SkillsCommand::Install(_)
                | SkillsCommand::Status
                | SkillsCommand::Ack
                | SkillsCommand::Remove(_) => Kind::Skills,
            },
            Command::Update(args) => match &args.command {
                None | Some(UpdateCommand::Checks { .. }) => Kind::Skills,
            },
            Command::Sync(command) => match command {
                SyncCommand::Connect { .. }
                | SyncCommand::Status
                | SyncCommand::Disconnect { .. }
                | SyncCommand::Now => Kind::Skills,
            },
            Command::Machine(command) => match command {
                MachineCommand::Add { .. } => Kind::Write,
            },
            Command::Harness(command) => match command {
                HarnessCommand::Add { .. } => Kind::Write,
                HarnessCommand::List => Kind::Read,
            },
        }
    }
}

impl Cli {
    /// The one session the command line names: `--session`'s, or the one a
    /// `session` subcommand acts in or reads. `session start` names a
    /// session that isn't there yet, and a `session keep` of several names
    /// no one of them.
    pub fn names_session(&self) -> Option<&str> {
        let argument = match &self.command {
            Command::Session(
                SessionCommand::Resume { name, .. }
                | SessionCommand::Show { name }
                | SessionCommand::Close { name }
                | SessionCommand::Reopen { name, .. }
                | SessionCommand::Delete { name, .. }
                | SessionCommand::Restore { name, .. },
            ) => Some(name.as_str()),
            Command::Session(SessionCommand::Keep { names, .. }) => match names.as_slice() {
                [name] => Some(name.as_str()),
                _ => None,
            },
            _ => None,
        };
        argument.or(self.session.as_deref())
    }
}

/// Why a command can't take `--session` (spec FR-011).
const NO_SESSION: &str = "it neither acts in a session nor filters by one";
const NAMES_ITS_SESSION: &str =
    "a `session` subcommand acts in the session it names as its argument";

impl Command {
    /// Why the command refuses the global `--session` flag, or `None` when it
    /// uses it or [only checks it](Command::only_checks_session).
    pub fn refuses_session(&self) -> Option<&'static str> {
        self.no_use_for_session()
            .filter(|_| !self.only_checks_session())
    }

    /// Whether the command is a read with no use for the global `--session`
    /// flag, which agents pass by habit: it checks that the session exists
    /// and prints what it prints without the flag (agent-paper-cuts FR-050).
    /// The human note's template isn't one: it reads nothing, and goes with
    /// no other argument (FR-044).
    pub fn only_checks_session(&self) -> bool {
        let template = matches!(
            self,
            Command::Entry(EntryCommand::HumanNote(args)) if args.template
        );
        self.kind() == Kind::Read && self.no_use_for_session().is_some() && !template
    }

    /// Why the command has no use for the global `--session` flag, or `None`
    /// when it has: a session write acts in it, and a read filters by it or
    /// reads that session. Every subcommand is listed, so a new one must be
    /// classified (spec FR-011).
    fn no_use_for_session(&self) -> Option<&'static str> {
        let uses = |uses: bool| if uses { None } else { Some(NO_SESSION) };
        match self {
            Command::Init(_) => uses(false),
            Command::Workspace(command) => match command {
                WorkspaceCommand::List { .. } | WorkspaceCommand::Show => uses(false),
                WorkspaceCommand::Set { .. } | WorkspaceCommand::Rename { .. } => uses(true),
                WorkspaceCommand::Link { .. }
                | WorkspaceCommand::Unlink { .. }
                | WorkspaceCommand::Delete { .. } => uses(false),
            },
            Command::Session(command) => match command {
                SessionCommand::List { .. } => uses(false),
                SessionCommand::Check { .. } => uses(true),
                SessionCommand::Start { .. }
                | SessionCommand::Resume { .. }
                | SessionCommand::Show { .. }
                | SessionCommand::Close { .. }
                | SessionCommand::Reopen { .. }
                | SessionCommand::Delete { .. }
                | SessionCommand::Restore { .. }
                | SessionCommand::Keep { .. } => Some(NAMES_ITS_SESSION),
            },
            Command::Instructions(args) => match &args.command {
                Some(InstructionsCommand::List { .. }) => uses(false),
                None
                | Some(
                    InstructionsCommand::Pending
                    | InstructionsCommand::Add { .. }
                    | InstructionsCommand::Edit { .. }
                    | InstructionsCommand::Remove { .. }
                    | InstructionsCommand::Ack { .. },
                ) => uses(true),
            },
            Command::Workflow(command) => match command {
                WorkflowCommand::List | WorkflowCommand::Show { .. } => uses(false),
                WorkflowCommand::Create { .. }
                | WorkflowCommand::Rename { .. }
                | WorkflowCommand::Delete { .. }
                | WorkflowCommand::Status(_)
                | WorkflowCommand::Transition(_)
                | WorkflowCommand::MoveEntries { .. } => uses(true),
            },
            Command::Entry(command) => match command {
                EntryCommand::Show { .. }
                | EntryCommand::Transitions { .. }
                | EntryCommand::History { .. }
                | EntryCommand::Diff { .. }
                | EntryCommand::Merge { .. }
                | EntryCommand::Unmerge { .. } => uses(false),
                EntryCommand::HumanNote(args) => uses(args.command.is_some()),
                EntryCommand::Checklist(_) | EntryCommand::Deadline(_) => uses(true),
                EntryCommand::List(_)
                | EntryCommand::Adopt { .. }
                | EntryCommand::Add { .. }
                | EntryCommand::Edit { .. }
                | EntryCommand::Status { .. }
                | EntryCommand::Workflow { .. }
                | EntryCommand::Move { .. }
                | EntryCommand::Next { .. }
                | EntryCommand::Touch { .. }
                | EntryCommand::Delete { .. }
                | EntryCommand::KeepFinished { .. }
                | EntryCommand::Restore { .. }
                | EntryCommand::Reopen { .. }
                | EntryCommand::Link(_)
                | EntryCommand::Unlink(_) => uses(true),
            },
            Command::Fog(command) => match command {
                FogCommand::History { .. } => uses(false),
                FogCommand::List { .. }
                | FogCommand::Add { .. }
                | FogCommand::Edit { .. }
                | FogCommand::Promote { .. }
                | FogCommand::Move { .. }
                | FogCommand::Dismiss { .. } => uses(true),
            },
            // An entry is mapped wherever it is.
            Command::Map(args) => uses(args.entry.is_none()),
            Command::Changes(_) | Command::Waiting | Command::Log(_) => uses(true),
            Command::Friction(command) => match command {
                FrictionCommand::List { .. } | FrictionCommand::Show { .. } => uses(false),
                FrictionCommand::Policy(args) => match &args.command {
                    None | Some(PolicyCommand::History) => uses(false),
                    Some(PolicyCommand::Set { .. } | PolicyCommand::Clear { .. }) => uses(true),
                },
                FrictionCommand::Add { .. } | FrictionCommand::Settle { .. } => uses(true),
            },
            Command::Retro(args) => match &args.command {
                None | Some(RetroCommand::List | RetroCommand::Record { .. }) => uses(true),
            },
            Command::Checkpoint(command) => match command {
                CheckpointCommand::Show { .. }
                | CheckpointCommand::List
                | CheckpointCommand::Run
                | CheckpointCommand::Settle { .. } => uses(true),
            },
            Command::Link(command) => match command {
                LinkCommand::View(_) => uses(true),
                LinkCommand::Workspace
                | LinkCommand::Session { .. }
                | LinkCommand::Entry { .. }
                | LinkCommand::Compare { .. }
                | LinkCommand::Instruction { .. } => uses(false),
            },
            Command::Show(_) => uses(false),
            Command::Skills(command) => match command {
                SkillsCommand::Install(_)
                | SkillsCommand::Status
                | SkillsCommand::Ack
                | SkillsCommand::Remove(_) => uses(false),
            },
            Command::Update(args) => match &args.command {
                None | Some(UpdateCommand::Checks { .. }) => uses(false),
            },
            Command::Sync(command) => match command {
                SyncCommand::Connect { .. }
                | SyncCommand::Status
                | SyncCommand::Disconnect { .. }
                | SyncCommand::Now => uses(false),
            },
            Command::Machine(command) => match command {
                MachineCommand::Add { .. } => uses(false),
            },
            Command::Harness(command) => match command {
                HarnessCommand::Add { .. } | HarnessCommand::List => uses(false),
            },
        }
    }
}

/// The command tree with help that says what `--session` does on each read
/// (agent-paper-cuts FR-050). `tests/read_session.rs` holds it to what each
/// does.
pub fn tree_for_help() -> clap::Command {
    /// Gives each command its own `--session`, since one that had none would
    /// take its parent's, with the parent's help.
    fn explain(command: clap::Command, path: &str, session: &clap::Arg) -> clap::Command {
        let names: Vec<String> = command
            .get_subcommands()
            .map(|sub| sub.get_name().to_owned())
            .collect();
        names.iter().fold(command, |command, name| {
            let path = format!("{path} {name}");
            let path = path.trim_start();
            let own = match session_help(path) {
                Some(help) => session.clone().help(help),
                None => session.clone(),
            };
            command.mut_subcommand(name, |sub| explain(sub.arg(own), path, session))
        })
    }

    let tree = <Cli as clap::CommandFactory>::command();
    let session = tree
        .get_arguments()
        .find(|arg| arg.get_id() == "session")
        .cloned();
    match session {
        Some(session) => explain(tree, "", &session),
        None => tree,
    }
}

/// What `--session` does on the read at the subcommand path `path`, or
/// `None` for any other command.
fn session_help(path: &str) -> Option<&'static str> {
    Some(match path {
        "workspace list"
        | "workspace show"
        | "session list"
        | "session show"
        | "instructions list"
        | "workflow list"
        | "workflow show"
        | "entry show"
        | "entry transitions"
        | "entry history"
        | "entry diff"
        | "entry human-note"
        | "fog history"
        | "friction list"
        | "friction show"
        | "friction policy"
        | "friction policy history"
        | "link workspace"
        | "link session"
        | "link entry"
        | "link compare"
        | "link instruction"
        | "show"
        | "harness list" => "Only checked to exist: the command prints the same without it",
        "entry list" | "fog list" | "changes" | "waiting" | "log" | "link view" => {
            "Only this session's work"
        }
        "map" => "Only this session's work; with --entry, only checked to exist",
        "instructions"
        | "instructions pending"
        | "session check"
        | "retro"
        | "retro list"
        | "checkpoint show"
        | "checkpoint list" => "The session to read",
        _ => return None,
    })
}

/// Why a command can't take `--for` (spec FR-052).
const NOT_A_SESSION_WRITE: &str =
    "only a session write carries out instructions, and this command isn't one";
const ACKS_BY_ITSELF: &str = "`instructions ack` acknowledges the instructions it names itself";
const RUN_ISNT_COUNTED: &str = "`checkpoint run` isn't counted as a write, so it can't carry out an instruction; acknowledge it with `orcnotes instructions ack <id> --session <name>`";
const SETTLE_ISNT_COUNTED: &str = "`checkpoint settle` isn't counted as a write, so it can't carry out an instruction; acknowledge it with `orcnotes instructions ack <id> --session <name>`";
const SETTLES_BY_ITSELF: &str = "`friction settle` isn't counted as a write, so it can't carry out an instruction; acknowledge it with `orcnotes instructions ack <id> --session <name>`";

impl Command {
    /// Why the command refuses the global `--for` flag, or `None` when it
    /// takes it: every session write takes it, which is every command that
    /// runs through `session_work::session_write`, and nothing else does.
    /// Every subcommand is listed, so a new one must be classified.
    /// Whether the command takes `--machine`: the reads that name a
    /// workspace, which read another machine's read-only copy with it
    /// (sync-service FR-028). The list is pinned by a test.
    /// Whether `--machine` scopes the command's instruction to a machine,
    /// rather than reading a copy: `instructions add` and `instructions
    /// edit` (sync-service FR-032).
    /// `workspace link` takes it too, naming the machine whose workspace
    /// it links (sync-service FR-039).
    pub fn scopes_machine(&self) -> bool {
        matches!(
            self,
            Command::Instructions(InstructionsArgs {
                command: Some(InstructionsCommand::Add { .. } | InstructionsCommand::Edit { .. }),
                ..
            }) | Command::Workspace(WorkspaceCommand::Link { .. })
        )
    }

    /// Moves `machine`, the global `--machine`, into the instruction change
    /// it scopes; see [`Command::scopes_machine`].
    pub fn take_scope_machine(&mut self, machine: Option<String>) {
        if let Command::Instructions(InstructionsArgs {
            command:
                Some(
                    InstructionsCommand::Add { machine: scope, .. }
                    | InstructionsCommand::Edit { machine: scope, .. },
                ),
            ..
        }) = self
        {
            *scope = machine;
        } else if let Command::Workspace(WorkspaceCommand::Link { machine: scope, .. }) = self {
            *scope = machine;
        }
    }

    pub fn takes_machine(&self) -> bool {
        match self {
            // A reference names its own machine; a context check and the
            // instructions due in a session belong to this machine's
            // sessions.
            Command::Show(_) | Command::Session(SessionCommand::Check { .. }) => false,
            Command::Sync(_) => false,
            // The template is no workspace's.
            Command::Entry(EntryCommand::HumanNote(args)) if args.template => false,
            Command::Instructions(args) => {
                matches!(args.command, Some(InstructionsCommand::List { .. }))
            }
            _ => self.kind() == Kind::Read,
        }
    }

    pub fn refuses_carry_out(&self) -> Option<&'static str> {
        let takes = |takes: bool| {
            if takes {
                None
            } else {
                Some(NOT_A_SESSION_WRITE)
            }
        };
        match self {
            Command::Init(_) => takes(false),
            Command::Workspace(command) => match command {
                WorkspaceCommand::List { .. } | WorkspaceCommand::Show => takes(false),
                WorkspaceCommand::Set { .. } | WorkspaceCommand::Rename { .. } => takes(true),
                WorkspaceCommand::Link { .. }
                | WorkspaceCommand::Unlink { .. }
                | WorkspaceCommand::Delete { .. } => takes(false),
            },
            Command::Session(command) => match command {
                SessionCommand::Start { .. }
                | SessionCommand::Resume { .. }
                | SessionCommand::Show { .. }
                | SessionCommand::List { .. }
                | SessionCommand::Close { .. }
                | SessionCommand::Reopen { .. }
                | SessionCommand::Delete { .. }
                | SessionCommand::Restore { .. }
                | SessionCommand::Keep { .. }
                | SessionCommand::Check { .. } => takes(false),
            },
            Command::Instructions(args) => match &args.command {
                None | Some(InstructionsCommand::List { .. } | InstructionsCommand::Pending) => {
                    takes(false)
                }
                Some(InstructionsCommand::Ack { .. }) => Some(ACKS_BY_ITSELF),
                Some(
                    InstructionsCommand::Add { .. }
                    | InstructionsCommand::Edit { .. }
                    | InstructionsCommand::Remove { .. },
                ) => takes(true),
            },
            Command::Workflow(command) => match command {
                WorkflowCommand::List | WorkflowCommand::Show { .. } => takes(false),
                WorkflowCommand::Create { .. }
                | WorkflowCommand::Rename { .. }
                | WorkflowCommand::Delete { .. }
                | WorkflowCommand::Status(_)
                | WorkflowCommand::Transition(_)
                | WorkflowCommand::MoveEntries { .. } => takes(true),
            },
            Command::Entry(command) => match command {
                EntryCommand::Show { .. }
                | EntryCommand::List(_)
                | EntryCommand::Transitions { .. }
                | EntryCommand::History { .. }
                | EntryCommand::Diff { .. }
                | EntryCommand::Merge { .. }
                | EntryCommand::Unmerge { .. } => takes(false),
                EntryCommand::HumanNote(args) => takes(args.command.is_some()),
                EntryCommand::Checklist(_) | EntryCommand::Deadline(_) => takes(true),
                EntryCommand::Add { .. }
                | EntryCommand::Adopt { .. }
                | EntryCommand::Edit { .. }
                | EntryCommand::Status { .. }
                | EntryCommand::Workflow { .. }
                | EntryCommand::Move { .. }
                | EntryCommand::Touch { .. }
                | EntryCommand::Delete { .. }
                | EntryCommand::KeepFinished { .. }
                | EntryCommand::Restore { .. }
                | EntryCommand::Reopen { .. }
                | EntryCommand::Link(_)
                | EntryCommand::Unlink(_)
                | EntryCommand::Next { .. } => takes(true),
            },
            Command::Fog(command) => match command {
                FogCommand::List { .. } | FogCommand::History { .. } => takes(false),
                FogCommand::Add { .. }
                | FogCommand::Edit { .. }
                | FogCommand::Promote { .. }
                | FogCommand::Move { .. }
                | FogCommand::Dismiss { .. } => takes(true),
            },
            Command::Map(_)
            | Command::Changes(_)
            | Command::Waiting
            | Command::Link(_)
            | Command::Show(_) => takes(false),
            Command::Log(args) => match &args.command {
                None => takes(false),
                Some(LogCommand::Add { .. }) => takes(true),
            },
            Command::Friction(command) => match command {
                FrictionCommand::List { .. } | FrictionCommand::Show { .. } => takes(false),
                FrictionCommand::Policy(args) => match &args.command {
                    None | Some(PolicyCommand::History) => takes(false),
                    Some(PolicyCommand::Set { .. } | PolicyCommand::Clear { .. }) => takes(true),
                },
                FrictionCommand::Add { .. } => takes(true),
                FrictionCommand::Settle { .. } => Some(SETTLES_BY_ITSELF),
            },
            Command::Retro(args) => match &args.command {
                None | Some(RetroCommand::List) => takes(false),
                Some(RetroCommand::Record { .. }) => takes(true),
            },
            Command::Checkpoint(command) => match command {
                CheckpointCommand::Show { .. } | CheckpointCommand::List => takes(false),
                CheckpointCommand::Run => Some(RUN_ISNT_COUNTED),
                CheckpointCommand::Settle { .. } => Some(SETTLE_ISNT_COUNTED),
            },
            Command::Skills(command) => match command {
                SkillsCommand::Install(_)
                | SkillsCommand::Status
                | SkillsCommand::Ack
                | SkillsCommand::Remove(_) => takes(false),
            },
            Command::Update(args) => match &args.command {
                None | Some(UpdateCommand::Checks { .. }) => takes(false),
            },
            Command::Sync(command) => match command {
                SyncCommand::Connect { .. }
                | SyncCommand::Status
                | SyncCommand::Disconnect { .. }
                | SyncCommand::Now => takes(false),
            },
            Command::Machine(command) => match command {
                MachineCommand::Add { .. } => takes(false),
            },
            Command::Harness(command) => match command {
                HarnessCommand::Add { .. } | HarnessCommand::List => takes(false),
            },
        }
    }
}

#[derive(Debug, Clone, Args)]
pub struct InitArgs {
    /// Start with no workflows or instructions.
    #[arg(long, conflicts_with = "from")]
    pub empty: bool,
    /// Copy the workflows and workspace instructions of this workspace.
    #[arg(long, value_name = "WORKSPACE")]
    pub from: Option<String>,
    /// The new workspace's name.
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum WorkspaceCommand {
    /// List every workspace.
    List {
        /// Also list every other machine's workspaces, from their read-only
        /// copies here, each with its machine.
        #[arg(long)]
        all_machines: bool,
    },
    /// Show the current workspace.
    Show,
    /// Delete a workspace and everything in it, for good. Only a person can,
    /// at a terminal, by typing its name; an agent is refused and asks the
    /// user. It makes no backup and can't be undone.
    Delete {
        /// The workspace's name.
        name: String,
    },
    /// Link this checkout's workspace to another machine's, so every
    /// machine shows them as one project. Each machine goes on writing only
    /// its own entries and sessions, and reads the others' beside them,
    /// marked with their machine. A checkout with no workspace here gets
    /// one first. Linking on one machine is enough for all.
    Link {
        /// The workspace's name, as `orcnotes workspace list --all-machines`
        /// lists it.
        name: String,
        /// The machine whose workspace it is, by name, when several
        /// machines' copies hold a workspace of that name; the global
        /// `--machine`.
        #[arg(skip)]
        machine: Option<String>,
        /// Why the two are one project, kept with the link.
        #[arg(long)]
        reason: String,
        /// The user's words that asked for it, needed when both sides hold
        /// work or their Git remotes differ.
        #[arg(long, value_name = "TEXT")]
        user_said: Option<String>,
    },
    /// Take this checkout's workspace out of the project it was linked
    /// into. Every machine keeps its own entries and sessions, and shows
    /// them apart again.
    Unlink {
        /// Why it's unlinked, kept with the change.
        #[arg(long)]
        reason: String,
    },
    /// Rename the workspace, a session write. Its former name is then
    /// refused with WORKSPACE_RENAMED, naming the new one, and stays
    /// reserved for it on this machine.
    Rename {
        /// The new name: lowercase letters and digits joined by single
        /// hyphens, at most 63 characters.
        new_name: String,
        /// Why it is renamed, kept with the rename; at most 2,000
        /// characters.
        #[arg(long)]
        reason: String,
    },
    /// Set or clear the workspace's idle-after rule and its tracking
    /// thresholds, a session write. Changing a threshold needs the user's
    /// words that asked for it, given with --user-said.
    #[command(
        override_usage = "orcnotes workspace set [--idle-after <DURATION> | --clear-idle-after] \
        [--drift-after <N> | --clear-drift-after] [--friction-after <N> | --clear-friction-after] \
        [--checkpoint-every <N> | --clear-checkpoint-every] \
        [--checkpoint-min-interval <DURATION> | --clear-checkpoint-min-interval] \
        [--context-check-every <N> | --clear-context-check-every] \
        [--context-check-after <DURATION> | --clear-context-check-after] \
        [--deadline-warning <DURATION> | --clear-deadline-warning] \
        [--user-said <TEXT>, required with any threshold flag]"
    )]
    #[command(group(
        clap::ArgGroup::new("setting")
            .required(true)
            .multiple(true)
            .args([
                "idle_after",
                "clear_idle_after",
                "drift_after",
                "clear_drift_after",
                "friction_after",
                "clear_friction_after",
                "checkpoint_every",
                "clear_checkpoint_every",
                "checkpoint_min_interval",
                "clear_checkpoint_min_interval",
                "context_check_every",
                "clear_context_check_every",
                "context_check_after",
                "clear_context_check_after",
                "deadline_warning",
                "clear_deadline_warning",
            ])
    ))]
    #[command(group(
        clap::ArgGroup::new("threshold")
            .multiple(true)
            .requires("user_said")
            .args([
                "drift_after",
                "clear_drift_after",
                "friction_after",
                "clear_friction_after",
                "checkpoint_every",
                "clear_checkpoint_every",
                "checkpoint_min_interval",
                "clear_checkpoint_min_interval",
                "context_check_every",
                "clear_context_check_every",
                "context_check_after",
                "clear_context_check_after",
                "deadline_warning",
                "clear_deadline_warning",
            ])
    ))]
    Set {
        /// Its sessions' staleness rule: a session idle longer than
        /// this, such as 3d, is stale, and holds starting and resuming
        /// sessions until it is closed or kept.
        #[arg(long, value_name = "DURATION", conflicts_with = "clear_idle_after")]
        idle_after: Option<String>,
        /// Clear the idle-after rule, back to the default, 14d.
        #[arg(long)]
        clear_idle_after: bool,
        /// How many log lines may name an entry after its next step last
        /// changed before it is drifting (default 3).
        #[arg(
            long,
            value_name = "N",
            allow_negative_numbers = true,
            conflicts_with = "clear_drift_after"
        )]
        drift_after: Option<String>,
        /// Return drift after to its default.
        #[arg(long)]
        clear_drift_after: bool,
        /// How many occurrences make a friction key pending (default 3).
        #[arg(
            long,
            value_name = "N",
            allow_negative_numbers = true,
            conflicts_with = "clear_friction_after"
        )]
        friction_after: Option<String>,
        /// Return friction after to its default.
        #[arg(long)]
        clear_friction_after: bool,
        /// How many session writes after a checkpoint opened make the next
        /// one due (default 10).
        #[arg(
            long,
            value_name = "N",
            allow_negative_numbers = true,
            conflicts_with = "clear_checkpoint_every"
        )]
        checkpoint_every: Option<String>,
        /// Return checkpoint every to its default.
        #[arg(long)]
        clear_checkpoint_every: bool,
        /// How long after a checkpoint is settled before the next can open,
        /// such as 20m (default 20m).
        #[arg(
            long,
            value_name = "DURATION",
            allow_negative_numbers = true,
            conflicts_with = "clear_checkpoint_min_interval"
        )]
        checkpoint_min_interval: Option<String>,
        /// Return the checkpoint minimum interval to its default.
        #[arg(long)]
        clear_checkpoint_min_interval: bool,
        /// How many session writes since a session's latest start, resume,
        /// reopen, or context check hold its writes until `session check`
        /// is answered or the session is resumed (default 25).
        #[arg(
            long,
            value_name = "N",
            allow_negative_numbers = true,
            conflicts_with = "clear_context_check_every"
        )]
        context_check_every: Option<String>,
        /// Return context check every to its default.
        #[arg(long)]
        clear_context_check_every: bool,
        /// How much active time since a session's latest start, resume,
        /// reopen, or context check holds its writes until `session check`
        /// is answered or the session is resumed, such as 1h (default 60m).
        /// Active time counts each wait between two writes as at most 5
        /// minutes.
        #[arg(
            long,
            value_name = "DURATION",
            allow_negative_numbers = true,
            conflicts_with = "clear_context_check_after"
        )]
        context_check_after: Option<String>,
        /// Return context check after to its default.
        #[arg(long)]
        clear_context_check_after: bool,
        /// How long before an entry's deadline it is near, so checkpoints
        /// raise deadline_near and `session resume` lists it, such as 1d
        /// (default 2d).
        #[arg(
            long,
            value_name = "DURATION",
            allow_negative_numbers = true,
            conflicts_with = "clear_deadline_warning"
        )]
        deadline_warning: Option<String>,
        /// Return the deadline warning to its default.
        #[arg(long)]
        clear_deadline_warning: bool,
        /// The user's words that asked for the threshold change, recorded
        /// with it. Required with every threshold flag.
        #[arg(long, value_name = "TEXT", requires = "threshold")]
        user_said: Option<String>,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum SessionCommand {
    /// Start a session in the harness its orchestrator runs in.
    Start {
        name: String,
        /// The harness: claude-code, codex, antigravity, grok-build, t3-code,
        /// or a registered one.
        #[arg(long)]
        harness: String,
    },
    /// Resume a session: its unfinished entries, those waiting on the human,
    /// fog, recent log lines, recent versions, and recent session events.
    Resume {
        name: String,
        /// Record that the session now runs in this harness.
        #[arg(long)]
        harness: Option<String>,
    },
    /// Show a session as `session resume` does, without resuming it: it
    /// records nothing and makes no instruction pending.
    Show { name: String },
    /// List open sessions.
    List {
        /// Include closed sessions.
        #[arg(long)]
        all: bool,
    },
    /// Close a session that holds no unfinished entries or fog items, once
    /// its pending and close instructions are acknowledged.
    Close { name: String },
    /// Reopen a closed session.
    Reopen {
        name: String,
        /// Why it reopens, kept on its events.
        #[arg(long)]
        reason: String,
    },
    /// Delete a closed session, hiding it and its entries. It can be restored
    /// for 14 days, then it's removed for good. Only the user decides that:
    /// ask them first.
    Delete {
        name: String,
        /// Why it is deleted, kept on its events.
        #[arg(long)]
        reason: String,
        /// The user's words that asked for it, kept with the reason.
        #[arg(long, value_name = "WORDS")]
        user_said: Option<String>,
    },
    /// Restore a deleted session.
    Restore {
        name: String,
        /// Pick, by its deletion time, one of several deleted sessions of
        /// this name.
        #[arg(long)]
        deleted_at: Option<String>,
        /// Why it is restored, kept on its events.
        #[arg(long)]
        reason: String,
    },
    /// Keep stale sessions on purpose: all of them or, when any can't be
    /// kept, none. An open one's idle time starts again; a closed one isn't
    /// stale again unless it's reopened.
    Keep {
        #[arg(required = true, value_name = "NAME")]
        names: Vec<String>,
        /// Why they are kept.
        #[arg(long)]
        reason: String,
    },
    /// Show the session named by --session and a five-word cue for each
    /// standing instruction, to check they are in your context; answer with
    /// --have-all, --missing, or --reload to clear its context check. It is
    /// held by no hold and counts as no write.
    #[command(group(
        clap::ArgGroup::new("answer")
            .multiple(false)
            .args(["have_all", "missing", "reload"])
    ))]
    Check {
        /// Every instruction listed is in your context, in full. It needs
        /// --last-words for each instruction the check names.
        #[arg(long)]
        have_all: bool,
        /// With --have-all: the last five words of an instruction the check
        /// names, as --last-words '<id>=<words>', once for each. Only letters
        /// and digits are compared, in any case. Keep the single quotes:
        /// inside double quotes a shell runs what is in backticks and expands
        /// `$`. Leave an apostrophe out, which would end them.
        #[arg(long, value_name = proof::VALUE_NAME, requires = "have_all", conflicts_with_all = ["missing", "reload"])]
        last_words: Vec<String>,
        /// These instructions aren't in your context: print them in full,
        /// then clear the check. Comma-separated IDs, such as i4,i21.
        #[arg(long, value_name = "IDS", value_delimiter = ',')]
        missing: Vec<String>,
        /// Print every instruction in full, then clear the check.
        #[arg(long)]
        reload: bool,
    },
}

#[derive(Debug, Clone, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct InstructionsArgs {
    /// Print the instructions for this harness when no session is named.
    #[arg(long)]
    pub harness: Option<String>,
    #[command(subcommand)]
    pub command: Option<InstructionsCommand>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum InstructionsCommand {
    /// Add an instruction. On a connected machine, global and harness
    /// instructions apply on every machine; `--machine <name>` scopes one to
    /// one machine: `--layer machine --machine <name>` for every session
    /// there, or `--layer harness --harness <harness> --machine <name>` for
    /// one harness there.
    Add {
        text: String,
        /// global, harness, machine, or workspace.
        #[arg(long, value_parser = parse_layer)]
        layer: Layer,
        /// The harness, for the harness layer.
        #[arg(long)]
        harness: Option<String>,
        /// start, close, every:<N>, or every:<N>/<duration> (such as every:10/30m).
        #[arg(long, value_parser = parse_cadence)]
        cadence: Cadence,
        /// The one machine it applies on, from the global `--machine`
        /// (sync-service FR-032).
        #[arg(skip)]
        machine: Option<String>,
    },
    /// Change an instruction's text or cadence, or with `--machine <name>`
    /// keep a global or harness one to one machine, and with
    /// `--any-machine` let it apply on every machine again.
    Edit {
        id: String,
        #[arg(long)]
        text: Option<String>,
        #[arg(long, value_parser = parse_cadence)]
        cadence: Option<Cadence>,
        /// The one machine it applies on from now, from the global
        /// `--machine` (sync-service FR-032).
        #[arg(skip)]
        machine: Option<String>,
        /// Apply it on every machine again.
        #[arg(long)]
        any_machine: bool,
    },
    /// Remove an instruction, keeping it in history: it is never due again.
    Remove {
        id: String,
        /// Why it is removed, kept on the instruction and its events.
        #[arg(long)]
        reason: String,
    },
    /// List instructions.
    List {
        #[arg(long, value_parser = parse_layer)]
        layer: Option<Layer>,
        #[arg(long)]
        harness: Option<String>,
        /// List only removed instructions, with their reasons.
        #[arg(long)]
        removed: bool,
        /// Also list every other machine's global, harness, and machine
        /// instructions, from their read-only copies here, each with its machine.
        #[arg(long)]
        all_machines: bool,
    },
    /// Acknowledge instructions pending in the acting session, once you
    /// have done what each says.
    Ack {
        /// Each instruction to acknowledge; if any isn't pending, none is.
        #[arg(id = "id", value_name = "ID", required = true)]
        ids: Vec<String>,
        /// What you did, kept with each acknowledgement.
        #[arg(long)]
        note: Option<String>,
    },
    /// List the instructions pending in the session, which hold its writes,
    /// or, for close instructions, its close, until acknowledged.
    Pending,
}

#[derive(Debug, Clone, Subcommand)]
pub enum WorkflowCommand {
    /// List workflows.
    List,
    /// Show a workflow's statuses and transitions.
    Show { workflow: String },
    /// Create an empty workflow.
    Create { name: String },
    /// Rename a workflow.
    Rename { workflow: String, new_name: String },
    /// Delete a workflow, moving its entries.
    #[command(mut_arg("reason", |arg| arg.requires("move_to")))]
    Delete {
        workflow: String,
        /// Where its entries move, as <workflow>:<status>; needs --reason.
        #[arg(long, value_name = "WORKFLOW:STATUS", requires = "reason")]
        move_to: Option<String>,
        #[command(flatten)]
        change: EntryChangeArgs,
    },
    /// Change a workflow's statuses.
    #[command(subcommand)]
    Status(StatusCommand),
    /// Change a workflow's transitions.
    #[command(subcommand)]
    Transition(TransitionCommand),
    /// Move every entry in one status to a status of another workflow.
    #[command(mut_arg("reason", |arg| arg.required(true)))]
    MoveEntries {
        /// <workflow>:<status>
        #[arg(long, value_name = "WORKFLOW:STATUS")]
        from: String,
        /// <workflow>:<status>
        #[arg(long, value_name = "WORKFLOW:STATUS")]
        to: String,
        #[command(flatten)]
        change: EntryChangeArgs,
    },
}

/// What a workflow change that moves entries takes beside the change
/// itself. Each command that flattens it says when `--reason` is required.
#[derive(Debug, Clone, Args)]
pub struct EntryChangeArgs {
    /// A JSON file mapping each entry the change puts into a status that
    /// needs the human to its human note, such as {"e12": "..."}, or `-` for
    /// standard input. `orcnotes entry human-note --template` prints a note
    /// to fill in.
    #[arg(long, value_name = "PATH")]
    pub human_notes: Option<String>,
    /// Why the entries move, kept on the workflow change and on each moved
    /// entry's version.
    #[arg(long)]
    pub reason: Option<String>,
}

/// What a workflow change that regroups or marks entries, but moves none,
/// takes beside the change itself.
#[derive(Debug, Clone, Args)]
pub struct HumanNotesArgs {
    /// A JSON file mapping each entry the change puts into a status that
    /// needs the human to its human note, such as {"e12": "..."}, or `-` for
    /// standard input. `orcnotes entry human-note --template` prints a note
    /// to fill in.
    #[arg(long, value_name = "PATH")]
    pub human_notes: Option<String>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum StatusCommand {
    /// Add a status.
    Add {
        workflow: String,
        status: String,
        /// todo, in_progress, waiting, or done.
        #[arg(long, value_parser = parse_group)]
        group: StatusGroup,
        /// Mark it as needing the human.
        #[arg(long)]
        needs_human: bool,
        /// Require a reason to move an entry into it.
        #[arg(long)]
        requires_reason: bool,
        /// Its staleness rule: an entry left in it longer than this, such as
        /// 1d, is overdue. Not for a done-group status.
        #[arg(long, value_name = "DURATION")]
        check_within: Option<String>,
        /// Place it right after this status.
        #[arg(long)]
        after: Option<String>,
    },
    /// Rename a status.
    Rename {
        workflow: String,
        status: String,
        new_name: String,
    },
    /// Regroup, mark, or reorder a status.
    Set {
        workflow: String,
        status: String,
        #[arg(long, value_parser = parse_group)]
        group: Option<StatusGroup>,
        #[arg(long, conflicts_with = "not_needs_human")]
        needs_human: bool,
        #[arg(long)]
        not_needs_human: bool,
        /// Require a reason to move an entry into it.
        #[arg(long, conflicts_with = "not_requires_reason")]
        requires_reason: bool,
        /// Stop requiring a reason to move an entry into it.
        #[arg(long)]
        not_requires_reason: bool,
        /// Its staleness rule: an entry left in it longer than this, such as
        /// 1d, is overdue. Not for a done-group status.
        #[arg(long, value_name = "DURATION", conflicts_with = "clear_check_within")]
        check_within: Option<String>,
        /// Clear its staleness rule, as a regroup into the done group must.
        #[arg(long)]
        clear_check_within: bool,
        /// Its new 1-based position.
        #[arg(long)]
        position: Option<usize>,
        #[command(flatten)]
        change: HumanNotesArgs,
    },
    /// Merge a status into another, moving its entries.
    #[command(mut_arg("reason", |arg| arg.required(true)))]
    Merge {
        workflow: String,
        status: String,
        #[arg(long)]
        into: String,
        #[command(flatten)]
        change: EntryChangeArgs,
    },
    /// Remove a status, moving its entries.
    #[command(mut_arg("reason", |arg| arg.requires("move_to")))]
    Remove {
        workflow: String,
        status: String,
        /// Where its entries move; needs --reason.
        #[arg(long, requires = "reason")]
        move_to: Option<String>,
        #[command(flatten)]
        change: EntryChangeArgs,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum TransitionCommand {
    /// Add a transition.
    Add {
        workflow: String,
        /// A status, or `any` for every status.
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        /// Require a reason to move an entry along it.
        #[arg(long)]
        requires_reason: bool,
    },
    /// Mark or unmark a transition as requiring a reason.
    #[command(group(clap::ArgGroup::new("reason_mark").required(true).args(["requires_reason", "not_requires_reason"])))]
    Set {
        workflow: String,
        /// A status, or `any` for the transition from every status.
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        /// Require a reason to move an entry along it.
        #[arg(long)]
        requires_reason: bool,
        /// Stop requiring a reason to move an entry along it.
        #[arg(long)]
        not_requires_reason: bool,
    },
    /// Remove a transition.
    Remove {
        workflow: String,
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
    },
}

#[derive(Debug, Clone, Args)]
pub struct BodyArgs {
    /// The Markdown body.
    #[arg(long, conflicts_with = "body_file")]
    pub body: Option<String>,
    /// Read the body from a file, or `-` for standard input.
    #[arg(long, value_name = "PATH")]
    pub body_file: Option<String>,
}

/// The flags that write an entry's human note in the same command.
#[derive(Debug, Clone, Args)]
pub struct HumanNoteFlags {
    /// The entry's human note: Markdown for a person with the six headings
    /// `orcnotes entry human-note --template` prints, written in the same
    /// command. Prefer --human-note-file for anything longer than a
    /// sentence.
    #[arg(long, conflicts_with = "human_note_file")]
    pub human_note: Option<String>,
    /// Read the human note from a file, or `-` for standard input.
    /// `orcnotes entry human-note --template` prints one to fill in.
    #[arg(long, value_name = "PATH")]
    pub human_note_file: Option<String>,
}

/// The flags that give an entry's next step where a command requires one.
#[derive(Debug, Clone, Args)]
pub struct RequiredNextStep {
    /// The entry's next step: one line of up to 200 characters saying what
    /// moves it on.
    #[arg(long)]
    pub next_step: String,
    /// Who takes the next step: agent, subagent, or human.
    #[arg(long, value_name = "OWNER")]
    pub next_by: String,
    /// The machine the next step runs on: a connected machine, or one
    /// `orcnotes machine add` named.
    #[arg(long, value_name = "MACHINE")]
    pub runs_on: Option<String>,
}

/// The flags that give an entry's next step, together or not at all.
#[derive(Debug, Clone, Args)]
pub struct NextStepFlags {
    /// The entry's next step: one line of up to 200 characters saying what
    /// moves it on. Required when the entry lands in an unfinished status;
    /// refused when it lands in a done-group status.
    #[arg(long, requires = "next_by")]
    pub next_step: Option<String>,
    /// Who takes the next step: agent, subagent, or human.
    #[arg(long, value_name = "OWNER", requires = "next_step")]
    pub next_by: Option<String>,
    /// The machine the next step runs on: a connected machine, or one
    /// `orcnotes machine add` named.
    #[arg(long, value_name = "MACHINE", requires = "next_step")]
    pub runs_on: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct ListArgs {
    #[arg(long)]
    pub workflow: Option<String>,
    #[arg(long)]
    pub status: Option<String>,
    /// todo, in_progress, waiting, or done.
    #[arg(long, value_parser = parse_group)]
    pub group: Option<StatusGroup>,
    /// Only entries whose status needs the human.
    #[arg(long)]
    pub needs_human: bool,
    /// Only entries part of this entry.
    #[arg(long)]
    pub parent: Option<String>,
    /// Only entries whose title, body, next step, checklist items, or a log
    /// line naming them contains this text, ignoring case; `#<n>` also
    /// matches the number standing alone.
    #[arg(long)]
    pub text: Option<String>,
    /// Include done entries.
    #[arg(long)]
    pub all: bool,
    /// Only deleted entries.
    #[arg(long)]
    pub deleted: bool,
}

/// What `entry list` takes: the shared list filters, `--overdue`, and
/// `--finished-for`.
#[derive(Debug, Clone, Args)]
pub struct EntryListArgs {
    #[command(flatten)]
    pub filter: ListArgs,
    /// Only overdue entries: unfinished ones left in a status longer than
    /// its check-within rule, most overdue first.
    #[arg(long, conflicts_with = "deleted")]
    pub overdue: bool,
    /// Only entries that finished at least this long ago, such as `7d`.
    #[arg(long, value_name = "DURATION", conflicts_with_all = ["overdue", "deleted"])]
    pub finished_for: Option<String>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum EntryCommand {
    /// Add an entry in the acting session.
    Add {
        title: String,
        #[arg(long)]
        workflow: String,
        /// Where it starts: any status not in the done group.
        #[arg(long)]
        status: String,
        #[command(flatten)]
        body: BodyArgs,
        #[command(flatten)]
        human_note: HumanNoteFlags,
        #[command(flatten)]
        next_step: RequiredNextStep,
        #[arg(long, value_name = "ENTRY")]
        part_of: Option<String>,
        #[arg(long, value_name = "ENTRY")]
        blocked_by: Vec<String>,
        #[arg(long, value_name = "ENTRY")]
        related_to: Vec<String>,
        /// When the real world needs it by, apart from its revisit time: a
        /// duration from now (`3d`), a time (`2026-12-05T09:00:00Z`), or a
        /// date (`2026-12-05`, 00:00 UTC).
        #[arg(long, value_name = "WHEN")]
        deadline: Option<String>,
    },
    /// Show an entry, or one of its versions.
    Show {
        entry: String,
        #[arg(long)]
        version: Option<i64>,
    },
    /// List entries: unfinished ones by default.
    List(EntryListArgs),
    /// Change an entry's title or body.
    Edit {
        entry: String,
        #[arg(long)]
        title: Option<String>,
        #[command(flatten)]
        body: BodyArgs,
        /// Append text to the body.
        #[arg(long)]
        append: Option<String>,
        /// Empty the body.
        #[arg(long, conflicts_with_all = ["body", "body_file", "append"])]
        clear_body: bool,
        #[command(flatten)]
        human_note: HumanNoteFlags,
        #[command(flatten)]
        next_step: NextStepFlags,
        /// Keep the human note as it is while --append adds to the body of an
        /// entry in a status that needs the human, recorded on the version;
        /// only with --append, not with another body or note flag.
        #[arg(long)]
        human_note_unchanged: bool,
    },
    /// Say that entries of a linked project are duplicates of another, so
    /// every machine's lists show only the one that's kept. Nothing in the
    /// entries changes. A duplicate that changes afterwards shows again.
    Merge {
        /// The duplicates, by ID, or by reference for another machine's.
        #[arg(required = true, value_name = "ENTRY")]
        entries: Vec<String>,
        /// The entry that's kept, this machine's or another's.
        #[arg(long, value_name = "ENTRY")]
        into: String,
        /// Why they're the same, kept with the merge.
        #[arg(long)]
        reason: String,
    },
    /// Take back a merge this machine made, so the entries show on their own
    /// again.
    Unmerge {
        #[arg(required = true, value_name = "ENTRY")]
        entries: Vec<String>,
        /// Why it's taken back, kept with the merge.
        #[arg(long)]
        reason: String,
    },
    /// Bring another machine's entries of a linked project into the acting
    /// session, as entries of this machine that carry them on: their title,
    /// body, status, next step, checklist, human note, deadline, and the
    /// links between them. The originals are merged into them.
    Adopt {
        /// The entries, by reference, or by an ID only one machine has.
        #[arg(required = true, value_name = "ENTRY")]
        entries: Vec<String>,
        /// Why they're carried on here, kept in their history.
        #[arg(long)]
        reason: String,
        /// The workflow for an entry whose own workflow or status this
        /// machine's workspace doesn't have.
        #[arg(long, requires = "status")]
        workflow: Option<String>,
        /// The status for such an entry.
        #[arg(long, requires = "workflow")]
        status: Option<String>,
        /// What the entries are made with, once read, or replayed.
        #[arg(skip)]
        adopting: Vec<orcnotes_core::adopt::Adopting>,
    },
    /// Move an entry to another status.
    Status {
        entry: String,
        status: String,
        /// Why it moves, kept in its history, and as its park reason with
        /// --revisit or --wake-on; required then, and when the status or the
        /// transition requires a reason.
        #[arg(long)]
        reason: Option<String>,
        #[command(flatten)]
        human_note: HumanNoteFlags,
        #[command(flatten)]
        next_step: NextStepFlags,
        /// Park the entry until then: a duration from now (`3d`), a time
        /// (`2026-12-05T09:00:00Z`), or a date (`2026-12-05`, 00:00 UTC). Until
        /// then it isn't overdue and its next step isn't questioned.
        #[arg(long, value_name = "WHEN")]
        revisit: Option<String>,
        /// Park the entry until another entry finishes or is deleted; with
        /// --revisit, until whichever comes first. Adds the "blocked by" link
        /// to it when the entry doesn't have one.
        #[arg(long, value_name = "ENTRY")]
        wake_on: Option<String>,
    },
    /// List the statuses an entry can move to.
    Transitions { entry: String },
    /// Move an entry to another workflow.
    Workflow {
        entry: String,
        workflow: String,
        /// Where it lands: any status not in the done group.
        #[arg(long)]
        status: String,
        /// Why it moves, kept in its history; required to reopen a finished
        /// entry.
        #[arg(long)]
        reason: Option<String>,
        #[command(flatten)]
        human_note: HumanNoteFlags,
        #[command(flatten)]
        next_step: NextStepFlags,
    },
    /// Move an entry, and its fog, to another session: one of the acting
    /// session's entries to any open session, or another session's entry to
    /// the acting session, taking it over.
    Move {
        entry: String,
        #[arg(long, value_name = "SESSION")]
        to_session: String,
        /// Why the entry moves, kept on its version.
        #[arg(long)]
        reason: String,
    },
    /// Change an unfinished entry's next step and who takes it, which also
    /// restarts its status's check-within clock; or, with --still-current
    /// and --note, confirm they are still right, which restarts its drift
    /// count too.
    Next {
        entry: String,
        /// The entry's next step: one line of up to 200 characters saying
        /// what moves it on.
        #[arg(long, required_unless_present = "still_current")]
        next_step: Option<String>,
        /// Who takes the next step: agent, subagent, or human.
        #[arg(long, value_name = "OWNER", required_unless_present = "still_current")]
        next_by: Option<String>,
        /// The machine the next step runs on: a connected machine, or one
        /// `orcnotes machine add` named.
        #[arg(long, value_name = "MACHINE", requires = "next_step")]
        runs_on: Option<String>,
        /// Park the entry until then: a duration from now (`3d`), a time
        /// (`2026-12-05T09:00:00Z`), or a date (`2026-12-05`, 00:00 UTC). Until
        /// then it isn't overdue and its next step isn't questioned.
        #[arg(long, value_name = "WHEN")]
        revisit: Option<String>,
        /// Confirm the next step and its owner are still right, leaving them
        /// as they are: restarts the entry's drift count and staleness clock.
        /// Needs --note; not with --next-step, --next-by, --revisit,
        /// --wake-on, or --reason.
        #[arg(
            long,
            requires = "note",
            conflicts_with_all = ["next_step", "next_by", "revisit", "wake_on", "reason"]
        )]
        still_current: bool,
        /// Why the next step is still right, kept as the version's reason;
        /// only with --still-current. (Without it --next-step and --next-by
        /// are required, so the conflicts refuse --note alone too.)
        #[arg(
            long,
            conflicts_with_all = ["next_step", "next_by", "runs_on", "revisit", "wake_on", "reason"]
        )]
        note: Option<String>,
        /// Park the entry until another entry finishes or is deleted; with
        /// --revisit, until whichever comes first. Adds the "blocked by" link
        /// to it when the entry doesn't have one.
        #[arg(long, value_name = "ENTRY")]
        wake_on: Option<String>,
        /// Why the entry is parked, kept as its park reason; required with
        /// --revisit or --wake-on.
        #[arg(long)]
        reason: Option<String>,
    },
    /// Keep an unfinished entry fresh: write a version with a note on where
    /// it stands, which restarts its status's check-within clock.
    Touch {
        entry: String,
        /// Where the entry stands, kept as the version's reason.
        #[arg(long)]
        note: String,
        /// Park the entry until then: a duration from now (`3d`), a time
        /// (`2026-12-05T09:00:00Z`), or a date (`2026-12-05`, 00:00 UTC). Until
        /// then it isn't overdue and its next step isn't questioned.
        #[arg(long, value_name = "WHEN")]
        revisit: Option<String>,
        /// Park the entry until another entry finishes or is deleted; with
        /// --revisit, until whichever comes first. Adds the "blocked by" link
        /// to it when the entry doesn't have one.
        #[arg(long, value_name = "ENTRY")]
        wake_on: Option<String>,
    },
    /// List an entry's versions.
    History { entry: String },
    /// Compare two versions of an entry.
    Diff {
        entry: String,
        from: i64,
        to: Option<i64>,
    },
    /// Delete one or more finished entries, all or none. Each can be restored
    /// for 14 days, then it's removed for good with its history.
    Delete {
        #[arg(value_name = "ENTRY", required = true)]
        entries: Vec<String>,
        /// Why they are deleted, kept in each one's history.
        #[arg(long)]
        reason: String,
    },
    /// Keep the session's old finished entries when Orc Notes holds its
    /// writes over them, with why: the reason goes to the session's log.
    KeepFinished {
        /// Why they are kept.
        #[arg(long)]
        reason: String,
    },
    /// Restore a deleted entry.
    Restore {
        entry: String,
        /// Why it is restored, kept in its history.
        #[arg(long, required = true)]
        reason: String,
        #[command(flatten)]
        human_note: HumanNoteFlags,
        #[command(flatten)]
        next_step: NextStepFlags,
    },
    /// Reopen a finished entry: move it along its workflow's transition from
    /// its done-group status to its first unfinished status, with a reason.
    Reopen {
        entry: String,
        /// Why it is reopened, kept in its history.
        #[arg(long, required = true)]
        reason: String,
        #[command(flatten)]
        human_note: HumanNoteFlags,
        #[command(flatten)]
        next_step: RequiredNextStep,
    },
    /// Show an entry's human note, or set it.
    HumanNote(HumanNoteArgs),
    /// Add, tick, or waive the items of an entry's checklist: what must be
    /// done, such as a plan's checks, before it can finish.
    #[command(subcommand)]
    Checklist(ChecklistCommand),
    /// Set, move, or clear an unfinished entry's deadline: when the real
    /// world needs it, apart from its revisit time.
    #[command(subcommand)]
    Deadline(DeadlineCommand),
    /// Link an entry to another.
    Link(LinkArgs),
    /// Remove a link.
    Unlink(UnlinkArgs),
}

#[derive(Debug, Clone, Args)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
pub struct HumanNoteArgs {
    /// The entry whose human note to show.
    #[arg(required_unless_present = "template")]
    pub entry: Option<String>,
    /// Show the note as of this version.
    #[arg(long)]
    pub version: Option<i64>,
    /// Print the note to fill in instead: its six headings, each with a
    /// comment saying what goes under it. It needs no entry, session, or
    /// workspace, and no other argument goes with it.
    #[arg(long, conflicts_with_all = ["entry", "version"])]
    pub template: bool,
    #[command(subcommand)]
    pub command: Option<HumanNoteCommand>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum HumanNoteCommand {
    /// Set an entry's human note: Markdown for a person, with the six
    /// headings `orcnotes entry human-note --template` prints.
    #[command(group(clap::ArgGroup::new("note").required(true).args(["text", "file"])))]
    Set {
        entry: String,
        /// The note.
        #[arg(long)]
        text: Option<String>,
        /// Read the note from a file, or `-` for standard input.
        #[arg(long, value_name = "PATH")]
        file: Option<String>,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum DeadlineCommand {
    /// Set or move an unfinished entry's deadline.
    Set {
        entry: String,
        /// When: a duration from now (`3d`), a time
        /// (`2026-12-05T09:00:00Z`), or a date (`2026-12-05`, 00:00 UTC).
        when: String,
        /// Why it moves, kept in its history; required to move a deadline
        /// the entry already has.
        #[arg(long)]
        reason: Option<String>,
    },
    /// Clear an unfinished entry's deadline.
    Clear {
        entry: String,
        /// Why, kept in its history.
        #[arg(long)]
        reason: String,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum ChecklistCommand {
    /// Add items to an entry's checklist, one per argument, or one per
    /// non-blank line of a file.
    #[command(group(clap::ArgGroup::new("items").required(true).args(["texts", "from_file"])))]
    Add {
        entry: String,
        /// The items, in order.
        texts: Vec<String>,
        /// Read the items from a file, one per non-blank line, or `-` for
        /// standard input.
        #[arg(long, value_name = "PATH")]
        from_file: Option<String>,
    },
    /// Tick an open checklist item with what you ran or saw.
    Tick {
        entry: String,
        /// The item's number, as `entry show` lists it.
        item: i64,
        /// What you ran or saw that shows it's done, kept on the item and as
        /// the version's reason.
        #[arg(long)]
        evidence: String,
    },
    /// Waive open checklist items with one reason.
    Waive {
        entry: String,
        /// The items' numbers.
        #[arg(required = true)]
        items: Vec<i64>,
        /// Why they don't need doing, kept on each item and as the version's
        /// reason.
        #[arg(long)]
        reason: String,
    },
}

#[derive(Debug, Clone, Args)]
#[group(required = true, multiple = false)]
pub struct LinkTarget {
    #[arg(long, value_name = "ENTRY")]
    pub part_of: Option<String>,
    #[arg(long, value_name = "ENTRY")]
    pub blocked_by: Option<String>,
    #[arg(long, value_name = "ENTRY")]
    pub related_to: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct LinkArgs {
    pub entry: String,
    #[command(flatten)]
    pub target: LinkTarget,
    /// Replace the entry's parent with the --part-of entry.
    #[arg(
        long,
        requires_all = ["reason", "part_of"],
        conflicts_with_all = ["blocked_by", "related_to"]
    )]
    pub replace: bool,
    /// Why the parent is replaced, kept in the entry's history.
    #[arg(long, requires = "replace")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct UnlinkArgs {
    pub entry: String,
    #[command(flatten)]
    pub target: LinkTarget,
    /// Why the link is removed, kept in the history of each entry it changes.
    #[arg(long)]
    pub reason: String,
}

#[derive(Debug, Clone, Subcommand)]
pub enum FogCommand {
    /// Add a fog item at the acting session's top level or on an entry.
    Add {
        title: String,
        #[arg(long)]
        entry: Option<String>,
    },
    /// List fog items: the open ones, then the dismissed ones.
    List {
        #[arg(long)]
        entry: Option<String>,
    },
    /// Retitle a fog item.
    Edit {
        fog: String,
        #[arg(long)]
        title: String,
    },
    /// Turn a fog item into an entry.
    Promote {
        fog: String,
        #[arg(long)]
        workflow: String,
        /// Where the new entry starts: any status not in the done group.
        #[arg(long)]
        status: String,
        #[command(flatten)]
        human_note: HumanNoteFlags,
        #[command(flatten)]
        next_step: RequiredNextStep,
    },
    /// Move a fog item to another session.
    Move {
        fog: String,
        #[arg(long, value_name = "SESSION")]
        to_session: String,
        #[arg(long)]
        entry: Option<String>,
        /// Why it moves, kept in its history.
        #[arg(long)]
        reason: String,
    },
    /// Dismiss a fog item: it stays, marked as dismissed with the reason.
    Dismiss {
        fog: String,
        /// Why it is dismissed, shown wherever it is listed.
        #[arg(long)]
        reason: String,
    },
    /// List a fog item's changes: added, retitled, moved, promoted, dismissed.
    History { fog: String },
}

#[derive(Debug, Clone, Args)]
pub struct MapArgs {
    /// Print this entry's map.
    #[arg(long)]
    pub entry: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct ChangesArgs {
    /// An RFC 3339 time, a duration such as 2h, or a version such as e12@3.
    #[arg(long)]
    pub since: String,
}

/// `orcnotes retro`: with no subcommand, the report of the session named by
/// `--session` (retro-findings FR-050 to FR-052).
#[derive(Debug, Clone, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct RetroArgs {
    /// Report from an RFC 3339 time, a duration such as 2h, or a version such
    /// as e12@3, instead of from the session's latest retro.
    #[arg(long)]
    pub since: Option<String>,
    #[command(subcommand)]
    pub command: Option<RetroCommand>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum RetroCommand {
    /// Record a retro of the acting session covering the window `retro`
    /// reports now, with links to what it produced.
    Record {
        /// What the retro found and what was done about it.
        #[arg(long)]
        summary: String,
        /// An instruction the retro added or changed; repeat for several.
        #[arg(long = "instruction", value_name = "ID")]
        instructions: Vec<String>,
        /// An https:// link to an issue the retro filed; repeat for several.
        #[arg(long = "issue", value_name = "URL")]
        issues: Vec<String>,
        /// An entry of the session the retro added or changed; repeat for
        /// several.
        #[arg(long = "entry", value_name = "ENTRY")]
        entries: Vec<String>,
    },
    /// List the session's retros, newest last.
    List,
}

#[derive(Debug, Clone, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct LogArgs {
    /// Only lines written after an RFC 3339 time, a duration such as 2h, or
    /// a version such as e12@3.
    #[arg(long)]
    pub since: Option<String>,
    /// Only the most recent lines, this many (default 50).
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    pub limit: Option<u32>,
    #[command(subcommand)]
    pub command: Option<LogCommand>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum LogCommand {
    /// Write a line in the acting session's log. A line that defers,
    /// promises, or hands off something creates each follow-up as an entry
    /// in the same command with --follow-up.
    Add {
        text: String,
        /// An entry the line is about; repeat for several.
        #[arg(long, value_name = "ENTRY")]
        entry: Vec<String>,
        #[command(flatten)]
        follow_ups: FollowUpFlags,
        /// A new next step for the one entry the line names, given as
        /// `entry next` gives it, in the same command; the line then doesn't
        /// count toward the entry's drift.
        #[arg(long, value_name = "TEXT", requires = "next_by")]
        next_step: Option<String>,
        /// Who takes that next step: agent, subagent, or human.
        #[arg(long, value_name = "OWNER", requires = "next_step")]
        next_by: Option<String>,
        /// The machine that next step runs on, as `entry next` takes it: a
        /// connected machine, or one `orcnotes machine add` named.
        #[arg(long, value_name = "MACHINE", requires = "next_step")]
        runs_on: Option<String>,
        /// Declares that the line promises nothing, so no checkpoint asks
        /// about it, and lets it through an open checkpoint; not with
        /// --follow-up, which is a promise.
        #[arg(long)]
        no_promise: bool,
    },
}

/// The flags of `log add` that create follow-ups: the n-th `--follow-up`
/// takes the n-th `--follow-up-next` and `--follow-up-by`, and every
/// follow-up starts in `--follow-up-workflow` and `--follow-up-status`
/// (spec FR-018).
#[derive(Debug, Clone, Args)]
pub struct FollowUpFlags {
    /// The title of a follow-up entry the line creates, in the acting
    /// session, related to each entry the line names and with the line's
    /// text as its body; repeat for several.
    #[arg(
        long = "follow-up",
        value_name = "TITLE",
        requires_all = ["follow_up_workflow", "follow_up_status"]
    )]
    pub follow_up: Vec<String>,
    /// The next step of a follow-up, one per --follow-up, in the same order.
    #[arg(long, value_name = "TEXT", requires = "follow_up")]
    pub follow_up_next: Vec<String>,
    /// Who takes a follow-up's next step (agent, subagent, or human), one
    /// per --follow-up, in the same order.
    #[arg(long, value_name = "OWNER", requires = "follow_up")]
    pub follow_up_by: Vec<String>,
    /// The machine each follow-up's next step runs on, paired by order;
    /// give one for every --follow-up or none.
    #[arg(long, value_name = "MACHINE", requires = "follow_up")]
    pub follow_up_runs_on: Vec<String>,
    /// The workflow every follow-up starts in.
    #[arg(long, value_name = "WORKFLOW", requires = "follow_up")]
    pub follow_up_workflow: Option<String>,
    /// The unfinished status every follow-up starts in.
    #[arg(long, value_name = "STATUS", requires = "follow_up")]
    pub follow_up_status: Option<String>,
}

impl FollowUpFlags {
    /// Why the counts of `--follow-up`, `--follow-up-next`, and
    /// `--follow-up-by` can't be paired by order, or `None` when they can.
    pub fn count_mismatch(&self) -> Option<String> {
        let counts = [
            self.follow_up.len(),
            self.follow_up_next.len(),
            self.follow_up_by.len(),
        ];
        let runs_on = self.follow_up_runs_on.len();
        if counts.iter().all(|count| *count == counts[0]) && (runs_on == 0 || runs_on == counts[0])
        {
            return None;
        }
        if counts.iter().all(|count| *count == counts[0]) {
            return Some(format!(
                "each --follow-up-runs-on pairs with a --follow-up by order, so give one for every --follow-up or none, but got {} --follow-up and {runs_on} --follow-up-runs-on",
                counts[0]
            ));
        }
        Some(format!(
            "each --follow-up takes its own --follow-up-next and --follow-up-by, paired by order, but got {} --follow-up, {} --follow-up-next, and {} --follow-up-by",
            counts[0], counts[1], counts[2]
        ))
    }
}

#[derive(Debug, Clone, Subcommand)]
pub enum FrictionCommand {
    /// Record one occurrence of friction, a session write. Its key names the
    /// cause, such as shell:quote-in-log-text, so repeats count together; the
    /// occurrence that brings it to the workspace's friction after makes it
    /// pending in the acting session.
    Add {
        /// error, slow-command, ignored-warning, shell, process-gap, or
        /// tool-gap.
        kind: String,
        /// The stable key: lowercase letters, digits, '-', '.', ':', and
        /// '/', starting with a letter or digit, at most 120 characters.
        #[arg(long)]
        key: String,
        /// What happened this time.
        #[arg(long)]
        note: Option<String>,
    },
    /// Settle a key pending in the acting session, with the outcome its
    /// policy allows or dismissed. It isn't counted as a write.
    Settle {
        key: String,
        /// surfaced (needs --note), filed (needs --link), instruction (needs
        /// --add-instruction, --layer, and --cadence), or dismissed (needs
        /// --reason).
        #[arg(long, value_parser = parse_outcome)]
        outcome: OutcomeKind,
        /// For surfaced: the proposal you made to the user.
        #[arg(long, required_if_eq("outcome", "surfaced"))]
        note: Option<String>,
        /// For filed: the issue, pull request, or commit that fixed or filed
        /// it.
        #[arg(long, required_if_eq("outcome", "filed"))]
        link: Option<String>,
        /// For instruction: the instruction's text, added as `instructions
        /// add` would.
        #[arg(long, value_name = "TEXT", required_if_eq("outcome", "instruction"))]
        add_instruction: Option<String>,
        /// For instruction: global, harness, or workspace.
        #[arg(long, value_parser = parse_layer, required_if_eq("outcome", "instruction"))]
        layer: Option<Layer>,
        /// For instruction: the harness, for the harness layer.
        #[arg(long)]
        harness: Option<String>,
        /// For instruction: start, close, every:<N>, or every:<N>/<duration>
        /// (such as every:10/30m).
        #[arg(long, value_parser = parse_cadence, required_if_eq("outcome", "instruction"))]
        cadence: Option<Cadence>,
        /// For dismissed: why it isn't worth acting on.
        #[arg(long, required_if_eq("outcome", "dismissed"))]
        reason: Option<String>,
    },
    /// List the workspace's friction keys with their counts and state.
    List {
        /// Only keys pending in a session.
        #[arg(long)]
        pending: bool,
        /// Only keys of this kind.
        #[arg(long)]
        kind: Option<String>,
    },
    /// Show a key's occurrences and settlements.
    Show { key: String },
    /// Print the effective friction policy of every kind, or change one.
    Policy(PolicyArgs),
}

#[derive(Debug, Clone, Subcommand)]
pub enum CheckpointCommand {
    /// Print the session's open checkpoint, or the one named, with each
    /// item's kind, subject, state, outcome, and note.
    Show {
        /// A checkpoint of the session, such as c3; the open one when left
        /// out.
        checkpoint: Option<String>,
    },
    /// List the session's checkpoints with when each opened, why, and when
    /// it was settled.
    List,
    /// Open a checkpoint now, whatever the cadence, and restart the cadence.
    /// Run it to check nothing slipped. It isn't counted as a write.
    Run,
    /// Settle one or more named items of the session's open checkpoint with
    /// one outcome that every item's kind takes. It isn't counted as a
    /// write.
    Settle {
        /// The items, such as c3.2; name each one.
        #[arg(required = true, value_name = "ITEM")]
        items: Vec<String>,
        /// no-update-needed, still-current, or still-open (each needs
        /// --note), no-promise, follow-up (needs the follow-up flags), none,
        /// or recorded.
        #[arg(long, value_parser = parse_checkpoint_outcome)]
        outcome: CheckpointOutcome,
        /// Why: what you checked, or why the item needs no change.
        #[arg(long)]
        note: Option<String>,
        #[command(flatten)]
        follow_ups: FollowUpFlags,
        #[command(flatten)]
        friction: Box<FrictionFlags>,
    },
}

/// The friction `checkpoint settle <friction item> --outcome recorded`
/// records in the same command, each occurrence as `friction add` records
/// it, paired by order (spec FR-002).
#[derive(Debug, Clone, Default, Args)]
pub struct FrictionFlags {
    /// The kind of a friction occurrence to record first, as `friction add
    /// <kind>` takes it; one per --friction-key, in the same order. Only
    /// with --outcome recorded on a friction item.
    #[arg(long, value_name = "KIND", requires = "friction_key")]
    pub friction_kind: Vec<String>,
    /// The key of each occurrence, one per --friction-kind, in the same
    /// order.
    #[arg(long, value_name = "KEY", requires = "friction_kind")]
    pub friction_key: Vec<String>,
    /// A note for each occurrence: none, or one per --friction-kind, in the
    /// same order.
    #[arg(long, value_name = "TEXT", requires = "friction_kind")]
    pub friction_note: Vec<String>,
}

impl FrictionFlags {
    /// Whether any occurrence was given.
    pub fn is_empty(&self) -> bool {
        self.friction_kind.is_empty() && self.friction_key.is_empty()
    }

    /// Why the counts of `--friction-kind`, `--friction-key`, and
    /// `--friction-note` can't be paired by order, or `None` when they can.
    pub fn count_mismatch(&self) -> Option<String> {
        let kinds = self.friction_kind.len();
        let keys = self.friction_key.len();
        let notes = self.friction_note.len();
        if kinds == keys && (notes == 0 || notes == kinds) {
            return None;
        }
        Some(format!(
            "--friction-kind and --friction-key pair by order, so give each the same number of times, and --friction-note either not at all or once for each; got {kinds} --friction-kind, {keys} --friction-key, and {notes} --friction-note"
        ))
    }
}

#[derive(Debug, Clone, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct PolicyArgs {
    #[command(subcommand)]
    pub command: Option<PolicyCommand>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum PolicyCommand {
    /// Set the policy for a kind, or for every kind with `all`, only on the
    /// user's words. A workspace policy is a session write; a global one is
    /// when --session is given.
    Set {
        /// A friction kind, or all.
        kind: String,
        /// surface, fix, or instruct.
        #[arg(value_parser = parse_mode)]
        mode: Mode,
        /// global or workspace.
        #[arg(long, value_parser = parse_scope)]
        scope: Scope,
        /// The user's words that asked for the change, recorded with it.
        #[arg(long, value_name = "TEXT")]
        user_said: String,
    },
    /// Clear the policy for a kind, or for every kind with `all`, only on
    /// the user's words.
    Clear {
        /// A friction kind, or all.
        kind: String,
        /// global or workspace.
        #[arg(long, value_parser = parse_scope)]
        scope: Scope,
        /// The user's words that asked for the change, recorded with it.
        #[arg(long, value_name = "TEXT")]
        user_said: String,
    },
    /// List the policy changes, with the user's words for each.
    History,
}

#[derive(Debug, Clone, Subcommand)]
pub enum LinkCommand {
    /// A reference to the workspace.
    Workspace,
    /// A reference to a session.
    Session { name: String },
    /// A reference to an entry, one of its versions, or its human note.
    Entry {
        entry: String,
        #[arg(long, conflicts_with = "human_note")]
        version: Option<i64>,
        /// A reference that asks for the entry's human note.
        #[arg(long)]
        human_note: bool,
    },
    /// A reference to a comparison of two versions.
    Compare { entry: String, from: i64, to: i64 },
    /// A reference to a filtered view of entries.
    View(ListArgs),
    /// A reference to an instruction, in the form its layer takes.
    Instruction { instruction: String },
}

#[derive(Debug, Clone, Args)]
pub struct ShowArgs {
    pub reference: String,
}

#[derive(Debug, Clone, Subcommand)]
pub enum SkillsCommand {
    /// Write the skill where the harnesses you name load it. Codex,
    /// Antigravity, and Grok Build share one copy.
    Install(SkillHarnesses),
    /// Show each harness's copy of the skill, compared with the CLI's, and the
    /// copies in other folders a harness reads.
    Status,
    /// Record that you reread the skill this CLI installed or refreshed.
    Ack,
    /// Remove the skill for the harnesses you name. Codex, Antigravity, and
    /// Grok Build share one copy, so name all three.
    Remove(SkillHarnesses),
}

/// Whom `skills install` and `skills remove` act for: one of the two flags.
#[derive(Debug, Clone, Args)]
pub struct SkillHarnesses {
    /// A harness: claude-code, codex, antigravity, or grok-build. Repeat it for
    /// several.
    #[arg(long, value_name = "HARNESS")]
    pub harness: Vec<String>,
    /// Every one of them.
    #[arg(long)]
    pub all: bool,
}

#[derive(Debug, Clone, Args)]
pub struct UpdateArgs {
    #[command(subcommand)]
    pub command: Option<UpdateCommand>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum UpdateCommand {
    /// Turn update checks on or off; the app shares this switch.
    Checks {
        /// `on` or `off`.
        state: Switch,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum MachineCommand {
    /// Name a machine that never connects to the sync service, such as a
    /// build box, so `--runs-on` can name it.
    Add {
        /// Its name.
        name: String,
        /// Why it's added, kept with the machine.
        #[arg(long, value_name = "TEXT")]
        reason: String,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum HarnessCommand {
    /// Register a harness Orc Notes doesn't know yet, so `--harness` accepts
    /// it here and on your other connected machines. It needs no session.
    Add {
        /// Its ID: lowercase letters and digits joined by single hyphens,
        /// at most 64 characters, such as `pi-agent`.
        id: String,
        /// The name people read for it, such as "Pi Agent".
        #[arg(long, value_name = "DISPLAY NAME")]
        name: String,
    },
    /// List the harnesses this machine accepts: the built-in ones, then the
    /// registered ones.
    List,
}

#[derive(Debug, Clone, Subcommand)]
pub enum SyncCommand {
    /// Connect this machine to your sync service with the connect token its
    /// web UI gave for this machine.
    Connect {
        /// The service's address, such as https://sync.example.com.
        url: String,
        /// The one-time connect token, `ocs_connect_…`.
        #[arg(long, value_name = "CONNECT_TOKEN")]
        token: String,
        /// Share every workspace on this machine with the service, which
        /// connecting does; required when this machine has any.
        #[arg(long)]
        share_workspaces: bool,
        /// Connect even though a workspace deleted here hasn't reached the
        /// service this machine was on, which then keeps it for good. Only a
        /// person can, at a terminal, by typing each workspace's name.
        #[arg(long)]
        abandon_deletes: bool,
    },
    /// Show the sync service, this machine, and every other machine's
    /// status.
    Status,
    /// Disconnect this machine: it forgets its token and the service's
    /// address, and works offline as before.
    Disconnect {
        /// Why, kept in this machine's sync settings and shown by `orcnotes
        /// sync status`.
        #[arg(long, value_name = "TEXT")]
        reason: String,
        /// Disconnect a connection the service removed even though a
        /// workspace deleted here hasn't reached it, which then keeps it for
        /// good. Only a person can, at a terminal, by typing each
        /// workspace's name.
        #[arg(long)]
        abandon_deletes: bool,
    },
    /// Send everything this machine queued and fetch the other machines'
    /// work now, without waiting after a failed send.
    Now,
}

/// An on-or-off switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Switch {
    On,
    Off,
}

fn parse_cadence(text: &str) -> Result<Cadence, String> {
    text.parse()
        .map_err(|error: orcnotes_core::Error| error.message)
}

fn parse_outcome(text: &str) -> Result<OutcomeKind, String> {
    text.parse()
        .map_err(|error: orcnotes_core::Error| error.message)
}

fn parse_checkpoint_outcome(text: &str) -> Result<CheckpointOutcome, String> {
    text.parse()
        .map_err(|error: orcnotes_core::Error| error.message)
}

fn parse_mode(text: &str) -> Result<Mode, String> {
    text.parse()
        .map_err(|error: orcnotes_core::Error| error.message)
}

fn parse_scope(text: &str) -> Result<Scope, String> {
    text.parse()
        .map_err(|error: orcnotes_core::Error| error.message)
}

fn parse_layer(text: &str) -> Result<Layer, String> {
    text.parse()
        .map_err(|error: orcnotes_core::Error| error.message)
}

fn parse_group(text: &str) -> Result<StatusGroup, String> {
    text.parse()
        .map_err(|error: orcnotes_core::Error| error.message)
}

/// A usage error clap's argument rules can't express, rendered as clap
/// renders its own, so it exits 2 the same way: follow-up flags whose counts
/// differ, on `log add` or `checkpoint settle`, `checkpoint settle
/// --outcome follow-up` without the follow-ups it creates, and friction
/// flags whose counts differ (spec FR-002).
pub fn usage_error(cli: &Cli) -> Option<clap::Error> {
    if let Command::Checkpoint(CheckpointCommand::Settle { friction, .. }) = &cli.command
        && let Some(message) = friction.count_mismatch()
    {
        let mut command = <Cli as clap::CommandFactory>::command();
        command.build();
        let found = command
            .find_subcommand_mut("checkpoint")?
            .find_subcommand_mut("settle")?;
        return Some(found.error(clap::error::ErrorKind::WrongNumberOfValues, message));
    }
    let (group, sub, follow_ups, outcome) = match &cli.command {
        Command::Log(LogArgs {
            command: Some(LogCommand::Add { follow_ups, .. }),
            ..
        }) => ("log", "add", follow_ups, None),
        Command::Checkpoint(CheckpointCommand::Settle {
            follow_ups,
            outcome,
            ..
        }) => ("checkpoint", "settle", follow_ups, Some(*outcome)),
        _ => return None,
    };
    let message = follow_ups.count_mismatch().or_else(|| {
        (outcome == Some(CheckpointOutcome::FollowUp) && follow_ups.follow_up.is_empty()).then(
            || {
                "--outcome follow-up needs the follow-ups it creates: --follow-up <title> --follow-up-next <text> --follow-up-by <owner> --follow-up-workflow <workflow> --follow-up-status <status>".to_owned()
            },
        )
    })?;
    let mut command = <Cli as clap::CommandFactory>::command();
    command.build();
    let found = command
        .find_subcommand_mut(group)?
        .find_subcommand_mut(sub)?;
    let kind = if outcome.is_some() && follow_ups.count_mismatch().is_none() {
        clap::error::ErrorKind::MissingRequiredArgument
    } else {
        clap::error::ErrorKind::WrongNumberOfValues
    };
    Some(found.error(kind, message))
}

/// The subcommand path `matches` names, such as `log add` or `workflow
/// status add`: the command a `--for` acknowledgement's evidence names.
pub fn command_name(matches: &clap::ArgMatches) -> String {
    let mut names = Vec::new();
    let mut current = matches;
    while let Some((name, sub)) = current.subcommand() {
        names.push(name);
        current = sub;
    }
    names.join(" ")
}

/// The subcommand path `words` name, such as `entry status`, read from the
/// command tree rather than the parser, so a command line the parser
/// refused still names its command: each word that is a subcommand of the
/// one before is kept, and every other word is skipped, the value of an
/// option the command tree has included. It holds no argument
/// (retro-findings FR-058).
pub fn command_path_of(words: &[String]) -> String {
    CommandPath::of(words).names.join(" ")
}

/// The subcommand path a command line's words name.
pub struct CommandPath {
    pub names: Vec<String>,
    /// Whether the words can name no other command. Where a subcommand could
    /// be, a word that is none may be one misspelt, and an unknown option may
    /// be meant for one left out.
    pub certain: bool,
}

impl CommandPath {
    /// The path [`command_path_of`] gives.
    pub fn of(words: &[String]) -> CommandPath {
        let mut command = <Cli as clap::CommandFactory>::command();
        // Global options, such as `--workspace`, are the root's.
        let global: Vec<clap::Arg> = command.get_arguments().cloned().collect();
        let mut path = CommandPath {
            names: Vec::new(),
            certain: true,
        };
        let mut words = words.iter();
        while let Some(word) = words.next() {
            let group = command.has_subcommands();
            if word.starts_with('-') {
                let name = word.split('=').next();
                let option = global.iter().chain(command.get_arguments()).find(|arg| {
                    arg.get_long()
                        .is_some_and(|long| name == Some(&format!("--{long}")))
                });
                match option {
                    Some(arg) if arg.get_action().takes_values() && !word.contains('=') => {
                        // An option in place of its value may be unknown.
                        let value = words.next();
                        path.certain &=
                            !(group && value.is_some_and(|value| value.starts_with('-')));
                    }
                    Some(_) => {}
                    None => path.certain &= !group,
                }
                continue;
            }
            if !group {
                break;
            }
            match command.find_subcommand(word).cloned() {
                Some(sub) => {
                    path.names.push(sub.get_name().to_owned());
                    command = sub;
                }
                None => path.certain = false,
            }
        }
        path
    }
}
