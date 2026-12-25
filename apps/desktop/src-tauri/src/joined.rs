//! A shared workspace as the app's views show it: every machine's part in one
//! list (sync-service FR-064, ADR 0031).
//!
//! `commands.rs` reads one workspace; for a linked one, it reads each part
//! the same way and joins the results here, so everything that decides what
//! a joined list holds is in this one place. An item of a joined list is its
//! machine and its short ID, since `e1` may be in two parts: [`mark`] gives
//! each its `machine`, `read_only`, `reference`, and `workspace`, the name of
//! its part there, which together open it at its own machine's route.
//!
//! A read that names a session or a parent entry names one machine's, so it
//! stays in the part it was asked of.

use crate::commands::FilterArgs;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use orcnotes::group::{Group, Groups, Part};
use orcnotes::holders::{Copy, Holder, Holdings};
use orcnotes::merged::Merges;
use orcnotes_core::ErrorCode;
use orcnotes_core::reference::Target;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// How many items a page of the joined activity feed holds, as one
/// workspace's does.
const PAGE: usize = 100;

/// The group the workspace `name` is in, on this machine or, with
/// `machine`, in that machine's copy; `None` for one that isn't linked.
pub fn group_of(
    state: &AppState,
    machine: Option<&str>,
    name: &str,
) -> CommandResult<Option<Group>> {
    let held = Holdings::read(state.dir())?;
    let holder = match machine {
        Some(machine) => Holder::Copy(state.copy(machine)?),
        None => Holder::Here,
    };
    Ok(Groups::read(&held)?.of(&holder, name).cloned())
}

/// Marks `item`, from `part`, with whose it is and the workspace it's in
/// there.
fn mark(part: &Part, item: &mut Value, target: Target) {
    part.mark(item, target);
    if let Some(object) = item.as_object_mut() {
        object.insert("workspace".to_owned(), json!(part.workspace.name));
    }
}

/// An item's own ID or name, from its JSON.
fn text(item: &Value, field: &str) -> String {
    item[field].as_str().unwrap_or_default().to_owned()
}

/// Marks each entry in the JSON list `items`.
fn mark_entries(part: &Part, items: &mut Value) {
    for item in items.as_array_mut().into_iter().flatten() {
        let id = text(item, "id");
        mark(part, item, Target::Entry(id));
    }
}

/// Takes the field `field`, a list, out of `value`.
fn take(value: &mut Value, field: &str) -> Vec<Value> {
    match value[field].take() {
        Value::Array(items) => items,
        _ => Vec::new(),
    }
}

/// Joins lists that are each newest first into one that is too, by the time
/// in `field`. Each list keeps its own order, which its machine's writes
/// set, so a clock that jumped never reorders one machine's items; a tie
/// goes to the earlier list, this machine's first.
fn newest_first(lists: Vec<Vec<Value>>, field: &str) -> Vec<(usize, Value)> {
    let mut lists: Vec<_> = lists
        .into_iter()
        .map(|list| list.into_iter().peekable())
        .collect();
    let mut joined = Vec::new();
    loop {
        let mut newest: Option<(usize, String)> = None;
        for (index, list) in lists.iter_mut().enumerate() {
            let Some(at) = list.peek().map(|item| text(item, field)) else {
                continue;
            };
            if newest.as_ref().is_none_or(|(_, time)| at > *time) {
                newest = Some((index, at));
            }
        }
        let Some((index, _)) = newest else {
            return joined;
        };
        joined.extend(lists[index].next().map(|item| (index, item)));
    }
}

/// Whether a part refuses a filter because it has no such workflow or
/// status, which in a joined list means that it holds nothing that matches.
fn has_none(error: &orcnotes_core::Error) -> bool {
    matches!(
        error.code,
        ErrorCode::WorkflowNotFound | ErrorCode::StatusNotFound
    )
}

/// Leaves out of the JSON list `items` each entry merged into another, which
/// the kept entry stands for (sync-service FR-065), and gives the others
/// what was merged into them and, when one changed since it was merged, into
/// what.
fn leave_out(merges: &Merges, part: &Part, items: &mut Value) {
    if let Some(items) = items.as_array_mut() {
        items.retain_mut(|item| {
            let id = text(item, "id");
            merges.describe(part, &id, item);
            merges.kept(part, &id).is_none()
        });
    }
}

/// As [`leave_out`], for the cards of a map and those inside them: what's
/// inside a card that's left out takes its place. A card's `blocked_by`
/// drops each finished one left out, since the map has no card that shows
/// it's done.
fn leave_out_cards(merges: &Merges, part: &Part, cards: &mut Value) {
    let Some(held) = cards.as_array_mut() else {
        return;
    };
    let mut shown = Vec::new();
    for mut card in std::mem::take(held) {
        leave_out_cards(merges, part, &mut card["children"]);
        if let Some(blockers) = card["blocked_by"].as_array_mut() {
            blockers.retain(|id| !id.as_str().is_some_and(|id| merges.finished_away(part, id)));
        }
        if merges.kept(part, &text(&card, "id")).is_none() {
            shown.push(card);
        } else {
            shown.extend(take(&mut card, "children"));
        }
    }
    *held = shown;
}

/// Leaves merged entries out of the map `built` of a session or an entry in
/// `part`; the entry it's of always shows.
pub fn leave_out_of_map(merges: &Merges, part: &Part, built: &mut Value) {
    for lane in built["sessions"].as_array_mut().into_iter().flatten() {
        leave_out_cards(merges, part, &mut lane["entries"]);
    }
    if !built["entry"].is_null() {
        leave_out_cards(merges, part, &mut built["entry"]["children"]);
    }
}

/// Adds to `detail`, an entry's own view, what was merged into it and what
/// it was merged into, and, by ID, the entry kept in place of each one it
/// links to that was merged.
pub fn entry(merges: &Merges, part: &Part, detail: &mut Value) {
    let id = text(&detail["entry"], "id");
    merges.describe(part, &id, &mut detail["entry"]);
    let mut linked: Vec<String> = Vec::new();
    linked.extend(detail["entry"]["parent"].as_str().map(str::to_owned));
    for field in ["blocked_by", "related_to"] {
        let ids = detail["entry"][field].as_array().into_iter().flatten();
        linked.extend(ids.filter_map(|id| id.as_str().map(str::to_owned)));
    }
    for field in ["children", "blocks"] {
        let entries = detail[field].as_array().into_iter().flatten();
        linked.extend(entries.map(|entry| text(entry, "id")));
    }
    let kept: BTreeMap<String, Value> = linked
        .into_iter()
        .filter_map(|id| Some((id.clone(), merges.kept_entry(part, &id)?)))
        .collect();
    detail["kept"] = json!(kept);
}

/// What each part answers `read` with. A part without the workflow or
/// status asked for is left out, unless every part lacks it: then the first
/// part's refusal stands, as it does for one workspace. Another machine's
/// part that can't be read now is left out too, unless it's the only one.
pub fn each<T>(
    group: &Group,
    mut read: impl FnMut(&Connection, &Part) -> orcnotes_core::Result<T>,
) -> CommandResult<Vec<(&Part, T)>> {
    let mut answers = Vec::new();
    let mut refusal = None;
    for part in &group.parts {
        match part.read(|tx, _| read(tx, part)) {
            Ok(answer) => answers.push((part, answer)),
            Err(error) if has_none(&error) => {
                refusal.get_or_insert(error);
            }
            Err(error) if part.is_here() => return Err(error.into()),
            Err(error) => {
                refusal.get_or_insert(error);
            }
        }
    }
    match refusal {
        Some(error) if answers.is_empty() => Err(error.into()),
        _ => Ok(answers),
    }
}

/// Whether a view with `filter` shows the whole group: a session's or a
/// parent's entries are one machine's.
pub fn whole(filter: &FilterArgs) -> bool {
    filter.session.is_none() && filter.parent.is_none()
}

/// Whether `part` is the workspace `name` on `machine`, or, with none, on
/// this machine.
pub fn is(part: &Part, machine: Option<&str>, name: &str) -> bool {
    part.copy().map(|copy| copy.machine.id.as_str()) == machine && part.workspace.name == name
}

/// The parts a view of the workspace asked of `machine` shows: every one,
/// or, unless it's `whole`, the one asked.
pub fn shown(mut group: Group, machine: Option<&str>, name: &str, whole: bool) -> Group {
    if !whole {
        group.parts.retain(|part| is(part, machine, name));
    }
    group
}

/// Each part's machine and age, for a view of the group, and how many
/// more parts are linked but not here.
fn describe(group: &Group, value: &mut Value) {
    value["parts"] = json!(group.parts.iter().map(Part::data).collect::<Vec<_>>());
    value["not_here_yet"] = json!(group.not_here_yet);
}

/// A workspace's detail, joined from each part's: the shared name and
/// reference as this machine's part has them, every session, and every
/// workflow and status any part has.
pub fn workspace(group: &Group, parts: Vec<(&Part, Value)>) -> Value {
    let first = &group.parts[0];
    let mut sessions = Vec::new();
    let mut workflows: Vec<Value> = Vec::new();
    for (part, mut detail) in parts {
        for mut session in take(&mut detail, "sessions") {
            let name = text(&session, "name");
            mark(part, &mut session, Target::Session(name));
            sessions.push(session);
        }
        for theirs in take(&mut detail, "workflows") {
            match workflows
                .iter_mut()
                .find(|known| known["name"] == theirs["name"])
            {
                Some(known) => join_workflow(known, theirs),
                None => workflows.push(theirs),
            }
        }
    }
    let mut joined = json!({
        "sessions": sessions,
        "workflows": workflows,
        "reference": first.reference(Target::Workspace),
        "workspace": first.workspace,
    });
    describe(group, &mut joined);
    joined
}

/// Adds to `known` the statuses and transitions only `theirs`, another
/// machine's workflow of the same name, has.
fn join_workflow(known: &mut Value, mut theirs: Value) {
    for status in take(&mut theirs, "statuses") {
        if let Some(statuses) = known["statuses"].as_array_mut()
            && !statuses.iter().any(|held| held["name"] == status["name"])
        {
            statuses.push(status);
        }
    }
    for transition in take(&mut theirs, "transitions") {
        if let Some(transitions) = known["transitions"].as_array_mut()
            && !transitions
                .iter()
                .any(|held| held["from"] == transition["from"] && held["to"] == transition["to"])
        {
            transitions.push(transition);
        }
    }
}

/// The entries and fog each part listed, as one list, most recently changed
/// first, without those merged into others.
pub fn entries(merges: &Merges, parts: Vec<(&Part, Value)>) -> Value {
    let mut lists = Vec::new();
    let mut fog = Vec::new();
    for (part, mut listed) in parts {
        leave_out(merges, part, &mut listed["entries"]);
        mark_entries(part, &mut listed["entries"]);
        lists.push(take(&mut listed, "entries"));
        for mut item in take(&mut listed, "fog") {
            let id = text(&item, "id");
            mark(part, &mut item, Target::Entry(id));
            // Fog has no reference of its own.
            item.as_object_mut()
                .map(|object| object.remove("reference"));
            fog.push(item);
        }
    }
    let entries: Vec<Value> = newest_first(lists, "updated_at")
        .into_iter()
        .map(|(_, entry)| entry)
        .collect();
    json!({ "entries": entries, "fog": fog })
}

/// Each part's workspace map, as one: a lane for each session, this
/// machine's first, each marked with its machine. Its cards' IDs are that
/// machine's.
pub fn map(merges: &Merges, parts: Vec<(&Part, Value)>) -> Value {
    let mut sessions = Vec::new();
    for (part, mut built) in parts {
        leave_out_of_map(merges, part, &mut built);
        for mut lane in take(&mut built, "sessions") {
            let name = text(&lane, "session");
            mark(part, &mut lane, Target::Session(name));
            sessions.push(lane);
        }
    }
    json!({ "scope": "workspace", "entry": null, "sessions": sessions })
}

/// Where the next, older page of an activity feed starts: before one
/// version, or, in a joined feed, before one in each part, by the part's
/// global ID, since each machine numbers its own.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Before {
    Version(i64),
    Parts(BTreeMap<String, i64>),
}

impl Before {
    /// The version the workspace `gid`'s next page starts before.
    pub fn of(&self, gid: &str) -> Option<i64> {
        match self {
            Before::Version(version) => Some(*version),
            Before::Parts(parts) => parts.get(gid).copied(),
        }
    }
}

/// A page of each part's activity, as one page, newest first.
pub fn activity(parts: Vec<(&Part, Value)>, before: Option<&Before>) -> Value {
    let mut next = match before {
        Some(Before::Parts(parts)) => parts.clone(),
        _ => BTreeMap::new(),
    };
    let mut more = false;
    let mut gids = Vec::new();
    let mut lists = Vec::new();
    for (part, mut page) in parts {
        more |= !page["next_before"].is_null();
        gids.push(part.gid.clone());
        let mut items = take(&mut page, "items");
        for item in &mut items {
            let (entry, version) = (text(item, "entry"), item["version"].as_i64());
            let target = Target::Version {
                entry,
                version: version.unwrap_or_default(),
            };
            mark(part, item, target);
        }
        lists.push(items);
    }
    let mut joined = newest_first(lists, "written_at");
    more |= joined.len() > PAGE;
    joined.truncate(PAGE);
    let mut items = Vec::new();
    for (part, item) in joined {
        if let Some(version) = item["version_id"].as_i64() {
            next.insert(gids[part].clone(), version);
        }
        items.push(item);
    }
    json!({ "items": items, "next_before": more.then_some(next) })
}

/// Whether `row`, a card or a Waiting on you group named by `field`, is
/// `part`'s.
fn is_parts(row: &Value, field: &str, part: &Part) -> bool {
    let machine = (row["read_only"] == true)
        .then(|| row["machine"]["id"].as_str())
        .flatten();
    is(part, machine, row[field].as_str().unwrap_or_default())
}

/// Takes `group`'s own rows out of `rows`, each with its part, in the
/// group's order, and gives the place the first of them had.
fn gather<'a>(
    rows: &mut Vec<Value>,
    field: &str,
    group: &'a Group,
) -> (usize, Vec<(&'a Part, Value)>) {
    let at = rows
        .iter()
        .position(|row| group.parts.iter().any(|part| is_parts(row, field, part)))
        .unwrap_or(rows.len());
    let mut found = Vec::new();
    for part in &group.parts {
        if let Some(index) = rows.iter().position(|row| is_parts(row, field, part)) {
            found.push((part, rows.remove(index)));
        }
    }
    (at, found)
}

/// Puts one card in `cards` for each shared workspace, in place of one for
/// each machine: this machine's, or the first machine's when this one has no
/// part, with every part's sessions, entries waiting, and last activity.
pub fn cards(cards: &mut Vec<Value>, groups: &Groups) -> orcnotes_core::Result<()> {
    for group in groups.all() {
        let (at, parts) = gather(cards, "name", group);
        let Some(mut card) = parts.first().map(|(_, card)| card.clone()) else {
            continue;
        };
        let sum = |field: &str| -> i64 {
            parts
                .iter()
                .filter_map(|(_, card)| card[field].as_i64())
                .sum()
        };
        card["open_sessions"] = json!(sum("open_sessions"));
        let merges = group.merges()?;
        let left_out: i64 = parts
            .iter()
            .map(|(part, _)| merges.waiting_left_out(part))
            .sum();
        card["waiting_on_human"] = json!(sum("waiting_on_human") - left_out);
        card["last_activity_at"] = json!(
            parts
                .iter()
                .filter_map(|(_, card)| card["last_activity_at"].as_str())
                .max()
        );
        let mut sessions = Vec::new();
        let mut machines = Vec::new();
        for (index, (part, theirs)) in parts.iter().enumerate() {
            for mut session in take(&mut theirs.clone(), "sessions") {
                let name = text(&session, "name");
                mark(part, &mut session, Target::Session(name));
                sessions.push(session);
            }
            machines.push(place(part, theirs, index == 0));
        }
        card["sessions"] = json!(sessions);
        card["machines"] = json!(machines);
        card["reference"] = json!(parts[0].0.reference(Target::Workspace));
        describe(group, &mut card);
        cards.insert(at, card);
    }
    Ok(())
}

/// A shared workspace's row for the machine `part` is on, from that machine's
/// own card: where the part is there, and the machine's status. `home` marks
/// the card's own machine's.
fn place(part: &Part, card: &Value, home: bool) -> Value {
    let mut place = card["machines"]
        .as_array()
        .and_then(|places| places.iter().find(|place| place["home"] == true))
        .cloned()
        // While the connection is paused, a card has no places.
        .unwrap_or_else(|| {
            json!({
                "machine": { "slot": null },
                "this": part.is_here(),
                "status": null,
                "last_seen": null,
                "location": card["location"],
            })
        });
    if let Some(machine) = &part.machine {
        place["machine"]["id"] = json!(machine.id);
        place["machine"]["name"] = json!(machine.name);
    }
    place["home"] = json!(home);
    place["relation"] = json!(if home { "home" } else { "linked" });
    place["workspace"] = json!(part.workspace.name);
    place
}

/// Puts one Waiting on you group in `rows` for each shared workspace, in place
/// of one for each machine: every part's entries, most recently changed
/// first, each marked with its machine, without those merged into others. A
/// group left with none has no row, as a workspace with none has.
pub fn waiting(rows: &mut Vec<Value>, groups: &Groups) -> orcnotes_core::Result<()> {
    for group in groups.all() {
        let (at, parts) = gather(rows, "workspace", group);
        if parts.is_empty() {
            continue;
        }
        let first = &group.parts[0];
        let merges = group.merges()?;
        let lists = parts
            .into_iter()
            .map(|(part, mut row)| {
                leave_out(&merges, part, &mut row["entries"]);
                mark_entries(part, &mut row["entries"]);
                take(&mut row, "entries")
            })
            .collect();
        let entries: Vec<Value> = newest_first(lists, "updated_at")
            .into_iter()
            .map(|(_, entry)| entry)
            .collect();
        if entries.is_empty() {
            continue;
        }
        let mut row = json!({
            "workspace": first.workspace.name,
            "entries": entries,
            "machine": first.machine,
            "read_only": !first.is_here(),
        });
        describe(group, &mut row);
        rows.insert(at, row);
    }
    Ok(())
}

/// Drops from `elsewhere`, the other machines holding a workspace of the
/// same name, those whose own is part of `group`: they open as one workspace.
pub fn leave_out_parts(elsewhere: &mut Vec<Copy>, group: &Group, name: &str) {
    elsewhere.retain(|copy| {
        !group.parts.iter().any(|part| {
            part.workspace.name == name && part.copy().is_some_and(|held| held.dir == copy.dir)
        })
    });
}

/// The machine a reference into the workspace `name` on `machine`, a part of
/// `group`, names: always its own, so it opens the same thing on every
/// machine.
pub fn machine_name(group: &Group, machine: Option<&str>, name: &str) -> Option<String> {
    let part = group.parts.iter().find(|part| is(part, machine, name))?;
    part.machine.as_ref().map(|machine| machine.name.clone())
}

/// Refuses a delete of a shared workspace, which would read as one of the
/// whole group: a person unlinks it first (sync-service FR-064). One that a
/// copy which can't be read now may link is refused too.
pub fn refuse_delete(state: &AppState, machine: Option<&str>, name: &str) -> CommandResult<()> {
    let Some(group) = group_of(state, machine, name)? else {
        if machine.is_none() {
            orcnotes::group::refuse_unread(&Holdings::read(state.dir())?, name)?;
        }
        return Ok(());
    };
    let others: Vec<&str> = group
        .parts
        .iter()
        .filter(|part| !is(part, machine, name))
        .filter_map(|part| part.machine.as_ref())
        .map(|machine| machine.name.as_str())
        .collect();
    let with = match others.as_slice() {
        [] => "another machine's workspace".to_owned(),
        [one] => format!("the one on {one}"),
        [rest @ .., last] => format!("the ones on {} and {last}", rest.join(", ")),
    };
    let mut error = CommandError::new(
        "WORKSPACE_LINKED",
        format!(
            "The workspace '{name}' is linked with {with}, so it can't be deleted; nothing was changed. Unlink it first, with `orcnotes workspace unlink --reason <text>` in its checkout, then delete it."
        ),
    );
    error.details = Some(json!({ "workspace": name, "linked_with": others }));
    Err(error)
}
