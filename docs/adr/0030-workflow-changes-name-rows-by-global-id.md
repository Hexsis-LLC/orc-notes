---
status: accepted
---

# Name the rows a workflow change touches by global ID, in schema version 15

> Amended on 2026-12-25: the first build of shared workspaces, which no release had, is deleted ([decision](../product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](0031-shared-workspaces-from-parts.md)), and with it the redo of a later share, the only reader of the global IDs a workflow change records, and `sync show`'s `unsure` mark. Schema 15 and what it records stand: each workflow change still records its `ids`, and workspace snapshots carry them.

> Amended on 2026-12-22: a workflow's `delete` also records `statuses`, the statuses it takes away, so a sync conflict over an operation that names one of them alone says what took it away ([#277](https://github.com/Hexsis-LLC/orc-notes/issues/277)).

> Amended on 2026-12-19: a change that lacks an ID its judgement needs is no longer matched by name; the redo holds the share's change back and lists it as unsure, keeping the workspace's write (round 12 of [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review).

> Amended on 2026-12-20: a row the share adds whose name, or ends, a row here holds in a workflow the redo can't judge is unsure too, never standing for that row by name (seed 761564 of the review's model, after round 13).

> Amended on 2026-12-20: an entry's move into a row the share adds that's unsure because a row here holds its name is kept as here too, an unsure clash, so no redo leaves it waiting on that row (round 14 of [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review, M-B).

> Amended on 2026-12-20: a merge also records `kept_requires_reason`, the transitions whose reason mark it kept, and the redo takes only those as marks the merge changed (round 13 of [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review, H1).

A redo of a later share merges its workflow changes into the workspace by the rows each change touched ([ADR 0028](0028-two-way-replay.md), the amendments for rounds 8 to 10 of [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review). Until now a history row of `workflow_changes` named those rows only by name: a status by the name in the change, a transition by the names of its ends, and a deleted workflow by its last name. A name doesn't stay with a row. A status renamed and a new one given its old name, a status merged into another that then takes the merged one's name, or a workflow created under a name another workflow was renamed to, all name a different row than the change touched. Rounds 9 and 10 matched names more carefully, following renames forward and back, and the randomized model of the redo kept finding new ways to lose a write: round 10 ended with 16 cases it couldn't settle. Round 11 asked for the rows a change touches to be recorded by global ID, with the redo matching by ID ([#268](https://github.com/Hexsis-LLC/orc-notes/pull/268), round 11). This records that format, the schema step that fills it in for rows written before, and what a build on either side of it sees: choices that are hard to reverse once machines sync them.

## The change records `ids`

Each history row of a workflow change keeps its change as before, a JSON object with its `action` and names, and adds `ids`: the global ID of each row it touched, by the field that names it.

| Action                                                  | `ids`                                                                                        |
| ------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| `create`, `rename`                                      | `workflow`                                                                                   |
| `delete`                                                | `workflow`, `statuses`                                                                       |
| `add_status`, `rename_status`, `set_status`             | `workflow`, `status`                                                                         |
| `remove_status`                                         | `workflow`, `status`, `move_to` when given, and `transitions`                                |
| `merge_status`                                          | `workflow`, `from`, `into`, `transitions`, and `kept_requires_reason`                        |
| `add_transition`, `set_transition`, `remove_transition` | `workflow`, `transition`, `from` unless it's from any status, `to`                           |
| `move_entries`                                          | `workflow`, `from`, and the workflow and status the entries moved to, `to_workflow` and `to` |

`transitions` lists the transitions a status's removal or merge took away, every one from or to the status as the change found them. A transition the other side added to the same status since isn't among them, so the redo no longer takes it for one the removal took away. A row's global ID is read before the change removes it, so a removal names the row it removed.

`statuses` lists the statuses a workflow's delete took away with it. The redo of a later share doesn't read it: a sync conflict does, to say what took away a status an operation names ([ADR 0028](0028-two-way-replay.md)).

`kept_requires_reason` lists the transitions whose reason mark a merge kept, beside the change's list of them by name: a redirected transition that landed on one the status it merged into already had, which takes the stricter mark, and one redirected into that status that carries the merged status's mark. Those are the only marks the merge changed. A transition into or out of the status it merged into that the merge redirected nothing onto keeps its mark as it was, so a share's change of that mark isn't a clash with the merge.

`ids` is for sync alone. What a person or agent reads of a change is as before: carry-out's `changes` and the labels `sync show` gives the share's history rows leave `ids` out. What `sync show` adds is the `unsure` mark below.

## The redo matches by ID, never by name

A later share's redo ([ADR 0028](0028-two-way-replay.md)) reads each history row of either side and matches the rows it names by the IDs it records alone: a field `ids` holds is that row, whatever it's named since. A removal or merge names the transitions in its `transitions`.

Each judgement needs particular IDs. A change that lacks one is unsure:

| Change                                                  | Judging it needs                                                            |
| ------------------------------------------------------- | --------------------------------------------------------------------------- |
| any change                                              | `workflow`, or the history row's `workflow_id` while its workflow stands    |
| `add_status`, `rename_status`, `set_status`             | `status`                                                                    |
| `remove_status`                                         | `status`, `move_to` when the change moves entries, and `transitions`        |
| `merge_status`                                          | `from`, `into`, `transitions`, and `kept_requires_reason` once it kept any  |
| `add_transition`, `set_transition`, `remove_transition` | `transition`, or `to` and, unless the transition is from any status, `from` |
| `create`, `rename`, `delete`, `move_entries`            | nothing more                                                                |

Nine rounds of following renames by name kept finding the next way to lose a write, so no change is decided by name (round 12 of [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review). When the share's change, or the workspace's change it's judged against, is unsure, the redo neither applies the share's change nor decides it by name:

- it keeps the workspace's write;
- it holds back the share's change: what the share holds otherwise of that workflow's statuses and transitions, the rows of them it holds that the workspace lacks, the entries' moves its removals, merges and deletions made, the rows naming what it holds back, and its history rows;
- it lists each in the conflict as `unsure`, a clash kept as here, so the agent redoes it, keeping the workspace's write, or drops it, letting the share's go, as with any clash.

A deleted workflow's history row from before schema 15 records neither `workflow` nor a `workflow_id`, so it makes every workflow the workspace holds unsure. A workflow the workspace doesn't hold, and a row the share's change records adding, have nothing here to be judged against, and are added as before, unless a row here in a workflow that's unsure holds its name, or, for a transition, its ends. Such a row here is one the redo keeps, as a workflow whose deletion lacks its IDs, and the share's row would take its name or stand for it by name, so the share's row is unsure too, with its statuses, transitions and history rows, and the workspace's row stays; an entry's move into it is kept as here, an unsure clash. Nothing unsure waits on anything, so a redo settles the conflict, and a redo again holds back the same. This keeps every write, applied, listed or dropped, and narrows no decision; it lists more as unsure only while history rows from before schema 15 remain.

Each history row is held against the other side's by what it holds, and that comparison leaves `ids` out, so a row one machine wrote with `ids` and another holds without them, or with fewer, is the same row. A share and a workspace on either side of the schema step therefore still settle, each row matched by ID where either side's copy of the row it judges records one, and held back as unsure where neither does.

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

Every row of a workflow that stands gets `ids.workflow`. These stay without an ID, which makes their changes unsure:

- every row of a deleted workflow, whose `workflow_id` is null;
- a status a removal or merge took away, as `status` and `from`, and every name the walk can no longer resolve before such a change, a creation, or a change it doesn't know;
- a transition's own ID, a removal's or merge's `transitions`, and a merge's `kept_requires_reason`, which the step can't recover: a merge writes its redirected transitions as new rows;
- a status named by a name no status of the workflow holds when the walk reaches it.

A workspace snapshot at schema 14 is brought to 15 on arrival with no step, as a step adds nothing: its history rows keep no `ids`, are applied as they are, and their changes are unsure.

## What a build on either side sees

Operations change in no way: no operation kind or body version changes ([ADR 0015](0015-sync-operations-and-ids.md), [ADR 0019](0019-typed-sync-operations.md)). A machine that replays a workflow operation runs the change itself and writes its own history row, with `ids` at schema 15 and without them before.

- A build at schema 14 opening a database at 15 is refused, as for every schema step: "the database uses schema 15, newer than this CLI's 14; upgrade orcnotes".
- A build at schema 14 that meets a workspace snapshot written at 15, a share or a later share, refuses to apply it, as every build refuses a snapshot from a newer schema ([ADR 0019](0019-typed-sync-operations.md), workspace-rename FR-016): "a snapshot at schema 15 can't be applied at schema 14", which is a sync conflict there until that machine updates. Every schema step since 7 behaves this way. Schemas 10 to 15 are unreleased, so only builds from `main` meet it.
- A build at 15 that meets a snapshot written at 14 applies it, as above.
- The released 0.6.0 is at schema 9, and already refuses a database or snapshot at 10 or later: this step changes nothing for it. No release judges later shares at all: that code is new in [#268](https://github.com/Hexsis-LLC/orc-notes/pull/268).

## Considered Options

- **Keep matching by name, and match more carefully.** Rounds 9 and 10 did this, and the model kept finding cases each rule missed: a name says what a row was called at the time of a change, not which row it was.
- **Fall back to names where an ID is missing.** Round 11 did this, following each side's renames, and round 12's review found more such cases, each losing a write unlisted. Holding an unsure change back as a clash costs listed conflicts only while history from before schema 15 remains, and never decides a write wrongly.
- **Columns or a table of the rows each change touched.** A foreign key can't name a row the change removed, every snapshot step and trigger of `workflow_changes` would change, and the share already carries the change's text. A field of that text needs neither.
- **Record IDs only from now on.** Rows from before would never match by ID, and the redo would keep needing name matching for them indefinitely. The backfill gives every row it can resolve its IDs, and only the rows listed above fall back.
- **Recover transitions' IDs from their ends.** A merge deletes and writes again each transition it redirects, under a new ID, so the transitions with those ends now may not be the ones the change touched.
