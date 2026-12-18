//! Round 9 of #268's review: a randomized model test of a later share's
//! redo. Each case, from a seed, makes a random run of writes on the pc on
//! s2 once s2 has removed the mac, the share; a random run of writes on the
//! mac and the pc back on s1, the workspace; then random redos, drops and
//! further writes by either machine, the box linking `repo` or holding it in
//! a copy. Once a closing redo has run, re-creating by hand what it says
//! no share brings, it checks five invariants:
//!
//! 1. every database holding `repo` holds it alike;
//! 2. every write the workspace made after the first share is still there:
//!    a redo keeps the workspace's value of anything both changed, a clash;
//! 3. every write the share held is in the workspace, still listed in a
//!    conflict open on every machine, or let go by an explicit `--drop`,
//!    never only in a backup;
//! 4. no command, redo or write, fails with a raw `STORAGE` or constraint
//!    error;
//! 5. a redo that leaves rows lists exactly what it left, a redo again
//!    with nothing changed writes nothing, and what it left is written once
//!    what it needs is made here.
//!
//! The fixed seeds 1 to 16 run in CI. `ORCNOTES_LATER_CASES=<n>` runs `n`
//! more, from `ORCNOTES_LATER_SEED` on (1000 by default), on
//! `ORCNOTES_LATER_THREADS` threads (4 by default), and shrinks a failing
//! case to a minimal one, printed to commit as a named test;
//! `ORCNOTES_LATER_SHRINK=0` skips shrinking, and `ORCNOTES_LATER_VERBOSE`
//! prints each write's and redo's outcome.

use super::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// SplitMix64: a seeded generator, so a case is its seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

/// The statuses of `work` a write names: the baseline's, and two only
/// writes add.
const STATUSES: &[&str] = &[
    "todo",
    "doing",
    "waiting",
    "needs-human",
    "review",
    "blocked",
];

/// A write to `repo`.
#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    Title(u8, String),
    Body(u8, String),
    /// Moves an entry to a status of `work`.
    Status(u8, String),
    /// Moves an entry to `side`'s `open`.
    ToSide(u8),
    Log(String),
    StatusAdd(String),
    /// Removes a status of `work`, moving its entries to the second.
    StatusRemove(String, String),
    StatusRename(String, String),
    TransitionAdd(String, String),
    TransitionRemove(String, String),
    DeleteSide,
}

impl Write {
    fn args(&self) -> Vec<String> {
        let all = |args: &[&str]| args.iter().map(|arg| (*arg).to_owned()).collect();
        let entry = |number: &u8| format!("e{number}");
        match self {
            Write::Title(e, text) => all(&["entry", "edit", &entry(e), "--title", text]),
            Write::Body(e, text) => all(&["entry", "edit", &entry(e), "--body", text]),
            Write::Status(e, status) => all(&["entry", "status", &entry(e), status]),
            Write::ToSide(e) => all(&["entry", "workflow", &entry(e), "side", "--status", "open"]),
            Write::Log(text) => all(&["log", "add", text, "--no-promise"]),
            Write::StatusAdd(name) => all(&[
                "workflow", "status", "add", "work", name, "--group", "waiting",
            ]),
            Write::StatusRemove(name, to) => all(&[
                "workflow",
                "status",
                "remove",
                "work",
                name,
                "--move-to",
                to,
                "--reason",
                "Model.",
            ]),
            Write::StatusRename(from, to) => {
                all(&["workflow", "status", "rename", "work", from, to])
            }
            Write::TransitionAdd(from, to) => all(&[
                "workflow",
                "transition",
                "add",
                "work",
                "--from",
                from,
                "--to",
                to,
            ]),
            Write::TransitionRemove(from, to) => all(&[
                "workflow",
                "transition",
                "remove",
                "work",
                "--from",
                from,
                "--to",
                to,
            ]),
            Write::DeleteSide => all(&["workflow", "delete", "side"]),
        }
    }

    fn random(rng: &mut Rng, entries: &[u8], text: &mut usize) -> Write {
        let mut fresh = |kind: &str| {
            *text += 1;
            format!("{kind} {text}")
        };
        let entry = entries[rng.below(entries.len())];
        match rng.below(11) {
            0 => Write::Title(entry, fresh("Title")),
            1 => Write::Body(entry, fresh("Body")),
            2 | 3 => Write::Status(entry, rng.pick(STATUSES).to_owned()),
            4 => Write::ToSide(entry),
            5 => Write::Log(fresh("Line")),
            6 => Write::StatusAdd(rng.pick(STATUSES).to_owned()),
            7 => Write::StatusRemove(rng.pick(STATUSES).to_owned(), rng.pick(STATUSES).to_owned()),
            8 => Write::StatusRename(rng.pick(STATUSES).to_owned(), rng.pick(STATUSES).to_owned()),
            9 if rng.chance(50) => {
                Write::TransitionAdd(rng.pick(STATUSES).to_owned(), rng.pick(STATUSES).to_owned())
            }
            9 => Write::TransitionRemove(
                rng.pick(STATUSES).to_owned(),
                rng.pick(STATUSES).to_owned(),
            ),
            _ => Write::DeleteSide,
        }
    }
}

/// Which machine writes, back on s1: the mac in s1, or the pc in p1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By {
    Mac,
    Pc,
}

/// What happens once every machine is back on s1 and caught up.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Write(By, Write),
    Redo,
    Drop,
}

/// A case: the share's writes, the workspace's, and what follows.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub box_links: bool,
    pub on_s2: Vec<Write>,
    pub after_return: Vec<(By, Write)>,
    pub then: Vec<Step>,
}

impl Case {
    pub fn of(seed: u64) -> Case {
        let mut rng = Rng(seed);
        let mut text = 0;
        let box_links = rng.chance(50);
        let on_s2 = (0..1 + rng.below(5))
            .map(|_| Write::random(&mut rng, &[2, 2, 1], &mut text))
            .collect();
        let by = |rng: &mut Rng| if rng.chance(60) { By::Mac } else { By::Pc };
        let entries = |by: By| match by {
            By::Mac => &[1, 1, 2][..],
            By::Pc => &[2, 2, 1][..],
        };
        let after_return = (0..rng.below(4))
            .map(|_| {
                let who = by(&mut rng);
                (who, Write::random(&mut rng, entries(who), &mut text))
            })
            .collect();
        let then = (0..1 + rng.below(4))
            .map(|_| match rng.below(10) {
                0..=4 => Step::Redo,
                5 => Step::Drop,
                _ => {
                    let who = by(&mut rng);
                    Step::Write(who, Write::random(&mut rng, entries(who), &mut text))
                }
            })
            .collect();
        Case {
            box_links,
            on_s2,
            after_return,
            then,
        }
    }

    /// The cases one step smaller: each with one write or step fewer.
    fn smaller(&self) -> Vec<Case> {
        let mut found = Vec::new();
        for at in 0..self.on_s2.len() {
            let mut case = self.clone();
            case.on_s2.remove(at);
            found.push(case);
        }
        for at in 0..self.after_return.len() {
            let mut case = self.clone();
            case.after_return.remove(at);
            found.push(case);
        }
        for at in 0..self.then.len() {
            let mut case = self.clone();
            case.then.remove(at);
            found.push(case);
        }
        found
    }
}

/// What the writes that went through did, as the model needs it.
#[derive(Default, Debug)]
struct Model {
    /// The workspace's last value of each entry field it wrote, `title`,
    /// `body` or `status`, a status as `workflow:status`.
    here: BTreeMap<(u8, &'static str), String>,
    /// The share's last value of each entry field it wrote.
    share: BTreeMap<(u8, &'static str), String>,
    /// The log lines each wrote.
    here_lines: Vec<String>,
    share_lines: Vec<String>,
    /// Where the workspace's removals and renames of a status of `work`
    /// sent its entries, by status, in order.
    here_moved: Vec<(String, String)>,
    share_moved: Vec<(String, String)>,
    /// The status names each added to `work`, and each touched in any way:
    /// added, removed, or renamed from or to.
    here_added: BTreeSet<String>,
    share_added: BTreeSet<String>,
    here_touched: BTreeSet<String>,
    share_touched: BTreeSet<String>,
    /// The transitions each removed, and those each added, of `work`.
    here_removed_transitions: BTreeSet<(String, String)>,
    share_removed_transitions: BTreeSet<(String, String)>,
    here_added_transitions: BTreeSet<(String, String)>,
    share_added_transitions: BTreeSet<(String, String)>,
    /// The statuses of `work` the share removed.
    share_removed: BTreeSet<String>,
    /// Whether either deleted `side`.
    side_deleted: bool,
    /// Whether a drop settled the share's conflict.
    dropped: bool,
    /// What broke an invariant along the way.
    broken: Vec<String>,
}

impl Model {
    fn record(&mut self, share: bool, write: &Write) {
        if share && let Write::StatusRemove(name, _) = write {
            self.share_removed.insert(name.clone());
        }
        let (fields, lines, moved, added, touched, removed, added_transitions) = if share {
            (
                &mut self.share,
                &mut self.share_lines,
                &mut self.share_moved,
                &mut self.share_added,
                &mut self.share_touched,
                &mut self.share_removed_transitions,
                &mut self.share_added_transitions,
            )
        } else {
            (
                &mut self.here,
                &mut self.here_lines,
                &mut self.here_moved,
                &mut self.here_added,
                &mut self.here_touched,
                &mut self.here_removed_transitions,
                &mut self.here_added_transitions,
            )
        };
        let move_entries =
            |fields: &mut BTreeMap<(u8, &'static str), String>, from: &str, to: &str| {
                for ((_, field), value) in fields.iter_mut() {
                    if *field == "status" && *value == format!("work:{from}") {
                        *value = format!("work:{to}");
                    }
                }
            };
        match write {
            Write::Title(e, text) => {
                fields.insert((*e, "title"), text.clone());
            }
            Write::Body(e, text) => {
                fields.insert((*e, "body"), text.clone());
            }
            Write::Status(e, status) => {
                fields.insert((*e, "status"), format!("work:{status}"));
            }
            Write::ToSide(e) => {
                fields.insert((*e, "status"), "side:open".to_owned());
            }
            Write::Log(text) => lines.push(text.clone()),
            Write::StatusAdd(name) => {
                added.insert(name.clone());
                touched.insert(name.clone());
            }
            Write::StatusRemove(name, to) => {
                move_entries(fields, name, to);
                moved.push((name.clone(), to.clone()));
                added.remove(name);
                touched.insert(name.clone());
            }
            Write::StatusRename(from, to) => {
                move_entries(fields, from, to);
                moved.push((from.clone(), to.clone()));
                if added.remove(from) {
                    added.insert(to.clone());
                }
                touched.insert(from.clone());
                touched.insert(to.clone());
            }
            Write::TransitionAdd(from, to) => {
                added_transitions.insert((from.clone(), to.clone()));
                removed.remove(&(from.clone(), to.clone()));
            }
            Write::TransitionRemove(from, to) => {
                removed.insert((from.clone(), to.clone()));
                added_transitions.remove(&(from.clone(), to.clone()));
            }
            Write::DeleteSide => {
                self.side_deleted = true;
                for ((_, field), value) in fields.iter_mut() {
                    if *field == "status" && value.starts_with("side:") {
                        *value = "side:?".to_owned();
                    }
                }
            }
        }
    }

    /// Notes a command's outcome that breaks invariant 4.
    fn check_outcome(&mut self, what: &str, outcome: &Value) {
        let code = outcome["error"]["code"].as_str().unwrap_or_default();
        let message = outcome["error"]["message"].as_str().unwrap_or_default();
        if matches!(code, "STORAGE" | "INTERNAL") || message.to_lowercase().contains("constraint") {
            self.broken
                .push(format!("4: {what} failed with {code}: {message}"));
        }
    }
}

/// Runs `write` on `env` in `session`, settling the pending checkpoint a
/// write may wait on first; whether it went through.
fn run_write(model: &RefCell<Model>, env: &Env, session: &str, share: bool, write: &Write) -> bool {
    let args = write.args();
    let mut all = vec!["--session", session];
    all.extend(args.iter().map(String::as_str));
    let mut outcome = envelope(env, &all);
    if outcome["error"]["code"] == "CHECKPOINT_PENDING" {
        for checkpoint in ["c1.1", "c2.1", "c3.1"] {
            envelope(
                env,
                &[
                    "--session",
                    session,
                    "checkpoint",
                    "settle",
                    checkpoint,
                    "--outcome",
                    "none",
                ],
            );
        }
        outcome = envelope(env, &all);
    }
    if std::env::var("ORCNOTES_LATER_VERBOSE").is_ok() {
        eprintln!(
            "{} {all:?}: {}",
            if share { "share" } else { "here" },
            if outcome["ok"] == true {
                "ok".to_owned()
            } else {
                outcome["error"]["code"].to_string()
            }
        );
    }
    let mut model = model.borrow_mut();
    model.check_outcome(&format!("{all:?}"), &outcome);
    let ok = outcome["ok"] == true;
    // A write that gives an entry what it already has changes nothing.
    if ok && outcome["data"]["changed"] != false {
        model.record(share, write);
    }
    ok
}

/// The pc's share's conflict, as `env` shows it, in its own database or
/// in a copy.
fn the_conflict(env: &Env, pc: &Env) -> Option<Value> {
    let id = conflicts_listed_all(pc)
        .into_iter()
        .find(|conflict| conflict["code"] == "WORKSPACE_SHARED_FIRST")?["id"]
        .clone();
    let shown = envelope(env, &["sync", "show", id.as_str()?]);
    (shown["ok"] == true).then(|| shown["data"]["conflict"].clone())
}

fn is_open(conflict: &Value) -> bool {
    conflict["settled"].is_null()
}

/// The rows and values `conflict`'s share lists that wait on something.
fn waiting(conflict: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for lacked in conflict["share"]["lacked"].as_array().into_iter().flatten() {
        if lacked.get("needs").is_some() {
            found.push(lacked["what"].as_str().unwrap_or_default().to_owned());
        }
    }
    for changed in conflict["share"]["changed"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if changed.get("needs").is_some() {
            found.push(format!(
                "{} {}",
                changed["what"].as_str().unwrap_or_default(),
                changed["field"].as_str().unwrap_or_default()
            ));
        }
    }
    found
}

/// What every database holding `repo` holds, but its conflicts: invariant
/// 5's "writes nothing".
fn written(machines: &OnS1) -> Vec<String> {
    let gid = repo_gid(&machines.mac);
    let mut all = Vec::new();
    for env in [&machines.mac, &machines.pc, &machines.bx] {
        for database in orderings::databases_with(env, &gid) {
            all.extend(
                orderings::fingerprint(&database, &gid)
                    .into_iter()
                    .filter(|row| !row.starts_with('Q')),
            );
        }
    }
    all
}

/// Redoes the pc's share's conflict on the pc, checking invariants 4 and
/// 5's lists. Whether it's open after.
fn redo(machines: &OnS1, model: &RefCell<Model>) -> bool {
    let Some(conflict) = the_conflict(&machines.pc, &machines.pc) else {
        return false;
    };
    if !is_open(&conflict) {
        return false;
    }
    let id = conflict["id"].as_str().unwrap().to_owned();
    let settled = envelope(
        &machines.pc,
        &["sync", "settle", &id, "--redo", "--reason", "Model."],
    );
    model.borrow_mut().check_outcome("the redo", &settled);
    machines.sync_all();
    if settled["ok"] != true {
        // Only one later share is held here, so no earlier conflict holds
        // a row the redo needs: a refusal is a loop.
        model
            .borrow_mut()
            .broken
            .push(format!("5: the redo was refused: {settled}"));
        return true;
    }
    if std::env::var("ORCNOTES_LATER_VERBOSE").is_ok() {
        eprintln!("REDO {}", settled["data"]);
        eprintln!(
            "SHOWN {}",
            the_conflict(&machines.pc, &machines.pc)
                .map(|c| c["share"].to_string())
                .unwrap_or_default()
        );
    }
    let left: Vec<String> = settled["data"]["left"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|left| left.as_str().unwrap_or_default().to_owned())
        .collect();
    let mut open = Vec::new();
    for (name, env) in [
        ("mac", &machines.mac),
        ("pc", &machines.pc),
        ("box", &machines.bx),
    ] {
        let shown = the_conflict(env, &machines.pc);
        let listed = shown.as_ref().map(waiting).unwrap_or_default();
        let still = shown.as_ref().is_some_and(is_open);
        open.push(still);
        if still != !left.is_empty() || listed.len() != left.len() {
            model.borrow_mut().broken.push(format!(
                "5: the redo left {left:?}, but {name} lists {} as {listed:?}: {}",
                if still { "it open" } else { "it settled" },
                shown
                    .as_ref()
                    .map(|shown| shown["share"].to_string())
                    .unwrap_or_default()
            ));
        }
    }
    open.iter().any(|open| *open)
}

/// Drops the pc's share's conflict, when it's open.
fn drop_it(machines: &OnS1, model: &RefCell<Model>) {
    let Some(conflict) = the_conflict(&machines.pc, &machines.pc).filter(is_open) else {
        return;
    };
    let id = conflict["id"].as_str().unwrap().to_owned();
    let dropped = envelope(
        &machines.pc,
        &["sync", "settle", &id, "--drop", "--reason", "Model."],
    );
    model.borrow_mut().check_outcome("the drop", &dropped);
    if dropped["ok"] == true {
        model.borrow_mut().dropped = true;
    }
    machines.sync_all();
}

/// Redoes until the conflict settles, re-creating by hand each status or
/// workflow it says no share brings; checks a redo again with nothing
/// changed writes nothing, and that each re-creation lets the redo write
/// what waited on it.
fn close(machines: &OnS1, model: &RefCell<Model>) {
    if !redo(machines, model) {
        return;
    }
    let before = written(machines);
    let still_open = redo(machines, model);
    let after = written(machines);
    if after != before {
        let new: Vec<&String> = after.iter().filter(|row| !before.contains(row)).collect();
        let gone: Vec<&String> = before.iter().filter(|row| !after.contains(row)).collect();
        model.borrow_mut().broken.push(format!(
            "5: a redo again with nothing changed wrote {new:?}, took away {gone:?}"
        ));
    }
    if !still_open {
        return;
    }
    for _ in 0..3 {
        let Some(conflict) = the_conflict(&machines.pc, &machines.pc).filter(is_open) else {
            return;
        };
        let mut made = Vec::new();
        for item in conflict["share"]["lacked"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(
                conflict["share"]["changed"]
                    .as_array()
                    .into_iter()
                    .flatten(),
            )
        {
            for need in item["needs"].as_array().into_iter().flatten() {
                if !need["held_by"].is_null() {
                    continue;
                }
                let what = need["what"].as_str().unwrap_or_default();
                let words: Vec<&str> = what.split(' ').collect();
                let args: Vec<&str> = match words[..] {
                    ["status", name, "of", workflow] => {
                        vec![
                            "workflow", "status", "add", workflow, name, "--group", "waiting",
                        ]
                    }
                    ["workflow", name] => vec!["workflow", "create", name],
                    _ => continue,
                };
                if made.contains(&what.to_owned()) {
                    continue;
                }
                let mut all = vec!["--session", "s1"];
                all.extend_from_slice(&args);
                let outcome = envelope(&machines.mac, &all);
                model
                    .borrow_mut()
                    .check_outcome(&format!("re-creating {what}"), &outcome);
                if outcome["ok"] != true {
                    model.borrow_mut().broken.push(format!(
                        "5: {what}, which the redo says isn't here, can't be made: {outcome}"
                    ));
                }
                made.push(what.to_owned());
            }
        }
        if made.is_empty() {
            return;
        }
        machines.sync_all();
        redo(machines, model);
        if let Some(after) = the_conflict(&machines.pc, &machines.pc).filter(is_open) {
            for item in after["share"]["lacked"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(after["share"]["changed"].as_array().into_iter().flatten())
            {
                for need in item["needs"].as_array().into_iter().flatten() {
                    let what = need["what"].as_str().unwrap_or_default();
                    if made.iter().any(|made| made == what) {
                        model.borrow_mut().broken.push(format!(
                            "5: the redo still waits on {what}, made here by hand"
                        ));
                    }
                }
            }
        }
    }
}

/// Follows the moves of a status from `status`, the workspace's first and
/// then the share's, a rename the redo took, stopping at the first status
/// `exists` holds.
fn mapped(model: &Model, status: &str, exists: &dyn Fn(&str) -> bool) -> String {
    let mut at = status.to_owned();
    let mut seen = BTreeSet::new();
    while seen.insert(at.clone()) {
        if let Some(name) = at.strip_prefix("work:")
            && !exists(name)
            && let Some((_, to)) = model
                .here_moved
                .iter()
                .rev()
                .chain(model.share_moved.iter().rev())
                .find(|(from, _)| from == name)
        {
            at = format!("work:{to}");
            continue;
        }
        break;
    }
    at
}

/// The invariants 1 to 3 the case's end breaks.
fn check_end(machines: &OnS1, model: &mut Model) {
    let differences = orderings::differences(machines);
    if !differences.is_empty() {
        model.broken.push(format!("1: {differences:?}"));
    }
    let one = |sql: &str| -> String {
        let found = write_kinds::everywhere(machines, sql);
        found
            .first()
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    let field = |entry: u8, field: &str| -> String {
        match field {
            "status" => one(&format!(
                "SELECT w.name || ':' || s.name FROM entries e
                   JOIN workflows w ON w.id = e.workflow_id
                   JOIN statuses s ON s.id = e.status_id WHERE e.number = {entry}"
            )),
            _ => one(&format!(
                "SELECT {field} FROM entries WHERE number = {entry}"
            )),
        }
    };
    let exists = |status: &str| {
        one(&format!(
            "SELECT count(*) FROM statuses s JOIN workflows w ON w.id = s.workflow_id
              WHERE w.name = 'work' AND s.name = '{status}'"
        )) == "1"
    };
    let transition = |from: &str, to: &str| {
        one(&format!(
            "SELECT count(*) FROM transitions t JOIN workflows w ON w.id = t.workflow_id
               LEFT JOIN statuses a ON a.id = t.from_status_id
               JOIN statuses b ON b.id = t.to_status_id
              WHERE w.name = 'work' AND IFNULL(a.name, 'any') = '{from}' AND b.name = '{to}'"
        )) != "0"
    };
    let line = |text: &str| {
        write_kinds::everywhere(
            machines,
            &format!("SELECT count(*) FROM log_lines WHERE text = '{text}'"),
        )
        .iter()
        .all(|(_, count)| count == "1")
    };
    let open = [&machines.mac, &machines.pc, &machines.bx]
        .iter()
        .all(|env| the_conflict(env, &machines.pc).is_some_and(|conflict| is_open(&conflict)));
    let let_go = open || model.dropped;
    let mut broken = Vec::new();
    // 2: the workspace's writes.
    for ((entry, name), value) in &model.here {
        if value == "side:?" {
            continue;
        }
        let expected = if *name == "status" {
            mapped(model, value, &exists)
        } else {
            value.clone()
        };
        let held = field(*entry, name);
        if held != expected {
            broken.push(format!(
                "2: e{entry}'s {name} is {held}, the workspace's {expected}"
            ));
        }
    }
    for text in &model.here_lines {
        if !line(text) {
            broken.push(format!("2: the workspace's line '{text}' isn't everywhere"));
        }
    }
    for name in &model.here_added {
        if !exists(name) {
            broken.push(format!("2: the workspace's status {name} is gone"));
        }
    }
    for (from, to) in &model.here_removed_transitions {
        if transition(from, to)
            && !model
                .share_added_transitions
                .contains(&(from.clone(), to.clone()))
            && !model
                .here_added_transitions
                .contains(&(from.clone(), to.clone()))
        {
            broken.push(format!(
                "2: the workspace's removal of {from} to {to} came undone"
            ));
        }
    }
    // 3: the share's writes.
    if !let_go {
        for ((entry, name), value) in &model.share {
            if model.here.contains_key(&(*entry, *name)) || value == "side:?" {
                continue;
            }
            let expected = if *name == "status" {
                if value.starts_with("side:") && model.side_deleted {
                    continue;
                }
                mapped(model, value, &exists)
            } else {
                value.clone()
            };
            let held = field(*entry, name);
            if held != expected {
                broken.push(format!(
                    "3: e{entry}'s {name} is {held}, not the share's {expected}, and nothing lists it"
                ));
            }
        }
        for text in &model.share_lines {
            if !line(text) {
                broken.push(format!(
                    "3: the share's line '{text}' is nowhere, and nothing lists it"
                ));
            }
        }
        for name in &model.share_added {
            if !model.here_touched.contains(name) && !exists(name) {
                broken.push(format!(
                    "3: the share's status {name} is nowhere, and nothing lists it"
                ));
            }
        }
        // A removal that went through goes with its history row.
        for name in &model.share_removed {
            let recorded = write_kinds::everywhere(
                machines,
                &format!(
                    "SELECT count(*) FROM workflow_changes WHERE workflow_name = 'work'
                        AND json_extract(change, '$.action') = 'remove_status'
                        AND json_extract(change, '$.status') = '{name}'"
                ),
            )
            .iter()
            .all(|(_, count)| count != "0");
            if !exists(name) && !recorded {
                broken.push(format!(
                    "3: the share's removal of {name} went through without its history row"
                ));
            }
        }
    }
    model.broken.extend(broken);
}

/// Runs `case`: what broke, empty when every invariant holds.
pub fn check(case: &Case) -> Vec<String> {
    let model = RefCell::new(Model::default());
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (machines, _s2, _shares) = after_s2_removes_the_mac(Removal {
            box_links: case.box_links,
            prepare: &|machines| {
                mac_creates_side(machines);
                machines.sync_all();
                pc_adds_e2(machines);
            },
            on_s2: &|machines, _| {
                let first = Write::Log("The pc, on s2.".to_owned());
                for write in std::iter::once(&first).chain(&case.on_s2) {
                    run_write(&model, &machines.pc, "p1", true, write);
                }
                machines.pc.ok(&["sync", "now"]);
            },
            after_return: &|machines| {
                // Each write is caught up everywhere before the next, so two
                // machines never write at once, which a separate bug can't
                // replay yet (see the module doc).
                for (by, write) in &case.after_return {
                    match by {
                        By::Mac => run_write(&model, &machines.mac, "s1", false, write),
                        By::Pc => run_write(&model, &machines.pc, "p1", false, write),
                    };
                    machines.sync_all();
                }
            },
            ..Removal::default()
        });
        for step in &case.then {
            match step {
                Step::Redo => {
                    redo(&machines, &model);
                }
                Step::Drop => drop_it(&machines, &model),
                Step::Write(by, write) => {
                    match by {
                        By::Mac => run_write(&model, &machines.mac, "s1", false, write),
                        By::Pc => run_write(&model, &machines.pc, "p1", false, write),
                    };
                    machines.sync_all();
                }
            }
        }
        close(&machines, &model);
        check_end(&machines, &mut model.borrow_mut());
    }));
    let mut model = model.into_inner();
    if let Err(panic) = ran {
        let text = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
            .unwrap_or_default();
        model.broken.push(format!("panicked: {text}"));
    }
    model.broken
}

/// Shrinks the failing `case` to one no write or step of which can go
/// while it still fails.
pub fn shrink(case: Case) -> (Case, Vec<String>) {
    let mut case = case;
    let mut broken = check(&case);
    'smaller: loop {
        for smaller in case.smaller() {
            let found = check(&smaller);
            if !found.is_empty() {
                eprintln!("shrunk to {smaller:?}: {found:?}");
                case = smaller;
                broken = found;
                continue 'smaller;
            }
        }
        return (case, broken);
    }
}

/// Runs the case of `seed`, failing with what broke.
fn holds(seed: u64) {
    let case = Case::of(seed);
    let broken = check(&case);
    assert!(broken.is_empty(), "seed {seed}: {case:?}\n{broken:#?}");
}

macro_rules! seeds {
    ($($name:ident => $seed:expr),* $(,)?) => {
        $(
            /// Given the case of a fixed seed, when every machine has
            /// settled it, then every invariant holds.
            #[test]
            fn $name() {
                holds($seed);
            }
        )*
    };
}

seeds!(
    when_the_case_of_seed_1_settles_then_every_invariant_holds => 1,
    when_the_case_of_seed_2_settles_then_every_invariant_holds => 2,
    when_the_case_of_seed_3_settles_then_every_invariant_holds => 3,
    when_the_case_of_seed_4_settles_then_every_invariant_holds => 4,
    when_the_case_of_seed_5_settles_then_every_invariant_holds => 5,
    when_the_case_of_seed_6_settles_then_every_invariant_holds => 6,
    when_the_case_of_seed_7_settles_then_every_invariant_holds => 7,
    when_the_case_of_seed_8_settles_then_every_invariant_holds => 8,
    when_the_case_of_seed_9_settles_then_every_invariant_holds => 9,
    when_the_case_of_seed_10_settles_then_every_invariant_holds => 10,
    when_the_case_of_seed_11_settles_then_every_invariant_holds => 11,
    when_the_case_of_seed_12_settles_then_every_invariant_holds => 12,
    when_the_case_of_seed_13_settles_then_every_invariant_holds => 13,
    when_the_case_of_seed_14_settles_then_every_invariant_holds => 14,
    when_the_case_of_seed_15_settles_then_every_invariant_holds => 15,
    when_the_case_of_seed_16_settles_then_every_invariant_holds => 16,
);

/// Given `ORCNOTES_LATER_CASES` more cases from `ORCNOTES_LATER_SEED` on,
/// when each settles, then every invariant holds; a failing case is shrunk
/// first. Runs none when the variable isn't set.
#[test]
fn when_more_cases_settle_then_every_invariant_holds() {
    let count: u64 = std::env::var("ORCNOTES_LATER_CASES")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(0);
    let from: u64 = std::env::var("ORCNOTES_LATER_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(1000);
    let threads: u64 = std::env::var("ORCNOTES_LATER_THREADS")
        .ok()
        .and_then(|threads| threads.parse().ok())
        .unwrap_or(4);
    let failing = std::sync::Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicU64::new(from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if seed >= from + count {
                        return;
                    }
                    let case = Case::of(seed);
                    let broken = check(&case);
                    eprintln!(
                        "seed {seed}: {}",
                        if broken.is_empty() { "ok" } else { "FAILED" }
                    );
                    if !broken.is_empty() {
                        failing.lock().unwrap().push((seed, case, broken));
                    }
                }
            });
        }
    });
    let failing = failing.into_inner().unwrap();
    let mut shrunk = Vec::new();
    for (seed, case, broken) in failing {
        eprintln!("seed {seed} failed: {case:?}\n{broken:#?}");
        if std::env::var("ORCNOTES_LATER_SHRINK").is_ok_and(|shrink| shrink == "0") {
            shrunk.push(format!("seed {seed}: {broken:?}"));
            continue;
        }
        let (case, broken) = shrink(case);
        shrunk.push(format!("seed {seed}, shrunk to {case:?}:\n{broken:#?}"));
    }
    assert!(shrunk.is_empty(), "{}", shrunk.join("\n\n"));
}

/// The cases round 9 of #268's review named, and those the model found,
/// shrunk to what broke an invariant at d47c10b6; a guard says so.
mod found {
    use super::*;

    fn settles(case: Case) {
        let broken = check(&case);
        assert!(broken.is_empty(), "{case:?}\n{broken:#?}");
    }

    fn status(entry: u8, name: &str) -> Write {
        Write::Status(entry, name.to_owned())
    }

    fn remove(name: &str, to: &str) -> Write {
        Write::StatusRemove(name.to_owned(), to.to_owned())
    }

    fn add(name: &str) -> Write {
        Write::StatusAdd(name.to_owned())
    }

    /// R9-H1: a second redo judged "the workspace changed it" against the
    /// first share, so it wrote the share's title over a later one.
    mod given_the_pc_moves_e2_into_side_and_retitles_it_on_s2_and_the_mac_deletes_side {
        use super::*;

        #[test]
        fn when_the_pc_sets_the_title_back_between_two_redos_then_every_invariant_holds() {
            settles(Case {
                box_links: false,
                on_s2: vec![Write::ToSide(2), Write::Title(2, "Titled on s2".into())],
                after_return: vec![(By::Mac, Write::DeleteSide)],
                then: vec![
                    Step::Redo,
                    Step::Write(By::Pc, Write::Title(2, "Write the tests".into())),
                    Step::Redo,
                ],
            });
        }
    }

    /// R9-H2, P2: the share's new `waiting` took the name the workspace's
    /// `waiting` holds, and the redo was refused for good.
    mod given_the_pc_removes_waiting_and_adds_it_again_on_s2 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                box_links: false,
                on_s2: vec![remove("waiting", "doing"), add("waiting")],
                after_return: vec![],
                then: vec![Step::Redo],
            });
        }

        #[test]
        fn when_the_mac_moves_e1_into_the_old_waiting_and_the_box_links_then_every_invariant_holds()
        {
            settles(Case {
                box_links: true,
                on_s2: vec![
                    remove("waiting", "doing"),
                    add("waiting"),
                    status(2, "waiting"),
                ],
                after_return: vec![(By::Mac, status(1, "waiting"))],
                then: vec![Step::Redo],
            });
        }
    }

    /// R9-H2, P9: both added `review`, and `sync show` listed the mac's as
    /// removed.
    mod given_both_add_review_and_the_pc_moves_e2_into_it_on_s2 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                box_links: false,
                on_s2: vec![
                    add("review"),
                    Write::TransitionAdd("todo".into(), "review".into()),
                    status(2, "review"),
                ],
                after_return: vec![(By::Mac, add("review"))],
                then: vec![Step::Redo],
            });
        }
    }

    /// R9-H2: the workspace renamed another status to the name the share's
    /// new status holds.
    mod given_the_pc_adds_review_on_s2_and_renames_needs_human_to_review_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                box_links: false,
                on_s2: vec![add("review")],
                after_return: vec![(
                    By::Pc,
                    Write::StatusRename("needs-human".into(), "review".into()),
                )],
                then: vec![Step::Redo],
            });
        }
    }

    /// Seed 1042, by hand: the share renamed `doing` to a name the
    /// workspace gave another status since, a clash the redo keeps as here.
    /// A guard: it passes at d47c10b6 too, the model having found it
    /// against an earlier fix of this round.
    mod given_the_pc_renames_doing_to_review_on_s2_and_the_mac_renames_needs_human_to_review {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_and_the_box_links_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![Write::StatusRename("doing".into(), "review".into())],
                after_return: vec![],
                then: vec![Step::Write(
                    By::Mac,
                    Write::StatusRename("needs-human".into(), "review".into()),
                )],
            });
        }
    }

    /// Seed 4031, shrunk (R9-H2): the share renamed `waiting` and added a
    /// new `waiting`; the redo renames the workspace's first, which frees
    /// the name.
    mod given_the_pc_renames_waiting_to_blocked_and_adds_waiting_again_on_s2 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                box_links: false,
                on_s2: vec![
                    Write::StatusRename("waiting".into(), "blocked".into()),
                    add("waiting"),
                ],
                after_return: vec![],
                then: vec![Step::Redo],
            });
        }
    }

    /// Seed 14, shrunk: the redo left e2's workflow but listed only its
    /// status, and a redo again wrote e2 again.
    mod given_the_pc_moves_e2_into_side_on_s2_and_the_mac_deletes_side_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_twice_and_the_box_links_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![Write::ToSide(2)],
                after_return: vec![],
                then: vec![Step::Write(By::Mac, Write::DeleteSide)],
            });
        }
    }

    /// Seed 5043, shrunk: the redo left e2 in `todo`, its move into the
    /// `side` the workspace deleted waiting, yet removed `todo`, refused
    /// with a raw foreign key error. The model found it against this
    /// round's fixes; it fails at d47c10b6 too.
    mod given_the_pc_removes_todo_and_moves_e2_into_side_on_s2_and_deletes_side_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_and_the_box_links_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![remove("todo", "waiting"), Write::ToSide(2)],
                after_return: vec![],
                then: vec![Step::Write(By::Pc, Write::DeleteSide)],
            });
        }
    }

    /// Seed 2131, shrunk: the redo took the share's workflow of e2 while
    /// keeping here's status, a clash, so e2 went back into `side`.
    mod given_the_pc_moves_e2_into_side_on_s2_and_to_doing_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_and_the_box_links_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![Write::ToSide(2)],
                after_return: vec![(By::Pc, status(2, "doing"))],
                then: vec![],
            });
        }
    }

    /// Seed 3081, shrunk: a redo again with nothing changed wrote e2 and a
    /// version of it again.
    mod given_the_pc_deletes_side_and_retitles_e2_on_s2_and_moves_e2_into_side_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_twice_and_the_box_links_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![Write::DeleteSide, Write::Title(2, "Title 3".into())],
                after_return: vec![(By::Pc, Write::ToSide(2))],
                then: vec![],
            });
        }
    }

    /// R9-M1: a removal the redo left still deleted the status's
    /// transitions. A guard: it passes at d47c10b6 too, the removal
    /// going through in the end; the check of `waiting`'s transitions
    /// after the first redo, in `another_service.rs`, pins R9-M1.
    mod given_the_pc_removes_waiting_on_s2_while_the_mac_moves_e1_into_it {
        use super::*;

        #[test]
        fn when_the_mac_moves_e1_out_between_two_redos_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![remove("waiting", "doing")],
                after_return: vec![(By::Mac, status(1, "waiting"))],
                then: vec![
                    Step::Redo,
                    Step::Write(By::Mac, status(1, "doing")),
                    Step::Redo,
                ],
            });
        }
    }

    /// R9-M2: the redo followed one `move_to` of a chain, not all of it.
    mod given_the_pc_moves_e2_to_doing_on_s2_and_the_mac_removes_doing_then_waiting {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                box_links: false,
                on_s2: vec![status(2, "doing")],
                after_return: vec![
                    (By::Mac, remove("doing", "waiting")),
                    (By::Mac, remove("waiting", "todo")),
                ],
                then: vec![Step::Redo],
            });
        }
    }
}
