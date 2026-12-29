//! The `orcnotes` CLI: the only way agents use Orc Notes. Every command prints
//! readable text, or one JSON object with `--json` (ADR 0004).

use orcnotes::{advice, cli, commands, context, misplaced, only_reads, output, proof, skill};
use orcnotes_core::refused_write;
use orcnotes_core::renamed::{advised_span, code_span};

use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let json = args.iter().any(|arg| arg == "--json");
    let words = words_of(&args);
    let parsed = cli::Cli::command()
        .try_get_matches_from(&args)
        .and_then(|matches| Ok((cli::Cli::from_arg_matches(&matches)?, matches)))
        .and_then(|(cli, matches)| match cli::usage_error(&cli) {
            Some(error) => Err(error),
            None => Ok((cli, matches)),
        });
    let (cli, matches) = match parsed {
        Ok(parsed) => parsed,
        Err(error) => {
            // Only help needs the tree that says what a flag does on each
            // command, which takes longer to build.
            let error = match error.kind() {
                ErrorKind::DisplayHelp => cli::tree_for_help()
                    .try_get_matches_from(&args)
                    .err()
                    .unwrap_or(error),
                _ => error,
            };
            return match error.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    let text = error.render().to_string();
                    let quoted = proof::quoted(&text);
                    let printed = if quoted == text {
                        error.print()
                    } else {
                        write!(std::io::stdout(), "{quoted}")
                    };
                    match printed {
                        Ok(()) => ExitCode::SUCCESS,
                        Err(failure) => output::output_failed(&failure),
                    }
                }
                _ => {
                    log_usage_error(&words);
                    let text = proof::unread(&error, &words).unwrap_or_else(|| {
                        let error = misplaced::explain(error, &words);
                        proof::quoted(&error.render().to_string())
                    });
                    output::usage_error(&text, json)
                }
            };
        }
    };
    // An environment variable from before the rename, refused before any
    // folder is read, so one meant to isolate a run can't fall through to
    // the real data folder (rename track FR-006).
    if let Err(error) = orcnotes_core::renamed::ensure_no_renamed_variables() {
        return refuse(cli.command.kind(), error, cli.json, &[], None);
    }
    // Before anything else, so a build that isn't the installed CLI never
    // reads or writes real data (FR-005). `--help` and `--version` return above.
    if let Err(error) = skill::ensure_installed_cli() {
        return refuse(cli.command.kind(), error, cli.json, &[], None);
    }
    // Only the installed CLI, or a build pointed at other folders, reaches
    // the data folder, so a branch build never moves the real one (rename
    // track FR-004). The command that moves it says so once.
    let (data_dir, data_moved, mut notices) = match orcnotes_core::store::data_dir_resolving_move()
    {
        Ok((dir, Some(moved))) => {
            let notice = format!(
                "moved your data from before the rename to {}, from {}; the untouched original is at {}",
                moved.to.display(),
                moved.from.display(),
                moved.backup.display()
            );
            (dir, Some(moved), vec![notice])
        }
        Ok((dir, None)) => (dir, None, Vec::new()),
        // The move knows whether it changed anything, whatever the command.
        Err(error) => {
            let changed = changed_by(&error);
            return output::emit(Err(error.into()), cli.json, &[], None, changed);
        }
    };
    let data_moved = data_moved.as_ref();
    // Every refusal from here on is kept in the refusal log (FR-058). A
    // command only a person completes logs its refusals with no locator, so
    // the row names no workspace (workspace-delete FR-002).
    let command = cli::command_name(&matches);
    let locate = cli.command.kind() != cli::Kind::Person;
    // Every command printed from here on runs where this one was told to
    // work (agent-paper-cuts FR-020).
    orcnotes::place::set(&cli);
    // The session a write names, whose refusal here changed nothing, so its
    // next command says so (agent-paper-cuts FR-012).
    let writes = cli.command.kind() == cli::Kind::Write;
    let named = cli.names_session().map(str::to_owned);
    let log = |code: orcnotes_core::ErrorCode| {
        log_refusal(
            &data_dir,
            code.as_str(),
            &command,
            cli.session.as_deref(),
            cli.workspace.as_deref(),
            None,
            locate,
        );
        if writes {
            mark_refused_write(
                &data_dir,
                code.as_str(),
                &command,
                named.as_deref(),
                cli.workspace.as_deref(),
            );
        }
    };
    // An argument passed and ignored is refused (FR-011), but for a session
    // a read only checks, below.
    if cli.session.is_some()
        && let Some(why) = cli.command.refuses_session()
    {
        let error = orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::InvalidInput,
            format!("--session isn't used here: {why}; run the command without --session"),
        );
        log(error.code);
        return refuse(cli.command.kind(), error, cli.json, &notices, data_moved);
    }
    // `--for` only means something to a session write (FR-052).
    if !cli.carry_out.is_empty()
        && let Some(why) = cli.command.refuses_carry_out()
    {
        // The advice names the session the command was given, when it was.
        let why = why.replace(
            "{ack}",
            &match &cli.session {
                Some(session) => {
                    advised_span("orcnotes instructions ack <id> --session {}", &[session])
                }
                None => advised_span("orcnotes instructions ack <id> --session <name>", &[]),
            },
        );
        let error = orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::InvalidInput,
            format!("--for isn't used here: {why}; run the command without --for"),
        );
        log(error.code);
        return refuse(cli.command.kind(), error, cli.json, &notices, data_moved);
    }
    let session = cli.session.clone();
    let workspace = cli.workspace.clone();
    let log = |code: orcnotes_core::ErrorCode| {
        log_refusal(
            &data_dir,
            code.as_str(),
            &command,
            session.as_deref(),
            workspace.as_deref(),
            None,
            locate,
        );
        if writes {
            mark_refused_write(
                &data_dir,
                code.as_str(),
                &command,
                named.as_deref(),
                workspace.as_deref(),
            );
        }
    };
    let mut cli = cli;
    // `--machine` on `instructions add` and `edit` names the machine the
    // instruction applies on, not a copy to read (sync-service FR-032).
    if cli.command.scopes_machine() {
        let machine = cli.machine.take();
        cli.command.take_scope_machine(machine);
    }
    let mut ctx = context::Context::new(&cli, command.clone());
    let kind = cli.command.kind();
    // One network budget for the whole command, started by its first
    // network step and shared by every step after it (sync-service FR-038).
    let network = orcnotes_sync_client::Budget::per_command();
    // The CLI catches up before a command when no app is live, within the
    // budget, so what it reads and writes is current (sync-service FR-021).
    // The `sync`, `skills`, and `update` commands do their own syncing or
    // none.
    if kind != cli::Kind::Skills
        && let Ok(files) = orcnotes_core::sync::settings::Files::default_location()
    {
        // These tell of this machine's own work, whichever copy the command
        // reads.
        let before = || orcnotes::copies::before_command(&files, &network);
        notices.extend(if cli.machine.is_some() {
            orcnotes_core::place::elsewhere(before)
        } else {
            before()
        });
    }
    // `--machine` reads another machine's read-only copy, and only the
    // reads that name a workspace take it (sync-service FR-028).
    let mut reader = orcnotes::holders::this_machine(&data_dir);
    if let Some(machine) = &cli.machine {
        let chosen = if cli.command.takes_machine() {
            orcnotes::holders::Holdings::read(&data_dir).and_then(|held| held.machine(machine))
        } else {
            Err(orcnotes_core::Error::new(
                orcnotes_core::ErrorCode::InvalidInput,
                format!(
                    "--machine isn't used here: it reads another machine's read-only copy, so only reads that name a workspace take it ({}); run the command without --machine, on {machine} to change its work",
                    MACHINE_READS
                ),
            ))
        };
        match chosen {
            Ok(orcnotes::holders::Holder::Copy(copy)) => {
                reader = Some(copy.machine.clone());
                ctx.read_from(copy);
            }
            Ok(orcnotes::holders::Holder::Here) => {}
            Err(error) => {
                log(error.code);
                return refuse(cli.command.kind(), error, cli.json, &notices, data_moved);
            }
        }
    }
    orcnotes::holders::set_reader(reader.clone());
    // A write records what it meant, on a connected machine (sync-service
    // FR-015). Its files and standard input are read once, here, so the
    // operation holds what the command read.
    if orcnotes::operations::map::records(&cli.command) {
        match orcnotes::operations::prepare(&mut cli.command) {
            Ok(prepared) => ctx.record_as(cli.command.clone(), prepared),
            Err(error) => {
                log(error.code);
                return refuse(cli.command.kind(), error, cli.json, &notices, data_moved);
            }
        }
    }
    // The `skills` commands handle the installed copy themselves, and a
    // command only a person completes needs no skill.
    let refreshes = match kind {
        cli::Kind::Skills | cli::Kind::Person => Vec::new(),
        cli::Kind::Read | cli::Kind::Write => skill::refresh(),
    };
    if kind == cli::Kind::Write
        && let Err(error) = commands::skills::ensure_in_order(&mut ctx, &cli.command, &refreshes)
    {
        // The refusal stands in for the refresh's notice.
        log(error.code);
        return refuse(cli.command.kind(), error, cli.json, &notices, data_moved);
    }
    // A machine the admin removed from the sync service refuses writes
    // until it disconnects or connects again, which `sync` commands do: they
    // aren't writes (sync-service FR-012).
    if kind == cli::Kind::Write
        && let Err(error) = orcnotes_core::sync::settings::Files::default_location()
            .and_then(|files| orcnotes_core::sync::settings::ensure_not_removed(&files))
    {
        log(error.code);
        return refuse(cli.command.kind(), error, cli.json, &notices, data_moved);
    }
    let refreshed = |refresh: &skill::Refresh| matches!(refresh, skill::Refresh::Refreshed(_));
    let acknowledged = refreshes.iter().any(refreshed)
        && commands::skills::acknowledged(&mut ctx).unwrap_or(false);
    notices.extend(skill::notices(&refreshes, acknowledged));
    // A read of one entry or session of a linked workspace goes to the part
    // that has it (sync-service FR-056).
    let checked = if cli.command.only_checks_session() {
        orcnotes::joined::check_session(&mut cli.command, &mut ctx)
    } else {
        Ok(())
    };
    let redirected = checked.and_then(|()| orcnotes::joined::redirect(&mut cli.command, &mut ctx));
    let mut result = match redirected {
        Ok(()) => {
            if let Some(copy) = ctx.reading() {
                reader = Some(copy.machine.clone());
                orcnotes::holders::set_reader(reader.clone());
            }
            commands::run(&cli.command, &mut ctx)
        }
        Err(error) => Err(error.into()),
    };
    // A `sync`, `skills`, or `update` command works in several steps, and its
    // refusal says itself when none of them changed anything
    // (agent-paper-cuts FR-010).
    let changed = match kind {
        cli::Kind::Skills => match &result {
            Err(failure) => changed_by(&failure.error),
            Ok(_) => output::Changed::MaybeSomething,
        },
        cli::Kind::Read | cli::Kind::Write | cli::Kind::Person => ctx.changed(),
    };
    // A write naming another machine's entry or session says whose it is.
    if let Err(failure) = &mut result
        && kind == cli::Kind::Write
        && let Some(error) = orcnotes::joined::elsewhere(&failure.error, &cli.command, &mut ctx)
    {
        failure.error = error;
    }
    // Once a day, a machine on no sync service removes the work deleted long
    // ago, after a write, which it never fails (prune-old-work FR-015).
    if result.is_ok()
        && kind == cli::Kind::Write
        && ctx.committed()
        && let Err(error) = orcnotes_core::sync::settings::Files::default_location()
            .and_then(|files| orcnotes_core::removal::remove_daily(ctx.store()?, &files))
    {
        ctx.log(format!("removing deleted work: {}", error.message));
    }
    // Once a day, after a write, which it never fails, the old backups go
    // (prune-old-work FR-018).
    if result.is_ok() && kind == cli::Kind::Write && ctx.committed() {
        let left = ctx.store().map(orcnotes::copies::prune_backups);
        for why in left.unwrap_or_default() {
            ctx.log(format!("old backups: {why}"));
        }
    }
    // Another machine merged one of this machine's entries: said once, after
    // a write, which it never fails (sync-service FR-065).
    if result.is_ok() && ctx.committed() {
        match orcnotes::consolidate::news(&mut ctx) {
            Ok(news) => notices.extend(news),
            Err(error) => ctx.log(format!("merged entries: {}", error.message)),
        }
    }
    notices.extend(ctx.take_notices());
    if let Ok(output) = &mut result {
        if let Some(machine) = &reader {
            orcnotes::holders::fill_owners(&mut output.data, machine);
        }
        if let Some(copy) = ctx.reading() {
            output.held_on = Some((copy.held_on(), copy.line()));
        }
    }
    // The session's next command that succeeds says which of its writes were
    // refused since it was last told (agent-paper-cuts FR-012). Another
    // machine's session has no marker here.
    let refused = match &named {
        Some(named)
            if result.is_ok()
                && matches!(kind, cli::Kind::Read | cli::Kind::Write)
                && ctx.reading().is_none() =>
        {
            ctx.read(|tx, workspace| refused_write::pending(tx, workspace, named))
                .unwrap_or_default()
        }
        _ => None,
    };
    notices.extend(refused.as_ref().map(refused_write::Marker::notice));
    // A workspace only another machine holds is that machine's
    // (sync-service FR-028): a read names `--machine`, a write runs there.
    if let Err(failure) = &mut result
        && failure.error.code == orcnotes_core::ErrorCode::WorkspaceNotFound
        && cli.machine.is_none()
        && let Some(name) = failure
            .error
            .details
            .as_ref()
            .and_then(|details| details["workspace"].as_str())
            .map(str::to_owned)
        && let Ok(held) = orcnotes::holders::Holdings::read(&data_dir)
    {
        // A refusal that names the machine it asked, as for a reference
        // naming one, stands: no other machine's copy answers for it.
        let asked = failure
            .error
            .details
            .as_ref()
            .and_then(|details| details["machine"].as_str())
            .map(str::to_owned);
        let rebuilding: Vec<_> = held
            .rebuilding
            .iter()
            .filter(|machine| asked.as_ref().is_none_or(|asked| *asked == machine.name))
            .collect();
        let deletes = matches!(
            cli.command,
            cli::Command::Workspace(cli::WorkspaceCommand::Delete { .. })
        );
        if deletes {
            if let Ok(found) = held.deletable_elsewhere(&name) {
                refuse_delete_elsewhere(&mut failure.error, &name, found, held.resumable);
            }
        } else if let Some(copy) = asked
            .is_none()
            .then(|| held.owner_elsewhere(&name).ok().flatten())
            .flatten()
        {
            failure.error = on_other_machine(&args, &cli.command, &name, &copy.machine.name);
        } else {
            refuse_rebuilding(&mut failure.error, &rebuilding, held.resumable);
        }
    }
    // A checkout with no workspace here whose Git remote another machine's
    // workspace is for joins it with `workspace link` (sync-service FR-039).
    if let Err(failure) = &mut result
        && failure.error.code == orcnotes_core::ErrorCode::WorkspaceNotInitialised
        && let Some(root) = std::env::current_dir()
            .ok()
            .and_then(|cwd| orcnotes::link::checkout_root(&cwd))
        && let Ok(held) = orcnotes::holders::Holdings::read(&data_dir)
        && let Some(error) = orcnotes::link::not_linked(&held, &root)
    {
        failure.error = error;
    }
    // A write that committed sends what this machine queued, within what's
    // left of the command's network budget; a service that doesn't answer
    // leaves it queued, and says so
    // (sync-service FR-017). A person's delete sends too, so the other
    // machines learn of it (workspace-delete FR-004).
    if matches!(kind, cli::Kind::Write | cli::Kind::Person)
        && let Ok(output) = &mut result
    {
        drop(ctx);
        output.sync = Some(
            orcnotes_core::sync::settings::Files::default_location()
                .map(|files| orcnotes_sync_client::send::after_write(&files, &network))
                .unwrap_or_else(|error| {
                    orcnotes_sync_client::send::Report::queued_because(error.message)
                }),
        );
    }
    if let Err(failure) = &mut result
        && failure.error.code == orcnotes_core::ErrorCode::ReferenceSchemeRenamed
    {
        failure.error.message = renamed_reference_advice(&args, &failure.error.message);
    }
    if let Err(failure) = &mut result
        && failure.error.code == orcnotes_core::ErrorCode::WorkspaceRenamed
    {
        // The machine whose copy was read, when it isn't this one: a
        // reference that names none has to name it now, since this machine's
        // own workspace may have the new name (#403).
        let this = orcnotes::holders::this_machine(&data_dir).map(|this| this.id);
        let elsewhere = orcnotes::holders::reader().filter(|read| Some(&read.id) != this.as_ref());
        failure.error.message = renamed_workspace_advice(
            &args,
            &failure.error,
            elsewhere.as_ref().map(|machine| machine.name.as_str()),
        );
    }
    if let Err(failure) = &mut result {
        let hold = failure.error.hold.clone();
        if let Some(hold) = &hold {
            let repeated = session.as_deref().is_some_and(|session| {
                hold_seen(
                    &data_dir,
                    session,
                    workspace.as_deref(),
                    &failure.error,
                    hold,
                )
            });
            mark_repeat(&mut failure.error, hold, repeated);
        }
        // A former name's refusal counts in the renamed workspace's retro,
        // wherever the name came from (workspace-rename FR-009).
        let now = (failure.error.code == orcnotes_core::ErrorCode::WorkspaceRenamed)
            .then(|| {
                failure.error.details.as_ref()?["now"]
                    .as_str()
                    .map(str::to_owned)
            })
            .flatten();
        log_refusal_in(
            &data_dir,
            failure.error.code.as_str(),
            &command,
            session.as_deref(),
            workspace.as_deref(),
            now.as_deref(),
            hold.as_ref().map(|hold| hold.fingerprint.as_str()),
            locate,
        );
        if writes && changed == output::Changed::Nothing {
            mark_refused_write(
                &data_dir,
                failure.error.code.as_str(),
                &command,
                named.as_deref(),
                workspace.as_deref(),
            );
        }
        // A write the context check refused printed the session's
        // instructions, which counts as the print `--have-all` needs; like
        // the refusal log's row, it's recorded once the write has rolled
        // back (agent-friction FR-009).
        if failure.error.code == orcnotes_core::ErrorCode::ContextCheck
            && failure
                .error
                .details
                .as_ref()
                .is_some_and(|details| details.get("instructions").is_some())
            && let Some(session) = session.as_deref()
        {
            let locator = std::env::current_dir()
                .ok()
                .and_then(|cwd| orcnotes_core::detect::locate(&cwd, workspace.as_deref()).ok());
            orcnotes_core::context_check::record_refused_print(
                &data_dir,
                locator.as_ref(),
                session,
            );
        }
    }
    let code = output::emit(result, cli.json, &notices, data_moved, changed);
    // Only a notice that was printed is cleared.
    if code == ExitCode::SUCCESS
        && let Some(refused) = &refused
    {
        refused_write::clear(&data_dir, refused);
    }
    code
}

/// What a refusal of something done in several steps says it changed.
fn changed_by(error: &orcnotes_core::Error) -> output::Changed {
    if error.unchanged {
        output::Changed::Nothing
    } else {
        output::Changed::MaybeSomething
    }
}

/// Refuses a command before it did anything. A `sync`, `skills`, or `update`
/// command's message says so too (agent-paper-cuts FR-010).
fn refuse(
    kind: cli::Kind,
    error: orcnotes_core::Error,
    json: bool,
    notices: &[String],
    data_moved: Option<&orcnotes_core::data_move::DataMoved>,
) -> ExitCode {
    let error = match kind {
        cli::Kind::Skills => error.as_unchanged(),
        cli::Kind::Read | cli::Kind::Write | cli::Kind::Person => error,
    };
    output::refuse(error, json, notices, data_moved)
}

/// The reads that take `--machine`, as its refusal lists them.
const MACHINE_READS: &str = "every read that names a workspace, with --workspace, but `show`, `session check`, and the instructions due in a session";

/// The refusal for a workspace only another machine holds: a read gets
/// the same command with `--machine`, a write the machine to run it on.
fn on_other_machine(
    args: &[std::ffi::OsString],
    command: &cli::Command,
    workspace: &str,
    machine: &str,
) -> orcnotes_core::Error {
    // Only a read that takes --machine is advised to add it (review round
    // 2, N2); any other command runs on the machine the workspace is on.
    let way_out = if command.takes_machine() {
        let mut words = proof::left_out(words_of(args));
        let flag = if machine.starts_with('-') {
            vec![format!("--machine={machine}")]
        } else {
            vec!["--machine".to_owned(), machine.to_owned()]
        };
        // After a `--` it would be read as a name (#407).
        let end = words.iter().position(|word| word == "--");
        let end = end.unwrap_or(words.len());
        words.splice(end..end, flag);
        format!(
            "this machine holds only its read-only copy; read it with {}",
            code_span(&advice::command(words))
        )
    } else if matches!(command, cli::Command::Init(_)) {
        // Run there, `init --from` would make the workspace there (review
        // round 1, L6).
        "this machine holds only its read-only copy, which a new workspace can't be made from yet; make it from one of this machine's workspaces, or from the baseline without --from".to_owned()
    } else {
        format!(
            "this machine holds only its read-only copy, so its work changes only on {machine}; run this there, or ask the agent working on {machine}"
        )
    };
    orcnotes_core::Error::new(
        orcnotes_core::ErrorCode::WorkspaceOnOtherMachine,
        format!("the workspace '{workspace}' belongs to {machine}; {way_out}"),
    )
    .with_details(serde_json::json!({"workspace": workspace, "machine": machine}))
}

/// Says in `error`, a workspace that wasn't found, that a copy in
/// `rebuilding` may hold it: never that a workspace is missing that an agent
/// might then make anew (review round 3 of #132, L1). While this machine can
/// resume the rebuild it's busy; otherwise `sync now` would refuse, so the
/// refusal stays and names the copies being rebuilt (review of #133, L-b).
fn refuse_rebuilding(
    error: &mut orcnotes_core::Error,
    rebuilding: &[&orcnotes::holders::Machine],
    resumable: bool,
) {
    let Some(first) = rebuilding.first() else {
        return;
    };
    if resumable {
        *error = orcnotes::holders::being_rebuilt(&first.name, true);
        return;
    }
    let names: Vec<&str> = rebuilding.iter().map(|one| one.name.as_str()).collect();
    error.message.push_str(&format!(
        "; the copy of {} here is being rebuilt and may hold it, which resumes once this machine is connected to the sync service again",
        names.join(", ")
    ));
    if let Some(details) = error.details.as_mut() {
        details["rebuilding"] = serde_json::json!(rebuilding);
    }
}

/// Turns `error`, that this machine has no workspace `name`, into the refusal
/// of a person's `workspace delete` for where the name was found. Only a
/// person gets here, after `HUMAN_ONLY`. It gives no command that deletes,
/// for an agent that finds a terminal (agent-paper-cuts FR-022).
fn refuse_delete_elsewhere(
    error: &mut orcnotes_core::Error,
    name: &str,
    found: orcnotes::holders::Elsewhere,
    resumable: bool,
) {
    use orcnotes::holders::{Elsewhere, Unsure};
    let (machines, which, now, unsure) = match found {
        Elsewhere::Nowhere => return,
        Elsewhere::Unknown(unsure) => {
            refuse_rebuilding(
                error,
                &unsure.rebuilding.iter().collect::<Vec<_>>(),
                resumable,
            );
            name_unread(error, &unsure, &format!("the workspace '{name}'"));
            return;
        }
        Elsewhere::Now { on, unsure } => {
            let machines: Vec<String> = on.into_iter().map(|machine| machine.name).collect();
            let which = match machines.as_slice() {
                [machine] => format!("the workspace '{name}' belongs to {machine}"),
                several => format!(
                    "{} each have a workspace named '{name}'",
                    several.join(" and ")
                ),
            };
            (machines, which, None, unsure)
        }
        Elsewhere::Formerly(on) => {
            let which = match on.as_slice() {
                [(machine, now)] => format!(
                    "the workspace '{name}' is now named '{now}' and belongs to {}",
                    machine.name
                ),
                several => {
                    let each: Vec<String> = several
                        .iter()
                        .map(|(machine, now)| format!("'{now}' on {}", machine.name))
                        .collect();
                    format!("'{name}' is a former name of {}", each.join(" and of "))
                }
            };
            let (machines, names): (Vec<_>, Vec<_>) = on
                .into_iter()
                .map(|(machine, now)| (machine.name, now))
                .unzip();
            (machines, which, names.into_iter().next(), Unsure::default())
        }
    };
    let mut details = serde_json::json!({"workspace": name, "machine": machines[0]});
    let (copies, one) = if let [machine] = machines.as_slice() {
        if let Some(now) = now {
            details["now"] = serde_json::json!(now);
        }
        ("its read-only copy", format!("it, on {machine}"))
    } else {
        details["machines"] = serde_json::json!(machines);
        (
            "read-only copies of them",
            "one, on its own machine".to_owned(),
        )
    };
    *error = orcnotes_core::Error::new(
        orcnotes_core::ErrorCode::WorkspaceOnOtherMachine,
        format!(
            "{which}; this machine holds only {copies}, so only the user can delete {one}: in their own terminal there, or in the Orc Notes app there under Settings › Workspaces"
        ),
    )
    .with_details(details);
    // The person deletes for good there, so they're told of every machine
    // that may have one too.
    let too = format!("a workspace '{name}' too");
    for machine in &unsure.rebuilding {
        error.message.push_str(&format!(
            "; the copy of {} here is being rebuilt and may hold {too}",
            machine.name
        ));
    }
    if !unsure.rebuilding.is_empty()
        && let Some(details) = error.details.as_mut()
    {
        details["rebuilding"] = serde_json::json!(unsure.rebuilding);
    }
    name_unread(error, &unsure, &too);
}

/// Adds to `error` each machine whose copy can't be read or isn't here yet,
/// which may have `what`, and lists them in `details.unread`.
fn name_unread(error: &mut orcnotes_core::Error, unsure: &orcnotes::holders::Unsure, what: &str) {
    for (machine, why) in &unsure.unread {
        error.message.push_str(&format!(
            "; the copy of {} here couldn't be read and may hold {what}: {why}",
            machine.name
        ));
    }
    for machine in &unsure.no_copy {
        error.message.push_str(&format!(
            "; no copy of {on}'s work is here yet, and {on} may have {what}",
            on = machine.name
        ));
    }
    let unread = unsure.unread.iter().map(|(machine, _)| machine);
    let unread: Vec<_> = unread.chain(&unsure.no_copy).collect();
    if !unread.is_empty()
        && let Some(details) = error.details.as_mut()
    {
        details["unread"] = serde_json::json!(unread);
    }
}

/// Whether the refusal log already holds a refusal in `session` with the
/// same code over the same hold: a repeat, which prints one line
/// (retro-findings FR-042). A log that can't be read finds none, so the
/// full advice prints.
fn hold_seen(
    data_dir: &Path,
    session: &str,
    workspace: Option<&str>,
    error: &orcnotes_core::Error,
    hold: &orcnotes_core::error::Hold,
) -> bool {
    let Ok(Some(conn)) = orcnotes_core::refusal::open_existing(data_dir) else {
        return false;
    };
    let workspace = std::env::current_dir()
        .ok()
        .and_then(|cwd| orcnotes_core::detect::locate(&cwd, workspace).ok())
        .and_then(|locator| orcnotes_core::workspace::find(&conn, &locator).ok())
        .map(|found| found.id);
    orcnotes_core::refusal::seen(
        &conn,
        workspace,
        session,
        error.code.as_str(),
        &hold.fingerprint,
    )
    .unwrap_or(false)
}

/// Gives a hold refusal `details.repeated`, and, for a repeat, the hold's
/// one line as its message: the full advice printed on the first refusal
/// under the same hold (retro-findings FR-042, FR-043).
fn mark_repeat(
    error: &mut orcnotes_core::Error,
    hold: &orcnotes_core::error::Hold,
    repeated: bool,
) {
    if let Some(details) = error
        .details
        .as_mut()
        .and_then(serde_json::Value::as_object_mut)
    {
        details.insert("repeated".to_owned(), serde_json::Value::Bool(repeated));
    }
    if repeated {
        error.message = hold.line.clone();
    }
}

/// Records a refusal in the refusal log of the database in `data_dir`,
/// finding the workspace from the folder the command ran in when `locate`
/// is set. It never fails and never changes the refusal (FR-059).
fn log_refusal(
    data_dir: &Path,
    code: &str,
    command: &str,
    session: Option<&str>,
    workspace: Option<&str>,
    hold: Option<&str>,
    locate: bool,
) {
    log_refusal_in(
        data_dir, code, command, session, workspace, None, hold, locate,
    );
}

/// [`log_refusal`], naming the workspace `renamed` by its name now, for a
/// refusal of one of its former names, which the folder's lookup can't
/// find. A command only a person completes, with `locate` unset, names no
/// workspace (workspace-delete FR-002).
#[allow(clippy::too_many_arguments)]
fn log_refusal_in(
    data_dir: &Path,
    code: &str,
    command: &str,
    session: Option<&str>,
    workspace: Option<&str>,
    renamed: Option<&str>,
    hold: Option<&str>,
    locate: bool,
) {
    let locator = match renamed {
        _ if !locate => None,
        Some(now) => Some(orcnotes_core::detect::Locator::Named(now.to_owned())),
        None => std::env::current_dir()
            .ok()
            .and_then(|cwd| orcnotes_core::detect::locate(&cwd, workspace).ok()),
    };
    orcnotes_core::refusal::record(
        data_dir,
        &orcnotes_core::refusal::Refusal {
            code,
            command,
            locator: locator.as_ref(),
            session,
            hold,
        },
    );
}

/// Counts a write that was refused and changed nothing, for the notice the
/// next command of `session`, the one it named, prints (agent-paper-cuts
/// FR-012). It never fails and never changes the refusal.
fn mark_refused_write(
    data_dir: &Path,
    code: &str,
    command: &str,
    session: Option<&str>,
    workspace: Option<&str>,
) {
    let Some(session) = session else {
        return;
    };
    let locator = std::env::current_dir()
        .ok()
        .and_then(|cwd| orcnotes_core::detect::locate(&cwd, workspace).ok());
    if let Some(locator) = &locator {
        refused_write::record(
            data_dir,
            &refused_write::RefusedWrite {
                code,
                command,
                locator,
                session,
            },
        );
    }
}

/// Records a usage error in the refusal log, and in its session's marker
/// when it names one and its command doesn't only read, but only where
/// nothing else could: an environment variable from before the rename, a build that
/// isn't the installed CLI, or a data folder still to move leaves it
/// unrecorded, and so does a database that doesn't exist yet (FR-058).
fn log_usage_error(words: &[String]) {
    if orcnotes_core::renamed::ensure_no_renamed_variables().is_err()
        || skill::ensure_installed_cli().is_err()
    {
        return;
    }
    let Some(data_dir) = undisturbed_data_dir() else {
        return;
    };
    let command = cli::command_path_of(words);
    log_refusal(
        &data_dir,
        orcnotes_core::ErrorCode::Usage.as_str(),
        &command,
        flag_value(words, "--session"),
        flag_value(words, "--workspace"),
        None,
        true,
    );
    // A mistyped read is no refused write. One whose command isn't certain
    // may have been a write, so it counts.
    if !only_reads::only_reads(words) {
        mark_refused_write(
            &data_dir,
            orcnotes_core::ErrorCode::Usage.as_str(),
            &command,
            flag_value(words, "--session"),
            flag_value(words, "--workspace"),
        );
    }
}

/// The words of a command line after the program's name.
fn words_of(args: &[std::ffi::OsString]) -> Vec<String> {
    args.iter()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// The data folder as it stands, without moving the one from before the
/// rename: `ORCNOTES_DATA_DIR` when set, else the app-data folder's.
fn undisturbed_data_dir() -> Option<PathBuf> {
    match std::env::var_os(orcnotes_core::store::DATA_DIR_ENV).filter(|dir| !dir.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => orcnotes_core::store::app_data_base()
            .map(|base| base.join(orcnotes_core::store::APP_IDENTIFIER)),
    }
}

/// The value given to `flag`, as `--flag value` or `--flag=value`.
fn flag_value<'a>(words: &'a [String], flag: &str) -> Option<&'a str> {
    let prefix = format!("{flag}=");
    words.iter().enumerate().find_map(|(index, word)| {
        if word == flag {
            words.get(index + 1).map(String::as_str)
        } else {
            word.strip_prefix(&prefix)
        }
    })
}

/// A REFERENCE_SCHEME_RENAMED refusal's message ending with the command the
/// agent ran, its old references rewritten, so the advice is one command it
/// can run as given (rename track FR-007).
fn renamed_reference_advice(args: &[std::ffi::OsString], message: &str) -> String {
    let words = proof::left_out(words_of(args))
        .into_iter()
        .map(|word| orcnotes_core::renamed::rewritten_reference(&word).unwrap_or(word));
    let base = message.split(": use '").next().unwrap_or(message);
    format!("{base}: run {}", code_span(&advice::command(words)))
}

/// The exact advice for a former name's refusal, `WORKSPACE_RENAMED`
/// (workspace-rename FR-008): the command as it was run, with the former
/// name changed to the current one wherever it named the workspace (as
/// `--workspace`, `--from`, `workspace link`'s name, or a reference's
/// workspace, with or without a machine before it), or, inside the
/// repository whose workspace had the name, without `--workspace`, which
/// that repository doesn't need. `elsewhere` is the other machine whose
/// workspace it is, which a reference that names no machine names from now
/// on.
fn renamed_workspace_advice(
    args: &[std::ffi::OsString],
    error: &orcnotes_core::Error,
    elsewhere: Option<&str>,
) -> String {
    let Some(details) = &error.details else {
        return error.message.clone();
    };
    let (Some(old), Some(now)) = (details["workspace"].as_str(), details["now"].as_str()) else {
        return error.message.clone();
    };
    let inside = error
        .message
        .ends_with(orcnotes_core::workspace::RENAMED_INSIDE_ADVICE);
    let words = proof::left_out(words_of(args));
    let mut out: Vec<String> = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let word = &words[index];
        let next = words.get(index + 1);
        index += 1;
        if word == "--json" {
            continue;
        }
        if word == "--workspace" && inside {
            index += 1;
            continue;
        }
        if word.starts_with("--workspace=") && inside {
            continue;
        }
        if (word == "--workspace" || word == "--from")
            && next.is_some_and(|value| value.eq_ignore_ascii_case(old))
        {
            out.push(word.clone());
            out.push(now.to_owned());
            index += 1;
            continue;
        }
        // Former names match ignoring case, as the lookup that refused them
        // does (review of phases 1 and 2, L1).
        let after = |prefix: &str| -> Option<&str> {
            let rest = word.strip_prefix(prefix)?;
            let name = rest.get(..old.len())?;
            name.eq_ignore_ascii_case(old).then(|| &rest[old.len()..])
        };
        let renamed = if after("--workspace=").is_some_and(str::is_empty) {
            format!("--workspace={now}")
        } else if after("--from=").is_some_and(str::is_empty) {
            format!("--from={now}")
        } else if word.eq_ignore_ascii_case(old)
            && words[..index - 1].ends_with(&["workspace".to_owned(), "link".to_owned()])
        {
            now.to_owned()
        } else if let Some(reference) = reference_renamed(word, old, now, elsewhere) {
            reference
        } else {
            word.clone()
        };
        out.push(renamed);
    }
    let base = error
        .message
        .rsplit_once("; ")
        .map_or(error.message.as_str(), |(base, _)| base);
    format!("{base}; run {}", code_span(&advice::command(out)))
}

/// `word` as a reference whose workspace is `old`, ignoring case, naming
/// `now` in its place, or none when `word` names no such reference. The host
/// is split as the reference parser splits it: a machine before the first
/// `@`, kept as written, or `elsewhere` when it names none, then the
/// workspace, up to the path or the query (#190).
fn reference_renamed(word: &str, old: &str, now: &str, elsewhere: Option<&str>) -> Option<String> {
    let prefix = orcnotes_core::reference::PREFIX;
    let rest = word.strip_prefix(prefix)?;
    let (host, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let (machine, workspace) = match host.split_once('@') {
        Some((machine, workspace)) => (Some(machine), workspace),
        None => (None, host),
    };
    if !workspace.eq_ignore_ascii_case(old) {
        return None;
    }
    let machine = machine
        .map(str::to_owned)
        .or_else(|| elsewhere.map(|machine| orcnotes_core::reference::encode(machine).to_string()))
        .map(|machine| format!("{machine}@"))
        .unwrap_or_default();
    Some(format!("{prefix}{machine}{now}{path}"))
}

#[cfg(test)]
mod tests {
    // The binary's name comes from the Cargo manifest, which can't read
    // `names`; this keeps the two together (rename track FR-002).
    #[test]
    fn given_the_cli_binary_then_its_name_is_the_named_cli() {
        assert_eq!(env!("CARGO_BIN_NAME"), orcnotes_core::names::CLI);
    }

    /// The advice of `WORKSPACE_RENAMED` (workspace-rename FR-008) for every
    /// reference form `show` accepts, with and without a machine (#190).
    mod given_repo_renamed_to_renamed {
        use super::super::renamed_workspace_advice;

        /// Every path a reference takes after its host (ADR 0003, ADR 0009).
        const PATHS: [&str; 10] = [
            "",
            "/",
            "/session/s1",
            "/entry/e1",
            "/entry/e1/version/2",
            "/entry/e1/human-note",
            "/entry/e1/compare/1..2",
            "/entries?session=s1&status=doing",
            "/entries",
            "/instruction/i1",
        ];

        fn refusal() -> orcnotes_core::Error {
            orcnotes_core::Error::new(
                orcnotes_core::ErrorCode::WorkspaceRenamed,
                "the workspace 'repo' is now named 'renamed': it was renamed on 2026-12-12 (moved); run the command with the new name",
            )
            .with_details(serde_json::json!({"workspace": "repo", "now": "renamed"}))
        }

        /// The reference in the command `orcnotes show <reference>` that the
        /// advice gives, without the quotes a view's query needs.
        fn advice_for(reference: &str) -> String {
            let args = ["orcnotes", "--json", "show", reference].map(std::ffi::OsString::from);
            let message = renamed_workspace_advice(&args, &refusal(), None);
            message
                .split('`')
                .nth(1)
                .unwrap()
                .trim_start_matches("orcnotes show ")
                .trim_matches('\'')
                .to_owned()
        }

        /// Each path after `host`, refused, against the advice expected for it
        /// after `expected_host`.
        fn advised_for_every_path(host: &str, expected_host: &str) -> Vec<(String, String)> {
            PATHS
                .iter()
                .map(|path| {
                    (
                        advice_for(&format!("orcnotes://{host}{path}")),
                        format!("orcnotes://{expected_host}{path}"),
                    )
                })
                .collect()
        }

        fn mismatched(pairs: Vec<(String, String)>) -> Vec<(String, String)> {
            pairs
                .into_iter()
                .filter(|(advised, expected)| advised != expected)
                .collect()
        }

        #[test]
        fn when_a_reference_without_a_machine_is_refused_then_every_path_names_the_new_name() {
            assert_eq!(
                mismatched(advised_for_every_path("repo", "renamed")),
                Vec::new()
            );
        }

        #[test]
        fn when_a_reference_naming_a_machine_is_refused_then_every_path_keeps_the_machine_and_names_the_new_name()
         {
            assert_eq!(
                mismatched(advised_for_every_path("mac@repo", "mac@renamed")),
                Vec::new()
            );
        }

        #[test]
        fn when_a_reference_naming_an_encoded_machine_is_refused_then_the_machine_is_kept_as_written()
         {
            assert_eq!(
                mismatched(advised_for_every_path("My%20Mac@repo", "My%20Mac@renamed")),
                Vec::new()
            );
        }

        #[test]
        fn when_a_reference_naming_a_machine_names_repo_in_other_capitals_then_it_names_the_new_name()
         {
            assert_eq!(
                advice_for("orcnotes://mac@Repo/entry/e1"),
                "orcnotes://mac@renamed/entry/e1"
            );
        }

        #[test]
        fn when_a_reference_names_a_workspace_starting_with_repo_then_it_is_left_as_it_was() {
            assert_eq!(
                (
                    advice_for("orcnotes://repo-two/entry/e1"),
                    advice_for("orcnotes://mac@repo-two/entry/e1"),
                ),
                (
                    "orcnotes://repo-two/entry/e1".to_owned(),
                    "orcnotes://mac@repo-two/entry/e1".to_owned(),
                )
            );
        }

        #[test]
        fn when_a_reference_names_a_machine_called_repo_then_the_machine_is_left_as_it_was() {
            assert_eq!(
                advice_for("orcnotes://repo@other/entry/e1"),
                "orcnotes://repo@other/entry/e1"
            );
        }

        #[test]
        fn when_a_reference_names_a_machines_global_instruction_then_it_is_left_as_it_was() {
            assert_eq!(
                advice_for("orcnotes://mac@/instruction/i1"),
                "orcnotes://mac@/instruction/i1"
            );
        }
    }
}
