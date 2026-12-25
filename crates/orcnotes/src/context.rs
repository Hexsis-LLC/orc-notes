//! What every command shares: the global flags, the store, the workspace, and
//! the acting session for writes, which the output names.

use crate::cli::{Cli, Command, EntryCommand};
use orcnotes_core::carry_out::{self, CarryOut};
use orcnotes_core::checkpoint::{self, CheckpointDue};
use orcnotes_core::detect::{self, Locator};
use orcnotes_core::instruction::{Instruction, Moment};
use orcnotes_core::session::{self, Session};
use orcnotes_core::session_work::{self, Place, WriteOptions};
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Error, ErrorCode, Result, Store};
use rusqlite::{Connection, OptionalExtension};
use std::path::PathBuf;

/// The environment variable that once named the acting session. It is never
/// read; a refusal for a missing `--session` only says it was removed.
const REMOVED_SESSION_ENV: &str = "ORCNOTES_SESSION";

pub struct Context {
    pub verbose: bool,
    /// Whether `--json` was given: a command only a person completes
    /// refuses it (workspace-delete FR-002).
    pub json: bool,
    pub workspace_flag: Option<String>,
    pub session_flag: Option<String>,
    /// The pending instructions `--for` names, which the session write
    /// carries out.
    pub carry_out: Vec<String>,
    /// The command as a `--for` acknowledgement's evidence names it, such
    /// as `log add`.
    pub command: String,
    store: Option<Store>,
    /// The session the command acts in, once it is known: the envelope's
    /// `session` field and the text's `Session: <name>.` line.
    acting: Option<String>,
    /// The checkpoint the command's write opened, once it committed: the
    /// envelope's `checkpoint` field and the text's `Checkpoint c<N> due:`
    /// block.
    checkpoint: Option<CheckpointDue>,
    /// The operation the command records in its first write that commits,
    /// on a connected machine (sync-service FR-015).
    recording: Option<(crate::cli::Command, crate::operations::Prepared)>,
    /// The operation the command replays, when it runs for one.
    replaying: Option<crate::operations::Replaying>,
    /// Whether a write of the command committed.
    committed: bool,
    /// The folder the command runs in, when not the process's.
    cwd: Option<PathBuf>,
    /// The other machine's read-only copy a read reads, with `--machine`
    /// (sync-service FR-028).
    reading: Option<crate::holders::Copy>,
    /// Notices opening the store gave, such as instructions it moved to this
    /// machine's slot's numbers (sync-service phase 5, FR-035).
    notices: Vec<String>,
}

/// The operation the write `command` records, every row it names read now,
/// before the write changes them, with the holds `before` it.
fn draft(
    tx: &Connection,
    (command, prepared): &(Command, crate::operations::Prepared),
    located: Option<&Workspace>,
    session: Option<&str>,
    carry_out: &[String],
    before: crate::operations::Before,
) -> Result<crate::operations::Draft> {
    // Names resolve in this checkout's workspace, as the write's own do; the
    // envelope names a workspace only when the write acts in one.
    let acting = crate::operations::map::acting_workspace(tx, command, located)?;
    let naming = crate::operations::map::Naming {
        conn: tx,
        workspace: located.map(|found| found.id),
        session,
        carry_out,
        human_notes: prepared.human_notes.as_deref(),
    };
    Ok(crate::operations::Draft {
        operation: crate::operations::map::operation_of(&naming, command),
        workspace: match acting {
            Some(found) => workspace::gid(tx, found)?,
            None => None,
        },
        expect: crate::expect::of(tx, command, located.map(|found| found.id))?,
        before,
    })
}

/// What a session write whose repeat is harmless did (issue #141).
#[derive(Debug)]
pub enum Outcome<T> {
    /// It changed its subject: the work's value and the instructions due.
    Changed(T, Vec<Instruction>),
    /// It asked for exactly the state its subject is already in, so it
    /// wrote nothing: the core's `NO_CHANGE` refusal, saying why.
    Unchanged(Error),
}

impl Context {
    /// The context with `store` as its database, for a command run in
    /// process against a data folder of its own, as tests do; give the
    /// store its writer first on a connected machine.
    pub fn with_store(mut self, store: Store) -> Context {
        self.store = Some(store);
        self
    }

    /// The context running in the folder `cwd` rather than the process's,
    /// for a command run in process, as tests do.
    pub fn with_cwd(mut self, cwd: PathBuf) -> Context {
        self.cwd = Some(cwd);
        self
    }

    pub fn new(cli: &Cli, command: String) -> Context {
        Context {
            verbose: cli.verbose,
            json: cli.json,
            workspace_flag: cli.workspace.clone(),
            session_flag: cli.session.clone(),
            carry_out: cli.carry_out.clone(),
            command,
            store: None,
            acting: None,
            checkpoint: None,
            recording: None,
            replaying: None,
            committed: false,
            cwd: None,
            reading: None,
            notices: Vec::new(),
        }
    }

    /// Makes the command's reads read `copy`, another machine's read-only
    /// copy, instead of this machine's database.
    pub fn read_from(&mut self, copy: crate::holders::Copy) {
        self.reading = Some(copy);
    }

    /// The notices opening the store gave, once.
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// Adds a notice, printed before the command's output.
    pub fn notice(&mut self, notice: String) {
        self.notices.push(notice);
    }

    /// The other machine's copy the command reads, if any.
    pub fn reading(&self) -> Option<&crate::holders::Copy> {
        self.reading.as_ref()
    }

    /// A context that records `command`'s operation, with the inputs it
    /// read, in its first write that commits, when this machine is
    /// connected.
    pub fn record_as(
        &mut self,
        command: crate::cli::Command,
        prepared: crate::operations::Prepared,
    ) {
        self.recording = Some((command, prepared));
    }

    /// A context that replays an operation into `store`, as `session` with
    /// `--for` naming `carry_out`: its workspace is the one the operation
    /// names by global ID, not the current folder's.
    pub fn replaying(
        session: Option<String>,
        carry_out: Vec<String>,
        command: String,
        store: Store,
        replaying: crate::operations::Replaying,
    ) -> Context {
        Context {
            verbose: false,
            json: false,
            workspace_flag: None,
            session_flag: session,
            carry_out,
            command,
            store: Some(store),
            acting: None,
            checkpoint: None,
            recording: None,
            replaying: Some(replaying),
            committed: false,
            cwd: None,
            reading: None,
            notices: Vec::new(),
        }
    }

    /// Takes the store out, opening it first, for work that holds it
    /// whole, as replaying an operation does; [`Context::put_store`] gives
    /// it back.
    pub fn take_store(&mut self) -> Result<Store> {
        self.store()?;
        Ok(self.store.take().expect("opened above"))
    }

    /// Gives back the store [`Context::take_store`] took.
    pub fn put_store(&mut self, store: Store) {
        self.store = Some(store);
    }

    /// The store, given back after a replay.
    pub fn into_store(self) -> Store {
        self.store.expect("a replaying context holds its store")
    }

    /// Whether the command runs to replay another write's operation, so
    /// checks that only the writing machine makes are left out
    /// (workspace-rename FR-004).
    pub fn is_replaying(&self) -> bool {
        self.replaying.is_some()
    }

    /// Whether the session close replayed into a read-only copy was refused
    /// over its close instructions, which it then recorded as pending; none
    /// when the command isn't such a replay, so it judges that itself.
    pub fn replayed_close_refused(&self) -> Option<bool> {
        self.replaying
            .as_ref()
            .filter(|replaying| replaying.holds == crate::operations::Holds::Recorded)
            .map(|replaying| {
                let pending = &replaying.effects.pending;
                pending
                    .iter()
                    .any(|pending| pending.moment == Moment::Close.as_str())
            })
    }

    /// The wake trigger's version the replayed park was written against.
    pub fn replayed_wake_since(&self) -> Option<orcnotes_core::park::WakeSince> {
        self.replaying
            .as_ref()
            .and_then(|replaying| replaying.wake_since.clone())
    }

    /// Whether a write of the command committed.
    pub fn committed(&self) -> bool {
        self.committed
    }

    /// Runs `f` in one write transaction of the store, recording the
    /// command's operation in it, or, when the command replays one,
    /// checking the holds it raised against the operation's.
    pub fn store_write<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let recording = self.recording.clone();
        let replaying = self.replaying.clone();
        let located = self.locator().ok();
        let session = self.session_flag.clone();
        let carry_out = self.carry_out.clone();
        let files = orcnotes_core::sync::settings::Files::in_dir(&self.store()?.data_dir());
        let result = self.store()?.write(|tx| {
            // A machine connected before identities were recorded records
            // its current one in its first write (workspace-delete FR-015).
            orcnotes_core::sync::identity::record_current(tx, &files)?;
            let located = located
                .as_ref()
                .and_then(|locator| workspace::find(tx, locator).ok());
            let tracked = recording.is_some() || replaying.is_some();
            let before = if tracked {
                Some(crate::operations::Before::capture(tx)?)
            } else {
                None
            };
            // The operation names every row before the write changes them.
            let draft = match (&recording, &before) {
                (Some(recording), Some(before)) => Some(draft(
                    tx,
                    recording,
                    located.as_ref(),
                    session.as_deref(),
                    &carry_out,
                    before.clone(),
                )?),
                _ => None,
            };
            // A write to a linked workspace whose sync stopped here would
            // land on one that differs from the other machines', so it's
            // refused until `sync rebuild` (sync-service FR-019).
            if let Some(gid) = draft.as_ref().and_then(|draft| draft.workspace.as_deref())
                && let Some(refusal) = orcnotes_core::sync::stopped::refusal(tx, gid)?
            {
                return Err(refusal);
            }
            // On another service, a write to a linked workspace waits for
            // the snapshot that decides its owning machine there
            // (sync-service FR-041, AC-036).
            if let Some(gid) = draft.as_ref().and_then(|draft| draft.workspace.as_deref())
                && let Some(refusal) =
                    orcnotes_core::sync::awaiting::refusal(tx, gid, files.connection()?.is_some())?
            {
                return Err(refusal);
            }
            let value = f(tx)?;
            if let Some(draft) = draft {
                crate::operations::record(tx, draft)?;
            }
            // Every location and every link this machine hasn't sent yet
            // follows the write's own operation (workspace-locations FR-003,
            // sync-service FR-054); a replay sends nothing.
            if replaying.is_none() {
                orcnotes_core::sync::locate::record_unlocated(tx)?;
                orcnotes_core::sync::group::record_unsent(tx)?;
            }
            if let (Some(replaying), Some(before)) = (&replaying, &before) {
                crate::operations::reconcile(tx, replaying, before)?;
            }
            Ok(value)
        });
        if result.is_ok() {
            self.committed = true;
            self.recording = None;
        }
        result
    }

    pub fn log(&self, message: impl AsRef<str>) {
        if self.verbose {
            crate::output::write_stderr(&format!("[orcnotes] {}\n", message.as_ref()));
        }
    }

    pub fn store(&mut self) -> Result<&mut Store> {
        // A read of another machine's copy reads only through `read` and
        // `read_db`, so nothing reads this machine's work in its place
        // (sync-service FR-028).
        if let Some(copy) = &self.reading {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "this command can't read {}'s copy; run it without --machine",
                    copy.machine.name
                ),
            ));
        }
        if self.store.is_none() {
            let mut store = Store::open_default()?;
            self.log(format!("database: {}", store.path().display()));
            // On a connected machine, its writes are by it (sync-service
            // FR-014): they take short IDs in its slot and record it.
            let files = orcnotes_core::sync::settings::Files::default_location()?;
            let writer = orcnotes_core::sync::settings::writer(&files)?;
            // A connected machine's own global, harness, and machine
            // instructions take its slot's numbers, once, after a backup
            // (sync-service phase 5, FR-035).
            store.set_writer(writer.clone());
            if let Some(writer) = &writer {
                let moved =
                    orcnotes_core::sync::snapshot::move_to_slot_numbers(&mut store, writer)?;
                if !moved.is_empty() {
                    let moves: Vec<String> = moved
                        .iter()
                        .map(|moved| format!("{} is now {}", moved.from, moved.to))
                        .collect();
                    self.notices.push(format!(
                        "this machine's global, harness, and machine instructions now take numbers ending in its slot, {}, followed by 0, so no other machine's share them: {}; an old number answers INSTRUCTION_RENUMBERED with its new one",
                        writer.this.slot,
                        moves.join(", ")
                    ));
                }
                // Other machines' instructions, kept here from their copies,
                // before the command works out what's due (FR-033).
                let kept = crate::kept::keep(&mut store, writer)?;
                self.notices.extend(kept);
            }
            self.store = Some(store);
        }
        Ok(self.store.as_mut().expect("opened above"))
    }

    pub fn cwd(&self) -> Result<PathBuf> {
        match &self.cwd {
            Some(cwd) => Ok(cwd.clone()),
            None => Ok(std::env::current_dir()?),
        }
    }

    /// The canonical folder the command runs in, when it names a workspace
    /// with `--workspace` outside any repository and doesn't replay an
    /// operation: the folder a named workspace records as its location
    /// (workspace-locations FR-002).
    pub fn named_folder(&self) -> Result<Option<PathBuf>> {
        if self.replaying.is_some() {
            return Ok(None);
        }
        match self.locator()? {
            Locator::Named(_) => Ok(Some(detect::canonical(&self.cwd()?)?)),
            _ => Ok(None),
        }
    }

    pub fn locator(&self) -> Result<Locator> {
        if let Some(replaying) = &self.replaying {
            return self.replay_locator(replaying);
        }
        let locator = detect::locate(&self.cwd()?, self.workspace_flag.as_deref())?;
        self.log(format!("workspace: {locator:?}"));
        Ok(locator)
    }

    /// A replay's workspace: the one the operation names by global ID,
    /// found by its name here, or the one the operation creates; for a
    /// machine-level write, which names none, its acting session's.
    fn replay_locator(&self, replaying: &crate::operations::Replaying) -> Result<Locator> {
        // A machine-level write with no acting session, such as a global
        // instruction's change, acts in no workspace, as it did where it
        // was written outside any (sync-service phase 5).
        if replaying.workspace_gid.is_none()
            && replaying.session_gid.is_none()
            && replaying.created.is_none()
        {
            return Err(Error::new(
                ErrorCode::NotInWorkspace,
                "the operation acts in no workspace",
            ));
        }
        let found = match (
            &replaying.workspace_gid,
            &replaying.session_gid,
            &self.store,
        ) {
            (Some(gid), _, Some(store)) => store
                .connection()
                .query_row("SELECT name FROM workspaces WHERE gid = ?1", [gid], |row| {
                    row.get::<_, String>(0)
                })
                .ok(),
            (None, Some(session), Some(store)) => store
                .connection()
                .query_row(
                    "SELECT w.name FROM sessions s JOIN workspaces w ON w.id = s.workspace_id
                     WHERE s.gid = ?1",
                    [session],
                    |row| row.get::<_, String>(0),
                )
                .ok(),
            _ => None,
        };
        // A machine-level write with no acting session, as a scrubbed one
        // whose session no longer exists anywhere, acts in no workspace
        // (workspace-delete FR-010).
        let machine_level = replaying.workspace_gid.is_none()
            && replaying.session_gid.is_none()
            && replaying.created.is_none();
        found
            .or_else(|| replaying.created.as_ref().map(|(name, _)| name.clone()))
            .map(Locator::Named)
            .ok_or_else(|| {
                if machine_level {
                    Error::new(
                        ErrorCode::NotInWorkspace,
                        "the operation is a machine-level write with no acting session, so it acts in no workspace",
                    )
                } else {
                    Error::new(
                        ErrorCode::WorkspaceNotFound,
                        "the operation names a workspace this machine hasn't received",
                    )
                }
            })
    }

    /// The acting session's name for a write: `--session`, which every session
    /// write requires.
    pub fn acting_name(&self) -> Result<String> {
        self.session_flag.clone().ok_or_else(|| {
            let removed = std::env::var(REMOVED_SESSION_ENV)
                .ok()
                .filter(|name| !name.is_empty())
                .map(|_| {
                    format!("; {REMOVED_SESSION_ENV} was removed and is never read, so name the session with --session")
                })
                .unwrap_or_default();
            Error::new(
                ErrorCode::SessionRequired,
                format!("this write needs a session: pass --session <name>{removed}"),
            )
        })
    }

    /// Records the session the command acts in, so the output names it.
    pub fn act_in(&mut self, name: impl Into<String>) {
        self.acting = Some(name.into());
    }

    /// The session the command acted in, if any.
    pub fn acting_session(&self) -> Option<String> {
        self.acting.clone()
    }

    /// Records the checkpoint the command's write opened, so the output
    /// prints it.
    pub fn opened(&mut self, checkpoint: Option<CheckpointDue>) {
        self.checkpoint = checkpoint;
    }

    /// The checkpoint the command's write opened, if any.
    pub fn opened_checkpoint(&mut self) -> Option<CheckpointDue> {
        self.checkpoint.take()
    }

    /// Runs a read against the database: this machine's, or, with
    /// `--machine`, the other machine's read-only copy.
    pub fn read_db<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        if let Some(copy) = &self.reading {
            return copy.open()?.read(f);
        }
        self.store()?.read(f)
    }

    /// Runs a read against this machine's database even when the command
    /// reads another machine's copy: only for checks this machine makes,
    /// such as whether it accepts a harness, never to read its work in the
    /// copy's place (sync-service FR-028).
    pub fn read_this_machine<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let reading = self.reading.take();
        let read = self.store().and_then(|store| store.read(f));
        self.reading = reading;
        read
    }

    /// Runs a read against the current workspace.
    pub fn read<T>(&mut self, f: impl FnOnce(&Connection, &Workspace) -> Result<T>) -> Result<T> {
        if let Some(copy) = &self.reading {
            let name = self.workspace_flag.clone().ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    "--machine reads another machine's copy, which has no checkout here; name the workspace with --workspace <name>",
                )
            })?;
            let read = copy
                .open()?
                .read(|tx| f(tx, &workspace::find_by_name(tx, &name)?));
            // A name that machine deleted is refused as deleted there, as
            // a reference to it is (workspace-delete FR-008).
            return match read {
                Err(error) if error.code == ErrorCode::WorkspaceNotFound => {
                    Err(crate::holders::deleted_in(copy, &name).unwrap_or(error))
                }
                read => read,
            };
        }
        let locator = self.locator()?;
        self.store()?.read(|tx| {
            let workspace = workspace::find(tx, &locator)?;
            f(tx, &workspace)
        })
    }

    /// The group the workspace a read reads is in (sync-service FR-056):
    /// this checkout's, or with `--machine`, that copy's; `None` for a
    /// workspace that isn't linked. A database or a copy that can't be read
    /// for it now leaves the read as it is without one.
    pub fn group(&mut self) -> Result<Option<crate::group::Group>> {
        if self.is_replaying() {
            return Ok(None);
        }
        let name = self.read(|_, workspace| Ok(workspace.name.clone()))?;
        let holder = match &self.reading {
            Some(copy) => crate::holders::Holder::Copy(copy.clone()),
            None => crate::holders::Holder::Here,
        };
        let data = match &self.store {
            Some(store) => store.data_dir(),
            None => orcnotes_core::store::data_dir()?,
        };
        let held = crate::holders::Holdings::read(&data)?;
        // A machine that never connected is linked to none.
        if held.this.is_none() {
            return Ok(None);
        }
        Ok(crate::group::Groups::read(&held)?
            .of(&holder, &name)
            .cloned())
    }

    /// The group whose parts a read joins: [`Context::group`], or `None`
    /// with `--machine`, which reads that machine's part alone.
    pub fn joined(&mut self) -> Result<Option<crate::group::Group>> {
        if self.reading.is_some() {
            return Ok(None);
        }
        self.group()
    }

    /// Runs a write against the current workspace that names no session.
    pub fn write<T>(&mut self, f: impl FnOnce(&Connection, &Workspace) -> Result<T>) -> Result<T> {
        let locator = self.locator()?;
        self.store_write(|tx| {
            let workspace = workspace::find(tx, &locator)?;
            f(tx, &workspace)
        })
    }

    /// Runs a write in the acting session, in one transaction: refuses it
    /// while instructions are pending in the session, unless it names each
    /// with `--for`, then while the session holds an overdue entry, then does
    /// its work, counts the write, acknowledges what `--for` names, and
    /// returns the `every:<N>` instructions it makes pending. Once the
    /// session is found, the output names it, even when the write is
    /// refused.
    pub fn session_write<T>(
        &mut self,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<(T, Vec<Instruction>)> {
        self.write_in_session(WriteOptions::default(), f)
    }

    /// [`Context::session_write`] for a write that can resolve an overdue
    /// entry, the `entry` it acts on: `entry move` and `entry touch`; the
    /// commands that can give a next step pass [`WriteOptions`] themselves,
    /// so a new next step also goes through the checkpoint. When that entry
    /// is overdue, the session's overdue entries don't
    /// hold the write, and when a pending checkpoint item is about it, the
    /// checkpoint doesn't (ADR 0006).
    pub fn session_write_resolving<T>(
        &mut self,
        entry: &str,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<(T, Vec<Instruction>)> {
        self.write_in_session(WriteOptions::resolving(entry), f)
    }

    /// [`Context::session_write`] with the options a command gives the
    /// write protocol: the entry or fog item it acts on, which a pending
    /// checkpoint item about it lets through, and whether it can resolve
    /// that entry being overdue (ADR 0006).
    pub fn session_write_with<T>(
        &mut self,
        options: WriteOptions<'_>,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<(T, Vec<Instruction>)> {
        self.write_in_session(options, f)
    }

    /// [`Context::session_write_with`] for a write whose repeat is harmless
    /// (issue #141). When it asks for exactly the state its subject is
    /// already in, the core refuses it with a `NO_CHANGE` marked as a
    /// repeat, which rolls the transaction back, so it wrote, counted,
    /// settled, and acknowledged nothing: it comes back as
    /// [`Outcome::Unchanged`] with that refusal. The refusal stands for a
    /// write with `--for`, since a write that changes nothing carries out no
    /// instruction, and for a replay, whose operation recorded a change.
    pub fn session_write_or_repeat<T>(
        &mut self,
        options: WriteOptions<'_>,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<Outcome<T>> {
        match self.write_in_session(options, f) {
            Ok((value, due)) => Ok(Outcome::Changed(value, due)),
            Err(error) if error.code == ErrorCode::NoChange && error.repeat => {
                if self.is_replaying() {
                    return Err(error);
                }
                if !self.carry_out.is_empty() {
                    let ids = self.carry_out.join(" ");
                    let session = self.acting_session().unwrap_or_default();
                    return Err(Error {
                        message: format!(
                            "{}, so this write carries out no instruction; acknowledge what it names with `orcnotes instructions ack {ids} --session {session}` instead",
                            error.message
                        ),
                        ..error
                    });
                }
                Ok(Outcome::Unchanged(error))
            }
            Err(error) => Err(error),
        }
    }

    fn write_in_session<T>(
        &mut self,
        options: WriteOptions<'_>,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<(T, Vec<Instruction>)> {
        let carry_out = self.carry_out.clone();
        let command = self.command.clone();
        let written = self.in_acting_session(|tx, workspace, acting| {
            let ids: Vec<&str> = carry_out.iter().map(String::as_str).collect();
            let carry_out = CarryOut::new(&command, &ids);
            carry_out::session_write_for(tx, workspace, acting, &options, &carry_out, || {
                f(tx, workspace, acting)
            })
        })?;
        self.checkpoint = written.checkpoint;
        Ok((written.value, written.due))
    }

    /// Runs `entry delete` with several entries in the acting session, in
    /// one transaction: all of them or none (prune-old-work FR-008). Each is
    /// one session write, recorded as the operation of `entry delete` with
    /// that entry alone, in the order they replay; what `--for` names, the
    /// first carries out.
    pub fn delete_entries(
        &mut self,
        ids: &[String],
        reason: &orcnotes_core::types::Reason,
    ) -> Result<Vec<orcnotes_core::entry::Entry>> {
        use orcnotes_core::entry;
        let recording = self.recording.clone();
        let session = self.session_flag.clone();
        let carry_out = self.carry_out.clone();
        let name = self.command.clone();
        self.in_acting_session(|tx, workspace, acting| {
            let mut order: Vec<String> = Vec::new();
            let mut deleted = Vec::new();
            for index in 0..ids.len() {
                let place = Place::of(index, ids.len());
                let carry_out = if place.is_later() {
                    orcnotes_core::sync::scope::next_operation();
                    [].as_slice()
                } else {
                    carry_out.as_slice()
                };
                let before = crate::operations::Before::capture(tx)?;
                let mut drafted = None;
                let named: Vec<&str> = carry_out.iter().map(String::as_str).collect();
                let written = carry_out::session_write_for(
                    tx,
                    workspace,
                    acting,
                    &WriteOptions::deleting_several(place),
                    &CarryOut::new(&name, &named),
                    || {
                        // Judged once the write has met every hold.
                        if order.is_empty() {
                            order = entry::delete_order(tx, workspace, acting, ids)?;
                        }
                        let id = &order[index];
                        if let Some((_, prepared)) = &recording {
                            let one = Command::Entry(EntryCommand::Delete {
                                entries: vec![id.clone()],
                                reason: reason.as_str().to_owned(),
                            });
                            drafted = Some(draft(
                                tx,
                                &(one, prepared.clone()),
                                Some(workspace),
                                session.as_deref(),
                                carry_out,
                                before,
                            )?);
                        }
                        entry::delete(tx, workspace, acting, id, reason)
                    },
                )?;
                if let Some(drafted) = drafted {
                    crate::operations::record(tx, drafted)?;
                }
                deleted.push(written.value);
            }
            Ok(deleted)
        })
    }

    /// Runs `instructions ack` in the acting session, in one transaction:
    /// the one session write that neither pending instructions nor overdue
    /// entries hold and that isn't counted, so acknowledging can never be blocked or make another
    /// instruction due (ADR 0006).
    pub fn session_ack<T>(
        &mut self,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<T> {
        self.in_acting_session(f)
    }

    /// Runs `friction settle` in the acting session, in one transaction: held
    /// only by pending instructions, not by the friction it settles, the
    /// session's checkpoint, or its overdue entries, and not counted as a
    /// write (ADR 0006).
    pub fn session_settle_friction<T>(
        &mut self,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<T> {
        self.in_acting_session(|tx, workspace, acting| {
            session_work::settle_friction(tx, acting, || f(tx, workspace, acting))
        })
    }

    /// Runs `checkpoint settle` in the acting session, in one transaction:
    /// held by pending instructions and friction, not by the checkpoint it
    /// settles or overdue entries, and not counted as a write (ADR 0006).
    pub fn session_settle_checkpoint<T>(
        &mut self,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<T> {
        self.in_acting_session(|tx, workspace, acting| {
            session_work::settle_checkpoint(tx, workspace, acting, || f(tx, workspace, acting))
        })
    }

    /// Runs `checkpoint run` in the acting session, in one transaction:
    /// held by pending instructions, friction, and an open checkpoint, and
    /// not counted as a write (spec FR-033).
    pub fn session_run_checkpoint(&mut self) -> Result<checkpoint::Checkpoint> {
        self.in_acting_session(|tx, workspace, acting| {
            session_work::run_checkpoint(tx, workspace, acting)
        })
    }

    /// Runs `f` in one transaction with the acting session, which must be
    /// open. Once the session is found, the output names it, even when the
    /// command is refused.
    fn in_acting_session<T>(
        &mut self,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<T> {
        let name = self.acting_name()?;
        let locator = self.locator()?;
        let replaying = self.is_replaying();
        let mut known = None;
        let result = self.store_write(|tx| {
            let workspace = workspace::find(tx, &locator)?;
            let acting = acting_session(tx, &workspace, &name, replaying)?;
            known = Some((acting.id, acting.name.clone()));
            f(tx, &workspace, &acting)
        });
        if let Some((id, name)) = known {
            self.act_in(name);
            // What other machines changed of the session is said once, on
            // its next write, even one that's refused (sync-service FR-021).
            // The command's own write has committed by now, so a failure
            // here leaves the notices for the next write and says so,
            // never failing the command (review round 1 of PR #240, L3).
            if !replaying {
                match self.take_sync_notices(id) {
                    Ok(taken) => self.notices.extend(taken),
                    Err(error) => self.notices.push(format!(
                        "this machine couldn't take this session's sync notices ({}); they wait for its next write",
                        error.message
                    )),
                }
            }
        }
        result
    }

    /// Takes the sync notices kept for the session `id`, writing only when
    /// there are some.
    fn take_sync_notices(&mut self, id: i64) -> Result<Vec<String>> {
        let store = self.store()?;
        if !crate::sync_notices::any(store.connection(), id)? {
            return Ok(Vec::new());
        }
        store.write_unscoped(|tx| crate::sync_notices::take(tx, id))
    }

    /// Runs `session check` in the acting session, in one transaction: held
    /// by no hold and not counted as a write. A plain check writes only this
    /// machine's record that it printed (retro-findings FR-123, FR-130).
    pub fn session_check<T>(
        &mut self,
        f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<T>,
    ) -> Result<T> {
        self.in_acting_session(f)
    }

    /// Runs a `session` subcommand's write against the session it names,
    /// which is the session it acts in: once that session is found, the
    /// output names it, even when the command is refused. One that runs on
    /// another machine is refused with `SESSION_ON_OTHER_MACHINE`
    /// (sync-service FR-021).
    pub fn session_command<T>(
        &mut self,
        name: &str,
        f: impl FnOnce(&Connection, &Workspace) -> Result<T>,
    ) -> Result<T> {
        self.session_command_in(name, true, f)
    }

    /// Runs `session resume` as [`Context::session_command`] runs a
    /// subcommand, on a session wherever it runs: the resume judges a move
    /// itself.
    pub fn resume_command<T>(
        &mut self,
        name: &str,
        f: impl FnOnce(&Connection, &Workspace) -> Result<T>,
    ) -> Result<T> {
        self.session_command_in(name, false, f)
    }

    /// Runs `session keep` on each of `names`, in one transaction: all of
    /// them or none. Each is recorded as the operation of a keep of that
    /// session alone, but for one whose keep stays on this machine
    /// (`staleness::keep_stays_here`; prune-old-work FR-011).
    pub fn keep_sessions(
        &mut self,
        names: &[String],
        reason: &orcnotes_core::types::Reason,
    ) -> Result<Vec<Session>> {
        // One keep is recorded for the command, several here, one by one.
        let recording = self.recording.clone().filter(|_| names.len() > 1);
        let locator = self.locator()?;
        let session = self.session_flag.clone();
        let replaying = self.is_replaying();
        let mut known = None;
        let result = self.store_write(|tx| {
            let workspace = workspace::find(tx, &locator)?;
            let mut kept = Vec::new();
            for name in names {
                if !replaying {
                    ensure_no_conflicting_start(tx, &workspace, name)?;
                }
                let found = session::find(tx, &workspace, name)?;
                if names.len() == 1 {
                    known = Some(found.name.clone());
                }
                if !replaying {
                    ensure_no_conflict(tx, &found)?;
                }
                session::ensure_on_this_machine(tx, &found)?;
                let stays_here =
                    orcnotes_core::staleness::keep_stays_here(tx, workspace.id, &found.name)?;
                let mut drafted = None;
                if let Some((_, prepared)) = recording.as_ref().filter(|_| !stays_here) {
                    orcnotes_core::sync::scope::next_operation();
                    let one = Command::Session(crate::cli::SessionCommand::Keep {
                        names: vec![name.clone()],
                        reason: reason.as_str().to_owned(),
                    });
                    let before = crate::operations::Before::capture(tx)?;
                    drafted = Some(draft(
                        tx,
                        &(one, prepared.clone()),
                        Some(&workspace),
                        session.as_deref(),
                        &[],
                        before,
                    )?);
                }
                kept.push(session::keep(tx, &workspace, name, reason)?);
                if let Some(drafted) = drafted {
                    crate::operations::record(tx, drafted)?;
                }
            }
            Ok(kept)
        });
        if let Some(name) = known {
            self.act_in(name);
        }
        result
    }

    fn session_command_in<T>(
        &mut self,
        name: &str,
        on_this_machine: bool,
        f: impl FnOnce(&Connection, &Workspace) -> Result<T>,
    ) -> Result<T> {
        let locator = self.locator()?;
        let replaying = self.is_replaying();
        let mut known = None;
        let result = self.store_write(|tx| {
            let workspace = workspace::find(tx, &locator)?;
            // The name may find another machine's session while this
            // machine's own start of one by that name is held (review round
            // 2 of PR #212, M).
            if !replaying {
                ensure_no_conflicting_start(tx, &workspace, name)?;
            }
            let found = session::find(tx, &workspace, name).ok();
            known = found.as_ref().map(|found| found.name.clone());
            if !replaying && let Some(found) = &found {
                ensure_no_conflict(tx, found)?;
            }
            if on_this_machine && let Some(found) = &found {
                session::ensure_on_this_machine(tx, found)?;
            }
            f(tx, &workspace)
        });
        if let Some(name) = known {
            self.act_in(name);
        }
        result
    }
}

/// The acting session `name` of a session write in `workspace`, refused
/// with `SYNC_CONFLICT_PENDING` while a sync conflict holds it (sync-service
/// FR-020): every session write finds its session here, so none applies
/// here while it's held everywhere else (review of PR #212, H2). A replay
/// applies what was written, so it isn't refused.
pub(crate) fn acting_session(
    tx: &Connection,
    workspace: &Workspace,
    name: &str,
    replaying: bool,
) -> Result<Session> {
    if !replaying {
        ensure_no_conflicting_start(tx, workspace, name)?;
    }
    let acting = session::acting(tx, workspace, name)?;
    if !replaying {
        ensure_no_conflict(tx, &acting)?;
    }
    session::ensure_on_this_machine(tx, &acting)?;
    Ok(acting)
}

/// Refuses a write naming the session `name` while an unsettled conflict
/// holds this machine's own start of a session by that name: rewound, it's
/// gone, and the name would find another machine's session of that name
/// (review of PR #212, M1).
pub(crate) fn ensure_no_conflicting_start(
    tx: &Connection,
    workspace: &Workspace,
    name: &str,
) -> Result<()> {
    let this_machine: Option<String> = tx
        .query_row(
            "SELECT value FROM sync_state WHERE key = 'this_machine'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let Some(this_machine) = this_machine else {
        return Ok(());
    };
    let gid: Option<String> = tx.query_row(
        "SELECT gid FROM workspaces WHERE id = ?1",
        [workspace.id],
        |row| row.get(0),
    )?;
    let held = orcnotes_core::sync::conflicts::unsettled(tx)?
        .into_iter()
        .find(|conflict| {
            !conflict.earlier_service
                && Some(&conflict.workspace) == gid.as_ref()
                && conflict.kind == "session.start"
                && conflict.machine_now == this_machine
                && conflict.session_name.as_deref() == Some(name)
        });
    match held {
        Some(conflict) => Err(held_by(name, &conflict)),
        None => Ok(()),
    }
}

/// Refuses a write in `session` while a sync conflict holds it, with
/// `SYNC_CONFLICT_PENDING` and the exact commands that settle it
/// (sync-service FR-020): reads, `sync show`, `sync settle`, and the other
/// `sync` commands still run (ADR 0006).
fn ensure_no_conflict(tx: &Connection, session: &Session) -> Result<()> {
    match orcnotes_core::sync::conflicts::pending_in(tx, session.id)? {
        Some(conflict) => Err(held_by(&session.name, &conflict)),
        None => Ok(()),
    }
}

/// The refusal of a write in the session `session` the conflict `conflict`
/// holds.
fn held_by(session: &str, conflict: &orcnotes_core::sync::conflicts::Conflict) -> Error {
    let held = conflict.held.len();
    let together = match held {
        1 => String::new(),
        n => format!(
            ", with the session's {} later operations held together",
            n - 1
        ),
    };
    let message = match conflict.id() {
        Some(id) if conflict.is_taken_name() => format!(
            "the session '{}' is held by the sync conflict {id}: its {} was refused where the sync service ordered it ({}: {}){together}; let the held operations go with `orcnotes sync settle {id} --drop --reason <why>`, then start the session under another name (reads and the sync commands still work)",
            session,
            conflict.kind,
            conflict.code,
            conflict.refusal()
        ),
        Some(id) if conflict.is_moved_session() => format!(
            "the session '{}' is held by the sync conflict {id}: its {} was refused where the sync service ordered it ({}: {}){together}; the session moved to another machine first, so let the held operations go with `orcnotes sync settle {id} --drop --reason <why>` (reads and the sync commands still work)",
            session, conflict.kind, conflict.code, conflict.message
        ),
        Some(id) if conflict.session_moved_away() => format!(
            "the session '{}' is held by the sync conflict {id}: its {} was refused where the sync service ordered it ({}: {}){together}; the session has since moved to another machine, where the held operations never apply, so let them go with `orcnotes sync settle {id} --drop --reason <why>` (reads and the sync commands still work)",
            session, conflict.kind, conflict.code, conflict.message
        ),
        Some(id) if conflict.removed.is_some() => {
            let why = match conflict.removed_unsaid() {
                Some(removed) => format!("it holds an operation that names {removed}, and that"),
                None => "what it names".to_owned(),
            };
            format!(
                "the session '{}' is held by the sync conflict {id}: its {} was refused where the sync service ordered it ({}: {}){together}; {why} never comes back, so let the held operations go with `orcnotes sync settle {id} --drop --reason <why>`, then make the change again on what's there now (reads and the sync commands still work)",
                session, conflict.kind, conflict.code, conflict.message
            )
        }
        Some(id) => format!(
            "the session '{}' is held by the sync conflict {id}: its {} was refused where the sync service ordered it ({}: {}){together}; read it with `orcnotes sync show {id}`, then put right what refused it and run `orcnotes sync settle {id} --redo --reason <why>`, or let the held operations go with `orcnotes sync settle {id} --drop --reason <why>` (reads and the sync commands still work)",
            session, conflict.kind, conflict.code, conflict.message
        ),
        None => format!(
            "the session '{}' is held by a sync conflict: its {} was refused when this machine applied it again after another machine's work ({}: {}){together}; run `orcnotes sync now`, which gives the conflict its ID, then `orcnotes sync show` for the commands that settle it (reads and the sync commands still work)",
            session,
            conflict.kind,
            conflict.code,
            conflict.refusal()
        ),
    };
    Error::new(ErrorCode::SyncConflictPending, message).with_details(serde_json::json!({
        "conflict": conflict.id(),
        "session": session,
        "code": conflict.code,
        "held": held,
    }))
}
