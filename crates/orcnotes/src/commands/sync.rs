//! `orcnotes sync`: connect this machine to the owner's own sync service,
//! show the connection's status, and disconnect (spec FR-012). The requests
//! are made by the client the app shares, through the same code as
//! Settings › Sync. None of these touches a workspace.

use crate::cli::SyncCommand;
use crate::output::{CommandResult, Output};
use orcnotes_core::clock;
use orcnotes_core::sync::settings::{Connection, Disconnect, Files};
use orcnotes_sync_client::connection::{self, Reach, Status};
use orcnotes_sync_client::{Hello, MachineView};
use serde_json::{Value, json};

pub fn run(command: &SyncCommand, json: bool) -> CommandResult {
    let files = Files::default_location()?;
    match command {
        SyncCommand::Connect {
            url,
            token,
            share_workspaces,
            abandon_deletes,
            abandon_unsent,
        } => {
            let share = if *share_workspaces {
                connection::Share::Everything
            } else {
                connection::Share::Unconfirmed
            };
            let again =
                format!("orcnotes sync connect {url} --token <connect-token> --abandon-deletes");
            let unsent = unsent_deletes(&files, *abandon_deletes, json, &again)?;
            let again =
                format!("orcnotes sync connect {url} --token <connect-token> --abandon-unsent");
            let writes = unsent_writes(&files, *abandon_unsent, json, &again)?;
            let connected = connection::connect(&files, url, token, share, unsent, writes)?;
            let shared = if connected.shared.is_empty() {
                String::new()
            } else {
                format!(
                    " It shares these workspaces with the service, to send: {}.",
                    connected.shared.join(", ")
                )
            };
            let shared_machine = if connected.shared_machine.is_empty() {
                String::new()
            } else {
                let mut own = connected.shared_machine.instructions.clone();
                own.extend(
                    connected
                        .shared_machine
                        .friction_policies
                        .iter()
                        .map(|policy| format!("the global friction policy {policy}")),
                );
                format!(
                    " It shares this machine's own instructions and policies, for other machines to show read-only; they still apply only here: {}.",
                    own.join(", ")
                )
            };
            let renumbered = if connected.renumbered.is_empty() {
                String::new()
            } else {
                format!(
                    " It renumbered these instructions, so this machine's global and harness ones stay out of the numbers synced workspaces use: {}; an old ID is refused with INSTRUCTION_RENUMBERED, naming the new one.{}",
                    connected
                        .renumbered
                        .iter()
                        .map(|moved| format!("{} is now {}", moved.from, moved.to))
                        .collect::<Vec<_>>()
                        .join(", "),
                    connected
                        .backup
                        .as_ref()
                        .map(|backup| format!(
                            " It backed the database up first, to {}.",
                            backup.display()
                        ))
                        .unwrap_or_default()
                )
            };
            let abandon_backup = connected
                .abandon_backup
                .as_ref()
                .map(|backup| {
                    format!(
                        " It backed the database up to {} before taking back what the unsent writes it dropped did here.",
                        backup.display()
                    )
                })
                .unwrap_or_default();
            // Back on a service this machine was on before (issue #280).
            let next = if connected.waiting_for_catch_up.is_empty() {
                String::new()
            } else {
                format!(
                    " Run `orcnotes sync now` next: this machine was on this service before, so it catches up there first, and a write to these workspaces is refused until it has: {}.",
                    connected.waiting_for_catch_up.join(", ")
                )
            };
            let connection = &connected.connection;
            Ok(Output::new(
                json!({
                    "connection": connection_json(connection),
                    "shared": connected.shared,
                    "waiting_for_catch_up": connected.waiting_for_catch_up,
                    "shared_machine": connected.shared_machine,
                    "renumbered": connected.renumbered,
                    "abandon_backup": connected.abandon_backup,
                }),
                format!(
                    "Connected this machine to {} as {}, in slot {}.{shared}{next}{shared_machine}{renumbered}{abandon_backup} It stays connected until `orcnotes sync disconnect --reason <text>`; `orcnotes sync status` shows every machine.",
                    connection.service.url, connection.machine.name, connection.machine.slot
                ),
            ))
        }
        SyncCommand::Status => status(&files),
        // They read and write the database, through the context.
        SyncCommand::Show { .. } | SyncCommand::Settle { .. } => Err(orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::Storage,
            "`sync show` and `sync settle` run through the database's context",
        )
        .into()),
        SyncCommand::Now => {
            // A machine connected before it knew locations records them
            // here too, before sending (workspace-locations FR-003). The
            // app's Sync now shares the code below and records nothing.
            if files.read()?.connection.is_some() {
                let mut store = orcnotes_core::Store::open_default()?;
                store.set_writer(orcnotes_core::sync::settings::writer(&files)?);
                store.write(|tx| {
                    orcnotes_core::sync::locate::record_unlocated(tx)?;
                    orcnotes_core::sync::group::record_unsent(tx)
                })?;
            }
            let synced = crate::sync_now::sync_now(&files, orcnotes_sync_client::INTERACTIVE)?;
            Ok(Output::new(json!(synced), synced.summary()))
        }
        SyncCommand::Rebuild { workspace, reason } => {
            let rebuilt = crate::linked::rebuild(
                &files,
                orcnotes_sync_client::INTERACTIVE,
                workspace,
                reason,
            )?;
            Ok(Output::new(
                json!({ "rebuilt": rebuilt }),
                format!(
                    "The workspace '{}' syncs here again: it took it up from the service's operation {} and applied {} {} of other machines here. A write to it goes ahead as before.",
                    rebuilt.workspace,
                    rebuilt.from + 1,
                    rebuilt.applied,
                    if rebuilt.applied == 1 {
                        "operation"
                    } else {
                        "operations"
                    }
                ),
            ))
        }
        SyncCommand::Disconnect {
            reason,
            abandon_deletes,
        } => {
            let unsent = unsent_deletes(
                &files,
                *abandon_deletes,
                json,
                "orcnotes sync disconnect --reason <text> --abandon-deletes",
            )?;
            // A machine that pauses catches up first, within the command's
            // network budget, so the service sends back what it took of its
            // writes, which a switch to another service waits for (the
            // owner's "Settle first"; round 2 of #251's review). It never
            // refuses: what didn't come back is said.
            // What the catch-up couldn't do is said too, as before any
            // other command (round 3 of #251's review, L-4).
            let notices = match files.connection() {
                Ok(Some(connected))
                    if orcnotes_core::sync::SHARING && connected.removed_at.is_none() =>
                {
                    crate::copies::before_command(
                        &files,
                        &orcnotes_sync_client::Budget::per_command(),
                    )
                }
                _ => Vec::new(),
            };
            let disconnect = connection::disconnect(&files, reason, unsent)?;
            let unreturned = if disconnect.paused.is_some() {
                unreturned(&files)?
            } else {
                Default::default()
            };
            let text = if disconnect.paused.is_some() {
                let back = if unreturned.count > 0 {
                    let first = unreturned.first();
                    let first = if first.is_empty() {
                        String::new()
                    } else {
                        format!(", and before they come back, {first}")
                    };
                    format!(
                        " {} hasn't sent back or numbered {} of its writes yet, as it couldn't catch up first, so it doesn't know yet whether they conflict there, and connecting to another service is refused until it has: connect to {} again and run `orcnotes sync now`{first}; or, if it's gone, ask the user to connect at their terminal with `--abandon-unsent`.",
                        disconnect.service_url, unreturned.count, disconnect.service_url
                    )
                } else {
                    String::new()
                };
                // The pause is done, so failing to read this never fails it.
                let with_the_share = with_the_share(&disconnect.service_url).unwrap_or_default();
                format!(
                    "Disconnected this machine, {}, from {}, and forgot its token. It's paused, not gone: it keeps recording its writes, in its slot, to send when it connects again to {}, as it was; connecting to another service shares every workspace there afresh instead.{with_the_share} To connect again, make a new connect token for it in the service's web UI and run `orcnotes sync connect {} --token <connect-token>`.{back}",
                    disconnect.machine_name,
                    disconnect.service_url,
                    disconnect.service_url,
                    disconnect.service_url
                )
            } else {
                format!(
                    "Disconnected this machine, {}, from {}, which had removed it, and forgot its token. It has left sync: it records nothing to send, and numbers its short IDs as a machine that never connected. To sync it again, add it again in the service's web UI and run `orcnotes sync connect {} --token <connect-token>`; it then shares every workspace again, as a new machine.",
                    disconnect.machine_name, disconnect.service_url, disconnect.service_url
                )
            };
            let mut disconnected = disconnect_json(&disconnect);
            disconnected["unreturned"] = json!(unreturned.count);
            let mut output = Output::new(json!({ "disconnected": disconnected }), text);
            output.notices = notices;
            Ok(output)
        }
    }
}

/// Whether `--abandon-deletes` goes ahead (workspace-delete FR-014, FR-015).
/// Only a person can abandon a delete: off a terminal or with `--json` it's
/// refused with `HUMAN_ONLY`, advising the user to run `again`. At a
/// terminal it names each workspace that stays on the service for good, and
/// the person types each one's name, or it's refused with
/// `DELETE_NOT_CONFIRMED`.
fn unsent_deletes(
    files: &Files,
    abandon: bool,
    json: bool,
    again: &str,
) -> orcnotes_core::Result<connection::UnsentDeletes> {
    use std::io::{BufRead, IsTerminal, Write};
    if !abandon {
        return Ok(connection::UnsentDeletes::Refuse);
    }
    if json || !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        let workspaces = connection::unsent_deletes(files)
            .ok()
            .flatten()
            .map(|unsent| unsent.workspaces)
            .unwrap_or_default();
        return Err(orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::HumanOnly,
            format!(
                "Only the user can abandon a workspace's delete, which leaves it on the sync service for good. Don't look for another way to do it: ask the user to run `{again}` in their own terminal."
            ),
        )
        .with_details(json!({"workspaces": workspaces, "needs": "terminal"})));
    }
    let Some(unsent) = connection::unsent_deletes(files)? else {
        return Ok(connection::UnsentDeletes::Abandon(Vec::new()));
    };
    let io = |error: std::io::Error| {
        orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::Io,
            format!("couldn't ask for the workspace's name: {error}"),
        )
    };
    let mut stdout = std::io::stdout().lock();
    writeln!(
        stdout,
        "These workspaces were deleted here, but their deletes haven't reached {}. Going ahead leaves them on that service and its other machines for good, and nothing in Orc Notes can erase them there afterwards: {}.",
        unsent.service_url,
        unsent.workspaces.join(", ")
    )
    .map_err(io)?;
    drop(stdout);
    for workspace in &unsent.workspaces {
        let mut stdout = std::io::stdout().lock();
        write!(stdout, "Type '{workspace}' to leave it there for good: ")
            .and_then(|()| stdout.flush())
            .map_err(io)?;
        drop(stdout);
        let mut typed = String::new();
        std::io::stdin().lock().read_line(&mut typed).map_err(io)?;
        let typed = typed
            .strip_suffix('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .unwrap_or(&typed);
        if typed != workspace {
            return Err(orcnotes_core::Error::new(
                orcnotes_core::ErrorCode::DeleteNotConfirmed,
                format!("Nothing was changed: you typed '{typed}', not '{workspace}'."),
            )
            .with_details(json!({"workspace": workspace, "typed": typed})));
        }
    }
    Ok(connection::UnsentDeletes::Abandon(unsent.gids))
}

/// What a fresh connect does with the writes to linked workspaces still
/// unsent (`--abandon-unsent`, sync-service FR-041): refused unless a person
/// at a terminal types each workspace's name. `again` is the command an
/// agent's refusal tells it to ask the person to run.
fn unsent_writes(
    files: &Files,
    abandon: bool,
    json: bool,
    again: &str,
) -> orcnotes_core::Result<connection::UnsentWrites> {
    use std::io::{BufRead, IsTerminal, Write};
    if !abandon {
        return Ok(connection::UnsentWrites::Refuse);
    }
    // The service this machine is paused on, and how many of its writes
    // that service hasn't sent back: going ahead without them is the
    // person's too (round 3 of #251's review, L-1).
    let settings = files.read()?;
    let paused = settings
        .connection
        .is_none()
        .then(|| {
            settings
                .last_disconnect
                .as_ref()
                .and_then(|disconnect| disconnect.paused.as_ref())
                .map(|paused| paused.service.url.clone())
        })
        .flatten();
    let unreturned = match &paused {
        Some(_) => unreturned(files)?.count,
        None => 0,
    };
    if json || !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        let workspaces: Vec<String> = connection::unsent_linked(files)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        // Name only what this connect would go ahead without (round 3 of
        // #251's review, L-1).
        let mut what = Vec::new();
        if !workspaces.is_empty() {
            what.push(
                "drop the writes to a linked workspace that haven't reached the sync service, which the other machines holding it then never get".to_owned(),
            );
        }
        if let (Some(service), true) = (&paused, unreturned > 0) {
            what.push(format!(
                "go ahead without the {unreturned} writes {service} hasn't sent back yet, whose conflicts there this machine then never learns"
            ));
        }
        if what.is_empty() {
            what.push(
                "connect with `--abandon-unsent`, which drops what hasn't reached the sync service or come back from it".to_owned(),
            );
        }
        return Err(orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::HumanOnly,
            format!(
                "Only the user can {}. Don't look for another way to do it: ask the user to run `{again}` in their own terminal.",
                what.join(", and ")
            ),
        )
        .with_details(json!({
            "workspaces": workspaces,
            "unreturned": unreturned,
            "service": paused,
            "needs": "terminal",
        })));
    }
    let unsent = connection::unsent_linked(files)?;
    let io = |error: std::io::Error| {
        orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::Io,
            format!("couldn't ask for the confirmation: {error}"),
        )
    };
    let ask = |prompt: &str| -> orcnotes_core::Result<String> {
        let mut stdout = std::io::stdout().lock();
        write!(stdout, "{prompt}")
            .and_then(|()| stdout.flush())
            .map_err(io)?;
        drop(stdout);
        let mut typed = String::new();
        std::io::stdin().lock().read_line(&mut typed).map_err(io)?;
        Ok(typed
            .strip_suffix('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .unwrap_or(&typed)
            .to_owned())
    };
    if !unsent.is_empty() {
        let store = orcnotes_core::Store::open(files.dir())?;
        let mut stdout = std::io::stdout().lock();
        let mut say = |what: &str, of: &[(String, String)]| {
            let names: Vec<&str> = of.iter().map(|(_, name)| name.as_str()).collect();
            writeln!(stdout, "{what}{}.", names.join(", ")).map_err(io)
        };
        let waiting = orcnotes_core::sync::snapshot::linked_unsent(store.connection())?;
        if !waiting.is_empty() {
            say(
                "Writes to these linked workspaces haven't reached the sync service this machine was on. Connecting afresh drops them: the other machines holding these workspaces never get them. Back on that service as a new machine, this machine takes back what they did, after backing the database up, so it holds each workspace as the other machines do; on another service, it keeps them, and shares them there with the workspace. If this is the service it was paused on, moved to a new address, it drops nothing and sends them there: ",
                &waiting,
            )?;
        }
        // A share of what it wrote after it left sync (issue #285).
        if orcnotes_core::sync::left::any_unsent(store.connection())? {
            say(
                "Among them is what this machine wrote while it was out of sync before. It goes back into the workspace, unless it can't, or clashes with what the workspace holds: then either service drops what didn't go in, and only the backup taken first keeps it",
                &[],
            )?;
        }
        let alone = orcnotes_core::sync::left::alone(store.connection())?;
        if !alone.is_empty() {
            say(
                "What this machine wrote to these linked workspaces while it was out of sync before reached the sync service it was on, but isn't settled there, and the workspaces here don't hold all of it. On another service, the machines holding them never get the rest, and only the backup taken first keeps it. Back on that service, even at a new address, nothing of it is lost: ",
                &alone,
            )?;
        }
        drop(stdout);
        for (_, workspace) in &unsent {
            let typed = ask(&format!("Type '{workspace}' to go ahead without them: "))?;
            if typed != *workspace {
                return Err(orcnotes_core::Error::new(
                    orcnotes_core::ErrorCode::DeleteNotConfirmed,
                    format!("Nothing was changed: you typed '{typed}', not '{workspace}'."),
                )
                .with_details(json!({"workspace": workspace, "typed": typed})));
            }
        }
    }
    if let Some(service) = &paused
        && unreturned > 0
    {
        let mut stdout = std::io::stdout().lock();
        writeln!(
            stdout,
            "The sync service this machine is paused on, {service}, hasn't sent back or numbered {unreturned} of its writes yet, so it doesn't know whether they conflict there. On another service it never learns that, and a conflict there stays unsettled; if this is {service} moved to a new address, it gets them back there as before."
        )
        .map_err(io)?;
        drop(stdout);
        let typed = ask(&format!("Type '{service}' to go ahead without them: "))?;
        if typed != *service {
            return Err(orcnotes_core::Error::new(
                orcnotes_core::ErrorCode::DeleteNotConfirmed,
                format!("Nothing was changed: you typed '{typed}', not '{service}'."),
            )
            .with_details(json!({"service": service, "typed": typed})));
        }
    }
    Ok(connection::UnsentWrites::Abandon(
        unsent.into_iter().map(|(gid, _)| gid).collect(),
    ))
}

fn status(files: &Files) -> CommandResult {
    match connection::status(files)? {
        Status::NotConnected(last) => {
            // A paused connection keeps its copies, and one may have been
            // left part-way through a rebuild (review of #132, L-b).
            let machines = last
                .as_ref()
                .and_then(|last| last.paused.as_ref())
                .map(|paused| paused.machines.clone())
                .unwrap_or_default();
            let mut rebuilding_text = String::new();
            let rebuilding = rebuilding_lines(files, &machines, false, &mut rebuilding_text);
            let mut text = "This machine isn't connected to a sync service. To connect it, add it in your sync service's web UI and run `orcnotes sync connect <url> --token <connect-token>` with the connect token it shows.".to_owned();
            if let Some(last) = &last {
                text.push_str(&format!(
                    "\nLast disconnected from {} {}: {}",
                    last.service_url,
                    clock::age(&last.at),
                    last.reason
                ));
                if last.paused.is_some() {
                    text.push_str(&format!(
                        "\nPaused: it keeps recording its writes, {} queued so far, to send when it connects again to {}.{}",
                        queued()?,
                        last.service_url,
                        with_the_share(&last.service_url)?
                    ));
                }
            }
            let retrying = retrying()?;
            text.push_str(&retrying_lines(&retrying));
            text.push_str(&rebuilding_text);
            let replaced = replaced(&mut text)?;
            Ok(Output::new(
                json!({
                    "connected": false,
                    "connection": Value::Null,
                    "reach": Value::Null,
                    "service": Value::Null,
                    "machines": [],
                    "queued": queued()?,
                    "old_changes": Value::Null,
                    "stopped": [],
                    "stopped_workspaces": [],
                    "update_required": Value::Null,
                    "rebuilding": rebuilding,
                    "retrying": retrying,
                    "held_instructions": [],
                    "unlisted_instructions": [],
                    "replaced": replaced,
                    "last_disconnect": last.as_ref().map(disconnect_json),
                }),
                text,
            ))
        }
        Status::Connected { connection, reach } => {
            let (reach_name, why, service, machines) = match &reach {
                Reach::Answered(hello) => ("answered", None, Some(hello), machine_rows(hello)),
                Reach::Unreachable(why) => ("unreachable", Some(why.clone()), None, Vec::new()),
                Reach::Removed => ("removed", None, None, Vec::new()),
                Reach::TokenReplaced => ("token_replaced", None, None, Vec::new()),
                Reach::Refused { code, message } => (
                    "refused",
                    Some(format!("{code}: {message}")),
                    None,
                    Vec::new(),
                ),
            };
            let mut text = status_text(&connection, &reach);
            // The operation this machine stopped at, which this build can't
            // read, and what to do (review round 1 of PR #240, M1).
            let update_required = crate::copies::update_required(files.dir())?;
            if let Some(stop) = &update_required {
                let message = crate::sync_now::update_required(files, stop).message;
                let mut chars = message.chars();
                text.push('\n');
                text.extend(chars.next().map(|first| first.to_ascii_uppercase()));
                text.push_str(chars.as_str());
                text.push('.');
            }
            text.push_str(&queued_line(queued()?));
            // What keeps this machine's old changes on the service, while a
            // full copy could replace them (prune-old-work FR-006).
            let old_changes = old_changes(files, &connection)?;
            if let Some(held) = &old_changes {
                text.push('\n');
                text.push_str(&held.why());
                if let Some(way_out) = held.way_out(str::to_owned) {
                    text.push(' ');
                    text.push_str(&way_out);
                }
            }
            // Each copy of another machine that's stopped, plainly; the
            // reason itself is in the JSON (issue #114).
            let stopped = crate::copies::stopped(files.dir())?;
            for copy in &stopped {
                let name = connection
                    .machines
                    .iter()
                    .find(|machine| machine.id == copy.machine)
                    .map_or(copy.machine.as_str(), |machine| machine.name.as_str());
                text.push('\n');
                text.push_str(&copy.line(name));
            }
            // Each linked workspace whose sync stopped here, with the
            // command that takes it up again (sync-service FR-019).
            let stopped_workspaces = stopped_workspaces()?;
            for stop in &stopped_workspaces {
                text.push_str(&format!(
                    "\nThe workspace {}'s sync stopped here at the service's operation {}: {} A write to it is refused until `{}` syncs it again from there; `--json` gives the full reason.",
                    stop["workspace"].as_str().unwrap_or_default(),
                    stop["seq"],
                    "this machine couldn't rewind its own writes beneath another machine's earlier one.",
                    stop["command"].as_str().unwrap_or_default(),
                ));
            }
            let retrying = retrying()?;
            text.push_str(&retrying_lines(&retrying));
            let replaced = replaced(&mut text)?;
            // Each copy being rebuilt, which reads leave out until it's
            // whole (review round 3 of #132, M1). A removed machine's
            // `sync now` refuses, so it's never advised then (L-b).
            let resumable = connection.removed_at.is_none() && !matches!(reach, Reach::Removed);
            let rebuilding = rebuilding_lines(files, &connection.machines, resumable, &mut text);
            // Each other machine's instructions held back here, their
            // numbers clashing with this machine's until that machine is
            // updated (sync-service phase 5, FR-035).
            let held: Vec<Value> = held_instructions()?
                .into_iter()
                .map(|(id, instructions)| {
                    let name = connection
                        .machines
                        .iter()
                        .find(|machine| machine.id == id)
                        .map_or(id.clone(), |machine| machine.name.clone());
                    text.push_str(&format!(
                        "\n{name}'s {} {} applied here: {} numbered as this machine's are, because {name} runs an older Orc Notes. Update Orc Notes on {name}, and its instructions move to its own numbers and apply here.",
                        instructions.join(", "),
                        if instructions.len() == 1 { "isn't" } else { "aren't" },
                        if instructions.len() == 1 { "it's" } else { "they're" },
                    ));
                    json!({"machine": id, "name": name, "instructions": instructions})
                })
                .collect();
            // Each machine the service no longer lists, whose instructions
            // kept here no longer apply (review round 1 of #142, L4).
            let listed: Vec<&str> = connection
                .machines
                .iter()
                .map(|machine| machine.id.as_str())
                .chain(std::iter::once(connection.machine.id.as_str()))
                .collect();
            let unlisted: Vec<Value> = unlisted_instructions(&listed)?
                .into_iter()
                .map(|(id, name, instructions)| {
                    text.push_str(&format!(
                        "\nThe sync service no longer lists {name}, so its {} kept here {} applied; they apply again if {name} is added again and shares.",
                        instructions.join(", "),
                        if instructions.len() == 1 { "isn't" } else { "aren't" },
                    ));
                    json!({"machine": id, "name": name, "instructions": instructions})
                })
                .collect();
            Ok(Output::new(
                json!({
                    "connected": true,
                    "connection": connection_json(&connection),
                    "reach": {"state": reach_name, "why": why},
                    "service": service.map(|hello| json!({
                        "id": hello.service.id,
                        "version": hello.service.version,
                        "time": hello.service.time,
                        "skew_seconds": orcnotes_sync_client::skew_seconds(&hello.service.time),
                    })),
                    "machines": machines,
                    "queued": queued()?,
                    "old_changes": old_changes.map(|held| held.json()).transpose()?,
                    "stopped": stopped,
                    "stopped_workspaces": stopped_workspaces,
                    "update_required": update_required,
                    "rebuilding": rebuilding,
                    "retrying": retrying,
                    "held_instructions": held,
                    "unlisted_instructions": unlisted,
                    "replaced": replaced,
                    "last_disconnect": Value::Null,
                }),
                text,
            ))
        }
    }
}

/// What keeps this machine's old changes on the service, if anything does.
fn old_changes(
    files: &Files,
    connection: &Connection,
) -> orcnotes_core::Result<Option<orcnotes_core::sync::full_copy::HeldBack>> {
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if connection.removed_at.is_some() || !database.exists() {
        return Ok(None);
    }
    let mut store = orcnotes_core::Store::open(files.dir())?;
    store.read(|conn| orcnotes_core::sync::full_copy::held_back(conn, connection))
}

/// Each linked workspace another service's first snapshot of it replaced
/// here, oldest first: whose snapshot, the backup taken first, and what this
/// machine held that the snapshot lacks, each with a line in `text`
/// (sync-service FR-041, AC-036).
fn replaced(text: &mut String) -> orcnotes_core::Result<Vec<Value>> {
    let dir = orcnotes_core::store::data_dir()?;
    if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok(Vec::new());
    }
    let mut store = orcnotes_core::Store::open(&dir)?;
    let all = store.read(orcnotes_core::sync::awaiting::replaced)?;
    Ok(all
        .into_iter()
        .map(|replaced| {
            text.push_str(&format!(
                "\nThe workspace {} was replaced here by {}'s snapshot of it, the first this sync service numbered (operation {}), after backing this machine's database up to {}. What it held that the snapshot lacks: {} rows, {} operations, and {} settled checkpoint items, which are pending again.",
                replaced.workspace,
                replaced.machine,
                replaced.seq,
                replaced.backup,
                replaced.rows,
                replaced.operations,
                replaced.settled_items,
            ));
            json!({
                "workspace": replaced.workspace,
                "machine": replaced.machine,
                "backup": replaced.backup,
                "rows": replaced.rows,
                "operations": replaced.operations,
                "settled_items": replaced.settled_items,
                "seq": replaced.seq,
                "at": replaced.at,
            })
        })
        .collect())
}

/// Each linked workspace whose sync stopped here, with its name, where and
/// why it stopped, and the command that syncs it again (sync-service
/// FR-019).
fn stopped_workspaces() -> orcnotes_core::Result<Vec<Value>> {
    use orcnotes_core::sync::stopped;
    let dir = orcnotes_core::store::data_dir()?;
    if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok(Vec::new());
    }
    let mut store = orcnotes_core::Store::open(&dir)?;
    store.read(|tx| {
        let mut all = Vec::new();
        for stop in stopped::all(tx)? {
            let name: String = tx
                .query_row(
                    "SELECT name FROM workspaces WHERE gid = ?1",
                    [&stop.workspace],
                    |row| row.get(0),
                )
                .unwrap_or_else(|_| stop.workspace.clone());
            all.push(json!({
                "workspace": name,
                "gid": stop.workspace,
                "seq": stop.seq,
                "op": stop.op,
                "why": stop.why,
                "at": stop.at,
                "command": stopped::command(&name),
            }));
        }
        Ok(all)
    })
}

/// Each machine the sync service listed once and no longer lists, by global
/// ID and name,
/// with the live instructions kept here from it (review round 1 of #142,
/// L4).
fn unlisted_instructions(
    listed: &[&str],
) -> orcnotes_core::Result<Vec<(String, String, Vec<String>)>> {
    let dir = orcnotes_core::store::data_dir()?;
    if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok(Vec::new());
    }
    let mut store = orcnotes_core::Store::open(&dir)?;
    store.read(|tx| {
        let mut stmt = tx.prepare(
            "SELECT i.owner_machine,
                    COALESCE((SELECT value FROM sync_state WHERE key = 'machine_name:' || i.owner_machine),
                             (SELECT name FROM machines m WHERE m.gid = i.owner_machine
                               ORDER BY m.id DESC LIMIT 1), i.owner_machine),
                    'i' || i.number
               FROM instructions i
              WHERE i.owner_machine IS NOT NULL AND i.removed_at IS NULL
              ORDER BY i.owner_machine, i.number",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut all: Vec<(String, String, Vec<String>)> = Vec::new();
        let owners = crate::kept::owner_gids(tx)?;
        let removed = crate::kept::removed_owners(&dir, &owners)?;
        for row in rows {
            let (id, name, instruction) = row?;
            // Judged as `kept` judges it (review round 3 of PR #142, N1).
            if listed.contains(&id.as_str()) || !removed.contains(&id) {
                continue;
            }
            match all.last_mut() {
                Some(last) if last.0 == id => last.2.push(instruction),
                _ => all.push((id, name, vec![instruction])),
            }
        }
        Ok(all)
    })
}

/// Each other machine whose instructions are held back here, by global ID,
/// with their IDs, as this machine last kept them (sync-service phase 5,
/// FR-035).
fn held_instructions() -> orcnotes_core::Result<Vec<(String, Vec<String>)>> {
    let dir = orcnotes_core::store::data_dir()?;
    if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok(Vec::new());
    }
    let mut store = orcnotes_core::Store::open(&dir)?;
    let prefix = crate::kept::held_key("");
    store.read(|tx| {
        let mut stmt = tx.prepare(
            "SELECT substr(key, ?2), value FROM sync_state WHERE substr(key, 1, ?1) = ?3 ORDER BY key",
        )?;
        let rows = stmt.query_map(
            rusqlite::params![prefix.len() as i64, prefix.len() as i64 + 1, prefix],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )?;
        let mut held = Vec::new();
        for row in rows {
            let (machine, value) = row?;
            let ids: Vec<String> = serde_json::from_str(&value).unwrap_or_default();
            if !ids.is_empty() {
                held.push((machine, ids));
            }
        }
        Ok(held)
    })
}

/// Each copy being rebuilt, by its machine as `machines` names it, which
/// reads leave out until it's whole: a line for each, added to `text`, and
/// its JSON row (review round 3 of #132, M1). `sync now` resumes one only
/// while this machine is connected and not removed, so otherwise the line
/// says connecting again does (L-b).
fn rebuilding_lines(
    files: &Files,
    machines: &[orcnotes_core::sync::settings::Machine],
    resumable: bool,
    text: &mut String,
) -> Vec<Value> {
    crate::copies::rebuilding(files.dir())
        .into_iter()
        .map(|id| {
            let name = machines
                .iter()
                .find(|machine| machine.id == id)
                .map_or(id.clone(), |machine| machine.name.clone());
            text.push_str(&format!(
                "\nThe copy of {name} is being rebuilt; reads leave it out until it's whole. {}",
                if resumable {
                    "If no Sync now or app is running, `orcnotes sync now` resumes it."
                } else {
                    "It resumes once this machine is connected to the sync service again."
                }
            ));
            json!({"machine": id, "name": name})
        })
        .collect()
}

/// How many operations wait in the outbox, unsent. A machine with no
/// database yet has none, and reading the count never creates one.
fn queued() -> orcnotes_core::Result<u64> {
    let dir = orcnotes_core::store::data_dir()?;
    if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok(0);
    }
    let mut store = orcnotes_core::Store::open(&dir)?;
    store.read(orcnotes_core::sync::outbox::queued)
}

/// What a paused machine says of the workspaces whose share on `service` is
/// still due, as it hadn't caught up there: what it writes in them isn't
/// queued, as the share carries it (issue #279). Empty when none is due.
fn with_the_share(service: &str) -> orcnotes_core::Result<String> {
    let dir = orcnotes_core::store::data_dir()?;
    if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok(String::new());
    }
    let due = orcnotes_core::Store::open(&dir)?.read(orcnotes_core::sync::switch::due_names)?;
    if due.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        " What it writes in these workspaces isn't queued: it goes with the share of each, which this machine sends once it's connected to {service} again and has caught up there: {}.",
        due.join(", ")
    ))
}

/// The copies waiting to apply their machine's delete again, because
/// writing this machine's own database failed (workspace-delete FR-011).
fn retrying() -> orcnotes_core::Result<Vec<crate::copies::Retrying>> {
    crate::copies::retrying(&orcnotes_core::store::data_dir()?)
}

fn retrying_lines(retrying: &[crate::copies::Retrying]) -> String {
    retrying
        .iter()
        .map(|retrying| format!("\n{}", crate::sync_now::retrying_line(retrying)))
        .collect()
}

fn queued_line(queued: u64) -> String {
    match queued {
        0 => "\nNothing is queued.".to_owned(),
        1 => "\n1 operation is queued to send.".to_owned(),
        n => format!("\n{n} operations are queued to send."),
    }
}

fn status_text(connection: &Connection, reach: &Reach) -> String {
    let mut lines = vec![format!(
        "Connected to {} as {}, in slot {}, since {}.",
        connection.service.url,
        connection.machine.name,
        connection.machine.slot,
        clock::age(&connection.connected_at)
    )];
    match reach {
        Reach::Answered(hello) => {
            lines.push(format!(
                "The service answered: version {}.",
                hello.service.version
            ));
            if let Some(skew) = orcnotes_sync_client::skew_seconds(&hello.service.time)
                .filter(|skew| skew.abs() > orcnotes_sync_client::SKEW_WARNING_SECONDS)
            {
                let way = if skew > 0 { "ahead of" } else { "behind" };
                lines.push(format!(
                    "Warning: this machine's clock is {} seconds {way} the service's. Set it right, such as by turning on automatic time in the system's settings: operations carry the time they were written, and other machines show them at that time.",
                    skew.abs()
                ));
            }
            lines.push("Machines:".to_owned());
            for machine in &hello.machines {
                lines.push(format!("  {}", machine_line(machine)));
            }
        }
        Reach::Unreachable(why) => lines.push(format!(
            "The service didn't answer: {why}. Writes here still commit, and nothing is lost."
        )),
        Reach::Removed => lines.push(format!(
            "The service says this machine was removed, so writes here are refused with SYNC_MACHINE_REMOVED. Run `orcnotes sync disconnect --reason <text>` to keep working offline, or add the machine again in the web UI and run `orcnotes sync connect {} --token <connect-token>`.",
            connection.service.url
        )),
        Reach::TokenReplaced => lines.push(format!(
            "The service no longer knows this machine's token: a newer connect replaced it. Make a new connect token for {} in the web UI, run `orcnotes sync disconnect --reason <text>`, then `orcnotes sync connect {} --token <connect-token>`.",
            connection.machine.name, connection.service.url
        )),
        Reach::Refused { code, message } => {
            lines.push(format!("The service refused: {code}: {message}"))
        }
    }
    lines.join("\n")
}

fn machine_line(machine: &MachineView) -> String {
    let status = match machine.status.as_str() {
        "live" => "Live".to_owned(),
        "seen" => match &machine.last_seen {
            Some(at) => format!("Seen {}", clock::age(at)),
            None => "Seen".to_owned(),
        },
        _ => "Never connected".to_owned(),
    };
    let version = machine
        .version
        .as_deref()
        .map(|version| format!(", {version}"))
        .unwrap_or_default();
    let this = if machine.this { " (this machine)" } else { "" };
    format!(
        "{} (slot {}){this}: {status}{version}",
        machine.name, machine.slot
    )
}

fn machine_rows(hello: &Hello) -> Vec<Value> {
    hello
        .machines
        .iter()
        .map(|machine| {
            json!({
                "id": machine.id,
                "name": machine.name,
                "slot": machine.slot,
                "status": machine.status,
                "last_seen": machine.last_seen,
                "version": machine.version,
                "this": machine.this,
            })
        })
        .collect()
}

fn connection_json(connection: &Connection) -> Value {
    json!({
        "service": {"url": connection.service.url, "id": connection.service.id},
        "machine": {
            "id": connection.machine.id,
            "name": connection.machine.name,
            "slot": connection.machine.slot,
        },
        "connected_at": connection.connected_at,
        "removed_at": connection.removed_at,
    })
}

/// This machine's writes the service it paused on hasn't sent back
/// ([`orcnotes_core::sync::conflicts::unreturned`]).
fn unreturned(files: &Files) -> orcnotes_core::Result<orcnotes_core::sync::conflicts::Unreturned> {
    if !files
        .dir()
        .join(orcnotes_core::store::DATABASE_FILE)
        .exists()
    {
        return Ok(Default::default());
    }
    orcnotes_core::Store::open(files.dir())?.read(orcnotes_core::sync::conflicts::unreturned)
}

fn disconnect_json(disconnect: &Disconnect) -> Value {
    json!({
        "at": disconnect.at,
        "reason": disconnect.reason,
        "service_url": disconnect.service_url,
        "machine_name": disconnect.machine_name,
        "paused": disconnect.paused.is_some(),
    })
}
