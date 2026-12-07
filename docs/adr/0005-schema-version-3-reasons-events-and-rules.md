---
status: accepted
---

# Store reasons, events, rules, and acknowledgements in schema version 3

> Amended on 2026-11-29: a finished entry (live, in a done-group status) has no live unfinished blocker and no live unfinished child, on every path, not only when it finishes. Linking a finished entry as blocked by an unfinished one is refused with `ENTRY_BLOCKED`, and an unfinished child under a finished entry (`entry link --part-of`, `--replace`, `entry add --part-of`, `fog promote`) with `ENTRY_HAS_UNFINISHED_CHILDREN`. Reopening, restoring, or moving to another workflow (one by one or by a workflow change) an entry into an unfinished status while it is a child or a blocker of a finished entry is refused the same way, naming the finished entry: finished work reopens top-down, the finished entry first ([decision](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)).

> Amended on 2026-11-29: schema version 4 adds `entries.checked_at`, the entry's staleness clock, and an entry is overdue when more time than its status's rule allows has passed since its `checked_at`, not its `updated_at`. The clock moves only on an entry-level change to that entry (its title, body, status, workflow, human note, session, deletion, or restore) and on `entry touch`; workflow-wide changes (renames, regroups, needs-human marks, merges, and moves of a status's entries) and links, whose versions still move `updated_at`, leave it as it is. The migration backs the database up (`ornotes.db.backup-v3-<time>`) and sets each existing entry's `checked_at` to its `updated_at` ([decision](../product-decisions.md#enforce-the-staleness-rules-agents-declare)).

> Amended on 2026-11-29: schema version 4 also lets `pending_instructions.moment` be `close`, which a refused `session close` stores for the close instructions it found unacknowledged ([ADR 0006](0006-acknowledgement-model.md)). SQLite can't change a `CHECK`, so the migration rebuilds the table with the same columns and primary key `(session_id, instruction_id)` and copies every row; existing rows keep their `start` or `write` moment ([decision](../product-decisions.md#have-agents-acknowledge-due-instructions)).

> Amended on 2026-11-29: `NO_PATH_TO_DONE` refuses a workflow change only for the unfinished statuses the change itself leaves with no path, along transitions, to a done-group status; a status already stranded before the change doesn't block it. The check compares the workflow before and after the change, so a workflow from before the rule, which can hold a stranded status, can still be repaired in several steps, where refusing every change while any status is stranded would block the repair itself. So that such statuses aren't hidden, `workflow show` and the workflow reference `ornotes instructions` prints list each workflow's stranded statuses (JSON `stranded`, an array of status names, empty when there are none; text `stranded (no path to a done status): …`) (spec FR-036, PR #27 round 1 review).

> Amended on 2026-11-29: schema version 5 adds next steps, follow-ups, checkpoints, friction, and workspace thresholds; [ADR 0010](0010-tracking-health-schema-version-5.md) records them. A change of an entry's next step is now also an entry-level change, so it moves `checked_at`. Version 5 invents nothing for existing data either, but "because CLI updates never change an existing workspace" is narrowed: the CLI's new rules and default thresholds apply to existing workspaces once it is updated, though it still changes no workspace's workflows or instructions ([decision](../product-decisions.md#let-agents-define-and-evolve-their-own-workflows)).

> Amended on 2026-12-01: schema version 6 gives each history row the operation that wrote it (`op`), the machine that wrote it (`written_on`), and when this machine applied it (`applied_at`), null for rows from before; `workspace_setting_events` is rebuilt with its rows unchanged so it also keeps idle-after changes (`session_idle_after_secs`), whose `user_said` is null unless the change gave the user's words ([ADR 0002](0002-storage-location-and-schema-shape.md)).

> Amended on 2026-12-04: a workspace's rename requires a reason too, kept in schema version 8's `workspace_renames` with the rename ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](0024-rename-a-workspace-with-former-names.md)).

> Amended on 2026-12-04: on connected machines, global and harness instructions apply on every machine, and one can be kept to one machine (the Cadre track `sync-service`, phase 5, [decision](../product-decisions.md#apply-global-and-harness-instructions-on-all-the-owners-machines)). Each machine keeps the others' global, harness, and machine instructions from their copies as rows it doesn't own, by global ID, and brings them up to date before the CLI works out what's due, only when a copy's cursor moved. They come due, stay pending, and are acknowledged per session, on the session's machine, and their `added` and `edited` events are recorded here as they're kept, so an `every:<N>` cadence counts as it does for this machine's own. Changing one is refused with `INSTRUCTION_ON_OTHER_MACHINE`; the owning machine's edit or removal checks only its own sessions' pending instructions. When the owning machine edits one pending here, it stays pending with a `notice:`; when it removes one or keeps it to another machine, it stops being pending, with a `notice:`. One whose number clashes with this machine's, from a machine not yet updated, isn't kept until that machine updates, and `sync status` says so. Later, in round 1 of PR #142's review: a live instruction holding a number, this machine's own or one kept from another machine, wins over a renumbering pointer from that number, and acknowledging or carrying out an instruction looks among the session's pending ones first; a reference naming no machine to a number both could mean is refused with `REFERENCE_AMBIGUOUS`, naming each. A kept instruction whose update is held back stops applying, and stops being pending, until the update applies. Once the sync service no longer lists the machine that owns kept instructions, they stop applying and stop being pending, with a `notice:`, and `orcnotes instructions` lists them as not applied, since they can't be changed from here; listed again, and shared again, they apply again. A copy of another machine also holds each instruction that machine's sessions acted under but doesn't own, from this machine's database or the owning machine's copy, with its owner, so its holds, acknowledgements, and carried-out instructions replay.

The strict CLI records why every consequential change happened, keeps fog and instructions in history instead of deleting them, enforces the staleness rules agents declare, holds writes until instructions and the skill are acknowledged, and keeps a human note on entries ([decisions](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)). Schema version 3 adds what that needs to the database ADR 0002 describes, in one forward-only migration after version 2's session log. As with every migration, the core backs up an existing database first (`ornotes.db.backup-v2-<time>`) and keeps every row.

## Columns

| Table | New columns |
| --- | --- |
| `statuses` | `requires_reason` (0 or 1, default 0): moving an entry into the status needs a reason. `check_within_secs` (null, or a whole number of seconds above 0): the status's check-within **Staleness rule**. |
| `transitions` | `requires_reason` (0 or 1, default 0): moving an entry along the transition needs a reason. |
| `workspaces` | `session_idle_after_secs` (null, or seconds above 0): the workspace's idle-after rule for its sessions. |
| `entries` | `human_note` (null or text): the entry's current **Human note**. |
| `entry_versions` | `reason` (null or text): why the version was written. `human_note` (null or text): the human note as it was at that version. |
| `workflow_changes` | `reason` (null or text). |
| `fog_items` | `resolution` (null while the fog item is open, else `promoted` or `dismissed`), `resolved_at`, `reason` (the dismissal's reason), and `promoted_entry_id` (the entry a promotion created). |
| `instructions` | `removed_at`, `removed_reason`, and `removed_session_id`: a removed instruction is marked, never deleted, and keeps its `i<N>` ID. |

## Tables

| Table | Holds |
| --- | --- |
| `session_events` | One row per session change: `session_id`, `kind` (`started`, `resumed`, `harness_changed`, `closed`, `reopened`, `deleted`, `restored`, or `kept`), `reason`, `details` (JSON, such as `{"from": "codex", "to": "t3-code"}`), the acting session, and the time. |
| `fog_events` | One row per fog change: `fog_id`, the acting session, `kind` (`added`, `retitled`, `moved`, `promoted`, or `dismissed`), `reason`, `details` (JSON: old and new title, the sessions and entries a move went between, the promoted entry), and the time. |
| `instruction_events` | One row per instruction change: `instruction_id`, `kind` (`added`, `edited`, or `removed`), old and new text and cadence, `reason`, `details` (JSON: for a removal, the sessions where it was pending), the acting session if any, and the time. |
| `pending_instructions` | The instructions due and not yet acknowledged in each session: `session_id`, `instruction_id`, `moment` (`start` or `write`), the write count that made it due, and when it came due. One row per session and instruction. |
| `instruction_acks` | Every **Acknowledgement** of an instruction: `session_id`, `instruction_id`, `moment` (`start`, `write`, or `close`), when it came due, when it was acknowledged, and the agent's `note`. |
| `skill_acks` | Every acknowledgement of the skill: the CLI `version`, the skill's `content_hash`, and the time, unique per version and hash. It belongs to no workspace, because the skill belongs to the machine. |

## Rules the schema serves

- **Reasons stay in history.** An entry's reason goes on the version the change writes, a workflow change's on its row and on each moved entry's version, and session, fog, and instruction reasons on their events. Rows written before version 3 keep a null reason, which the CLI shows as "no reason recorded".
- **Human notes stay out of snapshots.** The note lives in its own columns, not in the version's JSON snapshot, so no read that serves a snapshot can carry it to an agent by accident. A change to the note writes a version whose changed fields include `human_note`.
- **Fog and instructions resolve instead of disappearing.** Only fog with a null `resolution` is open: it alone blocks finishing an entry or closing a session. A removed instruction is never due again.
- **Staleness is computed, not stored.** An entry is overdue when it is live and unfinished, its status has a rule, and more time than the rule allows has passed since its `updated_at`. A session is stale when it is open and not deleted, its workspace has a rule, and more time has passed since the later of its `last_activity_at` and its latest `kept` event.
- **Migration invents nothing.** Version 3 adds no pending instruction, acknowledgement, event, or reason mark to existing data, and leaves existing workflows as they are, because CLI updates never change an existing workspace.

## Considered Options

- **Version sessions and fog items like entries.** Rejected: their state is a handful of fields, and what agents need is the sequence of changes with reasons, which an events table gives directly and `changes` can merge by time.
- **Delete promoted and dismissed fog, keeping only events.** Rejected: the CLI always shows dismissed fog to agents, and a row with a resolution answers that with one query.
- **Store staleness rules as text durations.** Rejected: seconds compare directly in SQL, and the CLI formats them back as durations.
- **Keep human notes in the snapshot JSON.** Rejected: every snapshot read would then have to strip the note, and one missed path would show it to agents who didn't ask.
- **Mark a session stale with a stored flag.** Rejected: a flag would need a writer to set it as time passes; computing it on read needs none.

Accepted on 2026-11-29 ([decision](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents), [issue #26](https://github.com/exaby73/or-notes/issues/26)).
