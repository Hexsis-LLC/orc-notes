//! `orcnotes sync show` and `orcnotes sync settle` (sync-service FR-020):
//! the sync conflicts this machine holds, its copies' included, and
//! settling one that holds a session of this machine.

use crate::context::Context;
use crate::holders::{Holdings, Machine};
use crate::output::{CommandResult, Output};
use orcnotes_core::sync::conflicts::{self, Conflict};
use orcnotes_core::sync::later::{self, Beyond};
use orcnotes_core::types::Reason;
use orcnotes_core::{Error, ErrorCode, Result, clock};
use serde_json::{Value, json};

/// A conflict, the copy it's in, when it's in one, and, for a later share
/// of a switch, unsettled or redone, what it holds beyond the workspace
/// there.
struct Listed {
    conflict: Conflict,
    copy: Option<Machine>,
    share: Option<Beyond>,
}

/// `orcnotes sync show [<id>]`: every unsettled conflict here, or the one
/// `id` names, settled or not.
pub fn show(id: Option<&str>, ctx: &mut Context) -> CommandResult {
    let data = ctx.store()?.data_dir();
    let holdings = Holdings::read(&data)?;
    let listed = match id {
        Some(id) => {
            let number = conflicts::parse_id(id)?;
            let found = everywhere(ctx, &holdings, |conn| {
                Ok(conflicts::find(conn, number)?.into_iter().collect())
            })?;
            if found.is_empty() {
                return Err(conflicts::not_found(id).into());
            }
            found
        }
        None => everywhere(ctx, &holdings, conflicts::unsettled)?,
    };
    let shown: Vec<Value> = listed
        .iter()
        .map(|listed| to_json(listed, &holdings))
        .collect();
    let text = if listed.is_empty() {
        "No sync conflicts.".to_owned()
    } else {
        listed
            .iter()
            .zip(&shown)
            .map(|(listed, shown)| to_text(listed, shown))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let data = match id {
        Some(_) => json!({ "conflict": shown.into_iter().next() }),
        None => json!({ "conflicts": shown }),
    };
    Ok(Output::new(data, text))
}

/// Every unsettled conflict this machine holds, as `sync show` lists them,
/// for the app's Settings › Sync, which only shows them (sync-service
/// FR-042): `conn` reads this machine's database. Each says whether this
/// machine's agents settle it (`here`) and whether it can only be dropped.
pub fn unsettled(conn: &rusqlite::Connection, holdings: &Holdings) -> Result<Vec<Value>> {
    let mut listed: Vec<(Conflict, Option<Machine>)> = conflicts::unsettled(conn)?
        .into_iter()
        .map(|conflict| (conflict, None))
        .collect();
    for copy in &holdings.copies {
        // A copy that can't be read now is left out, as `sync show` does.
        let Ok(found) = copy
            .open()
            .and_then(|mut store| store.read(conflicts::unsettled))
        else {
            continue;
        };
        listed.extend(
            found
                .into_iter()
                .map(|conflict| (conflict, Some(copy.machine.clone()))),
        );
    }
    Ok(listed
        .into_iter()
        .map(|(conflict, copy)| {
            json!({
                "id": conflict.id(),
                "workspace": conflict.workspace_name,
                "session": conflict.session_name,
                "machine": machine_of(holdings, &conflict),
                "here": copy.is_none() && settles_here(&conflict, holdings),
                "kind": conflict.kind,
                "code": conflict.code,
                "message": message_of(&conflict),
                "drop_only": conflict.drop_only(),
                "raised_at": conflict.raised_at,
                "copy": copy.map(|copy| copy.name),
                "earlier_identity": conflict.earlier_identity,
                "earlier_service": conflict.earlier_service,
            })
        })
        .collect())
}

/// The conflicts `read` finds in this machine's database, then in each
/// copy here.
fn everywhere(
    ctx: &mut Context,
    holdings: &Holdings,
    read: impl Fn(&rusqlite::Connection) -> Result<Vec<Conflict>>,
) -> Result<Vec<Listed>> {
    let read = |conn: &rusqlite::Connection| {
        read(conn)?
            .into_iter()
            .map(|conflict| {
                let share = share_of(conn, &conflict)?;
                Ok((conflict, share))
            })
            .collect::<Result<Vec<_>>>()
    };
    let mut listed: Vec<Listed> = ctx
        .read_db(read)?
        .into_iter()
        .map(|(conflict, share)| Listed {
            conflict,
            copy: None,
            share,
        })
        .collect();
    for copy in &holdings.copies {
        // A copy that can't be read now is left out, as reads leave it.
        let Ok(found) = copy.open().and_then(|mut store| store.read(read)) else {
            continue;
        };
        listed.extend(found.into_iter().map(|(conflict, share)| Listed {
            conflict,
            copy: Some(copy.machine.clone()),
            share,
        }));
    }
    Ok(listed)
}

/// What the later share a `WORKSPACE_SHARED_FIRST` conflict holds holds
/// beyond the workspace in the database it's in: each row the workspace
/// lacks, and each value it holds differently, beside the workspace's
/// (round 5 of #268's review, M1). Once a redo settled it, what the redo
/// left: each clash, and each row it couldn't add, so the share's side
/// stays in view (round 6, H-2 and L-4). None once a drop settled it.
fn share_of(conn: &rusqlite::Connection, conflict: &Conflict) -> Result<Option<Beyond>> {
    let redone = conflict.settlement.as_deref() == Some("redo");
    if conflict.code != ErrorCode::WorkspaceSharedFirst.as_str()
        || (conflict.settled_at.is_some() && !redone)
    {
        return Ok(None);
    }
    let Some(held) = conflict.held.first() else {
        return Ok(None);
    };
    let Ok(envelope) = orcnotes_core::sync::operation::Envelope::from_json(&held.envelope) else {
        return Ok(None);
    };
    later::describe(conn, &envelope, conflict.number)
}

/// What a row, value or removal a redo leaves waits on, for `sync show`'s
/// text; empty when it waits on nothing. A row only an earlier share holds
/// arrives with its settle; one a removal here took away, or that no share
/// brings, arrives only when made here by hand; a removal waits for the
/// rows here that still name what it removes to change (rounds 7 and 8 of
/// #268's review, H-C and R8-H3).
fn waits_on(needs: &[later::Need], removal: bool) -> String {
    if needs.is_empty() {
        return String::new();
    }
    let named: Vec<String> = needs
        .iter()
        .map(|need| match (&need.held_by, removal) {
            (_, true) => need.what.clone(),
            (Some(id), false) => format!("{}, which only {id} holds: settle {id} first", need.what),
            (None, false) => format!(
                "{}, which isn't here and no share here brings: make it here by hand, then redo",
                need.what
            ),
        })
        .collect();
    format!(" (waits on {})", named.join("; "))
}

/// A machine's name, from its global ID.
fn name_of(holdings: &Holdings, id: &str) -> String {
    holdings
        .this
        .iter()
        .chain(holdings.copies.iter().map(|copy| &copy.machine))
        .chain(&holdings.known)
        .find(|machine| machine.id == id)
        .map_or_else(|| id.to_owned(), |machine| machine.name.clone())
}

/// The name of the machine that wrote `conflict`'s operation: as the
/// service listed it, else as the database it's in last knew it, as for a
/// conflict from an earlier service (the final round of #251's review, L1).
fn machine_of(holdings: &Holdings, conflict: &Conflict) -> String {
    let named = name_of(holdings, &conflict.machine);
    match &conflict.machine_name {
        Some(name) if named == conflict.machine => name.clone(),
        _ => named,
    }
}

/// The commands that settle `conflict`, when this machine settles it: one
/// in this machine's database, of its own session, numbered.
fn commands(listed: &Listed, holdings: &Holdings) -> Vec<String> {
    let conflict = &listed.conflict;
    if listed.copy.is_none() && settles_here(conflict, holdings) && conflict.settled_at.is_none() {
        conflict.settle_commands()
    } else {
        Vec::new()
    }
}

/// Whether `conflict`, in this machine's database, holds this machine's
/// writes, so its agents settle it.
fn settles_here(conflict: &Conflict, holdings: &Holdings) -> bool {
    holdings
        .this
        .as_ref()
        .is_some_and(|this| this.id == conflict.machine_now)
}

/// A conflict's refusal, and why only the drop is left, when the refusal
/// doesn't say it.
fn message_of(conflict: &Conflict) -> String {
    match conflict.removed_unsaid() {
        Some(removed) => format!(
            "{}; and it can't be redone, as it holds an operation that names {removed}, which never comes back",
            conflict.refusal()
        ),
        None => conflict.refusal(),
    }
}

fn to_json(listed: &Listed, holdings: &Holdings) -> Value {
    let conflict = &listed.conflict;
    json!({
        "id": conflict.id(),
        "workspace": conflict.workspace_name,
        "session": conflict.session_name,
        "machine": machine_of(holdings, conflict),
        "kind": conflict.kind,
        "code": conflict.code,
        "message": message_of(conflict),
        "held": conflict.held.iter().map(|held| json!({"op": held.op, "kind": held.kind})).collect::<Vec<_>>(),
        "raised_at": conflict.raised_at,
        "settled": conflict.settled_at.as_ref().map(|at| json!({
            "at": at,
            "settlement": conflict.settlement,
        })),
        "copy": listed.copy.as_ref().map(|copy| copy.name.clone()),
        "commands": commands(listed, holdings),
        "earlier_identity": conflict.earlier_identity,
        "earlier_service": conflict.earlier_service,
        "share": listed.share,
    })
}

fn to_text(listed: &Listed, shown: &Value) -> String {
    let conflict = &listed.conflict;
    let id = match conflict.id() {
        Some(id) => id,
        None if conflict.earlier_service => match conflict.earlier_id() {
            Some(was) => format!("(from the earlier sync service, where it was {was})"),
            None => "(from the earlier sync service)".to_owned(),
        },
        None => "(not numbered yet: run `orcnotes sync now`)".to_owned(),
    };
    let machine = shown["machine"].as_str().unwrap_or("?");
    // A later share of a switch holds no session (round 4 of #268's
    // review, N2).
    let held_by = match (&conflict.session, &conflict.session_name) {
        (None, _) => format!("share by {machine}"),
        (Some(_), session) => format!("session {} on {machine}", session.as_deref().unwrap_or("?")),
    };
    let place = match &listed.copy {
        Some(copy) => format!(" in the copy of {}", copy.name),
        None => String::new(),
    };
    let held: Vec<&str> = conflict
        .held
        .iter()
        .map(|held| held.kind.as_str())
        .collect();
    let mut lines = vec![
        format!(
            "{id}  {held_by}, workspace '{}'{place}",
            conflict.workspace_name
        ),
        format!(
            "  its {} was refused where the sync service ordered it: {}: {}",
            conflict.kind,
            conflict.code,
            conflict.refusal()
        ),
        format!("  holds {}: {}", held.len(), held.join(", ")),
    ];
    if let Some(share) = &listed.share {
        let redone = conflict.settled_at.is_some();
        for lacked in &share.lacked {
            let waits = waits_on(&lacked.needs, false);
            lines.push(format!("  lacked here: {}{waits}", lacked.what));
        }
        for change in &share.changed {
            // Once a redo ran, what differs is what stands here now: a
            // clash, kept as here, or one changed here since; only a value
            // that waits on something is one the redo left (round 9 of
            // #268's review, R9-L2).
            let verb = match (change.clash, redone, change.needs.is_empty()) {
                (true, true, _) => "both changed; here's stands",
                (true, false, _) => "both changed; a redo keeps here's",
                (false, true, false) => "the redo left it as here for now",
                (false, true, true) => "here's stands",
                (false, false, true) => "a redo takes the share's",
                (false, false, false) => "a redo leaves it as here for now",
            };
            lines.push(format!(
                "  {} {}: here {}, in the share {} ({verb}){}",
                change.what,
                change.field,
                change.here,
                change.share,
                waits_on(&change.needs, change.field == "removed")
            ));
        }
    }
    if let Some(at) = &conflict.settled_at {
        lines.push(format!(
            "  settled ({}) at {at}",
            conflict.settlement.as_deref().unwrap_or("?")
        ));
    }
    let commands: Vec<String> = shown["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|command| command.as_str().map(|command| format!("`{command}`")))
        .collect();
    if conflict.earlier_service && conflict.settled_at.is_none() {
        lines.push(format!("  {EARLIER_SERVICE}"));
    } else if conflict.earlier_identity && conflict.settled_at.is_none() {
        lines.push(format!("  {}", earlier_identity_note(machine)));
    } else if commands.is_empty() && conflict.settled_at.is_none() {
        // Unsettled: who settles it, and where (round 5 of #268's review,
        // L2).
        lines.push(match conflict.session {
            Some(_) => format!("  unsettled: the session's agent settles it on {machine}"),
            None => format!("  unsettled: the agent on {machine} settles it there"),
        });
    } else if !commands.is_empty() {
        lines.push(format!("  settle: {}", commands.join(" or ")));
        if conflict.is_taken_name() {
            lines.push("  then start the session under another name".to_owned());
        } else if conflict.removed.is_some() {
            let why = conflict
                .removed_unsaid()
                .map(|removed| format!(", as it holds an operation that names {removed}"))
                .unwrap_or_default();
            lines.push(format!(
                "  it can't be redone{why}: drop it, then make the change again on what's there now"
            ));
        }
    }
    lines.join("\n")
}

/// `orcnotes sync settle <id> --redo|--drop --reason <text>`: settles a
/// conflict holding a session of this machine, in that session, recording
/// a `sync.settle` operation. With `--redo`, the held operations apply
/// again here, in order, in the same transaction, and a refusal of any of
/// them refuses the settle. Replayed on another machine, it marks the
/// conflict settled, and the replay applies the held operations after it.
pub fn settle(id: &str, redo: bool, reason: &str, ctx: &mut Context) -> CommandResult {
    let settlement = if redo { "redo" } else { "drop" };
    let number = conflicts::parse_id(id)?;
    if ctx.is_replaying() {
        ctx.store_write(|tx| {
            let by = orcnotes_core::sync::scope::op();
            conflicts::settle(tx, number, settlement, by.as_deref(), &clock::now()).map(|_| ())
        })?;
        return Ok(Output::new(json!({}), String::new()));
    }
    Reason::new(reason, "reason")?;
    let data = ctx.store()?.data_dir();
    let holdings = Holdings::read(&data)?;
    let Some(this) = holdings.this.clone() else {
        return Err(Error::new(
            ErrorCode::SyncNotConnected,
            "this machine isn't connected to a sync service, so it holds no sync conflicts to settle; connect it with `orcnotes sync connect`",
        )
        .into());
    };
    let found = ctx.read_db(|tx| conflicts::find(tx, number))?;
    let Some(conflict) = found else {
        let in_copy = everywhere(ctx, &holdings, |conn| {
            Ok(conflicts::find(conn, number)?.into_iter().collect())
        })?
        .into_iter()
        .find(|listed| listed.copy.is_some());
        if let Some(listed) = in_copy {
            return Err(on_other_machine(id, &listed.conflict, &holdings).into());
        }
        // One this machine had on the service it switched from keeps no ID
        // here (the owner's "Settle first", 2026-12-16).
        let earlier = ctx
            .read_db(conflicts::unsettled)?
            .into_iter()
            .find(|conflict| conflict.earlier_id().as_deref() == Some(id));
        return Err(match earlier {
            Some(conflict) => Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{id} was a sync conflict on {} on the earlier sync service: {EARLIER_SERVICE}",
                    holds(&conflict)
                ),
            )
            .with_details(json!({
                "conflict": id,
                "session": conflict.session_name,
                "earlier_service": true,
            })),
            None => conflicts::not_found(id),
        }
        .into());
    };
    // This machine's conflict under any identity it connected as, which
    // its own database resolves to the one it connects as now (#235).
    if conflict.machine_now != this.id {
        return Err(on_other_machine(id, &conflict, &holdings).into());
    }
    if redo && conflict.is_moved_session() && conflict.settled_at.is_none() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{id} holds this machine's write in the session '{}', which moved to another machine before the write reached the sync service, so it never applies while the session runs there and can't be redone; run `orcnotes sync settle {id} --drop --reason <why>`",
                conflict.session_name.as_deref().unwrap_or("?")
            ),
        )
        .with_details(json!({ "conflict": id, "session": conflict.session_name }))
        .into());
    }
    if redo && conflict.session_moved_away() && conflict.settled_at.is_none() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{id} holds this machine's writes in the session '{}', which has since moved to {}, so only that machine writes in it and they never apply while it runs there; they can't be redone, so run `orcnotes sync settle {id} --drop --reason <why>`",
                conflict.session_name.as_deref().unwrap_or("?"),
                name_of(&holdings, conflict.session_machine.as_deref().unwrap_or("?"))
            ),
        )
        .with_details(json!({ "conflict": id, "session": conflict.session_name }))
        .into());
    }
    if redo && conflict.is_taken_name() && conflict.settled_at.is_none() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{id} holds this machine's start of the session '{}', whose name another machine's session holds, deleted or not, so it never applies and can't be redone; run `orcnotes sync settle {id} --drop --reason <why>`, then start the session under another name",
                conflict.session_name.as_deref().unwrap_or("?")
            ),
        )
        .with_details(json!({ "conflict": id, "session": conflict.session_name }))
        .into());
    }
    if redo && let Some(removed) = &conflict.removed {
        let later = match conflict.held.len() - 1 {
            0 => String::new(),
            n => format!(
                ", letting go the {n} later {} held with it, which `orcnotes sync show {id}` lists",
                if n == 1 { "operation" } else { "operations" }
            ),
        };
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{id} holds an operation that names {removed}. What was deleted, removed or merged never comes back, so the operation never applies and can't be redone; run `orcnotes sync settle {id} --drop --reason <why>`{later}, then make the change again on what's there now"
            ),
        )
        .with_details(json!({ "conflict": id, "session": conflict.session_name }))
        .into());
    }
    if let Some(at) = &conflict.settled_at {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{id} was already settled ({}) at {at}",
                conflict.settlement.as_deref().unwrap_or("?")
            ),
        )
        .into());
    }
    // The settle acts in the conflict's workspace, and in the session it
    // holds when that session is here: its operation names them.
    ctx.workspace_flag = Some(conflict.workspace_name.clone());
    ctx.session_flag = conflict
        .session_here
        .then(|| conflict.session_name.clone())
        .flatten();
    ctx.store()?.begin_catch_up()?;
    let settled = settle_here(ctx, number, settlement, redo);
    ctx.store()?.end_catch_up(settled.is_ok())?;
    let (conflict, left) = settled?;
    if let Some(session) = &ctx.session_flag.clone() {
        ctx.act_in(session.clone());
    }
    let held = conflict.held.len();
    let text = if redo {
        let mut text = format!(
            "Settled {id} by doing it again: its {held} held {} applied again, in order.",
            if held == 1 { "operation" } else { "operations" }
        );
        // What a later share's redo couldn't write, because it names a row
        // neither the workspace nor the share holds, keeps the conflict
        // open (rounds 6 and 7 of #268's review, H-2 and H-C).
        if !left.is_empty() {
            text.push_str(&format!(
                " It left what it can't write yet: {}. So {id} stays open, and `orcnotes sync show {id}` lists what each waits on. A row a removal here took away, or that no share brings, doesn't come back by itself: re-create it here by hand, or change what here still names a row the share removes, then redo {id} again; or let them go with `orcnotes sync settle {id} --drop --reason <why>`.",
                left.join("; ")
            ));
        }
        text
    } else {
        format!(
            "Settled {id} by dropping it: its {held} held {} never apply.",
            if held == 1 { "operation" } else { "operations" }
        )
    };
    Ok(Output::new(
        json!({
            "conflict": id,
            "settlement": settlement,
            "session": conflict.session_name,
            "held": held,
            "left": left,
        }),
        text,
    ))
}

/// Settles `sc<number>` in the catch-up's transaction, recording the
/// settle's operation, and with `redo` applies the held operations again,
/// keeping what they changed in the settle's undo log, so rewinding the
/// settle takes them back too.
fn settle_here(
    ctx: &mut Context,
    number: i64,
    settlement: &str,
    redo: bool,
) -> Result<(Conflict, Vec<String>)> {
    // The settle's own time, which its operation carries, so a redo writes
    // at it here as every machine replaying it does (round 6 of #268's
    // review, L-2).
    let (conflict, settled_at) = ctx.store_write(|tx| {
        let by = orcnotes_core::sync::scope::op();
        let at = clock::now();
        conflicts::settle(tx, number, settlement, by.as_deref(), &at).map(|found| (found, at))
    })?;
    if !redo {
        return Ok((conflict, Vec::new()));
    }
    let op: Option<String> = ctx.read_db(|tx| {
        Ok(tx
            .query_row(
                "SELECT settled_by_op FROM sync_conflicts WHERE number = ?1",
                [number],
                |row| row.get(0),
            )
            .unwrap_or(None))
    })?;
    let mut store = ctx.take_store()?;
    store.capture_undo();
    let (mut store, redone) =
        crate::conflicts::redo(store, &conflict, &clock::system_now(), &settled_at);
    let undo = store.take_undo();
    ctx.put_store(store);
    let left = redone?;
    let undo = undo?;
    if let Some(op) = op {
        ctx.store()?.write_unscoped(|tx| {
            use rusqlite::OptionalExtension;
            let kept: Option<String> = tx
                .query_row("SELECT undo FROM sync_undo WHERE op = ?1", [&op], |row| {
                    row.get(0)
                })
                .optional()?;
            if let Some(kept) = kept {
                let mut statements: Vec<String> = serde_json::from_str(&undo)?;
                statements.extend(serde_json::from_str::<Vec<String>>(&kept)?);
                tx.execute(
                    "UPDATE sync_undo SET undo = ?2 WHERE op = ?1",
                    rusqlite::params![op, serde_json::to_string(&statements)?],
                )?;
            }
            Ok(())
        })?;
    }
    Ok((conflict, left))
}

/// What a conflict holds, for a message: its session, or, with none, a
/// later share of a switch (round 4 of #268's review, N2).
fn holds(conflict: &Conflict) -> String {
    match (&conflict.session, &conflict.session_name) {
        (None, _) => "a later share of the workspace".to_owned(),
        (Some(_), session) => format!("the session '{}'", session.as_deref().unwrap_or("?")),
    }
}

/// The refusal for settling a conflict of another machine's session here.
fn on_other_machine(id: &str, conflict: &Conflict, holdings: &Holdings) -> Error {
    let machine = machine_of(holdings, conflict);
    let session = conflict.session_name.as_deref().unwrap_or("?");
    if conflict.earlier_identity {
        return Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{id} holds {}: {}",
                holds(conflict),
                earlier_identity_note(&machine)
            ),
        )
        .with_details(json!({
            "conflict": id,
            "machine": machine,
            "session": session,
            "earlier_identity": true,
        }));
    }
    let settles = if conflict.drop_only() {
        format!("run `orcnotes sync settle {id} --drop --reason <why>` on {machine}")
    } else {
        format!(
            "run `orcnotes sync settle {id} --redo --reason <why>` or `--drop --reason <why>` on {machine}"
        )
    };
    let only = if conflict.session.is_some() {
        "that session's agent"
    } else {
        "that machine's agent"
    };
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{id} holds {} on {machine}, and only {only} settles it: {settles}",
            holds(conflict)
        ),
    )
    .with_details(json!({ "conflict": id, "machine": machine, "session": session }))
}

/// What a conflict raised on the sync service this machine switched from
/// says: its machine settles it there, or it stays as it is (the owner's
/// "Settle first", 2026-12-16).
const EARLIER_SERVICE: &str = "it was raised on the earlier sync service, which a settle of it reaches and this one doesn't, so it has no ID here, holds nothing, and nothing here can settle it; it stays listed and needs nothing from you";

/// What a conflict raised under this machine's earlier identity `machine`
/// says, for one the service still listed when this machine connected
/// afresh: nothing records that identity as this machine, even once the
/// admin removes it, so the conflict holds none of this machine's writes
/// and no machine settles it (round 3 of #245's review, L1).
fn earlier_identity_note(machine: &str) -> String {
    format!(
        "it was raised under this machine's earlier identity {machine}, which the sync service still listed when this machine connected again as a new machine, so it holds none of this machine's writes now and nothing here can settle it; it stays listed, even once that identity is removed, and needs nothing from you"
    )
}
