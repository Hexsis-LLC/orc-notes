//! Reading a linked workspace's parts as one (sync-service FR-056).
//!
//! [`Context::each_part`] runs one read in every part, this machine's own
//! first, so a list joins them without knowing where each is held.
//! [`redirect`] points a read of one entry or session at the part that has
//! it, and [`elsewhere`] says what to do when a write names another
//! machine's, which only that machine writes.

use crate::cli::{Command, EntryCommand, SessionCommand};
use crate::context::Context;
use crate::group::{Group, Part, and};
use crate::holders::{self, Holder, Holdings};
use crate::merged::Merges;
use orcnotes_core::detect::Locator;
use orcnotes_core::reference::{self, Target};
use orcnotes_core::renamed::advised_span;
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Error, ErrorCode, Result, entry, session};
use rusqlite::Connection;
use serde_json::{Value, json};

/// What one part gave a read that joins them.
pub struct Read<T> {
    /// The part, or `None` for a workspace that isn't linked.
    pub part: Option<Part>,
    pub value: T,
}

impl<T> Read<T> {
    /// The other machine's part it came from, if one.
    pub fn other(&self) -> Option<&Part> {
        self.part.as_ref().filter(|part| !part.is_here())
    }
}

/// What every part gave, this machine's own first, and the group they make,
/// or none for a workspace that isn't linked.
pub struct Joined<T> {
    pub reads: Vec<Read<T>>,
    pub group: Option<Group>,
    /// Which entries are merged into others, so a list leaves them out.
    pub merges: Merges,
}

impl<T> Joined<T> {
    /// Adds the parts, with how old each is, to a list's JSON and text.
    pub fn describe(&self, data: &mut Value, text: &mut String) {
        if let Some(group) = &self.group {
            data["linked"] = group.data();
            text.push_str(&format!("\n\n{}", group.text()));
        }
    }

    /// Whether a list leaves out `read`'s entry `id`, as merged into
    /// another, adding both references to `away` when it does.
    pub fn merged_away(&self, read: &Read<T>, id: &str, away: &mut Vec<(String, String)>) -> bool {
        let Some(part) = &read.part else {
            return false;
        };
        let Some(kept) = self.merges.kept(part, id) else {
            return false;
        };
        away.push((part.reference(Target::Entry(id.to_owned())), kept));
        true
    }

    /// Says in a list which entries it leaves out as merged into others.
    pub fn describe_away(&self, away: &[(String, String)], data: &mut Value, text: &mut String) {
        if away.is_empty() {
            return;
        }
        let named: Vec<String> = away
            .iter()
            .take(5)
            .map(|(entry, kept)| format!("{entry} into {kept}"))
            .collect();
        let more = match away.len() - named.len() {
            0 => String::new(),
            more => format!(", and {more} more"),
        };
        text.push_str(&format!(
            "\n\nNot listed, merged into others: {}{more}",
            named.join(", ")
        ));
        data["merged_away"] = away
            .iter()
            .map(|(entry, kept)| json!({"reference": entry, "into": kept}))
            .collect();
    }
}

impl Context {
    /// Runs `f` in this checkout's workspace, and, when it's linked and no
    /// `--machine` names one part, in each other machine's too, with that
    /// machine as the one whose work is read. A part that has no such
    /// session, entry, workflow, or status as the read names is left out,
    /// unless none has it; one that can't be read now is left out with a
    /// notice. This machine's own entry that was removed for good refuses the
    /// read (prune-old-work FR-017).
    pub fn each_part<T>(
        &mut self,
        mut f: impl FnMut(&Connection, &Workspace) -> Result<T>,
    ) -> Result<Joined<T>> {
        let group = self.joined()?;
        let own = self.read(&mut f);
        let Some(group) = group else {
            return Ok(Joined {
                reads: vec![Read {
                    part: None,
                    value: own?,
                }],
                group: None,
                merges: Merges::default(),
            });
        };
        if let Some(unread) = group.unread_line() {
            self.notice(unread);
        }
        let mut reads = Vec::new();
        let mut missing = None;
        match own {
            Ok(value) => reads.push(Read {
                part: group.own().cloned(),
                value,
            }),
            // This machine's entry, removed for good, is still what the ID
            // names here, whatever another machine calls by it.
            Err(error) if error.code == ErrorCode::EntryRemoved => return Err(error),
            Err(error) if names_nothing(error.code) => missing = Some(error),
            Err(error) => return Err(error),
        }
        let reader = holders::reader();
        for part in group.others() {
            holders::set_reader(part.machine.clone());
            match part.read(&mut f) {
                Ok(value) => reads.push(Read {
                    part: Some(part.clone()),
                    value,
                }),
                Err(error) if names_nothing(error.code) => {}
                Err(error) => self.notice(format!(
                    "{}'s part couldn't be read now, so it's left out: {}",
                    part.machine_name(),
                    error.message
                )),
            }
        }
        holders::set_reader(reader);
        match missing {
            Some(error) if reads.is_empty() => Err(error),
            _ => Ok(Joined {
                reads,
                merges: group.merges()?,
                group: Some(group),
            }),
        }
    }
}

/// Whether a refusal only says that a part has nothing by the name given.
fn names_nothing(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::SessionNotFound
            | ErrorCode::EntryNotFound
            | ErrorCode::EntryRemoved
            | ErrorCode::WorkflowNotFound
            | ErrorCode::StatusNotFound
    )
}

/// The JSON of `items` from `part`, each marked with its machine and
/// reference ([`Part::mark`]) when the workspace is linked.
pub fn marked(
    part: Option<&Part>,
    items: Value,
    target: impl Fn(&Value) -> Option<Target>,
) -> Vec<Value> {
    let Value::Array(mut items) = items else {
        return Vec::new();
    };
    if let Some(part) = part {
        for item in &mut items {
            if let Some(target) = target(item) {
                part.mark(item, target);
            }
        }
    }
    items
}

/// The entry an item's `key` names, as a reference's target.
pub fn entry_in(item: &Value, key: &str) -> Option<Target> {
    item[key].as_str().map(|id| Target::Entry(id.to_owned()))
}

/// The session an item's `key` names, as a reference's target.
pub fn session_in(item: &Value, key: &str) -> Option<Target> {
    item[key]
        .as_str()
        .map(|name| Target::Session(name.to_owned()))
}

/// The ID a read of one entry names, or the name a read of one session
/// does.
enum Named<'c> {
    Entry(&'c mut String),
    Session(&'c mut String),
}

fn named(command: &mut Command) -> Option<Named<'_>> {
    Some(match command {
        Command::Entry(
            EntryCommand::Show { entry, .. }
            | EntryCommand::Transitions { entry }
            | EntryCommand::History { entry }
            | EntryCommand::Diff { entry, .. },
        ) => Named::Entry(entry),
        Command::Entry(EntryCommand::HumanNote(args)) if args.command.is_none() => {
            Named::Entry(args.entry.as_mut()?)
        }
        Command::Session(SessionCommand::Show { name }) => Named::Session(name),
        _ => return None,
    })
}

/// Whether `part` has the entry or session `target` names. This machine's
/// own has an entry that was removed for good too, so the read is refused
/// instead of answered with another machine's.
fn has(part: &Part, target: &Target) -> bool {
    part.read(|tx, workspace| {
        Ok(match target {
            Target::Entry(id) => match entry::get(tx, workspace, id) {
                Ok(_) => true,
                Err(error) => part.is_here() && error.code == ErrorCode::EntryRemoved,
            },
            Target::Session(name) => session::find(tx, workspace, name).is_ok(),
            _ => false,
        })
    })
    .unwrap_or(false)
}

/// Checks that `--session` on a read with no use for it names a session, and
/// takes the flag off, so the read prints what it prints without it
/// (agent-paper-cuts FR-050). The session may be in the workspace the command
/// runs in or names, with `--workspace` or a reference, or in another part
/// of a linked one, as a read that filters by it takes it. A reference names
/// its own workspace, so it's read in a checkout with none, or with one that
/// was deleted, too.
pub fn check_session(command: &mut Command, ctx: &mut Context) -> Result<()> {
    let Some(name) = ctx.session_flag.take() else {
        return Ok(());
    };
    let find =
        |tx: &Connection, workspace: &Workspace| session::find(tx, workspace, &name).map(|_| ());
    let Err(error) = ctx.read(find) else {
        return Ok(());
    };
    let nowhere = matches!(
        error.code,
        ErrorCode::NotInWorkspace
            | ErrorCode::WorkspaceNotInitialised
            | ErrorCode::WorkspaceDeleted
    );
    if !nowhere && error.code != ErrorCode::SessionNotFound {
        return Err(error);
    }
    let argument = match command {
        Command::Show(args) => Some(args.reference.clone()),
        _ => named(command).map(|(Named::Entry(name) | Named::Session(name))| name.clone()),
    };
    let named_there = argument
        .filter(|argument| argument.starts_with(reference::PREFIX))
        .map(|argument| reference::parse(&argument))
        .transpose()?
        // A global or harness instruction's reference names no workspace.
        .filter(|parsed| !parsed.workspace.is_empty());
    if let Some(parsed) = named_there {
        let held = Holdings::read(&orcnotes_core::store::data_dir()?)?;
        let find = |tx: &Connection| find(tx, &workspace::find_by_name(tx, &parsed.workspace)?);
        let there = match held.resolve(&parsed)?.holder {
            Holder::Copy(copy) => copy.open()?.read(find),
            Holder::Here => ctx.read_this_machine(find),
        };
        return there.map_err(|there| if nowhere { there } else { error });
    }
    if nowhere {
        return Err(error);
    }
    let Some(group) = ctx.joined()? else {
        return Err(error);
    };
    if group.others().any(|part| part.read(find).is_ok()) {
        return Ok(());
    }
    // The session may be in a copy that can't be read now.
    if let Some(unread) = group.unread_line() {
        ctx.notice(unread);
    }
    Err(error)
}

/// Points a read of one entry or session at the part of a linked workspace
/// that has it: the one its reference names, or, for an ID or a name this
/// machine's own hasn't, the only other part that does. One that's in
/// several parts reads this machine's own, with a notice giving the others'
/// references.
pub fn redirect(command: &mut Command, ctx: &mut Context) -> Result<()> {
    if ctx.reading().is_some() {
        return Ok(());
    }
    let (name, is_entry) = match named(command) {
        Some(Named::Entry(name)) => (name, true),
        Some(Named::Session(name)) => (name, false),
        None => return Ok(()),
    };
    if name.starts_with(reference::PREFIX) {
        let parsed = reference::parse(name)?;
        let wanted = match (&parsed.target, is_entry) {
            (Target::Entry(id), true) => id.clone(),
            (Target::Session(session), false) => session.clone(),
            _ => return Ok(()),
        };
        let held = Holdings::read(&orcnotes_core::store::data_dir()?)?;
        match held.resolve(&parsed)?.holder {
            Holder::Copy(copy) => {
                ctx.read_from(copy);
                ctx.workspace_flag = Some(parsed.workspace);
            }
            Holder::Here => read_here(ctx, &parsed.workspace, name)?,
        }
        *name = wanted;
        return Ok(());
    }
    // A checkout with no workspace, or a bad `--workspace`, is refused by
    // the read itself.
    let Ok(Some(group)) = ctx.joined() else {
        return Ok(());
    };
    let target = if is_entry {
        Target::Entry(name.clone())
    } else {
        Target::Session(name.clone())
    };
    let others: Vec<&Part> = group.others().filter(|part| has(part, &target)).collect();
    let references = || -> Vec<String> {
        others
            .iter()
            .map(|part| advised_span("orcnotes show {}", &[&part.reference(target.clone())]))
            .collect()
    };
    if others.is_empty() {
        return Ok(());
    }
    if group.own().is_some_and(|own| has(own, &target)) {
        ctx.notice(format!(
            "this is this machine's own '{name}'; {} also {} one: {}",
            machines(&others),
            if others.len() == 1 { "has" } else { "have" },
            and(&references())
        ));
        return Ok(());
    }
    match others.as_slice() {
        [part] => {
            if let Holder::Copy(copy) = &part.holder {
                ctx.read_from(copy.clone());
                ctx.workspace_flag = Some(part.workspace.name.clone());
            }
            Ok(())
        }
        _ => Err(Error::new(
            ErrorCode::ReferenceAmbiguous,
            format!(
                "{} each have a '{name}'; read the one you mean with {}",
                machines(&others),
                and(&references())
            ),
        )),
    }
}

/// Makes the read that `reference` names read this machine's own workspace
/// `name`: this checkout's, or, outside any repository, the one named. In a
/// checkout of another workspace it's refused, since the short ID there is
/// another entry's.
fn read_here(ctx: &mut Context, name: &str, reference: &str) -> Result<()> {
    let named = Locator::Named(name.to_owned());
    let meant = ctx.read_db(|tx| workspace::find(tx, &named))?;
    match ctx.read(|_, workspace| Ok(workspace.id)) {
        Ok(id) if id == meant.id => Ok(()),
        Err(error) if error.code == ErrorCode::NotInWorkspace => {
            ctx.workspace_flag = Some(meant.name);
            Ok(())
        }
        _ => Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{reference} is in the workspace '{}', which isn't this checkout's; read it with {}, or run this in a checkout of '{}'",
                meant.name,
                advised_span("orcnotes show {}", &[&reference]),
                meant.name,
            ),
        )
        .with_details(json!({"workspace": meant.name, "reference": reference}))),
    }
}

fn machines(parts: &[&Part]) -> String {
    let names: Vec<String> = parts
        .iter()
        .map(|part| part.machine_name().to_owned())
        .collect();
    and(&names)
}

/// What a write refused because this machine's part has no such entry or
/// session says instead, when another machine's part of the project has it:
/// whose it is, and what to do. `None` when none does.
pub fn elsewhere(error: &Error, command: &Command, ctx: &mut Context) -> Option<Error> {
    let target = match error.code {
        ErrorCode::EntryNotFound => {
            Target::Entry(error.details.as_ref()?["entry"].as_str()?.to_owned())
        }
        ErrorCode::SessionNotFound => Target::Session(match command {
            Command::Session(
                SessionCommand::Resume { name, .. }
                | SessionCommand::Close { name }
                | SessionCommand::Reopen { name, .. }
                | SessionCommand::Delete { name, .. }
                | SessionCommand::Restore { name, .. },
            ) => name.clone(),
            // The one of them the refusal names.
            Command::Session(SessionCommand::Keep { names, .. }) => names
                .iter()
                .find(|name| error.message.contains(&format!("'{name}'")))?
                .clone(),
            _ => ctx.session_flag.clone()?,
        }),
        _ => return None,
    };
    let group = ctx.joined().ok()??;
    let (part, target) = match &target {
        Target::Entry(name) if name.starts_with(reference::PREFIX) => {
            let parsed = reference::parse(name).ok()?;
            let part = group.parts.iter().find(|part| {
                part.workspace.name == parsed.workspace
                    && match &parsed.machine {
                        Some(machine) => part.machine_name().eq_ignore_ascii_case(machine),
                        None => part.is_here(),
                    }
            })?;
            (part, parsed.target)
        }
        _ => (
            group.others().find(|part| has(part, &target))?,
            target.clone(),
        ),
    };
    let reference = part.reference(target.clone());
    let machine = part.machine_name();
    let (code, message) = match &target {
        Target::Entry(id) if part.is_here() => (
            ErrorCode::InvalidInput,
            format!("{reference} is this machine's own entry; name it as {id}"),
        ),
        Target::Entry(id) => (
            ErrorCode::EntryOnOtherMachine,
            format!(
                "{id} is {machine}'s entry, read-only here, so nothing was changed; read it with {}. To carry it on here, run {}; to change it where it is, ask the agent on {machine}",
                advised_span("orcnotes show {}", &[&reference]),
                advised_span(
                    "orcnotes entry adopt {} --session <name> --reason '<why>'",
                    &[&reference]
                )
            ),
        ),
        Target::Session(name) => (
            ErrorCode::SessionOnOtherMachine,
            format!(
                "the session '{name}' is {machine}'s, which alone writes in it, so nothing was changed; read it with {}, and work here in a session of your own: {}",
                advised_span("orcnotes show {}", &[&reference]),
                advised_span("orcnotes session start <name> --harness <harness>", &[])
            ),
        ),
        _ => return None,
    };
    Some(Error::new(code, message).with_details(json!({
        "machine": part.machine,
        "reference": reference,
    })))
}
