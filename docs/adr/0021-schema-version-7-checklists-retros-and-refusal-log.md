---
status: accepted
---

# Store checklists, revisit times, retros, and a refusal log in schema version 7

> Amended on 2026-12-29: a repeated hold's one line starts with `REFUSED <CODE>: nothing was changed.`, and `CONTEXT_CHECK`, whose repeat prints its whole list, ends with it ([ADR 0004](0004-cli-output-contract.md)). Beside the refusal log's row, a refused write that names a session and changed nothing is counted in the `sync_state` row `refused_write:<session's global ID>`: how many since the session was last told, and the newest one's code, command name, and time, never an argument. The session's next command that succeeds prints one notice from it and clears it, or, when another write was refused in between, takes off only the ones it told. The row stays on this machine: it's in no operation and no full copy, and goes when its session is removed or its workspace deleted. A failure to write or clear it never reaches the command (`agent-paper-cuts` FR-012, FR-013). A log of its own wasn't needed: the refusal log keeps no mark of what an agent has seen, and trims rows by age across every session.

> Amended on 2026-12-28: a change only to the checklist counts toward `next_step_stale` when a log line has named the entry since its next step was set or confirmed, since that change also settles whether the entry was updated after the line. Without such a line it still doesn't count. `still-current` on a `blocker_finished` item is now refused without a note, as this ADR said it should be, except in a replay ([decision](../product-decisions.md#take-the-recommended-options-for-agent-paper-cuts), `agent-paper-cuts` FR-001, FR-006).

> Amended on 2026-12-04: a `WORKSPACE_RENAMED` refusal is logged with the renamed workspace's `workspace_id`, found from the refusal's `details.now`, the workspace's name now, rather than from the folder the command ran in, which a former name never finds. So the refusal counts in that workspace's retro wherever the former name came from ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](0024-rename-a-workspace-with-former-names.md)).

The owner's retro of 2026-12-01 found slips Orc Notes should have caught ([decision](../product-decisions.md#run-retros-on-sessions-continuously-and-build-what-they-find)), and the Cadre track `retro-findings` builds what it found ([spec](../../.cadre/archive/retro-findings/spec.md)). This records the schema, the rules it serves, and the choices that are hard to reverse once machines sync them: what each new table holds, what syncs and what stays on the machine, how a repeated hold is recognised, the checkpoint's kinds and their order, and the reopen transitions the migration adds.

Like every migration, version 7 runs forward only, backs the database up first inside the migration's write lock ([ADR 0002](0002-storage-location-and-schema-shape.md)), and keeps every row.

## Tables and columns

| Table                                                        | Holds                                                                                                                                                                                                                                                                                |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `entry_checklist_items`                                      | One row per **Checklist** item: `entry_id`, `number` (1, 2, … within the entry, never reused), `text`, `state` (`open`, `ticked`, or `waived`), `evidence` (a tick's), `reason` (a waiver's), `added_at`, `added_session_id`, `settled_at`, `settled_session_id`, and a global ID.   |
| `entries.revisit_at`                                         | The entry's **Revisit time**, or null.                                                                                                                                                                                                                                               |
| `retros`                                                     | One row per recorded **Retro**: `session_id`, `number` (shown as `r<N>`, counting up within the session), `summary`, `since` (the start of the window it covered), `recorded_at`, and a global ID.                                                                                   |
| `retro_links`                                                | What a retro produced: `retro_id`, `kind` (`instruction`, `issue`, or `entry`), and the instruction or entry row, or the issue's URL.                                                                                                                                                |
| `refusals`                                                   | The **Refusal log**: `code`, `command` (the subcommand path, such as `entry status`, with no arguments), `workspace_id` (null when none was resolved), `session` (the name given with `--session`, or null), `hold` (a hold's fingerprint, or null), and `refused_at`. No global ID. |
| `workspaces.context_check_every`, `context_check_after_secs` | The **Context check**'s thresholds, null for the defaults ([ADR 0022](0022-compaction-recovery.md)); their changes are rows in `workspace_setting_events`.                                                                                                                           |
| `sessions.context_active_secs`, `context_last_write_at`      | The session's **Active time** since its latest start, resume, reopen, or context check, and its last counted write's time ([ADR 0022](0022-compaction-recovery.md)).                                                                                                                 |
| `session_check_prints`                                       | When a plain `session check` last printed each session's instructions, which `--have-all` needs first ([ADR 0022](0022-compaction-recovery.md)). One row per session, no global ID.                                                                                                  |
| `session_events` kind `context_checked`                      | A context check the agent answered with `session check`, with the session's write count and the answer in its details.                                                                                                                                                               |

`checkpoint_items` is rebuilt, because SQLite can't change a `CHECK` constraint: every row, global ID, and trigger is kept, and the kind check gains `checklist_open`, `human_step_misplaced`, `blocker_finished`, and `revisit_due`, each about an entry. It gains an index on `(entry_id, kind)`, since opening a checkpoint looks up each entry's earlier `blocker_finished` and `revisit_due` items; without it, a database with about 100,000 settled items took 700 ms to open one.

An entry version's snapshot gains `checklist`, the items as they stood, and `revisit_at`; a snapshot from before version 7 reads them as empty and null. A checklist change writes one version whose changed fields name `checklist`, with the evidence or reason as the version's reason.

**The migration invents nothing**, with one exception the owner allowed ("Allow, baseline-only"): it adds the baseline's reopen transitions to each `work`, `question`, and `check` workflow that still matches the baseline from before this version. It compares statuses (names, groups, needs-human and reason marks, order) and transitions (with reason marks), ignoring check-within rules, which agents are told to add. Each addition is a workflow change with the reason "Orc Notes 0.4.0 adds the baseline's reopen transitions" and no acting session, and moves no entry. Every other workflow is left as it is.

## What syncs

The sync plan's five rules hold ([decision](../product-decisions.md#build-sync-to-the-approved-plan)):

- Checklist items and retros are a session's work: they sync, belong to their session, and are in every workspace snapshot and machine share.
- The context-check thresholds are shared configuration and sync like the other thresholds.
- The refusal log and `session_check_prints` belong to the machine. They are in no operation, snapshot, or share, and replay never writes them.
- A session's active time is set by its writes and their own times, so replay reproduces it, and a `context_checked` event comes from the `session.check` operation.

Each new write kind has its own typed operation ([ADR 0019](0019-typed-sync-operations.md)): `entry.checklist.add`, `entry.checklist.tick`, `entry.checklist.waive`, `entry.reopen`, `retro.record`, and `session.check`. `entry.next`, `entry.touch`, and `entry.status` gain `revisit`, and `workspace.set` the context-check thresholds, in body version 2; readers for version 1 are kept.

## The refusal log

- Every CLI refusal after the data folder is in place writes one row: a rule refusal under its code, and a usage error as `USAGE` when the database already exists. Refusals that come before the data folder is settled (`ENV_VAR_RENAMED`, `NOT_INSTALLED_CLI`, `DATA_MOVE_FAILED`, `DATA_FOLDERS_CONFLICT`, a database too new or unreadable) are never logged, so a branch build never touches real data. A replayed operation's refusal isn't logged.
- Writing it isn't a session write: no write count, version, event, or pending row, and no operation. It never refuses and never changes the refusal's output or exit code; a failure to write it is ignored.
- The row and the refusal are the only change a refused command makes. Tests that check a refusal changes nothing compare every other table.
- It keeps the newest 10,000 rows: each insert deletes older rows in the same batch.

## Holds repeated mid-batch

Each hold refusal has a fingerprint, stored in `refusals.hold`:

| Code                   | Fingerprint                                      |
| ---------------------- | ------------------------------------------------ |
| `CHECKPOINT_PENDING`   | The checkpoint (`c<N>`) and its pending items.   |
| `INSTRUCTIONS_PENDING` | The pending instructions and when each came due. |
| `FRICTION_PENDING`     | The pending keys and their latest occurrences.   |
| `ENTRIES_OVERDUE`      | The overdue entries.                             |
| `CONTEXT_CHECK`        | The session's latest resume.                     |

When the refusal log already holds a refusal in the same session with the same code and fingerprint, the text is one line naming the hold and the read that lists it. JSON keeps the code and the full details, with `details.repeated` true, and a shortened message. A log that can't be read prints the full form.

## Checkpoint kinds

An entry raises at most one item, the first kind that applies, in this order: `overdue`, `drifting`, `next_step_missing`, `human_step_misplaced`, `blocker_finished`, `revisit_due`, `entry_not_updated`, `next_step_stale`. `checklist_open` (one per entry with open items), `open_fog`, `log_line`, and `friction` are raised beside them.

- `human_step_misplaced`: a live unfinished entry whose next step the human takes, in a status that doesn't need the human. Only the write that clears it settles it.
- `blocker_finished`: a blocker of the entry finished or was deleted after the entry's next step last changed and after the session's previous checkpoint opened. Raised even while the entry is parked. Settled by `entry next`, `entry status`, finishing, or `still-current` with a note.
- `revisit_due`: the entry's revisit time has passed, once per revisit time. Settled by `entry next`, `entry touch`, `entry status`, or finishing.
- `checklist_open`: settled when the last open item is ticked or waived, or `still-open` with a note.

Until its revisit time an entry raises no `next_step_stale` item and isn't overdue; from then, its staleness rule counts from the later of its last check and its revisit time.

## Rules

- **Checklists:** finishing an entry by any path, `dropped` included, is refused with `CHECKLIST_OPEN` while an item is open, in the shared finish checks (`entry::ensure_finish_checks` and `ensure_finish_checks_all`).
- **Reopening:** `entry reopen` moves a finished entry only along a transition its workflow has, to the first unfinished status, in the workflow's order, that a transition from its status reaches. Without one it is refused with `REOPEN_NOT_ALLOWED`.
- **A human's step:** a command that gives an entry a next step the human takes is refused with `HUMAN_STEP_NEEDS_HUMAN_STATUS` unless the entry's status after it needs the human; workflow changes that would leave such an entry outside one are refused too. Only what a change sets or moves is checked.
- **Loops:** `LINK_LOOP` now covers a loop over "part of" and "blocked by" together, found by one walk over both, with the chain in `details.path`.
- **Cadence:** an `every:<N>` or `every:<N>/<duration>` instruction counts its writes and its duration from its latest acknowledgement in the session, and never comes due on the write that acknowledges it ([ADR 0006](0006-acknowledgement-model.md)).

## Considered Options

- **Checklists as child entries.** Rejected: a plan's 19 checks would flood the map, checkpoints, and drift, and a check's evidence belongs on the check.
- **One `checklist_open` item per checklist item**, like `open_fog`. Rejected for one per entry: the checks are one commitment, and 19 items at every checkpoint is the friction this track removes.
- **Reopen without a transition.** Rejected: Orc Notes keeps enforcing the transitions agents define, and the baseline gains reopen transitions instead.
- **Show human-owned next steps in "Waiting on you" whatever their status.** Rejected as lenient: the status that needs the human carries the human note.
- **A built-in limit on revisit times.** Rejected: the time is the agent's own, as staleness rules are, and `revisit_due` brings the entry back.
- **Recognise a repeated hold by the batch**, a time window or the parent process. Rejected: the CLI keeps no state between calls, and a hold's own fingerprint is exact and survives a pause.
- **Record refusals as friction.** Rejected again ([ADR 0010](0010-tracking-health-schema-version-5.md)): refusals are counted for retros, and the agent still decides what is friction.
- **An unbounded refusal log, or one bounded by age.** Rejected for a row cap, which bounds the database whatever the rate: 10,000 rows is weeks of dogfooding and well under a megabyte.
- **A new code for mixed loops.** Rejected: it is the loop `LINK_LOOP` already names.

Accepted on 2026-12-02, by the implementation agent under the owner's approval of the `retro-findings` track, relayed by the orchestrator.
