---
status: accepted
---

# Name the rows a workflow change touches by global ID, in schema version 15

A redo of a later share merges its workflow changes into the workspace by the rows each change touched ([ADR 0028](0028-two-way-replay.md), the amendments for rounds 8 to 10 of [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review). Until now a history row of `workflow_changes` named those rows only by name: a status by the name in the change, a transition by the names of its ends, and a deleted workflow by its last name. A name doesn't stay with a row. A status renamed and a new one given its old name, a status merged into another that then takes the merged one's name, or a workflow created under a name another workflow was renamed to, all name a different row than the change touched. Rounds 9 and 10 matched names more carefully, following renames forward and back, and the randomized model of the redo kept finding new ways to lose a write: round 10 ended with 16 cases it couldn't settle. Round 11 asked for the rows a change touches to be recorded by global ID, with the redo matching by ID ([#268](https://github.com/Hexsis-LLC/orc-notes/pull/268), round 11). This records that format, the schema step that fills it in for rows written before, and what a build on either side of it sees: choices that are hard to reverse once machines sync them.

## The change records `ids`

Each history row of a workflow change keeps its change as before, a JSON object with its `action` and names, and adds `ids`: the global ID of each row it touched, by the field that names it.

| Action                                                  | `ids`                                                                                        |
| ------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| `create`, `rename`, `delete`                            | `workflow`                                                                                   |
| `add_status`, `rename_status`, `set_status`             | `workflow`, `status`                                                                         |
| `remove_status`                                         | `workflow`, `status`, `move_to` when given, and `transitions`                                |
| `merge_status`                                          | `workflow`, `from`, `into`, and `transitions`                                                |
| `add_transition`, `set_transition`, `remove_transition` | `workflow`, `transition`, `from` unless it's from any status, `to`                           |
| `move_entries`                                          | `workflow`, `from`, and the workflow and status the entries moved to, `to_workflow` and `to` |

`transitions` lists the transitions a status's removal or merge took away, every one from or to the status as the change found them. A transition the other side added to the same status since isn't among them, so the redo no longer takes it for one the removal took away. A row's global ID is read before the change removes it, so a removal names the row it removed.

`ids` is for sync alone. What a person or agent reads of a change is as before: carry-out's `changes` and the labels `sync show` gives the share's history rows leave `ids` out, so no CLI output changes and the skill and `docs/development/cli.md` stay as they are.

## The redo matches by ID, else by name

A later share's redo ([ADR 0028](0028-two-way-replay.md)) reads each history row of either side and matches the rows it names:

- a field `ids` holds is that row, whatever it's named since;
- a field `ids` doesn't hold is matched by name, as before, field by field, so a row resolved in part matches in part;
- a removal or merge with `transitions` names those transitions, and one without names every transition either side holds from or to the status, but one only the other side's own history rows added, which this side never held to take away;
- a status a change of the share's names only by a name the share gave it later, found by the names its renames say it held before, isn't decided by name: the redo leaves what the change would remove of it, and holds back the history rows naming it, so the conflict lists them while it stays open (the review of round 11 of [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268), M2).

Each history row is held against the other side's by what it holds, and that comparison leaves `ids` out, so a row one machine wrote with `ids` and another holds without them, or with fewer, is the same row. A share and a workspace on either side of the schema step therefore still settle, each row matched by ID where either side's copy of the row it judges records one.

## Schema version 15 fills in the rows from before

The step runs forward only and backs the database up first, inside the migration's write lock, as every migration does ([ADR 0002](0002-storage-location-and-schema-shape.md)). It adds no column and no table: each change's `ids` is a field of the JSON text `workflow_changes.change` already holds. Its Rust step fills in `ids` for each history row of a workflow that still stands that lacks it, so a redo matches by ID wherever the database can know the ID.

For each workflow, it walks the workflow's history rows newest first, in the order this database applied them (`id`), from the workflow's statuses now. It compares names as the statuses' unique index does, `COLLATE NOCASE`, which folds ASCII letters only, so `Ärger` and `ärger` are two statuses:

- a status rename's `status` is the status that holds its new name, which then held its old name before it;
- a status's addition names the status that holds its name, and before it no status held that name;
- a status's settings name the status that holds its name;
- a removal's `move_to` and a merge's `into` are the statuses that hold their names, and before it the removed or merged status held its name, which the walk can't know;
- a transition's change names the statuses that hold its ends' names;
- a move of entries names the status they moved from, and the status they moved to when they stayed in the workflow. A move to another workflow writes a history row in each, and each copy names the source as `workflow` and the target as `to_workflow`, as schema 15 writes them: the source's copy finds the target by the other copy, the row next to it with the same change, and the target's copy names the status the entries moved to;
- a creation leaves no status known before it;
- a change it doesn't know, or a change it can't read, leaves no status known before it.

Every row of a workflow that stands gets `ids.workflow`. These stay without an ID, matched by name as before:

- every row of a deleted workflow, whose `workflow_id` is null;
- a status a removal or merge took away, as `status` and `from`, and every name the walk can no longer resolve before such a change, a creation, or a change it doesn't know;
- a transition's own ID, and a removal's or merge's `transitions`, which the step can't recover: a merge writes its redirected transitions as new rows;
- a status named by a name no status of the workflow holds when the walk reaches it.

A workspace snapshot at schema 14 is brought to 15 on arrival with no step, as a step adds nothing: its history rows keep no `ids`, are applied as they are, and are matched by name.

## What a build on either side sees

Operations change in no way: no operation kind or body version changes ([ADR 0015](0015-sync-operations-and-ids.md), [ADR 0019](0019-typed-sync-operations.md)). A machine that replays a workflow operation runs the change itself and writes its own history row, with `ids` at schema 15 and without them before.

- A build at schema 14 opening a database at 15 is refused, as for every schema step: "the database uses schema 15, newer than this CLI's 14; upgrade orcnotes".
- A build at schema 14 that meets a workspace snapshot written at 15, a share or a later share, refuses to apply it, as every build refuses a snapshot from a newer schema ([ADR 0019](0019-typed-sync-operations.md), workspace-rename FR-016): "a snapshot at schema 15 can't be applied at schema 14", which is a sync conflict there until that machine updates. Every schema step since 7 behaves this way. Schemas 10 to 15 are unreleased, so only builds from `main` meet it.
- A build at 15 that meets a snapshot written at 14 applies it, as above.
- The released 0.6.0 is at schema 9, and already refuses a database or snapshot at 10 or later: this step changes nothing for it. No release judges later shares at all: that code is new in [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268).

## Considered Options

- **Keep matching by name, and match more carefully.** Rounds 9 and 10 did this, and the model kept finding cases each rule missed: a name says what a row was called at the time of a change, not which row it was.
- **Columns or a table of the rows each change touched.** A foreign key can't name a row the change removed, every snapshot step and trigger of `workflow_changes` would change, and the share already carries the change's text. A field of that text needs neither.
- **Record IDs only from now on.** Rows from before would never match by ID, and the redo would keep needing name matching for them indefinitely. The backfill gives every row it can resolve its IDs, and only the rows listed above fall back.
- **Recover transitions' IDs from their ends.** A merge deletes and writes again each transition it redirects, under a new ID, so the transitions with those ends now may not be the ones the change touched.
