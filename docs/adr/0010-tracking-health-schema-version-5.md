---
status: accepted
---

# Store next steps, checkpoints, and friction in schema version 5

> Amended on 2026-11-29: review cycle 1 of this track changed these rules, and the text below is updated where it covers them. A change that repeats an entry's next step and owner writes neither `next_step_changed_at` nor `next_step_log_mark`, so it clears no drift. `fog move --entry` is a subject of the write, and link targets aren't. A follow-up can't be created in a status that needs the human. A pending `friction` item keeps an `occurrence_mark`, so `recorded` counts the friction the opening write recorded. Write resolution reads only each session's latest open checkpoint. An acknowledgement made with `--for` keeps that write's count and time, and a session with no start event counts a combined cadence from its first write and creation time. A combined cadence keeps the duration as written. A friction key at or over a lowered threshold has the state `threshold_reached`. Setting a threshold to its effective value is refused with `NO_CHANGE` ([drift](../product-decisions.md#refuse-writes-to-an-entry-whose-next-step-has-drifted), [follow-ups](../product-decisions.md#turn-promises-in-the-log-into-follow-up-entries), [checkpoints](../product-decisions.md#run-checkpoints-for-the-agent-and-settle-each-item), [friction](../product-decisions.md#track-friction-and-bring-it-to-the-user), [instructions](../product-decisions.md#have-agents-acknowledge-due-instructions)).

> Amended on 2026-11-29: PR #38's review round 1 changed these rules, and the text below is updated where it covers them. Settling a `log_line` item with a follow-up checks none of the line's entries, and `entry next` with a new next step goes through the checkpoint hold for its entry, while other writes carrying a next step stay held (spec FR-043 revision 3; [ADR 0006](0006-acknowledgement-model.md)). `NEXT_STEP_REQUIRED` gives one entry at the top level of `details` and several under `entries`, as `ENTRY_DRIFTING` does. `workspace set` is refused as a whole when any flag it gives would change nothing. Moving an entry out of a checkpoint's session resolves its item of any kind. An `every:<N>/<duration>` instruction first counts from the later of the session's start and its addition or cadence edit, and after `instructions ack` its duration counts from the acknowledgement. `--for` evidence names the friction occurrences and policy events the write recorded.

> Amended on 2026-11-30: the CLI is now `orcnotes` and its core `orcnotes_core`; nothing here changed but the names ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](0012-rename-to-orc-notes.md)).

> Amended on 2026-12-01: schema version 6 rebuilds `workspace_setting_events`, copying every row, so `setting` also allows `session_idle_after_secs` and `user_said` may be null, for an idle-after change, which takes no user's words. `checkpoints` and `checkpoint_items` gain global IDs that are always fresh, since the writing machine judges a checkpoint once and the operation that opened it carries it in `effects` ([ADR 0002](0002-storage-location-and-schema-shape.md)).

> Amended on 2026-12-02: schema version 7 adds the checkpoint kinds `human_step_misplaced`, `blocker_finished`, and `revisit_due` to the entry kinds, after `next_step_missing` and in that order, and `checklist_open` beside them; an entry parked until a revisit time raises no `next_step_stale` item and isn't overdue before then. The CLI's refusals are now kept in a machine-local refusal log, still not as friction, which narrows the rejected option "Record the CLI's own refusals as friction automatically" only in that refusals are now recorded ([ADR 0021](0021-schema-version-7-checklists-retros-and-refusal-log.md)).

The owner decided on 2026-11-29 that OR Notes makes the agent recognise what has slipped and bring it to the user, instead of relying on the agent remembering: every unfinished entry has a next step, an entry whose next step has drifted refuses writes, promises in the log become follow-up entries, OR Notes runs checkpoints that the agent settles item by item, and friction is counted and settled under the user's policy ([decisions](../product-decisions.md#give-every-unfinished-entry-a-next-step)). Schema version 5 adds what that needs to the database [ADR 0002](0002-storage-location-and-schema-shape.md) describes, in one forward-only migration after version 4, and this records the rules the schema serves and the reads the desktop app gets. ADRs 0007 to 0009 belong to the `desktop-app` track.

As with every migration, the core backs up an existing database (`ornotes.db.backup-v4-<time>`) inside the migration's write lock, after re-reading `user_version`, before it runs. A failed backup leaves no file and stops the migration, and the migration keeps every row.

## Columns

| Table | New columns |
| --- | --- |
| `entries` | `next_step` (null or text): the entry's **Next step**, one line of 1 to 200 characters with no line break or control character. `next_by` (null, `agent`, `subagent`, or `human`): who takes it. `next_step_changed_at` (null or time): when the next step last changed. `next_step_log_mark` (null or a `log_lines.id`): the highest log line row in the database when the next step last changed. Every change of the next step, clearing it when the entry finishes included, sets `next_step_changed_at` and `next_step_log_mark`. |
| `workspaces` | `drift_after`, `friction_after`, and `checkpoint_every` (null, or a whole number of at least 1), and `checkpoint_min_interval_secs` (null, or seconds above 0). Null means the default: 3, 3, 10, and 1,200. |
| `instruction_acks` | `write_count` (null or a whole number): the session's write count when the instruction came due, copied from its pending row, which an `every:<N>/<duration>` cadence counts its writes from; it counts its duration from `acked_at`, so after a plain `instructions ack` the duration starts at the acknowledgement while the writes count from when it came due. For an acknowledgement a session write made with `--for`, `write_count` and `due_at` are that write's count and time, so the instruction counts as last due at the write that carried it out. An acknowledgement made before the instruction's cadence was last set doesn't count. `evidence` (null or JSON): for an acknowledgement a session write made with `--for`, the command and what it wrote (a log line, version, or entry), as `{command, log_lines, versions, fog, workflow_changes, instruction_events, workspace_settings, friction, friction_policies}`, where `command` is the subcommand path, such as `log add`, and each other key, present only when the write added such rows, lists them: `{row, text}`, `{entry, version}`, `{fog, event}`, `{workflow, change}`, `{instruction, event}`, `{setting, value}`, `{key, occurrence}` for each friction occurrence `friction add` recorded (`occurrence` its number among the key's occurrences, oldest first, as `friction show` lists them), and `{scope, kind, mode}` for each policy event `friction policy set` or `clear` recorded (`kind` null for every kind, `mode` null for a clear). Rows from before version 5 keep both null; an `every:<N>/<duration>` instruction whose latest acknowledgement in a session has no `write_count`, or that has none, counts its writes and duration from the later of the session's latest start, resume, or reopen, whose `session_events` row keeps the session's write count then as `details.write_count` (bookkeeping every read leaves out; an event from before has none and counts from the session's first write), and the instruction's addition or latest cadence edit, whose `instruction_events` row keeps each open session's write count then as `details.session_write_counts` (by session row; bookkeeping too, and a session missing from it counts its writes from its start). For the session the adding or editing command acts in, the count kept is the one after that command, which is itself a counted write, so the instruction waits N writes after the command in every session. So a new instruction, or one whose cadence just changed, never comes due in the write that adds or edits it. A session with no such event, one started before schema version 3 and never resumed, counts from its first write and its creation time. An `every:<N>/<duration>` cadence keeps its duration in the unit it was written in, so `every:2/60m` is stored and shown as written. |

An entry version's JSON snapshot gains `next_step` and `next_by`, because agents see them, and its changed fields can name `next_step` and `next_by`. Unlike the human note ([ADR 0005](0005-schema-version-3-reasons-events-and-rules.md)), the next step is for agents, so it belongs in the snapshot.

## Tables

| Table | Holds |
| --- | --- |
| `log_line_follow_ups` | The **Follow-ups** each log line created, as `(log_line_id, entry_id)`. Rows are only ever inserted. |
| `workspace_setting_events` | One row per change of a workspace threshold: the workspace, `setting` (`drift_after`, `friction_after`, `checkpoint_every`, or `checkpoint_min_interval_secs`), the old and new value (null for the default), `user_said`, the acting session, and the time. Setting a threshold to its effective value, the default included, is no change: `workspace set` is refused with `NO_CHANGE` whenever any flag it gives, a threshold or the idle-after rule, would change nothing, even in a call whose other flags would change something, naming each such flag in `details.flags`, and the refused call writes no row. Clearing a stored value is a change, and writes a row, even when that value equals the default. |
| `checkpoints` | One row per **Checkpoint**: `session_id`, `number` (shown as `c<N>`, counting up within the session), `opened_at`, `opened_by` (`cadence` or `run`; displays label a session's first `cadence` checkpoint as opened on the session's first write, or, when that wasn't its first write, as in a session from before 0.3.0, on its first write since 0.3.0, while JSON keeps `opened_reason` `cadence`), `opened_write_count` (the session's `write_count` when it opened), `opened_log_mark` (the highest `log_lines.id` in the database when it opened), and `settled_at` (null until its last item is settled). |
| `checkpoint_items` | One row per item: `checkpoint_id`, `number` (shown as `c<N>.<M>`), `kind`, the `entry_id`, `fog_id`, or `log_line_id` it is about (the one its kind names; none for `friction`), `outcome` (null while pending), `note`, `settled_version_id` or `settled_fog_event_id` for a write that resolved it, `details` (JSON: the follow-up entries or friction occurrences that settled it, and, on a `friction` item, `occurrence_mark`, the highest `friction_occurrences` row before the write that opened the checkpoint, which reads leave out while the item is pending), and `settled_at`. |
| `friction_keys` | One row per key a workspace has recorded: `workspace_id`, `key` (unique in the workspace), `kind` (fixed when first recorded), `created_at`, and `pending_session_id`, the session holding it pending, or null. |
| `friction_occurrences` | One row per recorded occurrence: `key_id`, `session_id`, `note`, and `recorded_at`. |
| `friction_settlements` | One row per settlement: `key_id`, `session_id`, `outcome` (`surfaced`, `filed`, `instruction`, or `dismissed`), `note`, `link`, `instruction_id`, `reason`, `covers_occurrence_id` (the highest occurrence row it settles), and `settled_at`. |
| `friction_policies` | The current **Friction policies**: `scope` (`global` or `workspace`), `workspace_id` (set only for the workspace scope), `kind` (null for every kind), `mode` (`surface`, `fix`, or `instruct`), `user_said`, the acting session, and `set_at`. One row per scope, workspace, and kind; clearing a policy deletes its row, and its event keeps it in history. |
| `friction_policy_events` | One row per policy change: scope, workspace, kind, the old and new mode (null when there was none or it was cleared), `user_said`, the acting session, and the time. |

Indexes keep drift counts and checkpoint computation within the CLI's speed targets: `log_line_entries(entry_id, log_line_id)`, `log_line_follow_ups(entry_id)`, `checkpoints(session_id, number)` (unique), `checkpoint_items(checkpoint_id, number)` (unique), `friction_keys(workspace_id, key)` (unique), and `friction_occurrences(key_id, id)`.

**Migration invents nothing.** Version 5 writes no next step, checkpoint, checkpoint item, friction key, occurrence, settlement, policy, setting, or acknowledgement evidence for existing data, and leaves existing workflows and instructions as they are. An existing unfinished entry keeps a null next step, which `NEXT_STEP_REQUIRED` and the first checkpoint handle.

## Rules the schema serves

### Next steps

- `entry add`, `fog promote`, and every change of one entry into an unfinished status require a next step and its owner; a change into a done-group status clears both. Workflow-level changes that move entries keep each entry's next step and drift count, and an entry they reopen gets none. `entry move` keeps both.
- A write whose subject is a live unfinished entry with no next step is refused with `NEXT_STEP_REQUIRED`, unless the same command sets it or finishes the entry.
- A change of the next step is an entry-level change: it moves `entries.checked_at`, the staleness clock of [ADR 0005](0005-schema-version-3-reasons-events-and-rules.md), so `entry next` also clears an overdue entry, as `entry touch` does.

- A write's subjects are the entries it is about: the entry the command names, and the entry `fog add --entry` or `fog move --entry` attaches open fog to, so each refuses that entry with no next step, or drifting. The target of `entry link` (with `--replace` too) or `entry unlink`, such as e1 in `entry link e2 --related-to e1`, isn't a subject, though the link may write a version on it too: the link is the source entry's change, so only the source is checked. For the same reason, `checkpoint settle --outcome follow-up` checks none of the line's entries: the line is already written and counted toward their drift, and each follow-up only links to them, so an entry that started drifting or lost its next step after the line doesn't refuse it.

### Drift

- An entry's drift count is the number of `log_line_entries` rows naming it whose `log_line_id` is above its `next_step_log_mark`, leaving out the line that created it as a follow-up (its own row in `log_line_follow_ups`).
- A live unfinished entry with a next step is drifting when its drift count is at least its workspace's effective `drift_after`. An entry with no next step is never drifting; it meets `NEXT_STEP_REQUIRED` instead.
- Drift is computed from rows on every check and never stored, so the same database always gives the same answer, with no clock.
- `ENTRY_DRIFTING` about one entry gives it at the top level of `details` (`entry`, `title`, `session`, `next_step`, `next_by`, `drift_count`, `threshold`) with the counted lines in `details.lines`; about several, it lists each under `details.entries`, with the same fields and `id` for `entry`. `NEXT_STEP_REQUIRED` has the same two shapes: one entry as `entry`, `title`, and `session` at the top level (with `status` when a change into a status needs the next step, and `entry` null for an entry not yet added), several under `entries` (`id`, `title`, `session`). Both give `owners`, the owners a next step can take.
- A change that gives the next step and owner the entry already has doesn't change its next step: it writes neither `next_step_changed_at` nor `next_step_log_mark`, so it clears no drift, and on a drifting entry it is refused with `ENTRY_DRIFTING` like any other write. Only a new pair, or finishing, goes through.

### Checkpoints

- **When one opens.** A checkpoint is due at the first session write at which the session has made at least `checkpoint_every` writes since its latest checkpoint's `opened_write_count`, and at least `checkpoint_min_interval_secs` have passed since its latest checkpoint's `settled_at`. A session with no checkpoint is due at its first session write. The write that makes it due succeeds, and the checkpoint opens in the same transaction. `checkpoint run` opens one at once, with `opened_by` `run`, and is refused with `CHECKPOINT_PENDING` while one has pending items.
- **What it covers.** A checkpoint covers the session's log lines with a row above the previous checkpoint's `opened_log_mark`. A session's first checkpoint covers only the lines written by the command that opens it. Because a session's first checkpoint opens at its first session write after the migration, these are exactly its lines written after the migration, so no migration mark is stored.
- **Items, one per entry.** For each entry of the session, the first kind that applies, in this order:
  1. `overdue`: live, unfinished, and past its status's staleness rule;
  2. `drifting`: drifting, as above;
  3. `next_step_missing`: live and unfinished, with no next step;
  4. `entry_not_updated`: live and unfinished, named by a covered line, with no entry-level change since the latest such line (its `checked_at` isn't later than that line's `written_at`);
  5. `next_step_stale`: live and unfinished, with a version written or a line naming it since its next step last changed (a version after `next_step_changed_at`, or a line above `next_step_log_mark`).
  It also raises `open_fog` for each open fog item of the session, `log_line` for each covered line with no follow-up, and exactly one `friction` item.
- **Settling.** Each kind settles one way:

  | Kind | Settled by |
  | --- | --- |
  | `overdue`, `drifting`, `next_step_missing` | Only the write that clears the condition: outcome `resolved`, with `settled_version_id`. |
  | `entry_not_updated` | An entry-level change to the entry (`resolved`), or `no-update-needed` with a note. |
  | `next_step_stale` | Changing the next step (`resolved`), or `still-current`. |
  | `open_fog` | Promoting or dismissing the fog item, or moving it to another session (`resolved`, with `settled_fog_event_id`), or `still-open` with a note. |
  | `log_line` | `no-promise`, or `follow-up` with the follow-up flags, which creates the follow-ups, records them on the line in `log_line_follow_ups` and on the item in `details`. |
  | `friction` | `none`, or `recorded` once the session has recorded a friction occurrence above the item's `occurrence_mark`, so occurrences the write that opened the checkpoint recorded count; an item stored without a mark counts those after `opened_at`. The item records those occurrences in `details`. |

  A write that resolves an item settles it in the write's own transaction. Moving an entry out of the checkpoint's session (`entry move`), like finishing it, resolves its item of any kind, with the move's version, since a checkpoint covers only the entries of its session. Resolution reads only the pending items of each session's latest checkpoint while it is open, starting from the sessions, so the settled history never slows a write. `checkpoint settle` names each item; one outcome must suit every item named, or the whole call records nothing. It isn't counted as a write. When the last item is settled, the checkpoint's `settled_at` is set.

### Friction

- A key's count is the number of its occurrences, from any session of the workspace, with a row above the latest settlement's `covers_occurrence_id`, or all of them before the first settlement.
- An occurrence that leaves the count at or above the workspace's effective `friction_after` while the key isn't pending makes it pending in the acting session (`pending_session_id`). Further occurrences while it is pending add to the count and raise no second pending. A key whose count is at or above a threshold lowered after its latest occurrence isn't pending: its next occurrence makes it pending.
- Settling a pending key writes a settlement covering every occurrence so far, clears `pending_session_id`, and so restarts the count. The `instruction` outcome adds the instruction in the same transaction and records its `instruction_id`. Settling isn't counted as a write.
- **Policy resolution.** The effective mode for a key's kind is the first row that exists of: the workspace's policy for that kind, the workspace's policy for every kind, the global policy for that kind, the global policy for every kind; else `surface`. `surface` allows `surfaced`, `fix` allows `filed`, and `instruct` allows `instruction`; `dismissed` is always allowed. Another outcome is refused with `FRICTION_OUTCOME_NOT_ALLOWED`, naming the mode and the row it came from.

### The user's words

Every change of a threshold or a friction policy requires `--user-said`, the user's words that asked for it, stored verbatim in `workspace_setting_events.user_said` or `friction_policy_events.user_said`, and on the policy row. OR Notes can't verify the words. It records them where people read them: `workspace show`, `friction policy history`, `changes`, and the desktop app.

### Holds

Pending friction keys and checkpoint items hold the session's writes inside `session_work::session_write`, in the order and with the exemptions [ADR 0006](0006-acknowledgement-model.md) lists. A refused command changes nothing: no version, log line, follow-up, item settlement, occurrence, settlement, policy change, write count, or acknowledgement.

## Read contract for the desktop app

The desktop app reads the core directly, so these are changes to its command contract (`docs/design/desktop-app.md` in the `desktop-app` track), which that track or a successor adopts. Every field below exists in the core with this name, and the CLI's `--json` gives the same data under the same names:

- **Schema version 5.** `schema::SCHEMA_VERSION` is 5, so `database_status` must read a version-5 database as `ready`. Until the app accepts 5, it reports `DATABASE_TOO_NEW`.
- **`EntrySummary`** gains `next_step` (text or null), `next_by` (`agent`, `subagent`, `human`, or null), `next_step_changed_at` (time or null), and `drifting` (true or false).
- **Map nodes** (`map::MapNode`) gain the same four fields, and `rollup`: `{waiting_on_human, open_fog, done, total}` over the entry's live descendants (unfinished descendants in a status that needs the human, open fog on the entry and its descendants, finished descendants, and all of them), or null for an entry without children.
- **History.** A version's `changed` can name `next_step` and `next_by`, and its snapshot carries both (null in versions from before version 5).
- **Session log.** A log line (`log::LogLine`) gains `follow_ups`, the IDs of the entries it created, empty when there are none.
- **Session summary.** The summary `session resume` and `session show` print (`session_work::SessionSummary`) gains `checkpoint`, the open checkpoint as `checkpoint::for_session` gives it, or null, and `pending_friction`, the keys pending in the session, each `{key, kind, count, threshold, notes, policy: {mode, source}, settle}`.
- **`friction::overview(conn, workspace)`**, new, returns `{keys, policies}`:
  - `keys`: every key of the workspace, ordered by key, each `{key, kind, count, total, threshold, state, pending_session, last_outcome, settlements}`: its count since the last settlement, all its occurrences, the workspace's friction after, `state` (`below_threshold`, `threshold_reached` when the count is at or over a threshold lowered after the latest occurrence, or `pending`), the session it is pending in or null, its latest settlement's outcome or null, and its settlements, oldest first, each `{key, kind, session, outcome, note, link, instruction, reason, count, settled_at}`. These are the fields of `friction list` and of `friction show`'s settlements.
  - `policies`: the effective policy of every kind, each `{kind, mode, source}`, where `source` is `workspace_kind`, `workspace_all`, `global_kind`, `global_all`, or `default`, the fields of `friction policy`.
- **`checkpoint::for_session(conn, session)`**, new, returns `{checkpoint, checkpoints}`:
  - `checkpoint`: the open checkpoint, or null, `{id, session, opened_at, opened_reason, settled_at, items}`, where `opened_reason` is `cadence` or `run` and each item is `{id, kind, subject, text, state, outcome, note, settled_by, settled_at, settle, alternatives}`: `subject` the entry or fog item it is about (null for a log line or the friction question), `state` `pending` or `settled`, and `settle` and `alternatives` the commands that settle a pending item (null and empty once settled). These are the fields of `checkpoint show`.
  - `checkpoints`: every checkpoint of the session, the open one included, oldest first, each `{id, session, opened_at, opened_reason, settled_at, items, pending}`, with `items` and `pending` counts. These are the fields of `checkpoint list`.

Until the app adopts the new fields, they are additive JSON it ignores; only the schema version stops it.

## Considered Options

- **Require next steps on workflow-level changes, through a `--next-steps <path>` file as human notes use.** Rejected: reshaping a workflow doesn't change the work, and a file per change would make reshaping costly.
- **Let a drifting entry still take log lines.** Rejected: the agent could keep talking about an entry without updating it.
- **Mark drift by time instead of by log line row.** Rejected: lines written in the same millisecond would count or not by chance, and row IDs only grow.
- **Store a drifting flag.** Rejected: it would need a writer on every log line; counting rows on each check needs none.
- **Make follow-ups children ("part of") of the line's entries.** Rejected: an unfinished child blocks finishing its parent, so a promise would hold up the work it came from.
- **Raise every kind that applies to an entry.** Rejected: one entry could raise five items; one item of the most urgent kind is enough to bring it back.
- **Settle one item per call, or a whole checkpoint at once.** Rejected: one per call makes busy checkpoints costly, and a whole-checkpoint form lets the agent answer "nothing slipped" without looking. Several items per call, each named, is the middle.
- **Let every item kind take a stated outcome.** Rejected for `overdue`, `drifting`, and `next_step_missing`, whose condition a write must clear.
- **Derive an instruction's last due write count from acknowledgement times.** Rejected: times don't give a write count, and the pending row already holds it, so the acknowledgement keeps it.
- **Store a migration mark for the first checkpoint.** Rejected: a session's first checkpoint opens at its first write after the migration, so the lines that command writes are the lines written since.
- **Change thresholds and policies without recorded words.** Rejected: OR Notes can't check the user asked, so it records the words where people see them.
- **Accept any outcome under any policy.** Rejected: under `fix`, an agent could surface instead of fixing, and the policy would mean nothing.
- **Count friction across workspaces.** Rejected: a key names a cause in one repository's work; counts per workspace keep one project's repeats from settling another's.
- **Write a log line for each friction settlement.** Rejected: the line would become a checkpoint item of its own. Settlements are in friction history and `changes`.
- **Record the CLI's own refusals as friction automatically.** Left out: it would catch friction the agent never reports, but it breaks the rule that a refused command changes nothing. It is a candidate for a later decision.
- **Keep "checkpoint" out of the glossary, since the session log's _Avoid_ list held it.** Rejected: it is the owner's word, and the glossary now points the session log's _Avoid_ entry at the new term.

Accepted on 2026-11-29 ([next steps](../product-decisions.md#give-every-unfinished-entry-a-next-step), [drift](../product-decisions.md#refuse-writes-to-an-entry-whose-next-step-has-drifted), [follow-ups](../product-decisions.md#turn-promises-in-the-log-into-follow-up-entries), [checkpoints](../product-decisions.md#run-checkpoints-for-the-agent-and-settle-each-item), [friction](../product-decisions.md#track-friction-and-bring-it-to-the-user)).
