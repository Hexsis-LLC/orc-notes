//! A later share of a switch of service: a machine's snapshot of a
//! workspace that the service numbered after another machine's share of
//! the same switch, which decided the workspace (sync-service FR-041). It
//! applies as nothing, as before, but what it holds beyond the workspace
//! here becomes an ordinary sync conflict, `sc<N>` after its place in the
//! service's order, which every machine that replays that order raises
//! alike and agents settle: `redo` merges what it holds into the
//! workspace, and `drop` lets it go (the owner's decisions of 2026-12-17,
//! rounds 4 and 5 of #268's review). A machine that waited for another
//! machine's share, and holds rows it lacks, records its own share then,
//! so it's a later share too, on a first move to a service as on a return
//! (the owner's decision of 2026-12-21).
//!
//! The share and the workspace are held against each other row by row,
//! each row named by its global ID, or, for a row with none, by what it
//! holds, its references named by the rows they name. What it holds beyond
//! the workspace is:
//!
//! - each row it holds that the workspace lacks;
//! - for an entry both hold that the share changed, as versions of it the
//!   workspace lacks show, each field the share changed since the newest
//!   version both hold, its checklist and links included: one the workspace
//!   didn't change since is the share's to take, and one both changed is a
//!   clash, which a redo leaves as the workspace holds it;
//! - a checkpoint or checkpoint item the share holds settled that the
//!   workspace holds unsettled, which settling records in no history row,
//!   and one both hold settled otherwise, a clash;
//! - the workspace's settings and name, each the share's to take when a
//!   setting or rename row of the share's, which the workspace lacks, names
//!   it, or a clash when one the share lacks names it too;
//! - any other row both hold that a history row of the share's, which the
//!   workspace lacks, names: the share's to take, or a clash when a history
//!   row the share lacks names it too.
//!
//! What an earlier later share of the same workspace holds while its
//! conflict is unsettled isn't the later one's too, so each row sits in one
//! conflict; a redo that would write a row naming one only that share holds,
//! a row it adds, a link or checklist item of an entry it merges, or a value
//! it takes, is refused until that share is settled, naming its conflict.
//! Once that one is settled, the later share judges those rows itself, so a
//! redo of a later share can bring back what a drop of an earlier one let go
//! (round 6 of #268's review, H-2). A row a redo can't write, because it
//! names a row neither the workspace nor the share brings, as a status the
//! workspace removed, is left, and the redo names it; its conflict stays
//! open on every machine while anything is left, `sync show` listing each
//! row with what it waits on, so no write ends up only in a held share
//! (round 7, H-C).
//!
//! A row that names one the workspace removed takes the row the removal
//! mapped it to: a status the workspace removed or merged names its
//! `move_to` or `into`, and a removed workflow, or a status with no mapping,
//! a row the workspace holds by the same name, in the same workflow (round
//! 8, H3). Only a row neither maps is left, and the settle says it can't
//! arrive by itself: re-creating it here by hand and redoing again, or a
//! drop, ends it. What a redo leaves is worked out from the share and the
//! workspace each time, never from what an earlier redo wrote, so a redo
//! writes the history rows that judge a value or a removal, the entry's
//! versions or the workflow's changes, only when it writes that value or
//! removal, and `sync show` and the next redo still see what was left
//! (round 8, H1).
//!
//! A workflow change names only the rows it touches: a status by its name
//! in the change, a transition by its from and to, a status's removal its
//! transitions too, a workflow's creation or rename only the workflow, and
//! its deletion, or a change this doesn't know, the whole workflow; a name
//! is looked up first among the rows of the side that made the change
//! (round 9 of #268's review, R9-L1 and R9-H2). A removable row is kept
//! out of the redo whenever a workflow change only the workspace holds
//! removed it, so a removal the workspace made doesn't come back (round 8,
//! H2). A machine a row names is compared
//! by its machine ID, followed through the identities that took over from
//! it, a session of the share's own machine, which its share holds without
//! one, by its writer's (round 7, L-B); a session's machine is taken only
//! when a `resumed` event the workspace lacks records the move, so a redo
//! never moves a session onto another identity, one the service lists as
//! another machine's or a stale one of this machine's (round 8, L5). What only this
//! machine keeps, the times a row was applied here, and the workspace's
//! counters aren't compared. An instruction's pending rows aren't either:
//! an acknowledgement deletes them, so one the workspace lacks may have been
//! acknowledged here since.
//!
//! Round 9 of #268's review, after a randomized model of the merge
//! (`crates/orcnotes/tests/another_service/later_share_model.rs`):
//!
//! - Whether the workspace changed an entry's field is judged from each
//!   version it holds that the share lacks against the version before it,
//!   not against the newest version both hold, so a redo again never writes
//!   the share's value over one the workspace wrote after an earlier redo
//!   (R9-H1). An entry's workflow and status are taken or left together.
//!   A redo again that changes nothing writes no version, and the versions
//!   are held against each other without their numbers.
//! - A workflow, status or transition the share adds whose name, or ends,
//!   the workspace holds under another row, once the redo's own renames are
//!   in, stands for that row: it isn't added, and each value of it that
//!   differs is a clash the redo keeps as here. When the share's copy of
//!   that row holds the name too, the row it adds is left, waiting on it. A
//!   rename the share made to a name another row here holds is a clash. A
//!   redo removes rows, then renames workflows and statuses, then adds
//!   rows, so no unique name refuses it (R9-H2).
//! - A status removal a redo leaves leaves its transitions with it, and
//!   the removal's history row waits with them (R9-M1). A status or
//!   workflow an entry the redo leaves in place still names isn't removed
//!   either.
//! - A status the workspace removed maps through every `move_to` of a
//!   chain of removals, a cycle stopping it (R9-M2).
//!
//! Round 10, after the model judged rows by their global IDs and moved
//! every machine to another service and back:
//!
//! - A redo, or a drop, logs each operation the share names
//!   ([`WorkspaceSnapshot::ops`]) as settled, so a catch-up on a service
//!   that numbered it passes it by ([`log_ops`], R10-H1).
//! - A rename the share made clashes only with the names rows hold once
//!   the redo's removals and renames are in; the redo renames through a
//!   temporary name, so a chain or swap goes through, and a rename it keeps
//!   as here holds back its history rows, so `sync show` keeps listing it
//!   (R10-M1).
//! - A status the workspace removed maps through each of its removals and
//!   merges since, by name and in order (R10-M2).
//! - A row the share adds never stands for a row whose removal the share
//!   holds: it waits on that removal (R10-M3).
//! - A workflow change names its statuses as they're named now, through
//!   each later rename of its side (R10-M4).
//! - An entry's workflow and status are judged by the versions that moved
//!   it, never one a rename, a removal by the workspace, or a redo wrote as
//!   a side effect (R10-M5); the share's removal moved the entry, so a redo
//!   carries an entry the workspace left in place along with it.
//! - The model's own runs found more. A change of a deleted workflow names
//!   it by each name it held up to then, and the other side's workflows it
//!   renamed from one of them (`earlier_names`, `renamed_from`, gone
//!   since round 12). A
//!   status or transition the redo keeps holds back the removal it would
//!   cascade from (`cascading_columns`). A workflow change names a row by
//!   the columns it changed (`Story`), so a column only the share changed
//!   is the share's to take.
//!
//! Round 11, which settled the cases round 10's model left open:
//!
//! - A workflow change records the global IDs of the rows it touches, and
//!   a row its change records one of is matched by it, whatever it's named
//!   since; one it doesn't, as a change from before schema 15 the
//!   migration couldn't resolve, by name, as above. A history row is held
//!   against the other side's without those IDs, so a share and a
//!   workspace on either side of schema 15 settle
//!   ([ADR 0030](../../../../docs/adr/0030-workflow-changes-name-rows-by-global-id.md)).
//! - A status's removal or merge names the transitions it took away by ID,
//!   so one the other side added to the status since isn't among them.
//! - An entry's workflow and status are compared by the rows the two
//!   sides' entries name, not by the names their versions hold.
//! - The share's removal clashes only with a change the workspace made to
//!   that row, not a merge of another status into it.
//! - The share's removal that sends its entries to a status the workspace
//!   removed, through each the redo removes too, is left.
//! - A transition of the share's that lands on the statuses of a
//!   transition here, or of another the redo adds, as the share's merge
//!   redirected a transition onto a status the workspace's merge took
//!   since, is that transition, as a merge here folds it, and keeps the
//!   share's reason mark on it.
//! - Its review: the share's workflow, status or transition whose name a
//!   row here holds stands for that row when the redo keeps the share's
//!   removal of that row as a clash, as that removal never comes. What the
//!   redo leaves is named as `sync show` names it, by what rows hold once
//!   its renames are in. Its rules for a change that records no IDs, and
//!   the name matching above, gave way to round 12's.
//!
//! Round 12, after nine rounds of following renames by name kept finding
//! the next edge
//! ([ADR 0030](../../../../docs/adr/0030-workflow-changes-name-rows-by-global-id.md)):
//!
//! - A workflow change names rows only by the global IDs it records,
//!   never by name. One that lacks an ID its judgement needs is unsure
//!   ([`Story::unsure_of`]): a status's addition, setting or rename needs
//!   the status's; its removal the status's, its `move_to`'s when it has
//!   one, and its `transitions`; a merge both statuses', its
//!   `transitions`, and, once it kept a mark, its `kept_requires_reason`
//!   (round 13); a transition's change the transition's, or its `to`'s
//!   and, unless it's from any, its `from`'s; and any change its
//!   workflow's, which a deleted workflow's row from before schema 15
//!   lacks, so it may have changed any workflow.
//! - When either side's change of a workflow is unsure, a redo decides
//!   nothing of what the share holds otherwise of that workflow's statuses
//!   and transitions: it keeps the workspace's write, holds back the
//!   share's change, the rows it holds and its history rows included, and
//!   lists each as `unsure`, a clash, which a redo again judges the same
//!   and a drop lets go. A workflow the workspace doesn't hold, and a row
//!   the share's change records adding, have nothing here to be judged
//!   against, unless a row here in a workflow that's unsure holds its
//!   name, or ends: it would stand for that row by name, so it's unsure
//!   too, with its own rows and history rows (seed 761564). An entry's
//!   move that such a removal, merge or deletion made,
//!   and a row naming a row held back, wait with it. Nothing unsure waits
//!   on anything, so the conflict settles.
//! - The share's values of a row whose removal the redo keeps as a clash,
//!   as a rename before it, are listed with it, and the history rows of
//!   both wait, so `sync show` keeps listing them.
//! - A merge's transition that folds into one the status it merges into
//!   already has gives that one its reason mark (seed 901364). Round 13
//!   (H1): those are the transitions the merge records in
//!   `kept_requires_reason`, and no other mark of the status it merges
//!   into, so a share's change of one it never folded isn't a clash.
//! - A workflow the share added that an earlier redo took to stand for a
//!   row here by name stands for it still, whatever the workspace renamed
//!   it since, as the share's history rows of it that redo wrote record;
//!   a reference to it is to that row, no change. Once the workspace
//!   deleted that row, the share's workflow stays out.
//! - A machine that moves to another service holding a later share's
//!   conflict unsettled logs the share's operations as passed by
//!   ([`crate::sync::conflicts::from_earlier_service`]), as a redo or drop
//!   it no longer hears of would, so back on a service that numbered them
//!   its catch-up never applies them (seed 742238). Back on the service
//!   that numbered the share, the conflict is from that service again once
//!   its catch-up reaches the share
//!   ([`crate::sync::conflicts::numbered_again`]; round 13, H2).
//!
//! # Every write, and what judges it
//!
//! Round 7 of #268's review: each command that writes a workspace, the
//! tables and columns it writes, and what judges the share's change of them
//! against the workspace's. [`JUDGED`] places every table a share carries;
//! a table added to [`TABLES`] has to be placed there, or this module's
//! test fails, and given a kind in the `write_kinds` tests of
//! `crates/orcnotes/tests/another_service.rs`.
//!
//! | Command | Writes | Judged by |
//! | --- | --- | --- |
//! | `entry add`; `log add --follow-up` | entries; entry_versions | a row the workspace lacks |
//! | `entry edit`, `status`, `workflow`, `move`, `deadline`, `touch`, `delete`, `restore`, `reopen`, `human-note` | entries' columns; entry_versions | the entry's versions, field by field |
//! | `entry next` | entries.next_step, next_by, next_step_changed_at, next_step_log_mark, runs_on; entry_versions | the versions; runs_on by the versions naming next_step or next_by |
//! | `entry checklist add`, `tick`, `waive` | entry_checklist_items; entry_versions | the versions' checklist |
//! | `entry link`, `unlink` | links; entries.parent_id; entry_versions of both | the versions' blocked_by, related_to and parent; a link of an entry only the share holds is added |
//! | `log add` | log_lines; log_line_entries; log_line_follow_ups | a row the workspace lacks |
//! | `checkpoint run`, `settle` | checkpoints; checkpoint_items | a row the workspace lacks; settled against unsettled |
//! | `fog add`, `edit`, `dismiss`, `move`, `promote` | fog_items; fog_events; entries (promote) | the fog item's events |
//! | `session start`, `resume`, `close`, `reopen`, `delete`, `restore`, `keep`, `check` | sessions; session_events | the session's events |
//! | every session write | sessions.write_count, last_activity_at, context_* | taken with the session when a history row names it |
//! | `workspace set`, `rename` | workspaces' settings and name; workspace_setting_events; workspace_renames | the setting's or rename's rows |
//! | `instructions add`, `edit`, `remove` | instructions; instruction_events | the instruction's events |
//! | `instructions ack` | instruction_acks; pending_instructions (not held) | a row the workspace lacks |
//! | `retro record` | retros; retro_links | a row the workspace lacks |
//! | `friction add`, `settle` | friction_keys, its pending_session_id; friction_occurrences; friction_settlements | a row the workspace lacks; the key by its occurrences and settlements |
//! | `friction policy set`, `clear` | friction_policies, cleared ones removed; friction_policy_events | the events of its scope and kind; a policy is named by its scope and kind |
//! | `workflow create`, `rename`, `delete`; `workflow status add`, `rename`, `set`, `remove`, `merge`; `workflow transition add`, `set`, `remove` | workflows; statuses; transitions, removed ones removed; workflow_changes; entries moved | the workflow's changes, by its ID or, once deleted, its name, standing for its statuses and transitions; the entries moved by their versions |
//!
//! A row the share removed, a workflow, status, transition or friction
//! policy whose judge the share holds, is removed, unless a row here still
//! names it, which leaves it. One the workspace removed, whose judge only
//! the workspace holds, isn't added back. `workspace create`, `link`,
//! `locate`, `delete` and `snapshot`, `machine`, `harness add`, `sync
//! settle` and an operation's erasure write no row a later share is held
//! against.

use crate::error::{Error, ErrorCode, Result};
use crate::sync::operation::{Envelope, Operation, WorkspaceSnapshot};
use crate::sync::snapshot::{
    LOCAL_COLUMNS, TABLES, check, columns_of, has_id, json, references, refused, sql_value,
};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Columns compared without: what only this machine keeps, and the times a
/// row was applied here.
const UNCOMPARED: &[&str] = &["applied_at", "settled_applied_at"];

/// Tables a later share isn't held against.
const NOT_HELD: &[&str] = &["machines", "pending_instructions"];

/// How a table's rows are judged against the workspace's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Judge {
    /// Not held against the workspace.
    NotHeld,
    /// Rows only added, never changed or removed: one the workspace lacks is
    /// added.
    Added,
    /// An entry, its checklist items and links: by its versions.
    Versions,
    /// Changed in place as the history rows naming them record.
    History,
    /// Changed or removed as its workflow's changes, or its policy's
    /// events, record: removed too when the share removed it.
    Removable,
    /// Settled, or not.
    Settled,
    /// The workspace's settings and name, by their rows.
    Settings,
}

/// Every table a share carries, placed (round 7 of #268's review): see the
/// module's table of writes.
const JUDGED: &[(&str, Judge)] = &[
    ("machines", Judge::NotHeld),
    ("workspaces", Judge::Settings),
    ("workflows", Judge::Removable),
    ("statuses", Judge::Removable),
    ("transitions", Judge::Removable),
    ("sessions", Judge::History),
    ("workflow_changes", Judge::Added),
    ("instructions", Judge::History),
    ("log_lines", Judge::Added),
    ("entries", Judge::Versions),
    ("links", Judge::Versions),
    ("entry_versions", Judge::Added),
    ("entry_checklist_items", Judge::Versions),
    ("fog_items", Judge::History),
    ("fog_events", Judge::Added),
    ("log_line_entries", Judge::Added),
    ("log_line_follow_ups", Judge::Added),
    ("instruction_events", Judge::Added),
    ("pending_instructions", Judge::NotHeld),
    ("instruction_acks", Judge::Added),
    ("session_events", Judge::Added),
    ("workspace_setting_events", Judge::Added),
    ("workspace_renames", Judge::Added),
    ("checkpoints", Judge::Settled),
    ("checkpoint_items", Judge::Settled),
    ("retros", Judge::Added),
    ("retro_links", Judge::Added),
    ("friction_keys", Judge::History),
    ("friction_occurrences", Judge::Added),
    ("friction_settlements", Judge::Added),
    ("friction_policies", Judge::Removable),
    ("friction_policy_events", Judge::Added),
];

/// How `table`'s rows are judged; none for a table [`JUDGED`] doesn't place.
fn judged(table: &str) -> Option<Judge> {
    JUDGED
        .iter()
        .find(|(name, _)| *name == table)
        .map(|(_, judge)| *judge)
}

/// Whether settling marks `table`'s rows settled.
fn settles(table: &str) -> bool {
    judged(table) == Some(Judge::Settled)
}

/// The tables whose rows a redo removes when the share removed them,
/// children first.
fn removable() -> impl Iterator<Item = &'static str> {
    JUDGED
        .iter()
        .rev()
        .filter(|(_, judge)| *judge == Judge::Removable)
        .map(|(table, _)| *table)
}

/// The rows that record a change of another row without being history:
/// a friction key's occurrences and settlements, which set its pending
/// session.
const RECORDING: &[&str] = &["friction_occurrences", "friction_settlements"];

/// An entry's fields a version records but no column of its own holds, as
/// the status's group, which follow the status.
const DERIVED: &[&str] = &["status_group", "needs_human"];

/// The tables whose rows are numbered within another row, by the column
/// naming it, and whether the number ends in its machine's slot, as an
/// entry's and a fog item's do.
const NUMBERED: &[(&str, &str, bool)] = &[
    ("entries", "workspace_id", true),
    ("fog_items", "workspace_id", true),
    ("checkpoints", "session_id", false),
    ("checkpoint_items", "checkpoint_id", false),
    ("entry_checklist_items", "entry_id", false),
    ("retros", "session_id", false),
];

/// The entry's field a version records outside its snapshot.
const HUMAN_NOTE: &str = "human_note";

/// The number [`merge`] takes when it isn't a redo, but puts this machine's
/// own share back into the workspace as it leaves sync ([`crate::sync::left`]).
/// No conflict has it: the service numbers from 1, and one it hasn't numbered
/// is below 0.
pub(crate) const PUT_BACK: i64 = 0;

/// What a later share holds beyond the workspace here.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Beyond {
    /// Its rows the workspace lacks.
    pub lacked: Vec<Lacked>,
    /// What it holds differently: what a redo takes, and the clashes a
    /// redo leaves as the workspace holds them.
    pub changed: Vec<Change>,
}

/// A row a later share holds that the workspace lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lacked {
    pub table: String,
    /// The row, in words.
    pub what: String,
    /// What it names that neither the workspace nor a redo of the share
    /// brings, so a redo leaves it until that arrives; empty, and absent
    /// from its JSON, when a redo writes it (round 7 of #268's review, H-C;
    /// round 8, R8-L1).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    /// Whether it's held back as unsure: the share's change it's of, or
    /// the workspace's it's judged against, lacks the global IDs judging it
    /// needs, so a redo never writes it (ADR 0030); absent from its JSON
    /// when not.
    #[serde(skip_serializing_if = "is_false")]
    pub unsure: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

/// A row a redo needs that isn't here and that it doesn't bring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Need {
    /// The row, in words.
    pub what: String,
    /// The conflict whose share, unsettled, holds it, as `sc12`; none when
    /// no share held here does.
    pub held_by: Option<String>,
}

/// Something a later share holds differently from the workspace.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    /// What it's of, as `e2` or a checkpoint item's `c2.1`.
    pub what: String,
    /// The field, or column, that differs.
    pub field: String,
    /// The workspace's value.
    pub here: Value,
    /// The share's value.
    pub share: Value,
    /// Whether the workspace changed it too since, so a redo leaves it.
    pub clash: bool,
    /// What the share's value names that neither the workspace nor a redo
    /// brings, so a redo leaves the value as here until that arrives.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    /// Whether it's unsure: the share's change, or the workspace's it's
    /// judged against, lacks the global IDs judging it needs, so a redo
    /// keeps it as here, a clash, never deciding it by name (ADR 0030);
    /// absent from its JSON when not.
    #[serde(skip_serializing_if = "is_false")]
    pub unsure: bool,
}

impl Beyond {
    pub fn is_empty(&self) -> bool {
        self.lacked.is_empty() && self.changed.is_empty()
    }

    /// What it holds, for a conflict's message; `left` when the share is of
    /// what its machine wrote after it left sync.
    pub fn message(&self, workspace: &str, machine: &str, left: bool) -> String {
        let came = if left {
            "is of what it wrote while it was out of sync"
        } else {
            "came after another machine's share of the same switch, which decided it"
        };
        let unsure = self.lacked.iter().filter(|lacked| lacked.unsure).count()
            + self.changed.iter().filter(|change| change.unsure).count();
        let clashes = self
            .changed
            .iter()
            .filter(|change| change.clash && !change.unsure)
            .count();
        let takes = self.changed.iter().filter(|change| !change.clash).count();
        let mut clashing = if clashes == 0 {
            String::new()
        } else {
            format!(
                ", and {} that clash with a change made here since, which a redo leaves as here",
                plural(clashes, "change")
            )
        };
        if unsure > 0 {
            clashing.push_str(&format!(
                ", and {} unsure, judged against history a build before schema 15 wrote without the global IDs judging it needs, which a redo leaves as here",
                plural(unsure, "change")
            ));
        }
        format!(
            "{machine}'s share of the workspace '{workspace}' {came}, and holds {} the workspace lacks and {} it doesn't hold{clashing}; `orcnotes sync show` lists them; redo it to add them and take its changes, or drop it to let them go",
            plural(
                self.lacked.iter().filter(|lacked| !lacked.unsure).count(),
                "row"
            ),
            plural(takes, "change"),
        )
    }
}

fn plural(count: usize, what: &str) -> String {
    if count == 1 {
        format!("1 {what}")
    } else {
        format!("{count} {what}s")
    }
}

/// Whether a share naming the switches `prior` is a later share of the
/// switch the workspace with global ID `gid` is held by here: one made from
/// the same state as the share that decided it, whose `prior` ended in the
/// same switch ([`crate::sync::switch`]). A share of an earlier switch,
/// numbered before on a service machines return to, isn't.
pub fn of_this_switch(conn: &Connection, gid: &str, prior: &[String]) -> Result<bool> {
    let held = crate::sync::switch::held(conn, gid)?;
    let from = held.len().checked_sub(2).map(|at| held[at].as_str());
    Ok(match (prior.last(), from) {
        (Some(last), Some(from)) => last == from,
        (None, None) => true,
        _ => false,
    })
}

/// The snapshot `envelope` carries, at this build's schema, when it's a
/// later share of the switch the workspace is held by here; none for one
/// this build can't read, which applies as nothing, as before.
fn later_share(conn: &Connection, envelope: &Envelope) -> Result<Option<WorkspaceSnapshot>> {
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return Ok(None);
    };
    let Some(gid) = envelope.workspace.as_deref() else {
        return Ok(None);
    };
    // The share of what a machine wrote after it left sync names the switch
    // it held the workspace by then, which this one went on from or still
    // holds it by.
    let later = match &body.args.left {
        Some(left) => crate::sync::switch::held(conn, gid)?.contains(left),
        None => !body.args.prior.is_empty() && of_this_switch(conn, gid, &body.args.prior)?,
    };
    if !later {
        return Ok(None);
    }
    let mut snapshot = body.args.clone();
    if crate::sync::snapshot::migrate(&mut snapshot, envelope.schema).is_err()
        || snapshot.workspace_gid() != Some(gid)
    {
        return Ok(None);
    }
    Ok(Some(snapshot))
}

/// Raises `envelope`, numbered `seq`, as a sync conflict, at `raised_at`,
/// when it's a later share of the switch the workspace is held by here
/// that holds something beyond it ([`beyond`]): `WORKSPACE_SHARED_FIRST`,
/// holding the share, which `redo` merges and `drop` lets go. Whether it
/// raised one.
pub fn raise_if_beyond(
    conn: &Connection,
    envelope: &Envelope,
    seq: i64,
    raised_at: &str,
) -> Result<bool> {
    let Some(snapshot) = later_share(conn, envelope)? else {
        return Ok(false);
    };
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return Ok(false);
    };
    let found = beyond(conn, &snapshot, seq, &envelope.machine)?;
    if found.is_empty() {
        return Ok(false);
    }
    let gid = snapshot.workspace_gid().unwrap_or_default();
    let name: String =
        conn.query_row("SELECT name FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })?;
    let error = Error::new(
        ErrorCode::WorkspaceSharedFirst,
        found.message(&name, &body.writer.name, body.args.left.is_some()),
    );
    crate::sync::conflicts::raise(conn, envelope, Some(seq), &error, raised_at)?;
    Ok(true)
}

/// What the later share a conflict numbered `number` holds, `envelope`,
/// holds beyond the workspace here now, for `sync show`; none when it isn't
/// one.
pub fn describe(conn: &Connection, envelope: &Envelope, number: i64) -> Result<Option<Beyond>> {
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return Ok(None);
    };
    let mut snapshot = body.args.clone();
    if crate::sync::snapshot::migrate(&mut snapshot, envelope.schema).is_err() {
        return Ok(None);
    }
    Ok(Some(beyond(conn, &snapshot, number, &envelope.machine)?))
}

/// What `snapshot`, a later share of a switch numbered `number` that the
/// machine with global ID `writer` wrote, holds beyond the workspace it's
/// of here: nothing when the workspace isn't here. Each row a redo would
/// leave names what it waits on.
pub fn beyond(
    conn: &Connection,
    snapshot: &WorkspaceSnapshot,
    number: i64,
    writer: &str,
) -> Result<Beyond> {
    let Some(plan) = plan(conn, snapshot, number, writer)? else {
        return Ok(Beyond::default());
    };
    let needs: BTreeMap<(String, usize), Vec<Need>> = plan
        .left
        .iter()
        .filter_map(|left| left.row.clone().map(|row| (row, left.needs.clone())))
        .collect();
    let lacked = plan
        .lacked
        .iter()
        .map(|(table, at)| Lacked {
            table: table.clone(),
            what: plan.theirs.label(table, *at),
            needs: needs
                .get(&(table.clone(), *at))
                .cloned()
                .unwrap_or_default(),
            unsure: plan.unsure.contains(&(table.clone(), *at)),
        })
        .collect();
    Ok(Beyond {
        lacked,
        changed: plan.changes,
    })
}

/// One table's rows, as columns and values.
struct Rows {
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

impl Rows {
    fn index(&self, column: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == column)
    }

    fn id(&self, row: usize) -> Option<i64> {
        self.value(row, "id").and_then(Value::as_i64)
    }

    fn value(&self, row: usize, column: &str) -> Option<&Value> {
        self.index(column).map(|at| &self.rows[row][at])
    }

    /// The indexes of the rows whose `column` is `id`.
    fn naming(&self, column: &str, id: i64) -> Vec<usize> {
        let Some(at) = self.index(column) else {
            return Vec::new();
        };
        (0..self.rows.len())
            .filter(|row| self.rows[*row][at].as_i64() == Some(id))
            .collect()
    }
}

/// A row named for comparing: its key, and what it holds.
struct Named {
    key: String,
    held: BTreeMap<String, Value>,
}

/// One side's rows, table by table, each named, and the machines they name,
/// by row ID: each one's key, its machine ID followed through the
/// identities that took over from it, and its name.
struct Side {
    rows: BTreeMap<String, Rows>,
    named: BTreeMap<String, Vec<Named>>,
    machines: Machines,
}

/// Machines by row ID: each one's key and name.
type Machines = BTreeMap<i64, (String, String)>;

static EMPTY: Rows = Rows {
    columns: Vec::new(),
    rows: Vec::new(),
};

impl Side {
    /// One side's rows, `own` the key of the machine a session without one
    /// is of: this machine's here, the writer's in a share.
    fn new(
        conn: &Connection,
        rows: BTreeMap<String, Rows>,
        machines: Machines,
        own: Option<String>,
    ) -> Result<Side> {
        let named = name_rows(conn, &rows, &machines, own.as_deref())?;
        Ok(Side {
            rows,
            named,
            machines,
        })
    }

    /// The name of the machine a row's `value` names, for `sync show`.
    fn machine_name(&self, value: &Value) -> Value {
        match value.as_i64().and_then(|id| self.machines.get(&id)) {
            Some((_, name)) => Value::from(name.clone()),
            None => Value::Null,
        }
    }

    fn rows(&self, table: &str) -> &Rows {
        self.rows.get(table).unwrap_or(&EMPTY)
    }

    fn key(&self, table: &str, at: usize) -> &str {
        &self.named[table][at].key
    }

    /// The row of `table` named `key`, by its index.
    fn find(&self, table: &str, key: &str) -> Option<usize> {
        self.named
            .get(table)?
            .iter()
            .position(|named| named.key == key)
    }

    /// The keys of `table`'s rows.
    fn keys(&self, table: &str) -> BTreeSet<&str> {
        self.named
            .get(table)
            .into_iter()
            .flatten()
            .map(|named| named.key.as_str())
            .collect()
    }

    /// An entry's ID, `e<N>`, by its row ID.
    fn entry_id(&self, id: i64) -> Option<String> {
        let rows = self.rows("entries");
        rows.naming("id", id)
            .first()
            .and_then(|at| rows.value(*at, "number"))
            .and_then(Value::as_i64)
            .map(|number| format!("e{number}"))
    }

    /// A session's name, by its row ID.
    fn session_name(&self, id: i64) -> Option<String> {
        let rows = self.rows("sessions");
        rows.naming("id", id)
            .first()
            .and_then(|at| rows.value(*at, "name"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    /// A checkpoint item's ID, `c<N>.<M>`, or a checkpoint's, `c<N>`.
    fn checkpoint_id(&self, table: &str, at: usize) -> String {
        let rows = self.rows(table);
        let number = rows.value(at, "number").and_then(Value::as_i64);
        if table == "checkpoints" {
            return format!("c{}", number.unwrap_or(0));
        }
        let checkpoint = rows
            .value(at, "checkpoint_id")
            .and_then(Value::as_i64)
            .and_then(|id| {
                let checkpoints = self.rows("checkpoints");
                checkpoints
                    .naming("id", id)
                    .first()
                    .and_then(|at| checkpoints.value(*at, "number"))
                    .and_then(Value::as_i64)
            });
        format!("c{}.{}", checkpoint.unwrap_or(0), number.unwrap_or(0))
    }

    /// The row of `table` with row ID `id`, by its index.
    fn by_id(&self, table: &str, id: i64) -> Option<usize> {
        self.rows(table).naming("id", id).first().copied()
    }

    /// A row's short name, for what another row names: an entry's `e2`, a
    /// session's name, and so on; else its words ([`Side::label`]).
    fn short(&self, table: &str, at: usize) -> String {
        let rows = self.rows(table);
        let text = |column: &str| {
            rows.value(at, column)
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_owned()
        };
        let number = || {
            rows.value(at, "number")
                .and_then(Value::as_i64)
                .unwrap_or(0)
        };
        match table {
            "entries" => format!("e{}", number()),
            "fog_items" => format!("f{}", number()),
            "instructions" => format!("i{}", number()),
            "sessions" => format!("session {}", text("name")),
            "workflows" => format!("workflow {}", text("name")),
            "friction_keys" => format!("friction key {}", text("key")),
            "checkpoints" | "checkpoint_items" => self.checkpoint_id(table, at),
            _ => self.label(table, at),
        }
    }

    /// A row of `table`, in words, for `sync show`: every table's rows by
    /// what they hold (round 7 of #268's review, L-A).
    fn label(&self, table: &str, at: usize) -> String {
        let rows = self.rows(table);
        let text = |column: &str| {
            rows.value(at, column)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let number = |column: &str| rows.value(at, column).and_then(Value::as_i64);
        // A checkpoint item's session is its checkpoint's (round 6 of
        // #268's review, L-1).
        let session = || {
            let session = match table {
                "checkpoint_items" => number("checkpoint_id").and_then(|id| {
                    let checkpoints = self.rows("checkpoints");
                    checkpoints
                        .naming("id", id)
                        .first()
                        .and_then(|at| checkpoints.value(*at, "session_id"))
                        .and_then(Value::as_i64)
                }),
                _ => number("session_id"),
            };
            session
                .and_then(|id| self.session_name(id))
                .unwrap_or_else(|| "?".to_owned())
        };
        // The short name of the row of `target` that `column` names.
        let names = |target: &str, column: &str| {
            number(column)
                .and_then(|id| self.by_id(target, id))
                .map_or_else(|| "?".to_owned(), |at| self.short(target, at))
        };
        let entry = |column: &str| names("entries", column);
        let status = |column: &str| {
            number(column)
                .and_then(|id| self.by_id("statuses", id))
                .and_then(|at| self.rows("statuses").value(at, "name"))
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_owned()
        };
        match table {
            "log_lines" => format!("line in {}: {}", session(), text("text")),
            "links" => format!(
                "{} {} {}",
                entry("entry_id"),
                text("kind").replace('_', " "),
                entry("target_id")
            ),
            "log_line_entries" => format!(
                "{} about {}",
                names("log_lines", "log_line_id"),
                entry("entry_id")
            ),
            "log_line_follow_ups" => format!(
                "follow-up {} of {}",
                entry("entry_id"),
                names("log_lines", "log_line_id")
            ),
            "workflows" => format!("workflow {}", text("name")),
            "statuses" => format!(
                "status {} of {}",
                text("name"),
                names("workflows", "workflow_id")
            ),
            "transitions" => format!(
                "transition {} to {} of {}",
                status("from_status_id"),
                status("to_status_id"),
                names("workflows", "workflow_id")
            ),
            "workflow_changes" => format!(
                "change of workflow {}: {}",
                text("workflow_name"),
                crate::workflow::without_ids(text("change"))
            ),
            "session_events" => format!("{} {}", session(), text("kind")),
            "fog_events" => format!("{} {}", names("fog_items", "fog_id"), text("kind")),
            "instructions" => format!("i{}: {}", number("number").unwrap_or(0), text("text")),
            "instruction_events" => format!(
                "{} {}",
                names("instructions", "instruction_id"),
                text("kind")
            ),
            "instruction_acks" => format!(
                "acknowledgement of {} in {}",
                names("instructions", "instruction_id"),
                session()
            ),
            "retros" => format!("retro of {}: {}", session(), text("summary")),
            "retro_links" => format!("link of {}", names("retros", "retro_id")),
            "friction_keys" => format!("friction key {}", text("key")),
            "friction_occurrences" => {
                format!("{} in {}", names("friction_keys", "key_id"), session())
            }
            "friction_settlements" => format!(
                "settlement of {}: {}",
                names("friction_keys", "key_id"),
                text("outcome")
            ),
            "friction_policies" => format!(
                "friction policy for {} ({})",
                rows.value(at, "kind")
                    .and_then(Value::as_str)
                    .unwrap_or("every kind"),
                text("scope")
            ),
            "friction_policy_events" => format!(
                "friction policy change for {}: {}",
                rows.value(at, "kind")
                    .and_then(Value::as_str)
                    .unwrap_or("every kind"),
                rows.value(at, "new_mode")
                    .and_then(Value::as_str)
                    .unwrap_or("cleared")
            ),
            "workspace_setting_events" => format!("workspace setting {}", text("setting")),
            "workspace_renames" => format!(
                "workspace rename from {} to {}",
                text("from_name"),
                text("to_name")
            ),
            "workspaces" => "workspace".to_owned(),
            "entries" => format!("e{}: {}", number("number").unwrap_or(0), text("title")),
            "sessions" => format!("session {}", text("name")),
            "fog_items" => format!("f{}: {}", number("number").unwrap_or(0), text("title")),
            "entry_versions" => format!(
                "{} version {}: {}",
                number("entry_id")
                    .and_then(|id| self.entry_id(id))
                    .unwrap_or_else(|| "?".to_owned()),
                number("version").unwrap_or(0),
                text("changed")
            ),
            "entry_checklist_items" => format!(
                "{} checklist item {}: {}",
                number("entry_id")
                    .and_then(|id| self.entry_id(id))
                    .unwrap_or_else(|| "?".to_owned()),
                number("number").unwrap_or(0),
                text("text")
            ),
            "checkpoints" | "checkpoint_items" => {
                format!("{} of {}", self.checkpoint_id(table, at), session())
            }
            _ => table.replace('_', " "),
        }
    }
}

/// The workspace `workspace`'s rows here, table by table.
fn rows_here(conn: &Connection, workspace: i64) -> Result<BTreeMap<String, Rows>> {
    let mut tables = BTreeMap::new();
    for (name, select) in TABLES {
        if NOT_HELD.contains(name) {
            continue;
        }
        let mut stmt = conn.prepare(select)?;
        let columns: Vec<String> = stmt.column_names().map(str::to_owned).collect();
        let count = columns.len();
        let rows = stmt
            .query_map([workspace], |row| {
                (0..count)
                    .map(|at| row.get_ref(at).map(json))
                    .collect::<rusqlite::Result<Vec<Value>>>()
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        tables.insert((*name).to_owned(), Rows { columns, rows });
    }
    Ok(tables)
}

/// The share's rows, table by table.
fn rows_of(snapshot: &WorkspaceSnapshot) -> BTreeMap<String, Rows> {
    snapshot
        .tables
        .iter()
        .filter(|table| !NOT_HELD.contains(&table.table.as_str()))
        .map(|table| {
            (
                table.table.clone(),
                Rows {
                    columns: table.columns.clone(),
                    rows: table.rows.clone(),
                },
            )
        })
        .collect()
}

/// The machines here, by row ID, keyed ([`machine_keys`]).
fn machines_here(conn: &Connection) -> Result<Machines> {
    let mut stmt = conn.prepare("SELECT id, gid, name FROM machines")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, (row.get(1)?, row.get(2)?)))
        })?
        .collect::<rusqlite::Result<Vec<(i64, (String, String))>>>()?;
    machine_keys(conn, rows.into_iter().collect())
}

/// The machines a share holds, by row ID, keyed ([`machine_keys`]).
fn machines_of(conn: &Connection, snapshot: &WorkspaceSnapshot) -> Result<Machines> {
    let mut found = Machines::new();
    if let Some(table) = snapshot
        .tables
        .iter()
        .find(|table| table.table == "machines")
    {
        let at = |column: &str| table.columns.iter().position(|c| c == column);
        for row in &table.rows {
            if let (Some(id), Some(gid)) = (
                at("id").and_then(|at| row[at].as_i64()),
                at("gid").and_then(|at| row[at].as_str()),
            ) {
                let name = at("name")
                    .and_then(|at| row[at].as_str())
                    .unwrap_or(gid)
                    .to_owned();
                found.insert(id, (gid.to_owned(), name));
            }
        }
    }
    machine_keys(conn, found)
}

/// Each machine's key: its machine ID followed through the identities this
/// database records took over from it, so a machine both sides name under
/// two of its identities compares alike (round 6 of #268's review, H-1).
fn machine_keys(conn: &Connection, machines: Machines) -> Result<Machines> {
    let successors: BTreeMap<String, String> = crate::sync::identity::successors(conn)?
        .into_iter()
        .collect();
    Ok(machines
        .into_iter()
        .map(|(id, (gid, name))| {
            let mut at = gid;
            let mut seen = BTreeSet::new();
            while let Some(next) = successors.get(&at) {
                if !seen.insert(at.clone()) {
                    break;
                }
                at = next.clone();
            }
            (id, (format!("m:{at}"), name))
        })
        .collect())
}

/// The key of the machine with global ID `gid` ([`machine_keys`]).
fn key_of(conn: &Connection, gid: &str) -> Result<String> {
    let keyed = machine_keys(conn, Machines::from([(0, (gid.to_owned(), String::new()))]))?;
    Ok(keyed
        .get(&0)
        .map(|(key, _)| key.clone())
        .unwrap_or_default())
}

/// The key of the machine this database's sessions without one are of: the
/// machine whose copy it is, or this machine, once it connected.
fn own_key(conn: &Connection) -> Result<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM sync_state WHERE key = ?1")?;
    for key in [
        crate::sync::links::COPY_MACHINE,
        crate::instruction::THIS_MACHINE,
    ] {
        if let Some(gid) = stmt
            .query_row([key], |row| row.get::<_, String>(0))
            .optional()?
        {
            return Ok(Some(key_of(conn, &gid)?));
        }
    }
    Ok(None)
}

/// Whether `column` of a row is a counter, which numbering advances.
fn counter(column: &str) -> bool {
    column == "instruction_floor" || (column.starts_with("next_") && column.ends_with("_number"))
}

/// Names each row of `tables`: by its global ID, or by what it holds, its
/// references named by the rows they name, in the order the tables apply,
/// so a row with no global ID is named after the rows it names.
fn name_rows(
    conn: &Connection,
    tables: &BTreeMap<String, Rows>,
    machines: &Machines,
    own: Option<&str>,
) -> Result<BTreeMap<String, Vec<Named>>> {
    let mut keys: BTreeMap<String, BTreeMap<i64, String>> = BTreeMap::new();
    for (name, rows) in tables {
        if let Some(gid) = rows.index("gid") {
            let map = keys.entry(name.clone()).or_default();
            for (at, row) in rows.rows.iter().enumerate() {
                if let (Some(id), Some(key)) = (rows.id(at), row[gid].as_str()) {
                    map.insert(id, format!("g:{key}"));
                }
            }
        }
    }
    let mut named = BTreeMap::new();
    for (name, _) in TABLES {
        let Some(rows) = tables.get(*name) else {
            continue;
        };
        let refs = references(conn, name)?;
        let gid = rows.index("gid");
        let mut out = Vec::new();
        for (at, row) in rows.rows.iter().enumerate() {
            let mut held = BTreeMap::new();
            for (index, column) in rows.columns.iter().enumerate() {
                // A friction policy is named by its scope and kind, which
                // each side sets under its own global ID.
                if column == "id"
                    || LOCAL_COLUMNS.contains(&column.as_str())
                    || UNCOMPARED.contains(&column.as_str())
                    || counter(column)
                    || (*name == "friction_policies" && column == "gid")
                {
                    continue;
                }
                let value = match refs.iter().find(|(from, _, _)| from == column) {
                    Some((_, target, _)) if target == "machines" => match row[index].as_i64() {
                        Some(id) => Value::String(
                            machines
                                .get(&id)
                                .map_or_else(|| "?".to_owned(), |(key, _)| key.clone()),
                        ),
                        // A session of the side's own machine, which its
                        // database holds without one (round 7, L-B).
                        None if *name == "sessions" && column == "machine_id" => {
                            own.map_or(Value::Null, |own| Value::String(own.to_owned()))
                        }
                        None => Value::Null,
                    },
                    Some((_, target, _)) => match row[index].as_i64() {
                        Some(id) => Value::String(
                            keys.get(target)
                                .and_then(|map| map.get(&id))
                                .cloned()
                                .unwrap_or_else(|| "?".to_owned()),
                        ),
                        None => Value::Null,
                    },
                    None => row[index].clone(),
                };
                held.insert(column.clone(), value);
            }
            let key = match (*name, gid.and_then(|gid| row[gid].as_str())) {
                ("friction_policies", _) => format!(
                    "p:{}",
                    serde_json::to_string(&[
                        held.get("scope"),
                        held.get("workspace_id"),
                        held.get("kind")
                    ])?
                ),
                (_, Some(gid)) => format!("g:{gid}"),
                // A workflow's deletion clears the workflow its changes name,
                // which their name still says.
                // Nor by the global IDs its change records, which a history
                // row from before schema 15, or one the migration couldn't
                // resolve, lacks (ADR 0030).
                ("workflow_changes", None) => {
                    let mut keyed = held.clone();
                    keyed.remove("workflow_id");
                    if let Some(mut change) = keyed
                        .get("change")
                        .and_then(Value::as_str)
                        .and_then(|text| serde_json::from_str::<Value>(text).ok())
                    {
                        if let Some(fields) = change.as_object_mut() {
                            fields.remove("ids");
                        }
                        keyed.insert("change".to_owned(), Value::String(change.to_string()));
                    }
                    format!("c:{}", serde_json::to_string(&keyed)?)
                }
                // A redo renumbers the share's versions after the
                // workspace's own, so a version is named without its number,
                // or a reopened conflict's next redo would add it again
                // (round 9 of #268's review).
                ("entry_versions", None) => {
                    let mut keyed = held.clone();
                    keyed.remove("version");
                    keyed.remove("wake_on_version");
                    format!("c:{}", serde_json::to_string(&keyed)?)
                }
                _ => format!("c:{}", serde_json::to_string(&held)?),
            };
            if gid.is_none()
                && let Some(id) = rows.id(at)
            {
                keys.entry((*name).to_owned())
                    .or_default()
                    .insert(id, key.clone());
            }
            out.push(Named { key, held });
        }
        named.insert((*name).to_owned(), out);
    }
    Ok(named)
}

/// An entry both hold that the share changed.
struct EntryMerge {
    /// Its row in the share, and here.
    theirs: usize,
    ours: usize,
    /// The fields a redo takes from the share.
    take: BTreeSet<String>,
    /// The share's versions of it the workspace lacks, by index, each with
    /// the number it takes here, after the workspace's own.
    versions: BTreeMap<usize, i64>,
    /// Its ID, as `e2`.
    what: String,
    /// The fields both changed, which a redo leaves as here, each with the
    /// share's value.
    clashes: Vec<(String, Value)>,
    /// With [`PUT_BACK`], the fields both changed. The share's value goes in
    /// for each in `take`.
    both: BTreeMap<String, Both>,
}

/// A field of an entry both this machine's share and the workspace it goes
/// back into changed.
struct Both {
    here: Value,
    /// The workspace's versions that set it.
    set: Vec<usize>,
    /// Whether one of those is this machine's own, so the workspace's value
    /// stays, as the newer.
    own: bool,
}

impl EntryMerge {
    /// The fields the share's value goes in over the workspace's.
    fn taken_over(&self) -> impl Iterator<Item = (&String, &Both)> {
        let both = self.both.iter();
        both.filter(|(field, _)| self.take.contains(*field))
    }
}

/// A row both hold whose columns a redo takes from the share.
struct Take {
    table: String,
    theirs: usize,
    ours: usize,
    columns: Vec<String>,
}

/// What a later share holds beyond the workspace, and how a redo merges it.
struct Plan {
    workspace: i64,
    ours: Side,
    theirs: Side,
    /// The share's rows a redo writes that the workspace lacks, by table
    /// and index, in the order the tables apply, those it leaves included.
    lacked: Vec<(String, usize)>,
    /// The share's links of the entries whose links a redo takes, which it
    /// writes again once the workspace's are gone, by index.
    relinks: Vec<usize>,
    entries: Vec<EntryMerge>,
    takes: Vec<Take>,
    /// The workspace's rows the share removed, which a redo removes, by
    /// table and index here.
    deletes: Vec<(String, usize)>,
    changes: Vec<Change>,
    /// What a redo leaves, and what each waits on.
    left: Vec<Left>,
    /// What a redo needs that only an earlier share, unsettled, holds: that
    /// conflict's number, and the need, in words.
    waits: Vec<(i64, String)>,
    /// The share's rows the workspace removed, each as the row here that
    /// stands for it now (round 8 of #268's review, R8-H3).
    mapped: BTreeMap<(String, usize), usize>,
    /// The share's history rows that judge what a redo leaves, which wait
    /// with it (round 8 of #268's review, R8-H1), and the rows it holds
    /// back as unsure.
    deferred: BTreeSet<(String, usize)>,
    /// The share's rows a redo holds back as unsure, which `sync show`
    /// lists so (ADR 0030; round 12 of #268's review).
    unsure: BTreeSet<(String, usize)>,
}

/// Something a redo leaves: a row it can't write, or a value it can't take
/// or a removal it can't make, and what it waits on.
struct Left {
    /// The share's row, by table and index; none for a value or removal.
    row: Option<(String, usize)>,
    /// The row, in words.
    what: String,
    /// The field it can't take, or `removed`.
    field: Option<String>,
    needs: Vec<Need>,
    /// The key of the row whose value or removal it is; none for a row.
    of: Option<String>,
}

impl Left {
    /// What a redo names as left.
    fn text(&self) -> String {
        match &self.field {
            Some(field) => format!("{} {field}", self.what),
            None => self.what.clone(),
        }
    }
}

/// What the shares of the earlier `WORKSPACE_SHARED_FIRST` conflicts of
/// the workspace `workspace` below `number` hold while they're unsettled:
/// each table's keys, each with the number of the first conflict holding
/// it, and each row's key with what it holds. A settled one's are the
/// later share's to judge: a redo added what it could of them, and a drop
/// let them go, which a later share holding them too brings back (round 6
/// of #268's review, H-2).
struct Covered {
    keys: BTreeMap<String, BTreeMap<String, i64>>,
    held: BTreeSet<(String, String, String)>,
}

fn covered(conn: &Connection, workspace: i64, number: i64) -> Result<Covered> {
    let mut stmt = conn.prepare(
        "SELECT number, held_with FROM sync_conflicts
          WHERE workspace_id = ?1 AND code = 'WORKSPACE_SHARED_FIRST'
            AND number < ?2 AND seq >= 0 AND settled_at IS NULL
          ORDER BY number",
    )?;
    let held: Vec<(i64, String)> = stmt
        .query_map(rusqlite::params![workspace, number], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut found = Covered {
        keys: BTreeMap::new(),
        held: BTreeSet::new(),
    };
    for (earlier, text) in held {
        let Ok(held) = serde_json::from_str::<Vec<crate::sync::conflicts::Held>>(&text) else {
            continue;
        };
        let Some(Ok(envelope)) = held.first().map(|held| Envelope::from_json(&held.envelope))
        else {
            continue;
        };
        let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
            continue;
        };
        let mut snapshot = body.args.clone();
        if crate::sync::snapshot::migrate(&mut snapshot, envelope.schema).is_err() {
            continue;
        }
        let side = Side::new(
            conn,
            rows_of(&snapshot),
            machines_of(conn, &snapshot)?,
            Some(key_of(conn, &envelope.machine)?),
        )?;
        for (table, named) in &side.named {
            for row in named {
                found
                    .keys
                    .entry(table.clone())
                    .or_default()
                    .entry(row.key.clone())
                    .or_insert(earlier);
                found.held.insert((
                    table.clone(),
                    row.key.clone(),
                    serde_json::to_string(&row.held)?,
                ));
            }
        }
    }
    Ok(found)
}

/// The workspace with global ID `gid`'s row here, if it's here.
fn workspace(conn: &Connection, gid: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })
        .optional()?)
}

/// One version of an entry: its number, its snapshot, its human note, the
/// fields it names as changed, and the operation that wrote it.
struct Version {
    at: usize,
    number: i64,
    snapshot: Value,
    human_note: Value,
    changed: Vec<String>,
    op: Option<String>,
    written_on: Option<String>,
}

/// The operations of `side`'s workflow changes that write an entry's
/// workflow or status as a side effect: a workflow's or status's rename,
/// and, with `moves`, a workflow's delete and a status's removal or merge.
/// A rename's version names the same row, so it moves no entry (round 10
/// of #268's review, R10-M5). A removal's, merge's or delete's version
/// moves the entry with the row it takes away: the workspace's isn't a
/// move of its own, which would clash with the share's, but the share's is
/// how a redo carries an entry the workspace left in place along with the
/// removal, which otherwise waits on it for good (seed 500112 of #268's
/// later-share model). Moving a status's entries is a write of each, as
/// `entry status` is.
fn side_effect_ops(side: &Side, moves: bool) -> BTreeSet<String> {
    let rows = side.rows("workflow_changes");
    (0..rows.rows.len())
        .filter(|at| {
            rows.value(*at, "change")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .and_then(|change| {
                    change
                        .get("action")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .is_some_and(|action| match action.as_str() {
                    "rename" | "rename_status" => true,
                    "delete" | "remove_status" | "merge_status" => moves,
                    _ => false,
                })
        })
        .filter_map(|at| {
            rows.value(at, "op")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect()
}

fn versions(side: &Side, entry: i64) -> Vec<Version> {
    let rows = side.rows("entry_versions");
    let mut found: Vec<Version> = rows
        .naming("entry_id", entry)
        .into_iter()
        .map(|at| Version {
            at,
            number: rows
                .value(at, "version")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            snapshot: rows
                .value(at, "snapshot")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or(Value::Null),
            human_note: rows.value(at, HUMAN_NOTE).cloned().unwrap_or(Value::Null),
            changed: rows
                .value(at, "changed")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_default(),
            op: rows
                .value(at, "op")
                .and_then(Value::as_str)
                .map(str::to_owned),
            written_on: rows
                .value(at, "written_on")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
        .collect();
    found.sort_by_key(|version| version.number);
    found
}

impl Version {
    fn field(&self, field: &str) -> Value {
        if field == HUMAN_NOTE {
            return self.human_note.clone();
        }
        self.snapshot.get(field).cloned().unwrap_or(Value::Null)
    }

    /// Whether it changed the entry's step, or who takes it, which set the
    /// machine the step runs on.
    fn names_step(&self) -> bool {
        self.changed
            .iter()
            .any(|field| field == "next_step" || field == "next_by")
    }
}

/// Keeps as here, an unsure clash, each field of an entry's merge in
/// `entries` that a redo would take when one of `unsure_moves`, the
/// share's operations in a workflow it can't judge, made its move, or when
/// it names a row of `unsure`, held back as unsure; its versions are held
/// back with it, by its key in `withheld`. Run again once more rows are
/// unsure, it keeps what they name too (round 14 of #268's review, M-B).
fn keep_unsure_entry_fields(
    theirs: &Side,
    entry_refs: &[(String, String, bool)],
    unsure: &BTreeSet<(String, usize)>,
    unsure_moves: &BTreeSet<String>,
    entries: &mut [EntryMerge],
    changes: &mut [Change],
    withheld: &mut BTreeSet<String>,
) {
    for merge in entries.iter_mut() {
        let moves_unsure = merge.versions.keys().any(|at| {
            theirs
                .rows("entry_versions")
                .value(*at, "op")
                .and_then(Value::as_str)
                .is_some_and(|op| unsure_moves.contains(op))
        });
        let names_unsure = |field: &str| {
            entry_columns(field).iter().any(|column| {
                let Some((_, target, _)) = entry_refs.iter().find(|(from, _, _)| from == column)
                else {
                    return false;
                };
                theirs
                    .rows("entries")
                    .value(merge.theirs, column)
                    .and_then(Value::as_i64)
                    .and_then(|old| theirs.by_id(target, old))
                    .is_some_and(|at| unsure.contains(&(target.clone(), at)))
            })
        };
        let mut kept: Vec<String> = merge
            .take
            .iter()
            .filter(|field| {
                (moves_unsure && matches!(field.as_str(), "workflow" | "status"))
                    || names_unsure(field)
            })
            .cloned()
            .collect();
        if kept
            .iter()
            .any(|field| field == "workflow" || field == "status")
        {
            for field in ["workflow", "status"] {
                if merge.take.contains(field) && !kept.iter().any(|kept| kept == field) {
                    kept.push(field.to_owned());
                }
            }
        }
        for field in kept {
            merge.take.remove(&field);
            if let Some(change) = changes
                .iter_mut()
                .find(|change| change.what == merge.what && change.field == field)
            {
                change.clash = true;
                change.unsure = true;
                change.needs.clear();
                merge.clashes.push((field.clone(), change.share.clone()));
            }
            withheld.insert(theirs.key("entries", merge.theirs).to_owned());
        }
    }
}

/// Holds back as unsure, in `unsure`, each of `lacked`, the share's rows the
/// workspace lacks, that names a row held back so, through a reference of
/// its table, until none is left; one `held_back` holds is left as it is.
fn with_unsure_references(
    conn: &Connection,
    theirs: &Side,
    lacked: &BTreeSet<(String, usize)>,
    held_back: &BTreeSet<(String, usize)>,
    unsure: &mut BTreeSet<(String, usize)>,
) -> Result<()> {
    loop {
        let mut found = Vec::new();
        for (table, at) in lacked {
            let row = (table.clone(), *at);
            if held_back.contains(&row) || unsure.contains(&row) {
                continue;
            }
            let rows = theirs.rows(table);
            for (column, target, _) in references(conn, table)? {
                if target == "machines" {
                    continue;
                }
                let Some(old) = rows.value(*at, &column).and_then(Value::as_i64) else {
                    continue;
                };
                if theirs
                    .by_id(&target, old)
                    .is_some_and(|named| unsure.contains(&(target.clone(), named)))
                {
                    found.push(row.clone());
                    break;
                }
            }
        }
        if found.is_empty() {
            return Ok(());
        }
        unsure.extend(found);
    }
}

/// What history rows name: the rows they stand for, the removable rows
/// they removed, and, for each status they removed, the status of its
/// workflow its entries moved to.
///
/// A row a workflow change names by the columns it changed, a status's
/// rename its name, say, is in `columns`; one named any other way is
/// `whole`, every column of it changed (seed 300294 of #268's later-share
/// model).
#[derive(Default)]
struct Story {
    named: BTreeSet<String>,
    removed: BTreeSet<String>,
    /// Each status removed, by key: its workflow, and the name of the
    /// status its entries went to, with that status's key when the change
    /// records it.
    moved: BTreeMap<String, (String, String, Option<String>)>,
    columns: BTreeMap<String, BTreeSet<String>>,
    whole: BTreeSet<String>,
    /// The rows its changes added, by the global IDs they record: a
    /// workflow's creation, and a status's or transition's addition.
    added: BTreeSet<String>,
    /// The values its changes gave each row, by key and column: a status's
    /// rename its name, and its settings their columns.
    values: BTreeMap<String, BTreeMap<String, Value>>,
    /// Its `workflow_changes` rows, by index, that lack a global ID their
    /// judgement needs, which it decides nothing by (ADR 0030).
    unsure_rows: BTreeSet<usize>,
    /// The workflows those rows change, by key.
    unsure_workflows: BTreeSet<String>,
    /// Whether one of them changes a workflow it can't name, a deleted
    /// one's, so it may have changed any.
    unsure_everywhere: bool,
}

impl Story {
    /// Whether a change it can't judge may have changed the workflow
    /// `workflow`, or any when none is known.
    fn unsure_of(&self, workflow: Option<&str>) -> bool {
        self.unsure_everywhere
            || workflow.is_some_and(|workflow| self.unsure_workflows.contains(workflow))
    }

    /// Whether these history rows changed the column `column` of the row
    /// `key`.
    fn touches(&self, key: &str, column: &str) -> bool {
        self.named.contains(key)
            && (self.whole.contains(key)
                || self
                    .columns
                    .get(key)
                    .is_none_or(|columns| columns.contains(column)))
    }

    /// Whether these history rows changed the row `key` itself, not only
    /// named it, as a merge into a status names the status it merges into
    /// (seed 600607 of #268's later-share model).
    fn changed(&self, key: &str) -> bool {
        self.whole.contains(key)
            || self
                .columns
                .get(key)
                .is_some_and(|columns| !columns.is_empty())
    }

    /// Names the rows `keys` whole.
    fn whole<'a>(&mut self, keys: impl IntoIterator<Item = &'a String>) {
        for key in keys {
            self.named.insert(key.clone());
            self.whole.insert(key.clone());
        }
    }

    /// Names the rows `keys` by the columns `columns` of them.
    fn by_columns<'a>(&mut self, keys: impl IntoIterator<Item = &'a String>, columns: &[&str]) {
        for key in keys {
            self.named.insert(key.clone());
            self.columns
                .entry(key.clone())
                .or_default()
                .extend(columns.iter().map(|column| (*column).to_owned()));
        }
    }
}

/// The keys of the transitions of the workflow `workflow` from the status
/// keyed `from`, any status when none, to the one keyed `to`, that `side`
/// or `other` holds.
fn transitions_between(
    side: &Side,
    other: &Side,
    workflow: &str,
    from: Option<&str>,
    to: &str,
) -> Vec<String> {
    let mut found = Vec::new();
    for each in [side, other] {
        for transition in each.named.get("transitions").into_iter().flatten() {
            let held = |column: &str| transition.held.get(column).and_then(Value::as_str);
            if held("workflow_id") == Some(workflow)
                && held("from_status_id") == from
                && held("to_status_id") == Some(to)
                && !found.contains(&transition.key)
            {
                found.push(transition.key.clone());
            }
        }
    }
    found
}

/// The keys of every status and transition of the workflow `workflow`
/// that `side` or `other` holds.
fn parts_of(side: &Side, other: &Side, workflow: &str) -> Vec<String> {
    let mut found = Vec::new();
    for each in [side, other] {
        for table in ["statuses", "transitions"] {
            for row in each.named.get(table).into_iter().flatten() {
                if row.held.get("workflow_id").and_then(Value::as_str) == Some(workflow)
                    && !found.contains(&row.key)
                {
                    found.push(row.key.clone());
                }
            }
        }
    }
    found
}

/// What the history rows `rows` of `side` name, by key: the rows they
/// reference, and those a history row stands for without referencing them:
/// for a change of a workflow, the workflow, named by its name once it's
/// deleted, and the statuses and transitions the change touches, each by
/// its names, all of them for a deletion (round 8 of #268's review,
/// R8-H2); a friction policy for an event of its scope and kind; and a
/// friction key for an occurrence or settlement of it. `other` is the
/// other side, which holds a row this side removed (round 7 of #268's
/// review). `own_rows` are the history rows only `side` holds, whose
/// renames name each status by the name it holds now.
fn named_by(
    side: &Side,
    other: &Side,
    rows: &BTreeSet<(String, usize)>,
    own_rows: &BTreeSet<(String, usize)>,
) -> Story {
    let mut story = Story::default();
    let renames = renames_of(side, own_rows);
    for (table, at) in rows {
        let Some(row) = side.named.get(table).and_then(|named| named.get(*at)) else {
            continue;
        };
        if RECORDING.contains(&table.as_str()) {
            if let Some(key) = row.held.get("key_id").and_then(Value::as_str) {
                story.whole([&key.to_owned()]);
            }
            continue;
        }
        if table == "entry_versions" || !crate::schema::HISTORY_TABLES.contains(&table.as_str()) {
            continue;
        }
        for (column, value) in &row.held {
            if table == "workflow_changes" && column == "workflow_id" {
                // The change itself says what of the workflow it changed.
                continue;
            }
            if let Some(key) = value.as_str().filter(|key| key.starts_with("g:")) {
                story.whole([&key.to_owned()]);
            }
        }
        match table.as_str() {
            "workflow_changes" => {
                workflow_change(side, other, row, (when_of(row), *at), &renames, &mut story)
            }
            "friction_policy_events" => {
                for each in [side, other] {
                    for policy in each.named.get("friction_policies").into_iter().flatten() {
                        if policy.held.get("scope") == row.held.get("scope")
                            && policy.held.get("kind") == row.held.get("kind")
                        {
                            story.whole([&policy.key]);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    story
}

/// When the history row `row` was written, for ordering a side's changes.
fn when_of(row: &Named) -> String {
    row.held
        .get("changed_at")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// A removal or merge of a status the workspace made since the share: its
/// workflow's key, the names of the status it took away and of the one its
/// entries went to, and their keys when the change records them.
struct OurRemoval {
    workflow: String,
    from: String,
    to: String,
    from_key: Option<String>,
    to_key: Option<String>,
}

/// A status's rename among a side's history rows: when, its row, its
/// workflow's key, and its names before and after.
struct Rename {
    at: (String, usize),
    workflow: String,
    from: String,
    to: String,
}

/// The status renames among `side`'s history rows `rows`, in the order it
/// made them.
fn renames_of(side: &Side, rows: &BTreeSet<(String, usize)>) -> Vec<Rename> {
    let mut found: Vec<Rename> = rows
        .iter()
        .filter(|(table, _)| table == "workflow_changes")
        .filter_map(|(table, at)| {
            let row = side.named.get(table)?.get(*at)?;
            let change: Value = row
                .held
                .get("change")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str(text).ok())?;
            (change.get("action").and_then(Value::as_str) == Some("rename_status")).then_some(())?;
            let text = |field: &str| change.get(field).and_then(Value::as_str).map(str::to_owned);
            Some(Rename {
                at: (when_of(row), *at),
                workflow: row
                    .held
                    .get("workflow_id")
                    .and_then(Value::as_str)?
                    .to_owned(),
                from: text("from")?,
                to: text("to")?,
            })
        })
        .collect();
    found.sort_by(|a, b| a.at.cmp(&b.at));
    found
}

/// The name the status named `name` in the workflow `workflow` at the
/// change `at` holds now: followed through each rename the side made of it
/// since (round 10 of #268's review, R10-M4).
fn name_now(renames: &[Rename], workflow: &str, name: &str, at: &(String, usize)) -> String {
    let mut name = name.to_owned();
    for rename in renames.iter().filter(|rename| rename.at > *at) {
        if rename.workflow == workflow && rename.from.eq_ignore_ascii_case(&name) {
            name = rename.to.clone();
        }
    }
    name
}

/// What the change of a workflow `row`, made at `at`, names, removes and
/// moves, into `story`, by the global IDs it records of the rows it
/// touched, and the names its moves send entries to as they're named now,
/// as its side renamed them since (`renames`). A change that lacks an ID
/// its judgement needs, as one from before schema 15 the migration
/// couldn't resolve, names nothing and decides nothing, by name or
/// otherwise: it's unsure (ADR 0030; round 12 of #268's review).
fn workflow_change(
    side: &Side,
    other: &Side,
    row: &Named,
    at: (String, usize),
    renames: &[Rename],
    story: &mut Story,
) {
    let written: Value = row
        .held
        .get("change")
        .and_then(Value::as_str)
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or(Value::Null);
    let ids = written.get("ids").cloned().unwrap_or(Value::Null);
    let id_of = |field: &str| {
        ids.get(field)
            .and_then(Value::as_str)
            .map(|gid| format!("g:{gid}"))
    };
    let action = written.get("action").and_then(Value::as_str);
    // The workflow: the one it records, else the one its row names while it
    // stands; a deleted workflow's row from before schema 15 names neither.
    let Some(workflow) = id_of("workflow").or_else(|| {
        row.held
            .get("workflow_id")
            .and_then(Value::as_str)
            .map(str::to_owned)
    }) else {
        story.unsure_rows.insert(at.1);
        story.unsure_everywhere = true;
        return;
    };
    let given = |field: &str| written.get(field).is_some_and(|value| !value.is_null());
    let all_transitions = ids.get("transitions").is_some_and(Value::is_array);
    let from_any = written
        .get("from")
        .and_then(Value::as_str)
        .is_none_or(|from| from == "any");
    let judged = match action {
        Some("add_status" | "set_status" | "rename_status") => id_of("status").is_some(),
        Some("remove_status") => {
            id_of("status").is_some()
                && (!given("move_to") || id_of("move_to").is_some())
                && all_transitions
        }
        // The marks a merge kept, named only by name before round 13 of
        // #268's review, need their IDs once it kept any.
        Some("merge_status") => {
            id_of("from").is_some()
                && id_of("into").is_some()
                && all_transitions
                && (ids.get("kept_requires_reason").is_some_and(Value::is_array)
                    || written
                        .get("kept_requires_reason")
                        .and_then(Value::as_array)
                        .is_none_or(Vec::is_empty))
        }
        Some("add_transition" | "set_transition" | "remove_transition") => {
            id_of("transition").is_some()
                || (id_of("to").is_some() && (from_any || id_of("from").is_some()))
        }
        _ => true,
    };
    if !judged {
        story.unsure_rows.insert(at.1);
        story.unsure_workflows.insert(workflow);
        return;
    }
    let keys = |field: &str| id_of(field).into_iter().collect::<Vec<String>>();
    let name_of = |field: &str| {
        written
            .get(field)
            .and_then(Value::as_str)
            .map(|name| name_now(renames, &workflow, name, &at))
            .unwrap_or_default()
    };
    let workflow_columns: &[&str] = match action {
        Some("rename") => &["name"],
        Some(
            "move_entries" | "add_status" | "set_status" | "rename_status" | "remove_status"
            | "merge_status" | "add_transition" | "set_transition" | "remove_transition",
        ) => &[],
        _ => {
            story.whole([&workflow]);
            &[]
        }
    };
    story.by_columns([&workflow], workflow_columns);
    // The transitions a status's removal or merge took away with it, as it
    // records them, so one the other side added to the status since isn't
    // among them.
    let cascaded = || -> Vec<String> {
        ids.get("transitions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|gid| format!("g:{gid}"))
            .collect()
    };
    match action {
        Some("create") => {
            story.added.insert(workflow.clone());
        }
        Some("rename" | "move_entries") => {}
        Some("add_status") => {
            let added = keys("status");
            story.added.extend(added.iter().cloned());
            story.whole(&added);
        }
        Some("set_status") => {
            let set = |field: &str| given(field);
            let mut columns = Vec::new();
            for (field, column) in [
                ("group", "status_group"),
                ("needs_human", "needs_human"),
                ("requires_reason", "requires_reason"),
                ("check_within", "check_within_secs"),
                ("position", "position"),
            ] {
                if set(field) {
                    columns.push(column);
                }
            }
            if written.get("clear_check_within") == Some(&Value::Bool(true)) {
                columns.push("check_within_secs");
            }
            let statuses = keys("status");
            for key in &statuses {
                let values = story.values.entry(key.clone()).or_default();
                if let Some(group) = written.get("group").filter(|group| group.is_string()) {
                    values.insert("status_group".to_owned(), group.clone());
                }
                for flag in ["needs_human", "requires_reason"] {
                    if let Some(on) = written.get(flag).and_then(Value::as_bool) {
                        values.insert(flag.to_owned(), Value::from(i64::from(on)));
                    }
                }
            }
            story.by_columns(&statuses, &columns);
        }
        Some("rename_status") => {
            let renamed = keys("status");
            if let Some(to) = written.get("to").filter(|to| to.is_string()) {
                for key in &renamed {
                    story
                        .values
                        .entry(key.clone())
                        .or_default()
                        .insert("name".to_owned(), to.clone());
                }
            }
            story.by_columns(&renamed, &["name"]);
        }
        Some("remove_status") => {
            let removed = keys("status");
            if given("move_to") {
                for key in &removed {
                    story.moved.insert(
                        key.clone(),
                        (workflow.clone(), name_of("move_to"), id_of("move_to")),
                    );
                }
            }
            let gone = cascaded();
            story.whole(removed.iter().chain(&gone));
            story.removed.extend(removed.into_iter().chain(gone));
        }
        Some("merge_status") => {
            let removed = keys("from");
            for key in &removed {
                story.moved.insert(
                    key.clone(),
                    (workflow.clone(), name_of("into"), id_of("into")),
                );
            }
            let gone = cascaded();
            let into = keys("into");
            story.by_columns(&into, &[]);
            // The transitions whose reason mark the merge kept, as it
            // records them: a redirected one folded into one the status it
            // merges into already has, or one redirected into it carrying
            // the merged status's mark (round 12 of #268's review, seed
            // 901364). No other mark of the status changed (round 13).
            let folded: Vec<String> = ids
                .get("kept_requires_reason")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|gid| format!("g:{gid}"))
                .filter(|key| !gone.contains(key))
                .collect();
            story.by_columns(&folded, &["requires_reason"]);
            story.whole(removed.iter().chain(&gone));
            story.removed.extend(removed.into_iter().chain(gone));
        }
        Some(action @ ("add_transition" | "set_transition" | "remove_transition")) => {
            let found = match id_of("transition") {
                Some(key) => vec![key],
                None => transitions_between(
                    side,
                    other,
                    &workflow,
                    id_of("from").as_deref(),
                    &id_of("to").unwrap_or_default(),
                ),
            };
            match action {
                "set_transition" => story.by_columns(&found, &["requires_reason"]),
                "add_transition" => {
                    story.added.extend(found.iter().cloned());
                    story.whole(&found);
                }
                _ => {
                    story.whole(&found);
                    story.removed.extend(found);
                }
            }
        }
        action => {
            // A deletion, or a change this doesn't know: the whole
            // workflow.
            let parts = parts_of(side, other, &workflow);
            story.whole(&parts);
            if action == Some("delete") {
                story.removed.insert(workflow.clone());
                story.removed.extend(parts);
            }
        }
    }
}

/// Works out what `snapshot`, a later share numbered `number` that the
/// machine with global ID `writer` wrote, holds beyond the workspace here,
/// and how a redo merges it; none when the workspace isn't here.
fn plan(
    conn: &Connection,
    snapshot: &WorkspaceSnapshot,
    number: i64,
    writer: &str,
) -> Result<Option<Plan>> {
    let Some(gid) = snapshot.workspace_gid() else {
        return Ok(None);
    };
    let Some(workspace_id) = workspace(conn, gid)? else {
        return Ok(None);
    };
    let ours = Side::new(
        conn,
        rows_here(conn, workspace_id)?,
        machines_here(conn)?,
        own_key(conn)?,
    )?;
    let theirs = Side::new(
        conn,
        rows_of(snapshot),
        machines_of(conn, snapshot)?,
        Some(key_of(conn, writer)?),
    )?;
    // A share put back has all it needs itself, or doesn't go back.
    let putting_back = number == PUT_BACK;
    let below = if putting_back { i64::MIN } else { number };
    let covered = covered(conn, workspace_id, below)?;
    let own = crate::sync::identity::own(conn, writer)?;
    // The share's rows the workspace lacks, and no earlier share holds.
    let mut lacked: BTreeSet<(String, usize)> = BTreeSet::new();
    for (table, named) in &theirs.named {
        let mut here: BTreeMap<&str, usize> = BTreeMap::new();
        for row in ours.named.get(table).into_iter().flatten() {
            *here.entry(row.key.as_str()).or_default() += 1;
        }
        let earlier = covered.keys.get(table);
        for (at, row) in named.iter().enumerate() {
            match here.get_mut(row.key.as_str()) {
                Some(count) if *count > 0 => *count -= 1,
                _ if earlier.is_some_and(|keys| keys.contains_key(&row.key)) => {}
                _ => {
                    lacked.insert((table.clone(), at));
                }
            }
        }
    }
    // The workspace's rows the share lacks.
    let ours_only: BTreeSet<(String, usize)> = ours
        .named
        .iter()
        .flat_map(|(table, named)| {
            let keys = theirs.keys(table);
            named
                .iter()
                .enumerate()
                .filter(move |(_, row)| !keys.contains(row.key.as_str()))
                .map(|(at, _)| (table.clone(), at))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut changes = Vec::new();
    let mut entries = Vec::new();
    // The entries both hold, by the share's row ID: their checklists and
    // links are theirs to decide.
    let both_held: BTreeSet<i64> = theirs
        .named
        .get("entries")
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, row)| ours.find("entries", &row.key).is_some())
        .filter_map(|(at, _)| theirs.rows("entries").id(at))
        .collect();
    // Entries both hold that the share changed, field by field against the
    // newest version both hold.
    let their_versions = theirs.keys("entry_versions");
    let their_side_effects = side_effect_ops(&theirs, false);
    // A redo writes, under its share's operation, a version of what the
    // entry holds once merged, its own workflow changes' side effects
    // included: the versions it took name the moves (R10-M5).
    let mut our_side_effects = side_effect_ops(&ours, true);
    let redone = {
        let mut stmt = conn.prepare(
            "SELECT op FROM sync_conflicts
              WHERE workspace_id = ?1 AND code = 'WORKSPACE_SHARED_FIRST'",
        )?;
        stmt.query_map([workspace_id], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<BTreeSet<_>>>()?
    };
    our_side_effects.extend(redone.iter().cloned());
    // What `setters`, versions the share lacks, changed too, as this
    // machine's own share is put back. Whether a version is its own, and so
    // newer than the share, is by who wrote it and that the share lacks it,
    // never by a time. A redo writes the version of a clash it kept, which
    // sets nothing.
    let both_changed = |here: &Value, setters: &[&&Version]| {
        (putting_back && !setters.is_empty()).then(|| Both {
            here: here.clone(),
            set: setters.iter().map(|version| version.at).collect(),
            own: setters.iter().any(|version| {
                let wrote = version.written_on.as_ref();
                wrote.is_some_and(|machine| own.contains(machine))
                    && version.op.as_ref().is_none_or(|op| !redone.contains(op))
            }),
        })
    };
    for (at, row) in theirs
        .named
        .get("entries")
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some(mine) = ours.find("entries", &row.key) else {
            continue;
        };
        let (Some(their_id), Some(our_id)) =
            (theirs.rows("entries").id(at), ours.rows("entries").id(mine))
        else {
            continue;
        };
        let their_list = versions(&theirs, their_id);
        let new: Vec<&Version> = their_list
            .iter()
            .filter(|version| lacked.contains(&("entry_versions".to_owned(), version.at)))
            .collect();
        if new.is_empty() {
            continue;
        }
        let our_list = versions(&ours, our_id);
        let ours_new: Vec<&Version> = our_list
            .iter()
            .filter(|version| !their_versions.contains(ours.key("entry_versions", version.at)))
            .collect();
        let base = their_list
            .iter()
            .rfind(|version| !lacked.contains(&("entry_versions".to_owned(), version.at)));
        let (Some(their_last), Some(our_last)) = (their_list.last(), our_list.last()) else {
            continue;
        };
        let what = format!(
            "e{}",
            ours.rows("entries")
                .value(mine, "number")
                .and_then(Value::as_i64)
                .unwrap_or(0)
        );
        let mut take = BTreeSet::new();
        let mut clashes = Vec::new();
        let mut both = BTreeMap::new();
        let fields = crate::version::FIELDS
            .iter()
            .copied()
            .chain([HUMAN_NOTE])
            .filter(|field| !DERIVED.contains(field));
        for field in fields {
            let (share, here) = (their_last.field(field), our_last.field(field));
            // An entry's workflow and status are judged by the versions
            // that moved it, never one a workflow change wrote as a side
            // effect (R10-M5).
            let moved = matches!(field, "workflow" | "status");
            // Its workflow and status are the rows the entry names, by
            // global ID: a version names them by name, which another row
            // may hold since (seed 601404 of #268's later-share model).
            let same = if moved {
                let column = if field == "status" {
                    "status_id"
                } else {
                    "workflow_id"
                };
                theirs.named["entries"][at].held.get(column)
                    == ours.named["entries"][mine].held.get(column)
            } else {
                share == here
            };
            if same {
                continue;
            }
            let written = |version: &&&Version, side_effects: &BTreeSet<String>| {
                !moved
                    || version
                        .op
                        .as_ref()
                        .is_none_or(|op| !side_effects.contains(op))
            };
            let share_changed = if moved {
                new.iter()
                    .filter(|version| written(version, &their_side_effects))
                    .any(|version| {
                        their_list
                            .iter()
                            .rfind(|earlier| earlier.number < version.number)
                            .is_none_or(|before| before.field(field) != version.field(field))
                    })
            } else {
                base.is_none_or(|base| base.field(field) != share)
            };
            // The workspace changed it when a version only it holds did,
            // against the version before it: an earlier redo's version, and
            // a change back to the base after it, count, so a later redo
            // never writes the share's value over them (round 9 of #268's
            // review, R9-H1).
            let setters: Vec<&&Version> = ours_new
                .iter()
                .filter(|version| written(version, &our_side_effects))
                .filter(|version| {
                    let before = our_list
                        .iter()
                        .rfind(|earlier| earlier.number < version.number);
                    match before {
                        Some(before) => before.field(field) != version.field(field),
                        None => base.is_none_or(|base| base.field(field) != version.field(field)),
                    }
                })
                .collect();
            if !share_changed {
                continue;
            }
            let changed = both_changed(&here, &setters);
            // A status goes in only with its workflow.
            let fits = field != "status"
                || take.contains("workflow")
                || theirs.named["entries"][at].held.get("workflow_id")
                    == ours.named["entries"][mine].held.get("workflow_id");
            let goes_over = fits && changed.as_ref().is_some_and(|both| !both.own);
            let here_changed = !setters.is_empty() && !goes_over;
            both.extend(changed.map(|changed| (field.to_owned(), changed)));
            if here_changed {
                clashes.push((field.to_owned(), share.clone()));
            } else {
                take.insert(field.to_owned());
            }
            changes.push(Change {
                what: what.clone(),
                field: field.to_owned(),
                here,
                share,
                clash: here_changed,
                needs: Vec::new(),
                unsure: false,
            });
        }
        // The machine its step runs on, which no version records, judged by
        // the versions that set it: the share changed it when a version only
        // it holds changed the step or who takes it, and it clashes when one
        // only the workspace holds did too (round 7 of #268's review, H-A).
        let runs_on = |side: &Side, at: usize| {
            side.named["entries"][at]
                .held
                .get("runs_on")
                .cloned()
                .unwrap_or(Value::Null)
        };
        if new.iter().any(|version| version.names_step())
            && runs_on(&theirs, at) != runs_on(&ours, mine)
        {
            let setters: Vec<&&Version> = ours_new
                .iter()
                .filter(|version| version.names_step())
                .collect();
            let raw = |side: &Side, at: usize| {
                side.rows("entries")
                    .value(at, "runs_on")
                    .map_or(Value::Null, |value| side.machine_name(value))
            };
            let changed = both_changed(&raw(&ours, mine), &setters);
            let clash = !setters.is_empty() && changed.as_ref().is_none_or(|both| both.own);
            both.extend(changed.map(|changed| ("runs_on".to_owned(), changed)));
            if clash {
                clashes.push(("runs_on".to_owned(), raw(&theirs, at)));
            } else {
                take.insert("runs_on".to_owned());
            }
            changes.push(Change {
                what: what.clone(),
                field: "runs_on".to_owned(),
                here: raw(&ours, mine),
                share: raw(&theirs, at),
                clash,
                needs: Vec::new(),
                unsure: false,
            });
        }
        let highest = our_list.last().map_or(0, |version| version.number);
        let versions = new
            .iter()
            .enumerate()
            .map(|(index, version)| (version.at, highest + 1 + index as i64))
            .collect();
        entries.push(EntryMerge {
            theirs: at,
            ours: mine,
            take,
            versions,
            what,
            clashes,
            both,
        });
    }
    // An entry's checklist items and links are fields of the entries both
    // hold that own them, which their merges decide: a redo writes them
    // again when it takes the field, and otherwise the workspace's stand, as
    // ones it removed since. A link of entries only the share holds, as a
    // new entry blocked by a changed one, is added as any row (round 7, H-B).
    let takes_field = |entry: i64, field: &str| {
        entries.iter().any(|merge| {
            theirs.rows("entries").id(merge.theirs) == Some(entry) && merge.take.contains(field)
        })
    };
    let mut held_back: BTreeSet<(String, usize)> = BTreeSet::new();
    let items = theirs.rows("entry_checklist_items");
    for at in 0..items.rows.len() {
        if items
            .value(at, "entry_id")
            .and_then(Value::as_i64)
            .is_some_and(|entry| both_held.contains(&entry) && !takes_field(entry, "checklist"))
        {
            held_back.insert(("entry_checklist_items".to_owned(), at));
        }
    }
    let links = theirs.rows("links");
    let mut relinks = Vec::new();
    for at in 0..links.rows.len() {
        let kind = links
            .value(at, "kind")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let end = |column: &str| links.value(at, column).and_then(Value::as_i64);
        let ends = if kind == "related_to" {
            vec![end("entry_id"), end("target_id")]
        } else {
            vec![end("entry_id")]
        };
        let owners: Vec<i64> = ends
            .into_iter()
            .flatten()
            .filter(|entry| both_held.contains(entry))
            .collect();
        if owners.is_empty() {
            continue;
        }
        if owners.iter().any(|owner| takes_field(*owner, kind)) {
            relinks.push(at);
        } else {
            held_back.insert(("links".to_owned(), at));
        }
    }
    // What the history rows each side alone holds name.
    let theirs_story = named_by(&theirs, &ours, &lacked, &lacked);
    // The share's rows the workspace lacks, as found, for judging one of
    // its history rows alone below.
    let lacked_rows = lacked.clone();
    let ours_story = named_by(&ours, &theirs, &ours_only, &ours_only);
    let (theirs_named, ours_named) = (&theirs_story.named, &ours_story.named);
    // A removable row the workspace removed since isn't added back; when
    // the share changed it too, that's a clash (round 8 of #268's review,
    // R8-H2).
    for (table, at) in &lacked {
        if judged(table) == Some(Judge::Removable) {
            let key = theirs.key(table, *at);
            if ours_story.removed.contains(key)
                || (ours_named.contains(key) && !theirs_named.contains(key))
            {
                held_back.insert((table.clone(), *at));
                if theirs_named.contains(key) {
                    changes.push(Change {
                        what: theirs.label(table, *at),
                        field: "removed".to_owned(),
                        here: Value::from("removed"),
                        share: Value::from("held"),
                        clash: true,
                        needs: Vec::new(),
                        unsure: false,
                    });
                }
            }
        }
    }
    // The workflow or status the workspace removed, as the workspace
    // stands for it now: a workflow by one of its name; a status by the
    // status its removal moved its entries to, else by one of its name, in
    // its workflow as here (round 8 of #268's review, R8-H3).
    let workflow_here = |key: &str| -> Option<usize> {
        ours.find("workflows", key).or_else(|| {
            let name = theirs
                .named
                .get("workflows")?
                .iter()
                .find(|workflow| workflow.key == key)?
                .held
                .get("name")?;
            ours.named
                .get("workflows")?
                .iter()
                .position(|workflow| workflow.held.get("name") == Some(name))
        })
    };
    // The workspace's removals and merges of statuses since the share, in
    // the order it made them: the workflow's key, the status's name, and
    // the name of the status its entries went to.
    let our_removals: Vec<OurRemoval> = {
        let mut found: Vec<(String, usize, OurRemoval)> = ours_only
            .iter()
            .filter(|(table, _)| table == "workflow_changes")
            .filter_map(|(_, at)| {
                let held = &ours.named["workflow_changes"][*at].held;
                let change: Value = held
                    .get("change")
                    .and_then(Value::as_str)
                    .and_then(|text| serde_json::from_str(text).ok())?;
                let text =
                    |field: &str| change.get(field).and_then(Value::as_str).map(str::to_owned);
                let id_of = |field: &str| {
                    change
                        .get("ids")
                        .and_then(|ids| ids.get(field))
                        .and_then(Value::as_str)
                        .map(|gid| format!("g:{gid}"))
                };
                let (from, to, from_key, to_key) = match change
                    .get("action")
                    .and_then(Value::as_str)?
                {
                    "remove_status" => (
                        text("status")?,
                        text("move_to")?,
                        id_of("status"),
                        id_of("move_to"),
                    ),
                    "merge_status" => (text("from")?, text("into")?, id_of("from"), id_of("into")),
                    _ => return None,
                };
                let workflow = id_of("workflow").or_else(|| {
                    held.get("workflow_id")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })?;
                let when = held
                    .get("changed_at")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                Some((
                    when,
                    *at,
                    OurRemoval {
                        workflow,
                        from,
                        to,
                        from_key,
                        to_key,
                    },
                ))
            })
            .collect();
        found.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        found.into_iter().map(|(_, _, removal)| removal).collect()
    };
    let mut mapped: BTreeMap<(String, usize), usize> = BTreeMap::new();
    for (table, at) in &held_back {
        let row = &theirs.named[table][*at];
        let here = match table.as_str() {
            "workflows" => workflow_here(&row.key),
            "statuses" => row
                .held
                .get("workflow_id")
                .and_then(Value::as_str)
                .and_then(workflow_here)
                .and_then(|workflow| {
                    let workflow = ours.key("workflows", workflow);
                    let named = |name: &str| {
                        ours.named.get("statuses")?.iter().position(|status| {
                            status.held.get("workflow_id").and_then(Value::as_str) == Some(workflow)
                                && status.held.get("name").and_then(Value::as_str) == Some(name)
                        })
                    };
                    // A status its move went to that the workspace removed
                    // too sends them on, through that removal's or merge's
                    // own move, by name and in the order the workspace made
                    // them, until one is here: a status only the workspace
                    // added, and removed, included (round 9 of #268's
                    // review, R9-M2; round 10, R10-M2).
                    // A status the workspace's change records the key of
                    // is followed by key, so a name another status took
                    // since never stands for it (ADR 0030).
                    let mut moved_to = None;
                    if let Some((flow, first, first_key)) = ours_story.moved.get(&row.key) {
                        let (mut to, mut to_key) = (first.clone(), first_key.clone());
                        let mut after = our_removals.iter().position(|removal| {
                            removal.workflow == *flow
                                && match &removal.from_key {
                                    Some(key) => *key == row.key,
                                    None => removal.to.eq_ignore_ascii_case(&to),
                                }
                        });
                        let mut hops = 0;
                        loop {
                            let here = match &to_key {
                                Some(key) => ours.find("statuses", key),
                                None => named(&to),
                            };
                            if let Some(here) = here {
                                moved_to = Some(here);
                                break;
                            }
                            hops += 1;
                            let next = our_removals.iter().enumerate().find(|(index, removal)| {
                                after.is_none_or(|after| *index > after)
                                    && removal.workflow == *flow
                                    && match (&to_key, &removal.from_key) {
                                        (Some(to_key), Some(from_key)) => to_key == from_key,
                                        _ => removal.from.eq_ignore_ascii_case(&to),
                                    }
                            });
                            match next {
                                Some((index, removal)) if hops <= our_removals.len() => {
                                    after = Some(index);
                                    to = removal.to.clone();
                                    to_key = removal.to_key.clone();
                                }
                                _ => break,
                            }
                        }
                    }
                    moved_to
                        .or_else(|| row.held.get("name").and_then(Value::as_str).and_then(named))
                }),
            _ => None,
        };
        if let Some(here) = here {
            mapped.insert((table.clone(), *at), here);
        }
    }
    // A workflow the share added that an earlier redo took to stand for a
    // row here by name stands for it still, whatever the workspace renamed
    // that row since: the share's history rows of it that redo wrote name
    // that row here, and record the share's workflow by its global ID
    // (round 12 of #268's review, L1).
    for row in ours.named.get("workflow_changes").into_iter().flatten() {
        let Some(recorded) = row
            .held
            .get("change")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .and_then(|change| {
                change
                    .get("ids")?
                    .get("workflow")?
                    .as_str()
                    .map(|gid| format!("g:{gid}"))
            })
        else {
            continue;
        };
        if ours.find("workflows", &recorded).is_some() {
            continue;
        }
        // One whose row here the workspace deleted since, its history rows
        // naming none, stays out, as a removal the workspace made (seed
        // 740761 of #268's later-share model).
        let Some(standing) = row.held.get("workflow_id").and_then(Value::as_str) else {
            if let Some(share_at) = theirs.find("workflows", &recorded)
                && lacked.contains(&("workflows".to_owned(), share_at))
            {
                held_back.insert(("workflows".to_owned(), share_at));
            }
            continue;
        };
        if standing == recorded {
            continue;
        }
        let (Some(share_at), Some(here)) = (
            theirs.find("workflows", &recorded),
            ours.find("workflows", standing),
        ) else {
            continue;
        };
        if lacked.contains(&("workflows".to_owned(), share_at)) {
            held_back.insert(("workflows".to_owned(), share_at));
            mapped
                .entry(("workflows".to_owned(), share_at))
                .or_insert(here);
        }
    }
    // The global IDs judging a change needs (ADR 0030; round 12 of #268's
    // review): a workflow change of either side's that lacks them, as one a
    // build before schema 15 wrote and the migration couldn't resolve,
    // decides nothing of its workflow, by name or otherwise. The
    // workspace's write stands, and the share's change, its history rows
    // included, is held back and listed as unsure, for a redo to keep as
    // here, as a clash, or a drop to let go. A workflow the workspace
    // doesn't hold has nothing here to judge the share's change of it
    // against, nor has a row the share's change records adding.
    let share_unsure = |workflow: Option<&str>| {
        theirs_story.unsure_of(workflow)
            && workflow.is_some_and(|workflow| ours.find("workflows", workflow).is_some())
    };
    let unsure_in =
        |workflow: Option<&str>| share_unsure(workflow) || ours_story.unsure_of(workflow);
    let workflow_of = |side: &Side, table: &str, at: usize| -> Option<String> {
        let row = side.named.get(table)?.get(at)?;
        match table {
            "workflows" => Some(row.key.clone()),
            "statuses" | "transitions" => row.held.get("workflow_id")?.as_str().map(str::to_owned),
            _ => None,
        }
    };
    let mut unsure: BTreeSet<(String, usize)> = BTreeSet::new();
    for (table, at) in &lacked {
        if held_back.contains(&(table.clone(), *at)) {
            continue;
        }
        let holds = match table.as_str() {
            "workflow_changes" => {
                theirs_story.unsure_rows.contains(at) && {
                    let row = &theirs.named[table][*at];
                    let workflow = row
                        .held
                        .get("change")
                        .and_then(Value::as_str)
                        .and_then(|text| serde_json::from_str::<Value>(text).ok())
                        .and_then(|change| {
                            change
                                .get("ids")?
                                .get("workflow")?
                                .as_str()
                                .map(|gid| format!("g:{gid}"))
                        })
                        .or_else(|| {
                            row.held
                                .get("workflow_id")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                        });
                    workflow.is_none() || unsure_in(workflow.as_deref())
                }
            }
            "workflows" | "statuses" | "transitions" => {
                let workflow = workflow_of(&theirs, table, *at);
                !theirs_story.added.contains(theirs.key(table, *at))
                    && !workflow
                        .as_ref()
                        .is_some_and(|workflow| theirs_story.added.contains(workflow))
                    && unsure_in(workflow.as_deref())
            }
            _ => false,
        };
        if holds {
            unsure.insert((table.clone(), *at));
        }
    }
    // A row naming one held back as unsure is held back with it.
    with_unsure_references(conn, &theirs, &lacked, &held_back, &mut unsure)?;
    relinks.retain(|at| !unsure.contains(&("links".to_owned(), *at)));
    // The operations of the share's removals, merges and deletions in a
    // workflow it can't judge, which moved entries as a side effect.
    let unsure_moves: BTreeSet<String> = lacked
        .iter()
        .filter(|(table, _)| table == "workflow_changes")
        .filter_map(|(table, at)| {
            let row = &theirs.named[table][*at];
            let change: Value = row
                .held
                .get("change")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str(text).ok())?;
            let moves = matches!(
                change.get("action").and_then(Value::as_str),
                Some("delete" | "remove_status" | "merge_status")
            );
            let workflow = change
                .get("ids")
                .and_then(|ids| ids.get("workflow"))
                .and_then(Value::as_str)
                .map(|gid| format!("g:{gid}"))
                .or_else(|| {
                    row.held
                        .get("workflow_id")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                });
            (moves && (workflow.is_none() || unsure_in(workflow.as_deref())))
                .then(|| theirs.rows(table).value(*at, "op"))
                .flatten()
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    // An entry's move a redo would take that one of those made, and a field
    // of it naming a row held back as unsure, is kept as here, an unsure
    // clash, the entry's versions held back with it. The keys of the rows
    // whose values or removals a redo keeps as unsure.
    let mut withheld: BTreeSet<String> = BTreeSet::new();
    let entry_refs = references(conn, "entries")?;
    keep_unsure_entry_fields(
        &theirs,
        &entry_refs,
        &unsure,
        &unsure_moves,
        &mut entries,
        &mut changes,
        &mut withheld,
    );
    // A session runs on another machine only once a resume moves it there,
    // which its event records: the share moved one when an event only it
    // holds says so (round 8 of #268's review, R8-L5).
    let moved_sessions: BTreeSet<&str> = lacked
        .iter()
        .filter(|(table, _)| table == "session_events")
        .filter_map(|(table, at)| theirs.named[table].get(*at))
        .filter(|event| {
            event
                .held
                .get("details")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .is_some_and(|details| details.get(crate::session::MOVED_TO).is_some())
        })
        .filter_map(|event| event.held.get("session_id").and_then(Value::as_str))
        .collect();
    let mut takes = Vec::new();
    // The rows both hold that the share holds otherwise, by table, index
    // there and index here.
    let mut compared: Vec<(String, usize, usize)> = Vec::new();
    for (table, named) in &theirs.named {
        if table == "entries" || table == "workspaces" {
            continue;
        }
        for (at, row) in named.iter().enumerate() {
            if row.key.starts_with("c:") {
                continue;
            }
            let Some(mine) = ours.find(table, &row.key) else {
                continue;
            };
            let here = &ours.named[table][mine].held;
            if *here == row.held {
                continue;
            }
            let earlier = (
                table.clone(),
                row.key.clone(),
                serde_json::to_string(&row.held)?,
            );
            if covered.held.contains(&earlier) {
                continue;
            }
            let is_settled = |held: &BTreeMap<String, Value>| {
                held.get("settled_at").is_some_and(|at| !at.is_null())
            };
            let settling = settles(table);
            let settled = settling && !is_settled(here) && is_settled(&row.held);
            // Both settled it, otherwise: a clash, which a redo leaves as
            // here and `sync show` keeps listing (round 6 of #268's review,
            // L-4).
            let settled_otherwise = settling && is_settled(here) && is_settled(&row.held);
            // A status or transition of a workflow a change of either side's
            // can't judge is kept as here, each value the share holds
            // otherwise listed as unsure, a clash (ADR 0030).
            let workflow = row.held.get("workflow_id").and_then(Value::as_str);
            let unsure_row =
                matches!(table.as_str(), "statuses" | "transitions") && unsure_in(workflow);
            let recorded =
                theirs_named.contains(&row.key) || (unsure_row && share_unsure(workflow));
            if !settled && !settled_otherwise && !recorded {
                continue;
            }
            compared.push((table.clone(), at, mine));
            let row_clash = settled_otherwise || (!settled && ours_named.contains(&row.key));
            let what = if settles(table) {
                theirs.checkpoint_id(table, at)
            } else {
                theirs.label(table, at)
            };
            let mut columns = Vec::new();
            for (column, value) in &row.held {
                let mine = here.get(column).cloned().unwrap_or(Value::Null);
                if mine == *value
                    || (table == "sessions"
                        && column == "machine_id"
                        && !moved_sessions.contains(row.key.as_str()))
                {
                    continue;
                }
                // A column only the share changed is its to take, though the
                // workspace changed another column of the row: a status's
                // setting, say, that the workspace renamed (seed 300294 of
                // #268's later-share model).
                let clash = unsure_row
                    || (row_clash
                        && (settled_otherwise
                            || ours_story.touches(&row.key, column)
                            || !theirs_story.touches(&row.key, column)));
                changes.push(Change {
                    what: what.clone(),
                    field: column.clone(),
                    here: mine,
                    share: value.clone(),
                    clash,
                    needs: Vec::new(),
                    unsure: unsure_row,
                });
                if unsure_row {
                    withheld.insert(row.key.clone());
                } else if !clash {
                    columns.push(column.clone());
                }
            }
            if !unsure_row && (!row_clash || !columns.is_empty()) {
                takes.push(Take {
                    table: table.clone(),
                    theirs: at,
                    ours: mine,
                    columns,
                });
            }
        }
    }
    // The workspace's settings and name, each named by a setting or rename
    // row (round 6 of #268's review, M-1).
    let settings_named = |side: &Side, rows: &BTreeSet<(String, usize)>| {
        let mut found = BTreeSet::new();
        for (table, at) in rows {
            match table.as_str() {
                "workspace_setting_events" => {
                    if let Some(setting) = side.named[table][*at]
                        .held
                        .get("setting")
                        .and_then(Value::as_str)
                    {
                        found.insert(setting.to_owned());
                    }
                }
                "workspace_renames" => {
                    found.insert("name".to_owned());
                }
                _ => {}
            }
        }
        found
    };
    let theirs_settings = settings_named(&theirs, &lacked);
    let ours_settings = settings_named(&ours, &ours_only);
    if let (Some(row), Some(mine)) = (
        theirs
            .named
            .get("workspaces")
            .and_then(|named| named.first()),
        ours.named.get("workspaces").and_then(|named| named.first()),
    ) {
        let mut columns = Vec::new();
        for setting in &theirs_settings {
            let (Some(share), Some(here)) = (row.held.get(setting), mine.held.get(setting)) else {
                continue;
            };
            if share == here {
                continue;
            }
            let clash = ours_settings.contains(setting);
            if !clash {
                columns.push(setting.clone());
            }
            changes.push(Change {
                what: "workspace".to_owned(),
                field: setting.clone(),
                here: here.clone(),
                share: share.clone(),
                clash,
                needs: Vec::new(),
                unsure: false,
            });
        }
        if !columns.is_empty() {
            takes.push(Take {
                table: "workspaces".to_owned(),
                theirs: 0,
                ours: 0,
                columns,
            });
        }
    }
    // The workspace's rows the share removed, whose judge it holds: a redo
    // removes each, unless the workspace changed it too, a clash, or a row
    // here still names it, which leaves it.
    let moved: BTreeSet<i64> = entries
        .iter()
        .filter(|merge| merge.take.contains("status") || merge.take.contains("workflow"))
        .filter_map(|merge| ours.rows("entries").id(merge.ours))
        .collect();
    let mut deletes: Vec<(String, usize)> = Vec::new();
    let mut removing: BTreeSet<(String, i64)> = BTreeSet::new();
    // The keys of the rows whose removal by the share a redo keeps as a
    // clash.
    let mut kept_removed: BTreeSet<String> = BTreeSet::new();
    for table in removable() {
        let keys = theirs.keys(table);
        for (at, row) in ours.named.get(table).into_iter().flatten().enumerate() {
            if keys.contains(row.key.as_str()) {
                continue;
            }
            // A row of a workflow a change of either side's can't judge is
            // kept, its removal listed as unsure; the share's unsure change
            // of it may be the removal, which names no row, so each row of
            // the workflow the share lacks is, but one the workspace's
            // change records adding (ADR 0030).
            let workflow = workflow_of(&ours, table, at);
            let unsure_row = matches!(table, "workflows" | "statuses" | "transitions")
                && unsure_in(workflow.as_deref());
            if !theirs_named.contains(&row.key)
                && !(unsure_row
                    && share_unsure(workflow.as_deref())
                    && !ours_story.added.contains(&row.key))
            {
                continue;
            }
            let clash = unsure_row || ours_story.changed(&row.key);
            changes.push(Change {
                what: ours.label(table, at),
                field: "removed".to_owned(),
                here: Value::from("held"),
                share: Value::from("removed"),
                clash,
                needs: Vec::new(),
                unsure: unsure_row,
            });
            if unsure_row {
                withheld.insert(row.key.clone());
            } else if clash {
                // What the share's changes gave the row before removing it,
                // a rename, say, is listed with the removal it clashes
                // with, and their history rows wait with it, so `sync show`
                // keeps listing them (round 12 of #268's review).
                kept_removed.insert(row.key.clone());
                for (column, share) in theirs_story.values.get(&row.key).into_iter().flatten() {
                    let here = row.held.get(column).cloned().unwrap_or(Value::Null);
                    if here != *share {
                        changes.push(Change {
                            what: ours.label(table, at),
                            field: column.clone(),
                            here,
                            share: share.clone(),
                            clash: true,
                            needs: Vec::new(),
                            unsure: false,
                        });
                    }
                }
            } else {
                deletes.push((table.to_owned(), at));
                if let Some(id) = ours.rows(table).id(at) {
                    removing.insert((table.to_owned(), id));
                }
            }
        }
    }
    let mut kept = Vec::new();
    let mut removal_left: Vec<Left> = Vec::new();
    let deleting: BTreeSet<String> = deletes
        .iter()
        .map(|(table, at)| ours.key(table, *at).to_owned())
        .collect();
    // Where the share's removal of the status `key` sends its entries, as
    // a row here once the redo runs: followed through each status the redo
    // removes too, none when it's a status the workspace removed, or one
    // only the share holds that the redo doesn't add (ADR 0030).
    let lands = |key: &str| -> Option<String> {
        let (mut to_name, mut to_key, mut workflow) = {
            let (workflow, name, key) = theirs_story.moved.get(key)?;
            (name.clone(), key.clone(), workflow.clone())
        };
        for _ in 0..=deleting.len() {
            let here = match &to_key {
                Some(key) => ours
                    .find("statuses", key)
                    .map(|at| ours.key("statuses", at)),
                None => ours.named.get("statuses").and_then(|named| {
                    named
                        .iter()
                        .find(|status| {
                            status.held.get("workflow_id").and_then(Value::as_str)
                                == Some(workflow.as_str())
                                && status
                                    .held
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .is_some_and(|name| name.eq_ignore_ascii_case(&to_name))
                        })
                        .map(|status| status.key.as_str())
                }),
            };
            let Some(here) = here else {
                // A status only the share holds, which the redo adds.
                return to_key.filter(|key| {
                    theirs.find("statuses", key).is_some_and(|at| {
                        lacked.contains(&("statuses".to_owned(), at))
                            && !held_back.contains(&("statuses".to_owned(), at))
                            && !unsure.contains(&("statuses".to_owned(), at))
                    })
                });
            };
            if !deleting.contains(here) {
                return Some(here.to_owned());
            }
            let (next_workflow, name, key) = theirs_story.moved.get(here)?;
            (to_name, to_key, workflow) = (name.clone(), key.clone(), next_workflow.clone());
        }
        None
    };
    for (table, at) in deletes {
        let Some(id) = ours.rows(&table).id(at) else {
            continue;
        };
        let what = ours.label(&table, at);
        let mut needs = Vec::new();
        // A removal that sends its entries to a status the workspace
        // removed, which the share's removal of it took for here, can't
        // place them: it's left, and the status the workspace's removal
        // sent its own entries to stays (seed 602175 of #268's later-share
        // model).
        let key = ours.key(&table, at);
        if table == "statuses"
            && let Some((_, to, _)) = theirs_story.moved.get(key)
            && lands(key).is_none()
        {
            needs.push(Need {
                what: format!("status {to}, where the share's removal sends its entries"),
                held_by: None,
            });
        }
        for (name, _) in TABLES {
            if NOT_HELD.contains(name) {
                continue;
            }
            // A status or transition the redo keeps goes with a row it
            // names on delete, so it names it as any row does (seed 300184
            // of #268's later-share model).
            let mut columns = naming_columns(conn, name)?;
            if removable().any(|removable| removable == *name) {
                columns.extend(cascading_columns(conn, name)?);
            }
            for (column, target) in columns {
                if target != table {
                    continue;
                }
                let rows = ours.rows(name);
                for here in rows.naming(&column, id) {
                    let by = rows.id(here);
                    if by.is_some_and(|by| {
                        removing.contains(&((*name).to_owned(), by))
                            || (*name == "entries" && moved.contains(&by))
                    }) {
                        continue;
                    }
                    needs.push(Need {
                        what: format!("{} here, which names it", ours.short(name, here)),
                        held_by: None,
                    });
                }
            }
        }
        if needs.is_empty() {
            kept.push((table, at));
        } else {
            if let Some(change) = changes
                .iter_mut()
                .find(|change| change.what == what && change.field == "removed")
            {
                change.needs.extend(needs.clone());
            }
            removal_left.push(Left {
                row: None,
                what,
                field: Some("removed".to_owned()),
                needs,
                of: Some(ours.key(&table, at).to_owned()),
            });
        }
    }
    // A status's transitions go with its removal: one the redo leaves keeps
    // them, and writes them with it (round 9 of #268's review, R9-M1).
    let left_statuses: BTreeSet<String> = removal_left
        .iter()
        .filter(|left| left.what.starts_with("status "))
        .filter_map(|left| left.of.clone())
        .collect();
    let (going, staying): (Vec<_>, Vec<_>) = kept.into_iter().partition(|(table, at)| {
        table != "transitions"
            || !["from_status_id", "to_status_id"].iter().any(|column| {
                ours.named[table][*at]
                    .held
                    .get(*column)
                    .and_then(Value::as_str)
                    .is_some_and(|key| left_statuses.contains(key))
            })
    });
    let mut kept = going;
    for (table, at) in staying {
        let what = ours.label(&table, at);
        let needs = vec![Need {
            what: "the removal of its status here".to_owned(),
            held_by: None,
        }];
        if let Some(change) = changes
            .iter_mut()
            .find(|change| change.what == what && change.field == "removed")
        {
            change.needs.extend(needs.clone());
        }
        removal_left.push(Left {
            row: None,
            what,
            field: Some("removed".to_owned()),
            needs,
            of: Some(ours.key(&table, at).to_owned()),
        });
    }
    // A name another row of the workspace holds once the redo has run, in
    // the same workflow for a status, clashes: the redo keeps here's (round
    // 9 of #268's review, R9-H2). It's judged after the redo's own removals
    // and renames, so a chain or swap of renames the share made goes
    // through, and a rename onto the name of a row the redo removes too
    // (round 10, R10-M1). A rename kept as here keeps its old name, which
    // may clash in turn, so it's judged again until none does.
    loop {
        let removed: BTreeSet<&(String, usize)> = kept.iter().collect();
        let final_name = |table: &str, index: usize| -> Option<String> {
            takes
                .iter()
                .find(|take| {
                    take.table == table
                        && take.ours == index
                        && take.columns.iter().any(|column| column == "name")
                })
                .and_then(|take| theirs.named[table][take.theirs].held.get("name"))
                .or_else(|| ours.named[table][index].held.get("name"))
                .and_then(Value::as_str)
                .map(str::to_lowercase)
        };
        let clashed = takes.iter().position(|take| {
            let table = take.table.as_str();
            if !matches!(table, "statuses" | "workflows")
                || !take.columns.iter().any(|column| column == "name")
            {
                return false;
            }
            let name = final_name(table, take.ours);
            let workflow = ours.named[table][take.ours].held.get("workflow_id");
            ours.named[table].iter().enumerate().any(|(other, held)| {
                other != take.ours
                    && !removed.contains(&(table.to_owned(), other))
                    && (table == "workflows" || held.held.get("workflow_id") == workflow)
                    && final_name(table, other) == name
            })
        });
        let Some(at) = clashed else {
            break;
        };
        let take = &mut takes[at];
        take.columns.retain(|column| column != "name");
        // Its rename isn't recorded here, which never happened here: the
        // history rows of it stay the share's, so `sync show` keeps listing
        // the clash once the conflict settles, and a redo again writes
        // nothing.
        let row = &theirs.named[&take.table][take.theirs].held;
        let (key, action) = if take.table == "workflows" {
            (theirs.key(&take.table, take.theirs), "rename")
        } else {
            (
                row.get("workflow_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                "rename_status",
            )
        };
        let mut names: BTreeSet<String> = row
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_lowercase)
            .into_iter()
            .collect();
        let history = theirs.rows("workflow_changes");
        let taken = theirs.key(&take.table, take.theirs).to_owned();
        // Each rename of the row: one whose change records the row's key is
        // its own whatever names it holds, and one that doesn't is followed
        // by name (ADR 0030).
        let renames: Vec<(usize, String, String, Option<String>)> = lacked
            .iter()
            .filter(|(table, _)| table == "workflow_changes")
            .filter(|(_, at)| {
                theirs.named["workflow_changes"][*at]
                    .held
                    .get("workflow_id")
                    .and_then(Value::as_str)
                    == Some(key)
            })
            .filter_map(|(_, at)| {
                let change: Value = history
                    .value(*at, "change")
                    .and_then(Value::as_str)
                    .and_then(|text| serde_json::from_str(text).ok())?;
                (change.get("action").and_then(Value::as_str) == Some(action)).then_some(())?;
                let name = |field: &str| {
                    change
                        .get(field)
                        .and_then(Value::as_str)
                        .map(str::to_lowercase)
                };
                let id = change
                    .get("ids")
                    .and_then(|ids| {
                        ids.get(if action == "rename" {
                            "workflow"
                        } else {
                            "status"
                        })
                    })
                    .and_then(Value::as_str)
                    .map(|gid| format!("g:{gid}"));
                Some((*at, name("from")?, name("to")?, id))
            })
            .collect();
        for (at, _, _, id) in &renames {
            if id.as_deref() == Some(taken.as_str()) {
                held_back.insert(("workflow_changes".to_owned(), *at));
            }
        }
        loop {
            let before = names.len();
            for (at, from, to, id) in &renames {
                if id.is_none() && names.contains(to) {
                    held_back.insert(("workflow_changes".to_owned(), *at));
                    names.insert(from.clone());
                }
            }
            if names.len() == before {
                break;
            }
        }
        let what = theirs.label(&take.table, take.theirs);
        if let Some(change) = changes
            .iter_mut()
            .rev()
            .find(|change| change.what == what && change.field == "name")
        {
            change.clash = true;
        }
    }
    // A workflow, status or transition the share adds whose name, or ends,
    // the workspace holds under another row isn't added: it stands for
    // that row, the redo keeping here's values of it as a clash, unless the
    // redo removes that row first. One whose name the share's own copy of
    // that row, changed, holds too is left (round 9 of #268's review,
    // R9-H2).
    let freed: BTreeSet<String> = kept
        .iter()
        .map(|(table, at)| ours.key(table, *at).to_owned())
        .collect();
    // A row here a take renames holds its new name once the redo runs.
    let renamed: BTreeMap<(String, usize), Value> = takes
        .iter()
        .filter(|take| take.columns.iter().any(|column| column == "name"))
        .filter_map(|take| {
            let name = theirs.named[&take.table][take.theirs].held.get("name")?;
            Some(((take.table.clone(), take.ours), name.clone()))
        })
        .collect();
    let folded = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_lowercase);
    let mut kept_out: BTreeSet<(String, usize)> = BTreeSet::new();
    for table in ["workflows", "statuses", "transitions"] {
        let candidates: Vec<usize> = lacked
            .iter()
            .filter(|(name, at)| {
                name == table
                    && !held_back.contains(&(name.clone(), *at))
                    && !unsure.contains(&(name.clone(), *at))
            })
            .map(|(_, at)| *at)
            .collect();
        for at in candidates {
            let row = &theirs.named[table][at];
            // A reference of the share's row as the row here it stands for.
            let as_here = |column: &str, target: &str| -> Option<String> {
                let key = row.held.get(column)?.as_str()?;
                if ours.find(target, key).is_some() {
                    return Some(key.to_owned());
                }
                let theirs_at = theirs.find(target, key)?;
                mapped
                    .get(&(target.to_owned(), theirs_at))
                    .map(|here| ours.key(target, *here).to_owned())
            };
            let same = |mine: &Named, column: &str, target: &str| match (
                row.held.get(column).and_then(Value::as_str),
                mine.held.get(column).and_then(Value::as_str),
            ) {
                (None, None) => true,
                (Some(_), Some(here)) => as_here(column, target).as_deref() == Some(here),
                _ => false,
            };
            let found = ours
                .named
                .get(table)
                .into_iter()
                .flatten()
                .enumerate()
                .find(|(index, mine)| {
                    let name = renamed
                        .get(&(table.to_owned(), *index))
                        .or_else(|| mine.held.get("name"));
                    !freed.contains(&mine.key)
                        && match table {
                            "workflows" => folded(name) == folded(row.held.get("name")),
                            "statuses" => {
                                same(mine, "workflow_id", "workflows")
                                    && folded(name) == folded(row.held.get("name"))
                            }
                            _ => {
                                same(mine, "workflow_id", "workflows")
                                    && same(mine, "from_status_id", "statuses")
                                    && same(mine, "to_status_id", "statuses")
                            }
                        }
                })
                .map(|(here, mine)| (here, mine.key.clone()));
            let Some((here, key)) = found else {
                continue;
            };
            // A row here whose workflow the redo can't judge, as one whose
            // deletion or removal lacks the IDs judging it needs, keeps its
            // name: the share's row, which would take that name or stand
            // for that row by it, is decided by no name, and is held back
            // as unsure, its rows and history rows with it, for a redo to
            // keep as here or a drop to let go (seed 761564).
            let here_workflow = match table {
                "workflows" => Some(key.clone()),
                _ => ours.named[table][here]
                    .held
                    .get("workflow_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            };
            if unsure_in(here_workflow.as_deref()) {
                unsure.insert((table.to_owned(), at));
                continue;
            }
            // Nor does it stand for a row whose removal the share holds,
            // which the redo leaves here: it waits for that removal (round
            // 10 of #268's review, R10-M3). A removal the redo keeps as a
            // clash never comes, so it stands for that row then (round 11,
            // M3, seed 821270).
            let removed_by_share = theirs_named.contains(&key)
                && theirs.find(table, &key).is_none()
                && !ours_story.changed(&key);
            // Two of the share's transitions that one row here joins, as
            // its merge's redirected onto a status the workspace's merge
            // took since, are that one row, as a merge here folds them
            // (round 11 of #268's review, seed 703691).
            let taken = theirs.find(table, &key).is_some() && table != "transitions";
            if taken || removed_by_share {
                kept_out.insert((table.to_owned(), at));
                removal_left.push(Left {
                    row: Some((table.to_owned(), at)),
                    what: theirs.label(table, at),
                    field: None,
                    needs: vec![Need {
                        what: format!("{}, which holds its name here", ours.label(table, here)),
                        held_by: None,
                    }],
                    of: None,
                });
                continue;
            }
            held_back.insert((table.to_owned(), at));
            mapped.insert((table.to_owned(), at), here);
            let compared: &[&str] = match table {
                "statuses" => &[
                    "status_group",
                    "needs_human",
                    "requires_reason",
                    "check_within_secs",
                ],
                "transitions" => &["requires_reason"],
                _ => &[],
            };
            for column in compared {
                let (share, mine) = (
                    row.held.get(*column).cloned().unwrap_or(Value::Null),
                    ours.named[table][here]
                        .held
                        .get(*column)
                        .cloned()
                        .unwrap_or(Value::Null),
                );
                if share != mine {
                    changes.push(Change {
                        what: theirs.label(table, at),
                        field: (*column).to_owned(),
                        here: mine,
                        share,
                        clash: true,
                        needs: Vec::new(),
                        unsure: false,
                    });
                }
            }
        }
        // The statuses and transitions of a workflow held back as unsure
        // above, and the rows naming them, are held back with it.
        with_unsure_references(conn, &theirs, &lacked, &held_back, &mut unsure)?;
    }
    relinks.retain(|at| !unsure.contains(&("links".to_owned(), *at)));
    // An entry's move into a workflow held back as unsure above is kept as
    // here, as one into a workflow held back before is, so no redo leaves
    // it waiting on rows that never come (round 14 of #268's review, M-B).
    keep_unsure_entry_fields(
        &theirs,
        &entry_refs,
        &unsure,
        &unsure_moves,
        &mut entries,
        &mut changes,
        &mut withheld,
    );
    // A reference of the share's row to a row that stands for one here, as
    // a workflow the share added whose name the workspace's renamed one
    // holds, is to that one: no change (round 12 of #268's review, L1).
    let as_here = |target: &str, value: Option<&Value>| -> Option<String> {
        let at = theirs.find(target, value?.as_str()?)?;
        mapped
            .get(&(target.to_owned(), at))
            .map(|here| ours.key(target, *here).to_owned())
    };
    for (table, at, mine) in &compared {
        let refs = references(conn, table)?;
        let (share, here) = (
            &theirs.named[table][*at].held,
            &ours.named[table][*mine].held,
        );
        let what = if settles(table) {
            theirs.checkpoint_id(table, *at)
        } else {
            theirs.label(table, *at)
        };
        for (column, target, _) in &refs {
            let same = as_here(target, share.get(column))
                .is_some_and(|key| here.get(column).and_then(Value::as_str) == Some(key.as_str()));
            if !same {
                continue;
            }
            changes.retain(|change| !(change.what == what && change.field == *column));
            for take in takes
                .iter_mut()
                .filter(|take| take.table == *table && take.theirs == *at)
            {
                take.columns.retain(|taken| taken != column);
            }
        }
    }
    let lacked: Vec<(String, usize)> = TABLES
        .iter()
        .flat_map(|(table, _)| {
            lacked
                .iter()
                .filter(|(name, _)| name == table)
                .filter(|row| !held_back.contains(*row))
                .cloned()
                .collect::<Vec<_>>()
        })
        .collect();
    // What a redo writes that names a row neither here nor brought by it:
    // the rows it adds, the links it writes again, and the values it takes.
    // A row naming one only an earlier share, unsettled, holds waits for
    // it; any other is left, and so is each that names it in turn.
    let need = |target: &str, at: Option<usize>| match at {
        Some(at) => Need {
            what: theirs.short(target, at),
            held_by: covered
                .keys
                .get(target)
                .and_then(|keys| keys.get(theirs.key(target, at)))
                .map(|earlier| format!("sc{earlier}")),
        },
        None => Need {
            what: target.replace('_', " "),
            held_by: None,
        },
    };
    let resolves = |target: &str, old: i64, adding: &BTreeSet<(String, usize)>| {
        let at = theirs.by_id(target, old);
        let here = at.is_some_and(|at| {
            ours.find(target, theirs.key(target, at)).is_some()
                || adding.contains(&(target.to_owned(), at))
                || mapped.contains_key(&(target.to_owned(), at))
        });
        (here, at)
    };
    let mut adding: BTreeSet<(String, usize)> = lacked
        .iter()
        .filter(|row| !kept_out.contains(*row) && !unsure.contains(*row))
        .cloned()
        .collect();
    let mut writing: BTreeSet<usize> = relinks.iter().copied().collect();
    let mut left_rows: BTreeMap<(String, usize), Vec<Need>> = BTreeMap::new();
    loop {
        let candidates: Vec<(String, usize)> = adding
            .iter()
            .cloned()
            .chain(writing.iter().map(|at| ("links".to_owned(), *at)))
            .collect();
        let mut missing = Vec::new();
        for (table, at) in candidates {
            let rows = theirs.rows(&table);
            let mut needs = Vec::new();
            for (column, target, _) in references(conn, &table)? {
                if target == "machines" {
                    continue;
                }
                let Some(old) = rows.value(at, &column).and_then(Value::as_i64) else {
                    continue;
                };
                let (here, found) = resolves(&target, old, &adding);
                if !here {
                    needs.push(need(&target, found));
                }
            }
            if !needs.is_empty() {
                missing.push(((table, at), needs));
            }
        }
        if missing.is_empty() {
            break;
        }
        for ((table, at), needs) in missing {
            adding.remove(&(table.clone(), at));
            if table == "links" {
                writing.remove(&at);
            }
            left_rows.entry((table, at)).or_insert(needs);
        }
    }
    let mut left: Vec<Left> = left_rows
        .into_iter()
        .map(|((table, at), needs)| Left {
            what: theirs.label(&table, at),
            field: None,
            row: Some((table, at)),
            needs,
            of: None,
        })
        .collect();
    left.extend(removal_left);
    // The values a redo takes, each naming a row here or added.
    let mut taken_values: Vec<(String, String, &str, usize, String)> = Vec::new();
    for take in &takes {
        let what = if take.table == "workspaces" {
            "workspace".to_owned()
        } else if settles(&take.table) {
            theirs.checkpoint_id(&take.table, take.theirs)
        } else {
            theirs.label(&take.table, take.theirs)
        };
        for column in &take.columns {
            taken_values.push((
                what.clone(),
                column.clone(),
                take.table.as_str(),
                take.theirs,
                column.clone(),
            ));
        }
    }
    for merge in &entries {
        for field in &merge.take {
            for column in entry_columns(field) {
                taken_values.push((
                    merge.what.clone(),
                    field.clone(),
                    "entries",
                    merge.theirs,
                    (*column).to_owned(),
                ));
            }
        }
    }
    for (what, field, table, at, column) in taken_values {
        let refs = references(conn, table)?;
        let Some((_, target, _)) = refs.iter().find(|(from, _, _)| *from == column) else {
            continue;
        };
        if target == "machines" {
            continue;
        }
        let Some(old) = theirs
            .rows(table)
            .value(at, &column)
            .and_then(Value::as_i64)
        else {
            continue;
        };
        let (here, found) = resolves(target, old, &adding);
        if here {
            continue;
        }
        let needs = vec![need(target, found)];
        if let Some(change) = changes
            .iter_mut()
            .find(|change| change.what == what && change.field == field)
        {
            for need in &needs {
                if !change.needs.contains(need) {
                    change.needs.push(need.clone());
                }
            }
        }
        // Two columns of one field, as an entry's workflow and status, are
        // left once.
        if let Some(earlier) = left
            .iter_mut()
            .find(|left| left.what == what && left.field.as_deref() == Some(field.as_str()))
        {
            for need in needs {
                if !earlier.needs.contains(&need) {
                    earlier.needs.push(need);
                }
            }
            continue;
        }
        left.push(Left {
            row: None,
            what,
            field: Some(field),
            needs,
            of: Some(theirs.key(table, at).to_owned()),
        });
    }
    // A field is taken whole or left whole, and an entry's workflow and
    // status together, so a redo never moves an entry into a workflow
    // without a status of it (round 9 of #268's review).
    let mut left_fields: Vec<(String, String)> = left
        .iter()
        .filter_map(|left| Some((left.of.clone()?, left.field.clone()?)))
        .collect();
    for merge in &mut entries {
        // One of them a clash keeps both as here.
        if merge
            .clashes
            .iter()
            .any(|(field, _)| field == "workflow" || field == "status")
        {
            for field in ["workflow", "status"] {
                if merge.take.remove(field)
                    && let Some(change) = changes
                        .iter_mut()
                        .find(|change| change.what == merge.what && change.field == field)
                {
                    change.clash = true;
                    change.needs.clear();
                    merge.clashes.push((field.to_owned(), change.share.clone()));
                    let key = theirs.key("entries", merge.theirs);
                    left.retain(|left| {
                        !(left.of.as_deref() == Some(key) && left.field.as_deref() == Some(field))
                    });
                }
            }
        }
        let key = theirs.key("entries", merge.theirs).to_owned();
        let leaves = |fields: &[(String, String)], field: &str| {
            fields.iter().any(|(of, left)| *of == key && left == field)
        };
        if leaves(&left_fields, "workflow") || leaves(&left_fields, "status") {
            for field in ["workflow", "status"] {
                if merge.take.contains(field) && !leaves(&left_fields, field) {
                    left_fields.push((key.clone(), field.to_owned()));
                    let needs = vec![Need {
                        what: format!(
                            "{} {}",
                            merge.what,
                            if field == "status" {
                                "workflow"
                            } else {
                                "status"
                            }
                        ),
                        held_by: None,
                    }];
                    if let Some(change) = changes
                        .iter_mut()
                        .find(|change| change.what == merge.what && change.field == field)
                    {
                        change.needs.extend(needs.clone());
                    }
                    left.push(Left {
                        row: None,
                        what: merge.what.clone(),
                        field: Some(field.to_owned()),
                        needs,
                        of: Some(key.clone()),
                    });
                }
            }
        }
        merge.take.retain(|field| {
            !left_fields
                .iter()
                .any(|(of, left)| *of == key && left == field)
        });
    }
    // A status or workflow the redo would remove that an entry it leaves
    // in place still names is left too, a status's transitions with it,
    // until nothing more is (round 9 of #268's review, the model's seed
    // 5043).
    loop {
        let named_by_staying = |table: &str, at: usize| -> Vec<usize> {
            let column = match table {
                "statuses" => "status_id",
                "workflows" => "workflow_id",
                _ => return Vec::new(),
            };
            let Some(id) = ours.rows(table).id(at) else {
                return Vec::new();
            };
            ours.rows("entries")
                .naming(column, id)
                .into_iter()
                .filter(|here| {
                    !entries.iter().any(|merge| {
                        merge.ours == *here
                            && (merge.take.contains("status") || merge.take.contains("workflow"))
                    })
                })
                .collect()
        };
        let Some(position) = kept
            .iter()
            .position(|(table, at)| !named_by_staying(table, *at).is_empty())
        else {
            break;
        };
        let (table, at) = kept.remove(position);
        let what = ours.label(&table, at);
        let key = ours.key(&table, at).to_owned();
        let needs: Vec<Need> = named_by_staying(&table, at)
            .into_iter()
            .map(|here| Need {
                what: format!("{} here, which names it", ours.short("entries", here)),
                held_by: None,
            })
            .collect();
        if let Some(change) = changes
            .iter_mut()
            .find(|change| change.what == what && change.field == "removed")
        {
            change.needs.extend(needs.clone());
        }
        left.push(Left {
            row: None,
            what,
            field: Some("removed".to_owned()),
            needs,
            of: Some(key.clone()),
        });
        if table != "statuses" {
            continue;
        }
        let (going, staying): (Vec<_>, Vec<_>) = kept.into_iter().partition(|(table, at)| {
            table != "transitions"
                || !["from_status_id", "to_status_id"].iter().any(|column| {
                    ours.named[table][*at]
                        .held
                        .get(*column)
                        .and_then(Value::as_str)
                        == Some(key.as_str())
                })
        });
        kept = going;
        for (table, at) in staying {
            let what = ours.label(&table, at);
            let needs = vec![Need {
                what: "the removal of its status here".to_owned(),
                held_by: None,
            }];
            if let Some(change) = changes
                .iter_mut()
                .find(|change| change.what == what && change.field == "removed")
            {
                change.needs.extend(needs.clone());
            }
            left.push(Left {
                row: None,
                what,
                field: Some("removed".to_owned()),
                needs,
                of: Some(ours.key(&table, at).to_owned()),
            });
        }
    }
    // The history rows that judge a value or removal a redo leaves wait
    // with it, so its conflict keeps listing it and a later redo writes it
    // (round 8 of #268's review, R8-H1).
    let judging: BTreeSet<&str> = left.iter().filter_map(|left| left.of.as_deref()).collect();
    let mut deferred: BTreeSet<(String, usize)> = BTreeSet::new();
    for (table, at) in &adding {
        let names = if table == "entry_versions" {
            theirs
                .named
                .get(table)
                .and_then(|named| named.get(*at))
                .and_then(|row| row.held.get("entry_id"))
                .and_then(Value::as_str)
                .is_some_and(|entry| judging.contains(entry))
        } else if crate::schema::HISTORY_TABLES.contains(&table.as_str()) {
            let row = BTreeSet::from([(table.clone(), *at)]);
            named_by(&theirs, &ours, &row, &lacked_rows)
                .named
                .iter()
                .any(|key| judging.contains(key.as_str()))
        } else {
            false
        };
        if names {
            deferred.insert((table.clone(), *at));
        }
    }
    for merge in &mut entries {
        if judging.contains(theirs.key("entries", merge.theirs)) {
            merge.versions.clear();
        }
    }
    // The share's history rows that change a row it holds back as unsure,
    // or one whose value or removal it keeps as unsure, are held back with
    // it, an entry's versions included, and so are those that changed a
    // row whose removal it keeps as a clash: `sync show` keeps listing
    // them, and a redo again judges the same (round 12 of #268's review).
    let unsure_keys: BTreeSet<String> = unsure
        .iter()
        .map(|(table, at)| theirs.key(table, *at).to_owned())
        .chain(withheld.iter().cloned())
        .collect();
    for (table, at) in &lacked {
        let row = (table.clone(), *at);
        if unsure.contains(&row) {
            continue;
        }
        if table == "entry_versions" {
            if theirs.named[table][*at]
                .held
                .get("entry_id")
                .and_then(Value::as_str)
                .is_some_and(|entry| withheld.contains(entry))
            {
                unsure.insert(row);
            }
            continue;
        }
        if !crate::schema::HISTORY_TABLES.contains(&table.as_str()) {
            continue;
        }
        let story = named_by(&theirs, &ours, &BTreeSet::from([row.clone()]), &lacked_rows);
        if story.named.iter().any(|key| unsure_keys.contains(key)) {
            unsure.insert(row);
        } else if kept_removed.iter().any(|key| story.changed(key)) {
            deferred.insert(row);
        }
    }
    for merge in &mut entries {
        if withheld.contains(theirs.key("entries", merge.theirs)) {
            merge.versions.clear();
        }
    }
    deferred.extend(unsure.iter().cloned());
    let waits = left
        .iter()
        .flat_map(|left| {
            left.needs.iter().filter_map(|need| {
                need.held_by
                    .as_deref()
                    .and_then(|id| id.strip_prefix("sc"))
                    .and_then(|number| number.parse::<i64>().ok())
                    .map(|earlier| (earlier, format!("{} needs {}", left.what, need.what)))
            })
        })
        .collect();
    // What a redo writes that the workspace lacks: the rows it adds and the
    // links it writes again, those it leaves included.
    let mut shown = lacked;
    for at in &relinks {
        let row = ("links".to_owned(), *at);
        let lacks = !ours
            .named
            .get("links")
            .into_iter()
            .flatten()
            .any(|named| named.key == theirs.key("links", *at));
        if lacks && !shown.contains(&row) {
            shown.push(row);
        }
    }
    Ok(Some(Plan {
        workspace: workspace_id,
        ours,
        theirs,
        lacked: shown,
        relinks,
        entries,
        takes,
        deletes: kept,
        changes,
        left,
        waits,
        mapped,
        deferred,
        unsure,
    }))
}

/// The columns of `table` that name another table's rows, by that table,
/// but those a removal of the row they name clears or removes with it.
fn naming_columns(conn: &Connection, table: &str) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT \"from\", \"table\", on_delete FROM pragma_foreign_key_list('{table}')"
    ))?;
    let found = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found
        .into_iter()
        .filter(|(_, _, on_delete)| on_delete != "SET NULL" && on_delete != "CASCADE")
        .map(|(column, target, _)| (column, target))
        .collect())
}

/// The columns of `table` that name a row whose deletion deletes it too,
/// each with the table it names.
fn cascading_columns(conn: &Connection, table: &str) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT \"from\", \"table\" FROM pragma_foreign_key_list('{table}') WHERE on_delete = 'CASCADE'"
    ))?;
    let found = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found)
}

/// The columns of an entry a field of its version takes.
fn entry_columns(field: &str) -> &'static [&'static str] {
    match field {
        "title" => &["title"],
        "body" => &["body"],
        "workflow" => &["workflow_id", "status_id"],
        "status" => &["status_id"],
        "session" => &["session_id"],
        "parent" => &["parent_id"],
        "deleted" => &["deleted_at"],
        "next_step" => &["next_step", "next_step_changed_at", "next_step_log_mark"],
        "next_by" => &["next_by"],
        "runs_on" => &["runs_on"],
        "revisit_at" => &["revisit_at"],
        "wake_on" => &["wake_on_id", "wake_on_version"],
        "park_reason" => &["park_reason"],
        "deadline_at" => &["deadline_at"],
        HUMAN_NOTE => &[HUMAN_NOTE],
        _ => &[],
    }
}

/// Merges into the workspace here what `snapshot`, a later share of a
/// switch by `writer`, held in the conflict numbered `number`, holds beyond
/// it ([`beyond`]), as a `redo` of its conflict does: each row it lacks is
/// added, under a new row ID, its references pointed at the rows here; an
/// entry the share changed takes each field only the share changed, its
/// checklist and links included, and the share's versions of it after the
/// workspace's own, then a version of what it holds now; a checkpoint or
/// item the share settled is settled; any other row the share changed takes
/// its values; and the workspace's counters move up to the share's where
/// those are higher. A clash stays as the workspace holds it, the share's
/// value kept in the versions it adds and named in the version it writes;
/// a workflow, status, transition or friction policy the share removed is
/// removed. A row that names a row neither the workspace nor the share
/// brings is left, as is a value naming one and a removal of a row here
/// still names, and what it left is returned, in words, for the caller to
/// keep the conflict open; anything it writes that names a row only an
/// earlier share, still unsettled, holds refuses it, naming that conflict
/// to settle first (rounds 6 and 7 of #268's review, H-2 and H-C).
/// Anything else that doesn't fit fails it, and the caller rolls back,
/// leaving the conflict.
/// Logs each operation the later share `snapshot`, which the machine with
/// global ID `writer` wrote, holds ([`WorkspaceSnapshot::ops`]) as settled
/// here, `state` `applied` for a redo and `dropped` for a drop, unless it's
/// logged already: a catch-up on a service that numbered it, as machines
/// return to it, then passes it by rather than applying it again over what
/// the workspace holds since (round 10 of #268's review, R10-H1). It has no
/// number on this service, as one a machine sent and saw dropped has none,
/// and it's never rewound: a rewind takes back only own operations logged
/// unconfirmed, as nothing, moot, or a conflict.
pub fn log_ops(
    conn: &Connection,
    snapshot: &WorkspaceSnapshot,
    writer: &str,
    state: &str,
) -> Result<()> {
    let Some(gid) = snapshot.workspace_gid() else {
        return Ok(());
    };
    let now = crate::clock::now();
    for held in &snapshot.ops {
        conn.execute(
            "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
             VALUES (NULL, ?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT DO NOTHING",
            rusqlite::params![held.op, gid, writer, held.kind, state, now],
        )?;
    }
    Ok(())
}

pub fn merge(
    conn: &Connection,
    snapshot: &WorkspaceSnapshot,
    writer: &crate::sync::scope::Machine,
    number: i64,
) -> Result<Vec<String>> {
    check(conn, snapshot)?;
    let Some(plan) = plan(conn, snapshot, number, &writer.gid)? else {
        return Err(refused("its workspace isn't here"));
    };
    let Plan {
        workspace: workspace_id,
        ours,
        theirs,
        lacked,
        relinks,
        entries,
        takes,
        deletes,
        changes,
        left: lefts,
        waits,
        mapped,
        deferred,
        ..
    } = plan;
    if let Some((earlier, what)) = waits.iter().min_by_key(|(earlier, _)| *earlier) {
        return Err(refused(format!(
            "its {what}, which only the share sc{earlier} holds, and sc{earlier} is still unsettled: settle sc{earlier} first, then redo this one again"
        )));
    }
    if number == PUT_BACK {
        // All of it goes in, or none: the caller rolls back.
        let unsure = changes.iter().any(|change| change.unsure);
        if unsure || !lefts.is_empty() || !deferred.is_empty() {
            return Err(refused("some of it can't go into the workspace"));
        }
        // Without the versions that set what the share's values go over, this
        // machine's next share still clashes with them, rather than following
        // from them.
        let over = entries.iter().flat_map(EntryMerge::taken_over);
        for at in over.flat_map(|(_, both)| &both.set) {
            if let Some(id) = ours.rows("entry_versions").id(*at) {
                conn.execute("DELETE FROM entry_versions WHERE id = ?1", [id])?;
            }
        }
    }
    let leaving: BTreeSet<(String, usize)> =
        lefts.iter().filter_map(|left| left.row.clone()).collect();
    let lacked: Vec<(String, usize)> = lacked
        .into_iter()
        .filter(|row| !leaving.contains(row) && !deferred.contains(row))
        .collect();
    let relinks: Vec<usize> = relinks
        .into_iter()
        .filter(|at| !leaving.contains(&("links".to_owned(), *at)))
        .collect();
    let left: Vec<String> = lefts.iter().map(Left::text).collect();
    let leaving_values: BTreeSet<&str> =
        lefts.iter().filter_map(|left| left.of.as_deref()).collect();
    conn.pragma_update(None, "defer_foreign_keys", true)?;
    // Each of the share's rows as a row here: the one it names, or the new
    // one it's added as.
    let mut ids: BTreeMap<String, BTreeMap<i64, i64>> = BTreeMap::new();
    let adding: BTreeSet<(String, usize)> = lacked.iter().cloned().collect();
    for (table, rows) in &theirs.rows {
        let mut next: Option<i64> = None;
        let Some(named) = theirs.named.get(table) else {
            continue;
        };
        for (at, named) in named.iter().enumerate() {
            let Some(old) = rows.id(at) else {
                continue;
            };
            let new = if adding.contains(&(table.clone(), at)) {
                if next.is_none() && has_id(conn, table)? {
                    next = Some(conn.query_row(
                        &format!("SELECT IFNULL(MAX(id), 0) FROM \"{table}\""),
                        [],
                        |row| row.get(0),
                    )?);
                }
                let Some(highest) = next.as_mut() else {
                    continue;
                };
                *highest += 1;
                *highest
            } else {
                match ours
                    .find(table, &named.key)
                    .or_else(|| mapped.get(&(table.clone(), at)).copied())
                    .and_then(|here| ours.rows(table).id(here))
                {
                    Some(here) => here,
                    None => continue,
                }
            };
            ids.entry(table.clone()).or_default().insert(old, new);
        }
    }
    let left = std::cell::RefCell::new(left);
    // The version a parked entry waits past, renumbered with the versions
    // of the entry it waits on (round 6 of #268's review, L-3).
    let mut renumbered_of: BTreeMap<(i64, i64), i64> = BTreeMap::new();
    for merge in &entries {
        let Some(entry) = theirs.rows("entries").id(merge.theirs) else {
            continue;
        };
        for (at, new) in &merge.versions {
            if let Some(old) = theirs
                .rows("entry_versions")
                .value(*at, "version")
                .and_then(Value::as_i64)
            {
                renumbered_of.insert((entry, old), *new);
            }
        }
    }
    let wake_on_version = |table: &str, at: usize, value: &Value| -> Value {
        let rows = theirs.rows(table);
        let trigger = match table {
            "entries" => rows.value(at, "wake_on_id").and_then(Value::as_i64),
            "entry_versions" => rows
                .value(at, "snapshot")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .and_then(|snapshot| {
                    snapshot
                        .get("wake_on")
                        .and_then(Value::as_str)
                        .and_then(|id| id.strip_prefix('e'))
                        .and_then(|number| number.parse::<i64>().ok())
                })
                .and_then(|number| {
                    let entries = theirs.rows("entries");
                    entries
                        .naming("number", number)
                        .first()
                        .and_then(|at| entries.id(*at))
                }),
            _ => None,
        };
        match (trigger, value.as_i64()) {
            (Some(trigger), Some(old)) => renumbered_of
                .get(&(trigger, old))
                .map_or_else(|| value.clone(), |new| Value::from(*new)),
            _ => value.clone(),
        }
    };
    // The machines the share's rows name, by global ID.
    let mut machines: BTreeMap<i64, i64> = BTreeMap::new();
    if let Some(table) = snapshot
        .tables
        .iter()
        .find(|table| table.table == "machines")
    {
        let at = |column: &str| table.columns.iter().position(|c| c == column);
        for row in &table.rows {
            let (Some(old), Some(gid)) = (
                at("id").and_then(|at| row[at].as_i64()),
                at("gid").and_then(|at| row[at].as_str()),
            ) else {
                continue;
            };
            let here: Option<i64> = conn
                .query_row("SELECT id FROM machines WHERE gid = ?1", [gid], |found| {
                    found.get(0)
                })
                .optional()?;
            let here = match here {
                Some(here) => here,
                None => crate::machine::remember(
                    conn,
                    &crate::sync::scope::Machine {
                        gid: gid.to_owned(),
                        name: at("name")
                            .and_then(|at| row[at].as_str())
                            .unwrap_or(gid)
                            .to_owned(),
                        slot: at("slot")
                            .and_then(|at| row[at].as_i64())
                            .and_then(|slot| u8::try_from(slot).ok())
                            .unwrap_or(0),
                    },
                )?,
            };
            machines.insert(old, here);
        }
    }
    let writer_row = crate::machine::remember(conn, writer)?;
    // A value of the share's as it reads here; none for a reference to a
    // row neither here nor added.
    let here = |table: &str,
                column: &str,
                value: &Value,
                refs: &[(String, String, bool)]|
     -> Option<rusqlite::types::Value> {
        let Some((_, target, _)) = refs.iter().find(|(from, _, _)| from == column) else {
            return Some(sql_value(value));
        };
        let Some(old) = value.as_i64() else {
            if table == "sessions" && column == "machine_id" {
                return Some(rusqlite::types::Value::Integer(writer_row));
            }
            return Some(rusqlite::types::Value::Null);
        };
        let mapped = if target == "machines" {
            machines.get(&old).copied()
        } else {
            ids.get(target).and_then(|map| map.get(&old)).copied()
        };
        mapped.map(rusqlite::types::Value::Integer)
    };
    // A taken checklist or link field replaces the entry's rows of it: the
    // ones only the workspace holds go first.
    for merge in &entries {
        let (Some(their_id), Some(our_id)) = (
            theirs.rows("entries").id(merge.theirs),
            ours.rows("entries").id(merge.ours),
        ) else {
            continue;
        };
        if merge.take.contains("checklist") {
            let keep = theirs
                .rows("entry_checklist_items")
                .naming("entry_id", their_id)
                .into_iter()
                .map(|at| theirs.key("entry_checklist_items", at).to_owned())
                .collect::<BTreeSet<_>>();
            for at in ours
                .rows("entry_checklist_items")
                .naming("entry_id", our_id)
            {
                if !keep.contains(ours.key("entry_checklist_items", at))
                    && let Some(id) = ours.rows("entry_checklist_items").id(at)
                {
                    conn.execute("DELETE FROM entry_checklist_items WHERE id = ?1", [id])?;
                }
            }
        }
        if merge.take.contains("blocked_by") {
            conn.execute(
                "DELETE FROM links WHERE entry_id = ?1 AND kind = 'blocked_by'",
                [our_id],
            )?;
        }
        if merge.take.contains("related_to") {
            conn.execute(
                "DELETE FROM links WHERE kind = 'related_to' AND (entry_id = ?1 OR target_id = ?1)",
                [our_id],
            )?;
        }
    }
    // The share's version numbers of the entries it changed, after the
    // workspace's own.
    let renumbered: BTreeMap<usize, i64> = entries
        .iter()
        .flat_map(|merge| merge.versions.iter().map(|(at, number)| (*at, *number)))
        .collect();
    // Inserts one of the share's rows here, all its columns but the local
    // ones, and `version` as `version` says when it's given.
    let insert = |table: &str, at: usize, version: Option<i64>| -> Result<()> {
        let rows = theirs.rows(table);
        let refs = references(conn, table)?;
        let own = columns_of(conn, table)?;
        let row = &rows.rows[at];
        let mut columns = Vec::new();
        let mut values = Vec::new();
        for (index, column) in rows.columns.iter().enumerate() {
            if !own.contains(column) || LOCAL_COLUMNS.contains(&column.as_str()) {
                continue;
            }
            let value = if column == "id" {
                match row[index]
                    .as_i64()
                    .and_then(|old| ids.get(table).and_then(|map| map.get(&old)))
                {
                    Some(new) => rusqlite::types::Value::Integer(*new),
                    None => continue,
                }
            } else if column == "version"
                && let Some(version) = version
            {
                rusqlite::types::Value::Integer(version)
            } else if column == "wake_on_version" {
                sql_value(&wake_on_version(table, at, &row[index]))
            } else {
                match here(table, column, &row[index], &refs) {
                    Some(value) => value,
                    // A row naming one that isn't here, as a link to an
                    // entry the redo left, is left too.
                    None => {
                        left.borrow_mut().push(theirs.label(table, at));
                        return Ok(());
                    }
                }
            };
            columns.push(format!("\"{column}\""));
            values.push(value);
        }
        // A number the workspace gave another row since, as both sides
        // opening a checkpoint in one session, takes the next free one, as
        // a new row would (round 5 of #268's review).
        if let Some((_, within, slotted)) = NUMBERED.iter().find(|(name, _, _)| *name == table) {
            let at = |name: &str| columns.iter().position(|c| *c == format!("\"{name}\""));
            if let (Some(number_at), Some(within_at)) = (at("number"), at(within)) {
                let taken: bool = conn.query_row(
                    &format!(
                        "SELECT EXISTS (SELECT 1 FROM \"{table}\" WHERE \"{within}\" = ?1 AND number = ?2)"
                    ),
                    rusqlite::params![values[within_at], values[number_at]],
                    |found| found.get(0),
                )?;
                if taken {
                    let highest: i64 = conn.query_row(
                        &format!(
                            "SELECT IFNULL(MAX(number), 0) FROM \"{table}\" WHERE \"{within}\" = ?1"
                        ),
                        [&values[within_at]],
                        |found| found.get(0),
                    )?;
                    let slot = match &values[number_at] {
                        rusqlite::types::Value::Integer(number) if *slotted => {
                            u8::try_from(number.rem_euclid(10))
                                .ok()
                                .filter(|slot| *slot > 0)
                        }
                        _ => None,
                    };
                    values[number_at] = rusqlite::types::Value::Integer(
                        crate::sync::scope::number_after(highest, slot)?,
                    );
                }
            }
        }
        // A transition the redo sends to statuses another already joins,
        // as the share's merge redirected onto a status the workspace's
        // merge took since, is that one, as a merge here folds it: it keeps
        // the share's reason mark (round 11 of #268's review, seed 703691).
        if table == "transitions" {
            let at = |name: &str| columns.iter().position(|c| *c == format!("\"{name}\""));
            if let (Some(workflow_at), Some(to_at)) = (at("workflow_id"), at("to_status_id")) {
                let from = at("from_status_id")
                    .map(|from_at| values[from_at].clone())
                    .unwrap_or(rusqlite::types::Value::Null);
                let joined: Option<i64> = conn
                    .query_row(
                        "SELECT id FROM transitions WHERE workflow_id = ?1
                         AND IFNULL(from_status_id, 0) = IFNULL(?2, 0) AND to_status_id = ?3",
                        rusqlite::params![values[workflow_at], from, values[to_at]],
                        |found| found.get(0),
                    )
                    .optional()?;
                if let Some(joined) = joined {
                    if let Some(reason_at) = at("requires_reason")
                        && values[reason_at] == rusqlite::types::Value::Integer(1)
                    {
                        conn.execute(
                            "UPDATE transitions SET requires_reason = 1
                             WHERE id = ?1 AND requires_reason = 0",
                            [joined],
                        )?;
                    }
                    return Ok(());
                }
            }
        }
        let marks = vec!["?"; values.len()].join(", ");
        let or = if table == "links" { " OR IGNORE" } else { "" };
        conn.execute(
            &format!(
                "INSERT{or} INTO \"{table}\" ({}) VALUES ({marks})",
                columns.join(", ")
            ),
            rusqlite::params_from_iter(values.iter()),
        )
        .map_err(|error| match error {
            // Any other clash names the row, never the database's words.
            rusqlite::Error::SqliteFailure(failure, _)
                if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                refused(format!(
                    "its {} clashes with a row the workspace here holds",
                    theirs.label(table, at)
                ))
            }
            error => error.into(),
        })?;
        // A history row keeps the operation and machine that wrote it,
        // which the insert's trigger replaced with the settle's.
        if crate::schema::HISTORY_TABLES.contains(&table)
            && let Some(new) = rows
                .id(at)
                .and_then(|old| ids.get(table).and_then(|map| map.get(&old)))
        {
            let value = |column: &str| {
                rows.index(column)
                    .map(|index| sql_value(&row[index]))
                    .unwrap_or(rusqlite::types::Value::Null)
            };
            conn.execute(
                &format!("UPDATE \"{table}\" SET op = ?2, written_on = ?3 WHERE id = ?1"),
                rusqlite::params![new, value("op"), value("written_on")],
            )?;
        }
        Ok(())
    };
    // The workspace's rows the share removed, children first, before what
    // it adds, which may take a removed row's name (round 9 of #268's
    // review, R9-H2). A workflow or status goes last, once no entry is in
    // it, so the redo's undo log puts it back before the entries that go
    // back into it (issue #291): until then it holds a name no other row
    // can, which only this transaction sees.
    let (last, first): (Vec<_>, Vec<_>) = deletes
        .iter()
        .partition(|(table, _)| table == "workflows" || table == "statuses");
    let remove = |rows: &[&(String, usize)]| -> Result<()> {
        for (table, at) in rows {
            if let Some(id) = ours.rows(table).id(*at) {
                conn.execute(&format!("DELETE FROM \"{table}\" WHERE id = ?1"), [id])?;
            }
        }
        Ok(())
    };
    let rename = |table: &str, id: i64| {
        conn.execute(
            &format!("UPDATE \"{table}\" SET name = char(1) || 'redo ' || id WHERE id = ?1"),
            [id],
        )
    };
    remove(&first)?;
    for (table, at) in &last {
        if let Some(id) = ours.rows(table).id(*at) {
            rename(table, id)?;
        }
    }
    // Takes the share's values of `columns` for the row `mine` of `table`.
    let update = |table: &str, theirs_at: usize, id: i64, columns: &[String]| -> Result<()> {
        let rows = theirs.rows(table);
        let refs = references(conn, table)?;
        let own = columns_of(conn, table)?;
        // One statement, so a row's checks hold the columns together, as a
        // settled item's outcome and time.
        let mut sets = Vec::new();
        let mut values = vec![rusqlite::types::Value::Integer(id)];
        for column in columns {
            if !own.contains(column) {
                continue;
            }
            let Some(value) = rows.value(theirs_at, column) else {
                continue;
            };
            let value = if column == "wake_on_version" {
                Some(sql_value(&wake_on_version(table, theirs_at, value)))
            } else {
                here(table, column, value, &refs)
            };
            let Some(value) = value else {
                // A value naming a row that isn't here stays as here; the
                // plan names each it leaves once.
                if leaving_values.contains(theirs.key(table, theirs_at)) {
                    continue;
                }
                left.borrow_mut().push(format!(
                    "{} {column}",
                    if table == "workspaces" {
                        "workspace".to_owned()
                    } else {
                        theirs.label(table, theirs_at)
                    }
                ));
                continue;
            };
            values.push(value);
            sets.push(format!("\"{column}\" = ?{}", values.len()));
        }
        if sets.is_empty() {
            return Ok(());
        }
        conn.execute(
            &format!("UPDATE \"{table}\" SET {} WHERE id = ?1", sets.join(", ")),
            rusqlite::params_from_iter(values.iter()),
        )?;
        Ok(())
    };
    // A workflow's or status's new name first, which may free a name a row
    // it adds takes (round 9 of #268's review, R9-H2).
    let naming = |take: &&Take| take.table == "workflows" || take.table == "statuses";
    // Each renamed row holds a name no other row can first, so a chain or
    // a swap of renames goes through in any order (round 10 of #268's
    // review, R10-M1).
    for take in takes.iter().filter(naming) {
        if take.columns.iter().any(|column| column == "name")
            && let Some(id) = ours.rows(&take.table).id(take.ours)
        {
            rename(&take.table, id)?;
        }
    }
    for take in takes.iter().filter(naming) {
        if let Some(id) = ours.rows(&take.table).id(take.ours) {
            update(&take.table, take.theirs, id, &take.columns)?;
        }
    }
    for (table, at) in &lacked {
        let version = (table == "entry_versions")
            .then(|| renumbered.get(at).copied())
            .flatten();
        insert(table, *at, version)?;
    }
    // The links of the entries whose links it takes, once the workspace's
    // are gone and every entry is here.
    for at in &relinks {
        insert("links", *at, None)?;
    }
    for take in takes.iter().filter(|take| !naming(take)) {
        if let Some(id) = ours.rows(&take.table).id(take.ours) {
            update(&take.table, take.theirs, id, &take.columns)?;
        }
    }
    for merge in &entries {
        let (Some(their_id), Some(our_id)) = (
            theirs.rows("entries").id(merge.theirs),
            ours.rows("entries").id(merge.ours),
        ) else {
            continue;
        };
        let columns: Vec<String> = merge
            .take
            .iter()
            .flat_map(|field| {
                entry_columns(field)
                    .iter()
                    .map(|column| (*column).to_owned())
            })
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        update("entries", merge.theirs, our_id, &columns)?;
        if merge.take.contains("checklist") {
            let items = theirs.rows("entry_checklist_items");
            for at in items.naming("entry_id", their_id) {
                let key = theirs.key("entry_checklist_items", at);
                // One the workspace lacks is added with the rows it lacks.
                if let Some(mine) = ours.find("entry_checklist_items", key)
                    && let Some(id) = ours.rows("entry_checklist_items").id(mine)
                {
                    let columns: Vec<String> = theirs.named["entry_checklist_items"][at]
                        .held
                        .keys()
                        .cloned()
                        .collect();
                    update("entry_checklist_items", at, id, &columns)?;
                }
            }
        }
        // The entry's number of versions, and a version of what it holds
        // now, when the merge left it other than the share's last.
        conn.execute(
            "UPDATE entries SET version = (
                 SELECT MAX(version) FROM entry_versions WHERE entry_id = ?1)
              WHERE id = ?1",
            [our_id],
        )?;
        let session: i64 = conn.query_row(
            "SELECT session_id FROM entries WHERE id = ?1",
            [our_id],
            |row| row.get(0),
        )?;
        // A clash stays as here, the share's value named in the version,
        // which a value no version records forces (round 7, H-A). A redo
        // again that takes nothing and adds no version writes none, unless
        // it keeps a clash the last version doesn't name, so redoing never
        // writes the same thing twice (round 9 of #268's review).
        let wrote = !merge.take.is_empty() || !merge.versions.is_empty();
        if merge.clashes.is_empty() && merge.taken_over().next().is_none() {
            if wrote {
                crate::version::write_version(conn, our_id, session)?;
            }
        } else {
            let named = |(field, value): (&String, &Value), whose: &str| {
                let value = match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                format!("{field} (the {whose}'s: {value})")
            };
            let clashes = merge.clashes.iter().map(|(field, share)| (field, share));
            let kept: Vec<String> = clashes.map(|clash| named(clash, "share")).collect();
            let over: Vec<String> = merge
                .taken_over()
                .map(|(field, both)| named((field, &both.here), "workspace"))
                .collect();
            let reason = [
                if number == PUT_BACK {
                    ("Leaving sync kept the workspace's ".to_owned(), kept)
                } else {
                    (
                        format!("The redo of sc{number} kept this workspace's "),
                        kept,
                    )
                },
                ("Leaving sync kept this machine's ".to_owned(), over),
            ]
            .into_iter()
            .filter(|(_, fields)| !fields.is_empty())
            .map(|(said, fields)| said + &fields.join(", "))
            .collect::<Vec<_>>()
            .join(". ");
            let last: Option<String> = conn
                .query_row(
                    "SELECT reason FROM entry_versions WHERE entry_id = ?1
                      ORDER BY version DESC LIMIT 1",
                    [our_id],
                    |row| row.get(0),
                )
                .optional()?
                .flatten();
            let unrecorded: Vec<&str> = merge
                .clashes
                .iter()
                .map(|(field, _)| field.as_str())
                .filter(|field| *field == "runs_on")
                .chain(merge.taken_over().map(|(field, _)| field.as_str()))
                .collect();
            if wrote || last.as_deref() != Some(reason.as_str()) {
                crate::version::write_version_with(
                    conn,
                    our_id,
                    session,
                    crate::version::VersionNote {
                        reason: Some(&reason),
                        also_changed: &unrecorded,
                    },
                )?;
            }
        }
        // What it took changed it now, at the settle's time, and restarts
        // its staleness clock as the share's own change of it did, so
        // neither goes back (round 6 of #268's review, L-2).
        if !merge.take.is_empty() {
            let checked = theirs
                .rows("entries")
                .value(merge.theirs, "checked_at")
                .cloned()
                .unwrap_or(Value::Null);
            conn.execute(
                "UPDATE entries SET updated_at = MAX(updated_at, ?2),
                        checked_at = CASE WHEN ?3 IS NOT NULL AND (checked_at IS NULL OR ?3 > checked_at)
                                          THEN ?3 ELSE checked_at END
                  WHERE id = ?1",
                rusqlite::params![our_id, crate::clock::now(), sql_value(&checked)],
            )?;
        }
    }
    remove(&last)?;
    // The workspace's counters stay past every number it holds now.
    let rows = theirs.rows("workspaces");
    if let Some(row) = rows.rows.first() {
        for (index, column) in rows.columns.iter().enumerate() {
            if counter(column)
                && let Some(value) = row[index].as_i64()
            {
                conn.execute(
                    &format!(
                        "UPDATE workspaces SET \"{column}\" = MAX(\"{column}\", ?2) WHERE id = ?1"
                    ),
                    rusqlite::params![workspace_id, value],
                )?;
            }
        }
    }
    log_ops(conn, snapshot, &writer.gid, "applied")?;
    // What the redo leaves of a row here is named as the row is named once
    // the redo has run, its renames in, as `sync show` names it (seed
    // 822700 of #268's later-share model).
    let after = Side::new(
        conn,
        rows_here(conn, workspace_id)?,
        machines_here(conn)?,
        own_key(conn)?,
    )?;
    let mut left = left.into_inner();
    if number == PUT_BACK {
        if !left.is_empty() {
            return Err(refused("some of it can't go into the workspace"));
        }
        // What the share alone holds now: every value it clashes with but
        // those this machine wrote a newer one of.
        let newer = |change: &Change| {
            entries.iter().any(|merge| {
                let both = merge.both.get(&change.field);
                merge.what == change.what && both.is_some_and(|both| both.own)
            })
        };
        let alone = changes.iter().filter(|c| c.clash && !newer(c));
        left.extend(alone.map(|change| format!("{} {}", change.what, change.field)));
        return Ok(left);
    }
    for (text, of) in left.iter_mut().zip(&lefts) {
        let Some(key) = of.of.as_deref().filter(|_| of.row.is_none()) else {
            continue;
        };
        let named = ours.named.keys().find_map(|table| {
            let at = ours.find(table, key)?;
            (ours.label(table, at) == of.what).then_some(table)
        });
        if let Some(table) = named
            && let Some(now) = after.find(table, key)
        {
            *text = Left {
                row: None,
                what: after.label(table, now),
                field: of.field.clone(),
                needs: Vec::new(),
                of: None,
            }
            .text();
        }
    }
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round 7 of #268's review: a table added to what a share carries has
    /// to be placed in [`JUDGED`], with the module's table of writes.
    #[test]
    fn given_the_tables_a_share_carries_when_each_is_looked_up_then_every_one_is_judged() {
        let tables: Vec<&str> = TABLES.iter().map(|(table, _)| *table).collect();

        let unplaced: Vec<&str> = tables
            .into_iter()
            .filter(|table| judged(table).is_none())
            .collect();

        assert_eq!(unplaced, Vec::<&str>::new());
    }

    #[test]
    fn given_the_tables_a_share_carries_when_each_is_looked_up_then_only_those_it_isnt_held_against_are_not_held()
     {
        let tables: Vec<&str> = TABLES.iter().map(|(table, _)| *table).collect();

        let not_held: Vec<&str> = tables
            .into_iter()
            .filter(|table| judged(table) == Some(Judge::NotHeld))
            .collect();

        assert_eq!(not_held, NOT_HELD.to_vec());
    }
}
