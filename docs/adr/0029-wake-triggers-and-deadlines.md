---
status: accepted
---

# Store wake triggers, park reasons, and deadlines in schema version 13, and derive the park

> Amended on 2026-12-29: unlinking a trigger that has finished or was deleted moves the entry's last check to the trigger's end, when that is later, so its staleness still counts from where the end of the park put it ([issue #256](https://github.com/Hexsis-LLC/orc-notes/issues/256), `agent-paper-cuts` FR-046). It adds no field to the operation or its effects: each copy derives the time when it replays the unlink. A copy on 0.11.0 or earlier keeps the old last check, so it can show the entry overdue sooner, until the entry's next check. The retro finds that end by the times of the trigger's versions. With a clock set back between the trigger's end and the unlink, it finds none, so it counts from the old last check, while the overdue list and the checkpoint count from the trigger's end. It can't go by the order the versions were written in: when the trigger is removed for good, only its last version stays, written after the unlink and given the time the trigger ended. A trigger that is reopened or restored after the unlink, ends again, and is then removed for good keeps only the time of its last end, so from then on the retro finds no end by the unlink's time and counts from the old last check. The moved last check can also delay a checkpoint's question: when a log line named the entry before the trigger's end and a revisit time is still ahead, the checkpoint no longer raises `entry_not_updated` for that line, and the entry comes up as `revisit_due` once that time passes. The delay is accepted, because the last check that was really made isn't stored: storing it needs a schema step, and the versions can't always tell an entry's own change from a workflow-wide one, which doesn't count as a check. Because each copy derives the last check, a repeated write that its writer counted as a check of an overdue entry is replayed as one, without judging again whether the entry is overdue.

> Amended on 2026-12-28: a version whose only change is to `deadline_at` still never counts toward `next_step_stale`, but one whose only change is to the checklist now does when a log line has named the entry since its next step was set or confirmed, so the comparison under [Columns](#columns) holds only without such a line ([decision](../product-decisions.md#take-the-recommended-options-for-agent-paper-cuts), `agent-paper-cuts` FR-001).

> Amended on 2026-12-25: the first build of shared workspaces, which no release had, is deleted ([decision](../product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](0031-shared-workspaces-from-parts.md)). No operation is replayed into another machine's own database, so there's no undo log, no rewind, and no sync conflict. An operation applies only in a read-only copy, and one that can't be applied stops that copy instead of becoming a conflict. The columns, the body versions, `wake_since`, and how a park is decided stand.

The owner chose a wake trigger, a deadline separate from the revisit time, and a waiting view ([decision](../product-decisions.md#park-entries-until-another-entry-finishes-and-give-them-deadlines)), and the Cadre track `wake-triggers-deadlines` builds them ([spec](../../.cadre/archive/wake-triggers-deadlines/spec.md)). This records the schema step, how an entry's park is decided, how the new writes sync, and what replay checks again: choices that are hard to reverse once machines sync them.

Sync phase 6 took schema versions 11 and 12, so this step is version 13. Like every migration, it runs forward only, backs the database up first inside the migration's write lock ([ADR 0002](0002-storage-location-and-schema-shape.md)), and keeps every row. It invents no park, trigger, or deadline.

## Columns

| Column                             | Holds                                                                                                                                                      |
| ---------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `entries.wake_on_id`               | The entry's **Wake trigger**: a foreign key to `entries`, or null.                                                                                         |
| `entries.wake_on_version`          | The trigger's version the park was written against, as this machine numbers it, or null with no trigger.                                                   |
| `entry_versions.wake_on_version`   | The entry's `wake_on_version` as the version left it, so the retro counts each past park from the trigger's version that park was written against.         |
| `entries.park_reason`              | Why the entry was parked, kept until the park is cleared, or null. Parks from before this version have none.                                               |
| `entries.deadline_at`              | The entry's **Deadline**, an RFC 3339 time, or null. Independent of the park.                                                                              |
| `workspaces.deadline_warning_secs` | The workspace's **Deadline warning** threshold, null for the default of 2 days. Its changes are rows in `workspace_setting_events`, like other thresholds. |

The step adds columns to tables that already sync and adds no table. Because the trigger is a foreign key, workspace snapshots, read-only copies, and the undo log's set-aside of rows that name a rewound row carry it by global ID without code of their own: each finds row references through `pragma_foreign_key_list` ([ADR 0028](0028-two-way-replay.md)).

Two tables are rebuilt, because SQLite can't change a `CHECK` constraint:

- `checkpoint_items`: its kinds gain `deadline_near` and `deadline_passed`, each about an entry, and its outcomes gain `on-track` and `still-needed`.
- `workspace_setting_events`: its setting names gain `deadline_warning_secs`.

Each keeps every row, global ID, index, and trigger it had: the global-ID trigger and index of `checkpoint_items`, its received-time triggers from schema 12, and the history trigger of `workspace_setting_events`. The step installs them again after the rebuild, from the same definitions the earlier steps used, and a test compares both tables' triggers and indexes with a database still at version 12.

An entry version's snapshot gains `wake_on` (the trigger's short ID), `park_reason`, and `deadline_at`. A snapshot from before version 13 reads them as none, so `entry diff` and `changes` report a change to them.

A version whose only change is to `deadline_at` doesn't count toward `next_step_stale`, as a version whose only change is to the checklist doesn't (retro-findings FR-111): a new deadline doesn't change the work or its next step. Such a version doesn't restart the entry's last check either, so it can't hide overdue work.

A workspace snapshot at version 12 is brought to version 13 on arrival, one step, as every earlier step is ([ADR 0024](0024-rename-a-workspace-with-former-names.md)); one that already carries a column version 12 doesn't have is refused. A machine share needs no step, since it carries no entries or workspaces.

## The park is derived

An entry is **parked** while it has a revisit time in the future, or a trigger that hasn't finished since the park was written, or both, and the park ends at whichever ends first. Nothing is stored for "parked": the CLI, checkpoints, the retro, and the app compute it from the entry's revisit time, its trigger, and the trigger's versions after `wake_on_version`. The retro, which reads past versions, takes each version's own `wake_on_version`, so a park that ended when its trigger finished stays ended in the versions written under it, even after the entry is parked on the reopened trigger again.

So when a trigger finishes or is deleted, no write follows on the parked entry, on this machine or any other. Its next checkpoint raises `blocker_finished`, since the trigger is one of its blockers. An entry's staleness counts from the latest of its last check, its revisit time once that has passed, and the time its trigger finished. The trigger finished at its first version after `wake_on_version` in a finished status, by that version's time written, or when it was deleted; the time written is the writer's, so every machine computes the same time. A park ends for good: a trigger reopened after it finished doesn't park the entry again, and `--wake-on` on it again parks the entry anew, against its version then.

A park has one trigger, and the trigger is always one of the entry's blockers: `--wake-on` adds the "blocked by" link when it is missing, under every rule `entry link` keeps. Removing that link clears the trigger. Any write that sets the entry's next step, status, or workflow without `--revisit` or `--wake-on` clears the whole park, and so does finishing the entry. The deadline is never part of the park.

### Options considered

- **Store a parked flag and clear it when the trigger finishes.** Rejected: the trigger's finish would need a second write on the parked entry, on every machine that holds it, which replay would have to order and could conflict on. A derived park needs neither.
- **Wake a parked entry by changing it when the trigger finishes**, for example by setting its revisit time to now. Rejected for the same reason, and because it would put a write in the entry's history that no agent made.
- **Allow several triggers.** Rejected by the orchestrator: one trigger covers the cases seen, and several need rules for "any" or "all" that no one asked for.

## What syncs

Each new field has a field in a typed operation ([ADR 0019](0019-typed-sync-operations.md)), at the kind's next body version:

- `entry.next`, `entry.touch`, and `entry.status` are at 2 and go to 3. They add `wake_on`, which names the trigger by global ID, as `entry.link` names its blocker, and `entry.next` adds its `reason`. `entry.status` keeps its `reason` as the park's reason, and `entry.touch` its note. With `wake_on`, each adds `wake_since`: the trigger's version the writer saw, so every machine writes the same `wake_on_version` whatever versions of the trigger it has received since. A version's number can differ between machines in a linked workspace, since a rewind renumbers the versions it applies again, so `wake_since` names the version by the operation that wrote it (`{"op": <id>}`), the ID replay keeps on every machine, and by its number (`{"version": <n>}`) only when no operation wrote it, as for a version from before the workspace synced, which no rewind renumbers. Each machine stores its own number for that version.
- `entry.add` goes to 2 with `deadline`; `workspace.set` goes to 3 with the deadline warning; a new kind, `entry.deadline`, at 1, carries a set, move, or clear with its reason.
- `entry.unlink` keeps its body: clearing the trigger follows from replaying it.

An operation records the new version only when it carries a new field; one that doesn't is written at the version before, as `log.add` and `checkpoint.settle` do. So a machine on an older build keeps replaying every write that doesn't use the new fields, and a build that doesn't know a body version refuses that operation and stops the workspace's sync at it until Orc Notes is updated ([ADR 0028](0028-two-way-replay.md)). Readers for every earlier version are kept.

## What replay checks again

Every new write replays through the same rules, in the service's order, on every machine that applies it ([ADR 0028](0028-two-way-replay.md)). Replay checks again only what keeps the data whole:

- the trigger names a live entry of the same workspace, other than the entry itself;
- the added "blocked by" link keeps every rule `entry link` keeps, `LINK_LOOP` among them;
- `entry.deadline` changes an unfinished entry.

A failure there becomes a sync conflict that holds its session (`SYNC_CONFLICT_PENDING`), with the same short ID on every machine.

The writer alone judges `WAKE_ON_FINISHED`, `REASON_REQUIRED`, `NO_CHANGE`, and that a revisit time or deadline is in the future: these depend on what the writer saw when it wrote. So a park whose trigger another machine finished or deleted first applies, with its park already ended, and the next checkpoint raises `blocker_finished`; a deadline change whose effect is already so applies as nothing. Durations are read against the operation's time, as revisit times are.

### Options considered

- **Recheck every rule on replay.** Rejected: a write that was valid when its writer made it would become a conflict whenever another machine moved first, though nothing is lost by applying it. A conflict holds the session until an agent settles it, so it is kept for data that would otherwise break.
- **Drop a park whose trigger finished first.** Rejected: it would lose the reason and the revisit fallback the writer recorded, and the entry's history would differ from what its writer saw.
