//! Rounds 9 and 10 of #268's review: a randomized model test of a later
//! share's redo. Each case, from a seed, makes a random run of writes on
//! the pc on s2 once s2 has removed the mac, the share; a random run of
//! writes on the mac and the pc back on s1, the workspace, each machine
//! writing the entry of its own session; then random redos, drops and
//! further writes, the box linking `repo` or holding it in a copy; and,
//! for some cases, every machine moves to a new service and back to s2:
//! once the conflict settles or is dropped, or, for a case that keeps it
//! open, the mac and the box first, while it's still open; or, for some of
//! those, the mac alone moves to a third service and back to s1 while it's
//! open (round 13 of #268's review). A tenth of the cases each hold the
//! share's history, the workspace's, or both without `ids`. The run prints
//! how many cases took each path, by which side holds no `ids`. The
//! writes name `done` and `dropped` now and then, so they reach the
//! baseline's marked transitions. The writes cover entries' fields and moves, log
//! lines, and every change of a workflow: its creation, rename and
//! deletion, a status's addition in any group, rename, regrouping,
//! marking, merge and removal, a transition's addition, marking and
//! removal, and moving a status's entries.
//!
//! The model records each write by the rows it changed in the writer's own
//! database, by their global IDs: a rename changes a row, it doesn't make
//! another, and a removal or merge records where its entries went. Once a
//! closing redo has run, it checks five invariants, and again after the
//! moves:
//!
//! 1. every machine holds `repo`, and every database holding it holds it
//!    alike;
//! 2. every write the workspace made after the first share is still there:
//!    a redo keeps the workspace's value of anything both changed, a clash;
//! 3. every write the share held is in the workspace, listed in the
//!    conflict while it's open on every machine, or let go by an explicit
//!    `--drop`; a settled conflict lists one kept as here only for a real
//!    clash, as a name another row here took, or a value of a row whose
//!    removal clashes; with a side's history holding no `ids`, one held
//!    back as unsure is a clash, and a case with every ID lists nothing as
//!    unsure; a settled conflict lists no workflow, status or transition
//!    as lacked but one held back as unsure;
//! 4. no command, redo or write, fails with a raw `STORAGE` or constraint
//!    error, and no conflict any machine raises is one;
//! 5. a redo that leaves rows lists exactly those, on every machine; a redo
//!    again with nothing changed writes nothing; a redo never waits on a
//!    status the workspace removed into another, nor on an entry that only
//!    a redo put in what it removes; what it waits on, made here by hand
//!    when only that makes it, is written once it's here; and once a redo
//!    ran, the conflict lists no change as the share's to take.
//!
//! Round 14 of #268's review: seven cases in ten draw the machines' moves
//! as the writes are drawn ([`Move`]), in place of the paths above: any of
//! the mac, the pc and the box connects to any of s1 to s4, as a new machine
//! or as the identity it had there, leaves sync and comes back, writes,
//! settles what it can by a redo or a drop, or runs `sync now`, wherever
//! the others are. Refused by "Settle first", or for unsent writes, a
//! machine connects again where it was, and settles first or stays. No
//! machine is removed and added again, nor connects afresh as the owning
//! machine to its own service (#275); one out of sync writes no workflow
//! deletion (#271). Each connect or settle that leaves every machine on one
//! service is a closing step, as are gathering every machine on one service
//! at the end and settling everything there: each checks that every
//! database holds `repo` alike, its conflicts included (1), every machine
//! names one owning machine (6), every log line and each entry's last title
//! and body a write made is in the workspace on every database, held by a
//! conflict there, or let go by a drop (3), and no command or conflict is a
//! raw error (4). The run prints how many cases took each move pattern.
//! `ORCNOTES_LATER_MOVES=1` gives every case moves, `0` none.
//!
//! The fixed seeds run in CI. `ORCNOTES_LATER_CASES=<n>` runs `n` more,
//! from `ORCNOTES_LATER_SEED` on (1000 by default), on
//! `ORCNOTES_LATER_THREADS` threads (4 by default), and shrinks a failing
//! case to a minimal one, printed to commit as a named test;
//! `ORCNOTES_LATER_SHRINK=0` skips shrinking, and `ORCNOTES_LATER_VERBOSE`
//! prints each write's and redo's outcome.
//!
//! A batch of random moves runs the same test, as:
//!
//! ```text
//! ORCNOTES_LATER_CASES=1500 ORCNOTES_LATER_SEED=2006000 ORCNOTES_LATER_THREADS=10 \
//!   ORCNOTES_LATER_SHRINK=0 ORCNOTES_LATER_MOVES=1 cargo test -p orcnotes \
//!   --test another_service -- \
//!   later_share_model::when_more_cases_settle_then_every_invariant_holds --nocapture
//! ```
//!
//! `ORCNOTES_LATER_MOVES=1` gives every case moves; without it, seven cases
//! in ten draw them. 1,500 cases take about an hour on 10 threads. Each
//! batch takes seeds no batch took before: #268's review ran 700000 to
//! 765999, 820000 to 822999, 900000 to 905089, 950000 to 955999, 970000 to
//! 970149, 980000 to 982999, 1990000 to 1990019 and 2000000 to 2005999, so
//! the next starts at 2006000 or above. A failing seed then shrinks alone,
//! with `ORCNOTES_LATER_CASES=1`, its seed, `ORCNOTES_LATER_THREADS=1` and
//! shrinking on.
//!
//! Random orderings across services have known gaps, tracked in #276: the
//! ignored tests in `found::moves` hold them, and `--ignored` runs them.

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

/// The statuses of `work` a write names: the baseline's, and those only
/// writes add.
const STATUSES: &[&str] = &[
    "todo",
    "doing",
    "waiting",
    "needs-human",
    "review",
    "blocked",
    "parked",
];

/// The baseline's statuses a transition write, a merge or a removal names
/// now and then besides [`STATUSES`], so the model reaches the marked
/// transitions from them (round 13 of #268's review, L1).
const ENDS: &[&str] = &["done", "dropped"];

/// The groups a status is added to or moved into.
const GROUPS: &[&str] = &["todo", "in_progress", "waiting", "done"];

/// The workflows besides `work` a write names: `side`, which the mac makes
/// first, and those only writes make.
const WORKFLOWS: &[&str] = &["side", "flow", "lane"];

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
    /// Adds a status to `work`, in a group.
    StatusAdd(String, String),
    /// Removes a status of `work`, moving its entries to the second.
    StatusRemove(String, String),
    StatusRename(String, String),
    /// Moves a status of `work` into a group.
    StatusGroup(String, String),
    /// Marks a status of `work` as needing the human, or not.
    StatusNeedsHuman(String, bool),
    /// Merges a status of `work` into the second.
    StatusMerge(String, String),
    TransitionAdd(String, String),
    TransitionRemove(String, String),
    /// Marks a transition of `work` as requiring a reason, or not.
    TransitionSet(String, String, bool),
    /// Moves every entry of a status of `work` to another.
    MoveEntries(String, String),
    WorkflowCreate(String),
    WorkflowRename(String, String),
    WorkflowDelete(String),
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
            Write::StatusAdd(name, group) => {
                all(&["workflow", "status", "add", "work", name, "--group", group])
            }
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
            Write::StatusGroup(name, group) => {
                all(&["workflow", "status", "set", "work", name, "--group", group])
            }
            Write::StatusNeedsHuman(name, needs) => all(&[
                "workflow",
                "status",
                "set",
                "work",
                name,
                if *needs {
                    "--needs-human"
                } else {
                    "--not-needs-human"
                },
            ]),
            Write::StatusMerge(name, into) => all(&[
                "workflow", "status", "merge", "work", name, "--into", into, "--reason", "Model.",
            ]),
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
            Write::TransitionSet(from, to, requires) => all(&[
                "workflow",
                "transition",
                "set",
                "work",
                "--from",
                from,
                "--to",
                to,
                if *requires {
                    "--requires-reason"
                } else {
                    "--not-requires-reason"
                },
            ]),
            Write::MoveEntries(from, to) => all(&[
                "workflow",
                "move-entries",
                "--from",
                &format!("work:{from}"),
                "--to",
                &format!("work:{to}"),
                "--reason",
                "Model.",
            ]),
            Write::WorkflowCreate(name) => all(&["workflow", "create", name]),
            Write::WorkflowRename(from, to) => all(&["workflow", "rename", from, to]),
            Write::WorkflowDelete(name) => all(&["workflow", "delete", name]),
        }
    }

    /// The commands that finish the write once [`Write::args`] succeeds: a
    /// new workflow gets `shut` in done, `any→shut` and `open` in todo, as
    /// `mac_creates_side` makes `side`, so an entry can move into it (round
    /// 14 of #268's review, L).
    fn then_args(&self) -> Vec<Vec<String>> {
        let all = |args: &[&str]| args.iter().map(|arg| (*arg).to_owned()).collect();
        match self {
            Write::WorkflowCreate(name) => vec![
                all(&["workflow", "status", "add", name, "shut", "--group", "done"]),
                all(&[
                    "workflow",
                    "transition",
                    "add",
                    name,
                    "--from",
                    "any",
                    "--to",
                    "shut",
                ]),
                all(&["workflow", "status", "add", name, "open", "--group", "todo"]),
            ],
            _ => Vec::new(),
        }
    }

    /// A random write, of `entry` when it writes an entry: the writer's
    /// own.
    fn random(rng: &mut Rng, entry: u8, text: &mut usize) -> Write {
        let mut fresh = |kind: &str| {
            *text += 1;
            format!("{kind} {text}")
        };
        let status = |rng: &mut Rng| rng.pick(STATUSES).to_owned();
        let or_end = |rng: &mut Rng| {
            if rng.chance(25) {
                rng.pick(ENDS).to_owned()
            } else {
                rng.pick(STATUSES).to_owned()
            }
        };
        match rng.below(18) {
            0 => Write::Title(entry, fresh("Title")),
            1 => Write::Body(entry, fresh("Body")),
            2 | 3 => Write::Status(entry, status(rng)),
            4 => Write::ToSide(entry),
            5 => Write::Log(fresh("Line")),
            6 => Write::StatusAdd(status(rng), rng.pick(GROUPS).to_owned()),
            7 => Write::StatusRemove(or_end(rng), or_end(rng)),
            8 | 9 => Write::StatusRename(status(rng), status(rng)),
            10 => {
                let from = if rng.chance(15) {
                    "any".to_owned()
                } else {
                    or_end(rng)
                };
                if rng.chance(50) {
                    Write::TransitionAdd(from, or_end(rng))
                } else {
                    Write::TransitionRemove(from, or_end(rng))
                }
            }
            11 => Write::TransitionSet(or_end(rng), or_end(rng), rng.chance(50)),
            12 if rng.chance(70) => Write::StatusGroup(status(rng), rng.pick(GROUPS).to_owned()),
            12 => Write::StatusNeedsHuman(status(rng), rng.chance(50)),
            13 => Write::StatusMerge(or_end(rng), or_end(rng)),
            14 => Write::MoveEntries(status(rng), status(rng)),
            15 => Write::WorkflowCreate(rng.pick(WORKFLOWS).to_owned()),
            16 => Write::WorkflowRename(
                rng.pick(WORKFLOWS).to_owned(),
                rng.pick(WORKFLOWS).to_owned(),
            ),
            _ => Write::WorkflowDelete(rng.pick(WORKFLOWS).to_owned()),
        }
    }
}

/// Which machine writes, back on s1: the mac in s1, writing e1, or the pc
/// in p1, writing e2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By {
    Mac,
    Pc,
}

impl By {
    fn entry(self) -> u8 {
        match self {
            By::Mac => 1,
            By::Pc => 2,
        }
    }
}

/// What happens once every machine is back on s1 and caught up.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Write(By, Write),
    Redo,
    Drop,
}

/// The side whose workflow history a case holds without `ids`, as a build
/// before schema 15 writes it, or as that schema's migration leaves a row
/// it can't resolve (ADR 0030).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WithoutIds {
    /// The pc's databases once it wrote on s2: the share's history, its
    /// rows from before the switch included.
    Share,
    /// Every database once the workspace wrote after the pc's return: the
    /// workspace's history, while the held share keeps its `ids`.
    Workspace,
    /// As `Share`, and the pc's database is a schema 14 one: its next
    /// command runs the real migration to schema 15, whose backfill
    /// records the IDs it can resolve (round 11 of #268's review, M2).
    ShareAt14,
    /// As `Workspace`, and every machine's database is a schema 14 one,
    /// migrated so by its next command.
    WorkspaceAt14,
    /// As `Share` and `Workspace` together: neither side's history holds
    /// `ids` (round 12 of #268's review).
    Both,
}

/// A case: the share's writes, the workspace's, what follows, whether
/// every machine moves to a new service and back to s2 once it settles,
/// and whether the mac and the box move first while its conflict is still
/// open; and, for a named case alone, which side's history holds no `ids`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Case {
    pub box_links: bool,
    pub on_s2: Vec<Write>,
    pub after_return: Vec<(By, Write)>,
    pub then: Vec<Step>,
    pub moves: bool,
    pub without_ids: Option<WithoutIds>,
    pub keeps_open: bool,
    /// With `keeps_open`, the mac alone moves to a third service and back
    /// to s1 while the pc's conflict is open, rather than every machine
    /// moving (round 13 of #268's review).
    pub alone: bool,
    /// The machines' moves, writes and settles, drawn as the writes are,
    /// which run in place of the paths above once `then` has (round 14 of
    /// #268's review).
    pub steps: Vec<Move>,
}

impl Case {
    pub fn of(seed: u64) -> Case {
        let moves = match std::env::var("ORCNOTES_LATER_MOVES").as_deref() {
            Ok("1") => Some(true),
            Ok("0") => Some(false),
            _ => None,
        };
        Case::drawn(seed, moves)
    }

    /// The case `seed` draws with moves, as `ORCNOTES_LATER_MOVES=1` draws
    /// it.
    pub fn moving(seed: u64) -> Case {
        Case::drawn(seed, Some(true))
    }

    /// The case `seed` draws, with moves as `stepping` says, or as the
    /// seed draws them.
    fn drawn(seed: u64, stepping: Option<bool>) -> Case {
        let mut rng = Rng(seed);
        let mut text = 0;
        let box_links = rng.chance(50);
        let on_s2 = (0..1 + rng.below(5))
            .map(|_| Write::random(&mut rng, 2, &mut text))
            .collect();
        let by = |rng: &mut Rng| if rng.chance(60) { By::Mac } else { By::Pc };
        let after_return = (0..rng.below(4))
            .map(|_| {
                let who = by(&mut rng);
                (who, Write::random(&mut rng, who.entry(), &mut text))
            })
            .collect();
        let then = (0..1 + rng.below(4))
            .map(|_| match rng.below(10) {
                0..=4 => Step::Redo,
                5 => Step::Drop,
                _ => {
                    let who = by(&mut rng);
                    Step::Write(who, Write::random(&mut rng, who.entry(), &mut text))
                }
            })
            .collect();
        let moves = rng.chance(30);
        let keeps_open = moves && rng.chance(50);
        let alone = keeps_open && rng.chance(50);
        // Some cases hold a side's history without `ids`, so fresh cases
        // reach the unsure rule too (round 13 of #268's review, L2).
        let without_ids = match rng.below(10) {
            0 => Some(WithoutIds::Share),
            1 => Some(WithoutIds::Workspace),
            2 => Some(WithoutIds::Both),
            _ => None,
        };
        // The moves draw from a generator of their own, so a seed's writes
        // and paths are those it drew before them (round 14 of #268's
        // review).
        let mut moving = Rng(seed ^ 0x6d6f_7665_735f_3134);
        let drawn = moving.chance(70);
        let with_moves = stepping.unwrap_or(drawn);
        let steps = if with_moves {
            Move::run_of(&mut moving, box_links, &mut text)
        } else {
            Vec::new()
        };
        Case {
            box_links,
            on_s2,
            after_return,
            then,
            moves,
            without_ids,
            keeps_open,
            alone,
            steps,
        }
    }

    /// The cases one step smaller: each with one write, step or move
    /// fewer, or without the moves.
    fn smaller(&self) -> Vec<Case> {
        let mut found = Vec::new();
        if !self.steps.is_empty() {
            found.push(Case {
                steps: Vec::new(),
                ..self.clone()
            });
        }
        for at in 0..self.steps.len() {
            let mut case = self.clone();
            case.steps.remove(at);
            found.push(case);
        }
        if self.moves {
            found.push(Case {
                moves: false,
                keeps_open: false,
                alone: false,
                ..self.clone()
            });
        }
        if self.keeps_open {
            found.push(Case {
                keeps_open: false,
                alone: false,
                ..self.clone()
            });
        }
        if self.alone {
            found.push(Case {
                alone: false,
                ..self.clone()
            });
        }
        if self.without_ids.is_some() {
            found.push(Case {
                without_ids: None,
                ..self.clone()
            });
        }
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

/// A status, by its workflow's global ID.
#[derive(Clone, Debug, PartialEq)]
struct StatusRow {
    workflow: String,
    name: String,
    group: String,
    needs_human: String,
}

/// A transition, by its workflow's and statuses' global IDs.
#[derive(Clone, Debug, PartialEq)]
struct TransitionRow {
    workflow: String,
    from: Option<String>,
    to: String,
    requires_reason: String,
}

/// An entry, its status by global ID.
#[derive(Clone, Debug, PartialEq)]
struct EntryRow {
    title: String,
    body: String,
    status: String,
}

/// What a database holds of `repo` that the model judges, by global ID.
#[derive(Clone, Debug, Default)]
struct State {
    workflows: BTreeMap<String, String>,
    statuses: BTreeMap<String, StatusRow>,
    transitions: BTreeMap<String, TransitionRow>,
    entries: BTreeMap<u8, EntryRow>,
}

impl State {
    /// `env`'s own database's.
    fn of(env: &Env) -> State {
        let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
        let Ok(workspace) =
            conn.query_row("SELECT id FROM workspaces WHERE name = 'repo'", [], |row| {
                row.get::<_, i64>(0)
            })
        else {
            return State::default();
        };
        let rows = |sql: &str, width: usize| -> Vec<Vec<Option<String>>> {
            let mut stmt = conn.prepare(sql).unwrap();
            stmt.query_map([workspace], |row| {
                (0..width)
                    .map(|at| {
                        Ok(match row.get_ref(at)? {
                            rusqlite::types::ValueRef::Null => None,
                            rusqlite::types::ValueRef::Integer(n) => Some(n.to_string()),
                            rusqlite::types::ValueRef::Text(text) => {
                                Some(String::from_utf8_lossy(text).into_owned())
                            }
                            other => Some(format!("{other:?}")),
                        })
                    })
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
        };
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        let mut state = State::default();
        for row in rows("SELECT gid, name FROM workflows WHERE workspace_id = ?1", 2) {
            state.workflows.insert(text(&row[0]), text(&row[1]));
        }
        for row in rows(
            "SELECT s.gid, w.gid, s.name, s.status_group, s.needs_human
               FROM statuses s JOIN workflows w ON w.id = s.workflow_id
              WHERE w.workspace_id = ?1",
            5,
        ) {
            state.statuses.insert(
                text(&row[0]),
                StatusRow {
                    workflow: text(&row[1]),
                    name: text(&row[2]),
                    group: text(&row[3]),
                    needs_human: text(&row[4]),
                },
            );
        }
        for row in rows(
            "SELECT t.gid, w.gid, a.gid, b.gid, t.requires_reason
               FROM transitions t JOIN workflows w ON w.id = t.workflow_id
               LEFT JOIN statuses a ON a.id = t.from_status_id
               JOIN statuses b ON b.id = t.to_status_id
              WHERE w.workspace_id = ?1",
            5,
        ) {
            state.transitions.insert(
                text(&row[0]),
                TransitionRow {
                    workflow: text(&row[1]),
                    from: row[2].clone(),
                    to: text(&row[3]),
                    requires_reason: text(&row[4]),
                },
            );
        }
        for row in rows(
            "SELECT e.number, e.title, IFNULL(e.body, ''), s.gid
               FROM entries e JOIN statuses s ON s.id = e.status_id
              WHERE e.workspace_id = ?1",
            4,
        ) {
            state.entries.insert(
                text(&row[0]).parse().unwrap(),
                EntryRow {
                    title: text(&row[1]),
                    body: text(&row[2]),
                    status: text(&row[3]),
                },
            );
        }
        state
    }

    fn holds(&self, table: &str, gid: &str) -> bool {
        match table {
            "workflows" => self.workflows.contains_key(gid),
            "statuses" => self.statuses.contains_key(gid),
            _ => self.transitions.contains_key(gid),
        }
    }

    /// The value of `column` of the row `gid` of `table`.
    fn value(&self, table: &str, gid: &str, column: &str) -> Option<String> {
        match (table, column) {
            ("workflows", _) => self.workflows.get(gid).cloned(),
            ("statuses", "name") => self.statuses.get(gid).map(|row| row.name.clone()),
            ("statuses", "status_group") => self.statuses.get(gid).map(|row| row.group.clone()),
            ("statuses", _) => self.statuses.get(gid).map(|row| row.needs_human.clone()),
            _ => self
                .transitions
                .get(gid)
                .map(|row| row.requires_reason.clone()),
        }
    }

    /// The status of the workflow `workflow` named `name`.
    fn status_named(&self, workflow: &str, name: &str) -> Option<String> {
        self.statuses
            .iter()
            .find(|(_, row)| row.workflow == workflow && row.name.eq_ignore_ascii_case(name))
            .map(|(gid, _)| gid.clone())
    }

    fn workflow_named(&self, name: &str) -> Option<String> {
        self.workflows
            .iter()
            .find(|(_, held)| held.eq_ignore_ascii_case(name))
            .map(|(gid, _)| gid.clone())
    }

    /// A status in words, as the redo names it.
    fn status_label(&self, gid: &str) -> String {
        self.statuses.get(gid).map_or_else(
            || format!("status {gid}"),
            |row| {
                format!(
                    "status {} of workflow {}",
                    row.name,
                    self.workflows
                        .get(&row.workflow)
                        .cloned()
                        .unwrap_or_default()
                )
            },
        )
    }
}

/// A write the model judges, by the rows it changed.
#[derive(Clone, Debug, PartialEq)]
enum Fact {
    /// An entry's title or body set.
    Field {
        entry: u8,
        field: &'static str,
        value: String,
    },
    /// An entry moved into the status `status` by a write of it.
    Moved {
        entry: u8,
        status: String,
    },
    Line(String),
    Added {
        table: &'static str,
        gid: String,
    },
    /// A row removed: its name then, and for a status removed or merged,
    /// where its entries went.
    Removed {
        table: &'static str,
        gid: String,
        name: String,
        to: Option<String>,
    },
    Set {
        table: &'static str,
        gid: String,
        column: &'static str,
        value: String,
    },
}

impl Fact {
    /// What a later write of the same thing replaces it by.
    fn key(&self) -> String {
        match self {
            Fact::Field { entry, field, .. } => format!("e{entry} {field}"),
            Fact::Moved { entry, .. } => format!("e{entry} status"),
            Fact::Line(text) => format!("line {text}"),
            Fact::Added { gid, .. } | Fact::Removed { gid, .. } => gid.clone(),
            Fact::Set { gid, column, .. } => format!("{gid} {column}"),
        }
    }

    /// The row it changed, for a row.
    fn row(&self) -> Option<&str> {
        match self {
            Fact::Added { gid, .. } | Fact::Removed { gid, .. } | Fact::Set { gid, .. } => {
                Some(gid)
            }
            _ => None,
        }
    }
}

/// The last fact of each key, in order of their keys.
fn last(facts: &[Fact]) -> BTreeMap<String, Fact> {
    facts
        .iter()
        .map(|fact| (fact.key(), fact.clone()))
        .collect()
}

/// What the writes that went through did, as the model needs it.
#[derive(Default, Debug)]
struct Model {
    /// The workspace's writes after the first share, and the share's.
    here: Vec<Fact>,
    share: Vec<Fact>,
    /// Each status a write of the workspace put an entry in, a removal's
    /// or merge's included, in order.
    here_placed: Vec<(u8, String)>,
    /// What the pc held at the first share, and at the end of its writes
    /// on s2.
    base: State,
    share_state: State,
    /// Whether a drop settled the share's conflict.
    dropped: bool,
    /// Every workflow's last name and status any write saw, by global ID.
    known_workflows: BTreeMap<String, String>,
    known_statuses: BTreeMap<String, StatusRow>,
    /// The share's facts a settled conflict listed as a clash, kept as
    /// here, when last checked.
    settled_clashes: BTreeSet<String>,
    /// What the workspace held when a redo last settled the conflict: a
    /// clash it kept as here stays one after a later write frees the name
    /// (seed 748220).
    at_settle: Option<State>,
    /// What broke an invariant along the way.
    broken: Vec<String>,
    /// Whether a side's workflow history holds no `ids`, so a redo holds
    /// back what judging needs them for as unsure (ADR 0030).
    without_ids: bool,
    /// Every log line a write that went through added, and each entry's
    /// last title and body one set, for the moves' invariant 3: by text,
    /// each unique (round 14 of #268's review).
    lines: Vec<String>,
    fields: BTreeMap<(u8, &'static str), String>,
    /// The lines and values a drop let go: each one a dropped conflict
    /// held that its machine didn't hold.
    let_go: BTreeSet<String>,
}

impl Model {
    /// Records `write`, which went through, from what the writer's own
    /// database held before and after it.
    fn record(&mut self, share: bool, write: &Write, before: &State, after: &State) {
        self.note(before);
        self.note(after);
        let mut facts = Vec::new();
        for (number, now) in &after.entries {
            let then = before.entries.get(number);
            if then.map(|row| &row.status) != Some(&now.status) && !share {
                self.here_placed.push((*number, now.status.clone()));
            }
            let explicit = match write {
                Write::Title(entry, _) | Write::Body(entry, _) => {
                    let (field, held, was) = if matches!(write, Write::Title(..)) {
                        ("title", &now.title, then.map(|row| &row.title))
                    } else {
                        ("body", &now.body, then.map(|row| &row.body))
                    };
                    if entry == number && was != Some(held) {
                        facts.push(Fact::Field {
                            entry: *number,
                            field,
                            value: held.clone(),
                        });
                    }
                    false
                }
                Write::Status(entry, _) | Write::ToSide(entry) => entry == number,
                Write::MoveEntries(..) => true,
                _ => false,
            };
            if explicit && then.map(|row| &row.status) != Some(&now.status) {
                facts.push(Fact::Moved {
                    entry: *number,
                    status: now.status.clone(),
                });
            }
        }
        if let Write::Log(text) = write {
            facts.push(Fact::Line(text.clone()));
        }
        for (gid, name) in &before.workflows {
            match after.workflows.get(gid) {
                None => facts.push(Fact::Removed {
                    table: "workflows",
                    gid: gid.clone(),
                    name: name.clone(),
                    to: None,
                }),
                Some(now) if now != name => facts.push(Fact::Set {
                    table: "workflows",
                    gid: gid.clone(),
                    column: "name",
                    value: now.clone(),
                }),
                Some(_) => {}
            }
        }
        for gid in after.workflows.keys() {
            if !before.workflows.contains_key(gid) {
                facts.push(Fact::Added {
                    table: "workflows",
                    gid: gid.clone(),
                });
            }
        }
        for (gid, row) in &before.statuses {
            let Some(now) = after.statuses.get(gid) else {
                let to = match write {
                    Write::StatusRemove(name, to) | Write::StatusMerge(name, to)
                        if name.eq_ignore_ascii_case(&row.name) =>
                    {
                        after.status_named(&row.workflow, to)
                    }
                    _ => None,
                };
                facts.push(Fact::Removed {
                    table: "statuses",
                    gid: gid.clone(),
                    name: row.name.clone(),
                    to,
                });
                continue;
            };
            for (column, was, held) in [
                ("name", &row.name, &now.name),
                ("status_group", &row.group, &now.group),
                ("needs_human", &row.needs_human, &now.needs_human),
            ] {
                if was != held {
                    facts.push(Fact::Set {
                        table: "statuses",
                        gid: gid.clone(),
                        column,
                        value: held.clone(),
                    });
                }
            }
        }
        for gid in after.statuses.keys() {
            if !before.statuses.contains_key(gid) {
                facts.push(Fact::Added {
                    table: "statuses",
                    gid: gid.clone(),
                });
            }
        }
        for (gid, row) in &before.transitions {
            match after.transitions.get(gid) {
                None => facts.push(Fact::Removed {
                    table: "transitions",
                    gid: gid.clone(),
                    name: String::new(),
                    to: None,
                }),
                Some(now) if now.requires_reason != row.requires_reason => {
                    facts.push(Fact::Set {
                        table: "transitions",
                        gid: gid.clone(),
                        column: "requires_reason",
                        value: now.requires_reason.clone(),
                    });
                }
                Some(_) => {}
            }
        }
        for gid in after.transitions.keys() {
            if !before.transitions.contains_key(gid) {
                facts.push(Fact::Added {
                    table: "transitions",
                    gid: gid.clone(),
                });
            }
        }
        if share {
            self.share.extend(facts);
        } else {
            self.here.extend(facts);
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

    /// Where a removal of the status `gid` sent its entries, the
    /// workspace's first.
    fn removed_to(&self, gid: &str) -> Option<Option<String>> {
        let of = |facts: &[Fact]| {
            facts.iter().rev().find_map(|fact| match fact {
                Fact::Removed {
                    table: "statuses",
                    gid: removed,
                    to,
                    ..
                } if removed == gid => Some(to.clone()),
                _ => None,
            })
        };
        of(&self.here).or_else(|| of(&self.share))
    }

    /// Whether the share removed the row `gid` and the workspace didn't
    /// change it: a removal the redo keeps as a clash never comes, so a row
    /// of the share's stands for that row by name then (seed 821270).
    fn share_removed(&self, gid: &str) -> bool {
        self.share
            .iter()
            .any(|fact| matches!(fact, Fact::Removed { gid: removed, .. } if removed == gid))
            && !self.here.iter().any(|fact| fact.row() == Some(gid))
    }

    /// Notes every workflow's name and status `state` holds, so a row
    /// gone since is still known by name.
    fn note(&mut self, state: &State) {
        self.known_workflows.extend(state.workflows.clone());
        self.known_statuses.extend(state.statuses.clone());
    }

    /// The workflows here that the workflow `gid` is: itself, or one here
    /// by its name, its last or the share's, made again by hand or the
    /// share's added one standing for the workspace's, unless the share
    /// removed that one. The redo names a workflow it waits on by the
    /// share's name, which the workspace may have renamed since (seed
    /// 601621).
    fn workflows_in(&self, end: &State, gid: &str) -> BTreeSet<String> {
        if end.workflows.contains_key(gid) {
            return BTreeSet::from([gid.to_owned()]);
        }
        let names: Vec<&String> = [
            self.known_workflows.get(gid),
            self.share_state.workflows.get(gid),
        ]
        .into_iter()
        .flatten()
        .collect();
        // One here that held its name since, which it stood for then and
        // stands for still, renamed since (round 12 of #268's review, L1).
        let held_since = self.here.iter().filter_map(|fact| match fact {
            Fact::Set {
                table: "workflows",
                gid: here,
                column: "name",
                value,
            } if names.iter().any(|name| name.eq_ignore_ascii_case(value))
                && end.workflows.contains_key(here) =>
            {
                Some(here.clone())
            }
            _ => None,
        });
        names
            .iter()
            .filter_map(|name| end.workflow_named(name))
            .chain(held_since)
            .filter(|here| !self.share_removed(here))
            .collect()
    }

    /// The statuses here that the status `gid` is: itself; one here by its
    /// name in its workflow, unless the share removed that one (R10-M3);
    /// or, for one a removal or merge took away, where it sent its
    /// entries, the workspace's removal first, followed on (R10-M2).
    fn statuses_in(&self, end: &State, gid: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut at = gid.to_owned();
        let mut seen = BTreeSet::new();
        while seen.insert(at.clone()) {
            if end.statuses.contains_key(&at) {
                found.insert(at);
                break;
            }
            if let Some(row) = self.known_statuses.get(&at) {
                for workflow in self.workflows_in(end, &row.workflow) {
                    if let Some(here) = end.status_named(&workflow, &row.name)
                        && !self.share_removed(&here)
                    {
                        found.insert(here);
                    }
                }
            }
            match self.removed_to(&at) {
                Some(Some(to)) => at = to,
                _ => break,
            }
        }
        found
    }

    /// Where the share's own removals took what its move `fact` put in the
    /// status `gid`: a removal of that status the share made after the
    /// move sent the entry on with it, so the share's own result is where
    /// it went, whatever the workspace's removal of the status did (seed
    /// 981825, round 14 of #268's review).
    fn share_moved_on(&self, fact: &Fact, gid: &str) -> String {
        // The workspace's move is followed by no removal of the share's;
        // the share's is found by value, as `last` gives a copy of it.
        let Some(after) = self
            .share
            .iter()
            .rposition(|held| held == fact)
            .map(|at| at + 1)
        else {
            return gid.to_owned();
        };
        let mut at = gid.to_owned();
        let mut seen = BTreeSet::new();
        while seen.insert(at.clone()) {
            let next = self.share[after..].iter().find_map(|held| match held {
                Fact::Removed {
                    table: "statuses",
                    gid: removed,
                    to: Some(to),
                    ..
                } if *removed == at => Some(to.clone()),
                _ => None,
            });
            match next {
                Some(to) => at = to,
                None => break,
            }
        }
        at
    }

    /// Whether `end` holds the share's `fact`, or what stands for it.
    fn holds(&self, end: &State, fact: &Fact, line: &dyn Fn(&str) -> bool) -> bool {
        match fact {
            Fact::Field {
                entry,
                field,
                value,
            } => end.entries.get(entry).is_some_and(|row| {
                (if *field == "title" {
                    &row.title
                } else {
                    &row.body
                }) == value
            }),
            Fact::Moved { entry, status } => end.entries.get(entry).is_some_and(|row| {
                self.statuses_in(end, &self.share_moved_on(fact, status))
                    .contains(&row.status)
            }),
            Fact::Line(text) => line(text),
            Fact::Added { table, gid } => {
                end.holds(table, gid)
                    || match *table {
                        "workflows" => {
                            !self.workflows_in(end, gid).is_empty()
                                // Standing for one here by name, which the
                                // workspace deleted since (seed 740761).
                                || [
                                    self.known_workflows.get(gid),
                                    self.share_state.workflows.get(gid),
                                ]
                                .into_iter()
                                .flatten()
                                .any(|name| {
                                    self.here.iter().any(|fact| {
                                        matches!(fact, Fact::Removed {
                                            table: "workflows",
                                            name: removed,
                                            ..
                                        } if removed.eq_ignore_ascii_case(name))
                                    })
                                })
                        }
                        // Standing for a row by name, not by a removal.
                        "statuses" => self.known_statuses.get(gid).is_some_and(|row| {
                            self.statuses_in(end, gid)
                                .iter()
                                .any(|here| end.statuses[here].name.eq_ignore_ascii_case(&row.name))
                        }),
                        _ => self.share_state.transitions.get(gid).is_some_and(|row| {
                            let workflows = self.workflows_in(end, &row.workflow);
                            let from = row.from.as_ref().map(|from| self.statuses_in(end, from));
                            let to = self.statuses_in(end, &row.to);
                            end.transitions.values().any(|here| {
                                workflows.contains(&here.workflow)
                                    && to.contains(&here.to)
                                    && match (&from, &here.from) {
                                        (None, None) => true,
                                        (Some(from), Some(held)) => from.contains(held),
                                        _ => false,
                                    }
                            })
                        }),
                    }
            }
            Fact::Removed { table, gid, .. } => !end.holds(table, gid),
            Fact::Set {
                table,
                gid,
                column,
                value,
            } => end
                .value(table, gid, column)
                .is_none_or(|held| held == *value),
        }
    }
}

/// Runs `write` on `env` in `session`, settling the pending checkpoint a
/// write may wait on first, and records it when it goes through; whether
/// it did.
fn run_write(model: &RefCell<Model>, env: &Env, session: &str, share: bool, write: &Write) -> bool {
    let before = State::of(env);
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
    let mut ok = outcome["ok"] == true;
    model
        .borrow_mut()
        .check_outcome(&format!("{all:?}"), &outcome);
    if ok {
        for args in write.then_args() {
            let mut then = vec!["--session", session];
            then.extend(args.iter().map(String::as_str));
            let outcome = envelope(env, &then);
            model
                .borrow_mut()
                .check_outcome(&format!("{then:?}"), &outcome);
            ok &= outcome["ok"] == true;
        }
    }
    let after = State::of(env);
    let mut model = model.borrow_mut();
    if outcome["ok"] == true {
        model.record(share, write, &before, &after);
        match write {
            Write::Log(text) => model.lines.push(text.clone()),
            Write::Title(entry, text) => {
                model.fields.insert((*entry, "title"), text.clone());
            }
            Write::Body(entry, text) => {
                model.fields.insert((*entry, "body"), text.clone());
            }
            _ => {}
        }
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

fn items<'a>(conflict: &'a Value, kind: &str) -> impl Iterator<Item = &'a Value> {
    conflict["share"][kind].as_array().into_iter().flatten()
}

/// The rows and values `conflict`'s share lists that wait on something, as
/// a redo names them.
fn waiting(conflict: &Value) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for lacked in items(conflict, "lacked") {
        if lacked.get("needs").is_some() {
            found.insert(lacked["what"].as_str().unwrap_or_default().to_owned());
        }
    }
    for changed in items(conflict, "changed") {
        if changed.get("needs").is_some() {
            found.insert(format!(
                "{} {}",
                changed["what"].as_str().unwrap_or_default(),
                changed["field"].as_str().unwrap_or_default()
            ));
        }
    }
    found
}

/// Whether `conflict` lists the share's `fact`.
fn lists(conflict: &Value, fact: &Fact) -> bool {
    lists_by(conflict, fact, false)
}

/// Whether `conflict` lists the share's `fact`, with `unsure` by an item
/// it holds back as unsure alone: a value of a row it holds back so is
/// listed with that row (ADR 0030).
fn lists_by(conflict: &Value, fact: &Fact, unsure: bool) -> bool {
    let counts = |item: &&Value| !unsure || item["unsure"] == true;
    let changed = |test: &dyn Fn(&str, &str) -> bool| {
        items(conflict, "changed").filter(counts).any(|item| {
            test(
                item["what"].as_str().unwrap_or_default(),
                item["field"].as_str().unwrap_or_default(),
            )
        })
    };
    let lacked = |test: &dyn Fn(&str, &str) -> bool| {
        items(conflict, "lacked").filter(counts).any(|item| {
            test(
                item["table"].as_str().unwrap_or_default(),
                item["what"].as_str().unwrap_or_default(),
            )
        })
    };
    let prefix = |table: &str| match table {
        "workflows" => "workflow ",
        "statuses" => "status ",
        _ => "transition ",
    };
    match fact {
        Fact::Field { entry, field, .. } => {
            changed(&|what, listed| what == format!("e{entry}") && listed == *field)
        }
        Fact::Moved { entry, .. } => {
            changed(&|what, field| {
                what == format!("e{entry}") && (field == "status" || field == "workflow")
            }) || lacked(&|table, what| {
                table == "entry_versions" && what.starts_with(&format!("e{entry} "))
            })
        }
        Fact::Line(text) => lacked(&|table, what| table == "log_lines" && what.ends_with(text)),
        Fact::Added { table, .. } => lacked(&|listed, _| listed == *table),
        Fact::Removed { table, .. } => {
            changed(&|what, field| field == "removed" && what.starts_with(prefix(table)))
        }
        Fact::Set {
            table,
            column,
            value,
            ..
        } => {
            changed(&|_, field| field == *column)
                // A row held back as unsure, or the history row of the
                // setting, held back so with it.
                || (unsure
                    && lacked(&|listed, what| {
                        listed == *table
                            || (listed == "workflow_changes"
                                && what.contains(if *table == "transitions" {
                                    "\"action\":\"set_transition\""
                                } else {
                                    "\"action\":\"set_status\""
                                }))
                    }))
                // A rename the redo leaves with the removal it judges, as
                // its history row (seed 600214).
                || (*column == "name"
                    && lacked(&|listed, what| {
                        let action = if *table == "workflows" {
                            "rename"
                        } else {
                            "rename_status"
                        };
                        listed == "workflow_changes"
                            && what.contains(&format!("\"action\":\"{action}\""))
                            && what.contains(&format!("\"to\":\"{value}\""))
                    }))
        }
    }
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
    let left: BTreeSet<String> = settled["data"]["left"]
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
        if name == "pc" && shown.is_some() && !still {
            model.borrow_mut().at_settle = Some(State::of(env));
        }
        // A change listed as the share's to take, once a redo ran, is one
        // it didn't take, as one it judged by a name the workspace's row
        // stood for (round 12 of #268's review, L1).
        for change in shown.iter().flat_map(|shown| items(shown, "changed")) {
            if change["clash"] != true && change.get("needs").is_none() {
                model.borrow_mut().broken.push(format!(
                    "5: once the redo ran, {name} lists {change} as the share's to take"
                ));
            }
        }
        if still != !left.is_empty() || listed != left {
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
    let held = let_go_by(&machines.pc, &model.borrow(), &id);
    let dropped = envelope(
        &machines.pc,
        &["sync", "settle", &id, "--drop", "--reason", "Model."],
    );
    model.borrow_mut().check_outcome("the drop", &dropped);
    if dropped["ok"] == true {
        let mut model = model.borrow_mut();
        model.dropped = true;
        model.let_go.extend(held);
    }
    machines.sync_all();
}

/// Judges each thing the open conflict waits on that no share here brings:
/// a status the workspace removed into another, or an entry only a redo
/// put in a status the redo removes, breaks invariant 5; a workflow the
/// workspace deleted, or a status of one, only a person can make again.
/// What to make here by hand, as the mac's arguments.
fn judge_needs(
    machines: &OnS1,
    model: &RefCell<Model>,
    conflict: &Value,
) -> Vec<(String, Vec<Vec<String>>)> {
    let here = State::of(&machines.pc);
    let mut made = Vec::new();
    // A row here whose removal the redo keeps as here never goes, so what
    // waits on its name waits for ever (round 14 of #268's review, M-B).
    let kept_here = |need: &str| {
        items(conflict, "changed")
            .any(|item| item["what"] == need && item["field"] == "removed" && item["clash"] == true)
    };
    for item in items(conflict, "lacked").chain(items(conflict, "changed")) {
        let what = item["what"].as_str().unwrap_or_default();
        for need in item["needs"].as_array().into_iter().flatten() {
            if !need["held_by"].is_null() {
                continue;
            }
            let need = need["what"].as_str().unwrap_or_default().to_owned();
            let words: Vec<&str> = need.split(' ').collect();
            let mut model = model.borrow_mut();
            match words[..] {
                ["status", name, "of", "workflow", workflow] => {
                    let removed_into = here.workflow_named(workflow).and_then(|held| {
                        model.here.iter().find_map(|fact| match fact {
                            Fact::Removed {
                                table: "statuses",
                                gid,
                                name: removed,
                                to: Some(to),
                            } if removed.eq_ignore_ascii_case(name)
                                && model
                                    .base
                                    .statuses
                                    .get(gid)
                                    .or_else(|| here.statuses.get(gid))
                                    .is_none_or(|row| row.workflow == held) =>
                            {
                                Some(here.status_label(to))
                            }
                            _ => None,
                        })
                    });
                    let held_here = here
                        .workflow_named(workflow)
                        .and_then(|held| here.status_named(&held, name))
                        .is_some();
                    if held_here {
                        // A status of that name stands here still, waiting
                        // on its removal: nothing to make.
                        if kept_here(&need) {
                            model.broken.push(format!(
                                "5: {what} waits on {need}, whose removal the redo keeps as here"
                            ));
                        }
                    } else if let Some(into) = removed_into {
                        model.broken.push(format!(
                            "5: {what} waits on {need}, which the workspace removed into {into}"
                        ));
                    } else {
                        // A workflow made here with no done status takes
                        // this one as its done status, reached from any.
                        let held = here.workflow_named(workflow);
                        let mut commands = Vec::new();
                        if held.is_none() {
                            commands.push(words_of(&["workflow", "create", workflow]));
                        }
                        let has_done = held.is_some_and(|held| {
                            here.statuses
                                .values()
                                .any(|row| row.workflow == held && row.group == "done")
                        });
                        if has_done {
                            commands.push(words_of(&[
                                "workflow", "status", "add", workflow, name, "--group", "waiting",
                            ]));
                        } else {
                            commands.push(words_of(&[
                                "workflow", "status", "add", workflow, name, "--group", "done",
                            ]));
                            commands.push(words_of(&[
                                "workflow",
                                "transition",
                                "add",
                                workflow,
                                "--from",
                                "any",
                                "--to",
                                name,
                            ]));
                        }
                        made.push((need.clone(), commands));
                    }
                }
                // A workflow of that name stands here still, the share's
                // own, which waits on that name: nothing to make (seed
                // 601068).
                ["workflow", workflow] if here.workflow_named(workflow).is_some() => {
                    if kept_here(&need) {
                        model.broken.push(format!(
                            "5: {what} waits on {need}, whose removal the redo keeps as here"
                        ));
                    }
                }
                ["workflow", workflow] => made.push((
                    need.clone(),
                    vec![words_of(&["workflow", "create", workflow])],
                )),
                [entry, "here,", "which", "names", "it"] => {
                    let Some(number) = entry.strip_prefix('e').and_then(|n| n.parse::<u8>().ok())
                    else {
                        continue;
                    };
                    let Some(status) = here.entries.get(&number).map(|row| row.status.clone())
                    else {
                        continue;
                    };
                    // Only the workspace's own write keeps an entry in a
                    // status the share removed: one there since before the
                    // share goes with the share's removal, as its command
                    // took it (seed 500112), unless the share's own move of
                    // it waits too (seed 5043).
                    let moving = items(conflict, "changed").any(|item| {
                        item["what"] == *entry
                            && matches!(item["field"].as_str(), Some("status" | "workflow"))
                            && item["needs"]
                                .as_array()
                                .is_some_and(|needs| !needs.is_empty())
                    }) || items(conflict, "lacked").any(|item| {
                        item["table"] == "entry_versions"
                            && item["what"]
                                .as_str()
                                .is_some_and(|what| what.starts_with(&format!("{entry} ")))
                            && item["needs"]
                                .as_array()
                                .is_some_and(|needs| !needs.is_empty())
                    });
                    let placed = model
                        .here_placed
                        .iter()
                        .rev()
                        .find(|(placed, _)| *placed == number)
                        .map(|(_, status)| status.clone());
                    if !moving
                        && placed.as_ref() != Some(&status)
                        && here.status_label(&status) == what
                    {
                        model.broken.push(format!(
                            "5: the removal of {what} waits on {entry}, which the workspace didn't put there"
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    made
}

fn words_of(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// Redoes until the conflict settles; checks a redo again with nothing
/// changed writes nothing, judges what an open conflict waits on, and
/// makes by hand what only that makes, checking the redo then writes what
/// waited on it.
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
        let mut ran: Vec<Vec<String>> = Vec::new();
        for (what, commands) in judge_needs(machines, model, &conflict) {
            if made.contains(&what) {
                continue;
            }
            for args in commands {
                if ran.contains(&args) {
                    continue;
                }
                let mut all = vec!["--session", "s1"];
                all.extend(args.iter().map(String::as_str));
                let outcome = envelope(&machines.mac, &all);
                model
                    .borrow_mut()
                    .check_outcome(&format!("making {what}"), &outcome);
                if outcome["ok"] != true {
                    model.borrow_mut().broken.push(format!(
                        "5: {what}, which the redo says isn't here, can't be made: {outcome}"
                    ));
                }
                ran.push(args);
            }
            made.push(what);
        }
        if made.is_empty() {
            return;
        }
        machines.sync_all();
        redo(machines, model);
        if let Some(after) = the_conflict(&machines.pc, &machines.pc).filter(is_open) {
            for item in items(&after, "lacked").chain(items(&after, "changed")) {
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

/// The invariants 1 to 4 the end breaks, `at` naming when.
fn check_end(machines: &OnS1, model: &mut Model, at: &str) {
    let gid = repo_gid(&machines.mac);
    for (name, env) in [
        ("mac", &machines.mac),
        ("pc", &machines.pc),
        ("box", &machines.bx),
    ] {
        if orderings::databases_with(env, &gid).is_empty() {
            model
                .broken
                .push(format!("1 {at}: the {name} holds no database of repo"));
        }
        for conflict in conflicts_listed_all(env) {
            let refusal = conflict.to_string().to_lowercase();
            if conflict["code"] == "STORAGE"
                || refusal.contains("constraint failed")
                || refusal.contains("database error")
            {
                let mut text = conflict.to_string();
                text.truncate(600);
                model.broken.push(format!(
                    "4 {at}: the {name} raised {} with a raw refusal: {text}",
                    conflict["id"]
                ));
            }
        }
    }
    let differences = orderings::differences(machines);
    if !differences.is_empty() {
        model.broken.push(format!("1 {at}: {differences:?}"));
    }
    let end = State::of(&machines.mac);
    let line = |text: &str| {
        write_kinds::everywhere(
            machines,
            &format!("SELECT count(*) FROM log_lines WHERE text = '{text}'"),
        )
        .iter()
        .all(|(_, count)| count == "1")
    };
    let mut broken = Vec::new();
    // 2: the workspace's writes.
    let here = last(&model.here);
    for fact in here.values() {
        let holds = match fact {
            Fact::Field { .. } | Fact::Line(_) | Fact::Removed { .. } => {
                model.holds(&end, fact, &line)
            }
            Fact::Moved { .. } => model.holds(&end, fact, &line),
            Fact::Added { table, gid } => end.holds(table, gid),
            Fact::Set {
                table,
                gid,
                column,
                value,
            } => match end.value(table, gid, column) {
                Some(held) => held == *value,
                None => here
                    .get(gid)
                    .is_some_and(|fact| matches!(fact, Fact::Removed { .. })),
            },
        };
        if !holds {
            broken.push(format!("2 {at}: the workspace's {fact:?} isn't so"));
        }
    }
    // 3: the share's writes.
    if !model.dropped {
        let shown: Vec<Option<Value>> = [&machines.mac, &machines.pc, &machines.bx]
            .iter()
            .map(|env| the_conflict(env, &machines.pc))
            .collect();
        let open = shown
            .iter()
            .all(|shown| shown.as_ref().is_some_and(is_open));
        let touched: BTreeSet<&str> = model.here.iter().filter_map(Fact::row).collect();
        // A workflow of that name the workspace removed: what the share
        // holds in its own of that name, which stood for the workspace's,
        // went with it, and is beyond the workspace again (round 14 of
        // #268's review, L, once a new workflow has statuses).
        let removed_here = |name: &str| {
            model.here.iter().any(|fact| {
                matches!(fact, Fact::Removed { table: "workflows", name: removed, .. }
                    if removed.eq_ignore_ascii_case(name))
            })
        };
        let share = last(&model.share);
        for shown in shown.iter().flatten() {
            for (kind, item) in items(shown, "lacked")
                .map(|item| ("lacked", item))
                .chain(items(shown, "changed").map(|item| ("changed", item)))
            {
                // Only history without IDs makes a redo unsure (ADR 0030).
                if item["unsure"] == true && !model.without_ids {
                    broken.push(format!(
                        "3 {at}: a case with every ID lists {item} as unsure"
                    ));
                }
                // A row a settled conflict lists as lacked is one the redo
                // didn't write, unsure, or the history of a clash (round 12
                // of #268's review, L1).
                let waits_on_removed = item["needs"].as_array().into_iter().flatten().any(|need| {
                    need["what"]
                        .as_str()
                        .and_then(|what| what.strip_prefix("workflow "))
                        .is_some_and(removed_here)
                });
                if kind == "lacked"
                    && !is_open(shown)
                    && item["unsure"] != true
                    && !waits_on_removed
                    && matches!(
                        item["table"].as_str(),
                        Some("workflows" | "statuses" | "transitions")
                    )
                {
                    broken.push(format!(
                        "3 {at}: the settled conflict lists {item} as lacked"
                    ));
                }
            }
        }
        for fact in share.values() {
            if here.contains_key(&fact.key()) {
                continue;
            }
            let in_workflow = match fact {
                Fact::Added {
                    table: "statuses",
                    gid,
                } => model.share_state.statuses.get(gid).map(|row| &row.workflow),
                Fact::Added {
                    table: "transitions",
                    gid,
                } => model
                    .share_state
                    .transitions
                    .get(gid)
                    .map(|row| &row.workflow),
                _ => None,
            };
            if in_workflow
                .and_then(|workflow| model.share_state.workflows.get(workflow))
                .is_some_and(|name| removed_here(name))
            {
                continue;
            }
            // The workspace changed the row the share removed: a clash.
            if matches!(fact, Fact::Removed { .. })
                && fact.row().is_some_and(|row| touched.contains(row))
            {
                continue;
            }
            if model.holds(&end, fact, &line) {
                continue;
            }
            let listed = shown
                .iter()
                .all(|shown| shown.as_ref().is_some_and(|conflict| lists(conflict, fact)));
            // Held back as unsure, without the IDs judging it needs: kept as
            // here, a clash (ADR 0030).
            let unsure = model.without_ids
                && shown.iter().all(|shown| {
                    shown
                        .as_ref()
                        .is_some_and(|conflict| lists_by(conflict, fact, true))
                });
            // A value of a row the share removed and the workspace changed,
            // listed with the removal it clashes with (round 12 of #268's
            // review).
            let of_removed = matches!(fact, Fact::Set { .. })
                && fact.row().is_some_and(|row| {
                    touched.contains(row)
                        && model.share.iter().any(|share_fact| {
                            matches!(share_fact, Fact::Removed { gid, .. } if gid == row)
                        })
                });
            let listed = listed || unsure;
            let clash = unsure
                || of_removed
                || match fact {
                    // A name another row here took since.
                    Fact::Set {
                        table,
                        gid,
                        column: "name",
                        value,
                    } => {
                        model.here.iter().any(|here_fact| match here_fact {
                            Fact::Set {
                                gid: other,
                                column: "name",
                                value: name,
                                ..
                            } => other != gid && name.eq_ignore_ascii_case(value),
                            Fact::Added { gid: other, .. } => {
                                other != gid
                                    && [Some(&end), model.at_settle.as_ref()]
                                        .into_iter()
                                        .flatten()
                                        .any(|held| {
                                            held.value(table, other, "name").is_some_and(|name| {
                                                name.eq_ignore_ascii_case(value)
                                            })
                                        })
                            }
                            _ => false,
                        }) || share.values().any(|share_fact| match share_fact {
                            // A name a row here still holds because the share's
                            // rename of it away was kept as here, a clash itself
                            // (seed 714571).
                            Fact::Set {
                                table: other_table,
                                gid: other,
                                column: "name",
                                value: renamed,
                            } => {
                                other_table == table
                                    && other != gid
                                    && end.value(table, other, "name").is_some_and(|name| {
                                        name.eq_ignore_ascii_case(value)
                                            && !name.eq_ignore_ascii_case(renamed)
                                    })
                                    && (*table != "statuses"
                                        || end.statuses.get(other).map(|row| &row.workflow)
                                            == end.statuses.get(gid).map(|row| &row.workflow))
                            }
                            // A name a row here still holds because the
                            // share's removal of it clashes with the
                            // workspace's change of it, kept as here.
                            Fact::Removed {
                                table: other_table,
                                gid: other,
                                ..
                            } => {
                                other_table == table
                                    && other != gid
                                    && touched.contains(other.as_str())
                                    && end
                                        .value(table, other, "name")
                                        .is_some_and(|name| name.eq_ignore_ascii_case(value))
                                    && (*table != "statuses"
                                        || end.statuses.get(other).map(|row| &row.workflow)
                                            == end.statuses.get(gid).map(|row| &row.workflow))
                            }
                            _ => false,
                        })
                    }
                    _ => false,
                };
            if listed && clash && !open {
                model.settled_clashes.insert(fact.key());
            }
            // Once every machine moved to another service, the conflict
            // that settled it, as a clash kept as here, is from the earlier
            // service, which keeps no ID, as every settled conflict from
            // there (the owner's "Settle first"): its listing then stands,
            // the clash unchanged since (seeds 601268, 602237 and 601339).
            let settled_earlier =
                shown.iter().all(Option::is_none) && model.settled_clashes.contains(&fact.key());
            if !(listed && (open || clash)) && !settled_earlier {
                broken.push(format!(
                    "3 {at}: the share's {fact:?} isn't in the workspace, and {}",
                    if listed {
                        "only a settled conflict lists it, kept as here, with no clash"
                    } else {
                        "the conflict doesn't list it"
                    }
                ));
            }
        }
    }
    model.broken.extend(broken);
}

/// Takes `ids` out of every workflow change in each database `env` holds
/// of the workspace `gid`, as a build before schema 15 wrote them.
fn strip_ids(env: &Env, gid: &str) {
    for database in orderings::databases_with(env, gid) {
        rusqlite::Connection::open(&database)
            .unwrap()
            .execute(
                "UPDATE workflow_changes SET change = json_remove(change, '$.ids')
                  WHERE json_extract(change, '$.ids') IS NOT NULL",
                [],
            )
            .unwrap();
    }
}

/// Makes each of `env`'s databases holding the workspace `gid`, their
/// workflow history already without `ids`, a schema 14 one, so the next
/// command that opens it migrates it to schema 15 as an upgrade from a
/// build at 14 does. Schema 15 changes no table, so the two differ only in
/// those `ids` and the version.
fn at_schema_14(env: &Env, gid: &str) {
    for database in orderings::databases_with(env, gid) {
        let conn = rusqlite::Connection::open(&database).unwrap();
        assert_eq!(
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            15
        );
        conn.pragma_update(None, "user_version", 14).unwrap();
    }
}

/// Moves every machine to a new service, then back to s2.
fn move_away_and_back(machines: &OnS1, s2: &SyncService) {
    let s3 = SyncService::start();
    for (service, suffix) in [(&s3, "3"), (s2, "4")] {
        for (env, name) in [
            (&machines.mac, "mac"),
            (&machines.pc, "pc"),
            (&machines.bx, "box"),
        ] {
            move_to(env, service, &format!("{name}{suffix}"));
            env.ok(&["sync", "now"]);
        }
        machines.sync_all();
        machines.sync_all();
    }
}

/// Moves every machine to a new service, then back to s2, the mac and the
/// box first while the pc's share's conflict is open: the pc, which alone
/// can settle it, drops it on s1 before it moves, as the owner's "Settle
/// first" asks, and the mac and the box never get the drop. Each still
/// lists the conflict once back on s2, from the earlier service: open on
/// the mac, and on the box when it links `repo` (a read-only copy's
/// conflict goes with the copy), and settled on the pc.
fn move_holding_it_open(
    machines: &OnS1,
    model: &RefCell<Model>,
    s2: &SyncService,
    box_links: bool,
) {
    let s3 = SyncService::start();
    let first: Vec<(&Env, &str)> = if box_links {
        vec![(&machines.mac, "mac"), (&machines.bx, "box")]
    } else {
        vec![(&machines.mac, "mac")]
    };
    for (env, name) in &first {
        move_to(env, &s3, &format!("{name}3"));
        env.ok(&["sync", "now"]);
    }
    drop_it(machines, model);
    move_to(&machines.pc, &s3, "pc3");
    machines.pc.ok(&["sync", "now"]);
    if !box_links {
        move_to(&machines.bx, &s3, "box3");
        machines.bx.ok(&["sync", "now"]);
    }
    machines.sync_all();
    for (env, name) in [
        (&machines.mac, "mac"),
        (&machines.pc, "pc"),
        (&machines.bx, "box"),
    ] {
        move_to(env, s2, &format!("{name}4"));
        env.ok(&["sync", "now"]);
    }
    machines.sync_all();
    machines.sync_all();
    let earlier = |conflict: &Value| {
        conflict["code"] == "WORKSPACE_SHARED_FIRST" && conflict["earlier_service"] == true
    };
    for (env, name) in &first {
        let shown = data(env, &["sync", "show"]);
        let listed = shown["conflicts"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|conflict| earlier(conflict) && conflict["settled"].is_null());
        if !listed {
            model.borrow_mut().broken.push(format!(
                "3 back on s2: {name} doesn't list the share's open conflict from the earlier service: {shown}"
            ));
        }
    }
    let logged: i64 = rusqlite::Connection::open(machines.pc.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT count(*) FROM sync_conflicts
              WHERE code = 'WORKSPACE_SHARED_FIRST' AND seq < 0 AND settled_at IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    if logged == 0 {
        model.borrow_mut().broken.push(
            "3 back on s2: the pc doesn't log the share's conflict it dropped, from the earlier service"
                .to_owned(),
        );
    }
}

/// How many cases took each path, by which side's history holds no `ids`
/// (none, the share's, the workspace's, both's): no move; a move once the
/// conflict settled or was dropped; every machine moving holding it open;
/// the mac alone moving to a third service and back holding it open; the
/// move generator's random moves (round 14 of #268's review).
static PATHS: [[std::sync::atomic::AtomicU64; 5]; 4] =
    [const { [const { std::sync::atomic::AtomicU64::new(0) }; 5] }; 4];

/// Counts `case` as taking the path `path` of [`PATHS`].
fn took(case: &Case, path: usize) {
    let mode = match case.without_ids {
        None => 0,
        Some(WithoutIds::Share | WithoutIds::ShareAt14) => 1,
        Some(WithoutIds::Workspace | WithoutIds::WorkspaceAt14) => 2,
        Some(WithoutIds::Both) => 3,
    };
    PATHS[mode][path].fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// Moves the mac alone to a third service, where it writes, and back to s1
/// as a new machine, while the pc's conflict is open there and the pc and
/// the box write: the pc and the box take the mac's share as a
/// replacement, which keeps the conflict open (round 13 of #268's review,
/// H2).
fn move_alone_holding_it_open(machines: &OnS1, model: &RefCell<Model>, box_links: bool) {
    let s3 = SyncService::start();
    move_to(&machines.mac, &s3, "mac3");
    machines.mac.ok(&["sync", "now"]);
    run_write(
        model,
        &machines.mac,
        "s1",
        false,
        &Write::Log("The mac, alone on s3.".to_owned()),
    );
    machines.mac.ok(&["sync", "now"]);
    run_write(
        model,
        &machines.pc,
        "p1",
        false,
        &Write::Title(2, "The pc, while the mac is away.".to_owned()),
    );
    if box_links {
        run_write(
            model,
            &machines.bx,
            "b1",
            false,
            &Write::Log("The box, while the mac is away.".to_owned()),
        );
    }
    machines.pc.ok(&["sync", "now"]);
    machines.bx.ok(&["sync", "now"]);
    move_to(&machines.mac, &machines.s1, "mac5");
    machines.mac.ok(&["sync", "now"]);
    machines.sync_all();
    machines.sync_all();
}

/// A machine the move generator moves (round 14 of #268's review).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who {
    Mac,
    Pc,
    Box,
}

impl Who {
    const ALL: [Who; 3] = [Who::Mac, Who::Pc, Who::Box];

    fn name(self) -> &'static str {
        match self {
            Who::Mac => "mac",
            Who::Pc => "pc",
            Who::Box => "box",
        }
    }

    /// The session it writes in.
    fn session(self) -> &'static str {
        match self {
            Who::Mac => "s1",
            Who::Pc => "p1",
            Who::Box => "b1",
        }
    }

    fn env(self, machines: &OnS1) -> &Env {
        match self {
            Who::Mac => &machines.mac,
            Who::Pc => &machines.pc,
            Who::Box => &machines.bx,
        }
    }
}

/// A step of the move generator, which draws the machines' moves as the
/// model draws writes (round 14 of #268's review): any machine connects to
/// any of s1 to s4, leaves sync and comes back, writes, settles what it
/// can, or runs `sync now`, at any point, the others wherever they are.
/// No machine is removed from a service and added again (#275).
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    /// `who` connects to `to` (0 to 3: s1 to s4), leaving where it is: as
    /// a new machine there, or, with `again`, as the identity it last had
    /// there, when it had one there. Refused by the owner's "Settle
    /// first", it connects again where it was, and, with `settles`,
    /// settles each conflict it can there, then connects to `to`; without,
    /// it stays.
    Connect {
        who: Who,
        to: usize,
        again: bool,
        settles: bool,
    },
    /// `who` leaves sync, until it connects again.
    Leave(Who),
    /// `who` writes: the mac e1, the pc e2, and the box, linking `repo`, a
    /// log line.
    Write(Who, Write),
    /// `who` settles each conflict it can settle: a redo with `true`, else a
    /// drop.
    Settle(Who, bool),
    SyncNow(Who),
}

impl Move {
    /// A random run of moves.
    fn run_of(rng: &mut Rng, box_links: bool, text: &mut usize) -> Vec<Move> {
        (0..3 + rng.below(10))
            .map(|_| {
                let who = Who::ALL[rng.below(3)];
                match rng.below(100) {
                    0..30 => Move::Connect {
                        who,
                        to: rng.below(4),
                        again: rng.chance(40),
                        settles: rng.chance(60),
                    },
                    30..38 => Move::Leave(who),
                    38..68 => match who {
                        Who::Mac => Move::Write(who, Write::random(rng, 1, text)),
                        Who::Pc => Move::Write(who, Write::random(rng, 2, text)),
                        Who::Box if box_links => {
                            *text += 1;
                            Move::Write(who, Write::Log(format!("Line {text}")))
                        }
                        Who::Box => Move::SyncNow(who),
                    },
                    68..82 => Move::Settle(who, rng.chance(60)),
                    _ => Move::SyncNow(who),
                }
            })
            .collect()
    }
}

/// Where a machine is: the service it's connected to, if any; the one it
/// was on last; and the identity it last had on each.
#[derive(Clone, Debug, Default)]
struct Place {
    on: Option<usize>,
    last: usize,
    ids: [Option<String>; 4],
}

/// How many cases the move generator took through each pattern, linking
/// `repo` on the box and holding it in a copy.
static PATTERNS: std::sync::Mutex<BTreeMap<&'static str, [u64; 2]>> =
    std::sync::Mutex::new(BTreeMap::new());

/// The identity `env` is connected as, or was last.
fn this_machine(env: &Env) -> Option<String> {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .ok()?
        .query_row(
            "SELECT value FROM sync_state WHERE key = 'this_machine'",
            [],
            |row| row.get(0),
        )
        .ok()
}

/// Whether a conflict in the database `conn` holds `value`, as a JSON
/// string in an operation it holds; only an unsettled one with `open`.
fn held_in(conn: &rusqlite::Connection, value: &str, open: bool) -> bool {
    let sql = if open {
        "SELECT held_with FROM sync_conflicts WHERE held_with IS NOT NULL AND settled_at IS NULL"
    } else {
        "SELECT held_with FROM sync_conflicts WHERE held_with IS NOT NULL"
    };
    let mut stmt = conn.prepare(sql).unwrap();
    let quoted = serde_json::to_string(value).unwrap();
    stmt.query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .any(|held| {
            serde_json::from_str::<Vec<Value>>(&held)
                .unwrap_or_default()
                .iter()
                .any(|op| {
                    op["envelope"]
                        .as_str()
                        .is_some_and(|text| text.contains(&quoted))
                })
        })
}

/// The lines and values the conflict `id` holds in `env`'s database that
/// `env` doesn't hold: what a drop of it lets go.
fn let_go_by(env: &Env, model: &Model, id: &str) -> Vec<String> {
    let Some(number) = id.strip_prefix("sc").and_then(|n| n.parse::<i64>().ok()) else {
        return Vec::new();
    };
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let held: Option<String> = conn
        .query_row(
            "SELECT held_with FROM sync_conflicts WHERE number = ?1",
            [number],
            |row| row.get(0),
        )
        .ok()
        .flatten();
    let Some(held) = held else {
        return Vec::new();
    };
    let ops: Vec<Value> = serde_json::from_str(&held).unwrap_or_default();
    let holds = |value: &str| {
        let quoted = serde_json::to_string(value).unwrap();
        ops.iter().any(|op| {
            op["envelope"]
                .as_str()
                .is_some_and(|text| text.contains(&quoted))
        })
    };
    let here = State::of(env);
    let mut found = Vec::new();
    for line in &model.lines {
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM log_lines WHERE text = ?1",
                [line],
                |row| row.get(0),
            )
            .unwrap();
        if count == 0 && holds(line) {
            found.push(line.clone());
        }
    }
    for ((entry, field), value) in &model.fields {
        let held = here.entries.get(entry).map(|row| {
            if *field == "title" {
                &row.title
            } else {
                &row.body
            }
        });
        if held != Some(value) && holds(value) {
            found.push(value.clone());
        }
    }
    found
}

/// Runs a case's moves, checking the invariants at each closing step: once
/// a connect or a settle leaves every machine on one service.
struct Mover<'a> {
    machines: &'a OnS1,
    model: &'a RefCell<Model>,
    s2: &'a SyncService,
    s3: std::cell::OnceCell<SyncService>,
    s4: std::cell::OnceCell<SyncService>,
    places: [Place; 3],
    /// The patterns the case took, for [`PATTERNS`].
    seen: BTreeSet<&'static str>,
    named: usize,
}

impl<'a> Mover<'a> {
    /// Every machine on s1, as the model leaves them.
    fn new(machines: &'a OnS1, model: &'a RefCell<Model>, s2: &'a SyncService) -> Mover<'a> {
        let place = |env: &Env| {
            let mut place = Place {
                on: Some(0),
                ..Place::default()
            };
            place.ids[0] = this_machine(env);
            place
        };
        Mover {
            machines,
            model,
            s2,
            s3: std::cell::OnceCell::new(),
            s4: std::cell::OnceCell::new(),
            places: [
                place(&machines.mac),
                place(&machines.pc),
                place(&machines.bx),
            ],
            seen: BTreeSet::new(),
            named: 0,
        }
    }

    fn service(&self, at: usize) -> &SyncService {
        match at {
            0 => &self.machines.s1,
            1 => self.s2,
            2 => self.s3.get_or_init(SyncService::start),
            _ => self.s4.get_or_init(SyncService::start),
        }
    }

    /// The service every machine is connected to, when they're all on one.
    fn together(&self) -> Option<usize> {
        let first = self.places[0].on?;
        self.places
            .iter()
            .all(|place| place.on == Some(first))
            .then_some(first)
    }

    fn note(&mut self, pattern: &'static str) {
        self.seen.insert(pattern);
    }

    /// Runs `args` on `who`, checking invariant 4; its envelope.
    fn run(&self, who: Who, args: &[&str]) -> Value {
        let outcome = envelope(who.env(self.machines), args);
        if std::env::var("ORCNOTES_LATER_VERBOSE").is_ok() {
            eprintln!(
                "{} {args:?}: {}",
                who.name(),
                if outcome["ok"] == true {
                    "ok".to_owned()
                } else {
                    outcome["error"].to_string()
                }
            );
        }
        self.model
            .borrow_mut()
            .check_outcome(&format!("the {}'s {args:?}", who.name()), &outcome);
        outcome
    }

    /// `sync now` on `who`, when it's connected.
    fn sync(&self, who: Who) {
        if self.places[who as usize].on.is_some() {
            let outcome = self.run(who, &["sync", "now"]);
            if outcome["ok"] != true {
                self.model.borrow_mut().broken.push(format!(
                    "4: the {}'s sync now failed: {outcome}",
                    who.name()
                ));
            }
        }
    }

    /// Two rounds of `sync now` on every connected machine, twice.
    fn sync_all(&self) {
        for _ in 0..4 {
            for who in Who::ALL {
                self.sync(who);
            }
        }
    }

    /// A token for `who` on `to`: for the identity it last had there with
    /// `again`, when it had one, else for a new machine. The identity too.
    fn token(&mut self, who: Who, to: usize, again: bool) -> (String, String) {
        if again && let Some(uid) = self.places[who as usize].ids[to].clone() {
            let token = self.service(to).new_token(&uid);
            return (uid, token);
        }
        self.named += 1;
        let name = format!("{}{}-{}", who.name(), to + 1, self.named);
        self.service(to).add_machine(&name)
    }

    /// Connects `who`, out of sync, to `to` with `token`; its envelope.
    fn connect_with(&self, who: Who, to: usize, token: &str) -> Value {
        let url = self.service(to).url();
        self.run(
            who,
            &[
                "sync",
                "connect",
                &url,
                "--token",
                token,
                "--share-workspaces",
            ],
        )
    }

    /// `who` leaves sync, when it's connected.
    fn leave(&mut self, who: Who) {
        if self.places[who as usize].on.take().is_some() {
            self.run(who, &["sync", "disconnect", "--reason", "Model."]);
        }
    }

    /// Connects `who` again as the identity it last had on the service it
    /// was last on, as "Settle first" asks.
    fn back(&mut self, who: Who) -> bool {
        let last = self.places[who as usize].last;
        let (_, token) = self.token(who, last, true);
        let outcome = self.connect_with(who, last, &token);
        if outcome["ok"] != true {
            self.model.borrow_mut().broken.push(format!(
                "the {} can't connect again to s{}, as \"Settle first\" asks: {outcome}",
                who.name(),
                last + 1
            ));
            return false;
        }
        self.places[who as usize].on = Some(last);
        self.sync(who);
        true
    }

    /// Whether `who` owns `repo` where it is: it names one of its own
    /// identities as the owning machine, or none, as a machine that shared
    /// it first on a service where no other machine links it yet does.
    fn owns(&self, who: Who) -> bool {
        let owner = owning_machine_of_repo(who.env(self.machines));
        owner.is_null()
            || self.places[who as usize]
                .ids
                .iter()
                .flatten()
                .chain((who == Who::Mac).then_some(&self.machines.mac_uid))
                .any(|id| owner == *id)
    }

    /// Connects `who` to `to`, as [`Move::Connect`] says.
    fn connect(&mut self, who: Who, to: usize, again: bool, settles: bool) {
        let index = who as usize;
        let from = self.places[index].on;
        let mut again = again;
        // The owning machine connecting afresh to the service it's on, or
        // paused on, names its new identity as the owner while the others
        // keep the old one: #275, the same as when the admin removes it and
        // adds it again. It resumes there instead.
        if !again && to == self.places[index].last && self.owns(who) {
            self.note(
                "an owning machine's new identity on its own service, resumed instead, for #275",
            );
            again = true;
        }
        let before = self.places[index].ids[to].is_some();
        let away = from.is_none();
        self.leave(who);
        let (uid, token) = self.token(who, to, again);
        let mut outcome = self.connect_with(who, to, &token);
        // "Settle first" refuses before the token is used; a linked
        // workspace's unsent writes refuse a connect that would drop them,
        // after (`SYNC_LINKED_UNSENT`). Either way it connects again where
        // it was, which sends what it holds.
        let code = outcome["error"]["code"].clone();
        if code == "SYNC_CONFLICT_PENDING" || code == "SYNC_LINKED_UNSENT" {
            let (refused, settling, staying) = if code == "SYNC_CONFLICT_PENDING" {
                (
                    "a connect refused by \"Settle first\"",
                    "a connect refused by \"Settle first\", the machine settling first",
                    "a connect refused by \"Settle first\", the machine staying",
                )
            } else {
                (
                    "a connect refused for unsent writes",
                    "a connect refused for unsent writes, the machine sending them first",
                    "a connect refused for unsent writes, the machine staying",
                )
            };
            self.note(refused);
            if !self.back(who) {
                return;
            }
            if !settles {
                self.note(staying);
                if away {
                    self.leave(who);
                }
                return;
            }
            self.note(settling);
            self.settle(who, true, true);
            self.sync(who);
            self.leave(who);
            let token = if code == "SYNC_LINKED_UNSENT" {
                self.service(to).new_token(&uid)
            } else {
                token
            };
            outcome = self.connect_with(who, to, &token);
        }
        if outcome["ok"] != true {
            self.model.borrow_mut().broken.push(format!(
                "the {}'s connect to s{} was refused: {outcome}",
                who.name(),
                to + 1
            ));
            if from.is_some() || outcome["error"]["code"] == "SYNC_CONFLICT_PENDING" {
                self.back(who);
            }
            return;
        }
        let place = &mut self.places[index];
        place.on = Some(to);
        place.last = to;
        place.ids[to] = Some(uid);
        self.sync(who);
        self.note(match (from == Some(to), before, again) {
            (true, _, true) => "a pause and resume on its service",
            (true, _, false) => "a new identity on its own service",
            (false, true, true) if away => "back after leaving sync, as the identity it had",
            (false, true, true) => "back on a former service as the identity it had",
            (false, true, false) => "back on a former service as a new machine",
            (false, false, _) if away => "to a new service after leaving sync",
            (false, false, _) => "to a new service",
        });
        if to >= 2 {
            self.note("s3 or s4");
        }
    }

    /// Settles each conflict `who` can settle: a redo with `redo`, else a
    /// drop; with `then_drop`, a drop of each a redo leaves open.
    fn settle(&mut self, who: Who, redo: bool, then_drop: bool) {
        if self.places[who as usize].on.is_none() {
            return;
        }
        self.sync(who);
        let shown = self.run(who, &["sync", "show"]);
        let ids: Vec<String> = shown["data"]["conflicts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|conflict| {
                conflict["copy"].is_null()
                    && conflict["commands"]
                        .as_array()
                        .is_some_and(|commands| !commands.is_empty())
            })
            .filter_map(|conflict| conflict["id"].as_str().map(str::to_owned))
            .collect();
        let apart = self.together().is_none();
        for id in ids {
            let mut open = true;
            if redo {
                let redone = self.run(
                    who,
                    &["sync", "settle", &id, "--redo", "--reason", "Model."],
                );
                self.note(if apart {
                    "a redo while another machine was away"
                } else {
                    "a redo with every machine on one service"
                });
                let shown = self.run(who, &["sync", "show", &id]);
                open = redone["ok"] != true || shown["data"]["conflict"]["settled"].is_null();
            }
            if open && (!redo || then_drop) {
                let held = let_go_by(who.env(self.machines), &self.model.borrow(), &id);
                let dropped = self.run(
                    who,
                    &["sync", "settle", &id, "--drop", "--reason", "Model."],
                );
                if dropped["ok"] == true {
                    self.model.borrow_mut().let_go.extend(held);
                } else {
                    self.model
                        .borrow_mut()
                        .broken
                        .push(format!("the {} can't drop {id}: {dropped}", who.name()));
                }
                self.note(if apart {
                    "a drop while another machine was away"
                } else {
                    "a drop with every machine on one service"
                });
            }
        }
        self.sync(who);
    }

    /// Runs `step`, the `at`th, and checks every invariant when it's a
    /// closing step.
    fn step(&mut self, at: usize, step: &Move) {
        if std::env::var("ORCNOTES_LATER_VERBOSE").is_ok() {
            eprintln!("MOVE {at}: {step:?}");
        }
        let closing = match step {
            Move::Connect {
                who,
                to,
                again,
                settles,
            } => {
                self.connect(*who, *to, *again, *settles);
                true
            }
            Move::Leave(who) => {
                if self.places[*who as usize].on.is_some() {
                    self.note("leaving sync");
                }
                self.leave(*who);
                false
            }
            Move::Write(who, write) => {
                let connected = self.places[*who as usize].on.is_some();
                // A workflow's deletion written out of sync lands after the
                // others' writes on a resume, which #271 can't replay yet.
                if !connected && matches!(write, Write::WorkflowDelete(_)) {
                    self.note("a workflow deletion out of sync skipped, for #271");
                    return;
                }
                self.note(match (connected, self.together()) {
                    (false, _) => "a write out of sync",
                    (true, None) => "a write while another machine was elsewhere",
                    (true, Some(_)) => "a write with every machine on one service",
                });
                // Each write is caught up before the next where its machine
                // is, so two machines never write at once there (#271).
                self.sync(*who);
                run_write(
                    self.model,
                    who.env(self.machines),
                    who.session(),
                    false,
                    write,
                );
                self.sync(*who);
                false
            }
            Move::Settle(who, redo) => {
                self.settle(*who, *redo, false);
                true
            }
            Move::SyncNow(who) => {
                if self.together().is_none() && self.places[*who as usize].on.is_some() {
                    self.note("a sync now while another machine was elsewhere");
                }
                self.sync(*who);
                false
            }
        };
        self.alone();
        if closing && let Some(on) = self.together() {
            self.sync_all();
            self.check(&format!("after move {at}, every machine on s{}", on + 1));
            if at > 0 {
                self.note("a closing step mid-run");
            }
        }
    }

    /// Notes a machine alone on a service, the others on another.
    fn alone(&mut self) {
        let on: Vec<Option<usize>> = self.places.iter().map(|place| place.on).collect();
        for at in 0..3 {
            let others: Vec<Option<usize>> = (0..3).filter(|i| *i != at).map(|i| on[i]).collect();
            if on[at].is_some()
                && others[0].is_some()
                && others[0] == others[1]
                && on[at] != others[0]
            {
                self.note("a machine alone on another service than the others'");
            }
        }
        if let Some(service) = self.together()
            && service != 0
        {
            self.note("every machine on another service than s1");
        }
    }

    /// Brings every machine to one service, settling first where it must,
    /// checks every invariant, then settles every conflict and checks them
    /// again.
    fn gather(&mut self) {
        let mut on = [0usize; 4];
        for place in &self.places {
            if let Some(at) = place.on {
                on[at] += 1;
            }
        }
        let to = (0..4).max_by_key(|at| (on[*at], 4 - at)).unwrap();
        for who in Who::ALL {
            if self.places[who as usize].on != Some(to) {
                let again = self.places[who as usize].ids[to].is_some();
                self.connect(who, to, again, true);
            }
        }
        if self.together().is_none() {
            self.model
                .borrow_mut()
                .broken
                .push(format!("the machines can't all connect to s{}", to + 1));
            return;
        }
        self.sync_all();
        self.check(&format!("gathered on s{}", to + 1));
        for who in Who::ALL {
            self.settle(who, true, true);
        }
        self.sync_all();
        self.check(&format!("settled on s{}", to + 1));
    }

    /// Checks, with every machine on one service: every database holds
    /// `repo` alike, its conflicts included (1); every machine names one
    /// owning machine (6); every line and value a write made is in the
    /// workspace, held in a conflict, or let go by a drop (3); and no
    /// command or conflict is a raw error (4).
    fn check(&self, at: &str) {
        let machines = self.machines;
        let gid = repo_gid(&machines.mac);
        let mut broken = Vec::new();
        for (name, env) in [
            ("mac", &machines.mac),
            ("pc", &machines.pc),
            ("box", &machines.bx),
        ] {
            if orderings::databases_with(env, &gid).is_empty() {
                broken.push(format!("1 {at}: the {name} holds no database of repo"));
            }
            for conflict in conflicts_listed_all(env) {
                let refusal = conflict.to_string().to_lowercase();
                if conflict["code"] == "STORAGE"
                    || conflict["code"] == "INTERNAL"
                    || refusal.contains("constraint failed")
                    || refusal.contains("database error")
                {
                    let mut text = conflict.to_string();
                    text.truncate(600);
                    broken.push(format!("4 {at}: the {name} raised a raw refusal: {text}"));
                }
            }
        }
        let differences = orderings::differences(machines);
        if !differences.is_empty() {
            broken.push(format!("1 {at}: {differences:?}"));
        }
        let owners: Vec<Value> = [&machines.mac, &machines.pc, &machines.bx]
            .into_iter()
            .map(owning_machine_of_repo)
            .collect();
        if owners.iter().any(|owner| *owner != owners[0]) {
            broken.push(format!(
                "6 {at}: the mac, the pc and the box name {owners:?} as repo's owning machine"
            ));
        }
        let model = self.model.borrow();
        for (name, env) in [
            ("mac", &machines.mac),
            ("pc", &machines.pc),
            ("box", &machines.bx),
        ] {
            for database in orderings::databases_with(env, &gid) {
                let conn = rusqlite::Connection::open(&database).unwrap();
                let place = format!(
                    "{name}:{}",
                    database.strip_prefix(&env.data).unwrap().display()
                );
                for line in &model.lines {
                    let count: i64 = conn
                        .query_row(
                            "SELECT count(*) FROM log_lines WHERE text = ?1",
                            [line],
                            |row| row.get(0),
                        )
                        .unwrap();
                    if count > 1 {
                        broken.push(format!(
                            "3 {at}: {place} holds the line {line:?} {count} times"
                        ));
                    } else if count == 0
                        && !model.let_go.contains(line)
                        && !held_in(&conn, line, true)
                    {
                        broken.push(format!(
                            "3 {at}: {place} lacks the line {line:?}, which no open conflict there holds and no drop let go"
                        ));
                    }
                }
                for ((entry, field), value) in &model.fields {
                    let held: Option<String> = conn
                        .query_row(
                            &format!(
                                "SELECT IFNULL(e.{field}, '') FROM entries e
                                   JOIN workspaces w ON w.id = e.workspace_id
                                  WHERE w.gid = ?1 AND e.number = ?2"
                            ),
                            rusqlite::params![gid, entry],
                            |row| row.get(0),
                        )
                        .ok();
                    if held.as_ref() != Some(value)
                        && !model.let_go.contains(value)
                        && !held_in(&conn, value, false)
                    {
                        broken.push(format!(
                            "3 {at}: {place} holds e{entry}'s {field} as {held:?}, not the last write's {value:?}, which no conflict there holds and no drop let go"
                        ));
                    }
                }
            }
        }
        drop(model);
        self.model.borrow_mut().broken.extend(broken);
    }
}

/// Runs `case`: what broke, empty when every invariant holds.
pub fn check(case: &Case) -> Vec<String> {
    run(case).broken
}

/// Runs `case`: the model, once every machine has settled it.
fn run(case: &Case) -> Model {
    let model = RefCell::new(Model {
        without_ids: case.without_ids.is_some(),
        ..Model::default()
    });
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (machines, s2, _shares) = after_s2_removes_the_mac(Removal {
            box_links: case.box_links,
            prepare: &|machines| {
                mac_creates_side(machines);
                machines.sync_all();
                pc_adds_e2(machines);
            },
            on_s2: &|machines, _| {
                let base = State::of(&machines.pc);
                model.borrow_mut().note(&base);
                model.borrow_mut().base = base;
                let first = Write::Log("The pc, on s2.".to_owned());
                for write in std::iter::once(&first).chain(&case.on_s2) {
                    run_write(&model, &machines.pc, "p1", true, write);
                }
                machines.pc.ok(&["sync", "now"]);
                model.borrow_mut().share_state = State::of(&machines.pc);
                if matches!(
                    case.without_ids,
                    Some(WithoutIds::Share | WithoutIds::ShareAt14 | WithoutIds::Both)
                ) {
                    strip_ids(&machines.pc, &repo_gid(&machines.pc));
                }
                if case.without_ids == Some(WithoutIds::ShareAt14) {
                    at_schema_14(&machines.pc, &repo_gid(&machines.pc));
                }
            },
            after_return: &|machines| {
                // Each write is caught up everywhere before the next, so two
                // machines never write at once, which #271 can't replay
                // yet.
                for (by, write) in &case.after_return {
                    match by {
                        By::Mac => run_write(&model, &machines.mac, "s1", false, write),
                        By::Pc => run_write(&model, &machines.pc, "p1", false, write),
                    };
                    machines.sync_all();
                }
                if matches!(
                    case.without_ids,
                    Some(WithoutIds::Workspace | WithoutIds::WorkspaceAt14 | WithoutIds::Both)
                ) {
                    let gid = repo_gid(&machines.mac);
                    for env in [&machines.mac, &machines.pc, &machines.bx] {
                        strip_ids(env, &gid);
                        if case.without_ids == Some(WithoutIds::WorkspaceAt14) {
                            at_schema_14(env, &gid);
                        }
                    }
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
        if !case.steps.is_empty() {
            took(case, 4);
            check_end(&machines, &mut model.borrow_mut(), "on s1");
            let mut mover = Mover::new(&machines, &model, &s2);
            for (at, step) in case.steps.iter().enumerate() {
                mover.step(at, step);
            }
            mover.gather();
            let mut patterns = PATTERNS.lock().unwrap();
            for pattern in &mover.seen {
                patterns.entry(pattern).or_default()[usize::from(!case.box_links)] += 1;
            }
            return;
        }
        // A case that keeps its conflict open moves before the closing
        // redo would settle it (round 12 of #268's review, L2).
        let open = case.moves
            && case.keeps_open
            && [&machines.mac, &machines.pc, &machines.bx]
                .iter()
                .all(|env| the_conflict(env, &machines.pc).is_some_and(|shown| is_open(&shown)));
        if open && case.alone {
            took(case, 3);
            check_end(&machines, &mut model.borrow_mut(), "on s1");
            move_alone_holding_it_open(&machines, &model, case.box_links);
            check_end(&machines, &mut model.borrow_mut(), "the mac back on s1");
            close(&machines, &model);
            check_end(
                &machines,
                &mut model.borrow_mut(),
                "closed, the mac back on s1",
            );
        } else if open {
            took(case, 2);
            check_end(&machines, &mut model.borrow_mut(), "on s1");
            move_holding_it_open(&machines, &model, &s2, case.box_links);
            check_end(&machines, &mut model.borrow_mut(), "back on s2");
        } else {
            close(&machines, &model);
            check_end(&machines, &mut model.borrow_mut(), "on s1");
            if case.moves {
                took(case, 1);
                // A machine holding a later share's open conflict can't
                // move to another service, so what still waits there is
                // dropped first, as a person would (seed 600730).
                drop_it(&machines, &model);
                move_away_and_back(&machines, &s2);
                check_end(&machines, &mut model.borrow_mut(), "back on s2");
            } else {
                took(case, 0);
            }
        }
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
    model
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
                        eprintln!("seed {seed} broke: {case:?}\n{broken:#?}");
                        failing.lock().unwrap().push((seed, case, broken));
                    }
                }
            });
        }
    });
    for (mode, paths) in [
        "every ID",
        "the share without IDs",
        "the workspace without IDs",
        "both without IDs",
    ]
    .iter()
    .zip(&PATHS)
    {
        let paths: Vec<u64> = paths
            .iter()
            .map(|path| path.load(std::sync::atomic::Ordering::SeqCst))
            .collect();
        eprintln!(
            "paths, {mode}: {} with no move, {} moved once the conflict settled or was dropped, {} moved holding it open, {} with the mac alone moving and back holding it open, {} with random moves",
            paths[0], paths[1], paths[2], paths[3], paths[4]
        );
    }
    for (pattern, counts) in PATTERNS.lock().unwrap().iter() {
        eprintln!(
            "moves: {} linking, {} holding a copy: {pattern}",
            counts[0], counts[1]
        );
    }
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

/// The cases rounds 9 and 10 of #268's review named, and those the model
/// found, shrunk to what broke an invariant; a guard says what it passes
/// before.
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

    fn add(name: &str, group: &str) -> Write {
        Write::StatusAdd(name.to_owned(), group.to_owned())
    }

    fn rename(from: &str, to: &str) -> Write {
        Write::StatusRename(from.to_owned(), to.to_owned())
    }

    fn delete_side() -> Write {
        Write::WorkflowDelete("side".to_owned())
    }

    /// R9-H1: a second redo judged "the workspace changed it" against the
    /// first share, so it wrote the share's title over a later one.
    mod given_the_pc_moves_e2_into_side_and_retitles_it_on_s2_and_the_mac_deletes_side {
        use super::*;

        #[test]
        fn when_the_pc_sets_the_title_back_between_two_redos_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![Write::ToSide(2), Write::Title(2, "Titled on s2".into())],
                after_return: vec![(By::Mac, delete_side())],
                then: vec![
                    Step::Redo,
                    Step::Write(By::Pc, Write::Title(2, "Write the tests".into())),
                    Step::Redo,
                ],
                ..Case::default()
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
                on_s2: vec![remove("waiting", "doing"), add("waiting", "waiting")],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }

        #[test]
        fn when_the_mac_moves_e1_into_the_old_waiting_and_the_box_links_then_every_invariant_holds()
        {
            settles(Case {
                box_links: true,
                on_s2: vec![
                    remove("waiting", "doing"),
                    add("waiting", "waiting"),
                    status(2, "waiting"),
                ],
                after_return: vec![(By::Mac, status(1, "waiting"))],
                then: vec![Step::Redo],
                ..Case::default()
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
                on_s2: vec![
                    add("review", "waiting"),
                    Write::TransitionAdd("todo".into(), "review".into()),
                    status(2, "review"),
                ],
                after_return: vec![(By::Mac, add("review", "waiting"))],
                then: vec![Step::Redo],
                ..Case::default()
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
                on_s2: vec![add("review", "waiting")],
                after_return: vec![(By::Pc, rename("needs-human", "review"))],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }
    }

    /// Seed 1042, by hand: the share renamed `doing` to a name the
    /// workspace gave another status since, a clash the redo keeps as here.
    /// Round 9's model passed it at d47c10b6; round 10's invariant 3 finds
    /// the redo settling with the rename lost and nothing listed (R10-M1).
    mod given_the_pc_renames_doing_to_review_on_s2_and_the_mac_renames_needs_human_to_review {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_and_the_box_links_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![rename("doing", "review")],
                then: vec![Step::Write(By::Mac, rename("needs-human", "review"))],
                ..Case::default()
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
                on_s2: vec![rename("waiting", "blocked"), add("waiting", "waiting")],
                then: vec![Step::Redo],
                ..Case::default()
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
                then: vec![Step::Write(By::Mac, delete_side())],
                ..Case::default()
            });
        }
    }

    /// Seed 5043, shrunk: the redo left e2 in `todo`, its move into the
    /// `side` the workspace deleted waiting, yet removed `todo`, refused
    /// with a raw foreign key error.
    mod given_the_pc_removes_todo_and_moves_e2_into_side_on_s2_and_deletes_side_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_and_the_box_links_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![remove("todo", "waiting"), Write::ToSide(2)],
                then: vec![Step::Write(By::Pc, delete_side())],
                ..Case::default()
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
                ..Case::default()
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
                on_s2: vec![delete_side(), Write::Title(2, "Title 3".into())],
                after_return: vec![(By::Pc, Write::ToSide(2))],
                ..Case::default()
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
                ..Case::default()
            });
        }
    }

    /// R9-M2: the redo followed one `move_to` of a chain, not all of it.
    mod given_the_pc_moves_e2_to_doing_on_s2_and_the_mac_removes_doing_then_waiting {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![status(2, "doing")],
                after_return: vec![
                    (By::Mac, remove("doing", "waiting")),
                    (By::Mac, remove("waiting", "todo")),
                ],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }
    }

    /// R10-M1, P1: the share renamed `waiting` to `parked`, then `doing` to
    /// `waiting`; the redo called the second a clash with the first's old
    /// name and lost it.
    mod given_the_pc_renames_waiting_to_parked_then_doing_to_waiting_on_s2 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![
                    status(2, "doing"),
                    rename("waiting", "parked"),
                    rename("doing", "waiting"),
                ],
                after_return: vec![(By::Mac, Write::Log("The mac, on s1.".into()))],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }
    }

    /// R10-M1, P2: the share removed `waiting`, then renamed `doing` to
    /// `waiting`; the redo called the rename a clash with the row it
    /// removes.
    mod given_the_pc_removes_waiting_then_renames_doing_to_waiting_on_s2 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![
                    status(2, "doing"),
                    remove("waiting", "todo"),
                    rename("doing", "waiting"),
                ],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }
    }

    /// R10-M2, P3: the share moved e2 to `doing`; the mac added `review`,
    /// removed `doing` into it, then `review` into `todo`; the redo left
    /// e2 waiting on a `doing` the workspace removed.
    mod given_the_pc_moves_e2_to_doing_on_s2_and_the_mac_removes_doing_into_review_then_review {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![status(2, "doing")],
                after_return: vec![
                    (By::Mac, add("review", "waiting")),
                    (By::Mac, remove("doing", "review")),
                    (By::Mac, remove("review", "todo")),
                ],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }
    }

    /// R10-M3, P5: the share removed `waiting`, added a new `waiting` in
    /// another group and moved e2 into it; the redo mapped it onto the
    /// workspace's old `waiting`, which the share removes, so the conflict
    /// never settled.
    mod given_the_pc_removes_waiting_and_adds_it_again_in_todo_on_s2 {
        use super::*;

        #[test]
        fn when_the_mac_moves_e1_out_of_waiting_between_two_redos_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![
                    remove("waiting", "doing"),
                    add("waiting", "todo"),
                    Write::TransitionAdd("todo".into(), "waiting".into()),
                    status(2, "waiting"),
                ],
                after_return: vec![
                    (By::Mac, status(1, "doing")),
                    (By::Mac, status(1, "waiting")),
                ],
                then: vec![
                    Step::Redo,
                    Step::Write(By::Mac, status(1, "doing")),
                    Step::Redo,
                ],
                ..Case::default()
            });
        }
    }

    /// R10-M4, P6: the share removed the transition `todo` to `doing`,
    /// added `waiting` to `done`, then renamed every status; the redo
    /// named the transitions by the statuses' new names, found neither,
    /// and settled with the removal lost and nothing listed.
    mod given_the_pc_changes_transitions_then_renames_their_statuses_on_s2 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![
                    Write::TransitionRemove("todo".into(), "doing".into()),
                    Write::TransitionAdd("waiting".into(), "done".into()),
                    rename("todo", "backlog"),
                    rename("doing", "active"),
                    rename("waiting", "paused"),
                    rename("done", "finished"),
                ],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }

        #[test]
        fn when_the_share_marks_a_transition_before_the_rename_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![
                    Write::TransitionSet("todo".into(), "doing".into(), true),
                    rename("todo", "backlog"),
                ],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }
    }

    /// R10-H1, P11: the pc retitled e2 on s2; back on s1 a redo took it and
    /// the pc retitled e2 again; once every machine moved back to s2, the
    /// catch-up there replayed the s2 title over the later one.
    mod given_the_pc_retitles_e2_on_s2_and_again_after_a_redo_on_s1 {
        use super::*;

        fn case(box_links: bool) -> Case {
            Case {
                box_links,
                on_s2: vec![Write::Title(2, "Pc S2 title".into())],
                after_return: vec![(By::Mac, Write::Log("The mac, on s1.".into()))],
                then: vec![
                    Step::Redo,
                    Step::Write(By::Pc, Write::Title(2, "Pc title after the redo".into())),
                ],
                moves: true,
                ..Case::default()
            }
        }

        #[test]
        fn when_every_machine_moves_back_to_s2_and_the_box_links_then_every_invariant_holds() {
            settles(case(true));
        }

        #[test]
        fn when_every_machine_moves_back_to_s2_and_the_box_holds_a_copy_then_every_invariant_holds()
        {
            settles(case(false));
        }
    }

    /// R10-M5, seed 31309, shrunk: the share renamed `todo` with e2 in it,
    /// a version of e2 that only names its status, and the redo counted it
    /// as the share moving e2.
    mod given_the_pc_rewrites_e2_renames_todo_and_moves_e2_into_side_on_s2 {
        use super::*;

        #[test]
        fn when_the_mac_deletes_side_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![
                    Write::Body(2, "Body 1".into()),
                    rename("todo", "blocked"),
                    Write::ToSide(2),
                ],
                after_return: vec![(By::Mac, delete_side())],
                ..Case::default()
            });
        }
    }

    /// R10-M5, seed 31067, shrunk: the workspace renamed `todo`, which
    /// wrote a version of e1, and a redo again wrote again.
    mod given_the_pc_moves_e2_to_doing_on_s2_and_the_mac_renames_todo_to_review {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_twice_and_the_box_links_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![status(2, "doing")],
                after_return: vec![(By::Mac, rename("todo", "review"))],
                then: vec![Step::Redo, Step::Redo],
                ..Case::default()
            });
        }
    }

    /// R10-M5, seed 52350, shrunk: the workspace removed `todo` into
    /// `waiting`, which moved e1 and e2, and the redo counted the move of
    /// e2 as a clash with the share's.
    mod given_the_pc_moves_e2_into_side_on_s2_and_the_mac_removes_todo {
        use super::*;

        #[test]
        fn when_the_pc_redoes_the_share_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![Write::ToSide(2)],
                after_return: vec![(By::Mac, remove("todo", "waiting"))],
                then: vec![Step::Redo],
                ..Case::default()
            });
        }
    }

    /// Seed 200114, shrunk: the workspace's deletion of `lane` names it
    /// only as `lane`, and the share holds it as `side`, so a redo made it
    /// again.
    mod given_the_pc_renames_side_to_lane_and_the_mac_deletes_lane_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                then: vec![
                    Step::Write(By::Pc, Write::WorkflowRename("side".into(), "lane".into())),
                    Step::Write(By::Mac, Write::WorkflowDelete("lane".into())),
                ],
                ..Case::default()
            });
        }
    }

    /// Seed 300184, shrunk: the share merged `doing` into `waiting`, and
    /// the redo took away, with `doing`, a transition from it the workspace
    /// added since.
    mod given_the_pc_merges_doing_into_waiting_on_s2_and_adds_a_transition_from_doing_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![Write::StatusMerge("doing".into(), "waiting".into())],
                after_return: vec![(By::Pc, Write::TransitionAdd("doing".into(), "todo".into()))],
                ..Case::default()
            });
        }
    }

    /// Seed 300197, shrunk: the share renamed `side` to `flow` and the
    /// workspace deleted `side`, and the redo made it again as `flow`.
    mod given_the_pc_renames_side_to_flow_on_s2_and_the_mac_deletes_side_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![Write::WorkflowRename("side".into(), "flow".into())],
                after_return: vec![(By::Mac, delete_side())],
                ..Case::default()
            });
        }
    }

    /// Seed 300294, shrunk: the share set `waiting` to need the human and
    /// the workspace renamed it `parked`, and the redo dropped the setting
    /// with nothing listed.
    mod given_the_pc_sets_waiting_to_need_the_human_on_s2_and_the_mac_renames_it_parked {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![Write::StatusNeedsHuman("waiting".into(), true)],
                after_return: vec![(By::Mac, rename("waiting", "parked"))],
                ..Case::default()
            });
        }
    }

    /// Seed 300376, shrunk: the share deleted `side` and the workspace
    /// renamed it `lane`, and the redo left its statuses and transition
    /// with nothing listed of their removal.
    mod given_the_pc_deletes_side_on_s2_and_the_mac_renames_it_lane_on_s1 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![delete_side()],
                then: vec![Step::Write(
                    By::Mac,
                    Write::WorkflowRename("side".into(), "lane".into()),
                )],
                ..Case::default()
            });
        }
    }

    /// Seed 500112, shrunk: a redo left the share's removal of `todo` into
    /// `doing` waiting on e1 and e2, which sat there since before the share,
    /// for good, since round 10's R10-M5 fix judged the removal's move of
    /// them as no move. At ff7f50cc, before that fix, it fails by R10-H1:
    /// back on s2, the removal applies again over the workspace.
    mod given_the_pc_removes_todo_into_doing_on_s2 {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_and_every_machine_moves_away_and_back_then_every_invariant_holds()
         {
            settles(Case {
                box_links: true,
                on_s2: vec![remove("todo", "doing")],
                moves: true,
                ..Case::default()
            });
        }
    }

    /// Seed 703691, shrunk, from round 11's runs on 4ba9d4e5: the share
    /// merged `doing` into `todo`, so `doing`'s transition to `needs-human`
    /// came back as a new row from `todo`, and the mac merged `needs-human`
    /// into `waiting`. The redo sent the share's new transition to
    /// `waiting`, where another of the share's new rows already went, and
    /// was refused with STORAGE.
    mod given_the_pc_merges_doing_into_todo_on_s2_and_the_mac_merges_needs_human_into_waiting {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                on_s2: vec![Write::StatusMerge("doing".into(), "todo".into())],
                then: vec![Step::Write(
                    By::Mac,
                    Write::StatusMerge("needs-human".into(), "waiting".into()),
                )],
                ..Case::default()
            });
        }
    }

    /// Seed 714571, shrunk, from round 11's runs on 58acd245: the share
    /// renamed `todo` to `parked` and `needs-human` to `todo`, and the mac
    /// renamed `doing` to `parked`. The share's first rename clashes, kept
    /// as here, so `todo` still holds its name, and the redo rightly lists
    /// the second as a clash kept as here too. The model counted a clash
    /// only where the workspace took the name itself, so it found the
    /// second rename listed with no clash: a gap of the model's, which it
    /// fails by at 58acd245. The product code is unchanged.
    mod given_the_pc_renames_todo_to_parked_and_needs_human_to_todo_on_s2_and_the_mac_renames_doing_to_parked {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![rename("todo", "parked"), rename("needs-human", "todo")],
                after_return: vec![(By::Mac, rename("doing", "parked"))],
                ..Case::default()
            });
        }
    }

    /// Seed 822700, shrunk, from round 11's review of b89cc1d7: the share
    /// removed `doing` into `todo` and renamed `todo` to `review`, and the
    /// mac moved e1 into `doing`. The redo's `left` named the transition
    /// the removal takes away by the names it held before the redo's
    /// renames, `todo to doing`, while `sync show` names it by the names
    /// it holds after them, `review to doing`.
    mod given_the_pc_removes_doing_into_todo_and_renames_todo_to_review_on_s2_and_the_mac_moves_e1_into_doing {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![remove("doing", "todo"), rename("todo", "review")],
                after_return: vec![(By::Mac, status(1, "doing"))],
                ..Case::default()
            });
        }

        /// The model's gap in round 11: a case that moved dropped its open
        /// conflict first, so none was checked across a move.
        #[test]
        fn when_the_mac_and_the_box_move_while_its_conflict_is_open_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![remove("doing", "todo"), rename("todo", "review")],
                after_return: vec![(By::Mac, status(1, "doing"))],
                moves: true,
                keeps_open: true,
                ..Case::default()
            });
        }
    }

    /// Seed 821270, shrunk, from round 11's review of b89cc1d7 (M3): the
    /// share deleted `side` and created `lane`, and the pc renamed `side`
    /// to `lane`. The redo kept `side`'s removal as a clash, so `side`
    /// still held `lane` here, and the share's `lane` waited on it for
    /// good: `sync show` listed only its `create` history row, and each
    /// redo wrote that row again.
    mod given_the_pc_deletes_side_and_creates_lane_on_s2_and_renames_side_to_lane {
        use super::*;

        #[test]
        fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
            settles(Case {
                box_links: true,
                on_s2: vec![delete_side(), Write::WorkflowCreate("lane".into())],
                after_return: vec![(By::Pc, Write::WorkflowRename("side".into(), "lane".into()))],
                ..Case::default()
            });
        }
    }

    /// What round 10's runs of seeds 600000 to 602499 found that it left
    /// open, each shrunk, settled in round 11. A history row named a status
    /// or workflow only by the name it held then, so a redo that matched
    /// rows by name missed a chain of renames, removals and names taken
    /// again; a workflow change now records the global IDs of the rows it
    /// touches (ADR 0030):
    ///
    /// - matched by ID: 600363, 600552, 600676 and 601670;
    /// - a removal's or merge's transitions by ID: 601104, 601534, and
    ///   602175 with a removal whose entries land nowhere here left;
    /// - an entry's workflow and status by the rows it names: 601171 and
    ///   601404;
    /// - a removal clashing only with a change of the row itself: 600607;
    /// - the model's own gaps: a workflow of the name a need names standing
    ///   here (601068), a workflow by the share's name for it (601621), a
    ///   rename listed as the history row a left removal holds (600214), and
    ///   a clash a settled conflict listed before a switch, from the earlier
    ///   service since (601268, 601339 and 602237). These six pass at
    ///   05630a10 too, judged by the model as it is now; the other ten fail
    ///   there.
    mod open {
        use super::*;

        /// Seed 600214, shrunk (C): the share renamed `side` to `flow` and deleted `flow`, and the mac moved e1 into `side`: the share's rename isn't listed.
        mod given_the_pc_renames_side_to_flow_and_deletes_flow_on_s2_and_the_mac_moves_e1_into_side {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![
                        Write::WorkflowRename("side".into(), "flow".into()),
                        Write::WorkflowDelete("flow".into()),
                    ],
                    after_return: vec![(By::Mac, Write::ToSide(1))],
                    ..Case::default()
                });
            }
        }

        /// Seed 600363, shrunk (A): the share renamed `doing` to `review` and merged `review` into `needs-human`: the merge isn't in the workspace or listed.
        mod given_the_pc_renames_doing_to_review_and_merges_review_into_needs_human_on_s2 {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    box_links: true,
                    on_s2: vec![
                        Write::StatusRename("doing".into(), "review".into()),
                        Write::StatusMerge("review".into(), "needs-human".into()),
                    ],
                    ..Case::default()
                });
            }
        }

        /// Seed 600552, shrunk (B): the share renamed `waiting` to `blocked` and the mac merged `waiting` into `needs-human`: the redo brings `waiting` back.
        mod given_the_pc_renames_waiting_to_blocked_on_s2_and_the_mac_merges_waiting_into_needs_human {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    box_links: true,
                    on_s2: vec![Write::StatusRename("waiting".into(), "blocked".into())],
                    after_return: vec![(
                        By::Mac,
                        Write::StatusMerge("waiting".into(), "needs-human".into()),
                    )],
                    ..Case::default()
                });
            }
        }

        /// Seed 600607, shrunk (B): the share merged `needs-human` into `doing` and the mac merged `waiting` into `needs-human`: the share's merge isn't listed.
        mod given_the_pc_merges_needs_human_into_doing_on_s2_and_the_mac_merges_waiting_into_needs_human {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::StatusMerge("needs-human".into(), "doing".into())],
                    after_return: vec![(
                        By::Mac,
                        Write::StatusMerge("waiting".into(), "needs-human".into()),
                    )],
                    ..Case::default()
                });
            }
        }

        /// Seed 600676, shrunk (B): the mac renamed `doing` to `review` and the pc then merged `review` into `todo` on s1: the redo brings `review` back.
        mod given_the_mac_renames_doing_to_review_and_the_pc_merges_review_into_todo_on_s1 {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    after_return: vec![(
                        By::Mac,
                        Write::StatusRename("doing".into(), "review".into()),
                    )],
                    then: vec![Step::Write(
                        By::Pc,
                        Write::StatusMerge("review".into(), "todo".into()),
                    )],
                    ..Case::default()
                });
            }
        }

        /// Seed 601068, shrunk (C): the share created `flow` and the mac renamed `side` to `flow`: the redo waits on `flow`, which a person can't make.
        mod given_the_pc_creates_flow_on_s2_and_the_mac_renames_side_to_flow {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::WorkflowCreate("flow".into())],
                    then: vec![Step::Write(
                        By::Mac,
                        Write::WorkflowRename("side".into(), "flow".into()),
                    )],
                    ..Case::default()
                });
            }
        }

        /// Seed 601104, shrunk (B): the share added a transition to `needs-human` and the mac removed `needs-human`: the share's transition isn't listed.
        mod given_the_pc_adds_a_transition_to_needs_human_on_s2_and_the_mac_removes_needs_human {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::TransitionAdd("any".into(), "needs-human".into())],
                    after_return: vec![(
                        By::Mac,
                        Write::StatusRemove("needs-human".into(), "waiting".into()),
                    )],
                    ..Case::default()
                });
            }
        }

        /// Seed 601171, shrunk (A): the share merged `todo` into `waiting` and renamed `waiting` to `todo`: the redo's removal of `todo` waits on e1 and e2 for good (seed 601236 shrinks to it too).
        mod given_the_pc_merges_todo_into_waiting_and_renames_waiting_to_todo_on_s2 {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    box_links: true,
                    on_s2: vec![
                        Write::StatusMerge("todo".into(), "waiting".into()),
                        Write::StatusRename("waiting".into(), "todo".into()),
                    ],
                    ..Case::default()
                });
            }
        }

        /// Seed 601268, shrunk (D): the share renamed `doing` to `parked` and the pc renamed `todo` to `parked` on s1: back on s2 the share's rename isn't listed.
        mod given_the_pc_renames_doing_to_parked_on_s2_and_todo_to_parked_on_s1 {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::StatusRename("doing".into(), "parked".into())],
                    after_return: vec![(
                        By::Pc,
                        Write::StatusRename("todo".into(), "parked".into()),
                    )],
                    moves: true,
                    ..Case::default()
                });
            }
        }

        /// Seed 601339, shrunk (D): the share renamed `todo` to `parked` and the mac added `parked`: back on s2 the share's rename isn't listed.
        mod given_the_pc_renames_todo_to_parked_on_s2_and_the_mac_adds_parked {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    box_links: true,
                    on_s2: vec![Write::StatusRename("todo".into(), "parked".into())],
                    then: vec![Step::Write(
                        By::Mac,
                        Write::StatusAdd("parked".into(), "done".into()),
                    )],
                    moves: true,
                    ..Case::default()
                });
            }
        }

        /// Seed 601404, shrunk (A): the share merged `todo` into `doing` and renamed `doing` to `todo`: the redo's removal of `todo` waits on e1 and e2 for good.
        mod given_the_pc_merges_todo_into_doing_and_renames_doing_to_todo_on_s2 {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![
                        Write::StatusMerge("todo".into(), "doing".into()),
                        Write::StatusRename("doing".into(), "todo".into()),
                    ],
                    ..Case::default()
                });
            }
        }

        /// Seed 601534, shrunk (B): the share removed `needs-human` and the pc merged `doing` into `todo` on s1: the redo takes away a transition the workspace's merge redirected.
        mod given_the_pc_removes_needs_human_on_s2_and_merges_doing_into_todo_on_s1 {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    box_links: true,
                    on_s2: vec![Write::StatusRemove("needs-human".into(), "waiting".into())],
                    after_return: vec![(By::Pc, Write::StatusMerge("doing".into(), "todo".into()))],
                    ..Case::default()
                });
            }
        }

        /// Seed 601621, shrunk (C): the share moved e2 into `side` and the mac renamed `side` to `flow` and deleted it: the share's move isn't listed.
        mod given_the_pc_moves_e2_into_side_on_s2_and_the_mac_renames_side_to_flow_and_deletes_it {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::ToSide(2)],
                    after_return: vec![
                        (By::Mac, Write::WorkflowRename("side".into(), "flow".into())),
                        (By::Mac, Write::WorkflowDelete("flow".into())),
                    ],
                    ..Case::default()
                });
            }
        }

        /// Seed 601670, shrunk (B): the share renamed `needs-human` to `review` and the mac removed `needs-human`: the redo brings it back.
        mod given_the_pc_renames_needs_human_to_review_on_s2_and_the_mac_removes_needs_human {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::StatusRename("needs-human".into(), "review".into())],
                    after_return: vec![(
                        By::Mac,
                        Write::StatusRemove("needs-human".into(), "doing".into()),
                    )],
                    ..Case::default()
                });
            }
        }

        /// Seed 602175, shrunk (B): the share merged `doing` into `needs-human` and the pc removed `needs-human` on s1: the transitions the share's merge redirected aren't listed.
        mod given_the_pc_merges_doing_into_needs_human_on_s2_and_removes_needs_human_on_s1 {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    box_links: true,
                    on_s2: vec![Write::StatusMerge("doing".into(), "needs-human".into())],
                    after_return: vec![(
                        By::Pc,
                        Write::StatusRemove("needs-human".into(), "doing".into()),
                    )],
                    ..Case::default()
                });
            }
        }

        /// Seed 602237, shrunk (C): the share renamed `side` to `lane` and the mac created `lane`: back on s2 the share's rename isn't listed.
        mod given_the_pc_renames_side_to_lane_on_s2_and_the_mac_creates_lane {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::WorkflowRename("side".into(), "lane".into())],
                    after_return: vec![(By::Mac, Write::WorkflowCreate("lane".into()))],
                    moves: true,
                    ..Case::default()
                });
            }
        }
    }

    /// Round 14 of #268's review, of 1b79ab9c.
    /// Round 14 of #268's review: the move generator's CI seeds, shrunk:
    /// moves alone, after the model's setup, where every machine moved to
    /// s2 and back to s1.
    mod moves {
        use super::*;

        fn connect(who: Who, to: usize, again: bool, settles: bool) -> Move {
            Move::Connect {
                who,
                to,
                again,
                settles,
            }
        }

        /// Seed 4: the pc moves to s4, settling first, the mac follows
        /// as a new machine, the pc moves on to s2, where it was before,
        /// and every machine gathers on s1. Each came back holding `repo`
        /// by a switch of its own, the pc's made on s2, the mac's on s4,
        /// and the pc never took the mac's share, which s1 numbered first:
        /// it named no owning machine of `repo`.
        #[test]
        fn given_the_pc_and_the_mac_on_s4_and_the_pc_back_on_s2_when_every_machine_gathers_on_s1_then_every_invariant_holds()
         {
            settles(Case {
                steps: vec![
                    connect(Who::Pc, 3, false, true),
                    connect(Who::Mac, 3, false, false),
                    connect(Who::Pc, 1, false, false),
                ],
                ..Case::default()
            });
        }

        /// Seed 8: with the box linking `repo`, the pc moves to s2 again,
        /// then to s4, where it shares `repo` first, and connects there
        /// again, and the mac follows to s4, where every machine gathers.
        /// The pc connected afresh as the machine owning `repo` there, which
        /// no other machine linked yet, so it named no owning machine, and
        /// the model didn't take it for the owner, which resumes instead
        /// (#275); the pc then named its new identity as the owner.
        #[test]
        fn given_the_pc_on_s2_and_then_twice_on_s4_when_the_mac_follows_to_s4_then_every_invariant_holds()
         {
            settles(Case {
                box_links: true,
                steps: vec![
                    connect(Who::Pc, 1, true, true),
                    connect(Who::Pc, 3, true, false),
                    connect(Who::Pc, 3, false, false),
                    connect(Who::Mac, 3, true, true),
                ],
                ..Case::default()
            });
        }

        /// Seed 11: the linking box moves alone to s2 and back to s1 as
        /// a new machine. It named the pc's session by another identity
        /// than the mac did.
        #[test]
        fn given_the_linking_box_alone_on_s2_when_it_returns_to_s1_as_a_new_machine_then_every_invariant_holds()
         {
            settles(Case {
                box_links: true,
                steps: vec![
                    connect(Who::Box, 1, true, true),
                    connect(Who::Box, 0, false, false),
                ],
                ..Case::default()
            });
        }

        // The classes of the move generator's first batch that #268 leaves
        // to #276, each shrunk, and the cases that stopped the model, each
        // as its seed drew it: each fails, kept as the record of #276.

        fn line(text: &str) -> Write {
            Write::Log(text.to_owned())
        }

        /// Seed 2000028: the copy box moves alone to s4 and back to s1,
        /// the workspace's history holding no IDs. The copy lacks workflow
        /// changes the mac holds.
        #[test]
        #[ignore = "#276: a copy that moves alone to s4 and back lacks the workflow changes of a history without IDs"]
        fn given_the_workspaces_history_holds_no_ids_when_the_copy_box_moves_alone_to_s4_and_back_then_every_invariant_holds()
         {
            settles(Case {
                without_ids: Some(WithoutIds::Workspace),
                steps: vec![connect(Who::Box, 3, true, false)],
                ..Case::default()
            });
        }

        /// Seed 2000133: the linking box moves to s2 as a new machine and
        /// on to s3, the mac goes back to s2, and the box writes a line.
        /// Every machine lacks that line once they gather.
        #[test]
        #[ignore = "#276: a line the linking box writes on s3 is lost when the machines gather"]
        fn given_the_linking_box_on_s2_and_then_on_s3_when_the_mac_goes_back_to_s2_and_the_box_writes_then_every_invariant_holds()
         {
            settles(Case {
                box_links: true,
                steps: vec![
                    connect(Who::Box, 1, false, true),
                    connect(Who::Box, 2, true, true),
                    connect(Who::Mac, 1, true, true),
                    Move::Write(Who::Box, line("Line 2")),
                ],
                ..Case::default()
            });
        }

        /// Seed 2000213: the mac moves to s3, the linking box to s4, and
        /// the mac follows the box to s4 as a new machine, where every
        /// machine gathers. The pc lacks the line it wrote on s2.
        #[test]
        #[ignore = "#276: the pc's line from s2 is lost when every machine gathers on s4"]
        fn given_the_mac_on_s3_and_the_box_on_s4_when_the_mac_follows_the_box_to_s4_then_every_invariant_holds()
         {
            settles(Case {
                box_links: true,
                steps: vec![
                    connect(Who::Mac, 2, false, false),
                    connect(Who::Box, 3, true, true),
                    connect(Who::Mac, 3, false, true),
                ],
                ..Case::default()
            });
        }

        /// Seed 2000226, shrunk: the copy box moves to s3, the mac to s4
        /// and on to s3, where every machine gathers. The pc and the box
        /// lack the line the pc wrote on s2.
        #[test]
        #[ignore = "#276: the pc's line from s2 is lost when the copy box and the mac gather on s3"]
        fn given_the_copy_box_on_s3_and_the_mac_on_s4_when_the_mac_follows_the_box_to_s3_then_every_invariant_holds()
         {
            settles(Case {
                steps: vec![
                    connect(Who::Box, 2, false, true),
                    connect(Who::Mac, 3, false, false),
                    connect(Who::Mac, 2, false, false),
                ],
                ..Case::default()
            });
        }

        /// Seed 2000263: the pc moves to s4 and back to s2 as a new
        /// machine, the mac to s3, and the pc follows it there. The
        /// machines name different owning machines and sessions.
        #[test]
        #[ignore = "#276: the machines name different owning machines and sessions after the pc goes back to s2 and on to s3"]
        fn given_the_pc_on_s4_and_back_on_s2_and_the_mac_on_s3_when_the_pc_follows_the_mac_to_s3_then_every_invariant_holds()
         {
            settles(Case {
                box_links: true,
                steps: vec![
                    connect(Who::Pc, 3, true, true),
                    connect(Who::Pc, 1, false, false),
                    connect(Who::Mac, 2, false, false),
                    connect(Who::Pc, 2, true, false),
                ],
                ..Case::default()
            });
        }

        /// Seed 2000301: after the pc's redo, the linking box writes a
        /// line, the mac moves to s4, the pc merges `doing` into `waiting`,
        /// moves to s4 and back to s2, and the mac removes a transition.
        /// The pc and the box lack the box's line.
        #[test]
        #[ignore = "#276: the box's line is lost when the pc moves to s4 and back to s2"]
        fn given_a_line_of_the_box_when_the_mac_and_the_pc_move_to_s4_and_the_pc_back_to_s2_then_every_invariant_holds()
         {
            settles(Case {
                box_links: true,
                then: vec![Step::Redo],
                steps: vec![
                    Move::Write(Who::Box, line("Line 2")),
                    connect(Who::Mac, 3, true, false),
                    Move::Write(
                        Who::Pc,
                        Write::StatusMerge("doing".to_owned(), "waiting".to_owned()),
                    ),
                    connect(Who::Pc, 3, true, false),
                    connect(Who::Pc, 1, true, false),
                    Move::Write(
                        Who::Mac,
                        Write::TransitionRemove("todo".to_owned(), "todo".to_owned()),
                    ),
                ],
                ..Case::default()
            });
        }

        /// Seed 2000928: the pc and the linking box move to s3, and the mac
        /// goes back to s2 as the identity it had there. The pc lacks the
        /// line it wrote on s2.
        #[test]
        #[ignore = "#276: the pc's line from s2 is lost when the mac goes back to s2 as the identity it had"]
        fn given_the_pc_and_the_box_on_s3_when_the_mac_goes_back_to_s2_then_every_invariant_holds()
        {
            settles(Case {
                box_links: true,
                steps: vec![
                    connect(Who::Pc, 2, true, true),
                    connect(Who::Box, 2, true, true),
                    connect(Who::Mac, 1, true, true),
                ],
                ..Case::default()
            });
        }

        /// Seed 2000725: the mac moves to s3, and the linking box to s4,
        /// back to s1 and to s4 again as a new machine. The machines name
        /// different owning machines.
        #[test]
        #[ignore = "#276: the machines name different owning machines after the box goes back to s4 as a new machine"]
        fn given_the_mac_on_s3_when_the_box_goes_to_s4_back_to_s1_and_to_s4_as_a_new_machine_then_every_invariant_holds()
         {
            settles(Case {
                box_links: true,
                steps: vec![
                    connect(Who::Mac, 2, false, true),
                    connect(Who::Box, 3, false, true),
                    connect(Who::Box, 0, true, true),
                    connect(Who::Box, 3, false, true),
                ],
                ..Case::default()
            });
        }

        /// Seed 2000226 as its seed draws it: a machine lists no
        /// workspace, so the model can't read which machine owns `repo`.
        #[test]
        #[ignore = "#276: a machine lists no workspace while the model reads repo's owning machine"]
        fn when_the_case_of_seed_2000226_settles_then_every_invariant_holds() {
            settles(Case::of(2000226));
        }

        /// Seed 2002571 as it draws with moves: back on s2, the mac took
        /// the pc's later share of the switch s2 numbered first, the mac's
        /// own, as one made apart, and named another owning machine than
        /// the pc and the copy box (round 15 of #268's review, M2).
        #[test]
        fn when_the_case_of_seed_2002571_moves_then_every_invariant_holds() {
            settles(Case::moving(2002571));
        }

        /// Seed 2002827 as it draws with moves: the mac named another
        /// owning machine than the pc and the copy box, as in seed
        /// 2002571.
        #[test]
        fn when_the_case_of_seed_2002827_moves_then_every_invariant_holds() {
            settles(Case::moving(2002827));
        }

        /// Seed 2001815 as it draws with moves: the box's copy took the
        /// pc's share s2 numbered first, then let the mac's later share,
        /// made apart on s4 where only the mac linked `repo`, replace it,
        /// so it lacked the pc's rename (round 15 of #268's review, M2).
        #[test]
        fn when_the_case_of_seed_2001815_moves_then_every_invariant_holds() {
            settles(Case::moving(2001815));
        }

        /// Seed 2003521 as it draws with moves: the box, back on s4 as
        /// the identity it had, shares `repo` naming no switch, and the
        /// mac, its own share due on s1, took that share as one made
        /// apart, naming the box as the owning machine while the pc and
        /// the box named the mac (round 15 of #268's review, L).
        #[test]
        fn when_the_case_of_seed_2003521_moves_then_every_invariant_holds() {
            settles(Case::moving(2003521));
        }

        /// Seed 2005277 as it draws with moves: the pc, waiting on s2 for
        /// the mac's share, recorded its own as a later share and moved
        /// back to s1 before its catch-up reached it, so only the mac raised
        /// its conflict and the pc's line from s1 was left on the mac alone
        /// (round 16 prep of #268's review).
        #[test]
        fn when_the_case_of_seed_2005277_moves_then_every_invariant_holds() {
            settles(Case::moving(2005277));
        }

        /// Seed 2002005 as it draws with moves.
        #[test]
        #[ignore = "#276: the pc's line from s2 is lost when every machine gathers on s2"]
        fn when_the_case_of_seed_2002005_moves_then_every_invariant_holds() {
            settles(Case::moving(2002005));
        }

        /// Seed 2002676 as it draws with moves.
        #[test]
        #[ignore = "#276: an entry's body is lost when the machines gather on s3"]
        fn when_the_case_of_seed_2002676_moves_then_every_invariant_holds() {
            settles(Case::moving(2002676));
        }

        /// Seed 2001678 as it draws with moves.
        #[test]
        #[ignore = "#276: two lines are lost when the machines gather on s1"]
        fn when_the_case_of_seed_2001678_moves_then_every_invariant_holds() {
            settles(Case::moving(2001678));
        }

        /// Seed 2001998 as it draws with moves.
        #[test]
        #[ignore = "#276: a line is lost when the machines gather on s1"]
        fn when_the_case_of_seed_2001998_moves_then_every_invariant_holds() {
            settles(Case::moving(2001998));
        }

        /// Seed 2002754 as it draws with moves.
        #[test]
        #[ignore = "#276: a line is lost when the machines gather on s2"]
        fn when_the_case_of_seed_2002754_moves_then_every_invariant_holds() {
            settles(Case::moving(2002754));
        }

        /// Seed 2000405, shrunk: the copy box connects to s3 as a new
        /// machine twice. A machine then lists no workspace.
        #[test]
        #[ignore = "#276: a machine lists no workspace after the copy box connects to s3 afresh twice"]
        fn given_the_copy_box_on_s3_when_it_connects_there_afresh_again_then_every_invariant_holds()
        {
            settles(Case {
                steps: vec![
                    connect(Who::Box, 2, false, true),
                    connect(Who::Box, 2, false, true),
                ],
                ..Case::default()
            });
        }

        /// Seed 2000953, shrunk: the copy box moves to s4 and connects
        /// there afresh. A machine then lists no workspace.
        #[test]
        #[ignore = "#276: a machine lists no workspace after the copy box connects to s4 afresh"]
        fn given_the_copy_box_on_s4_when_it_connects_there_afresh_then_every_invariant_holds() {
            settles(Case {
                steps: vec![
                    connect(Who::Box, 3, true, true),
                    connect(Who::Box, 3, false, true),
                ],
                ..Case::default()
            });
        }
    }

    mod round_14 {
        use super::*;

        /// Seed 981825, a false positive of the model: the share moves
        /// `todo` into `doing` and removes `doing` into `todo`, and the pc
        /// removes `doing` into `needs-human` back on s1. The redo leaves e1
        /// and e2 in `todo`, the share's own result, where the model looked
        /// for `needs-human`, following the share's move through the
        /// workspace's removal.
        mod seed_981825 {
            use super::*;

            #[test]
            fn when_the_case_of_the_seed_shrunk_settles_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![
                        Write::MoveEntries("todo".into(), "doing".into()),
                        Write::TransitionRemove("dropped".into(), "done".into()),
                        Write::StatusAdd("waiting".into(), "in_progress".into()),
                        remove("doing", "todo"),
                    ],
                    after_return: vec![(
                        By::Mac,
                        Write::TransitionSet("done".into(), "needs-human".into(), true),
                    )],
                    then: vec![Step::Write(By::Pc, remove("doing", "needs-human"))],
                    ..Case::default()
                });
            }

            #[test]
            fn when_only_the_moves_and_the_removals_settle_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![
                        Write::MoveEntries("todo".into(), "doing".into()),
                        remove("doing", "todo"),
                    ],
                    then: vec![Step::Write(By::Pc, remove("doing", "needs-human"))],
                    ..Case::default()
                });
            }
        }
    }

    /// Round 13 of #268's review, of 384534ae, with every ID recorded.
    mod round_13 {
        use super::*;

        fn mark(from: &str, to: &str, requires: bool) -> Write {
            Write::TransitionSet(from.to_owned(), to.to_owned(), requires)
        }

        fn merge(name: &str, into: &str) -> Write {
            Write::StatusMerge(name.to_owned(), into.to_owned())
        }

        /// H1: a merge into a status counted as changing every marked
        /// transition from or to it, so the share's change of one it never
        /// folded was a clash the workspace never made.
        mod given_the_pc_changes_a_marked_transition_on_s2_and_the_mac_merges_another_status_into_its_end {
            use super::*;

            #[test]
            fn when_the_pc_unmarks_done_to_doing_and_the_mac_merges_waiting_into_doing_then_every_invariant_holds()
             {
                settles(Case {
                    on_s2: vec![mark("done", "doing", false)],
                    after_return: vec![(By::Mac, merge("waiting", "doing"))],
                    then: vec![Step::Redo],
                    ..Case::default()
                });
            }

            #[test]
            fn when_the_pc_removes_done_to_doing_and_the_mac_merges_waiting_into_doing_then_every_invariant_holds()
             {
                settles(Case {
                    on_s2: vec![Write::TransitionRemove("done".into(), "doing".into())],
                    after_return: vec![(By::Mac, merge("waiting", "doing"))],
                    then: vec![Step::Redo],
                    ..Case::default()
                });
            }

            #[test]
            fn when_the_pc_unmarks_dropped_to_todo_and_the_mac_merges_needs_human_into_todo_then_every_invariant_holds()
             {
                settles(Case {
                    on_s2: vec![mark("dropped", "todo", false)],
                    after_return: vec![(By::Mac, merge("needs-human", "todo"))],
                    then: vec![Step::Redo],
                    ..Case::default()
                });
            }

            /// A guard: the workspace renames `waiting`, which touches no
            /// mark.
            #[test]
            fn when_the_pc_unmarks_done_to_doing_and_the_mac_renames_waiting_then_every_invariant_holds()
             {
                settles(Case {
                    on_s2: vec![mark("done", "doing", false)],
                    after_return: vec![(By::Mac, rename("waiting", "parked"))],
                    then: vec![Step::Redo],
                    ..Case::default()
                });
            }
        }

        /// Seed 761564 and its siblings, of af0c5c38: an unsure removal
        /// leaves a name taken that a row the share adds needs.
        mod seed_761564 {
            use super::*;

            /// Seed 761564, shrunk: the deletion holds no ID, so the workspace
            /// keeps `side`, and the share's new `side` stood for it by name,
            /// neither added nor listed.
            mod given_the_pc_deletes_side_and_creates_side_again_on_s2 {
                use super::*;

                fn case() -> Case {
                    Case {
                        box_links: true,
                        on_s2: vec![delete_side(), Write::WorkflowCreate("side".into())],
                        ..Case::default()
                    }
                }

                #[test]
                fn when_the_shares_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Share),
                        ..case()
                    });
                }

                /// A guard: it passes before the fix too.
                #[test]
                fn when_the_workspaces_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Workspace),
                        ..case()
                    });
                }

                #[test]
                fn when_neither_sides_history_holds_any_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Both),
                        ..case()
                    });
                }
            }

            /// As seed 761564, with e2 moved into the share's new `side`.
            mod given_the_pc_deletes_side_creates_it_again_and_moves_e2_into_it_on_s2 {
                use super::*;

                fn case() -> Case {
                    Case {
                        box_links: true,
                        on_s2: vec![
                            delete_side(),
                            Write::WorkflowCreate("side".into()),
                            Write::ToSide(2),
                        ],
                        ..Case::default()
                    }
                }

                #[test]
                fn when_the_shares_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Share),
                        ..case()
                    });
                }

                /// A guard: it passes before the fix too.
                #[test]
                fn when_the_workspaces_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Workspace),
                        ..case()
                    });
                }

                #[test]
                fn when_neither_sides_history_holds_any_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Both),
                        ..case()
                    });
                }

                /// Round 14 of #268's review, L: `workflow create` made no
                /// status, so e2's move into `side` failed and the case
                /// never moved it.
                #[test]
                fn when_the_shares_history_holds_no_ids_then_the_share_moves_e2() {
                    let model = run(&Case {
                        without_ids: Some(WithoutIds::Share),
                        ..case()
                    });

                    assert!(
                        model
                            .share
                            .iter()
                            .any(|fact| matches!(fact, Fact::Moved { entry: 2, .. })),
                        "{:?}",
                        model.share
                    );
                }

                /// Round 14 of #268's review, M-B: e2's move named the
                /// share's new `side`, held back as unsure, so every redo
                /// left it waiting; a drop settles it.
                #[test]
                fn when_the_shares_history_holds_no_ids_and_the_pc_drops_it_then_every_invariant_holds()
                 {
                    settles(Case {
                        without_ids: Some(WithoutIds::Share),
                        then: vec![Step::Drop],
                        ..case()
                    });
                }
            }

            /// As seed 761564, redone twice.
            mod given_the_pc_deletes_side_and_creates_side_again_on_s2_redone_twice {
                use super::*;

                fn case() -> Case {
                    Case {
                        on_s2: vec![delete_side(), Write::WorkflowCreate("side".into())],
                        then: vec![Step::Redo, Step::Redo],
                        ..Case::default()
                    }
                }

                #[test]
                fn when_the_shares_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Share),
                        ..case()
                    });
                }

                /// A guard: it passes before the fix too.
                #[test]
                fn when_the_workspaces_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Workspace),
                        ..case()
                    });
                }

                #[test]
                fn when_neither_sides_history_holds_any_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Both),
                        ..case()
                    });
                }
            }

            /// As seed 761564, the share's new workflow taking `side` by a rename.
            mod given_the_pc_deletes_side_and_renames_a_new_lane_to_side_on_s2 {
                use super::*;

                fn case() -> Case {
                    Case {
                        on_s2: vec![
                            delete_side(),
                            Write::WorkflowCreate("lane".into()),
                            Write::WorkflowRename("lane".into(), "side".into()),
                        ],
                        ..Case::default()
                    }
                }

                #[test]
                fn when_the_shares_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Share),
                        ..case()
                    });
                }

                /// A guard: it passes before the fix too.
                #[test]
                fn when_the_workspaces_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Workspace),
                        ..case()
                    });
                }

                #[test]
                fn when_neither_sides_history_holds_any_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Both),
                        ..case()
                    });
                }
            }

            /// A sibling: the workspace's change of `waiting` holds no ID, so
            /// the share's removal of it is unsure and the workspace keeps it;
            /// the share's new `waiting` waited on that removal, never to come.
            mod given_the_pc_removes_waiting_and_adds_it_again_on_s2_and_the_mac_marks_waiting {
                use super::*;

                fn case() -> Case {
                    Case {
                        on_s2: vec![remove("waiting", "todo"), add("waiting", "waiting")],
                        after_return: vec![(
                            By::Mac,
                            Write::StatusNeedsHuman("waiting".into(), true),
                        )],
                        ..Case::default()
                    }
                }

                /// A guard: it passes before the fix too.
                #[test]
                fn when_the_shares_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Share),
                        ..case()
                    });
                }

                #[test]
                fn when_the_workspaces_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Workspace),
                        ..case()
                    });
                }

                /// A guard: it passes before the fix too.
                #[test]
                fn when_neither_sides_history_holds_any_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Both),
                        ..case()
                    });
                }
            }

            /// A sibling: as the last, of a transition.
            mod given_the_pc_removes_todo_to_doing_and_adds_it_again_on_s2_and_the_mac_marks_it {
                use super::*;

                fn case() -> Case {
                    Case {
                        on_s2: vec![
                            Write::TransitionRemove("todo".into(), "doing".into()),
                            Write::TransitionAdd("todo".into(), "doing".into()),
                        ],
                        after_return: vec![(By::Mac, mark("todo", "doing", true))],
                        ..Case::default()
                    }
                }

                /// A guard: it passes before the fix too.
                #[test]
                fn when_the_shares_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Share),
                        ..case()
                    });
                }

                #[test]
                fn when_the_workspaces_history_holds_no_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Workspace),
                        ..case()
                    });
                }

                /// A guard: it passes before the fix too.
                #[test]
                fn when_neither_sides_history_holds_any_ids_then_every_invariant_holds() {
                    settles(Case {
                        without_ids: Some(WithoutIds::Both),
                        ..case()
                    });
                }
            }

            /// Every ID: the share removed `waiting` and renamed
            /// `needs-human` to `waiting`, and the mac marked `waiting`. The
            /// redo keeps the removal as a clash, so `waiting` keeps its name
            /// and the rename is kept as here, a clash the model didn't count.
            mod given_the_pc_removes_waiting_and_renames_needs_human_to_waiting_on_s2_and_the_mac_marks_waiting {
                use super::*;

                #[test]
                fn when_the_case_closes_then_every_invariant_holds() {
                    settles(Case {
                        on_s2: vec![remove("waiting", "todo"), rename("needs-human", "waiting")],
                        after_return: vec![(
                            By::Mac,
                            Write::StatusNeedsHuman("waiting".into(), true),
                        )],
                        ..Case::default()
                    });
                }
            }
        }

        /// H2: the pc's share's conflict is open on s1, and the mac, which
        /// can't settle it, moves alone to s3 and back to s1 as a new
        /// machine. The pc and the box took its share as a replacement,
        /// which removed the open conflict, so nothing listed the share's
        /// writes.
        mod given_the_pcs_conflict_is_open_and_the_mac_moves_alone_to_s3_and_back {
            use super::*;

            fn case(box_links: bool) -> Case {
                Case {
                    box_links,
                    on_s2: vec![
                        Write::Log("A line of the pc on s2.".into()),
                        Write::Title(2, "A title of the pc on s2".into()),
                    ],
                    moves: true,
                    keeps_open: true,
                    alone: true,
                    ..Case::default()
                }
            }

            #[test]
            fn when_the_box_links_repo_and_the_case_closes_then_every_invariant_holds() {
                settles(case(true));
            }

            #[test]
            fn when_the_box_holds_a_copy_and_the_case_closes_then_every_invariant_holds() {
                settles(case(false));
            }
        }
    }

    /// Round 12 of #268's review, of 63efb891, with every ID recorded.
    mod round_12 {
        use super::*;

        /// Seed 742238, shrunk, the first cases to move holding the
        /// conflict open (L2): the share set e2's body, and the pc set it
        /// again on s1. The mac and the box moved to s3 holding the conflict
        /// open, then the pc dropped it, so back on s2 their catch-up applied
        /// the share's own operation over the pc's body.
        mod given_the_pc_sets_e2s_body_on_s2_and_again_on_s1 {
            use super::*;

            #[test]
            fn when_the_mac_and_the_box_move_holding_its_conflict_open_then_every_invariant_holds()
            {
                settles(Case {
                    on_s2: vec![Write::Body(2, "Body 1".into())],
                    after_return: vec![(By::Pc, Write::Body(2, "Body 4".into()))],
                    moves: true,
                    keeps_open: true,
                    ..Case::default()
                });
            }
        }

        /// Seed 740761, shrunk: both created `lane`, so the share's stood
        /// for the pc's, and the mac deleted it once the redo settled. The
        /// settled conflict listed the share's `lane` as lacked.
        mod given_both_create_lane_and_the_mac_deletes_it_once_the_redo_settles {
            use super::*;

            #[test]
            fn when_the_case_closes_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::WorkflowCreate("lane".into())],
                    after_return: vec![(By::Pc, Write::WorkflowCreate("lane".into()))],
                    then: vec![
                        Step::Redo,
                        Step::Write(By::Mac, Write::WorkflowDelete("lane".into())),
                    ],
                    ..Case::default()
                });
            }
        }

        /// Seed 901364, shrunk: the share marked `waiting` to `doing` as
        /// requiring a reason, then merged `waiting` into `needs-human`, so
        /// its `needs-human` to `doing` took the mark, which the redo left
        /// unmarked here and listed nowhere.
        mod given_the_pc_marks_waiting_to_doing_and_merges_waiting_into_needs_human_on_s2 {
            use super::*;

            #[test]
            fn when_the_pc_redoes_its_share_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![
                        Write::TransitionSet("waiting".into(), "doing".into(), true),
                        Write::StatusMerge("waiting".into(), "needs-human".into()),
                    ],
                    ..Case::default()
                });
            }
        }

        /// Seed 744579, shrunk: the share marked `needs-human` to `doing` as
        /// requiring a reason, and the mac merged `waiting` into `doing`,
        /// which folded no mark into it. The redo counted the merge as the
        /// workspace's change of that mark, a clash, and once settled listed
        /// the share's mark nowhere.
        mod given_the_pc_marks_needs_human_to_doing_on_s2_and_the_mac_merges_waiting_into_doing {
            use super::*;

            #[test]
            fn when_the_case_closes_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![Write::TransitionSet(
                        "needs-human".into(),
                        "doing".into(),
                        true,
                    )],
                    then: vec![Step::Write(
                        By::Mac,
                        Write::StatusMerge("waiting".into(), "doing".into()),
                    )],
                    ..Case::default()
                });
            }
        }

        /// Seed 748220, shrunk: the share renamed `waiting` to `blocked`, the
        /// pc added a `blocked` of its own, the redo kept the rename as a
        /// clash, and the mac then took the pc's `blocked` away.
        mod given_the_pc_renames_waiting_to_blocked_on_s2_and_adds_its_own_blocked_that_the_mac_takes_away_after_the_redo {
            use super::*;

            #[test]
            fn when_the_case_closes_then_every_invariant_holds() {
                settles(Case {
                    on_s2: vec![rename("waiting", "blocked")],
                    after_return: vec![(By::Pc, Write::StatusAdd("blocked".into(), "todo".into()))],
                    then: vec![
                        Step::Redo,
                        Step::Write(By::Mac, remove("blocked", "waiting")),
                    ],
                    ..Case::default()
                });
            }
        }

        /// The share renamed `waiting` to `parked`, then removed or merged
        /// `parked`, and the mac marked `waiting` as needing the human. The
        /// redo keeps the removal as a clash, and listed the rename nowhere.
        mod given_the_pc_renames_waiting_to_parked_then_takes_it_away_on_s2_and_the_mac_marks_it {
            use super::*;

            fn case(away: Write) -> Case {
                Case {
                    box_links: true,
                    on_s2: vec![rename("waiting", "parked"), away],
                    after_return: vec![(By::Mac, Write::StatusNeedsHuman("waiting".into(), true))],
                    ..Case::default()
                }
            }

            #[test]
            fn when_the_share_removed_it_then_every_invariant_holds() {
                settles(case(remove("parked", "todo")));
            }

            #[test]
            fn when_the_share_merged_it_then_every_invariant_holds() {
                settles(case(Write::StatusMerge("parked".into(), "todo".into())));
            }
        }

        /// L1: the share deleted `side` and created `lane`, and the
        /// workspace renamed `side` to `lane`, so the share's `lane` stands
        /// for `side`. `sync show` judged that by name each time: with the
        /// conflict open, it listed each of the share's `lane` rows'
        /// `workflow_id` as a change to take, and once settled and `lane`
        /// renamed `flow`, the share's `lane` as lacked.
        mod given_the_pc_deletes_side_and_creates_lane_on_s2_and_side_is_renamed_lane {
            use super::*;

            /// The share's `lane` holds statuses and transitions, which the
            /// model's writes can't give it, and the mac moved e1 into
            /// `side`'s `open` first, so the redo leaves `open`'s removal
            /// waiting on e1 and the conflict open.
            #[test]
            fn when_the_mac_moved_e1_into_side_first_and_the_pc_redoes_its_share_then_sync_show_lists_no_workflow_id_change()
             {
                // Given
                let (machines, _s2, _shares) = after_s2_removes_the_mac(Removal {
                    box_links: true,
                    prepare: &|machines| {
                        mac_creates_side(machines);
                        machines.sync_all();
                        pc_adds_e2(machines);
                    },
                    on_s2: &|machines, _| {
                        for args in [
                            &["workflow", "delete", "side"][..],
                            &["workflow", "create", "lane"],
                            &["workflow", "status", "add", "lane", "ok", "--group", "done"],
                            &[
                                "workflow",
                                "transition",
                                "add",
                                "lane",
                                "--from",
                                "any",
                                "--to",
                                "ok",
                            ],
                            &["workflow", "status", "add", "lane", "qa", "--group", "todo"],
                            &[
                                "workflow",
                                "transition",
                                "add",
                                "lane",
                                "--from",
                                "qa",
                                "--to",
                                "ok",
                            ],
                        ] {
                            let mut all = vec!["--session", "p1"];
                            all.extend(args);
                            machines.pc.ok(&all);
                        }
                        machines.pc.ok(&["sync", "now"]);
                    },
                    after_return: &|machines| {
                        for args in [
                            &["entry", "workflow", "e1", "side", "--status", "open"][..],
                            &["workflow", "rename", "side", "lane"],
                        ] {
                            let mut all = vec!["--session", "s1"];
                            all.extend(args);
                            machines.mac.ok(&all);
                        }
                        machines.sync_all();
                    },
                    ..Removal::default()
                });
                let id = the_conflict(&machines.pc, &machines.pc).unwrap()["id"]
                    .as_str()
                    .unwrap()
                    .to_owned();

                // When
                machines
                    .pc
                    .ok(&["sync", "settle", &id, "--redo", "--reason", "Test."]);
                machines.sync_all();

                // Then
                let shown = the_conflict(&machines.pc, &machines.pc).unwrap();
                let workflow_ids: Vec<&Value> = items(&shown, "changed")
                    .filter(|change| change["field"] == "workflow_id")
                    .collect();
                assert!(workflow_ids.is_empty(), "{shown}");
            }

            #[test]
            fn when_the_mac_renames_lane_to_flow_once_it_settles_then_every_invariant_holds() {
                settles(Case {
                    box_links: true,
                    on_s2: vec![delete_side(), Write::WorkflowCreate("lane".into())],
                    after_return: vec![(
                        By::Pc,
                        Write::WorkflowRename("side".into(), "lane".into()),
                    )],
                    then: vec![
                        Step::Redo,
                        Step::Write(By::Mac, Write::WorkflowRename("lane".into(), "flow".into())),
                    ],
                    ..Case::default()
                });
            }
        }
    }

    /// Round 11: a share and a workspace on either side of schema 15. One
    /// side's workflow history holds no `ids`, as a build before schema 15
    /// writes it, or as its migration leaves a row it can't resolve, while
    /// the other's holds them: each history row is still the same row on
    /// both sides, and a row with no ID is matched by name, as before
    /// (ADR 0030).
    ///
    /// The two cases of a deleted workflow, whose creation both sides hold
    /// from before the switch, fail when a history row is held against the
    /// other side's with its `ids`. A rename then merge, and a transition to
    /// a status the workspace removed, fail at 05630a10, before round 11:
    /// only the IDs the other side records settle them. The rest are
    /// guards: each passes both ways.
    ///
    /// The review of round 11 (M2) added the two combinations where only
    /// names can judge, with and without moves, each failing at b89cc1d7:
    /// a share's rename then merge with no IDs, now left and listed, and a
    /// workspace's removal with no `transitions`, which no longer takes the
    /// share's new transition. Its schema 14 cases make a side's databases
    /// real schema 14 ones, so the CLI's own migration and backfill run.
    mod mixed_sides {
        use super::*;

        fn on(side: WithoutIds, case: Case) -> Case {
            Case {
                without_ids: Some(side),
                ..case
            }
        }

        fn moving(case: Case) -> Case {
            Case {
                moves: true,
                ..case
            }
        }

        /// The share set `waiting` to need the human and the workspace
        /// renamed it `parked` (seed 300294).
        fn setting_and_rename() -> Case {
            Case {
                on_s2: vec![Write::StatusNeedsHuman("waiting".into(), true)],
                after_return: vec![(By::Mac, rename("waiting", "parked"))],
                ..Case::default()
            }
        }

        /// The share changed transitions, then renamed every status they
        /// join.
        fn transitions_then_renames() -> Case {
            Case {
                on_s2: vec![
                    Write::TransitionRemove("todo".into(), "doing".into()),
                    Write::TransitionAdd("waiting".into(), "done".into()),
                    rename("todo", "backlog"),
                    rename("doing", "active"),
                    rename("waiting", "paused"),
                    rename("done", "finished"),
                ],
                then: vec![Step::Redo],
                ..Case::default()
            }
        }

        /// The share deleted `side` and the workspace renamed it `lane`
        /// (seed 300376).
        fn delete_and_rename() -> Case {
            Case {
                box_links: true,
                on_s2: vec![delete_side()],
                then: vec![Step::Write(
                    By::Mac,
                    Write::WorkflowRename("side".into(), "lane".into()),
                )],
                ..Case::default()
            }
        }

        /// The share removed `todo` into `doing`, and every machine moves
        /// away and back (seed 500112).
        fn removal_and_moves() -> Case {
            Case {
                box_links: true,
                on_s2: vec![remove("todo", "doing")],
                moves: true,
                ..Case::default()
            }
        }

        /// The share renamed `doing` to `review` and merged `review` into
        /// `needs-human` (seed 600363), which only IDs settle.
        fn rename_then_merge() -> Case {
            Case {
                box_links: true,
                on_s2: vec![
                    rename("doing", "review"),
                    Write::StatusMerge("review".into(), "needs-human".into()),
                ],
                ..Case::default()
            }
        }

        /// The share added a transition to `needs-human` and the workspace
        /// removed it (seed 601104), which only the IDs of the removal's
        /// transitions settle.
        fn transition_and_removal() -> Case {
            Case {
                on_s2: vec![Write::TransitionAdd("any".into(), "needs-human".into())],
                after_return: vec![(By::Mac, remove("needs-human", "waiting"))],
                ..Case::default()
            }
        }

        /// Round 12 of #268's review, M2-a: the share renamed `waiting` to
        /// `parked` and removed `parked` into `todo`, and the workspace
        /// marked `waiting` as needing the human. The share also moved e2
        /// into `side`, which the mac deleted, so the redo leaves e2's move
        /// and the conflict stays open, redone `redos` times before it's
        /// closed. A second redo judged the removal otherwise than the first.
        fn rename_then_removal(redos: usize) -> Case {
            Case {
                box_links: true,
                on_s2: vec![
                    Write::ToSide(2),
                    rename("waiting", "parked"),
                    remove("parked", "todo"),
                ],
                after_return: vec![
                    (By::Mac, delete_side()),
                    (By::Mac, Write::StatusNeedsHuman("waiting".into(), true)),
                ],
                then: vec![Step::Redo; redos],
                ..Case::default()
            }
        }

        /// M2-a's chain: the share renamed `doing` to `review` and `review`
        /// to `blocked`, marked `blocked` as needing the human and merged it
        /// into `todo`, and the workspace moved `doing` into `waiting`.
        fn renames_then_merge() -> Case {
            Case {
                on_s2: vec![
                    rename("doing", "review"),
                    rename("review", "blocked"),
                    Write::StatusNeedsHuman("blocked".into(), true),
                    Write::StatusMerge("blocked".into(), "todo".into()),
                ],
                after_return: vec![(
                    By::Mac,
                    Write::StatusGroup("doing".into(), "waiting".into()),
                )],
                ..Case::default()
            }
        }

        /// M2-b (a): the share removed `waiting` into `todo`, and the
        /// workspace renamed it `parked`.
        fn removal_of_a_renamed_status() -> Case {
            Case {
                on_s2: vec![remove("waiting", "todo")],
                after_return: vec![(By::Mac, rename("waiting", "parked"))],
                ..Case::default()
            }
        }

        /// M2-b (b): the share renamed `doing` to `blocked` and merged
        /// `blocked` into `todo`, and the workspace added a `blocked` of its
        /// own.
        fn merge_of_a_name_taken_here() -> Case {
            Case {
                on_s2: vec![
                    rename("doing", "blocked"),
                    Write::StatusMerge("blocked".into(), "todo".into()),
                ],
                after_return: vec![(By::Mac, add("blocked", "waiting"))],
                ..Case::default()
            }
        }

        /// M2-b (c): the workspace removed `waiting` into `doing`, and the
        /// share, before it, renamed `waiting` to `parked`, set its group,
        /// or added a transition from it. The redo added it back.
        fn removal_here_of(share: Write) -> Case {
            Case {
                on_s2: vec![share],
                after_return: vec![(By::Mac, remove("waiting", "doing"))],
                ..Case::default()
            }
        }

        mod given_the_shares_history_holds_no_ids {
            use super::*;

            #[test]
            fn when_the_share_set_a_status_the_workspace_renamed_then_every_invariant_holds() {
                settles(on(WithoutIds::Share, setting_and_rename()));
            }

            #[test]
            fn when_the_share_renamed_the_statuses_of_its_transitions_then_every_invariant_holds() {
                settles(on(WithoutIds::Share, transitions_then_renames()));
            }

            #[test]
            fn when_the_share_deleted_a_workflow_the_workspace_renamed_then_every_invariant_holds()
            {
                settles(on(WithoutIds::Share, delete_and_rename()));
            }

            #[test]
            fn when_the_share_removed_a_status_and_every_machine_moves_then_every_invariant_holds()
            {
                settles(on(WithoutIds::Share, removal_and_moves()));
            }

            #[test]
            fn when_the_workspace_removed_the_status_of_the_shares_transition_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Share, transition_and_removal()));
            }

            #[test]
            fn when_the_share_renamed_a_status_and_merged_it_then_every_invariant_holds() {
                settles(on(WithoutIds::Share, rename_then_merge()));
            }

            #[test]
            fn when_the_share_renamed_a_status_and_merged_it_and_every_machine_moves_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Share, moving(rename_then_merge())));
            }

            #[test]
            fn when_the_share_renamed_a_status_and_removed_it_and_the_pc_redoes_it_twice_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Share, rename_then_removal(2)));
            }

            #[test]
            fn when_the_share_renamed_a_status_and_removed_it_and_the_pc_redoes_it_three_times_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Share, rename_then_removal(3)));
            }

            #[test]
            fn when_the_share_renamed_a_status_twice_and_merged_it_then_every_invariant_holds() {
                settles(on(WithoutIds::Share, renames_then_merge()));
            }

            #[test]
            fn when_the_share_removed_a_status_the_workspace_renamed_then_every_invariant_holds() {
                settles(on(WithoutIds::Share, removal_of_a_renamed_status()));
            }

            #[test]
            fn when_the_share_merged_a_status_whose_name_the_workspace_took_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Share, merge_of_a_name_taken_here()));
            }

            /// A guard: the workspace's removal records the status's ID, which
            /// keeps the share's renamed status out, as before round 12.
            #[test]
            fn when_the_workspace_removed_a_status_the_share_renamed_then_every_invariant_holds() {
                settles(on(
                    WithoutIds::Share,
                    removal_here_of(rename("waiting", "parked")),
                ));
            }
        }

        mod given_the_share_is_a_schema_14_database {
            use super::*;

            #[test]
            fn when_the_share_renamed_a_status_and_merged_it_then_every_invariant_holds() {
                settles(on(WithoutIds::ShareAt14, rename_then_merge()));
            }

            /// A guard: the backfill resolves this case's IDs, which it
            /// held before round 11's fixes too.
            #[test]
            fn when_the_share_set_a_status_the_workspace_renamed_then_every_invariant_holds() {
                settles(on(WithoutIds::ShareAt14, setting_and_rename()));
            }
        }

        mod given_the_workspace_is_a_schema_14_database {
            use super::*;

            #[test]
            fn when_the_workspace_removed_the_status_of_the_shares_transition_then_every_invariant_holds()
             {
                settles(on(WithoutIds::WorkspaceAt14, transition_and_removal()));
            }

            /// A guard: a deleted workflow's rows keep no IDs, matched by
            /// name, which held before round 11's fixes too.
            #[test]
            fn when_the_share_deleted_a_workflow_the_workspace_renamed_then_every_invariant_holds()
            {
                settles(on(WithoutIds::WorkspaceAt14, delete_and_rename()));
            }
        }

        mod given_the_workspaces_history_holds_no_ids {
            use super::*;

            #[test]
            fn when_the_share_set_a_status_the_workspace_renamed_then_every_invariant_holds() {
                settles(on(WithoutIds::Workspace, setting_and_rename()));
            }

            #[test]
            fn when_the_share_renamed_the_statuses_of_its_transitions_then_every_invariant_holds() {
                settles(on(WithoutIds::Workspace, transitions_then_renames()));
            }

            #[test]
            fn when_the_share_deleted_a_workflow_the_workspace_renamed_then_every_invariant_holds()
            {
                settles(on(WithoutIds::Workspace, delete_and_rename()));
            }

            #[test]
            fn when_the_share_removed_a_status_and_every_machine_moves_then_every_invariant_holds()
            {
                settles(on(WithoutIds::Workspace, removal_and_moves()));
            }

            #[test]
            fn when_the_share_renamed_a_status_and_merged_it_then_every_invariant_holds() {
                settles(on(WithoutIds::Workspace, rename_then_merge()));
            }

            #[test]
            fn when_the_workspace_removed_the_status_of_the_shares_transition_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Workspace, transition_and_removal()));
            }

            #[test]
            fn when_the_workspace_removed_the_status_of_the_shares_transition_and_every_machine_moves_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Workspace, moving(transition_and_removal())));
            }
            /// A guard: the share's removal records the status's ID, which
            /// settles it, as before round 12.
            #[test]
            fn when_the_share_removed_a_status_the_workspace_renamed_then_every_invariant_holds() {
                settles(on(WithoutIds::Workspace, removal_of_a_renamed_status()));
            }

            /// A guard: the share's rename and merge record the status's ID,
            /// which settles them, as before round 12.
            #[test]
            fn when_the_share_merged_a_status_whose_name_the_workspace_took_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Workspace, merge_of_a_name_taken_here()));
            }

            #[test]
            fn when_the_workspace_removed_a_status_the_share_renamed_then_every_invariant_holds() {
                settles(on(
                    WithoutIds::Workspace,
                    removal_here_of(rename("waiting", "parked")),
                ));
            }

            /// A guard: the share's change keeps the name `waiting`, which the
            /// workspace's removal names, so this held before round 12 too.
            #[test]
            fn when_the_workspace_removed_a_status_the_share_set_the_group_of_then_every_invariant_holds()
             {
                settles(on(
                    WithoutIds::Workspace,
                    removal_here_of(Write::StatusGroup("waiting".into(), "todo".into())),
                ));
            }

            /// A guard: the share's change keeps the name `waiting`, which the
            /// workspace's removal names, so this held before round 12 too.
            #[test]
            fn when_the_workspace_removed_a_status_the_share_added_a_transition_from_then_every_invariant_holds()
             {
                settles(on(
                    WithoutIds::Workspace,
                    removal_here_of(Write::TransitionAdd("waiting".into(), "done".into())),
                ));
            }
        }

        /// Round 12 of #268's review, M2-b: neither side's history holds
        /// `ids`.
        mod given_neither_sides_history_holds_ids {
            use super::*;
            #[test]
            fn when_the_share_removed_a_status_the_workspace_renamed_then_every_invariant_holds() {
                settles(on(WithoutIds::Both, removal_of_a_renamed_status()));
            }

            #[test]
            fn when_the_share_merged_a_status_whose_name_the_workspace_took_then_every_invariant_holds()
             {
                settles(on(WithoutIds::Both, merge_of_a_name_taken_here()));
            }

            #[test]
            fn when_the_workspace_removed_a_status_the_share_renamed_then_every_invariant_holds() {
                settles(on(
                    WithoutIds::Both,
                    removal_here_of(rename("waiting", "parked")),
                ));
            }

            /// A guard: the share's change keeps the name `waiting`, which the
            /// workspace's removal names, so this held before round 12 too.
            #[test]
            fn when_the_workspace_removed_a_status_the_share_set_the_group_of_then_every_invariant_holds()
             {
                settles(on(
                    WithoutIds::Both,
                    removal_here_of(Write::StatusGroup("waiting".into(), "todo".into())),
                ));
            }

            /// A guard: the share's change keeps the name `waiting`, which the
            /// workspace's removal names, so this held before round 12 too.
            #[test]
            fn when_the_workspace_removed_a_status_the_share_added_a_transition_from_then_every_invariant_holds()
             {
                settles(on(
                    WithoutIds::Both,
                    removal_here_of(Write::TransitionAdd("waiting".into(), "done".into())),
                ));
            }
        }
    }
}
